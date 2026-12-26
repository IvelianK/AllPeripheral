// SPDX-FileCopyrightText: 1997-2026 Sam Lantinga (SDL)
// SPDX-FileCopyrightText: 2018 Benjamin Höglinger-Stelzer
// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later AND Zlib AND MIT
// Adapted to Rust in 2026. Origins and versions: THIRD_PARTY.md.
//! Windows: XInput, and the two drivers the user may have installed.

use super::{Found, Source, Where, bus::{self, Lists}, pads::{Input, Pad}};
use crate::{device::{Error, Result}, macros::Event};
use std::{ffi::c_void, hash::{DefaultHasher, Hash, Hasher}, mem, ptr, sync::OnceLock, thread::sleep, time::Duration};
use windows_sys::{
    Win32::{
        Devices::DeviceAndDriverInstallation::*,
        Foundation::*,
        Storage::FileSystem::*,
        System::{IO::*, LibraryLoader::*, Threading::*},
        UI::Input::XboxController::*,
    },
    core::{BOOL, GUID, PCSTR, w},
};

/// The keyboard and the mouse, through `SendInput`.
pub struct Keys;
impl Keys {
    pub fn new() -> Result<Self> {
        Ok(Keys)
    }
    pub fn send(&self, e: &Event) -> bool {
        crate::soft::send(e)
    }
}

const VIGEM: GUID = GUID::from_u128(0x96e42b22_f5e9_42f8_b043_ed0f932f014f);
/// The interface of the controllers that XInput reads.
const XUSB: GUID = GUID::from_u128(0xec87f1e3_c13b_4100_b5f7_8b84d54260cb);
const HID: GUID = GUID::from_u128(0x4d1e55b2_f16f_11cf_88cb_001111000030);

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn failed(what: &str) -> Error {
    // SAFETY: no arguments.
    Error::Io(format!("{what}: Windows error {}", unsafe { GetLastError() }))
}

type Any = unsafe extern "system" fn() -> isize;
type GetState = unsafe extern "system" fn(u32, *mut XINPUT_STATE) -> u32;
type SetState = unsafe extern "system" fn(u32, *const XINPUT_VIBRATION) -> u32;
type GetBattery = unsafe extern "system" fn(u32, u8, *mut XINPUT_BATTERY_INFORMATION) -> u32;
type GetIds = unsafe extern "system" fn(u32, u32, u32, *mut Ids) -> u32;

struct XInput {
    /// The official one does not say whether the middle button is pressed.
    state: GetState,
    set: SetState,
    battery: GetBattery,
    ids: Option<GetIds>,
}

/// What ordinal 108 fills in.
#[repr(C)]
#[derive(Default)]
struct Ids {
    capabilities: XINPUT_CAPABILITIES,
    vid: u16,
    pid: u16,
    version: u16,
    other: u16,
    more: u32,
}

fn xinput() -> Option<&'static XInput> {
    static ONE: OnceLock<Option<XInput>> = OnceLock::new();
    ONE.get_or_init(|| {
        // SAFETY: a library of the system, from its own folder, that is never unloaded; the types are those of its header,
        // and those of the two ordinals are the ones SDL uses.
        unsafe {
            let dll = LoadLibraryExW(w!("xinput1_4.dll"), ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
            if dll.is_null() {
                return None;
            }
            let get = |name: PCSTR| GetProcAddress(dll, name);
            Some(XInput {
                state: mem::transmute::<Any, GetState>(get(100 as PCSTR).or_else(|| get(c"XInputGetState".as_ptr().cast()))?),
                set: mem::transmute::<Any, SetState>(get(c"XInputSetState".as_ptr().cast())?),
                battery: mem::transmute::<Any, GetBattery>(get(c"XInputGetBatteryInformation".as_ptr().cast())?),
                ids: mem::transmute::<Option<Any>, Option<GetIds>>(get(108 as PCSTR)),
            })
        }
    })
    .as_ref()
}

