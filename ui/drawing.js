// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// The device drawn: what can be picked on it, and the test that lights up what is pressed.
"use strict";

function shape(tag, props, ...children) {
  const e = document.createElementNS("http://www.w3.org/2000/svg", tag);
  for (const [k, v] of Object.entries(props)) e.setAttribute(k, v);
  e.append(...children);
  return e;
}

/// Where each button of a mouse is, by its name.
const PLACES = [
  [/^Left( click)?$/, "left"], [/^Right( click)?$/, "right"], [/^(Middle( click)?|Wheel|Wheel click|Wheel button)$/, "wheel"],
  [/^Scroll up$/, "up"], [/^Scroll down$/, "down"], [/^(Scroll left|Leftward)$/, "tiltleft"], [/^(Scroll right|Rightward)$/, "tiltright"],
  [/^(Forward|Left front|Left, top)$/, "lf"], [/^(Back|Left rear|Left, bottom)$/, "lr"], [/^(Left, middle|Side)$/, "lm"],
  [/^(Forward, right side|Right front|Right, top)$/, "rf"], [/^(Back, right side|Right rear|Right, bottom)$/, "rr"], [/^Right, middle$/, "rm"],
  [/^(Sniper button|DPI shift|Hypershift|Easy-Shift button)$/, "thumb"], [/^G-Shift button$/, "ring"], [/^Fire button$/, "fire"],
  [/^(DPI|DPI button|DPI up)$/, "top1"], [/^(DPI down|Wheel mode)$/, "top2"], [/^Profile( button)?$/, "top3"], [/^Bottom$/, "bottom"],
];
const FIRST = ["left", "right", "wheel", "lr", "lf"];
/// Those only known by a number, by model: from Piper for Logitech and from rivalcfg for SteelSeries (THIRD_PARTY.md).
/// A list starts at button 1. `p` and a number is a place of the thumb pad.
const NUMBERED = [
  [/G502 X/, ["left", "right", "wheel", "lr", "f3", "lf", "tiltleft", "tiltright", "top1", "f1", "f2"]],
  [/G(502|402)/, [...FIRST, "f3", "f2", "f1", "top1", "tiltright", "tiltleft"]],
  [/G60[24]/, ["left", "right", "wheel", "p7", "p4", "p1", "p8", "p5", "p2", "f2", "f1", "tiltleft", "tiltright"]],
  [/G90[03]/, [...FIRST, "rr", "rf", "top1", "top2", "tiltleft", "tiltright"]],
  [/G300/, { 8: "top1", 9: "top2" }], [/G600/, { 7: "top1", 8: "top2" }],
  [/MX518/, [...FIRST, "top1", "top0", "top2"]],
  [/G303 Shroud/i, ["left", "right", "wheel", "lf", "lr", "top1"]],
  [/Rival 500/, { 6: "p1", 7: "p4", 8: "p7", 9: "thumb", 11: "f1", 12: "f2", 13: "rf" }],
  [/Rival 6[05]0/, { 6: "f3" }], [/Rival 5\b/, { 6: "p1", 7: "p2", 8: "f2" }], [/Aerox 5/, { 7: "p2", 8: "p1", 9: "f2" }],
];
/// The place of button `n` of the `count` that a mouse has.
function numbered(model, n, count) {
  const list = NUMBERED.find(([re]) => re.test(model))?.[1];
  if (list) return Array.isArray(list) ? list[n - 1] : list[n];
  if (!/^(Logitech|G\d|PRO|MX)/.test(model)) return undefined;
  return [...FIRST, ...(count === 8 && /PRO/i.test(model) ? ["bottom", "rr", "rf"] : count === 6 ? ["top1"] : [])][n - 1];
}
const BODY = "M100 8C150 8 171 42 173 100C175 150 180 182 178 232C175 292 145 322 100 322C55 322 25 292 22 232C20 182 25 150 27 100C29 42 50 8 100 8Z";
const edge = (x, y, height) => ["rect", { x, y, width: 13, height, rx: 5 }];
const dome = (y) => ["rect", { x: 89, y, width: 22, height: 15, rx: 5 }];
const arrow = (d) => ["path", { d }];
/// Outline of each place and where its number goes.
const SPOTS = {
  left: [["path", { d: "M96 11C54 13 33 45 31 100L30 128C52 137 75 140 96 140Z" }], 60, 84],
  right: [["path", { d: "M104 11C146 13 167 45 169 100L170 128C148 137 125 140 104 140Z" }], 140, 84],
  wheel: [["rect", { x: 89, y: 56, width: 22, height: 50, rx: 11 }], 100, 81],
  up: [arrow("M100 30L112 48H88Z"), 100, 42], down: [arrow("M100 132L112 114H88Z"), 100, 120],
  tiltleft: [arrow("M66 81L82 69V93Z"), 76, 81], tiltright: [arrow("M134 81L118 69V93Z"), 124, 81],
  lf: [edge(15, 112, 40), 21.5, 132], lm: [edge(15, 156, 20), 21.5, 166], lr: [edge(13, 180, 40), 19.5, 200],
  rf: [edge(172, 112, 40), 178.5, 132], rm: [edge(172, 156, 20), 178.5, 166], rr: [edge(174, 180, 40), 180.5, 200],
  f1: [edge(27, 42, 24), 33.5, 54], f2: [edge(19, 70, 24), 25.5, 82], f3: [edge(16, 97, 13), 22.5, 103.5],
  thumb: [edge(14, 224, 24), 20.5, 236], fire: [edge(19, 80, 26), 25.5, 93], ring: [edge(168, 72, 36), 174.5, 90],
  top0: [dome(34), 100, 41.5], bottom: [dome(302), 100, 309.5], top1: [dome(150), 100, 157.5], top2: [dome(170), 100, 177.5], top3: [dome(190), 100, 197.5],
};
// The thumb pad of the mice with twelve buttons.
const PAD = Array.from({ length: 12 }, (_, i) => [["rect", { x: 34 + (i % 3) * 18, y: 148 + Math.floor(i / 3) * 19, width: 16, height: 17, rx: 3 }], 42 + (i % 3) * 18, 156.5 + Math.floor(i / 3) * 19]);

