// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// The window where a function is chosen, and how a button of a device launches what this program does.
"use strict";

/// Opens the window and gives back the item chosen, or nothing. `groups` are `{ label, items: [{ label, note, icon, on, ... }] }`.
/// `extra` goes under the search box; `later` receives a function that chooses from there.
function pickOne(heading, groups, extra = [], later) {
  const dialog = $("pick"), list = $("pick-list"), box = $("pick-text");
  groups = groups.filter((g) => g.items.length);
  let at = groups.find((g) => g.items.some((i) => i.on)) ?? groups[0];
  let got;
  const choose = (item) => { got = item; dialog.close(); };
  later?.(choose);
  const card = (i) => {
    const b = button("", () => choose(i), { className: "option", ariaPressed: !!i.on });
    b.append(...(i.icon ? [icon(i.icon)] : []), el("span", { ...(i.lang && { lang: i.lang }) }, i.label), ...(i.note ? [el("small", {}, i.note)] : []));
    return b;
  };
  const draw = () => {
    const asked = plainText(box.value).split(/\s+/).filter(Boolean);
    const found = asked.length ? groups.map((g) => ({ ...g, items: g.items.filter((i) => { const w = plainText(`${i.label} ${i.note ?? ""} ${g.label}`); return asked.every((a) => w.includes(a)); }) })).filter((g) => g.items.length) : [at].filter(Boolean);
    // The closest to what was typed goes first: Enter takes it.
    const same = (i) => plainText(i.label) === plainText(box.value.trim());
    if (asked.length) {
      for (const g of found) g.items.sort((a, b) => same(b) - same(a));
      found.sort((a, b) => same(b.items[0]) - same(a.items[0]));
    }
    list.replaceChildren(...found.map((g) => el("section", { ariaLabel: g.label }, ...(asked.length || groups.length === 1 && g.label ? [el("h3", {}, g.label)] : []), ...(g.help ? [hint(g.help)] : []), el("div", { className: "options" }, ...g.items.map(card)))));
    list.scrollTop = 0;
    $("pick-none").hidden = !!found.length;
    $("pick-groups").hidden = groups.length < 2;
    $("pick-groups").replaceChildren(...groups.map((g) => {
      const b = button(g.label, () => { at = g; box.value = ""; draw(); }, !asked.length && g === at ? { "aria-current": "true" } : {});
      b.append(el("small", {}, String(g.items.length)));
      return b;
    }));
    // In a row, on a narrow screen, the one chosen may be out of view.
    const here = $("pick-groups").querySelector("[aria-current]");
    if (here) $("pick-groups").scrollLeft = here.offsetLeft - $("pick-groups").offsetLeft - 16;
  };
  $("pick-title").textContent = heading;
  $("pick-extra").replaceChildren(...extra);
  $("pick-extra").hidden = !extra.length;
  box.value = "";
  box.placeholder = box.ariaLabel = t("Search");
  $("pick-close").ariaLabel = $("pick-close").title = t("Close");
  $("pick-close").onclick = () => dialog.close();
  box.oninput = draw;
  dialog.onkeydown = (e) => {
    if (capturing) return;
    const all = [...list.querySelectorAll(".option")];
    const now = all.indexOf(document.activeElement);
    if (document.activeElement === box) {
      if (e.key === "Enter" && !e.isComposing && box.value.trim()) { e.preventDefault(); all[0]?.click(); }
      if (e.key === "ArrowDown") { e.preventDefault(); all[0]?.focus(); }
      return;
    }
    if (now < 0 || !e.key.startsWith("Arrow")) return;
    e.preventDefault();
    const side = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
    if (side) return all[now + side]?.focus();
    const down = e.key === "ArrowDown" ? 1 : -1;
    const here = all[now].getBoundingClientRect();
    const near = all.map((b) => [b, b.getBoundingClientRect()]).filter(([, r]) => (r.top - here.top) * down > 4).sort(([, a], [, b]) => Math.abs(a.top - here.top) - Math.abs(b.top - here.top) || Math.abs(a.left - here.left) - Math.abs(b.left - here.left))[0];
    near ? near[0].focus() : down < 0 && box.focus();
  };
  dialog.showModal();
  draw();
  // On a phone the keyboard on the screen would cover the list.
  (matchMedia("(pointer: coarse)").matches ? $("pick-close") : box).focus();
  list.querySelector("[aria-pressed=true]")?.scrollIntoView({ block: "center" });
  return new Promise((ok) => dialog.addEventListener("close", () => ok(got), { once: true }));
}

