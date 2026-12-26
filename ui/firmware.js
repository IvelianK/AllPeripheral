// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Updates: the firmware of each device and where its maker publishes new ones.
"use strict";

/// `FwupdStatus`. The rest are "Working…".
const FWUPD = { 2: () => t("Reading the file…"), 3: () => t("Reading the file…"), 4: () => t("The device is restarting…"), 5: () => t("Writing. Do not unplug it."), 6: () => t("Checking what was written…"), 8: () => t("Downloading…"), 9: () => t("Reading the device…"), 10: () => t("Erasing. Do not unplug it."), 11: () => t("Waiting for your password…"), 14: () => t("It is waiting for you: follow the steps of its maker.") };

const outside = (text, href, label) => el("a", { href, target: "_blank", rel: "noreferrer", ariaLabel: label }, text);

function firmwareRow(d) {
  const about = d.version === null ? t("It does not say its version. The program of its maker does.") : d.usb ? t("USB version {}", d.version) : t("Version {}", d.version);
  const link = d.url ? outside(d.front ? t("Site of {}", d.maker) : t("Updates from {}", d.maker), d.url, t("{}, for {}", d.front ? t("Site of {}", d.maker) : t("Updates from {}", d.maker), d.name)) : el("span", { className: "help" }, t("We know of no official page"));
  return row({ label: d.name, help: about }, link);
}

async function fwupdInstall(d) {
  const notes = [
    t("Do not unplug it or turn off the computer until it finishes. If it is cut off, the device may stop working."),
    d.battery !== null ? t("Its battery is at {}%.", d.battery) : t("If it has a battery, charge it to at least half and connect it with its cable."),
    ...(d.ac ? [t("The computer has to be plugged in.")] : []),
    ...(d.new.minutes ? [t("It takes about {} minutes.", d.new.minutes)] : []),
    t("fwupd downloads it from the LVFS, which will see your IP address, and the system may ask for your password."),
  ];
  if (await ask(t("Update {}?", d.name), notes.join(" "), t("Update"), `${d.version} → ${d.new.version}${d.new.message ? `\n${d.new.message}` : ""}`)) sendPart("firmware", { do: "install", id: d.id, version: d.new.version });
}

function fwupdRow(f, d) {
  const n = d.new;
  if (!n) return row({ label: d.name, help: `${t("Version {}", d.version || "?")}. ${d.why || (d.can ? t("Nothing newer is published") : t("fwupd cannot update it"))}` });
  const low = !d.ready && d.battery !== null && d.least !== null && d.battery < d.least;
  return row({ label: d.name, help: [`${d.version} → ${n.version}`, n.summary, low && t("Charge it first: it needs {}% of battery.", d.least)].filter(Boolean).join(". ") }, el("div", { className: "fields" },
    ...(n.url ? [outside(t("What changes"), n.url, t("What changes in {}", d.name))] : []),
    button(t("Update"), () => fwupdInstall(d), { disabled: f.busy || !d.ready, ariaLabel: t("Update {}", d.name) })));
}

function fwupdPanel(f) {
  const check = async () => {
    if (await ask(t("Check for updates?"), t("fwupd, the updater of your system, downloads the list from the LVFS (fwupd.org), which will see your IP address. Nothing is installed until you ask for it."), t("Check"))) sendPart("firmware", { do: "check" });
  };
  const nodes = [title(t("Install from here"), button(t("Check for updates"), check, { disabled: f.busy })), hint(t("With fwupd, the updater of Linux. It only offers what the makers themselves publish there."))];
  if (f.now) {
    const bar = el("progress", { max: 100, ariaLabel: t("Updating {}", f.now.name) });
    if (f.now.percent !== null) bar.value = f.now.percent;
    nodes.push(el("div", { className: "notice updating", role: "status" }, el("b", {}, t("Updating {}", f.now.name)), el("span", {}, FWUPD[f.now.status]?.() ?? t("Working…")), bar));
  } else if (f.busy) nodes.push(hint(t("Checking…")));
  if (f.error) nodes.push(el("p", { className: "bad-text", role: "alert" }, t(f.error)));
  if (f.done) {
    const { name, from, to, error } = f.done;
    const text = error ? t("{} was not updated: {}", name, t(error)) : to === null ? t("{} has not come back yet. Unplug it, plug it in again and check its version.", name) : to === from ? t("{} still says {}. It may need to be unplugged and plugged in again.", name, to) : t("{} is now on version {}", name, to);
    nodes.push(el("p", { className: error ? "bad-text" : "notice", role: "status" }, text));
  }
  if (f.devices) nodes.push(f.devices.length ? panel(...f.devices.toSorted((a, b) => !!b.new - !!a.new).map((d) => fwupdRow(f, d))) : hint(t("fwupd does not know any of the connected devices. The parts of the computer itself are not shown here.")));
  return nodes;
}

const steps = (head, ...all) => el("div", { className: "panel" }, el("h3", {}, head), el("ol", { className: "steps" }, ...all.map((s) => el("li", {}, s))));

PARTS.firmware = {
  label: "Updates", icon: "firmware", every: 3000,
  view: (data) => [
    title(t("Updates"), button(t("Read again"), () => sendPart("firmware", { do: "read" }, t("Done")))),
    hint(t("The version each device has and the official page where its maker publishes new ones. AllPeripheral never writes firmware and does not look for new versions: compare them there.")),
    data.devices.length ? panel(...data.devices.map(firmwareRow)) : hint(t("No device is connected.")),
    ...(data.devices.some((d) => d.usb && d.version !== null) ? [hint(t("The USB version is the one the cable or the receiver announces. Most makers write the firmware there, but it may not match the number on their page."))] : []),
    ...(data.fwupd ? fwupdPanel(data.fwupd) : []),
    pair(
      steps(t("Before updating"), t("Connect it with its cable, straight to the computer, and charge its battery to at least half."), t("Export your settings in Preferences: many updates erase the ones in the device."), t("Close AllPeripheral if the program of the maker does not find the device: only one of them can talk to it."), t("Download it only from the page of the maker, and for your exact model.")),
      steps(t("While it updates and after"), t("Do not unplug it, turn it off or let the computer sleep."), t("If it has a receiver, update it too: they usually go together."), t("When it finishes, unplug it, plug it in again and press Read again: the version should have changed."), t("Import your settings if they were lost."))),
  ],
};
