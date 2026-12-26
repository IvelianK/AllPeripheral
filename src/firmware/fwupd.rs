// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! fwupd, the updater most Linux distributions bring. The list comes from its service; its own command downloads and installs.

use super::lock;
use crate::device::{Result, invalid};
use serde_json::{Value, json};
use std::{collections::HashMap, process::{Command, Stdio}, sync::{Arc, Mutex}, thread, time::Duration};
use zbus::{Connection, connection, OwnedVariant, Proxy, block_on, proxy::{Builder, CacheProperties}};

const NAME: &str = "org.freedesktop.fwupd";
/// `FwupdDeviceFlags`.
const INTERNAL: u64 = 1;
const UPDATABLE: u64 = 1 << 1;
const REQUIRE_AC: u64 = 1 << 3;
const LOCKED: u64 = 1 << 4;
/// What the daemon answers when it does not know the battery.
const NO_BATTERY: u32 = 101;

type Dict = HashMap<String, OwnedVariant>;
type Shared = Arc<Mutex<Fwupd>>;

#[derive(Default)]
pub struct Fwupd {
    /// `None` until it is asked for.
    devices: Option<Vec<Device>>,
    busy: bool,
    /// The section was turned off meanwhile.
    stale: bool,
    error: Option<String>,
    /// The device being updated, what the daemon is doing and how far it is.
    now: Option<(String, u32, u32)>,
    done: Option<Done>,
}

impl Fwupd {
    pub fn writing(&self) -> bool {
        self.now.is_some()
    }
}

struct Done {
    name: String,
    from: String,
    to: Option<String>,
    error: Option<String>,
}

#[derive(Debug, PartialEq, Default, Clone)]
struct Device {
    id: String,
    name: String,
    vendor: String,
    version: String,
    can: bool,
    ac: bool,
    battery: Option<u32>,
    least: Option<u32>,
    why: String,
    new: Option<Release>,
}

#[derive(Debug, PartialEq, Default, Clone)]
struct Release {
    version: String,
    summary: String,
    message: String,
    url: String,
    seconds: u32,
}

fn text(d: &Dict, key: &str) -> String {
    d.get(key).and_then(|v| <&str>::try_from(v).ok()).unwrap_or_default().trim().into()
}

fn number(d: &Dict, key: &str) -> Option<u32> {
    d.get(key).and_then(|v| u32::try_from(v).ok())
}

fn device(d: &Dict) -> Option<Device> {
    let flags = d.get("Flags").and_then(|v| u64::try_from(v).ok()).unwrap_or(0);
    let id = text(d, "DeviceId");
    // The parts of the computer itself have their own updater, and more can go wrong.
    (flags & INTERNAL == 0 && valid(&id)).then(|| Device {
        id,
        name: text(d, "Name"),
        vendor: text(d, "Vendor"),
        version: text(d, "Version"),
        can: flags & UPDATABLE != 0 && flags & LOCKED == 0,
        ac: flags & REQUIRE_AC != 0,
        battery: number(d, "BatteryLevel").filter(|n| *n < NO_BATTERY),
        least: number(d, "BatteryThreshold").filter(|n| *n < NO_BATTERY),
        why: text(d, "UpdateError"),
        new: None,
    })
}

/// A page from the metadata only becomes a link if it is one.
fn release(d: &Dict) -> Option<Release> {
    let version = text(d, "Version");
    (!version.is_empty()).then(|| Release {
        version,
        summary: text(d, "Summary"),
        message: text(d, "UpdateMessage"),
        url: Some(text(d, "Homepage")).filter(|u| u.starts_with("https://")).unwrap_or_default(),
        seconds: number(d, "InstallDuration").unwrap_or(0),
    })
}