/// The buttons of a mouse with their places. Those nobody knows where they are go down the middle.
function laid(keys, model = "") {
  let extra = 0;
  const rows = [0, 0];
  const used = new Set();
  const number = (k) => +(k.label.match(/^Button (\d+)$/)?.[1] ?? 0);
  const count = keys.filter(number).length;
  return keys.map((k) => {
    const pad = k.label.match(/^(?:Side(?: button)?|Six-button plate) (\d+|[A-F])$/)?.[1];
    const n = pad && (/\d/.test(pad) ? +pad : pad.charCodeAt(0) - 64);
    let at = n && n <= 12 ? `p${n}` : PLACES.find(([re]) => re.test(k.label))?.[1] ?? numbered(model, number(k), count);
    if (used.has(at)) at = undefined;
    used.add(at);
    const spot = PAD[at?.match(/^p(\d+)$/)?.[1] - 1] ?? SPOTS[at] ?? [dome(212 + (extra % 5) * 20), 100, 219.5 + (extra++ % 5) * 20];
    const side = !at ? +(rows[0] > rows[1]) : +/^(right|wheel|up|down|tiltright|top|bottom|r)/.test(at);
    return { ...k, spot, x: side, w: 1, row: rows[side]++ };
  });
}

function mousePicture(keys = []) {
  return shape("svg", { class: "mouse", viewBox: "0 0 200 330", "aria-hidden": "true" },
    shape("path", { class: "body", d: BODY }),
    ...(keys.length ? [] : [shape("path", { class: "crease", d: "M100 9V56M100 106V140M30 128C52 137 75 140 100 140S148 137 170 128" }), shape("rect", { class: "crease", x: 89, y: 56, width: 22, height: 50, rx: 11 })]),
    ...keys.map((k, i) => {
      const [[tag, props], x, y] = k.spot;
      return shape("g", { class: "spot", "data-key": k.id }, shape(tag, props), shape("text", { x, y }, String(i + 1)));
    }));
}

const headsetPicture = () => shape("svg", { class: "headset", viewBox: "0 0 240 200", "aria-hidden": "true" },
  shape("path", { class: "band", d: "M42 124V104A78 78 0 0 1 198 104V124" }),
  shape("path", { class: "crease", d: "M42 112V104A78 78 0 0 1 198 104V112" }),
  shape("rect", { class: "body", x: 24, y: 112, width: 38, height: 66, rx: 15 }), shape("rect", { class: "body", x: 178, y: 112, width: 38, height: 66, rx: 15 }),
  shape("path", { class: "crease", d: "M43 178C50 192 72 194 96 190" }), shape("rect", { class: "body", x: 94, y: 183, width: 22, height: 11, rx: 5.5 }));

const picture = (d) => (d.category === "mouse" ? mousePicture() : d.category === "headset" ? headsetPicture() : icon({ controller: "controllers", deck: "deck", accessory: "lights" }[d.category] ?? "keyboard"));

