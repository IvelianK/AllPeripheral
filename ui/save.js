// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// The Save button of each device. Everything is saved as it changes: this checks it, sends again what the device lacks, and tells what failed.
"use strict";

/// The device being saved.
let saving = null;
/// How the last save of each device ended, until something changes in it.
const reports = {};
/// The devices whose details are open.
const detailed = new Set();
/// The onboard profile that could not be written in each device, and why.
const unstored = {};
/// How to apply the draft of each key panel.
const commits = {};

/// Why something is not saved, and what to do about it.
const REASONS = {
  asleep: () => [t("The device is asleep or turned off"), t("Wake it up or turn it on, and try again.")],
  busy: () => [t("Another program is using the device"), t("Close the program of its maker if it is open, and try again.")],
  permission: () => [t("This computer does not let AllPeripheral use the device"), state.system === "linux" ? t("You have no permission to open it. On Linux, check that the udev rules are installed.") : t("Close the program of its maker if it is open, and try again.")],
  cut: () => [t("The connection with the device failed"), t("Unplug it, plug it in again and try again.")],
  other: () => [t("The device kept another value"), t("Try again or choose another value. The program of its maker may be changing it.")],
  refused: () => [t("The device does not accept it"), t("Try again or choose another value.")],
  invalid: () => [t("It cannot be changed right now"), t("It may depend on another setting. Change that one first and try again.")],
  profile: () => [t("It was chosen for another onboard profile"), t("Change to that profile and try again.")],
  gone: () => [t("The device does not offer it right now"), t("It may depend on another setting. Change that one first and try again.")],
  full: () => [t("There is no room left on the disk"), t("Free some space and try again. Until then, these changes can be lost.")],
  locked: () => [t("This computer does not let AllPeripheral write its settings file"), t("Check the permissions of its folder and try again. Until then, these changes can be lost.")],
  disk: () => [t("The settings file could not be written"), t("Try again. Until then, these changes can be lost.")],
};

const unsaved = (id, d) => (d.missed?.length ?? 0) + (id in unstored ? 1 : 0);

/// The state of the button: its class and its words.
function saveState(d) {
  const n = unsaved(current, d);
  if (saving === current) return ["busy", t("Saving…")];
  if (n) return ["bad", t("Not saved: {}", num(n))];
  if (state.disk) return ["bad", REASONS[state.disk]()[0]];
  if (dirty()) return ["draft", t("Unsaved changes")];
  return ["good", d.error ? t("Saved on this computer") : t("All saved")];
}

/// A setting that failed, with what was asked for and what there is.
function missLine(d, m) {
  const s = d.settings.find((s) => s.id === m.id);
  const now = s && !d.unread.includes(s.id) ? s.value : null;
  const show = (v) => turning(s, { next: [v] }) + (s.unit ? ` ${t(s.unit)}` : "");
  const what = s && m.keys.length ? names(s, m.keys)
    : s && m.want !== null ? (now === null || same(now, m.want) ? show(m.want) : t("you chose {} and it has {}", show(m.want), show(now))) : "";
  return el("li", {}, t(m.label), ...(what ? [": ", what] : []), ...(m.why === "invalid" ? [el("p", { className: "help" }, t(m.text))] : []));
}

function saveDetails(d) {
  const r = reports[current], out = [];
  const list = d.missed ?? [];
  for (const why of Object.keys(REASONS).filter((w) => w === state.disk || list.some((m) => m.why === w))) {
    const all = list.filter((m) => m.why === why), [what, todo] = REASONS[why]();
    out.push(el("section", { className: "failed" }, el("h3", {}, what), ...(all.length ? [el("ul", {}, ...all.map((m) => missLine(d, m)))] : []), hint(todo),
      ...(all.some((m) => m.kept) && ["asleep", "busy", "permission", "cut"].includes(why) ? [hint(t("What was already saved on this computer reaches the device by itself when it answers."))] : [])));
  }
  if (current in unstored) out.push(el("section", { className: "failed" }, el("h3", {}, t("The memory of the device was not saved")), hint(unstored[current].why)));
  if (unsaved(current, d) || state.disk) out.push(el("div", { className: "actions" }, ...(unsaved(current, d) ? [button(t("Discard"), giveUp, { title: t("Keep what the device has now") })] : []), button(t("Try again"), tryAgain)));
  if (r) {
    const here = r.saved - r.memory;
    const lines = [
      ...(r.memory ? [t("Saved in the memory of the device: {}.", num(r.memory))] : []),
      ...(here ? [t("Saved on this computer: {}. AllPeripheral puts them back when the device connects. Without it, the device may forget them.", num(here))] : []),
      ...(here && !state.autostart ? [t('Turn on "Start with the computer" in Preferences so that it happens by itself.')] : []),
      ...(!r.saved && !r.waiting.length && !unsaved(current, d) ? [t("You have not changed anything here yet, so there is nothing to save.")] : []),
      ...(r.unseen.length ? [t("Sent, but the device does not let us check it: {}.", r.unseen.map((l) => t(l)).join(", "))] : []),
    ];
    if (lines.length) out.push(el("section", {}, ...(r.saved ? [el("h3", {}, t("Saved"))] : []), ...lines.map(hint)));
    if (r.waiting.length) out.push(el("section", {}, el("h3", {}, t("Saved, but not in use right now")), el("ul", {}, ...r.waiting.map(([label, text]) => el("li", {}, t(label), el("p", { className: "help" }, t(text)))))));
    if (d.slots && !d.error) out.push(el("section", {}, deviceMemory(d)));
  }
  return out;
}

