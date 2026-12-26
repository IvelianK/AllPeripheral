// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! The part of HTTP/1.1 the interface needs: one request per connection, with a bounded size and time.

use std::{io::{self, Read, Write}, net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream}, sync::Arc, thread, time::{Duration, Instant}};

const MAX_HEAD: usize = 16 << 10;
const MAX_CONNECTIONS: usize = 32;
const TIME: Duration = Duration::from_secs(10);

pub struct Request {
    pub method: String,
    pub path: String,
    headers: Vec<(String, String)>,
    /// What came after the headers.
    rest: Vec<u8>,
    stream: TcpStream,
    end: Instant,
}

fn bad(e: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, e)
}

/// `Read` with a deadline for the whole request, not for each byte.
fn read(s: &mut TcpStream, end: Instant, b: &mut [u8]) -> io::Result<usize> {
    let left = end.saturating_duration_since(Instant::now());
    if left.is_zero() {
        return Err(io::ErrorKind::TimedOut.into());
    }
    s.set_read_timeout(Some(left))?;
    s.read(b)
}

type Head = (String, String, Vec<(String, String)>);

fn parse(head: &[u8]) -> io::Result<Head> {
    let text = str::from_utf8(head).ok().filter(|t| t.is_ascii()).ok_or_else(|| bad("not ASCII"))?;
    let mut lines = text.split("\r\n");
    let mut first = lines.next().unwrap_or_default().split(' ');
    let (Some(method), Some(path), Some("HTTP/1.1"), None) = (first.next(), first.next(), first.next(), first.next()) else { return Err(bad("request line")) };
    let headers = lines
        .map(|l| match l.split_once(':') {
            Some((k, v)) if !k.is_empty() && !k.contains([' ', '\t']) => Ok((k.to_ascii_lowercase(), v.trim().to_string())),
            _ => Err(bad("header")),
        })
        .collect::<io::Result<_>>()?;
    Ok((method.into(), path.into(), headers))
}

impl Request {
    fn read(mut stream: TcpStream) -> io::Result<Self> {
        let end = Instant::now() + TIME;
        stream.set_write_timeout(Some(TIME))?;
        let mut data = Vec::new();
        let mut b = [0; 2048];
        let at = loop {
            if let Some(at) = data.windows(4).position(|w| w == b"\r\n\r\n") {
                break at;
            }
            if data.len() > MAX_HEAD {
                return Err(bad("headers too long"));
            }
            match read(&mut stream, end, &mut b)? {
                0 => return Err(io::ErrorKind::UnexpectedEof.into()),
                n => data.extend_from_slice(&b[..n]),
            }
        };
        let (method, path, headers) = parse(&data[..at])?;
        Ok(Request { method, path, headers, rest: data.split_off(at + 4), stream, end })
    }

    /// `None` if it is missing or repeated.
    pub fn header(&self, name: &str) -> Option<&str> {
        let mut all = self.headers.iter().filter(|h| h.0 == name);
        let first = all.next()?;
        all.next().is_none().then_some(&first.1)
    }

    /// `None` if it does not declare its size or it is over `max`.
    pub fn body(&mut self, max: usize) -> io::Result<Option<Vec<u8>>> {
        let digits = self.header("content-length").filter(|v| v.bytes().all(|b| b.is_ascii_digit()));
        let Some(len) = digits.and_then(|v| v.parse().ok()).filter(|n| *n <= max) else { return Ok(None) };
        let mut out = std::mem::take(&mut self.rest);
        out.truncate(len);
        let mut b = [0; 8192];
        while out.len() < len {
            let n = (len - out.len()).min(b.len());
            match read(&mut self.stream, self.end, &mut b[..n])? {
                0 => return Err(io::ErrorKind::UnexpectedEof.into()),
                n => out.extend_from_slice(&b[..n]),
            }
        }
        Ok(Some(out))
    }

    pub fn respond(mut self, code: u16, headers: &[(&str, &str)], body: &[u8]) -> io::Result<()> {
        let mut out = format!("HTTP/1.1 {code} \r\nConnection: close\r\nContent-Length: {}\r\n", body.len());
        for (k, v) in headers {
            out += &format!("{k}: {v}\r\n");
        }
        out += "\r\n";
        self.stream.write_all(&[out.as_bytes(), body].concat())?;
        self.stream.shutdown(Shutdown::Write)?;
        // Closing with unread data would reset the connection and lose the answer.
        let end = self.end.min(Instant::now() + Duration::from_secs(1));
        while read(&mut self.stream, end, &mut [0; 8192])? > 0 {}
        Ok(())
    }
}