/// Knobs, wheels and buttons that are not keys.
const APART = /^(Knob|Lever|Dial|Wheel|Roller|Encoder|Media button|Button M\d)\b/;
const GLYPHS = { left: "↺", right: "↻", press: "•", up: "↑", down: "↓", once: "1×", twice: "2×", "three times": "3×" };
const MARKS = [[/^Media button/, "▶"], [/^Button M\d/, "M"], [/^Previous/, "◀◀"], [/^Play/, "▶"], [/^Next/, "▶▶"], [/^(Knob|Dial|Lever|Wheel|Roller|Encoder)/, "•"]];
const isControl = (k) => (k.form ?? "key") !== "key";
const nameOf = (k) => k.label.split(",")[0];
const actionOf = (k) => k.label.slice(nameOf(k).length + 2);
const faceOf = (k) => MARKS.find(([re]) => re.test(k.label))?.[1];
const markOf = (k) => GLYPHS[actionOf(k)] ?? faceOf(k);
/// The controls that do several things, each with its list.
const severals = (keys) => [...Map.groupBy(keys.filter(isControl), (k) => [k.row, k.x, nameOf(k)].join()).values()].filter((l) => l.length > 1);

/// The hole of the Fn key, which most keyboards do not let change: the one there is after the space bar.
function missingFn(keys) {
  const space = keys.find((k) => k.id === 61);
  if (!space || keys.some((k) => k.id === 59)) return [];
  const right = keys.filter((k) => k.row === space.row && k.x >= space.x).sort((a, b) => a.x - b.x);
  const at = right.findIndex((k, i) => { const hole = right[i + 1]?.x - k.x - k.w; return hole > 0.9 && hole < 1.6 && right[i + 1].id !== 79; });
  return at < 0 ? [] : [{ ...space, x: right[at].x + right[at].w, w: right[at + 1].x - right[at].x - right[at].w }];
}

/// A control with several actions: one piece, with a zone for each. What each one does opens below it.
function several(list, buttons) {
  const name = t(nameOf(list[0]));
  const piece = el("button", { type: "button", className: `control ${list[0].form}`, ariaLabel: name }, ...list.map((k) => {
    const zone = el("span", { className: `zone at-${{ left: "left", right: "right", up: "up", down: "down", press: "press", "": "main", once: "main" }[actionOf(k)] ?? "more"}`, "aria-hidden": "true" });
    // It is a drawing: the name of the piece is its text.
    zone.dataset.mark = (actionOf(k) === "once" ? faceOf(k) : markOf(k)) ?? "•";
    zone.dataset.key = k.id;
    return zone;
  }));
  piece.classList.toggle("stuck", list.some((k) => buttons.get(k.id).classList.contains("stuck")));
  piece.title = list.map((k) => buttons.get(k.id).title || cap(k.label)).join("\n");
  for (const k of list) buttons.get(k.id).prepend(el("i", { "aria-hidden": "true" }, markOf(k) ?? "•"));
  const strip = el("div", { className: "strip", id: `strip-${list[0].id}-${++segs}`, role: "group", ariaLabel: name, hidden: true }, el("strong", {}, name), ...list.map((k) => buttons.get(k.id)));
  piece.setAttribute("aria-controls", strip.id);
  return { piece, strip, ids: list.map((k) => k.id) };
}

/// Which version the keyboard is, if it does not say it: the one chosen or, until then, what the layout of this computer suggests.
const VERSIONS = ["iso", "ansi", "jis"];
const versionPage = () => `keys ${current}`;
function version() {
  const chosen = state.layout?.[versionPage()]?.[0]?.id;
  if (VERSIONS.includes(chosen)) return chosen;
  if (layout) return layout.get("BracketLeft") === "@" ? "jis" : [undefined, layout.get("Backslash")].includes(layout.get("IntlBackslash")) ? "ansi" : "iso";
  return navigator.language.startsWith("ja") ? "jis" : /^(en-US|zh|ko)/.test(navigator.language) ? "ansi" : "iso";
}
/// The keys as that version has them.
function versioned(keys) {
  const now = version();
  return keys.flatMap((k) => {
    const other = k.other?.find(([name]) => name === now);
    if (!other) return [k];
    if (!other[1]) return [];
    const [row, x, w, h] = other[1];
    return [{ ...k, row, x, w, h }];
  });
}
const versionPick = (keys) => (keys.some((k) => k.other) ? [choice(t("Keyboard version"), VERSIONS.map((v) => ({ value: v, label: v.toUpperCase() })), version(), (id) => send("layout", { page: versionPage(), cards: [{ id, width: 1 }] }))] : []);