/// The controllers XInput sees, but the ones in `skip`.
pub fn list(skip: &[u32]) -> Vec<Found> {
    let Some(x) = xinput() else { return vec![] };
    (0..XUSER_MAX_COUNT)
        .filter(|slot| !skip.contains(slot))
        .filter_map(|slot| {
            let mut state = XINPUT_STATE::default();
            // SAFETY: the structures live through the calls and have the size the functions expect.
            let (there, ids) = unsafe {
                let mut ids = Ids::default();
                let known = x.ids.is_some_and(|f| f(1, slot, 0, &mut ids) == ERROR_SUCCESS);
                ((x.state)(slot, &mut state) == ERROR_SUCCESS, known.then_some(ids))
            };
            if !there {
                return None;
            }
            let (vid, pid) = match ids {
                Some(i) if i.pid != 0 => (i.vid, i.pid),
                // A wireless 360 one does not say who it is.
                Some(i) if i.capabilities.Flags & XINPUT_CAPS_WIRELESS != 0 => (0x045e, 0x02a1),
                _ => (0x045e, 0x028e),
            };
            Some(Found::new(vid, pid, "", None, battery(x, slot), Where::XInput(slot)))
        })
        .collect()
}

fn battery(x: &XInput, slot: u32) -> Option<(u8, bool)> {
    let mut b = XINPUT_BATTERY_INFORMATION::default();
    // SAFETY: the structure lives through the call.
    let ok = unsafe { (x.battery)(slot, BATTERY_DEVTYPE_GAMEPAD, &mut b) } == ERROR_SUCCESS;
    // It only tells four levels apart, and nothing with a cable.
    (ok && matches!(b.BatteryType, BATTERY_TYPE_ALKALINE | BATTERY_TYPE_NIMH)).then(|| ([5, 30, 65, 100][b.BatteryLevel.min(3) as usize], false))
}

struct Slot {
    x: &'static XInput,
    slot: u32,
    packet: Option<u32>,
    /// Empty readings in a row.
    quiet: u32,
}

impl Source for Slot {
    fn read(&mut self, ms: i32) -> Result<Option<Input>> {
        for _ in 0..=ms / 8 {
            let mut s = XINPUT_STATE::default();
            // SAFETY: the structure lives through the call.
            if unsafe { (self.x.state)(self.slot, &mut s) } != ERROR_SUCCESS {
                return Err(Error::Offline);
            }
            if self.packet != Some(s.dwPacketNumber) {
                (self.packet, self.quiet) = (Some(s.dwPacketNumber), 0);
                let g = s.Gamepad;
                let pad = bus::from_xbox(g.wButtons, [g.bLeftTrigger, g.bRightTrigger], [g.sThumbLX, g.sThumbLY, g.sThumbRX, g.sThumbRY]);
                return Ok(Some(Input { pad, ..Default::default() }));
            }
            // XInput does not say when there is something new. After a second at rest it is asked less often.
            self.quiet = self.quiet.saturating_add(1);
            sleep(Duration::from_millis(if self.quiet < 500 { 2 } else { 8 }));
        }
        Ok(None)
    }
    fn rumble(&mut self, strong: u8, weak: u8) -> Result<()> {
        let v = XINPUT_VIBRATION { wLeftMotorSpeed: strong as u16 * 257, wRightMotorSpeed: weak as u16 * 257 };
        // SAFETY: the structure lives through the call.
        if unsafe { (self.x.set)(self.slot, &v) } == ERROR_SUCCESS { Ok(()) } else { Err(Error::Offline) }
    }
}

pub fn open(f: &Found, _grab: bool) -> Result<Box<dyn Source>> {
    match (&f.at, xinput()) {
        (Where::XInput(slot), Some(x)) => Ok(Box::new(Slot { x, slot: *slot, packet: None, quiet: 0 })),
        _ => Err(Error::Offline),
    }
}