/// A long list, as a button that opens the window.
function longChoice(label, options, value, commit, other) {
  const now = options.find((o) => o.value === value);
  return button(now?.label ?? other, async () => {
    const got = await pickOne(label, [...Map.groupBy(options, (o) => o.group ?? "")].map(([group, items]) => ({ label: group, items: items.map((o) => ({ ...o, on: o.value === value })) })));
    if (got && got.value !== value) commit(got.value);
  }, { className: "choose", ariaLabel: `${label}: ${now?.label ?? other}`, "aria-haspopup": "dialog" });
}

/// The functions of the buttons of a setting: `actions` are what the device can do, and `combo` how it writes a key with modifiers.
const isKey = (s, code) => !!s.combo && s.combo !== "none" && String(code).startsWith(s.combo) && !String(code).endsWith("00");
/// A key carries its modifiers in the third byte, the ones of the right side in its high half.
const modsOf = (s, code) => (isKey(s, code) ? parseInt(code.slice(4, 6), 16) : 0);
const plainKey = (s, code) => (isKey(s, code) ? `${s.combo}00${code.slice(6)}` : code);
/// The buttons of a controller, some of which are called like a key.
const onPad = (a) => a?.group === "Buttons";
const named = (s, a) => (onPad(a) ? padCap(a.label) : a.group === "Macros" ? t(a.label) : cap(a.label));

/// The media key a control always sends, if this program can take it.
const ownKey = (k) => [...state.media, ...state.keys].find((u) => u.key === k.sends);

/// The keys a function sends, as those of a shortcut.
function sentBy(s, code) {
  if (s.sends) return { mods: 0, key: s.sends };
  const label = s.actions.find((a) => a.value === plainKey(s, code) && !onPad(a))?.label;
  const key = state.keys.find((k) => k.label === label && k.group !== "Modifiers")?.key;
  const m = modsOf(s, code);
  return key && { mods: (m | m >> 4) & 15, key };
}

/// The function that sends those keys, if the device has it.
function sender(s, { mods, key }) {
  if (s.sends) return !mods && key === s.sends ? "" : undefined;
  const label = state.keys.find((k) => k.key === key)?.label;
  const plain = s.actions.find((a) => a.label === label && a.group !== "Macros" && !onPad(a))?.value;
  if (plain === undefined || !mods) return plain;
  return isKey(s, plain) ? `${s.combo}${mods.toString(16).padStart(2, "0")}${plain.slice(6)}` : undefined;
}

const F13 = 0x68;
const CARRIER = /^F(1[3-9]|2[0-4])$/;
const macroOf = (keys) => (has("soft") ? state.soft?.macros.find((m) => F13 + m.id - 1 === keys?.key) : undefined);
const uses = (o, keys) => o.keys.mods === keys.mods && o.keys.key === keys.key;
const shortcutOf = (keys) => keys && has("shortcuts") && state.shortcuts.find((o) => uses(o, keys));

/// What this program does with those keys.
function launched(keys) {
  const mine = shortcutOf(keys), macro = !mine && macroOf(keys);
  return mine ? describe(mine.action) : macro ? `${t("Macro")}: ${macro.name}` : undefined;
}
/// The keys sent by a key of a board.
const sentAt = (s, k, layer) => (k.sends === undefined ? sentBy(s, s.value[k.id]?.[layer]) : ownKey(k) && { mods: 0, key: k.sends });
/// Whether what arrived is what a button sends. A macro takes its key with any modifier.
const arrives = (keys, got) => !!keys && keys.key === got.key && (keys.mods === got.mods || !shortcutOf(keys) && !!macroOf(keys));

/// Why the keys of a button do nothing, if this program knows.
function stuck(keys) {
  const mine = shortcutOf(keys);
  if (mine && state.shortcut_error) return t("The shortcuts do not work: {}.", t(state.shortcut_error));
  if (mine) return mine.busy ? t("It does nothing: another program or the system has the key it sends. Close that program and try again.") : undefined;
  if (macroOf(keys)) return state.soft.on ? state.soft.error && t(state.soft.error) : t("Software macros are turned off.");
}

/// Tells `got` each shortcut that arrives, which the browser never sees, while `going` says so.
/// With `hold` they are not carried out, unless the user is in another window.
async function hear(hold, going, got) {
  let count;
  while (going()) {
    const r = document.hidden ? null : await api("heard", { hold: hold && document.hasFocus() }).catch(() => null);
    if (r && going()) {
      if (r.count > count) r.last.slice(0, r.count - count).reverse().forEach(got);
      count = r.count;
    }
    await new Promise((ok) => setTimeout(ok, 250));
  }
  if (hold) api("heard", { hold: false }).catch(() => {});
}

