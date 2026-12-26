// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
"use strict";

/// What the page is measuring. Nothing of it is stored, and it is only read while the page is open.
const pads = { id: null, program: false, frame: null, live: null, sticks: [], count: 0, loop: 0, timer: 0, asking: false, draw: null };
const PAD_ANGLES = 48;

const padFresh = () => (pads.sticks = [0, 1].map(() => ({ far: Array(PAD_ANGLES).fill(0), rest: null, near: [] })));
padFresh();

/// Brand names stay as they are. The rest of the names are translated.
function padButton(id, layout) {
  const own = {
    xbox: { a: "A", b: "B", x: "X", y: "Y", lb: "LB", rb: "RB", lt: "LT", rt: "RT", back: "View", start: "Menu", guide: "Xbox", touch: "Share" },
    playstation: { a: "✕", b: "○", x: "□", y: "△", lb: "L1", rb: "R1", lt: "L2", rt: "R2", back: "Create", start: "Options", guide: "PS", mic: "Mic" },
    nintendo: { a: "B", b: "A", x: "Y", y: "X", lb: "L", rb: "R", lt: "ZL", rt: "ZR", back: "−", start: "+", guide: "Home", touch: "Capture" },
  }[layout][id];
  return own ?? {
    ls: () => t("Left stick, pressed"), rs: () => t("Right stick, pressed"), up: () => t("Up"), down: () => t("Down"), left: () => t("Left"), right: () => t("Right"),
    touch: () => t("Touchpad"), fn1: () => "Fn 1", fn2: () => "Fn 2", paddle1: () => t("Left paddle"), paddle2: () => t("Right paddle"), sl: () => "SL", sr: () => "SR", mic: () => t("Microphone"),
  }[id]();
}

/// The controllers as the browser sees them.
const padsOfBrowser = () => [...(navigator.getGamepads?.() ?? [])].filter((g) => g?.connected);
function padIds(g) {
  const m = g.id.match(/Vendor: ([0-9a-f]{4}) Product: ([0-9a-f]{4})/i) ?? g.id.match(/^([0-9a-f]{4})-([0-9a-f]{4})-/i);
  return m && [parseInt(m[1], 16), parseInt(m[2], 16)];
}
/// The one of the browser that is this controller. Through XInput it does not say which model it is.
function padMatch(c) {
  const all = padsOfBrowser();
  if (c.index !== undefined) return all.find((g) => g.index === c.index);
  return all.find((g) => { const i = padIds(g); return i && i[0] === c.vid && i[1] === c.pid; }) ?? (c.layout === "xbox" ? all.find((g) => !padIds(g)) : undefined);
}