/// They are SHA-1 hashes.
fn valid(id: &str) -> bool {
    id.len() == 40 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

/// It goes into a command: nothing that could be read as an option.
fn plain(version: &str) -> bool {
    version.len() <= 64 && version.starts_with(|c: char| c.is_ascii_alphanumeric()) && version.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-+~:".contains(&b))
}

impl Device {
    fn ready(&self) -> bool {
        self.can && self.new.as_ref().is_some_and(|n| plain(&n.version)) && !matches!((self.battery, self.least), (Some(b), Some(l)) if b < l)
    }

    /// Name, installed version and offered version: what the user confirms.
    fn offer(&self) -> Option<[&str; 3]> {
        Some([&self.name, &self.version, &self.new.as_ref()?.version])
    }

    fn view(&self) -> Value {
        let new = self.new.as_ref().map(|r| json!({ "version": r.version, "summary": r.summary, "message": r.message, "url": r.url, "minutes": r.seconds.div_ceil(60) }));
        json!({ "id": self.id, "name": self.name, "vendor": self.vendor, "version": self.version, "can": self.can, "ac": self.ac, "battery": self.battery, "least": self.least, "why": self.why, "new": new, "ready": self.ready() })
    }
}

impl Fwupd {
    pub fn view(&self) -> Value {
        json!({
            "devices": self.devices.as_ref().map(|all| all.iter().map(Device::view).collect::<Vec<_>>()),
            "busy": self.busy, "error": self.error,
            "now": self.now.as_ref().map(|(name, status, percent)| json!({ "name": name, "status": status, "percent": (1..=100).contains(percent).then_some(percent) })),
            "done": self.done.as_ref().map(|d| json!({ "name": d.name, "from": d.from, "to": d.to, "error": d.error })),
        })
    }

    fn start(&mut self) -> Result<()> {
        if self.busy {
            return invalid("fwupd is already working");
        }
        (self.busy, self.stale, self.error, self.done) = (true, false, None, None);
        Ok(())
    }
}

/// What is under way still reports when it ends.
pub fn forget(shared: &Shared) {
    let mut f = lock(shared);
    if f.busy {
        f.stale = true;
    } else {
        *f = Fwupd::default();
    }
}

/// Without a limit, a service that stops answering would leave every device alone for good.
async fn system() -> zbus::Result<Connection> {
    connection::Builder::system().method_timeout(Duration::from_secs(60)).build().await
}

async fn proxy(c: &Connection) -> zbus::Result<Proxy<'static>> {
    // The progress is read as it is, not as it was.
    Builder::new(c).destination(NAME).path("/").interface(NAME).cache_properties(CacheProperties::No).build().await
}

fn list() -> std::result::Result<Vec<Device>, String> {
    block_on(async {
        let c = system().await?;
        let p = proxy(&c).await?;
        let all: Vec<Dict> = p.call_method("GetDevices", &()).await?.body().deserialize()?;
        let mut out: Vec<Device> = all.iter().filter_map(device).collect();
        for d in out.iter_mut().filter(|d| d.can) {
            // It answers with an error when there is nothing newer. The best one goes first.
            if let Ok(m) = p.call_method("GetUpgrades", &(&d.id,)).await {
                d.new = m.body().deserialize::<Vec<Dict>>()?.first().and_then(release);
            }
        }
        zbus::Result::Ok(out)
    })
    .map_err(|e| if e.to_string().contains("ServiceUnknown") { "fwupd is not installed".into() } else { format!("fwupd: {e}") })
}

/// No questions: they were asked in the page. Its own safety checks stay on.
fn command(args: &[&str]) -> Command {
    let mut c = Command::new("fwupdmgr");
    // `install` takes its first argument as a file if there is one with that name in the folder.
    c.args(args).current_dir("/").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    c
}

/// Runs it to the end, calling `tick` twice a second.
fn run(mut c: Command, mut tick: impl FnMut()) -> std::result::Result<(), String> {
    let mut child = c.spawn().map_err(|e| format!("fwupdmgr: {e}"))?;
    let mut errors = child.stderr.take();
    let reader = thread::spawn(move || {
        let mut s = vec![];
        let _ = errors.as_mut().map(|e| std::io::Read::read_to_end(e, &mut s));
        String::from_utf8_lossy(&s).into_owned()
    });
    let status = loop {
        match child.try_wait().map_err(|e| format!("fwupdmgr: {e}"))? {
            Some(s) => break s,
            None => {
                tick();
                thread::sleep(Duration::from_millis(500));
            }
        }
    };
    let said = reader.join().unwrap_or_default();
    // 2 is "nothing to do".
    if status.success() || status.code() == Some(2) {
        return Ok(());
    }
    Err(said.lines().map(str::trim).rfind(|l| !l.is_empty()).map_or_else(|| format!("fwupdmgr: {status}"), str::to_string))
}

fn finish(shared: &Shared, f: impl FnOnce(&mut Fwupd)) {
    let mut s = lock(shared);
    if s.stale {
        *s = Fwupd::default();
        return;
    }
    s.busy = false;
    s.now = None;
    f(&mut s);
}

