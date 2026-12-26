// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! Cameras through V4L2. Asking a node for its controls does not start it, and other programs keep using it.

use super::*;
use std::{fs, io, os::{fd::AsRawFd, unix::fs::OpenOptionsExt}, path::{Path, PathBuf}};

#[repr(C)]
struct Query {
    id: u32,
    kind: u32,
    name: [u8; 32],
    min: i32,
    max: i32,
    step: i32,
    default: i32,
    flags: u32,
    reserved: [u32; 2],
}

#[repr(C)]
struct Item {
    id: u32,
    index: u32,
    /// The name, or the number in menus of numbers. The structure of the kernel is packed.
    name: [u8; 32],
    reserved: u32,
}

#[repr(C)]
struct Level {
    id: u32,
    value: i32,
}

#[repr(C)]
struct Capability {
    names: [u8; 80],
    version: u32,
    capabilities: u32,
    device: u32,
    reserved: [u32; 3],
}

#[repr(C)]
struct Extension {
    unit: u8,
    selector: u8,
    query: u8,
    size: u16,
    data: *mut u8,
}

const fn code<T>(direction: u32, kind: u8, n: u8) -> u32 {
    direction << 30 | (size_of::<T>() as u32) << 16 | (kind as u32) << 8 | n as u32
}
const QUERYCAP: u32 = code::<Capability>(2, b'V', 0);
const G_CTRL: u32 = code::<Level>(3, b'V', 27);
const S_CTRL: u32 = code::<Level>(3, b'V', 28);
const QUERYCTRL: u32 = code::<Query>(3, b'V', 36);
const QUERYMENU: u32 = code::<Item>(3, b'V', 37);
const CTRL_QUERY: u32 = code::<Extension>(3, b'u', 0x21);

const NEXT: u32 = 0x8000_0000;
/// Disabled, only for reading, or only for writing.
const USELESS: u32 = 0x1 | 0x4 | 0x40;
const SET_CUR: u8 = 0x01;
const GET_CUR: u8 = 0x81;
const GET_LEN: u8 = 0x85;

const EXPOSURE_AUTO: u32 = 0x9a0901;
/// Its number, that of its automatic mode, and its unit.
const CONTROLS: &[(&str, u32, u32, &str)] = &[
    ("exposure", 0x9a0902, EXPOSURE_AUTO, "100us"), ("iris", 0x9a0911, 0, ""), ("gain", 0x980913, 0x980912, ""), ("backlight", 0x98091c, 0, ""), ("exposure_priority", 0x9a0903, 0, ""), ("flicker", 0x980918, 0, ""),
    ("brightness", 0x980900, 0, ""), ("contrast", 0x980901, 0, ""), ("saturation", 0x980902, 0, ""), ("white", 0x98091a, 0x98090c, "K"), ("red", 0x98090e, 0, ""), ("blue", 0x98090f, 0, ""),
    ("hue", 0x980903, 0x980919, ""), ("gamma", 0x980910, 0, ""), ("sharpness", 0x98091b, 0, ""),
    ("focus", 0x9a090a, 0x9a090c, ""), ("zoom", 0x9a090d, 0, ""), ("pan", 0x9a0908, 0, "arcsec"), ("tilt", 0x9a0909, 0, "arcsec"), ("mirror", 0x980914, 0, ""), ("flip", 0x980915, 0, ""),
];

fn ioctl<T>(f: &fs::File, code: u32, arg: &mut T) -> Result<()> {
    loop {
        // SAFETY: every code carries the size of its structure, and `arg` is that structure.
        if unsafe { libc::ioctl(f.as_raw_fd(), code as _, arg as *mut T) } >= 0 {
            return Ok(());
        }
        let e = io::Error::last_os_error();
        match e.raw_os_error() {
            Some(libc::EINTR) => {}
            Some(libc::EBUSY) => return Err(Error::Busy("the program that uses the camera does not let it change".into())),
            Some(libc::ENODEV) => return Err(Error::Offline),
            Some(libc::EINVAL | libc::ERANGE | libc::EPIPE | libc::EILSEQ | libc::EIO) => return Err(Error::Rejected(e.to_string())),
            _ => return Err(Error::Io(e.to_string())),
        }
    }
}

fn line(p: PathBuf) -> Option<String> {
    Some(fs::read_to_string(p).ok()?.trim().to_string())
}

