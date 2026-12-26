// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! Asks GitHub which versions there are, only if the user turned it on. It downloads and installs nothing.

use crate::ask;
use serde::Serialize;
use serde_json::Value;
use std::{path::PathBuf, process::Command, time::Duration};

const RELEASES: &str = "https://api.github.com/repos/IvelianK/AllPeripheral/releases?per_page=20";
const PAGE: &str = "https://github.com/IvelianK/AllPeripheral/releases/tag/";

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Update {
    pub version: String,
    pub url: String,
}

/// Part of a pre-release, ordered as semantic versioning says: numbers before words.
#[derive(PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Part {
    Number(u64),
    Word(String),
}

/// Compares as semantic versioning says. A pre-release goes before its version.
fn version(s: &str) -> Option<([u64; 3], bool, Vec<Part>)> {
    let (core, pre) = s.split_once('-').map_or((s, None), |(c, p)| (c, Some(p)));
    let mut numbers = core.split('.').map(|n| n.parse().ok());
    let core = [numbers.next()??, numbers.next()??, numbers.next()??];
    let word = |p: &str| (!p.is_empty() && p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')).then(|| p.parse().map_or_else(|_| Part::Word(p.into()), Part::Number));
    let parts = pre.map_or(Some(vec![]), |p| p.split('.').map(word).collect())?;
    numbers.next().is_none().then_some((core, pre.is_none(), parts))
}

/// The newest one after `current`. Pre-releases only count for whoever already uses one.
fn newest(releases: &Value, current: &str) -> Option<Update> {
    let mine = version(current)?;
    let all = releases.as_array()?.iter().filter(|r| r["draft"] != true).filter_map(|r| {
        let v = r["tag_name"].as_str()?.strip_prefix('v')?;
        Some((version(v)?, v))
    });
    let (_, v) = all.filter(|(v, _)| *v > mine && (v.1 || !mine.1)).max()?;
    // The address is built here, not taken from the answer.
    Some(Update { version: v.into(), url: format!("{PAGE}v{v}") })
}

/// Windows, macOS and nearly every Linux bring `curl`, with the certificates and the proxy of the system.
pub fn check() -> Result<Option<Update>, String> {
    let curl = if cfg!(windows) { PathBuf::from(std::env::var_os("SystemRoot").unwrap_or("C:\\Windows".into())).join("System32\\curl.exe") } else { "curl".into() };
    let mut c = Command::new(curl);
    c.args(["-q", "--silent", "--show-error", "--fail", "--proto", "=https", "--max-time", "20", "--max-filesize", "8000000", "--user-agent", "AllPeripheral", RELEASES]);
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::os::windows::process::CommandExt::creation_flags(&mut c, CREATE_NO_WINDOW);
    }
    // Older versions of `curl` ignore its size limit when the server does not say the length.
    let out = ask::output(&mut c, Duration::from_secs(30), 8_000_000).map_err(|e| format!("curl: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().into());
    }
    let releases: Value = serde_json::from_slice(&out.stdout).map_err(|e| e.to_string())?;
    if !releases.is_array() {
        return Err("unexpected answer".into());
    }
    Ok(newest(&releases, env!("CARGO_PKG_VERSION")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn order_of_versions() {
        let order = ["0.1.0-alpha.2", "0.1.0-alpha.10", "0.1.0-alpha.beta", "0.1.0-beta", "0.1.0-beta.1", "0.1.0", "0.1.1-alpha.1", "0.2.0", "0.10.0", "1.0.0"];
        assert!(order.windows(2).all(|w| version(w[0]).unwrap() < version(w[1]).unwrap()));
        for bad in ["", "1", "1.2", "1.2.3.4", "1.2.x", "1.2.3-", "1.2.3-a..b", "1.2.3-a/../b", "1.2.3-a b"] {
            assert_eq!(version(bad), None, "{bad}");
        }
        assert!(version(env!("CARGO_PKG_VERSION")).is_some());
    }

    #[test]
    fn newest_release() {
        let r = |tags: &[&str]| tags.iter().map(|t| json!({"tag_name": t})).collect::<Value>();
        let get = |tags: &[&str], mine| newest(&r(tags), mine).map(|u| u.version);
        assert_eq!(get(&["v0.1.0-alpha.3", "v0.1.0-alpha.2"], "0.1.0-alpha.2"), Some("0.1.0-alpha.3".into()));
        assert_eq!(get(&["v0.1.0-alpha.2"], "0.1.0-alpha.2"), None);
        // A stable one does not go to a pre-release, and a pre-release goes to the stable one.
        assert_eq!(get(&["v0.2.0-beta.1", "v0.1.0"], "0.1.0"), None);
        assert_eq!(get(&["v0.1.0", "v0.1.0-beta.1"], "0.1.0-alpha.2"), Some("0.1.0".into()));
        assert_eq!(get(&["nightly", "v9.9.9/../../evil"], "0.1.0"), None);
        assert_eq!(newest(&json!([{"tag_name": "v2.0.0", "draft": true}]), "0.1.0"), None);
        assert_eq!(newest(&json!({"message": "rate limit"}), "0.1.0"), None);
        assert_eq!(newest(&r(&["v1.0.0"]), "0.1.0").unwrap().url, format!("{PAGE}v1.0.0"));
    }

    /// Goes online: `cargo test -- --ignored real_check`.
    #[test]
    #[ignore]
    fn real_check() {
        println!("{:?}", check().unwrap());
    }
}