// What the browser calls the keys of a wheel or of a media button, what this program calls them and where they come from the factory.
const MEDIA = {
  AudioVolumeDown: ["Volume down", /^Knob( \d+)?, left/], AudioVolumeUp: ["Volume up", /^Knob( \d+)?, right/], AudioVolumeMute: ["Mute", /^Knob( \d+)?, press/],
  MediaPlayPause: ["Play/pause", /^Media button, once/], MediaTrackNext: ["Next track", /^Media button, twice/], MediaTrackPrevious: ["Previous track", /^Media button, three/], MediaStop: ["Stop", /^$/],
};
const settingsTested = () => visible(testing.device, state.devices[testing.device] ?? { settings: [] });
const mapTested = () => state.devices[testing.device]?.launch ?? settingsTested().find((s) => s.type === "key_map" && s.value);
/// Which keys send something, by its name: those that have it assigned now or, of those whose function is not known, the ones that `factory` says.
/// Two with the same function cannot be told apart, so it is both.
function senders(keys, names, factory) {
  const map = mapTested();
  const labels = new Map(map?.actions.map((a) => [a.value, a.label]));
  const now = (k) => { if (k.sends !== undefined) return ownKey(k)?.label; const code = map?.value[k.id]?.n; return labels.get(code) ?? (code?.startsWith(map.combo) ? labels.get(`${map.combo}00${code.slice(6)}`) : undefined); };
  const found = keys.filter((k) => names.includes(now(k)));
  if (found.length) return found;
  // A function by another name, such as that of a key that types something else, does not say that it is not this one.
  const others = new Set([...Object.values(MEDIA).map(([name]) => name), ...state.keys.map((k) => k.label)]);
  return keys.filter((k) => factory(k) && !others.has(now(k)));
}
const CLICKS = [["Left", /^Left( click)?$/], ["Middle", /^(Middle( click)?|Wheel)$/], ["Right", /^Right( click)?$/], ["Back", /^(Back|Left rear)$/], ["Forward", /^(Forward|Left front)$/]];
/// Faster than this between letting go and pressing again is not a finger, but a worn switch.
const BOUNCE = 40;

/// The test under way: it survives a redraw of the page.
let testing = null;

function startTest(device, keys, isMouse) {
  stopTest();
  const off = new AbortController();
  const hits = new Map();
  const it = (testing = { device, hits, off, last: "", rate: 0, top: 0, bounced: new Map(), show: () => {} });
  // `what` is what a shortcut of this program does. It is told a little late, so it says nothing of the switch.
  const press = (found, other, down, what) => {
    const name = found.map((k) => cap(k.label)).join(", ") || other;
    const ids = found.length ? found.map((k) => k.id) : [name];
    const h = hits.get(ids[0]) ?? { n: 0, up: -Infinity, down: false };
    const now = performance.now();
    if (down && (what || !h.down)) {
      h.n++;
      if (!what && now - h.up < BOUNCE) it.bounced.set(name, (it.bounced.get(name) ?? 0) + 1);
      it.last = what ? `${name}: ${what}` : name;
    }
    if (!down) h.up = now;
    h.down = down;
    ids.forEach((id) => hits.set(id, h));
    it.show();
  };
  // A turn has no release.
  const turn = (found, name, what) => { press(found, name, true, what); setTimeout(() => testing === it && press(found, name, false), 120); };
  const on = (type, f, more) => addEventListener(type, f, { signal: off.signal, capture: true, passive: false, ...more });
  const inside = (e) => e.target.closest?.(".test-area");
  hear(true, () => testing === it, (c) => {
    const map = mapTested();
    const found = map ? keys.filter((k) => ["n", "f"].some((layer) => arrives(sentAt(map, k, layer), c))) : [];
    const own = settingsTested().find((s) => s.type === "choice" && s.options.some((o) => CARRIER.test(o.label)) && arrives(sentBy({ ...s, actions: s.options }, s.value), c));
    turn(found, own ? t(own.label) : comboName(c), launched(c) ?? t("Shortcut"));
  });
  if (isMouse) {
    const click = (down) => (e) => {
      // Back and Forward would leave the page.
      if (e.button > 2) e.preventDefault();
      if (!inside(e) && e.button < 3) return;
      e.preventDefault();
      const [name, factory] = CLICKS[e.button] ?? ["Other", /^$/];
      press(senders(keys, [name, `${name} click`], (k) => factory.test(k.label)), t(name), down);
    };
    on("mousedown", click(true));
    on("mouseup", click(false));
    for (const type of ["contextmenu", "auxclick"]) on(type, (e) => inside(e) && e.preventDefault());
    on("wheel", (e) => {
      if (!inside(e)) return;
      e.preventDefault();
      const label = Math.abs(e.deltaX) > Math.abs(e.deltaY) ? (e.deltaX < 0 ? "Scroll left" : "Scroll right") : e.deltaY < 0 ? "Scroll up" : "Scroll down";
      turn(senders(keys, [label], (k) => k.label === label), t(label));
    });
    // The page only sees all the reports of the mouse in browsers with this event.
    let seen = [];
    const raw = "onpointerrawupdate" in window;
    on(raw ? "pointerrawupdate" : "pointermove", (e) => seen.push(...(e.getCoalescedEvents?.() ?? [e]).map((c) => c.timeStamp)), { passive: true });
    const clock = setInterval(() => {
      const from = performance.now() - 500;
      seen = seen.filter((at) => at > from);
      it.rate = seen.length * 2;
      it.top = Math.max(it.top, it.rate);
      it.show();
    }, 250);
    off.signal.addEventListener("abort", () => clearInterval(clock));
  } else {
    let hold;
    const key = (down) => (e) => {
      e.preventDefault();
      if (e.repeat) return;
      if (e.code === "Escape") { clearTimeout(hold); if (down) hold = setTimeout(endTest, 1000); }
      const label = state.keys.find((k) => k.code === e.code)?.label;
      const [name, factory] = MEDIA[e.code] ?? [label];
      press(senders(keys, [name], (k) => (factory ? factory.test(k.label) : k.label === label)), name ? cap(name) : e.code || e.key, down);
    };
    on("keydown", key(true));
    on("keyup", key(false));
  }
}