/// The button that has just been given something of this program, until its panel goes away.
let trying;
function invite(s, keys, layer) {
  trying = undefined;
  if (s.device !== current || !launched(keys) || stuck(keys)) return;
  const d = state.devices[s.device], { active } = slotShown(s.device, d), slot = slotOf(s);
  const managed = slot && d.settings.some((o) => o.id === "managed" && o.value);
  const other = managed ? t("This mouse is not using its own memory. Keep everything in the mouse and its buttons and stages will work on any computer.") : slot && active && slot !== active && t("It is in onboard profile {}, and the device is not using that one.", slot);
  const view = el("div", { className: "help", role: "status" }, other || `${t("Press it to check that it arrives.")}${layer ? ` (${t(layer)})` : ""}`);
  const it = (trying = { device: s.device, keys, view }), from = performance.now();
  refreshed();
  if (!other) setTimeout(() => {
    if (trying !== it || it.done) return;
    // A control with a key of its own does not depend on what the device keeps.
    const why = [...(s.sends ? [t("Another program may be keeping this key, like one that changes the taskbar or the volume: look in its settings for the volume or media keys.")] : [...(d.settings.some((o) => o.id === "profile") ? [t("The device may be using another onboard profile.")] : []), t("The device may keep this function without using it: try another key or button.")]), ADVICE()];
    view.replaceChildren(t("Nothing has arrived yet. If you have already pressed it:"), el("ul", {}, ...why.map((w) => el("li", {}, w))));
  }, 8000);
  hear(false, () => trying === it && !it.done && (view.isConnected || performance.now() - from < 4000), (c) => {
    if (!arrives(keys, c)) return;
    it.done = true;
    view.replaceChildren("✓ ", t("It has arrived: {}", launched(keys) ?? comboName(c)));
  }).then(() => { if (trying === it && !it.done) trying = undefined; });
}

/// What there is to say of the keys a button sends: why they do nothing, or how to check them.
function notes(s, keys) {
  const why = stuck(keys);
  if (why) return [el("p", { className: "bad-text" }, why), ...(shortcutOf(keys) ? [button(t("Try again"), () => saveShortcuts(state.shortcuts, t("Trying again…")))] : [])];
  return trying && keys && trying.device === s.device && uses(trying, keys) ? [trying.view] : [];
}

/// What a function does, in a line.
function functionName(s, code) {
  if (s.sends === undefined && !code) return t("Default");
  if (s.sends !== undefined && !ownKey(s)) return t("Cannot be changed");
  const keys = sentBy(s, code);
  const mine = launched(keys);
  if (mine) return mine;
  if (s.sends !== undefined) return cap(ownKey(s).label);
  const m = modsOf(s, code), a = s.actions.find((a) => a.value === plainKey(s, code));
  return [...MODS.filter(([, bit]) => (m | m >> 4) & bit).map(([n]) => t(n)), a ? named(s, a) : t("Other")].join(" + ");
}

/// The icon of what a function does.
const GROUP_ICONS = { Macros: "macros", Media: "sound", Lighting: "lights", "Key lights": "lights", Mouse: "mouse", "Mouse functions": "mouse", "Mouse and media": "mouse" };
function pictureOf(s, code) {
  const keys = sentBy(s, code), a = shortcutOf(keys)?.action, does = s.actions.find((o) => o.value === plainKey(s, code));
  const own = a && ({ mute: "mic", audio: a.input ? "mic" : "speaker", scene: "home", macro: "macros", profile: "settings", set: "settings", open: "home" })[a.do];
  return icon(own ?? (macroOf(keys) ? "macros" : ["Off", "Disabled"].includes(does?.label) ? "close" : GROUP_ICONS[does?.group] ?? "keyboard"));
}

/// Keys that no keyboard has, to carry something this program does. The last ones first: the macros take the others.
/// Neither Alt nor Win: alone they open menus.
function spare(s) {
  if (s.sends) return { mods: 0, key: s.sends };
  const used = Object.values(s.value ?? {}).flatMap((v) => [v?.n, v?.f]);
  for (let key = F13 + (state.system === "macos" ? 7 : 11); key >= F13; key--) {
    if (state.soft?.macros.some((m) => F13 + m.id - 1 === key)) continue;
    for (const mods of [0, 1, 2, 3]) {
      const code = sender(s, { mods, key });
      if (code !== undefined && !used.includes(code) && !state.shortcuts.some((o) => o.keys.key === key && o.keys.mods === mods)) return { mods, key };
    }
  }
}