function saveBar(d) {
  const [kind, text] = saveState(d);
  const some = !!(unsaved(current, d) || state.disk || reports[current]);
  const open = some && detailed.has(current);
  const more = button(t("Details"), () => { open ? detailed.delete(current) : detailed.add(current); drawSave(); }, { ariaExpanded: String(open), ...(open && { "aria-controls": "save-details" }) });
  const save = button(t("Save"), () => saveAll(true), { className: "primary", title: `${t("Save")} (Ctrl+S)`, "aria-keyshortcuts": "Control+S", ariaDisabled: String(saving === current) });
  return el("section", { className: `save ${kind}`, ariaLabel: t("Save") },
    ...(open ? [el("div", { className: "details", id: "save-details", tabIndex: 0, role: "group", ariaLabel: t("Details") }, ...saveDetails(d))] : []),
    el("div", { className: "bar" }, el("span", { className: "state" }, text), ...(some ? [more] : []), save));
}

/// Draws only the button, which changes while the rest of the page must not.
function drawSave() {
  const old = document.querySelector("main > .save"), d = state?.devices[current];
  if (!old || !d) return;
  const at = old.contains(document.activeElement) && document.activeElement.textContent;
  const next = saveBar(d);
  old.replaceWith(next);
  if (at !== false) ([...next.querySelectorAll("button")].find((b) => b.textContent === at) ?? next.querySelector(".bar .primary")).focus({ preventScroll: true });
}

/// `show`: the details open however it ends, not only if something fails.
async function saveAll(show = false) {
  const id = current;
  if (saving || !state?.devices[id]) return;
  // What is being typed counts once its field is left.
  const field = document.activeElement;
  if (field?.matches("input")) { field.blur(); if (field.isConnected) field.focus({ preventScroll: true }); }
  saving = id;
  drawSave();
  let ok = false;
  try {
    while (busy) await new Promise((done) => setTimeout(done, 50));
    for (const k of Object.keys(drafts)) await commits[k]?.();
    ok = await send("save", { device: id });
    if (ok) {
      reports[id] = state.saved;
      const d = state.devices[id], n = d ? unsaved(id, d) : 0;
      if (show || n || state.disk) detailed.add(id);
      if (n) say(t("Not saved: {}", num(n)), true);
      else if (state.disk) say(REASONS[state.disk]()[0], true);
      else say(t("All saved"));
    }
  } finally {
    saving = null;
    drawSave();
  }
}

async function tryAgain() {
  const id = current, left = unstored[id];
  await saveAll(true);
  if (left) await storeIn(id, left.slot);
}

/// The device stays as it is, and what failed is not tried again.
async function giveUp() {
  const id = current;
  delete unstored[id];
  if (await send("save", { device: id, give_up: true }, t("Discarded. The device keeps what it has now."))) delete reports[id];
  drawSave();
}

async function storeIn(id, slot) {
  if (await send("profile", { device: id, action: "store", slot }, t("Saved to the device"))) delete unstored[id];
  else unstored[id] = { slot, why: wrong };
  refreshed();
}

/// To copy what is in use to an onboard profile of the device, which then works without the program.
function deviceMemory(d) {
  const slots = Array.from({ length: d.slots }, (_, i) => ({ value: i + 1, label: t("Onboard profile {}", i + 1) }));
  const id = current;
  let slot = 1;
  const store = primary(t("Save to device"), async () => {
    if (await ask(t("Save to the memory of the device?"), t("The current settings will replace onboard profile {}. The first time, what can be read and restored of that profile is saved on this computer.", slot), t("Save")) && (await trusted(id))) await storeIn(id, slot);
  });
  return row({ label: t("Device memory") }, el("div", { className: "fields" }, choice(t("Target onboard profile"), slots, slot, (n) => (slot = n)), store));
}

addEventListener("keydown", (e) => {
  if (!(e.ctrlKey || e.metaKey) || e.altKey || e.shiftKey || e.key.toLowerCase() !== "s" || capturing || testing || !state?.devices[current] || document.querySelector("dialog[open]")) return;
  e.preventDefault();
  if (!e.repeat) saveAll();
});