function stopTest() {
  testing?.off.abort();
  testing = null;
}
const endTest = () => { stopTest(); render(true); };

/// The drawing, lighting up what is pressed.
function tester(d, keys) {
  const isMouse = d.category === "mouse";
  if (isMouse && !keys.length) keys = ["Left", "Right", "Middle", "Scroll up", "Scroll down", "Back", "Forward"].map((label, i) => ({ id: i + 1, label, row: 0, x: 0, w: 1 }));
  const s = { id: "test", label: t("Test"), keys, device: current };
  const mine = testing?.device === current;
  const [, board] = keys.length ? keyboard(s, () => {}, () => {}, true) : [];
  const facts = el("div", { className: "facts" });
  const show = () => {
    if (!mine || !board?.isConnected && !facts.isConnected) return;
    for (const e of board?.querySelectorAll("[data-key]") ?? []) {
      const h = testing.hits.get(+e.dataset.key);
      e.classList.toggle("hit", !!h);
      e.classList.toggle("down", !!h?.down);
      if (e.tagName === "BUTTON") e.dataset.n = h?.n || "";
    }
    const fact = (name, value, bad) => el("div", bad ? { className: "bad-text" } : {}, el("small", {}, name), el("strong", {}, value));
    const total = [...new Set(testing.hits.values())].reduce((n, h) => n + h.n, 0);
    facts.replaceChildren(
      fact(t("Last"), testing.last || "…"), fact(t("Presses"), num(total)),
      ...(isMouse ? [fact(t("Polling rate"), testing.rate ? t("{} Hz approx.", num(testing.rate)) : t("Move the mouse")), fact(t("Highest"), t("{} Hz approx.", num(testing.top)))] : []),
      fact(t("Double clicks by mistake"), testing.bounced.size ? [...testing.bounced].map(([k, n]) => `${k}: ${n}`).join(", ") : t("None"), testing.bounced.size));
  };
  if (mine) testing.show = show;
  const start = mine ? primary(t("Finish"), endTest)
    : primary(t("Start"), () => { startTest(current, keys, isMouse); render(true); });
  const help = isMouse ? t("Press the buttons and turn the wheel over the drawing, and move the mouse quickly to see its polling rate. The browser may show less than the real one.") : t("Press any key: it lights up in the drawing. Hold Esc for one second to finish. Some keys, such as Fn, never reach the computer.");
  if (mine) requestAnimationFrame(show);
  return el("div", { className: `block work${mine ? " test-area" : ""}` }, ...(board ? [board] : []), el("div", { className: "edit" }, hint(`${help} ${t("Nothing is stored.")}${state.shortcuts.length || state.soft?.on ? ` ${t("What AllPeripheral does with a key or button is shown, but not carried out until you finish.")}` : ""}`), facts, el("div", { className: "actions" }, start)));
}
