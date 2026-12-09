//! One HTTP/1.1 request read from a socket: the browser's return to the loopback redirect, and
//! the requests the test server receives.

use std::io::{BufRead, BufReader, Read};

use super::form_decode;

/// The most a request may hold, head and body: the browser's return is a short GET, and the test
/// server's requests are small forms. A larger one is refused, whatever its `Content-Length` says.
const REQUEST_LIMIT: u64 = 64 * 1024;

/// A request the server received. The redirect reads only its path and query; the test server
/// reads the rest.
#[cfg_attr(not(any(test, feature = "test-server")), allow(dead_code))]
#[derive(Clone, Debug)]
pub struct Request {
    pub method: String,
    /// The path and the query, as sent.
    pub target: String,
    /// Header names lowercased.
    pub headers: Vec<(String, String)>,
    pub body: String,
}

#[cfg_attr(not(any(test, feature = "test-server")), allow(dead_code))]
impl Request {
    pub fn path(&self) -> &str {
        self.target.split('?').next().unwrap_or_default()
    }

    /// A parameter of the query, decoded.
    pub fn query(&self, name: &str) -> Option<String> {
        let query = self.target.split_once('?').map_or("", |(_, q)| q);
        find(&form_decode(query), name)
    }

    /// A field of a form body, decoded.
    pub fn form(&self, name: &str) -> Option<String> {
        find(&form_decode(&self.body), name)
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        let name = name.to_ascii_lowercase();
        self.headers
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, v)| v.as_str())
    }
}

fn find(pairs: &[(String, String)], name: &str) -> Option<String> {
    pairs
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.clone())
}

/// One HTTP/1.1 request, its body read by its `Content-Length`; `None` when it is malformed or
/// passes `REQUEST_LIMIT`.
pub fn read_request(stream: impl Read) -> Option<Request> {
    let mut reader = BufReader::new(stream.take(REQUEST_LIMIT));
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let mut parts = line.split_whitespace();
    let method = parts.next()?.to_string();
    let target = parts.next()?.to_string();
    let mut headers = Vec::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).ok()? == 0 {
            break;
        }
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            headers.push((name.trim().to_ascii_lowercase(), value.trim().to_string()));
        }
    }
    let length = headers
        .iter()
        .find(|(n, _)| n == "content-length")
        .and_then(|(_, v)| v.parse::<u64>().ok())
        .unwrap_or(0);
    if length > REQUEST_LIMIT {
        return None;
    }
    let mut body = vec![0; length as usize];
    reader.read_exact(&mut body).ok()?;
    Some(Request {
        method,
        target,
        headers,
        body: String::from_utf8_lossy(&body).into_owned(),
    })
}