/// On Linux every user can see the address, key included, in the browser's command line.
/// Without the system's table the key is the only check. Only established connections (01) count: once closed by the client, Linux lists them as root's.
#[cfg(target_os = "linux")]
fn same_user(peer: SocketAddr, local: SocketAddr) -> bool {
    use std::{fs, os::unix::fs::MetadataExt};
    let hex = |a: SocketAddr| match a {
        SocketAddr::V4(a) => format!("{:08X}:{:04X}", u32::from_ne_bytes(a.ip().octets()), a.port()),
        SocketAddr::V6(_) => String::new(),
    };
    let (Ok(mut table), Ok(me)) = (fs::read_to_string("/proc/net/tcp"), fs::metadata("/proc/self")) else { return true };
    // A client may reach an IPv4 address through an IPv6 socket, listed as ::ffff:127.0.0.1.
    table += &fs::read_to_string("/proc/net/tcp6").unwrap_or_default();
    let (from, to) = (hex(peer), hex(local));
    let uid = table.lines().map(|l| l.split_whitespace().collect::<Vec<_>>()).find(|f| f.len() > 7 && f[3] == "01" && f[1].ends_with(&from) && f[2].ends_with(&to)).and_then(|f| f[7].parse::<u32>().ok());
    uid.is_some_and(|u| u == me.uid() || u == 0)
}

#[cfg(not(target_os = "linux"))]
fn same_user(_: SocketAddr, _: SocketAddr) -> bool {
    true
}

pub fn bind() -> io::Result<TcpListener> {
    TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
}

/// One thread per connection: an order to a sleeping device takes a while and must not stop the rest.
pub fn serve(listener: TcpListener, handle: impl Fn(Request) + Send + Sync + 'static) {
    let handle = Arc::new(handle);
    loop {
        let Ok((stream, peer)) = listener.accept() else {
            // Out of file descriptors, for example.
            thread::sleep(Duration::from_millis(100));
            continue;
        };
        if Arc::strong_count(&handle) > MAX_CONNECTIONS || !stream.local_addr().is_ok_and(|l| same_user(peer, l)) {
            continue;
        }
        let handle = handle.clone();
        // If the thread cannot be created, the connection is closed.
        let _ = thread::Builder::new().spawn(move || {
            if let Ok(r) = Request::read(stream) {
                handle(r);
            }
        });
    }
}

#[cfg(test)]
#[expect(clippy::disallowed_methods)]
mod tests {
    use super::*;

    #[test]
    fn heads() {
        let (m, p, h) = parse(b"POST /api/set HTTP/1.1\r\nHost: a:1\r\nX:  b ").unwrap();
        assert_eq!((m.as_str(), p.as_str(), h), ("POST", "/api/set", vec![("host".into(), "a:1".into()), ("x".into(), "b".into())]));
        for b in ["", "GET /", "GET  / HTTP/1.1", "GET / HTTP/1.0", "GET / HTTP/1.1 x", "GET / HTTP/1.1\r\nHost", "GET / HTTP/1.1\r\nHost : a", "GET / HTTP/1.1\r\n folded: a", "GET / HTTP/1.1\r\n: a", "GET /\u{f1} HTTP/1.1"] {
            assert!(parse(b.as_bytes()).is_err(), "{b}");
        }
    }

    #[test]
    fn hostile_clients() {
        let l = bind().unwrap();
        let addr = l.local_addr().unwrap();
        thread::spawn(|| serve(l, |mut r| {
            let code = if matches!(r.body(4), Ok(Some(_))) { 200 } else { 413 };
            let _ = r.respond(code, &[], b"x");
        }));
        let ask = |text: &str| {
            let mut s = TcpStream::connect(addr).unwrap();
            s.write_all(text.as_bytes()).unwrap();
            let mut out = String::new();
            let _ = s.read_to_string(&mut out);
            out.get(9..12).unwrap_or_default().to_string()
        };
        // Neither the declared size nor an idle client may stop the service.
        let _idle: Vec<_> = (0..8).map(|_| TcpStream::connect(addr).unwrap()).collect();
        for n in ["18446744073709551615", "9223372036854775000", "5", "-1", "+1", "", "x"] {
            assert_eq!(ask(&format!("POST / HTTP/1.1\r\nContent-Length: {n}\r\n\r\n")), "413", "{n}");
        }
        assert_eq!(ask("POST / HTTP/1.1\r\nContent-Length: 4\r\n\r\nabcd"), "200");
        assert_eq!(ask("POST / HTTP/1.1\r\nContent-Length: 1\r\nContent-Length: 2\r\n\r\nab"), "413");
        assert_eq!(ask("no\r\n\r\n"), "");
    }
}
