// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! Icon in the menu bar of macOS. Its menu does what the panel does on Windows, as is the custom there.

use super::{open, quit, wait_for_the_end};
use crate::{service::{Click, Note, Service}, web::text};
use objc2::{AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, rc::Retained, runtime::ProtocolObject, sel};
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate, NSCellImagePosition, NSControlStateValueOn, NSImage, NSMenu, NSMenuDelegate, NSMenuItem, NSStatusBar, NSStatusItem, NSVariableStatusItemLength};
use objc2_foundation::{NSData, NSLocale, NSNotification, NSObject, NSObjectProtocol, NSSize, NSString, ns_string};
use std::{cell::{OnceCell, RefCell}, ffi::c_void, process::Command, sync::Arc, thread, time::Duration};

/// The logo in one color: the system paints it for a light or a dark bar.
const LOGO: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="18" height="18" viewBox="10 10 44 44"><path d="M16 46 32 17l16 29" fill="none" stroke="#000" stroke-width="7" stroke-linecap="round" stroke-linejoin="round"/><circle cx="32" cy="45" r="4.5"/></svg>"##;

unsafe extern "C" {
    static _dispatch_main_q: c_void;
    fn dispatch_sync_f(queue: *const c_void, data: *mut c_void, work: extern "C" fn(*mut c_void));
    fn dispatch_async_f(queue: *const c_void, data: *mut c_void, work: extern "C" fn(*mut c_void));
}

/// Runs it in the main thread, which is the only one that can touch the interface, and waits for the result.
pub fn on_main<T: Send, F: FnOnce() -> T + Send>(f: F) -> T {
    // The tests have no loop in the main thread.
    if cfg!(test) || MainThreadMarker::new().is_some() {
        return f();
    }
    extern "C" fn work<T, F: FnOnce() -> T>(data: *mut c_void) {
        // SAFETY: the pair below, which waits meanwhile.
        let pair = unsafe { &mut *(data as *mut (Option<F>, Option<T>)) };
        pair.1 = pair.0.take().map(|f| f());
    }
    let mut pair = (Some(f), None::<T>);
    // SAFETY: the pair lives until the call returns, once the work is done.
    unsafe { dispatch_sync_f(&raw const _dispatch_main_q, &raw mut pair as _, work::<T, F>) };
    pair.1.expect("the work was done")
}

/// The same, without waiting.
fn later(f: impl FnOnce() + Send + 'static) {
    type Work = Box<dyn FnOnce() + Send>;
    extern "C" fn work(data: *mut c_void) {
        // SAFETY: the box below, which nobody else has.
        let f = unsafe { Box::from_raw(data as *mut Work) };
        f();
    }
    let f: Box<Work> = Box::new(Box::new(f));
    // SAFETY: the work frees the box.
    unsafe { dispatch_async_f(&raw const _dispatch_main_q, Box::into_raw(f) as _, work) };
}

struct Ivars {
    url: String,
    service: Arc<Service>,
    /// What each item of the menu does, by its tag.
    clicks: RefCell<Vec<Click>>,
}

define_class!(
    // SAFETY: NSObject asks for nothing from its subclasses.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Ivars]
    struct Delegate;

    // SAFETY: it has no requirements.
    unsafe impl NSObjectProtocol for Delegate {}

    // SAFETY: the signature is that of the protocol.
    unsafe impl NSApplicationDelegate for Delegate {
        /// Signing out: whatever is being written to a device gets finished.
        #[unsafe(method(applicationWillTerminate:))]
        fn will_terminate(&self, _: &NSNotification) {
            quit(&self.ivars().service);
        }
    }

    // SAFETY: the signature is that of the protocol.
    unsafe impl NSMenuDelegate for Delegate {
        #[unsafe(method(menuNeedsUpdate:))]
        fn needs_update(&self, menu: &NSMenu) {
            self.fill(menu);
        }
    }

    impl Delegate {
        #[unsafe(method(pick:))]
        fn pick(&self, item: &NSMenuItem) {
            let click = self.ivars().clicks.borrow().get(item.tag() as usize).cloned();
            match click {
                Some(Click::Open(url)) => drop(open(&url)),
                Some(c) => {
                    let s = self.ivars().service.clone();
                    thread::spawn(move || s.click(&c));
                }
                None => {}
            }
        }

        #[unsafe(method(end:))]
        fn end(&self, _: &NSMenuItem) {
            quit(&self.ivars().service);
        }
    }
);