/// The folder of the USB device of a node. Its own is that of the interface.
fn usb(node: &Path) -> PathBuf {
    node.join("device/..")
}

pub fn list() -> Result<Vec<Found>> {
    // Opening a node wakes the camera up: each one is only asked once while it is there.
    static ASKED: Mutex<Vec<(Found, bool)>> = Mutex::new(vec![]);
    let mut asked = lock(&ASKED);
    let all = scan(Path::new("/sys/class/video4linux"));
    asked.retain(|(f, _)| all.contains(f));
    Ok(all.into_iter().filter(|f| {
        if let Some((_, yes)) = asked.iter().find(|(a, _)| a == f) {
            return *yes;
        }
        // The ones that cannot be asked are left in, to say why.
        let Ok(yes) = captures(&f.path) else { return true };
        asked.push((f.clone(), yes));
        yes
    }).collect())
}

/// The second node of each camera only carries metadata.
pub(super) fn scan(root: &Path) -> Vec<Found> {
    let Ok(dir) = fs::read_dir(root) else { return vec![] };
    dir.flatten().filter_map(|e| {
        let (file, at) = (e.file_name().into_string().ok()?, e.path());
        if !file.starts_with("video") || line(at.join("index")).is_some_and(|i| i != "0") {
            return None;
        }
        let hex = |f: &str| u16::from_str_radix(&line(usb(&at).join(f))?, 16).ok();
        let name = line(at.join("name")).filter(|n| !n.is_empty()).unwrap_or_else(|| file.clone());
        // "BRIO: BRIO" and cut short: the one of the USB device is whole.
        let name = line(usb(&at).join("product")).filter(|p| !p.is_empty()).unwrap_or(name);
        Some(Found { name, path: format!("/dev/{file}"), id: hex("idVendor").zip(hex("idProduct")) })
    }).collect()
}

/// TV cards and encoders also have nodes.
fn captures(path: &str) -> io::Result<bool> {
    let mut c = Capability { names: [0; 80], version: 0, capabilities: 0, device: 0, reserved: [0; 3] };
    let f = file(path)?;
    Ok(ioctl(&f, QUERYCAP, &mut c).is_ok() && captures_video(if c.capabilities & NEXT != 0 { c.device } else { c.capabilities }))
}

/// Capture, and neither an encoder nor a tuner.
pub(super) fn captures_video(caps: u32) -> bool {
    const TUNER: u32 = 0x1_0000;
    caps & 0x1001 != 0 && caps & TUNER == 0
}

fn file(path: &str) -> io::Result<fs::File> {
    fs::OpenOptions::new().read(true).write(true).custom_flags(libc::O_NONBLOCK).open(path)
}

pub fn open(f: &Found) -> Result<Box<dyn Port>> {
    let handle = file(&f.path).map_err(|e| match e.kind() {
        io::ErrorKind::PermissionDenied => Error::Busy(format!("your user has no permission to use {}", f.path)),
        io::ErrorKind::NotFound => Error::Offline,
        _ => Error::Io(e.to_string()),
    })?;
    let node = Path::new("/sys/class/video4linux").join(f.path.trim_start_matches("/dev/"));
    let units = if f.id.is_some() { units(&fs::read(usb(&node).join("descriptors")).unwrap_or_default()) } else { vec![] };
    Ok(Box::new(Device { file: handle, units }))
}

/// The extension units in the descriptors of a USB device: identifier and number.
pub(super) fn units(mut d: &[u8]) -> Vec<(u128, u8)> {
    let (mut out, mut control) = (vec![], false);
    while let [n, kind, ..] = d {
        let n = *n as usize;
        if n < 2 || n > d.len() {
            break;
        }
        let b = &d[..n];
        match kind {
            // Video, control.
            4 if n >= 9 => control = b[5..7] == [0x0e, 0x01],
            0x24 if control && n >= 20 && b[2] == 6 => {
                let g = &b[4..20];
                let mut g: [u8; 16] = g.try_into().unwrap();
                // The first three numbers go the other way round.
                g[..4].reverse();
                g[4..6].reverse();
                g[6..8].reverse();
                out.push((u128::from_be_bytes(g), b[3]));
            }
            _ => {}
        }
        d = &d[n..];
    }
    out
}

struct Device {
    file: fs::File,
    units: Vec<(u128, u8)>,
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b.split(|c| *c == 0).next().unwrap_or_default()).trim().to_string()
}

