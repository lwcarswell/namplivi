//! The loopback address the browser comes back to after signing in: a listener on `127.0.0.1`, on a
//! port the system gives, which TONE3000 accepts without registration. It answers the browser with
//! a short page and hands the code to the sign-in.

use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use super::wire::read_request;
use super::{Error, Pages};

/// The redirect's path; anything else the browser asks for (its icon) gets a 404.
const PATH: &str = "/callback";
/// How often a wait with no connection looks at its cancel flag.
const POLL: Duration = Duration::from_millis(50);
/// How long a connection may take to send its request.
const REQUEST_TIME: Duration = Duration::from_secs(5);

pub struct Redirect {
    listener: TcpListener,
}

impl Redirect {
    pub fn listen() -> std::io::Result<Redirect> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        listener.set_nonblocking(true)?;
        Ok(Redirect { listener })
    }

    /// The `redirect_uri` of the sign-in.
    pub fn uri(&self) -> String {
        let port = self.listener.local_addr().map_or(0, |a| a.port());
        format!("http://127.0.0.1:{port}{PATH}")
    }

    /// Waits for the browser's return and gives its code, once its state is the one sent.
    pub fn wait(&self, state: &str, pages: &Pages, cancel: &AtomicBool) -> Result<String, Error> {
        loop {
            if cancel.load(Ordering::SeqCst) {
                return Err(Error::Cancelled);
            }
            let stream = match self.listener.accept() {
                Ok((stream, _)) => stream,
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    std::thread::sleep(POLL);
                    continue;
                }
                Err(e) => return Err(Error::Network(format!("loopback listener: {e}"))),
            };
            // An accepted socket inherits non-blocking mode on Windows.
            let _ = stream.set_nonblocking(false);
            let _ = stream.set_read_timeout(Some(POLL));
            let reader = Watchful {
                stream: &stream,
                cancel,
                until: Instant::now() + REQUEST_TIME,
            };
            let Some(request) = read_request(reader) else {
                continue;
            };
            if request.path() != PATH {
                answer(stream, 404, pages, "");
                continue;
            }
            let outcome = if let Some(error) = request.query("error") {
                if request.query("state").as_deref() != Some(state) {
                    Err(Error::StateMismatch)
                } else if error == "access_denied" {
                    Err(Error::Denied)
                } else {
                    Err(Error::Authorization(error))
                }
            } else if request.query("state").as_deref() != Some(state) {
                Err(Error::StateMismatch)
            } else {
                request
                    .query("code")
                    .filter(|c| !c.is_empty())
                    .ok_or_else(|| Error::Unreadable("redirect without a code".into()))
            };
            let text = if outcome.is_ok() {
                &pages.signed_in
            } else {
                &pages.failed
            };
            answer(stream, 200, pages, text);
            return outcome;
        }
    }
}

/// A connection read in steps of `POLL`, so that a cancel is seen while it says nothing; it ends
/// at the cancel or at `until`.
struct Watchful<'a> {
    stream: &'a TcpStream,
    cancel: &'a AtomicBool,
    until: Instant,
}

impl Read for Watchful<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        loop {
            match self.stream.read(buf) {
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                    if self.cancel.load(Ordering::SeqCst) || Instant::now() >= self.until {
                        return Err(e);
                    }
                }
                other => return other,
            }
        }
    }
}

fn answer(mut stream: TcpStream, status: u16, pages: &Pages, text: &str) {
    let body = format!(
        "<!DOCTYPE html>\n<html lang=\"{}\"><head><meta charset=\"utf-8\"><title>{}</title></head>\
         <body><p>{}</p></body></html>\n",
        escape(&pages.language),
        escape(&pages.title),
        escape(text)
    );
    let head = format!(
        "HTTP/1.1 {status} {}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\
         Connection: close\r\nCache-Control: no-store\r\n\r\n",
        if status == 200 { "OK" } else { "Not Found" },
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body.as_bytes());
    let _ = stream.flush();
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
