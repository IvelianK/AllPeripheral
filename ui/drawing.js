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

/// Where each button of a mouse is: its name, its place in the drawing and the side its name goes on.
const PLACES = [
  [/^Left( click)?$/, "left", 0], [/^Right( click)?$/, "right", 1],
  [/^(Middle( click)?|Wheel|Wheel click)$/, "wheel", 1],
  [/^Scroll up$/, "up", 1], [/^Scroll down$/, "down", 1],
  [/^(Scroll left|Leftward)$/, "tiltleft", 0], [/^(Scroll right|Rightward)$/, "tiltright", 1],
  [/^(Forward|Left front|Left, top)$/, "lf", 0], [/^(Back|Left rear|Left, bottom)$/, "lr", 0], [/^(Left, middle|Side)$/, "lm", 0],
  [/^(Forward, right side|Right front|Right, top)$/, "rf", 1], [/^(Back, right side|Right rear|Right, bottom)$/, "rr", 1], [/^Right, middle$/, "rm", 1],
  [/^(Sniper button|DPI shift)$/, "thumb", 0], [/^Fire button$/, "fire", 0],
  [/^(DPI|DPI button|DPI up)$/, "top1", 1], [/^(DPI down|Wheel mode)$/, "top2", 1], [/^Profile( button)?$/, "top3", 1],
];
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
  thumb: [edge(14, 224, 24), 20.5, 236], fire: [edge(19, 80, 26), 25.5, 93],
  top1: [dome(150), 100, 157.5], top2: [dome(170), 100, 177.5], top3: [dome(190), 100, 197.5],
};
// The thumb pad of the mice with twelve buttons.
const PAD = Array.from({ length: 12 }, (_, i) => [["rect", { x: 34 + (i % 3) * 18, y: 148 + Math.floor(i / 3) * 19, width: 16, height: 17, rx: 3 }], 42 + (i % 3) * 18, 156.5 + Math.floor(i / 3) * 19]);

/// The buttons of a mouse with their places. Those nobody knows where they are go down the middle.
function laid(keys) {
  let extra = 0;
  const rows = [0, 0];
  const used = new Set();
  return keys.map((k) => {
    const pad = k.label.match(/^(?:Side(?: button)?|Six-button plate) (\d+|[A-F])$/)?.[1];
    const n = pad && (/\d/.test(pad) ? +pad : pad.charCodeAt(0) - 64);
    let [, at, side] = PLACES.find(([re]) => re.test(k.label)) ?? [];
    if (used.has(at)) at = undefined;
    used.add(at);
    const spot = n && n <= 12 ? PAD[n - 1] : SPOTS[at] ?? [dome(212 + (extra % 5) * 20), 100, 219.5 + (extra++ % 5) * 20];
    side = n ? 0 : side ?? (rows[0] <= rows[1] ? 0 : 1);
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

const picture = (d) => (d.category === "mouse" ? mousePicture() : d.category === "headset" ? headsetPicture() : icon("keyboard"));

/// Knobs, wheels and buttons outside the grid of a keyboard. They are drawn apart, by control.
const APART = /^(Knob|Lever|Dial|Wheel|Roller|Encoder|Media button|Macro button)\b/;
const GLYPHS = { left: "↺", right: "↻", press: "•", up: "↑", down: "↓", once: "1×", twice: "2×", "three times": "3×" };
function apart(keys, buttons) {
  const all = Map.groupBy(keys, (k) => k.label.split(",")[0]);
  return el("div", { className: "extras" }, ...[...all].map(([name, list]) => {
    for (const k of list) {
      const how = k.label.slice(name.length + 2);
      buttons.get(k.id).firstChild.textContent = GLYPHS[how] ?? (how ? t(how) : list.length > 1 ? GLYPHS.once : "•");
    }
    return el("div", { className: /^(Knob|Lever|Dial|Wheel|Roller|Encoder)/.test(name) ? "control knob" : "control" }, el("small", {}, t(name)), el("div", {}, ...list.map((k) => buttons.get(k.id))));
  }));
}

// What the browser calls the keys of a wheel or of a media button.
const MEDIA = { AudioVolumeDown: /^Knob( \d+)?, left/, AudioVolumeUp: /^Knob( \d+)?, right/, AudioVolumeMute: /^Knob( \d+)?, press/, MediaPlayPause: /^Media button$/, MediaTrackNext: /^Media button, twice/, MediaTrackPrevious: /^Media button, three/ };
const CLICKS = [/^Left( click)?$/, /^(Middle( click)?|Wheel)$/, /^Right( click)?$/, /^(Back|Left rear)$/, /^(Forward|Left front)$/];
const CLICK_NAMES = ["Left", "Middle", "Right", "Back", "Forward"];
/// Faster than this between letting go and pressing again is not a finger, but a worn switch.
const BOUNCE = 40;

/// The test under way: it survives a redraw of the page.
let testing = null;

function startTest(device, keys, isMouse) {
  stopTest();
  const off = new AbortController();
  const hits = new Map();
  const find = (re) => keys.find((k) => re.test(k.label));
  const it = (testing = { device, hits, off, last: "", rate: 0, top: 0, bounced: new Map(), show: () => {} });
  const press = (k, name, down) => {
    const id = k?.id ?? name;
    const h = hits.get(id) ?? { n: 0, up: -Infinity, down: false };
    const now = performance.now();
    if (down && !h.down) {
      h.n++;
      if (now - h.up < BOUNCE) it.bounced.set(name, (it.bounced.get(name) ?? 0) + 1);
      it.last = name;
    }
    if (!down) h.up = now;
    h.down = down;
    hits.set(id, h);
    it.show();
  };
  // A turn has no release.
  const turn = (k, name) => { press(k, name, true); setTimeout(() => testing === it && press(k, name, false), 120); };
  const on = (type, f, more) => addEventListener(type, f, { signal: off.signal, capture: true, passive: false, ...more });
  const inside = (e) => e.target.closest?.(".test-area");
  if (isMouse) {
    const click = (down) => (e) => {
      // Back and Forward would leave the page.
      if (e.button > 2) e.preventDefault();
      if (!inside(e) && e.button < 3) return;
      e.preventDefault();
      const k = find(CLICKS[e.button] ?? /^$/);
      press(k, k ? cap(k.label) : t(CLICK_NAMES[e.button] ?? "Other"), down);
    };
    on("mousedown", click(true));
    on("mouseup", click(false));
    for (const type of ["contextmenu", "auxclick"]) on(type, (e) => inside(e) && e.preventDefault());
    on("wheel", (e) => {
      if (!inside(e)) return;
      e.preventDefault();
      const label = Math.abs(e.deltaX) > Math.abs(e.deltaY) ? (e.deltaX < 0 ? "Scroll left" : "Scroll right") : e.deltaY < 0 ? "Scroll up" : "Scroll down";
      turn(find(new RegExp(`^${label}$`)), t(label));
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
      const k = MEDIA[e.code] ? find(MEDIA[e.code]) : keys.find((k) => k.label === label);
      press(k, k ? cap(k.label) : label ? cap(label) : e.code || e.key, down);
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
    const total = [...testing.hits.values()].reduce((n, h) => n + h.n, 0);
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
  return el("div", { className: `block work${mine ? " test-area" : ""}` }, ...(board ? [board] : []), el("div", { className: "edit" }, hint(`${help} ${t("Nothing is stored.")}`), facts, el("div", { className: "actions" }, start)));
}
