// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! Asks another program something, without trusting it to end or to say little.

use std::{io::{Error, ErrorKind, Read, Result}, process::{Command, Output, Stdio}, sync::mpsc::{Receiver, channel}, thread, time::{Duration, Instant}};

/// Past `limit`, or `most` bytes, it is stopped and that is an error.
pub fn output(c: &mut Command, limit: Duration, most: u64) -> Result<Output> {
    let end = Instant::now() + limit;
    let left = || end.saturating_duration_since(Instant::now());
    let mut child = c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    let (out, err) = (read(child.stdout.take(), most), read(child.stderr.take(), most));
    let r = (|| {
        let get = |from: Receiver<Result<Vec<u8>>>| from.recv_timeout(left()).unwrap_or(Err(ErrorKind::TimedOut.into()));
        let (stdout, stderr) = (get(out)?, get(err)?);
        loop {
            if let Some(status) = child.try_wait()? {
                return Ok(Output { status, stdout, stderr });
            }
            if left().is_zero() {
                return Err(ErrorKind::TimedOut.into());
            }
            thread::sleep(Duration::from_millis(1));
        }
    })();
    if r.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    r
}

fn read(pipe: Option<impl Read + Send + 'static>, most: u64) -> Receiver<Result<Vec<u8>>> {
    let (tx, rx) = channel();
    thread::spawn(move || {
        let mut all = vec![];
        let r = pipe.map_or(Ok(0), |p| p.take(most + 1).read_to_end(&mut all));
        let _ = tx.send(r.and_then(|n| if n as u64 > most { Err(Error::other("the answer is too long")) } else { Ok(all) }));
    });
    rx
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn it_always_ends() {
        let sh = |script: &str, most| output(Command::new("sh").args(["-c", script]), Duration::from_millis(1500), most);
        let start = Instant::now();
        let r = sh("echo yes; echo no >&2; exit 3", 4).unwrap();
        assert_eq!((r.status.code(), &r.stdout[..], &r.stderr[..]), (Some(3), &b"yes\n"[..], &b"no\n"[..]));
        assert_eq!(sh("echo long", 4).unwrap_err().to_string(), "the answer is too long");
        assert!(sh("exec yes", 1000).is_err(), "it never stops talking");
        assert!(start.elapsed() < Duration::from_millis(1400));
        for silent in ["exec sleep 60", "exec sleep 60 >&- 2>&-", "sleep 60"] {
            assert_eq!(sh(silent, 4).unwrap_err().kind(), ErrorKind::TimedOut, "{silent}");
        }
        assert!(start.elapsed() < Duration::from_secs(20));
        assert_eq!(output(&mut Command::new("/nowhere"), Duration::from_secs(1), 4).unwrap_err().kind(), ErrorKind::NotFound);
    }
}