/// The interfaces of a kind that are present.
fn interfaces(kind: &GUID) -> Vec<String> {
    for _ in 0..4 {
        let mut len = 0;
        // SAFETY: the buffer has the length that is given.
        unsafe {
            if CM_Get_Device_Interface_List_SizeW(&mut len, kind, ptr::null(), CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != CR_SUCCESS {
                return vec![];
            }
            let mut b = vec![0; len as usize];
            match CM_Get_Device_Interface_ListW(kind, ptr::null(), b.as_mut_ptr(), len, CM_GET_DEVICE_INTERFACE_LIST_PRESENT) {
                CR_SUCCESS => return bus::from_multi(&b),
                // It has grown meanwhile.
                CR_BUFFER_SMALL => {}
                _ => return vec![],
            }
        }
    }
    vec![]
}

/// Whether something has been plugged in or taken out since `seen`. Far cheaper than looking for controllers.
pub fn changed(seen: &mut u64) -> bool {
    let mut h = DefaultHasher::new();
    interfaces(&HID).hash(&mut h);
    interfaces(&XUSB).hash(&mut h);
    let now = h.finish();
    mem::replace(seen, now) != now
}

/// `\\?\HID#VID_…&IG_00#7&…&0000#{…}` is of `HID\VID_…&IG_00\7&…&0000`.
fn instance(path: &str) -> Option<String> {
    let path = path.strip_prefix(r"\\?\")?;
    Some(path.rsplit_once('#')?.0.replace('#', "\\"))
}

/// The device and the ones it hangs from, the nearest first.
fn family(instance: &str) -> Vec<String> {
    let mut out = vec![];
    let mut node = 0;
    // SAFETY: the text ends in zero and the buffer has the length that is given.
    unsafe {
        let mut ok = CM_Locate_DevNodeW(&mut node, wide(instance).as_ptr(), CM_LOCATE_DEVNODE_NORMAL) == CR_SUCCESS;
        while ok && out.len() < 5 {
            let mut b = [0; 201];
            if CM_Get_Device_IDW(node, b.as_mut_ptr(), b.len() as u32, 0) != CR_SUCCESS {
                break;
            }
            out.extend(bus::from_multi(&b));
            ok = CM_Get_Parent(&mut node, node, 0) == CR_SUCCESS;
        }
    }
    out
}

/// Made by a program, like those of ViGEmBus, and not a thing one can hold.
fn made_up(family: &[String]) -> bool {
    family.iter().any(|id| id.to_uppercase().starts_with(r"ROOT\"))
}

pub fn is_virtual(path: &str) -> bool {
    instance(path).is_some_and(|i| made_up(&family(&i)))
}

/// `VID_054C&PID_0CE6` by cable and `VID&0002054C_PID&0CE6` over Bluetooth.
fn ids(path: &str) -> Option<(u16, u16)> {
    let path = path.to_lowercase();
    let after = |mark: &str| {
        let rest = path.split_once(mark)?.1.get(1..)?;
        let digits = &rest[..rest.find(|c: char| !c.is_ascii_hexdigit()).unwrap_or(rest.len())];
        u16::from_str_radix(digits.get(digits.len().checked_sub(4)?..)?, 16).ok()
    };
    Some((after("vid")?, after("pid")?))
}

/// What HidHide has to hide so that no game sees this controller.
pub fn hideable(f: &Found) -> Result<Vec<String>> {
    if let Where::Hid(path) = &f.at {
        return instance(&path.to_string_lossy()).map(|i| vec![i]).ok_or(Error::Offline);
    }
    let xusb: Vec<_> = interfaces(&XUSB).iter().filter_map(|p| instance(p)).map(|i| i.to_uppercase()).collect();
    let mut all: Vec<_> = interfaces(&HID).into_iter().filter(|p| p.to_lowercase().contains("&ig_")).filter_map(|p| Some((ids(&p), family(&instance(&p)?)))).filter(|(_, f)| !f.is_empty() && !made_up(f)).collect();
    // Some do not tell XInput the same product that they tell Windows.
    if all.iter().any(|(ids, _)| *ids == Some((f.vid, f.pid))) {
        all.retain(|(ids, _)| *ids == Some((f.vid, f.pid)));
    }
    let mut parts: Vec<Vec<String>> = all.into_iter().map(|(_, family)| family.into_iter().enumerate().filter(|(i, id)| *i == 0 || xusb.contains(&id.to_uppercase())).map(|(_, id)| id).collect()).collect();
    match parts.len() {
        1 => Ok(parts.remove(0)),
        0 => Err(Error::Busy("Windows does not say which device this controller is, so it cannot be hidden".into())),
        // ponytail: XInput gives no way to tell twins apart; matching by button presses would.
        _ => Err(Error::Busy("there are several controllers like this one, and XInput does not tell which is which. Unplug the others or do not hide it".into())),
    }
}

/// With the error number of Windows.
type Answer<T> = std::result::Result<T, u32>;

/// A handle that closes itself.
struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: it is ours and it is closed only here.
        unsafe { CloseHandle(self.0) };
    }
}

impl Handle {
    fn open(path: &str, access: u32, flags: u32) -> Answer<Self> {
        // SAFETY: the text ends in zero; the rest are plain values.
        let h = unsafe { CreateFileW(wide(path).as_ptr(), access, FILE_SHARE_READ | FILE_SHARE_WRITE, ptr::null(), OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL | flags, ptr::null_mut()) };
        // SAFETY: no arguments.
        if h == INVALID_HANDLE_VALUE { Err(unsafe { GetLastError() }) } else { Ok(Handle(h)) }
    }
}

/// An order on its way to the driver. The driver writes in its buffer, so it is not let go until it ends.
struct Order<'a> {
    bus: &'a Handle,
    event: Handle,
    state: Box<OVERLAPPED>,
    data: Vec<u8>,
    over: bool,
}

impl<'a> Order<'a> {
    fn new(bus: &'a Handle, code: u32, data: Vec<u8>) -> Answer<Self> {
        // SAFETY: a new event, with no name.
        let event = unsafe { CreateEventW(ptr::null(), 1, 0, ptr::null()) };
        if event.is_null() {
            // SAFETY: no arguments.
            return Err(unsafe { GetLastError() });
        }
        let mut o = Order { bus, event: Handle(event), state: Box::default(), data, over: false };
        o.state.hEvent = o.event.0;
        let len = o.data.len() as u32;
        let at: *mut c_void = o.data.as_mut_ptr().cast();
        // SAFETY: the buffer and the structure are on the heap and stay there until `drop`, which waits for the end.
        unsafe {
            if DeviceIoControl(bus.0, code, at, len, at, len, ptr::null_mut(), &mut *o.state) == 0 {
                let e = GetLastError();
                if e != ERROR_IO_PENDING {
                    o.over = true;
                    return Err(e);
                }
            }
        }
        Ok(o)
    }

    /// Nothing while it is still going, unless told to wait.
    fn result(&mut self, wait: bool) -> Option<Answer<()>> {
        let mut n = 0;
        // SAFETY: the structure is that of this order.
        unsafe {
            if GetOverlappedResult(self.bus.0, &*self.state, &mut n, wait as BOOL) != 0 {
                self.over = true;
                return Some(Ok(()));
            }
            let e = GetLastError();
            (e != ERROR_IO_INCOMPLETE).then(|| {
                self.over = true;
                Err(e)
            })
        }
    }
}

impl Drop for Order<'_> {
    fn drop(&mut self) {
        if !self.over {
            // SAFETY: the structure is that of this order, and it is waited for.
            unsafe { CancelIoEx(self.bus.0, &*self.state) };
            self.result(true);
        }
    }
}

