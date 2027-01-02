// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// What this program does with the keys of a device that keeps no functions of its own, whoever made it.
"use strict";

/// A device this program does not know: there is nothing inside to change.
const isSimple = (id) => id.includes("-simple-");

/// The keys of a device, each with the shortcuts that use it.
function launcher(s) {
  const mouse = state.devices[current].category === "mouse", board = s.keys.length > 20;
  const usage = (k) => [...state.media, ...state.keys].find((u) => u.key === k.sends);
  const of = (k) => state.shortcuts.filter((o) => o.keys.key === k.sends);
  const panel = el("div", { className: "edit" });
  const box = el("div", { className: "block work" });
  let change;
  const [groups, drawn] = keyboard(s, (b, k) => {
    const own = has("shortcuts") && usage(k) ? of(k) : [];
    const does = own.map((o) => (o.keys.mods ? `${comboName(o.keys)}: ${describe(o.action)}` : describe(o.action)));
    b.title = [cap(k.label), ...does].join(". ");
    b.classList.toggle("stuck", own.some((o) => stuck(o.keys)));
    if (!own.length) return;
    b.ariaLabel = b.title;
    b.append(" ", el("span", { className: "now" }, does[0]), ...(mouse || !board ? [] : [pictureOf({ ...s, sends: k.sends }, undefined)]));
  }, (ids) => {
    change = undefined;
    const k = ids.length === 1 && s.keys.find((k) => k.id === ids[0]), u = k && usage(k);
    if (!k) return panel.replaceChildren(hint(t("Pick one to make it launch a macro, a scene, a program or a change of audio, of lights or of any device.")));
    if (!has("shortcuts")) return panel.replaceChildren(el("h3", {}, cap(k.label)), hint(t("To use it, turn on Shortcuts and scenes in Preferences.")));
    if (!u) return panel.replaceChildren(el("h3", {}, cap(k.label)), hint(t("This one cannot launch anything by itself, but it goes with the others in a shortcut.")));
    const [parts, open] = u.alone ? fixedControl(s, k) : [[el("h3", {}, cap(k.label)), hint(t("This key writes, so it needs Ctrl, Alt or Win to launch something."))]];
    change = open;
    const more = of(k).filter((o) => o.keys.mods || !u.alone).map((o) => shortcutRow(o, state.shortcuts.indexOf(o)));
    const add = button(t("Add a shortcut with this key"), () => editShortcut(undefined, { mods: 5, key: u.key, free: true }));
    if (!u.alone) add.classList.add("primary");
    panel.replaceChildren(...parts, ...more, el("div", { className: "actions" }, add));
  });
  if (!board) box.addEventListener("click", (e) => e.target.closest("[data-key]") && change?.());
  box.append(...(board ? [groups] : []), drawn, panel);
  return box;
}

/// The page of a device this program does not know.
function simplePage(d) {
  const bench = workbench(d, []);
  return [
    title(d.name),
    el("div", { className: "notice row" }, el("div", { className: "name" }, el("p", {}, t("AllPeripheral does not know how to change what is inside this device, such as its lights or its memory.")), hint(t("What does work is launching macros, scenes, programs and more from its keys and buttons. This computer does it, not the device."))),
      outside(t("Ask for support"), deviceForm("Support request", ...modelOf(current, d)), `${t("Ask for support")}: ${d.name}`)),
    ...grid(current, bench ? [bench] : []),
  ];
}
