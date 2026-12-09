//! A local HTTP server that stands in for TONE3000 in the tests: no test reaches the real service
//! except those its environment variable (`REAL_TOKEN`) lets through. It answers each request
//! with what the test's closure gives, one connection at a time, and keeps every request it
//! received; a held or trickled body is sent from a thread of its own.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

pub use super::wire::Request;
use super::wire::read_request;

/// The answer to a request.
#[derive(Clone, Debug)]
pub struct Reply {
    pub status: u16,
    pub body: String,
    /// Set for a body sent in two halves: the second waits until this is true.
    pub hold: Option<Arc<AtomicBool>>,
    /// Set for a body sent in this many pieces, this long apart.
    pub trickle: Option<(usize, std::time::Duration)>,
}

/// How long a connection to a server of `TestServer::start_at` may wait before its request.
const IDLE_LIMIT: std::time::Duration = std::time::Duration::from_secs(1);

/// How long a held body waits at most for its release, so that a failed test ends.
const HOLD_LIMIT: std::time::Duration = std::time::Duration::from_secs(30);

impl Reply {
    pub fn json(status: u16, body: &str) -> Reply {
        Reply {
            status,
            body: body.to_string(),
            hold: None,
            trickle: None,
        }
    }

    /// A 200 whose body comes in `pieces`, `pause` apart: a slow link that never stops.
    pub fn trickled(body: &str, pieces: usize, pause: std::time::Duration) -> Reply {
        Reply {
            trickle: Some((pieces.max(1), pause)),
            ..Reply::json(200, body)
        }
    }

    /// A 200 whose body stops halfway until `release` is true: a download under way. The server
    /// answers other requests meanwhile.
    pub fn held(body: &str, release: Arc<AtomicBool>) -> Reply {
        Reply {
            status: 200,
            body: body.to_string(),
            hold: Some(release),
            trickle: None,
        }
    }
}