fn tell(bus: &Handle, code: u32, data: &[u8]) -> Answer<Vec<u8>> {
    let mut o = Order::new(bus, code, data.to_vec())?;
    o.result(true).unwrap_or(Err(ERROR_IO_INCOMPLETE))?;
    Ok(mem::take(&mut o.data))
}

/// A controller that does not exist. It goes away when dropped, and also if the program ends any other way.
pub struct Virtual {
    /// It is dropped before `bus`, which it points to.
    order: Option<Order<'static>>,
    bus: Box<Handle>,
    serial: u32,
    xbox: bool,
    last: Pad,
}

impl Virtual {
    pub fn new(xbox: bool) -> Result<Self> {
        let Some(path) = interfaces(&VIGEM).into_iter().next() else { return Err(Error::Busy("ViGEmBus is not installed".into())) };
        let bus = Handle::open(&path, GENERIC_READ | GENERIC_WRITE, FILE_FLAG_OVERLAPPED | FILE_FLAG_NO_BUFFERING | FILE_FLAG_WRITE_THROUGH).map_err(|e| Error::Io(format!("ViGEmBus does not open: Windows error {e}")))?;
        tell(&bus, bus::CHECK_VERSION, &bus::version()).map_err(|_| Error::Busy("this version of ViGEmBus is not compatible".into()))?;
        let serial = (1..=64).find(|n| tell(&bus, bus::PLUGIN, &bus::plugin(*n, xbox)).is_ok()).ok_or_else(|| failed("ViGEmBus gives no more controllers"))?;
        let mut v = Virtual { order: None, bus: Box::new(bus), serial, xbox, last: Pad::default() };
        match tell(&v.bus, bus::WAIT_READY, &bus::target(serial)) {
            // An older driver that does not know this order.
            Ok(_) | Err(ERROR_INVALID_PARAMETER) => {}
            Err(e) => return Err(Error::Io(format!("the virtual controller does not start: Windows error {e}"))),
        }
        // The slot takes a moment.
        for _ in 0..if xbox { 20 } else { 0 } {
            if v.slot().is_some() {
                break;
            }
            sleep(Duration::from_millis(50));
        }
        v.send(&Pad::default(), true)?;
        Ok(v)
    }

