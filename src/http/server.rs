//! A small threaded HTTP/1.1 server built on `std::net`.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::thread;

use super::{reason_phrase, Headers, Method, Request, Response};

/// Handler invoked for each request.
pub type HttpHandler = Arc<dyn Fn(Request) -> Response + Send + Sync + 'static>;

/// Bind and serve `addr`, dispatching each connection on its own thread.
pub fn serve(addr: &str, handler: HttpHandler) -> std::io::Result<()> {
    let listener = TcpListener::bind(addr)?;
    crate::logging::info(&format!("Rusta server listening on http://{addr}"));
    serve_listener(listener, handler)
}

pub fn serve_listener(listener: TcpListener, handler: HttpHandler) -> std::io::Result<()> {
    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                let handler = handler.clone();
                thread::spawn(move || {
                    let _ = handle_conn(stream, handler);
                });
            }
            Err(e) => crate::logging::error(&format!("accept error: {e}")),
        }
    }
    Ok(())
}

fn handle_conn(mut stream: TcpStream, handler: HttpHandler) -> std::io::Result<()> {
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(30)));
    let req = match read_request(&mut stream) {
        Some(r) => r,
        None => return Ok(()),
    };
    let is_head = req.method == Method::Head;
    let resp = handler(req);
    write_response(&mut stream, &resp, is_head)?;
    Ok(())
}

fn read_request(stream: &mut TcpStream) -> Option<Request> {
    let mut buf: Vec<u8> = Vec::with_capacity(8192);
    let mut tmp = [0u8; 8192];
    let header_end;

    // Read until end of headers.
    loop {
        if let Some(pos) = find_subslice(&buf, b"\r\n\r\n") {
            header_end = pos;
            break;
        }
        match stream.read(&mut tmp) {
            Ok(0) => return None,
            Ok(n) => buf.extend_from_slice(&tmp[..n]),
            Err(_) => return None,
        }
        if buf.len() > 8 * 1024 * 1024 {
            return None;
        }
    }

    let header_bytes = &buf[..header_end];
    let header_str = String::from_utf8_lossy(header_bytes);
    let mut lines = header_str.split("\r\n");

    let request_line = lines.next()?.trim().to_string();
    let mut parts = request_line.split_whitespace();
    let method = Method::parse(parts.next()?);
    let target = parts.next()?.to_string();

    let mut headers = Headers::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        if let Some(colon) = line.find(':') {
            let name = line[..colon].trim();
            let value = line[colon + 1..].trim();
            headers.add(name, value);
        }
    }

    // Determine body length.
    let content_length = headers
        .get("content-length")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0);

    let body_start = header_end + 4;
    let mut body = buf[body_start..].to_vec();

    while body.len() < content_length {
        match stream.read(&mut tmp) {
            Ok(0) => break,
            Ok(n) => body.extend_from_slice(&tmp[..n]),
            Err(_) => break,
        }
    }
    body.truncate(content_length);

    let (path, query) = split_target(&target);

    let mut req = Request::new(method, &path);
    req.raw_query = query.clone();
    req.query = super::parse_urlencoded(&query);
    req.path = path;
    req.headers = headers;
    req.body = body;

    // Parse cookies.
    if let Some(cookie_header) = req.header("cookie").map(|s| s.to_string()) {
        req.cookies = super::parse_cookies(&cookie_header);
    }

    Some(req)
}

fn split_target(target: &str) -> (String, String) {
    // Handle absolute-form (proxy) targets too.
    let target = if let Some(rest) = target
        .strip_prefix("http://")
        .or_else(|| target.strip_prefix("https://"))
    {
        match rest.find('/') {
            Some(i) => &rest[i..],
            None => "/",
        }
    } else {
        target
    };
    match target.find('?') {
        Some(i) => (target[..i].to_string(), target[i + 1..].to_string()),
        None => (target.to_string(), String::new()),
    }
}

fn write_response(stream: &mut TcpStream, resp: &Response, head_only: bool) -> std::io::Result<()> {
    let mut out = String::new();
    out.push_str(&format!(
        "HTTP/1.1 {} {}\r\n",
        resp.status,
        reason_phrase(resp.status)
    ));

    let mut has_len = false;
    let mut has_type = false;
    for (k, v) in resp.headers.iter() {
        if k == "content-length" {
            has_len = true;
        }
        if k == "content-type" {
            has_type = true;
        }
        out.push_str(&format!("{k}: {v}\r\n"));
    }
    if !has_len {
        out.push_str(&format!("Content-Length: {}\r\n", resp.body.len()));
    }
    if !has_type {
        out.push_str("Content-Type: text/plain; charset=utf-8\r\n");
    }
    out.push_str("Connection: close\r\n");
    out.push_str("Server: Rusta\r\n");
    out.push_str("\r\n");

    stream.write_all(out.as_bytes())?;
    if !head_only {
        stream.write_all(&resp.body)?;
    }
    stream.flush()
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}