pub struct TestServer {
    /// What a `Service` is given in place of the site: `http://<address>:<port>`.
    pub base: String,
    requests: Arc<Mutex<Vec<Request>>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl TestServer {
    pub fn start(answer: impl Fn(&Request) -> Reply + Send + 'static) -> TestServer {
        TestServer::listen("127.0.0.1:0", None, answer)
    }

    /// The same, listening at `address`: one the machine of the second level reaches. Each
    /// connection is served on a thread of its own, and dropped if it sends no request within
    /// `IDLE_LIMIT`: the machine's own programs reach the same address, as their proxy, and some
    /// open a connection and send nothing, which held the requests behind it. Once answered, a
    /// connection waits up to `IDLE_LIMIT` for the client to close it (`wait_for_close`); the
    /// server itself ends a connection only by a reset (`reset`).
    pub fn start_at(
        address: &str,
        answer: impl Fn(&Request) -> Reply + Send + 'static,
    ) -> TestServer {
        TestServer::listen(address, Some(IDLE_LIMIT), answer)
    }

    /// `idle`, when set, serves each connection apart, within that limit.
    fn listen(
        address: &str,
        idle: Option<std::time::Duration>,
        answer: impl Fn(&Request) -> Reply + Send + 'static,
    ) -> TestServer {
        let listener = TcpListener::bind(address)
            .unwrap_or_else(|error| panic!("a port at {address}: {error}"));
        let own = listener.local_addr().expect("its address").to_string();
        let base = format!("http://{own}");
        let requests = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let answer: Answer = Arc::new(Mutex::new(answer));
        let thread = {
            let (requests, stop) = (requests.clone(), stop.clone());
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    if stop.load(Ordering::SeqCst) {
                        break;
                    }
                    let Ok(stream) = stream else { continue };
                    if stream.set_read_timeout(idle).is_err() {
                        continue;
                    }
                    let (own, answer, requests) = (own.clone(), answer.clone(), requests.clone());
                    let serve = move || serve(stream, &own, &answer, &requests, idle);
                    if idle.is_some() {
                        std::thread::spawn(serve);
                    } else {
                        serve();
                    }
                }
            })
        };
        TestServer {
            base,
            requests,
            stop,
            thread: Some(thread),
        }
    }

    /// Every request received so far, in order.
    pub fn requests(&self) -> Vec<Request> {
        self.requests.lock().unwrap().clone()
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // Wakes the listener, which then sees `stop`.
        let _ = TcpStream::connect(self.base.trim_start_matches("http://"));
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

type Answer = Arc<Mutex<dyn Fn(&Request) -> Reply + Send>>;

/// Reads the request of `stream`, keeps it, and answers it.
fn serve(
    stream: TcpStream,
    own: &str,
    answer: &Answer,
    requests: &Mutex<Vec<Request>>,
    idle: Option<std::time::Duration>,
) {
    let Some(request) = read_request(&stream).and_then(|r| tunnel(r, &stream, own)) else {
        if idle.is_some() {
            reset(&stream);
        }
        return;
    };
    let reply = answer.lock().unwrap_or_else(|p| p.into_inner())(&request);
    requests.lock().unwrap().push(request);
    let apart = reply.hold.is_some() || reply.trickle.is_some();
    let answered = move || {
        write_reply(&stream, &reply);
        if let Some(limit) = idle {
            wait_for_close(&stream, limit);
        }
    };
    if apart {
        std::thread::spawn(answered);
    } else {
        answered();
    }
}

/// Reads until the client closes the connection, so that it closes first; past `limit`, resets
/// it. The side that closes first keeps the connection's two ports in TIME_WAIT, and meanwhile
/// Windows drops without an answer a new connection between the same ports whose first sequence
/// number is below the old connection's last. The machine of the second level, restored before
/// each pass, opens its connections again on the same ports with such numbers: had the host
/// closed first, a pass started soon after another would see some of its connections never
/// answered.
fn wait_for_close(mut stream: &TcpStream, limit: std::time::Duration) {
    let until = std::time::Instant::now() + limit;
    let mut buffer = [0u8; 512];
    while std::time::Instant::now() < until {
        match stream.read(&mut buffer) {
            Ok(0) => return,
            Ok(_) => {}
            Err(_) => break,
        }
    }
    reset(stream);
}

/// Makes the coming closing of `stream` a reset, which keeps nothing in TIME_WAIT
/// (`wait_for_close`).
fn reset(stream: &TcpStream) {
    let _ = socket2::SockRef::from(stream).set_linger(Some(std::time::Duration::ZERO));
}

/// A request to this server through a proxy that the client takes the server for, as in the
/// second level's machine, whose programs all go through a proxy at the server's address: the
/// server answers the tunnel to itself as that proxy would, and the request is the one sent
/// through it. Any other request is itself.
fn tunnel(request: Request, mut stream: &TcpStream, own: &str) -> Option<Request> {
    if request.method != "CONNECT" || request.target != own {
        return Some(request);
    }
    stream
        .write_all(b"HTTP/1.1 200 Connection established\r\n\r\n")
        .ok()?;
    read_request(stream)
}

fn write_reply(mut stream: &TcpStream, reply: &Reply) {
    let head = format!(
        "HTTP/1.1 {} Answer\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        reply.status,
        reply.body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let body = reply.body.as_bytes();
    match (&reply.hold, reply.trickle) {
        (_, Some((pieces, pause))) => {
            for piece in body.chunks(body.len().div_ceil(pieces).max(1)) {
                std::thread::sleep(pause);
                let _ = stream.write_all(piece);
                let _ = stream.flush();
            }
        }
        (Some(release), None) => {
            let half = body.len() / 2;
            let _ = stream.write_all(&body[..half]);
            let _ = stream.flush();
            let started = std::time::Instant::now();
            while !release.load(Ordering::SeqCst) && started.elapsed() < HOLD_LIMIT {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            let _ = stream.write_all(&body[half..]);
        }
        (None, None) => {
            let _ = stream.write_all(body);
        }
    }
}