    /// The XInput slot Windows gave it. None if it has not yet, or if the four are taken.
    pub fn slot(&self) -> Option<u32> {
        if !self.xbox {
            return None;
        }
        tell(&self.bus, bus::USER_INDEX, &bus::index(self.serial)).ok().and_then(|b| b[8..12].try_into().ok()).map(u32::from_le_bytes).filter(|n| *n < XUSER_MAX_COUNT)
    }

    /// Only what changes is sent, unless `always`.
    pub fn send(&mut self, p: &Pad, always: bool) -> Result<()> {
        if *p == self.last && !always {
            return Ok(());
        }
        self.last = *p;
        tell(&self.bus, bus::submit(self.xbox), &bus::report(self.serial, self.xbox, p)).map(drop).map_err(|e| Error::Io(format!("the virtual controller is gone: Windows error {e}")))
    }

    /// The vibration a game asks for, if it has asked for another since the last time.
    pub fn rumble(&mut self) -> Option<[u8; 2]> {
        let answer = match &mut self.order {
            Some(o) => match o.result(false)? {
                Ok(()) => Some(bus::motors(&o.data, self.xbox)),
                Err(_) => None,
            },
            None => None,
        };
        // SAFETY: `bus` is on the heap, does not change while this lives, and `order` is dropped before it.
        let bus: &'static Handle = unsafe { &*(&*self.bus as *const Handle) };
        self.order = None;
        self.order = Order::new(bus, bus::notify(self.xbox), bus::listen(self.serial, self.xbox)).ok();
        answer
    }
}

impl Drop for Virtual {
    fn drop(&mut self) {
        self.order = None;
        let _ = tell(&self.bus, bus::UNPLUG, &bus::target(self.serial));
    }
}

/// The control of HidHide. Only one program can have it open, so it is never kept.
struct HidHide(Handle);

impl HidHide {
    fn open() -> Result<Self> {
        let mut last = 0;
        for _ in 0..10 {
            match Handle::open(r"\\.\HidHide", GENERIC_READ, 0) {
                Ok(h) => return Ok(HidHide(h)),
                Err(ERROR_FILE_NOT_FOUND) => return Err(Error::Busy("HidHide is not installed".into())),
                Err(e) => last = e,
            }
            sleep(Duration::from_millis(100));
        }
        Err(Error::Busy(if last == ERROR_ACCESS_DENIED { "HidHide is being used by another program. Close its window".into() } else { format!("HidHide does not open: Windows error {last}") }))
    }

    fn ask(&self, code: u32, input: &[u16], bytes: usize, out: &mut [u16]) -> Result<usize> {
        let mut n = 0;
        // SAFETY: both buffers live through the call and have at least the bytes that are given.
        let ok = unsafe {
            DeviceIoControl(self.0.0, code, if bytes == 0 { ptr::null() } else { input.as_ptr().cast() }, bytes as u32, if out.is_empty() { ptr::null_mut() } else { out.as_mut_ptr().cast() }, mem::size_of_val(out) as u32, &mut n, ptr::null_mut())
        };
        if ok == 0 { Err(failed("HidHide refuses the order")) } else { Ok(n as usize) }
    }

    fn texts(&self, code: u32) -> Result<Vec<String>> {
        let mut b = vec![0; self.ask(code, &[], 0, &mut [])? / 2];
        if b.is_empty() {
            return Ok(vec![]);
        }
        let n = self.ask(code, &[], 0, &mut b)?;
        Ok(bus::from_multi(&b[..(n / 2).min(b.len())]))
    }