impl Device {
    fn queries(&self) -> Vec<Query> {
        let (mut out, mut id): (Vec<Query>, u32) = (vec![], 0);
        loop {
            let mut q = Query { id: id | NEXT, kind: 0, name: [0; 32], min: 0, max: 0, step: 0, default: 0, flags: 0, reserved: [0; 2] };
            // A driver that repeated itself would never end.
            if ioctl(&self.file, QUERYCTRL, &mut q).is_err() || q.id <= id {
                return out;
            }
            id = q.id;
            out.push(q);
        }
    }

    fn level(&self, id: u32) -> Option<i64> {
        let mut l = Level { id, value: 0 };
        ioctl(&self.file, G_CTRL, &mut l).ok().map(|()| l.value as i64)
    }

    fn set(&self, id: u32, value: i64) -> Result<()> {
        let value = i32::try_from(value).map_err(|_| Error::Invalid("the camera does not accept that value".into()))?;
        ioctl(&self.file, S_CTRL, &mut Level { id, value })
    }

    fn menu(&self, q: &Query) -> Vec<Opt> {
        (q.min.max(0)..=q.max.min(255)).filter_map(|i| {
            let mut m = Item { id: q.id, index: i as u32, name: [0; 32], reserved: 0 };
            // Menus have gaps.
            ioctl(&self.file, QUERYMENU, &mut m).ok()?;
            let label = if q.kind == 9 { i64::from_ne_bytes(m.name[..8].try_into().unwrap()).to_string() } else { text(&m.name) };
            Some(Opt { value: i as i64, label })
        }).collect()
    }

    /// Value of the automatic mode that this camera has, on or off.
    fn mode(&self, all: &[Query], auto: u32, on: bool) -> i64 {
        if auto != EXPOSURE_AUTO {
            return on as i64;
        }
        let has: Vec<i64> = all.iter().find(|q| q.id == auto).map(|q| self.menu(q)).unwrap_or_default().iter().map(|o| o.value).collect();
        exposure(&has, on)
    }

    fn xu(&self, unit: u128, selector: u8, query: u8, data: &mut [u8]) -> Result<()> {
        let Some((_, n)) = self.units.iter().find(|u| u.0 == unit) else { return Err(Error::Offline) };
        ioctl(&self.file, CTRL_QUERY, &mut Extension { unit: *n, selector, query, size: data.len() as u16, data: data.as_mut_ptr() })
    }
}

/// Modes: 0 all automatic, 1 manual, 2 only the iris, 3 only the time. Each camera has some of them.
pub(super) fn exposure(has: &[i64], on: bool) -> i64 {
    let order = if on { [3, 0] } else { [1, 2] };
    order.into_iter().find(|m| has.contains(m)).unwrap_or(order[0])
}

impl Port for Device {
    fn standard(&mut self) -> Vec<Control> {
        let all = self.queries();
        let find = |id: u32| all.iter().find(|q| q.id == id && q.flags & USELESS == 0);
        let mut used = vec![];
        let mut out: Vec<Control> = CONTROLS.iter().filter_map(|&(id, n, auto, unit)| {
            let q = find(n)?;
            let mut c = ranged(id, (q.min as i64, q.max as i64, q.step as i64), unit)?;
            used.push(n);
            (c.value, c.default) = (self.level(n), Some(q.default as i64));
            if let Some(a) = find(auto) {
                used.push(auto);
                c.auto = Some(self.level(a.id).is_some_and(|v| if auto == EXPOSURE_AUTO { v == 0 || v == 3 } else { v != 0 }));
            }
            Some(c)
        }).collect();
        // What each driver adds, with the name it gives it.
        for q in all.iter().filter(|q| q.flags & USELESS == 0 && !used.contains(&q.id)) {
            let kind = match q.kind {
                1 if q.min < q.max => Kind::Range { min: q.min as i64, max: q.max as i64, step: q.step.max(1) as i64, unit: "" },
                2 => Kind::Toggle,
                3 | 9 => Kind::Choice { options: self.menu(q) },
                4 => Kind::Press { options: vec![Opt { value: 0, label: "Run".into() }] },
                _ => continue,
            };
            let press = q.kind == 4;
            out.push(Control { id: format!("v4l2_{:x}", q.id), group: "Of this model", label: text(&q.name), help: "", kind, value: if press { None } else { self.level(q.id) }, default: (!press).then_some(q.default as i64), auto: None });
        }
        out
    }