const full = () => void say(t("There are no free keys from F13 to F24. Delete a shortcut that uses one."), true);

/// The function that does that, with a shortcut made for it if there was none the device can send.
async function carrying(s, action) {
  const old = state.shortcuts.find((o) => !o.busy && same(o.action, action) && sender(s, o.keys) !== undefined);
  if (old) return sender(s, old.keys);
  const keys = spare(s);
  if (!keys) return full();
  const code = sender(s, keys);
  return (await saveShortcuts([...state.shortcuts.filter((o) => !uses(o, keys)), { keys, action }])) ? code : undefined;
}

/// Software macros only run once turned on, and that is asked first.
const turnedOn = async () => state.soft.on || (await flipSoft(true));
const forMacro = async (s, id) => ((await turnedOn()) ? sender(s, { mods: 0, key: F13 + id - 1 }) ?? carrying(s, { do: "macro", id }) : undefined);

/// What this program does, as functions of a button. `run` gives the function to assign.
function programItems(s, code) {
  const now = sentBy(s, code), mine = shortcutOf(now), macro = !mine && macroOf(now);
  const items = [];
  const can = s.sends || s.actions.some((a) => CARRIER.test(a.label));
  if (!can) return items;
  if (state.soft && has("soft")) {
    items.push(...state.soft.macros.map((m) => ({ label: m.name, note: t("Software macro"), icon: "macros", on: macro?.id === m.id || mine?.action.do === "macro" && mine.action.id === m.id, run: () => forMacro(s, m.id) })));
  }
  if (has("shortcuts")) {
    const does = (a) => mine && same(mine.action, a);
    const scenes = state.scenes.map((o) => ({ do: "scene", name: o.name }));
    const mute = { do: "mute" };
    items.push(...scenes.map((a) => ({ label: a.name, note: t("Scene"), icon: "home", on: does(a), run: () => carrying(s, a) })));
    const others = state.shortcuts.filter((o, i, all) => !["scene", "mute", "lights", "macro"].includes(o.action.do) && all.findIndex((x) => same(x.action, o.action)) === i);
    items.push(...others.map((o) => ({ label: describe(o.action), note: `${t("Shortcut")}: ${comboName(o.keys)}`, icon: "shortcuts", on: does(o.action), run: () => carrying(s, o.action) })));
    if (state.audio?.inputs?.length) items.push({ label: t("Mute or unmute the microphone"), icon: "mic", on: does(mute), run: () => carrying(s, mute) });
    const lights = { do: "lights" };
    if (lit().length) items.push({ label: t("Turn the lights off or on"), icon: "lights", on: does(lights), run: () => carrying(s, lights) });
    items.push({ label: t("New action…"), note: t("Settings, audio, programs or scenes"), icon: "add", run: () => {
      const keys = spare(s);
      if (!keys) return full();
      const code = sender(s, keys);
      const at = state.shortcuts.indexOf(shortcutOf(keys));
      return new Promise((ok) => editShortcut(at < 0 ? undefined : at, keys, () => ok(code), ok));
    } });
  }
  if (state.soft && has("soft")) items.push({ label: t("New macro…"), note: t("Record keys and clicks"), icon: "add", run: async () => {
    if (!(await turnedOn())) return;
    const id = await newMacro(softMacros());
    return id && forMacro(s, id);
  } });
  return items;
}