    fn flag(&self, code: u32) -> Result<bool> {
        let mut b = 0u8;
        let mut n = 0;
        // SAFETY: one byte, which lives through the call.
        let ok = unsafe { DeviceIoControl(self.0.0, code, ptr::null(), 0, (&raw mut b).cast(), 1, &mut n, ptr::null_mut()) };
        if ok == 0 { Err(failed("HidHide refuses the order")) } else { Ok(b != 0) }
    }

    fn read(&self) -> Result<Lists> {
        // The oldest versions have no inverse mode.
        Ok(Lists { devices: self.texts(bus::DEVICES)?, apps: self.texts(bus::APPS)?, active: self.flag(bus::ACTIVE)?, inverse: self.flag(bus::INVERSE).unwrap_or(false) })
    }

    fn write(&self, old: &Lists, new: &Lists) -> Result<()> {
        // The programs first: this one must not lose sight of the controller.
        for (code, old, new) in [(bus::APPS, &old.apps, &new.apps), (bus::DEVICES, &old.devices, &new.devices)] {
            if old != new {
                let b = bus::to_multi(new);
                self.ask(code + bus::SET, &b, b.len() * 2, &mut [])?;
            }
        }
        if old.active != new.active {
            self.ask(bus::ACTIVE + bus::SET, &[new.active as u16], 1, &mut [])?;
        }
        Ok(())
    }
}

/// Changes HidHide with `edit`, which returns what must be saved before anything changes.
pub fn hidhide(edit: &mut dyn FnMut(&mut Lists, &str) -> Result<()>) -> Result<()> {
    let h = HidHide::open()?;
    let old = h.read()?;
    let mut new = old.clone();
    edit(&mut new, &me()?)?;
    h.write(&old, &new)
}

/// This program, as HidHide calls it: `\Device\HarddiskVolume3\…`.
fn me() -> Result<String> {
    let mut b = vec![0; 32768];
    let mut n = b.len() as u32;
    // SAFETY: the buffer has the length that is given; the handle of the process itself needs no closing.
    let ok = unsafe { QueryFullProcessImageNameW(GetCurrentProcess(), PROCESS_NAME_NATIVE, b.as_mut_ptr(), &mut n) };
    if ok == 0 { Err(failed("the name of the program")) } else { Ok(String::from_utf16_lossy(&b[..n as usize])) }
}

/// Whether each driver is there. Looking does not open them.
pub fn drivers() -> (bool, bool) {
    let mut b = [0; 512];
    // SAFETY: the text ends in zero and the buffer has the length that is given.
    let hidhide = unsafe { QueryDosDeviceW(w!("HidHide"), b.as_mut_ptr(), b.len() as u32) } != 0;
    (!interfaces(&VIGEM).is_empty(), hidhide)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes() {
        // Those of the headers of XInput and SDL.
        assert_eq!((mem::size_of::<XINPUT_STATE>(), mem::size_of::<XINPUT_CAPABILITIES>(), mem::size_of::<Ids>()), (16, 20, 32));
    }

    #[test]
    fn paths() {
        assert_eq!(instance(r"\\?\HID#VID_045E&PID_028E&IG_00#7&1a2b&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}").unwrap(), r"HID\VID_045E&PID_028E&IG_00\7&1a2b&0&0000");
        assert_eq!(instance("COM1"), None);
        assert_eq!(ids(r"\\?\hid#vid_054c&pid_0ce6&mi_03#8&"), Some((0x054c, 0x0ce6)));
        assert_eq!(ids(r"\\?\HID#{00001124-0000-1000-8000-00805F9B34FB}_VID&0002054C_PID&0CE6#8"), Some((0x054c, 0x0ce6)));
        assert_eq!(ids(r"\\?\HID#{00001812-0000-1000-8000-00805F9B34FB}_DEV_VID&02045E_PID&0B13_REV&0509_1234&IG_00#9"), Some((0x045e, 0x0b13)));
        assert_eq!(ids("vid_1"), None);
        assert!(made_up(&["HID\\X".into(), "root\\SYSTEM\\0001".into()]) && !made_up(&["HTREE\\ROOT\\0".into()]));
    }

    /// Reads the system, and opens nothing.
    #[test]
    fn this_computer() {
        let mut seen = 0;
        assert!(changed(&mut seen));
        assert!(me().unwrap().starts_with(r"\Device\"));
        let _ = (drivers(), list(&[]));
    }
}