impl Delegate {
    fn new(mtm: MainThreadMarker, ivars: Ivars) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ivars);
        // SAFETY: the initializer of NSObject.
        unsafe { msg_send![super(this), init] }
    }

    fn item(&self, label: &str, click: Option<Click>) -> Retained<NSMenuItem> {
        let item = NSMenuItem::new(self.mtm());
        item.setTitle(&NSString::from_str(label));
        if let Some(c) = click {
            let mut all = self.ivars().clicks.borrow_mut();
            item.setTag(all.len() as isize);
            all.push(c);
            // SAFETY: this object has that method and lives as long as the program.
            unsafe {
                item.setTarget(Some(self));
                item.setAction(Some(sel!(pick:)));
            }
        }
        item
    }

    fn fill(&self, menu: &NSMenu) {
        let mtm = self.mtm();
        let me = self.ivars();
        let t = |key: &str| text(&language(&me.service), key);
        menu.removeAllItems();
        me.clicks.borrow_mut().clear();
        menu.addItem(&self.item(&t("Open AllPeripheral"), Some(Click::Open(me.url.clone()))));
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        for s in me.service.sections() {
            let now = if s.now.is_empty() { String::new() } else { format!(": {}", s.now) };
            let detail = if s.detail.is_empty() { String::new() } else { format!(" ({})", s.detail) };
            let line = self.item(&format!("{}{now}{detail}", s.title), s.click);
            if !s.items.is_empty() {
                let sub = NSMenu::new(mtm);
                let mut group = String::new();
                for i in s.items {
                    if i.group != group {
                        // Without an action it is gray.
                        sub.addItem(&self.item(&i.group, None));
                        group = i.group;
                    }
                    let item = self.item(&i.label, Some(i.click));
                    if i.on {
                        item.setState(NSControlStateValueOn);
                    }
                    sub.addItem(&item);
                }
                line.setSubmenu(Some(&sub));
            }
            menu.addItem(&line);
        }
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        let end = self.item(&t("Quit AllPeripheral"), None);
        // SAFETY: as in `item`.
        unsafe {
            end.setTarget(Some(self));
            end.setAction(Some(sel!(end:)));
        }
        menu.addItem(&end);
    }
}

thread_local! {
    static ICON: OnceCell<Retained<NSStatusItem>> = const { OnceCell::new() };
}

/// The logo, or a crossed out microphone while it is muted, and next to it the battery level asked for.
fn face(muted: bool, tip: &str, level: Option<u8>) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    ICON.with(|i| {
        let Some(button) = i.get().and_then(|i| i.button(mtm)) else { return };
        let mic = if muted { NSImage::imageWithSystemSymbolName_accessibilityDescription(ns_string!("mic.slash.fill"), Some(&NSString::from_str(tip))) } else { None };
        let image = mic.or_else(|| NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(LOGO.as_bytes())).inspect(|i| i.setSize(NSSize::new(18.0, 18.0))));
        match image {
            Some(image) => {
                image.setTemplate(true);
                button.setImage(Some(&image));
                button.setImagePosition(if level.is_some() { NSCellImagePosition::ImageLeft } else { NSCellImagePosition::ImageOnly });
                button.setTitle(&NSString::from_str(&level.map_or_else(String::new, |n| format!("{n} %"))));
            }
            None => button.setTitle(ns_string!("AP")),
        }
        button.setToolTip(Some(&NSString::from_str(tip)));
    });
}

/// Shows the icon and stays here.
pub fn run(url: String, service: Arc<Service>) -> ! {
    let me = service.clone();
    thread::spawn(move || wait_for_the_end(&me));
    if let Some(mtm) = MainThreadMarker::new() {
        let app = NSApplication::sharedApplication(mtm);
        app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
        let delegate = Delegate::new(mtm, Ivars { url, service: service.clone(), clicks: Default::default() });
        app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        let icon = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
        let menu = NSMenu::new(mtm);
        menu.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        icon.setMenu(Some(&menu));
        ICON.with(|i| drop(i.set(icon)));
        face(false, "AllPeripheral", None);
        let me = Arc::downgrade(&service);
        service.listen(Box::new(move |n| match n {
            Note::State => {
                let Some(s) = me.upgrade() else { return };
                let muted = s.muted();
                let tip = Some(s.tip()).filter(|t| !t.is_empty()).unwrap_or_else(|| "AllPeripheral".into());
                let level = s.on_icon().map(|l| l.0);
                later(move || face(muted, &tip, level));
            }
            // Clicking it does nothing; a new version also shows up in the menu.
            Note::Sign { title, text, .. } | Note::Notice { title, text, .. } => notify(title, text),
        }));
        app.run();
    }
    // The rest still works without an icon.
    loop {
        thread::sleep(Duration::from_secs(3600));
    }
}

/// The texts go as arguments, so they are never read as orders.
fn notify(title: String, text: String) {
    thread::spawn(move || {
        let script = ["-e", "on run argv", "-e", "display notification (item 2 of argv) with title (item 1 of argv)", "-e", "end run"];
        drop(Command::new("/usr/bin/osascript").args(script).args(["--", &title, &text]).output());
    });
}

/// That of the interface or, if automatic, the first one of the system.
pub fn language(s: &Service) -> String {
    s.ui().lang.unwrap_or_else(|| NSLocale::preferredLanguages().firstObject().map_or_else(String::new, |l| l.to_string().chars().take(2).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_logo_can_be_drawn() {
        assert!(NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(LOGO.as_bytes())).is_some_and(|i| i.isValid()));
    }
}
