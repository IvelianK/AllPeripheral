// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
//! Icon of the StatusNotifierItem specification and notifications of the desktop. A Wayland program cannot place a window next
//! to its icon, so here the panel is the menu of the icon.

use super::{APP, badge::badge, open, quit, wait_for_the_end};
use crate::{service::{Click, Note, Section, Service}, web::text};
use ksni::{Icon, MenuItem, ToolTip, Tray, blocking::TrayMethods, menu::{CheckmarkItem, StandardItem, Submenu}};
use std::{collections::HashMap, env, future::poll_fn, pin::Pin, sync::{Arc, Mutex, mpsc::channel}, thread, time::Duration};
use zbus::{Connection, Proxy, Variant, block_on, export::futures_core::Stream};

struct Menu {
    url: String,
    service: Arc<Service>,
    sections: Vec<Section>,
}

/// An underscore marks the key of a menu item.
fn plain(s: &str) -> String {
    s.replace('_', "__")
}

/// Notifications and what the icon says allow some HTML.
fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

impl Menu {
    fn t(&self, key: &str) -> String {
        text(&language(&self.service), key)
    }

    fn click(&self, c: &Click) {
        match c {
            Click::Open(url) => drop(open(url)),
            c => {
                let (s, c) = (self.service.clone(), c.clone());
                thread::spawn(move || s.click(&c));
            }
        }
    }
}

fn section(s: &Section) -> MenuItem<Menu> {
    let now = Some(&s.now).filter(|n| !n.is_empty()).map_or_else(String::new, |n| format!(": {n}"));
    let detail = Some(&s.detail).filter(|d| !d.is_empty()).map_or_else(String::new, |d| format!(" ({d})"));
    let label = plain(&format!("{}{now}{detail}", s.title));
    if s.items.is_empty() {
        let click = s.click.clone();
        let enabled = click.is_some();
        let activate = Box::new(move |m: &mut Menu, _| {
            if let Some(c) = &click {
                m.click(c);
            }
        });
        return StandardItem { label, enabled, activate, ..Default::default() }.into();
    }
    let mut submenu = vec![];
    for (n, i) in s.items.iter().enumerate() {
        if !i.group.is_empty() && (n == 0 || s.items[n - 1].group != i.group) {
            submenu.push(StandardItem { label: plain(&i.group), enabled: false, ..Default::default() }.into());
        }
        let click = i.click.clone();
        submenu.push(CheckmarkItem { label: plain(&i.label), checked: i.on, activate: Box::new(move |m: &mut Menu, _| m.click(&click)), ..Default::default() }.into());
    }
    Submenu { label, submenu, ..Default::default() }.into()
}

impl Tray for Menu {
    const MENU_ON_ACTIVATE: bool = true;

    fn id(&self) -> String {
        "allperipheral".into()
    }

    fn title(&self) -> String {
        "AllPeripheral".into()
    }

    fn icon_name(&self) -> String {
        // The name goes before the picture.
        if self.service.on_icon().is_some() { String::new() } else { "allperipheral".into() }
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        let Some((percent, low)) = self.service.on_icon() else { return vec![] };
        [16, 22, 32, 44, 64].map(|n| Icon { width: n, height: n, data: badge(n as usize, percent, low).into_iter().flat_map(u32::to_be_bytes).collect() }).into()
    }

    fn overlay_icon_name(&self) -> String {
        if self.service.muted() { "microphone-sensitivity-muted".into() } else { String::new() }
    }

    fn overlay_icon_pixmap(&self) -> Vec<Icon> {
        vec![]
    }

    fn tool_tip(&self) -> ToolTip {
        ToolTip { title: "AllPeripheral".into(), description: escape(&self.service.tip()).replace('\n', "<br/>"), ..Default::default() }
    }