const padData = () => partData.controllers;
/// Those of the program, and after them the ones only the browser sees.
function padList() {
  const list = [...(padData()?.controllers ?? [])];
  const taken = new Set(list.filter((c) => c.connected).map((c) => padMatch(c)?.index));
  for (const g of padsOfBrowser()) if (!taken.has(g.index)) list.push({ id: `browser-${g.index}`, index: g.index, name: g.id.replace(/ \((?:STANDARD GAMEPAD )?Vendor.*| \(XInput.*/, "") || t("Controller"), type: t("Only the browser sees it"), layout: "xbox", connected: true });
  return list;
}

/// Both ways of reading end up the same: values from 0 to 1, and up and right positive.
function padFromBrowser(g) {
  const value = (i) => g.buttons[i]?.value ?? 0;
  const [lx = 0, ly = 0, rx = 0, ry = 0] = g.axes;
  return { buttons: Array.from({ length: 25 }, (_, i) => value(i)), sticks: [[lx, -ly], [rx, -ry]] };
}
function padFromProgram(p) {
  const buttons = Array.from({ length: 25 }, (_, i) => (p.buttons >> i) & 1);
  [buttons[6], buttons[7]] = p.triggers.map((v) => v / 255);
  const [a, b, c, d] = p.sticks.map((v) => v / 32767);
  return { buttons, sticks: [[a, b], [c, d]] };
}

function padMeasure([x, y], s) {
  const far = Math.hypot(x, y);
  if (far > 0.5) {
    const i = Math.floor(((Math.atan2(y, x) / Math.PI + 1) / 2) * PAD_ANGLES) % PAD_ANGLES;
    s.far[i] = Math.max(s.far[i], far);
  }
  // At rest: half a second near the centre and hardly moving.
  s.near = far < 0.3 ? [...s.near.filter((n) => performance.now() - n[0] < 700), [performance.now(), x, y, far]] : [];
  const [first] = s.near;
  if (first && performance.now() - first[0] > 500 && s.near.every(([, a, b]) => Math.hypot(a - x, b - y) < 0.03)) s.rest = Math.max(s.rest ?? 0, ...s.near.map((n) => n[3]));
}
/// How far from a circle its edge is, once it has been gone all the way round.
const padRound = (s) => (s.far.every(Boolean) ? (s.far.reduce((n, v) => n + Math.abs(v - 1), 0) / PAD_ANGLES) * 100 : null);
/// Enough to cover how much it moves on its own, with some margin.
const padZone = (s) => (s.rest === null ? null : Math.min(90, Math.max(3, Math.ceil(s.rest * 100) + 2)));

function padCurrent() {
  const list = padList();
  return list.find((c) => c.id === pads.id) ?? list.find((c) => c.connected) ?? list[0];
}

/// Asks the program, which stops reading on its own when nobody asks. The list of controllers is asked for less often.
async function padAsk(c) {
  if (pads.asking || document.hidden || stopped || current !== "controllers") return;
  const look = pads.program && c?.reads && !c.live?.emulates;
  const due = performance.now() - (pads.asked ?? -9999) > 2800;
  if (!due && !(pads.program && c?.reads)) return;
  pads.asking = true;
  try {
    const lease = look && performance.now() - (pads.leased ?? -9999) > 1000;
    if (lease) pads.leased = performance.now();
    const at = orders;
    const data = await api("part/controllers", lease ? { do: "look", id: c.id } : undefined);
    pads.live = data.controllers.find((o) => o.id === c?.id)?.live ?? null;
    if (due && !busy && at === orders) {
      pads.asked = performance.now();
      const still = (d) => JSON.stringify(d, (k, v) => (["pad", "motion", "rate", "battery"].includes(k) ? undefined : v));
      const changed = still(data) !== still(padData() ?? null);
      partData.controllers = data;
      if (changed) document.querySelector("dialog[open]") ? (shown = "") : refreshed();
    }
  } catch (e) {
    pads.asked = performance.now();
    if (!padData()) say(e.message, true);
  } finally {
    pads.asking = false;
  }
}

function padStart() {
  if (pads.timer) return;
  pads.timer = setInterval(() => padAsk(padCurrent()), 60);
  const turn = () => {
    pads.loop = requestAnimationFrame(turn);
    const c = padCurrent();
    if (padsOfBrowser().length !== pads.count) {
      pads.count = padsOfBrowser().length;
      if (padData()) render(true);
      return;
    }
    const g = c && !pads.program && padMatch(c);
    pads.frame = g ? padFromBrowser(g) : pads.program && pads.live?.pad ? padFromProgram(pads.live.pad) : null;
    pads.frame?.sticks.forEach((s, i) => padMeasure(s, pads.sticks[i]));
    pads.draw?.();
  };
  pads.loop = requestAnimationFrame(turn);
}
function padStop() {
  clearInterval(pads.timer);
  cancelAnimationFrame(pads.loop);
  Object.assign(pads, { timer: 0, loop: 0, draw: null, live: null, frame: null, asked: undefined, leased: undefined });
}

const padOrder = (c, body, done) => sendPart("controllers", { id: c.id, ...body }, done);
/// It is changed here too: the next change may come before the answer to this one.
const padSave = (c, change) => padOrder(c, { do: "save", profile: Object.assign(c.profile, change) }, t("Saved"));

/// A drawing of our own of each family. `data-b` says which button each part is.
function padDrawing(layout) {
  const label = (x, y, text, size = 13) => shape("text", { x, y: y + size * 0.36, "font-size": size }, text);
  const button = (b, x, y, r, text) => shape("g", { "data-b": b }, shape("circle", { cx: x, cy: y, r }), ...(text ? [label(x, y, text, text.length > 2 ? 8 : 13)] : []));
  const pill = (b, x, y, w, h, text) => shape("g", { "data-b": b }, shape("rect", { x: x - w / 2, y: y - h / 2, width: w, height: h, rx: h / 2 }), ...(text ? [label(x, y, text, 9)] : []));
  const names = { xbox: ["A", "B", "X", "Y"], playstation: ["✕", "○", "□", "△"], nintendo: ["B", "A", "Y", "X"] }[layout];
  const sony = layout === "playstation";
  const face = (x, y) => [button(0, x, y + 24, 12.5, names[0]), button(1, x + 24, y, 12.5, names[1]), button(2, x - 24, y, 12.5, names[2]), button(3, x, y - 24, 12.5, names[3])];
  const cross = (x, y) => [[12, 0, -1], [13, 0, 1], [14, -1, 0], [15, 1, 0]].map(([b, dx, dy]) => shape("g", { "data-b": b }, shape("rect", { x: x + dx * 15 - 8, y: y + dy * 15 - 8, width: 16, height: 16, rx: 3 })));
  const stick = (b, x, y) => shape("g", {}, shape("circle", { cx: x, cy: y, r: 25, class: "well" }), shape("g", { "data-b": b, "data-stick": b - 10 }, shape("circle", { cx: x, cy: y, r: 17 })));
  const trigger = (b, x, text) => shape("g", { "data-trigger": b }, shape("rect", { x: x - 28, y: 4, width: 56, height: 16, rx: 7 }), shape("rect", { x: x - 28, y: 4, width: 0, height: 16, rx: 7, class: "fill" }), label(x, 12, text, 9));
  const shoulder = { xbox: ["LB", "RB", "LT", "RT"], playstation: ["L1", "R1", "L2", "R2"], nintendo: ["L", "R", "ZL", "ZR"] }[layout];
  const parts = sony
    ? [...cross(82, 82), ...face(278, 82), stick(10, 130, 130), stick(11, 230, 130), pill(17, 180, 74, 84, 40), pill(8, 124, 58, 11, 18), pill(9, 236, 58, 11, 18), button(16, 180, 122, 9, "PS"), pill(18, 180, 143, 22, 7)]
    : [stick(10, 82, 82), ...cross(130, 132), ...face(278, 82), stick(11, 230, 132), button(8, 152, 74, 8, layout === "nintendo" ? "−" : ""), button(9, 208, 74, 8, layout === "nintendo" ? "+" : ""), button(16, layout === "nintendo" ? 200 : 180, layout === "nintendo" ? 98 : 54, layout === "nintendo" ? 8 : 12), pill(17, layout === "nintendo" ? 160 : 180, layout === "nintendo" ? 98 : 92, 16, layout === "nintendo" ? 14 : 9)];
  return shape("svg", { viewBox: "0 0 360 222", class: "pad", role: "img", "aria-label": t("Drawing of the controller. The buttons light up when you press them.") },
    shape("path", { class: "body", d: sony ? "M70 40 Q180 28 290 40 Q322 44 334 92 L350 172 Q354 212 326 214 Q306 214 290 180 L276 160 L84 160 L70 180 Q54 214 34 214 Q6 212 10 172 L26 92 Q38 44 70 40Z" : "M72 40 Q180 26 288 40 Q322 46 334 96 L350 170 Q356 210 328 214 Q306 216 282 184 Q270 168 250 166 L110 166 Q90 168 78 184 Q54 216 32 214 Q4 210 10 170 L26 96 Q38 46 72 40Z" }),
    trigger(6, 82, shoulder[2]), trigger(7, 278, shoulder[3]), pill(4, 82, 31, 66, 13, shoulder[0]), pill(5, 278, 31, 66, 13, shoulder[1]), ...parts);
}

/// Where a stick is, how far it has reached each way and its dead zones.
function padPlot(zones) {
  const dot = shape("circle", { r: 4, class: "dot" });
  const edge = shape("path", { class: "edge" });
  const svg = shape("svg", { viewBox: "-60 -60 120 120", class: "plot", "aria-hidden": "true" }, shape("circle", { r: 50, class: "ring" }), shape("path", { d: "M-50 0H50M0 -50V50", class: "ring" }),
    ...(zones ? [shape("circle", { r: zones.inner / 2, class: "zone" }), shape("circle", { r: zones.outer / 2, class: "limit" })] : []), edge, dot);
  return [svg, ([x, y], s) => {
    dot.setAttribute("cx", x * 50);
    dot.setAttribute("cy", -y * 50);
    const at = (i) => { const a = ((i + 0.5) / PAD_ANGLES) * 2 * Math.PI - Math.PI, r = s.far[i % PAD_ANGLES] * 50; return `${Math.cos(a) * r} ${-Math.sin(a) * r}`; };
    // Only between neighbours that have both been reached.
    edge.setAttribute("d", s.far.map((r, i) => (r && s.far[(i + 1) % PAD_ANGLES] ? `M${at(i)}L${at(i + 1)}` : "")).join(""));
  }];
}

const padFact = (name) => { const out = el("strong", {}, "…"); return [el("div", {}, el("small", {}, name), out), (v) => out.textContent !== v && (out.textContent = v)]; };
const percent = (v) => `${num(Math.round(v * 10) / 10)} %`;

function padTest(c) {
  const art = padDrawing(c.layout);
  const groups = [...art.querySelectorAll("[data-b]")];
  const sticks = [...art.querySelectorAll("[data-stick]")];
  const triggers = [...art.querySelectorAll("[data-trigger]")];
  const [pressed, setPressed] = padFact(t("Pressed"));
  const [pull, setPull] = padFact(t("Triggers"));
  const [rate, setRate] = padFact(t("Polling rate"));
  const plots = [0, 1].map((i) => padPlot(c.profile && c.profile[i ? "right" : "left"]));
  const facts = [0, 1].map(() => [padFact(t("Position")), padFact(t("Drift at rest")), padFact(t("Circularity error")), padFact(t("Recommended dead zone"))]);
  const motion = [0, 1].map(() => [0, 1, 2].map(() => el("meter", { min: -32768, max: 32767, value: 0 })));
  const gyro = el("div", { className: "facts pad-motion", hidden: true }, ...[t("Gyroscope"), t("Accelerometer")].map((name, i) => el("div", {}, el("small", {}, name), ...motion[i].map((m, k) => el("label", {}, "XYZ"[k], m)))));
  const none = hint("");
  const ids = padData()?.buttons ?? [];
  pads.draw = () => {
    if (!art.isConnected) return;
    const f = pads.frame;
    const wait = f ? "" : !pads.program ? t("Press any button: until then, the browser does not say that there is a controller.") : pads.live?.error ? t(pads.live.error) : t("Waiting for the controller to answer.");
    if (none.textContent !== wait) none.textContent = wait;
    none.hidden = !wait;
    const buttons = f?.buttons ?? [];
    for (const g of groups) g.classList.toggle("down", buttons[g.dataset.b] > 0.1);
    for (const g of triggers) g.querySelector(".fill").setAttribute("width", 56 * (buttons[g.dataset.trigger] ?? 0));
    sticks.forEach((g, i) => g.setAttribute("transform", f ? `translate(${f.sticks[i][0] * 9} ${-f.sticks[i][1] * 9})` : ""));
    setPressed(buttons.flatMap((v, i) => (v > 0.1 && ids[i] ? [padButton(ids[i], c.layout)] : [])).join(", ") || t("None"));
    setPull([6, 7].map((i) => percent((buttons[i] ?? 0) * 100)).join(" / "));
    setRate(!pads.program ? (c.reads ? t("Read it with AllPeripheral") : t("Unknown")) : pads.live?.rate ? t("{} Hz approx.", num(pads.live.rate)) : "…");
    pads.sticks.forEach((s, i) => {
      const at = f?.sticks[i] ?? [0, 0];
      const [[, where], [, drift], [, round], [, zone]] = facts[i];
      plots[i][1](at, s);
      where(at.map((v) => num(Math.round(v * 100) / 100 || 0)).join(" / "));
      drift(s.rest === null ? t("Let go of it") : percent(s.rest * 100));
      round(padRound(s) === null ? t("Turn it all the way round") : percent(padRound(s)));
      zone(padZone(s) === null ? "…" : percent(padZone(s)));
    });
    const m = pads.program && pads.live?.motion;
    gyro.hidden = !m;
    if (m) motion.flat().forEach((e, i) => (e.value = m[i]));
  };
  const source = c.reads && !c.live?.emulates ? [choice(t("Read it with"), [{ value: false, label: t("Browser") }, { value: true, label: "AllPeripheral" }], pads.program, (v) => { pads.program = v; pads.live = null; padFresh(); render(true); })] : [];
  const use = (i) => { const z = padZone(pads.sticks[i]); z === null ? say(t("Let go of the stick for a moment first."), true) : padSave(c, { [i ? "right" : "left"]: { ...c.profile[i ? "right" : "left"], inner: z } }); };
  return [
    title(t("Test"), ...source),
    el("div", { className: "panel" }, el("div", { className: "pad-front" }, art, el("div", { className: "block" }, none, el("div", { className: "facts" }, pressed, pull, rate), gyro,
      hint(pads.program ? t("It is read only while this page is open. Between two readings of the page there may be movements that the drawing does not show.") : t("The browser reads it, and only while this page is open. It may not see the buttons of the back."))))),
    pair(...[0, 1].map((i) => panel(el("div", { className: "pad-stick" }, plots[i][0], el("div", { className: "block" }, el("strong", {}, i ? t("Right stick") : t("Left stick")), el("div", { className: "facts" }, ...facts[i].map(([e]) => e)),
      el("div", { className: "actions" }, ...(c.profile ? [button(t("Use the recommended dead zone"), () => use(i))] : []), button(t("Measure again"), () => padFresh()))))))),
  ];
}

function padShake(c) {
  const g = padMatch(c);
  const motor = g?.vibrationActuator;
  const play = (label, strong, weak) => button(label, () => {
    if (c.reads) return padOrder(c, { do: "rumble", strong, weak });
    motor.playEffect("dual-rumble", { duration: 1200, strongMagnitude: strong / 255, weakMagnitude: weak / 255 }).catch((e) => say(e.message, true));
  });
  const pull = (label, left, right) => button(label, () => motor.playEffect("trigger-rumble", { duration: 1200, leftTrigger: left, rightTrigger: right }).catch((e) => say(e.message, true)));
  if (!c.reads && !motor) return [];
  return [row({ label: t("Vibration"), help: t("Each test lasts one second.") }, el("div", { className: "actions" }, play(t("Big motor"), 255, 0), play(t("Small motor"), 0, 255), play(t("Both"), 255, 255), ...(motor?.effects?.includes("trigger-rumble") ? [pull(t("Left trigger"), 1, 0), pull(t("Right trigger"), 0, 1)] : [])))];
}

function padLights(c) {
  const p = c.profile;
  const out = [];
  if (c.color) {
    const pick = el("input", { type: "color", value: p.light ?? "#000040", ariaLabel: t("Light bar") });
    pick.onchange = () => padSave(c, { light: pick.value });
    out.push(row({ label: t("Light bar"), help: t("The controller forgets it when it turns off. With the emulation on, it is set again.") }, pick));
  }
  if (c.players) out.push(row({ label: t("Player lights") }, choice(t("Player lights"), Array.from({ length: c.players + 1 }, (_, value) => ({ value, label: value ? String(value) : t("Off") })), p.player, (player) => padSave(c, { player }))));
  return out;
}

function padShape(c) {
  const p = c.profile;
  const stick = (id, name) => {
    const s = p[id];
    const put = (change) => padSave(c, { [id]: { ...p[id], ...change } });
    return panel(el("strong", { className: "pad-name" }, name),
      row({ label: t("Dead zone at the center") }, slider(`${name}: ${t("Dead zone at the center")}`, { min: 0, max: 50, step: 1, unit: "%" }, s.inner, (inner) => put({ inner }))),
      row({ label: t("Full travel at") }, slider(`${name}: ${t("Full travel at")}`, { min: 55, max: 100, step: 1, unit: "%" }, s.outer, (outer) => put({ outer }))),
      row({ label: t("Curve"), help: t("Above 1, it is softer near the center. Below 1, quicker.") }, slider(`${name}: ${t("Curve")}`, { min: 0.5, max: 3, step: 0.1 }, s.curve / 10, (v) => put({ curve: Math.round(v * 10) }))),
      row({ label: t("Invert horizontally") }, toggle(`${name}: ${t("Invert horizontally")}`, s.flip_x, (flip_x) => put({ flip_x }))),
      row({ label: t("Invert vertically") }, toggle(`${name}: ${t("Invert vertically")}`, s.flip_y, (flip_y) => put({ flip_y }))));
  };
  const trigger = (i, name) => {
    const put = (change) => padSave(c, { triggers: p.triggers.map((o, k) => (k === i ? { ...o, ...change } : o)) });
    return panel(el("strong", { className: "pad-name" }, name),
      row({ label: t("Starts at") }, slider(`${name}: ${t("Starts at")}`, { min: 0, max: 50, step: 1, unit: "%" }, p.triggers[i].from, (from) => put({ from }))),
      row({ label: t("Full travel at") }, slider(`${name}: ${t("Full travel at")}`, { min: 55, max: 100, step: 1, unit: "%" }, p.triggers[i].to, (to) => put({ to }))));
  };
  return [pair(stick("left", t("Left stick")), stick("right", t("Right stick"))), pair(trigger(0, `${t("Left trigger")} (${padButton("lt", c.layout)})`), trigger(1, `${t("Right trigger")} (${padButton("rt", c.layout)})`))];
}

/// What each button does, as one list per button.
function padMap(c) {
  const p = c.profile;
  const ids = padData().buttons;
  const option = (value, label) => el("option", { value }, label);
  const groups = new Map();
  for (const k of state.keys) groups.set(k.group, [...(groups.get(k.group) ?? []), option(JSON.stringify({ t: "key", key: k.key }), cap(k.label))]);
  const plain = (a) => JSON.stringify(a && Object.fromEntries(Object.entries(a).sort(([x], [y]) => (x === "t" ? -1 : y === "t" ? 1 : 0))));
  const list = el("div", { className: "pad-map" });
  const lacks = { xbox: ["mic", "fn1", "fn2", "sl", "sr"], playstation: ["sl", "sr"], nintendo: ["mic", "fn1", "fn2", "paddle1", "paddle2"] }[c.layout];
  for (const id of ids.filter((o) => !lacks.includes(o) || p.map[o])) {
    const name = padButton(id, c.layout);
    // With their section off, only the one it already has.
    const macros = (state.soft?.macros ?? []).filter((m) => has("soft") || (p.map[id]?.t === "macro" && p.map[id].id === m.id));
    const s = el("select", { ariaLabel: t("What {} does", name) },
      option("", t("The usual")), option('{"t":"nothing"}', t("Nothing")),
      el("optgroup", { label: t("Another button") }, ...ids.filter((o) => o !== id && ids.indexOf(o) < 18).map((o) => option(JSON.stringify({ t: "button", button: o }), padButton(o, c.layout)))),
      el("optgroup", { label: t("Mouse") }, ...BUTTONS.map((b, i) => option(JSON.stringify({ t: "mouse", button: i + 1 }), t(b))), option('{"t":"wheel","up":true}', t("Scroll up")), option('{"t":"wheel","up":false}', t("Scroll down"))),
      ...(macros.length ? [el("optgroup", { label: t("Software macros") }, ...macros.map((m) => option(JSON.stringify({ t: "macro", id: m.id }), m.name)))] : []),
      ...[...groups].map(([g, all]) => el("optgroup", { label: t(g) }, ...all.map((o) => o.cloneNode(true)))));
    s.value = p.map[id] ? plain(p.map[id]) : "";
    if (s.selectedIndex < 0) {
      s.prepend(option("?", t("Unknown")));
      s.value = "?";
    }
    s.onchange = () => {
      const { [id]: _, ...rest } = p.map;
      padSave(c, { map: s.value ? { ...rest, [id]: JSON.parse(s.value) } : rest });
    };
    list.append(el("label", { className: p.map[id] ? "changed" : "" }, el("span", {}, name), s));
  }
  return list;
}

/// Everything it takes to emulate, one step at a time. Each step checks itself every few seconds.
function padEmulate(c) {
  const p = c.profile;
  const data = padData();
  if (!data.emulates) return [title(t("Emulation")), panel(hint(t("On macOS there is no emulation: the test, the vibration and the lights work.")))];
  const linux = state.system === "linux";
  const virtual = p.target !== "keys";
  const types = Object.values(p.map).some((a) => !["nothing", "button"].includes(a.t));
  const driver = data.driver || (!linux && !virtual);
  const steps = [];
  const step = (name, ok, ...body) => steps.push(el("li", { className: ok ? "done" : "" }, el("div", { className: "head" }, el("strong", {}, name), el("small", { className: "state" }, ok ? t("Ready") : t("Missing"))), ...body));
  step(t("Choose what games will see"), virtual || types,
    choice(t("Choose what games will see"), [{ value: "keys", label: t("Only keys and mouse") }, { value: "xbox", label: "Xbox 360" }, { value: "playstation", label: "DualShock 4" }], p.target, (target) => padSave(c, { target })),
    hint(virtual ? t("Games see a new controller of that kind, which moves with yours and with the changes of its profile.") : t("Games go on seeing your controller as it is. Only the buttons that have a key, a mouse button or a macro do something else, so give one of them something to do.")));
  if (linux) {
    step(t("Let this user simulate input"), data.driver,
      hint(t("The system has a device for it, /dev/uinput, that usually only the administrator can use. Create the file /etc/udev/rules.d/61-uinput.rules with this line, load the uinput module and restart. From then on, any program you run can simulate input too.")),
      el("code", { className: "pad-code" }, 'KERNEL=="uinput", SUBSYSTEM=="misc", TAG+="uaccess", OPTIONS+="static_node=uinput"'));
  } else if (virtual) {
    step(t("Install ViGEmBus"), data.driver,
      hint(t("It is the driver that makes virtual controllers. Its author retired it in 2023: version 1.22.0 is the last one and it will not get any more fixes. AllPeripheral neither includes it nor installs it: download it from its page, run the installer and come back here.")),
      outside(t("ViGEmBus 1.22.0, official page"), "https://github.com/nefarius/ViGEmBus/releases/tag/v1.22.0"));
  }
  if (virtual) {
    step(t("Hide the real controller"), !p.hide || data.hider,
      row({ label: t("Hide it from games"), help: linux ? t("While the emulation is on, only this program receives what the controller says. Steam can still see it.") : t("Without this, many games see two controllers and everything happens twice. It needs HidHide. While the emulation is on, only this program sees the real one, and when it ends HidHide goes back to how it was.") }, toggle(t("Hide it from games"), p.hide, (hide) => padSave(c, { hide }))),
      ...(linux || data.hider ? [] : [outside(t("HidHide, official page"), "https://github.com/nefarius/HidHide/releases/latest"), hint(t("After installing it, Windows has to be restarted."))]));
    steps.push(el("li", { className: "done" }, row({ label: t("Vibration that reaches the controller") }, slider(t("Vibration that reaches the controller"), { min: 0, max: 100, step: 5, unit: "%" }, p.rumble, (rumble) => padSave(c, { rumble })))));
  }
  if (Object.values(p.map).some((a) => a.t === "macro") && (!state.soft?.on || !has("soft"))) steps.push(el("li", {}, el("p", { className: "notice" }, t("A button of this profile launches a macro, and software macros are turned off. Turn them on in their page, or the button will do nothing."))));
  const ready = (virtual || types) && driver && (!virtual || !p.hide || data.hider);
  const live = c.live?.emulates ? c.live : null;
  const text = !p.on ? t("Off") : live?.stage === "on" ? t("On") : live?.stage === "failed" ? t("It could not start") : t("Waiting for the controller");
  const flip = async (on) => {
    if (on && !(await ask(t("Turn on the emulation?"), t("AllPeripheral will simulate input with what you do on the controller. Many games and tournaments forbid it and their anti-cheat may detect it, or refuse to start while these drivers are there. Turn it off before playing online."), t("Turn on")))) return render(true);
    padOrder(c, { do: "turn", on }, on ? t("Emulation on") : t("Emulation off"));
  };
  const power = toggle(t("Emulation"), p.on, flip);
  power.disabled = !p.on && !ready;
  steps.push(el("li", { className: live?.stage === "on" ? "done" : "" }, row({ label: t("Turn it on"), help: t("It stays on until you turn it off, also the next time the program starts. If the controller disconnects it stops, and it returns with the controller.") }, el("small", {}, text), power), ...(live?.error ? [el("p", { className: "notice bad" }, t(live.error))] : [])));
  return [
    title(t("Emulation")),
    el("p", { className: "notice" }, t("Not tested on real hardware yet.")),
    el("ol", { className: "panel pad-steps" }, ...steps),
    el("details", { className: "panel" }, el("summary", {}, t("If a game sees two controllers")), el("ol", {},
      el("li", {}, t("In the steps above, hide the real controller.")),
      el("li", {}, t("Close the game, turn the emulation on and open the game again: the ones that were already open keep the controller they had.")),
      el("li", {}, t("If you use Steam, turn off Steam Input for that game: it makes another virtual controller.")),
      el("li", {}, t("If the game only listens to the first controller, connect only this one and turn the emulation on before opening the game.")))),
  ];
}

function padChoose(c) {
  // What the browser does not see can only be read by the program.
  Object.assign(pads, { id: c?.id ?? null, live: null, program: !!c?.reads && !padMatch(c) });
  padFresh();
}

function padPage() {
  padStart();
  const data = padData();
  if (!data) return [title(t("Controllers")), hint(t("Loading…"))];
  const list = padList();
  const c = padCurrent();
  if (pads.id !== c?.id) padChoose(c);
  // While it emulates, what the browser sees may be the virtual one.
  if (c?.live?.emulates && c.reads) pads.program = true;
  if (!c) return [title(t("Controllers")), panel(hint(t("No controllers found. Connect one with a cable or over Bluetooth and press any of its buttons.")))];
  const what = (o) => [o.type, !o.connected ? t("Not connected") : o.link === "bluetooth" ? "Bluetooth" : o.link === "usb" ? t("USB cable") : null, o.battery ? (o.battery[1] ? t("{} % approx., charging", o.battery[0]) : t("{} % approx.", o.battery[0])) : null].filter(Boolean).join(" · ");
  const pick = el("div", { className: "tiles pad-list" }, ...list.map((o) => {
    const b = button("", () => { padChoose(o); render(true); }, { ariaPressed: String(o.id === c.id) });
    b.append(el("strong", {}, o.name), el("small", {}, what(o)));
    return b;
  }));
  const out = [title(t("Controllers")), pick];
  if (c.connected) {
    out.push(...padTest(c));
    const can = [...padShake(c), ...(c.profile ? padLights(c) : [])];
    if (can.length) out.push(title(t("Vibration and lights")), ...(c.tested ? [] : [el("p", { className: "notice" }, t("Not tested on real hardware yet."))]), panel(...can));
  }
  if (!c.profile) return out;
  out.push(
    title(t("Profile"), button(t("Forget this profile"), async () => (await ask(t("Delete the profile?"), t('"{}" will be deleted.', c.name), t("Delete"))) && padOrder(c, { do: "forget" }, t("Profile deleted")))),
    el("p", { className: "notice" }, t("The dead zones, curves and buttons of this profile only apply with the emulation on: the controller itself does not store them.")),
    panel(...keptProfiles(c.saved, (body, done) => padOrder(c, body, done), t("They keep everything below and the lights. A scene can change them. None of them turns the emulation on."))),
    ...padShape(c), el("details", { className: "panel", open: pads.map ?? false, ontoggle: (e) => (pads.map = e.target.open) }, el("summary", {}, t("What each button does")), padMap(c)),
    ...padEmulate(c));
  return out;
}

PARTS.controllers = { label: "Controllers", icon: "controllers", own: true, view: padPage, stop: padStop };