/// Asks for the function of a button. Gives back its code, or nothing.
async function pickFunction(s, code, heading) {
  const mods = MODS.map(([n, bit]) => [bit, el("input", { type: "checkbox", checked: !!((modsOf(s, code) | modsOf(s, code) >> 4) & bit) }), t(n)]);
  const held = () => mods.reduce((a, [bit, c]) => a | (c.checked ? modsOf(s, code) & bit << 4 || bit : 0), 0);
  const finish = (value) => (isKey(s, value) ? `${s.combo}${held().toString(16).padStart(2, "0")}${value.slice(6)}` : value);
  let choose;
  const keyed = s.actions.some((a) => isKey(s, a.value));
  const listen = listener((key, down) => {
    const found = s.actions.find((a) => isKey(s, a.value) && a.label === key?.label);
    if (!found) return say(t("That key cannot be recorded."), true);
    mods.forEach(([, c], i) => (c.checked = down[i]));
    choose({ value: found.value });
  });
  // A macro for the memory of the device is made here too. If it brings several functions, one is chosen.
  const memory = state.devices[s.device]?.settings.find((o) => o.type === "macros");
  const make = async () => {
    const actions = () => { const now = state.devices[s.device]?.settings.find((o) => o.id === s.id); return now && local({ ...now, actions: now.actions ?? now.options }, s.device); };
    const before = new Set(actions()?.actions.map((a) => a.value));
    if (!(await newMacro(local(memory, s.device)))) return;
    const now = actions(), added = now?.actions.filter((a) => !before.has(a.value)) ?? [];
    return added.length === 1 ? added[0].value : now && pickFunction({ ...s, actions: now.actions }, code, heading);
  };
  const groups = [
    { label: t("Macros, shortcuts and scenes"), help: t("AllPeripheral has to be running for these. The rest are done by the device itself."), items: programItems(s, code) },
    ...[...Map.groupBy(s.actions.filter((a) => !s.carriers || !CARRIER.test(a.label)), (a) => a.group ?? "Functions")].map(([g, list]) => ({ label: t(g), items: list.map((a) => ({ label: named(s, a), value: a.value, on: a.value === plainKey(s, code) && !shortcutOf(sentBy(s, code)) && !macroOf(sentBy(s, code)) })) })),
  ];
  if (s.type === "key_map" && memory?.value) {
    const add = { label: t("New macro…"), note: t("Device memory"), icon: "add", run: make }, mine = groups.find((g) => g.label === t("Macros"));
    mine ? mine.items.push(add) : groups.push({ label: t("Macros"), items: [add] });
  }
  const got = await pickOne(heading, groups, keyed ? [listen, el("div", { className: "fields holding", role: "group", ariaLabel: t("Held with the key") }, el("span", {}, t("Held with the key")), ...mods.map(([, c, n]) => el("label", {}, c, n)))] : [], (f) => (choose = f));
  return got && (got.run ? got.run() : finish(got.value));
}

/// A control that always sends the same media key, whatever the device was told (`sends`): this program takes that key as a shortcut.
/// Gives back what goes in the panel, and what opens its window if there is something to choose.
function fixedControl(s, k) {
  const own = ownKey(k), name = el("h3", {}, cap(k.label));
  if (!own || !has("shortcuts")) return [[name, hint(own ? t('The keyboard always sends "{}" with this control. To change it, turn on Shortcuts and scenes in Preferences.', cap(own.label)) : t("This control cannot be changed: the keyboard stores another function but does not use it, and no program can see it being pressed."))]];
  const c = { ...s, sends: k.sends }, mine = shortcutOf(sentBy(c));
  const open = async () => {
    const factory = { label: cap(own.label), note: t("Default"), on: !mine, run: () => mine && saveShortcuts(state.shortcuts.filter((o) => !uses(o, mine.keys))) };
    const got = await pickOne(t("Function of {}", cap(k.label)), [{ label: "", items: [factory, ...programItems(c)] }]);
    if (((await got?.run()) ?? false) !== false) invite(c, sentBy(c));
  };
  return [[
    name, el("p", { className: "now" }, mine ? describe(mine.action) : cap(own.label)),
    ...notes(c, sentBy(c)),
    primary(t("Change function"), open),
    hint(own.group === "Mouse" ? t("AllPeripheral does what you choose while it is running, whatever mouse it comes from. The button goes on doing what it always does.") : state.devices[s.device]?.launch ? t('While it is running, AllPeripheral takes "{}" and does what you choose, whatever device it comes from.', cap(own.label)) : t('The keyboard always sends "{}" with this control. AllPeripheral takes it and does what you choose while it is running, also when it comes from another keyboard.', cap(own.label))),
  ], open];
}

/// A button that can only take functions of its own device, or be handed over to this program.
function ownButton(s) {
  const f = { ...s, actions: s.options, carriers: true };
  const now = s.value === null ? t("Unknown") : functionName(f, s.value);
  const control = row(s, button(now, async () => {
    const next = await pickFunction(f, s.value, t("Function of {}", s.label));
    if (next !== undefined && next !== s.value && (await set(s, next))) invite(f, sentBy(f, next));
  }, { className: "choose", ariaLabel: `${s.label}: ${now}`, "aria-haspopup": "dialog" })), more = notes(f, sentBy(f, s.value));
  return more.length ? el("div", { className: "block" }, control, ...more) : control;
}