    /// The host asks right before showing it.
    fn menu_about_to_show(&mut self) {
        self.sections = self.service.sections();
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let page = StandardItem { label: self.t("Open AllPeripheral"), activate: Box::new(|m: &mut Self, _| drop(open(&m.url))), ..Default::default() };
        let end = StandardItem {
            label: self.t("Quit AllPeripheral"),
            // It waits for the devices, and the icon has to go on meanwhile.
            activate: Box::new(|m: &mut Self, _| {
                let s = m.service.clone();
                thread::spawn(move || quit(&s));
            }),
            ..Default::default()
        };
        let middle = self.sections.iter().map(section);
        [page.into(), MenuItem::Separator].into_iter().chain(middle).chain([MenuItem::Separator, end.into()]).collect()
    }
}

/// Shows the icon, where the desktop has a place for it, and waits for the end of the session.
pub fn run(url: String, service: Arc<Service>) -> ! {
    let menu = Menu { url, service: service.clone(), sections: service.sections() };
    let icon = menu.assume_sni_available(true).spawn().map_err(|e| eprintln!("no icon: {e}")).ok();
    // The last sign, which the next one replaces.
    let last = Mutex::new(0);
    service.listen(Box::new(move |n| match n {
        Note::State => drop(icon.as_ref().map(|i| i.update(|_| ()))),
        Note::Sign { title, text, bad } => {
            let mut last = last.lock().unwrap_or_else(|e| e.into_inner());
            *last = notify(title, &text, None, *last, if bad { 5000 } else { 2000 });
        }
        Note::Notice { title, text, url } => {
            notify(title, &text, url, 0, -1);
        }
    }));
    wait_for_the_end(&service);
    loop {
        thread::sleep(Duration::from_secs(3600));
    }
}

/// The next message of a subscription.
pub async fn next<S: Stream + Unpin>(s: &mut S) -> Option<S::Item> {
    poll_fn(|cx| Pin::new(&mut *s).poll_next(cx)).await
}

/// Shows it and gives its number, to replace it. With an address, a click opens it.
fn notify(title: String, text: &str, url: Option<String>, replaces: u32, ms: i32) -> u32 {
    let body = escape(text);
    let (tx, rx) = channel();
    thread::spawn(move || {
        let r = block_on(async {
            const NAME: &str = "org.freedesktop.Notifications";
            let c = Connection::session().await?;
            let p = Proxy::new(&c, NAME, "/org/freedesktop/Notifications", NAME).await?;
            let mut hints = HashMap::from([("desktop-entry", Variant::from(APP))]);
            if ms > 0 {
                hints.insert("transient", Variant::from(true));
            }
            let actions = if url.is_some() { vec!["default", ""] } else { vec![] };
            let mut signals = p.receive_all_signals().await?;
            let id: u32 = p.call("Notify", &("AllPeripheral", replaces, "allperipheral", title, body, actions, hints, ms)).await?;
            let _ = tx.send(id);
            let Some(url) = url else { return Ok(()) };
            while let Some(m) = next(&mut signals).await {
                let which = m.header().member().map(|m| m.to_string());
                match which.as_deref() {
                    Some("ActionInvoked") if m.body().deserialize::<(u32, String)>().is_ok_and(|b| b.0 == id) => {
                        let _ = open(&url);
                        break;
                    }
                    Some("NotificationClosed") if m.body().deserialize::<(u32, u32)>().is_ok_and(|b| b.0 == id) => break,
                    _ => {}
                }
            }
            zbus::Result::Ok(())
        });
        if let Err(e) = r {
            eprintln!("notification: {e}");
        }
    });
    // A desktop that does not answer must not stop whoever tells it.
    rx.recv_timeout(Duration::from_secs(2)).unwrap_or(0)
}

/// That of the interface or, if automatic, that of the session.
pub fn language(s: &Service) -> String {
    s.ui().lang.unwrap_or_else(|| {
        let set = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().filter_map(|k| env::var(k).ok()).find(|v| !v.is_empty());
        set.map_or_else(String::new, |v| v.chars().take(2).collect())
    })
}