/// Downloads the list of what is published, if the one there is is old, and compares.
pub fn check(shared: &Shared) -> Result<()> {
    lock(shared).start()?;
    let shared = shared.clone();
    thread::spawn(move || {
        // With `--json` it does not send the reports of past updates.
        let fresh = run(command(&["refresh", "--json", "--no-remote-check"]), || {});
        let all = list();
        finish(&shared, |f| match all {
            Ok(all) => (f.devices, f.error) = (Some(all), fresh.err()),
            Err(e) => (f.devices, f.error) = (None, Some(e)),
        });
    });
    Ok(())
}

/// The confirmed device, if it can still be updated and nothing the user saw has changed.
fn confirmed(all: &[Device], id: &str, offer: [&str; 3]) -> Option<Device> {
    all.iter().find(|d| d.id == id && valid(id) && d.ready() && d.offer() == Some(offer)).cloned()
}

/// Only that version of that device: `update` would take whichever is the newest by then.
fn order<'a>(d: &'a Device, version: &'a str) -> [&'a str; 7] {
    ["install", &d.id, version, "--assume-yes", "--no-unreported-check", "--no-remote-check", "--no-reboot-check"]
}

/// Until 1.8 `install` only took files. If it does not say its version, the command will complain by itself.
fn old(version: &str) -> bool {
    let mut n = version.split('.').map(|n| n.parse::<u32>());
    matches!((n.next(), n.next()), (Some(Ok(major)), Some(Ok(minor))) if (major, minor) < (1, 8))
}