    fn write(&mut self, id: &str, value: Option<i64>) -> Result<()> {
        if let Some(n) = id.strip_prefix("v4l2_").and_then(|n| u32::from_str_radix(n, 16).ok()) {
            return self.set(n, value.unwrap_or_default());
        }
        let Some(&(_, n, auto, _)) = CONTROLS.iter().find(|c| c.0 == id) else { return invalid("unknown control") };
        let all = self.queries();
        if all.iter().any(|q| q.id == auto && q.flags & USELESS == 0) {
            self.set(auto, self.mode(&all, auto, value.is_none()))?;
        }
        value.map_or(Ok(()), |v| self.set(n, v))
    }

    fn len(&mut self, unit: u128, selector: u8) -> Option<usize> {
        let mut b = [0; 2];
        self.xu(unit, selector, GET_LEN, &mut b).ok()?;
        Some(u16::from_le_bytes(b) as usize)
    }

    fn get(&mut self, unit: u128, selector: u8, len: usize) -> Result<Vec<u8>> {
        let mut b = vec![0; len];
        self.xu(unit, selector, GET_CUR, &mut b)?;
        Ok(b)
    }

    fn put(&mut self, unit: u128, selector: u8, data: &[u8]) -> Result<()> {
        self.xu(unit, selector, SET_CUR, &mut data.to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Those of `linux/videodev2.h` and `linux/uvcvideo.h`.
    #[test]
    fn the_codes_are_those_of_the_kernel() {
        assert_eq!([QUERYCAP, G_CTRL, S_CTRL, QUERYCTRL, QUERYMENU], [0x80685600, 0xc008561b, 0xc008561c, 0xc0445624, 0xc02c5625]);
        #[cfg(target_pointer_width = "64")]
        assert_eq!(CTRL_QUERY, 0xc0107521);
    }

    #[test]
    fn the_units_come_from_the_descriptors() {
        let mut d = vec![9, 4, 0, 0, 1, 0x0e, 0x01, 0, 0];
        // Logitech peripheral control, as cameractrls writes it.
        let raw = [0x21, 0x2d, 0xe5, 0xff, 0x30, 0x80, 0x2c, 0x4e, 0x82, 0xd9, 0xf5, 0x87, 0xd0, 0x05, 0x40, 0xbd];
        let unit = [&[27, 0x24, 6, 11][..], &raw, &[0; 7]].concat();
        d.extend(&unit);
        // The same block in the streaming interface is something else.
        d.extend([9, 4, 1, 0, 0, 0x0e, 0x02, 0, 0]);
        d.extend(&unit);
        assert_eq!(units(&d), [(0xffe52d21_8030_4e2c_82d9_f587d00540bd, 11)]);
        // Cut short or made up.
        assert_eq!(units(&d[..20]), []);
        assert_eq!(units(&[0, 0, 0]), []);
        assert_eq!(units(&[]), []);
    }

    #[test]
    fn each_camera_has_its_modes_of_exposure() {
        assert_eq!((exposure(&[1, 3], true), exposure(&[1, 3], false)), (3, 1));
        assert_eq!((exposure(&[0, 1], true), exposure(&[0, 2], false)), (0, 2));
    }

    #[test]
    fn only_the_first_node_of_each_camera_counts() {
        let root = std::env::temp_dir().join(format!("allperipheral-video-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for (node, index) in [("video0", "0"), ("video1", "1")] {
            let at = root.join("usb/1-1:1.0").join(node);
            fs::create_dir_all(&at).unwrap();
            fs::write(at.join("name"), "BRIO: BRIO\n").unwrap();
            fs::write(at.join("index"), index).unwrap();
            std::os::unix::fs::symlink(root.join("usb/1-1:1.0"), at.join("device")).unwrap();
            fs::create_dir_all(root.join("class")).unwrap();
            std::os::unix::fs::symlink(&at, root.join("class").join(node)).unwrap();
        }
        for (f, v) in [("idVendor", "046d\n"), ("idProduct", "085e\n"), ("product", "Logitech BRIO\n")] {
            fs::write(root.join("usb").join(f), v).unwrap();
        }
        let found = scan(&root.join("class"));
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(found, [Found { name: "Logitech BRIO".into(), path: "/dev/video0".into(), id: Some((0x046d, 0x085e)) }]);
        assert!(captures_video(0x04200001) && !captures_video(0x04a00000) && !captures_video(0x05010001));
    }
}