/// `offer` is what the user confirmed in the page: the name, the installed version and the new one.
pub fn install(shared: &Shared, id: &str, offer: [&str; 3]) -> Result<()> {
    let mut f = lock(shared);
    let Some(d) = confirmed(f.devices.as_deref().unwrap_or_default(), id, offer) else { return invalid("that update is not available") };
    f.start()?;
    f.now = Some((d.name.clone(), 0, 0));
    drop(f);
    let version = offer[2].to_string();
    let shared = shared.clone();
    thread::spawn(move || {
        let link = block_on(async {
            let c = system().await?;
            proxy(&c).await
        }).ok();
        let daemon = link.as_ref().and_then(|p| block_on(p.get_property::<String>("DaemonVersion")).ok()).unwrap_or_default();
        // The list may be from a while ago.
        let fresh = list();
        let problem = match &fresh {
            Err(e) => Some(e.clone()),
            Ok(_) if old(&daemon) => Some("it needs fwupd 1.8 or newer".into()),
            Ok(all) if confirmed(all, &d.id, [&d.name, &d.version, &version]).is_none() => Some("it is no longer what you confirmed. Nothing was installed: look at the list again".into()),
            Ok(_) => None,
        };
        if let Some(error) = problem {
            return finish(&shared, |f| {
                f.done = Some(Done { name: d.name, from: d.version, to: None, error: Some(error) });
                f.devices = fresh.ok();
            });
        }
        let result = run(command(&order(&d, &version)), || {
            let Some(p) = &link else { return };
            let read = |name| block_on(p.get_property::<u32>(name)).unwrap_or(0);
            let (status, percent) = (read("Status"), read("Percentage"));
            if let Some(now) = &mut lock(&shared).now {
                (now.1, now.2) = (status, percent);
            }
        });
        // It may take a moment to come back.
        let mut all = list();
        for _ in 0..10 {
            if result.is_err() || all.as_ref().is_ok_and(|a| a.iter().any(|x| x.id == d.id)) {
                break;
            }
            thread::sleep(Duration::from_secs(1));
            all = list();
        }
        let to = all.as_ref().ok().and_then(|a| a.iter().find(|x| x.id == d.id)).map(|x| x.version.clone());
        finish(&shared, |f| {
            f.done = Some(Done { name: d.name, from: d.version, to, error: result.err() });
            match all {
                Ok(all) => f.devices = Some(all),
                Err(e) => f.error = Some(e),
            }
        });
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::Variant;

    const ID: &str = "362301da643102b9f38477387e2193e57abaa590";

    fn dict(all: Vec<(&str, Variant<'static>)>) -> Dict {
        all.into_iter().map(|(k, v)| (k.to_string(), OwnedVariant::try_from(v).unwrap())).collect()
    }

    #[test]
    fn devices_as_the_service_gives_them() {
        let base = |flags: u64| vec![("DeviceId", Variant::from(ID)), ("Name", "Unifying Receiver".into()), ("Vendor", "Logitech, Inc.".into()), ("Version", "RQR12.05_B0028".into()), ("Flags", flags.into()), ("BatteryLevel", 101u32.into())];
        let mut d = device(&dict(base(UPDATABLE))).unwrap();
        assert_eq!((d.name.as_str(), d.version.as_str(), d.can, d.battery), ("Unifying Receiver", "RQR12.05_B0028", true, None));
        assert!(!d.ready());
        d.new = release(&dict(vec![("Version", "RQR12.11_B0032".into()), ("Homepage", "javascript:alert(1)".into()), ("InstallDuration", 61u32.into())]));
        assert!(d.ready());
        assert_eq!((d.view()["new"]["minutes"].as_u64(), d.view()["new"]["url"].as_str()), (Some(2), Some("")));
        (d.battery, d.least) = (Some(20), Some(30));
        assert!(!d.ready());
        assert!(device(&dict(base(UPDATABLE | INTERNAL))).is_none(), "the BIOS is not ours");
        assert!(!device(&dict(base(UPDATABLE | LOCKED))).unwrap().can);
        assert!(device(&dict(vec![("DeviceId", "--force".into())])).is_none() && device(&Dict::new()).is_none());
        // Of another type: as if it were not there.
        assert!(device(&dict(vec![("DeviceId", ID.into()), ("Name", 3u32.into()), ("Flags", "x".into())])).unwrap().name.is_empty());
    }

    fn offered(version: &str) -> Device {
        Device { id: ID.into(), name: "Mouse".into(), version: "1".into(), can: true, new: Some(Release { version: version.into(), ..Default::default() }), ..Default::default() }
    }

    #[test]
    fn only_what_was_confirmed_is_installed() {
        let shared: Shared = Arc::new(Mutex::new(Fwupd { devices: Some(vec![offered("2")]), ..Default::default() }));
        for (id, offer) in [(ID, ["Mouse", "1", "3"]), (ID, ["Mouse", "0", "2"]), (ID, ["Other", "1", "2"]), ("", ["Mouse", "1", "2"]), ("--help", ["Mouse", "1", "2"])] {
            assert!(install(&shared, id, offer).is_err(), "{id} {offer:?}");
        }
        lock(&shared).busy = true;
        assert!(install(&shared, ID, ["Mouse", "1", "2"]).is_err() && check(&shared).is_err());
        forget(&shared);
        finish(&shared, |_| panic!("it was turned off"));
        assert!(!lock(&shared).busy && lock(&shared).devices.is_none());
    }

    #[test]
    fn what_changes_after_confirming_stops_it() {
        let offer = ["Mouse", "1", "2"];
        assert_eq!(confirmed(&[offered("2")], ID, offer), Some(offered("2")));
        assert_eq!(confirmed(&[offered("3")], ID, offer), None, "a newer one was published");
        assert_eq!(confirmed(&[Device { version: "2".into(), new: None, ..offered("2") }], ID, offer), None, "already updated");
        assert_eq!(confirmed(&[Device { name: "Other".into(), ..offered("2") }], ID, offer), None);
        assert_eq!(confirmed(&[Device { can: false, ..offered("2") }], ID, offer), None);
        assert_eq!(confirmed(&[], ID, offer), None, "unplugged");
    }

    #[test]
    fn the_order_names_the_version_and_nothing_passes_for_an_option() {
        assert_eq!(order(&offered("RQR12.11_B0032"), "RQR12.11_B0032")[..3], ["install", ID, "RQR12.11_B0032"]);
        for good in ["RQR12.11_B0032", "1.2.3", "0x0105", "1:2.0~rc1+git-3"] {
            assert!(offered(good).ready(), "{good}");
        }
        for bad in ["", "-1", "--force", "1 2", "1\n2", "1;2", "../x", "1/2", "\u{e9}1", &"1".repeat(65)] {
            assert!(!offered(bad).ready(), "{bad}");
        }
        assert!(old("1.7.9") && !old("1.8.0") && !old("2.0.8") && !old("") && !old("x"));
    }

    #[test]
    fn what_the_command_answers() {
        let sh = |script: &str| {
            let mut c = Command::new("sh");
            c.args(["-c", script]).stderr(Stdio::piped());
            run(c, || {})
        };
        assert_eq!(sh("exit 0"), Ok(()));
        assert_eq!(sh("echo nothing >&2; exit 2"), Ok(()));
        assert_eq!(sh("echo one >&2; echo 'not authorized' >&2; echo >&2; exit 1"), Err("not authorized".into()));
        assert!(sh("exit 3").unwrap_err().contains('3'));
    }

    /// Asks the real service: `cargo test -- --ignored real_list`.
    #[test]
    #[ignore]
    fn real_list() {
        println!("{:#?}", list());
    }
}
