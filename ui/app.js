// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
"use strict";
const $ = (id) => document.getElementById(id);
// The key arrives in the fragment, which never reaches the server, and is removed from the address bar. The browser may still keep it in its history.
if (location.hash.length > 1) {
  sessionStorage.token = location.hash.slice(1);
  history.replaceState(null, "", location.pathname);
}

const LANGS = { en: "English", es: "Español", de: "Deutsch", fr: "Français", it: "Italiano", pt: "Português", ja: "日本語", ko: "한국어", ru: "Русский", zh: "简体中文" };
const REPO = "https://github.com/IvelianK/AllPeripheral";

let state = null;
let stopped = false;
let shown = "";
let current = sessionStorage.device;
/// The last device shown, so that the page does not jump to another one if it goes away.
let seen;
let busy = 0;
/// How many changes have been sent, to discard an answer asked for before one of them.
let sent = 0;
/// A slider is being dragged, for example.
let held = false;
/// A key is being waited for.
let capturing = false;
/// Whether the page can be redrawn without erasing what is being typed, dragged or pressed.
function quiet() {
  const e = document.activeElement;
  const writing = ["text", "number"].includes(e?.type) && e.value !== e.defaultValue && !e.closest("dialog");
  return !busy && !held && !capturing && !writing;
}
/// Unapplied edits in the key panels, by setting. They survive a redraw.
const drafts = {};
const dirty = () => Object.keys(drafts).length > 0;
// Keys picked in each setting, and settings whose picked keys are already applied: the next pick starts again.
const picks = {};
const applied = new Set();
// Boards on screen.
const boards = new Set();
// The last colors by key of each device, to get them back after trying another effect.
const drawings = {};
const picked = (id) => (picks[id] ??= new Set());

let lang = "en";
let exact = {};
let patterns = [];

const fill = (s, args) => { let i = 0; return s.replace(/\{\}/g, () => args[i++] ?? ""); };
const num = (v) => v.toLocaleString(lang, { maximumFractionDigits: 2 });

/// Translates a text written in English, either here (with `{}` and its values) or by the service (already filled in).
function t(s, ...args) {
  if (args.length) return fill(exact[s] ?? s, args);
  if (Object.hasOwn(exact, s)) return exact[s];
  const n = s.match(/^(\d+\.\d+)( (?:mm|ms|s|min|h|dB|V))$/);
  if (n) return num(+n[1]) + n[2];
  for (const [re, out] of patterns) {
    const m = s.match(re);
    if (m) return fill(out, m.slice(1).map((a) => t(a)));
  }
  return s;
}

/// Legend of a key on the keyboard of whoever is looking, where the browser tells it. Other alphabets also have Latin legends.
let layout;
function cap(label) {
  const c = label.length === 1 && !/\d/.test(label) && layout?.get(state.soft?.keys.find((k) => k.label === label)?.code);
  if (!c || !/^[\p{Script=Latin}\P{L}]$/u.test(c)) return t(label);
  const upper = c.toUpperCase();
  return upper.length === 1 ? upper : c;
}

async function setLang(wanted) {
  const all = wanted ? [wanted] : navigator.languages.map((l) => l.slice(0, 2).toLowerCase());
  const next = all.find((l) => l in LANGS) ?? "en";
  if (next === lang && document.documentElement.lang === next && $("macro-record").textContent) return;
  let dict = {};
  let got = next;
  if (next !== "en") dict = await fetch(`lang/${next}.json`).then((r) => { if (!r.ok) throw r; return r.json(); }).catch(() => ((got = "en"), {}));
  lang = got;
  exact = dict;
  const escape = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  // The longest first, so that a general pattern does not hide a precise one.
  patterns = Object.entries(dict).filter(([k]) => k.includes("{}")).sort((a, b) => b[0].length - a[0].length)
    .map(([k, v]) => [new RegExp(`^${k.split("{}").map(escape).join("(.+?)")}$`, "s"), v]);
  document.documentElement.lang = lang;
  for (const e of document.querySelectorAll("[data-t]")) e.textContent = t((e.dataset.t ||= e.textContent));
  $("macro-record").textContent = t("Record");
  $("devices").ariaLabel = t("Devices");
}

function el(tag, props = {}, ...children) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (k in e) e[k] = v;
    else e.setAttribute(k, v);
  }
  e.append(...children);
  return e;
}

function icon(name) {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  const use = document.createElementNS("http://www.w3.org/2000/svg", "use");
  svg.setAttribute("class", "icon");
  svg.setAttribute("aria-hidden", "true");
  use.setAttribute("href", `#i-${name}`);
  svg.append(use);
  return svg;
}

let timer;
function say(text, bad = false) {
  // With a dialog open, whatever is outside it is neither visible nor announced.
  (document.querySelector("dialog[open]") ?? document.body).append($("status"));
  $("status").textContent = text;
  $("status").classList.toggle("bad", bad);
  clearTimeout(timer);
  timer = setTimeout(() => ($("status").textContent = ""), bad ? 9000 : 2500);
}

async function api(path, body) {
  const headers = { Authorization: `Bearer ${sessionStorage.token ?? ""}` };
  if (body) headers["Content-Type"] = "application/json";
  let r;
  try {
    r = await fetch(`/api/${path}`, { method: body ? "POST" : "GET", headers, body: body && JSON.stringify(body) });
  } catch {
    throw new Error(t("AllPeripheral is not running. Open it again."));
  }
  const data = await r.json();
  if (r.status === 401) throw new Error(t("This tab has expired. Open AllPeripheral again."));
  if (!r.ok) throw new Error(t(data.error));
  return data;
}

/// Waits until a dialog is free: a second question must not take the answer to the first.
const closed = async (id) => { while ($(id).open) await new Promise((ok) => $(id).addEventListener("close", ok, { once: true })); };

async function ask(title, text, yes, detail = "") {
  await closed("ask");
  $("ask-title").textContent = title;
  $("ask-text").textContent = text;
  $("ask-detail").textContent = detail;
  $("ask-detail").hidden = !detail;
  $("ask-yes").textContent = yes;
  $("ask").returnValue = "no";
  $("ask").showModal();
  return new Promise((ok) => $("ask").addEventListener("close", () => ok($("ask").returnValue === "yes"), { once: true }));
}

async function send(path, body, done) {
  busy++;
  sent++;
  try {
    state = await api(path, body);
    await setLang(state.ui.lang);
    if (done) say(done);
    return true;
  } catch (e) {
    say(e.message, true);
    state = await api("state").catch(() => state);
    return false;
  } finally {
    busy--;
    if (quiet()) render(true);
    else shown = "";
  }
}

/// Asks once per session before changing a model nobody has tested.
async function trusted(id = current) {
  await closed("ask");
  const d = state.devices[id];
  if (!d || d.verified || sessionStorage[`ok ${id}`]) return true;
  if (!(await ask(t("Untested model"), t("Nobody has tested {} with this app yet. Its commands come from other free projects, not from the manufacturer. Some may not work, and what the device does not let us read cannot be restored.", d.name), t("Continue")))) return false;
  sessionStorage[`ok ${id}`] = 1;
  return true;
}

/// Whether edits in a key panel can be lost.
async function leave() {
  if (dirty() && !(await ask(t("Discard the changes?"), t("The changes to the selected keys are not applied yet."), t("Discard")))) return false;
  for (const k in drafts) delete drafts[k];
  return true;
}

/// Applies what a key panel holds. If it fails, the panel keeps it.
async function apply(s, value) {
  const draft = drafts[s.id];
  const keys = [...picked(s.id)];
  delete drafts[s.id];
  applied.add(s.id);
  if ((await set(s, value)) || !draft) return;
  if (s.device !== current || drafts[s.id] !== undefined) return;
  applied.delete(s.id);
  picks[s.id] = new Set(keys);
  drafts[s.id] = draft;
  render(true);
}

async function set(setting, value) {
  if (setting.soft) return send("soft", { on: state.soft.on, macros: value }, t("Saved"));
  const { device = current } = setting;
  if (!(await trusted(device))) return render(true);
  const ok = await send("set", { device, setting: setting.id, value }, t("Applied and saved"));
  if (ok && state.devices[device]?.unread.includes(setting.id)) say(t("Sent and saved. The device does not let us check it."));
  return ok;
}

const button = (label, onclick, props = {}) => {
  const b = el("button", { type: "button", ...props }, label);
  b.onclick = onclick;
  return b;
};
const primary = (label, onclick) => button(label, onclick, { className: "primary" });

function slider(label, { min, max, step, unit }, value, commit) {
  const show = (v) => (unit ? `${num(v)} ${t(unit)}` : num(v));
  const out = el("output", {}, value === null ? t("Unknown") : show(value));
  const r = el("input", { type: "range", min, max, step, ariaLabel: label });
  if (value !== null) r.value = value;
  r.ariaValueText = out.textContent;
  r.oninput = () => (r.ariaValueText = out.textContent = show(r.valueAsNumber));
  r.onchange = () => commit(r.valueAsNumber);
  return el("div", { className: "fields" }, r, out);
}

function toggle(label, value, commit) {
  const c = el("input", { type: "checkbox", role: "switch", ariaLabel: label, checked: !!value, indeterminate: value === null });
  c.onchange = () => commit(c.checked);
  return c;
}

let segs = 0;
/// A few short options are shown side by side; the rest, as a list. `options` come translated.
function choice(label, options, value, commit) {
  const known = options.some((o) => o.value === value);
  if (options.length <= 5 && options.reduce((n, o) => n + o.label.length, 0) <= 34) {
    const name = `seg-${++segs}`;
    return el("div", { className: "seg", role: "radiogroup", ariaLabel: label }, ...options.map((o) => {
      const r = el("input", { type: "radio", name, checked: o.value === value, ariaLabel: `${label}: ${o.label}` });
      r.onchange = () => commit(o.value);
      return el("label", {}, r, o.label);
    }));
  }
  const s = el("select", { ariaLabel: label }, ...(known ? [] : [el("option", { value: "", disabled: true, selected: true }, t("Unknown"))]), ...options.map((o, i) => el("option", { value: i, selected: o.value === value, ...(o.lang && { lang: o.lang }) }, o.label)));
  s.onchange = () => commit(options[s.value].value);
  return s;
}
const translated = (options) => options.map((o) => ({ value: o.value, label: t(o.label) }));

const row = (s, ...control) => el("div", { className: "row" }, el("div", { className: "name" }, el("span", {}, s.label, ...(s.value === null ? [el("small", {}, ` (${t("unknown")})`)] : s.unread ? [el("small", {}, ` (${t("last sent")})`)] : [])), ...(s.help ? [el("p", { className: "help" }, s.help)] : [])), ...control);
const line = (label, ...control) => el("div", { className: "row" }, el("span", {}, label), ...control);

const controls = {
  toggle: (s) => row(s, toggle(s.label, s.value, (v) => set(s, v))),
  range(s) {
    const box = slider(s.label, s, s.value, (v) => set(s, v));
    // With such a long travel the slider is not precise: the value can also be typed.
    if ((s.max - s.min) / s.step > 200) {
      const n = el("input", { type: "number", min: s.min, max: s.max, step: "any", ariaLabel: t("{}, exact value", s.label) });
      n.defaultValue = s.value ?? "";
      n.onchange = () => { if (!n.isConnected || !n.reportValidity() || n.value === "") return; n.defaultValue = n.value; set(s, n.valueAsNumber); };
      box.lastChild.replaceWith(n);
      const r = box.firstChild;
      let at = () => r.valueAsNumber;
      // DPI: each notch is the same proportion, or everything people use would be in the first centimetre.
      const low = Math.max(s.min, 50);
      if (s.min >= 0 && s.max >= 20 * low) {
        const place = (v) => Math.round(100 * Math.log(Math.max(v, low) / low) / Math.log(s.max / low)), start = s.value === null ? 0 : place(s.value);
        [r.min, r.max, r.step, r.value] = [0, 100, 1, start];
        at = () => {
          const exact = low * (s.max / low) ** (r.valueAsNumber / 100), step = Math.ceil((exact < 1000 ? 10 : 50) / s.step) * s.step;
          const near = Math.round(exact / step) * step;
          // The keyboard moves one notch at a time: it always has to change something.
          const common = [400, 800, 1200, 1600, 2400, 3200].find((c) => c >= s.min && c <= s.max && c % s.step === 0 && place(c) === r.valueAsNumber);
          if (common && common !== s.value) return common;
          const v = near === s.value ? near + step * Math.sign(r.valueAsNumber - start) : near;
          return r.valueAsNumber === 0 ? s.min : r.valueAsNumber === 100 ? s.max : Math.min(s.max, Math.max(low, v));
        };
        r.ariaValueText = n.value;
      }
      r.oninput = () => (n.value = r.ariaValueText = at());
      r.onchange = () => set(s, at());
    }
    return row(s, box);
  },
  choice(s) {
    const [on, off] = ["On", "Off"].map((l) => s.options.find((o) => o.label === l));
    if (on && off && s.options.length === 2) return row(s, toggle(s.label, s.value === null ? null : s.value === on.value, (v) => set(s, (v ? on : off).value)));
    return row(s, choice(s.label, translated(s.options), s.value, (v) => set(s, v)));
  },
  effect(s) {
    const v = s.value ?? {};
    const o = s.options.find((o) => o.value === v.effect);
    const start = (o) => {
      const n = { effect: o.value };
      if (o.colors) n.colors = [v.colors?.[0] ?? "#ffffff"];
      if (o.speed) n.speed = v.speed ?? 2;
      if (o.direction) n.direction = v.direction ?? 1;
      if (o.keys) n.keys = drawings[current] ?? Object.fromEntries(s.keys.map((k) => [k.id, v.colors?.[0] ?? "#ffffff"]));
      return n;
    };
    if (v.keys) drawings[current] = v.keys;
    const f = el("div", { className: "fields" }, choice(s.label, translated(s.options), v.effect, (id) => set(s, s.value = start(s.options.find((o) => o.value === id)))));
    (v.colors ?? []).forEach((c, i) => {
      const p = el("input", { type: "color", value: c, ariaLabel: t("Color {}", i + 1) });
      p.onchange = () => set(s, s.value = { ...s.value, colors: s.value.colors.with(i, p.value) });
      f.append(p);
    });
    if (o?.colors === 2) {
      const labels = [t("Random colors"), t("One color"), t("Two colors")];
      f.append(choice(t("Number of colors"), labels.map((label, value) => ({ value, label })), v.colors?.length ?? 0, (k) => set(s, s.value = { ...s.value, colors: [...(s.value.colors ?? []), "#ffffff", "#ff7a33"].slice(0, k) })));
    }
    if (o?.speed) f.append(choice(t("Speed"), [1, 2, 3].map((value) => ({ value, label: t("Speed {}", value) })), v.speed, (speed) => set(s, s.value = { ...s.value, speed })));
    if (o?.direction) f.append(choice(t("Direction"), [{ value: 1, label: t("One way") }, { value: 2, label: t("The other way") }], v.direction, (direction) => set(s, s.value = { ...s.value, direction })));
    const byKey = s.options.find((o) => o.keys);
    if (byKey && !o?.keys) f.append(button(t("Paint keys"), () => set(s, s.value = start(byKey))));
    return o?.keys ? painter(s, f) : row(s, f);
  },
  key_pair(s) {
    const keys = s.keys.map((k) => ({ value: k.id, label: cap(k.label) }));
    const pick = (f, n) => choice(t("{}, key {}", s.label, n), keys, s.value?.[f], (id) => set(s, s.value = { ...s.value, [f]: id }));
    return row(s, el("div", { className: "fields" }, pick("a", 1), pick("b", 2), toggle(s.label, s.value?.on ?? null, (on) => set(s, s.value = { ...s.value, on }))));
  },
  bands(s) {
    const zero = () => s.labels.map(() => 0);
    const bands = s.labels.map((l, i) => {
      const v = s.value?.[i];
      const out = el("output", {}, v === undefined ? "?" : num(v));
      const r = el("input", { type: "range", min: s.min, max: s.max, step: 1, ariaLabel: `${s.label}, ${l}` });
      r.value = v ?? 0;
      r.oninput = () => (out.textContent = num(r.valueAsNumber));
      r.onchange = () => set(s, s.value = (s.value ?? zero()).with(i, r.valueAsNumber));
      return el("label", {}, out, r, t(l));
    });
    // Bands the device does not name.
    if (/\d$/.test(s.labels[0]) && !/Hz/.test(s.labels[0])) s = { ...s, help: [s.help, t("Low notes on the left, high notes on the right.")].filter(Boolean).join(" ") };
    return el("div", { className: "block" }, row(s, button(t("Flat"), () => set(s, s.value = zero()))), el("div", { className: "bands" }, ...bands));
  },
  key_travel: travel,
  key_map: keymap,
  macros,
};

/// A board to pick keys on. `face` dresses each button and `edit` redraws the panel below.
function keyboard(s, face, edit) {
  const selected = picked(s.id);
  boards.add(s.id);
  const board = el("div", { className: "keys", role: "group", ariaLabel: t("{}: keys", s.label) });
  const unit = (n) => `calc(var(--u) * ${n})`;
  const buttons = new Map();
  for (const k of s.keys) {
    const b = el("button", { type: "button" }, el("span", {}, cap(k.label)));
    Object.assign(b.style, { left: unit(k.x), top: unit(k.row * 1.08), width: `calc(var(--u) * ${k.w} - 4px)`, height: "calc(var(--u) - 4px)" });
    b.dataset.key = k.id;
    face(b, k);
    buttons.set(k.id, b);
    board.append(b);
  }
  board.style.height = unit((Math.max(...s.keys.map((k) => k.row)) + 1) * 1.08);
  board.style.setProperty("--cols", Math.max(...s.keys.map((k) => k.x + k.w)));
  // One stop for the Tab key; the arrows move between keys.
  let stop = s.keys.find((k) => selected.has(k.id)) ?? s.keys[0];
  const aim = (k) => {
    buttons.get(stop.id).tabIndex = -1;
    stop = k;
    buttons.get(k.id).tabIndex = 0;
  };
  buttons.forEach((b) => (b.tabIndex = -1));
  aim(stop);
  // There is no `onfocusin` property.
  board.addEventListener("focusin", (e) => aim(s.keys.find((k) => k.id === +e.target.dataset.key)));
  board.onkeydown = (e) => {
    const [dx, dy] = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key] ?? [];
    if (dx === undefined) return;
    e.preventDefault();
    const x = (k) => k.x + k.w / 2;
    const far = (k) => (dx ? (k.row === stop.row ? (x(k) - x(stop)) * dx : -1) : (k.row - stop.row) * dy * 100 + Math.abs(x(k) - x(stop)));
    const next = s.keys.filter((k) => k !== stop && (dx ? far(k) > 0 : (k.row - stop.row) * dy > 0)).sort((a, b) => far(a) - far(b))[0];
    if (next) buttons.get(next.id).focus();
  };
  const paint = () => {
    buttons.forEach((b, id) => (b.ariaPressed = selected.has(id)));
    const ids = [...selected].filter((id) => buttons.has(id));
    if (!ids.length) delete drafts[s.id];
    edit(ids);
  };
  const begin = () => applied.delete(s.id) && selected.clear();
  const flip = (id, on) => {
    on ? selected.add(id) : selected.delete(id);
    paint();
  };
  // Dragging the mouse over the keys picks several. With touch, dragging scrolls and tapping picks.
  let drag = null;
  const under = (e) => +document.elementFromPoint(e.clientX, e.clientY)?.closest("[data-key]")?.dataset.key || 0;
  board.onpointerdown = (e) => {
    const id = under(e);
    if (!id || e.button || e.pointerType === "touch") return;
    begin();
    drag = !selected.has(id);
    flip(id, drag);
  };
  board.onpointermove = (e) => {
    const id = drag !== null && under(e);
    if (id && buttons.has(id) && selected.has(id) !== drag) flip(id, drag);
  };
  board.onpointerup = board.onpointerleave = board.onpointercancel = () => (drag = null);
  // A click made with the keyboard has detail 0.
  board.onclick = (e) => {
    const id = +e.target.closest("[data-key]")?.dataset.key;
    if (!id || (e.detail && e.pointerType !== "touch")) return;
    begin();
    flip(id, !selected.has(id));
    // On a phone the panel is below what is seen.
    if (e.detail) board.closest(".block").querySelector(".edit").scrollIntoView({ block: "nearest" });
  };
  const group = (label, ids) => button(label, () => { applied.delete(s.id); selected.clear(); ids.forEach((id) => selected.add(id)); paint(); }, { ariaLabel: `${s.label}: ${label}` });
  const wasd = ["W", "A", "S", "D"].flatMap((l) => s.keys.find((k) => k.label === l)?.id ?? []);
  paint();
  return [
    el("div", { className: "fields" }, group(t("All"), s.keys.map((k) => k.id)), ...(wasd.length === 4 ? [group(["W", "A", "S", "D"].map(cap).join(""), wasd)] : []), group(t("None"), [])),
    el("div", { className: "board" }, board, ...(!layout && wasd.length ? [hint(t("Keys are named as on a US keyboard."))] : [])),
  ];
}

const names = (s, ids) => (ids.length > 8 ? t("{} keys", ids.length) : s.keys.filter((k) => ids.includes(k.id)).map((k) => cap(k.label)).join(", "));
const hint = (text) => el("p", { className: "help" }, text);
const editor = (s, value) => {
  const e = el("div", { className: "edit" });
  e.oninput = e.onchange = () => { applied.delete(s.id); drafts[s.id] = value(); };
  return e;
};

function travel(s) {
  if (!s.value) return row(s);
  let v;
  const rows = {};
  const show = (field, n) => { const r = rows[field].querySelector("input"); r.value = v[field] = n; r.oninput(); };
  const panel = editor(s, () => v);
  const [groups, board] = keyboard(s, (b, k) => {
    const v = s.value[k.id];
    b.title = `${cap(k.label)}: ${num(v.act)} mm${v.rt ? ", Rapid Trigger" : ""}`;
    b.append(el("span", {}, num(v.act)));
    b.classList.toggle("rt", v.rt);
    b.style.setProperty("--depth", v.act / s.max);
  }, (ids) => {
    if (!ids.length) return panel.replaceChildren(hint(`${t("Click or drag over keys to change their travel. The fill shows how deep they actuate.")} ${t("The line under a key means Rapid Trigger is on.")}`));
    v = { ...(drafts[s.id] ?? s.value[ids[0]]) };
    const mm = (label, field) => rows[field] = v[field] === undefined ? "" : line(label, slider(label, { min: 0.1, max: s.max, step: 0.1, unit: "mm" }, v[field], (n) => {
      v[field] = n;
      // The release point never sits below the actuation point.
      if (field === "act" && v.rel > n) show("rel", n);
      if (field === "rel" && v.rel > v.act) show("act", n);
    }));
    panel.replaceChildren(
      el("p", {}, names(s, ids)),
      mm(t("Actuation"), "act"), mm(t("Release"), "rel"),
      line("Rapid Trigger", toggle("Rapid Trigger", v.rt, (on) => (v.rt = on))),
      mm(t("Rapid Trigger, press"), "down"), mm(t("Rapid Trigger, release"), "up"),
      el("div", { className: "actions" }, primary(t("Apply travel"), () => apply(s, Object.fromEntries(ids.map((id) => [id, v]))))));
  });
  return el("div", { className: "block" }, row(s, groups), board, panel);
}

function painter(s, fields) {
  let c;
  const panel = editor(s, () => c.value);
  const [groups, board] = keyboard(s, (b, k) => {
    const c = s.value.keys?.[k.id] ?? "#000000";
    const [r, g, l] = [1, 3, 5].map((i) => parseInt(c.slice(i, i + 2), 16));
    b.style.background = c;
    // Relative luminance: above 0.179 black reads better than white.
    const [x, y, z] = [r, g, l].map((v) => (v <= 10 ? v / 3294.6 : ((v / 255 + 0.055) / 1.055) ** 2.4));
    b.style.color = 0.2126 * x + 0.7152 * y + 0.0722 * z > 0.179 ? "#000" : "#fff";
    b.title = `${cap(k.label)}: ${c}`;
  }, (ids) => {
    if (!ids.length) return panel.replaceChildren(hint(t("Click or drag over keys to change their color.")));
    c = el("input", { type: "color", value: drafts[s.id] ?? s.value.keys?.[ids[0]] ?? "#000000", ariaLabel: t("Color of the selected keys") });
    panel.replaceChildren(line(names(s, ids), el("div", { className: "fields" }, c, primary(t("Paint"), () => {
      // Kept now: the effect can change before the device answers.
      drawings[current] = { ...s.value.keys, ...Object.fromEntries(ids.map((id) => [id, c.value])) };
      apply(s, s.value = { ...s.value, keys: drawings[current] });
    }))));
  });
  return el("div", { className: "block" }, row(s, fields), groups, board, panel);
}

// Layer shown in each board.
const layers = {};
const MODS = [["Ctrl", 1], ["Shift", 2], ["Alt", 4], ["Win", 8]];

function keymap(s) {
  if (!s.value) return row(s);
  const layer = s.layers.length < 2 ? "n" : layers[s.id] ?? "n";
  // A key carries its modifiers in the third byte. With the key at zero it is a lone modifier.
  const isKey = (code) => code.startsWith(s.combo) && !code.endsWith("00");
  const modsOf = (code) => (isKey(code) ? parseInt(code.slice(4, 6), 16) : 0);
  const plain = (code) => (isKey(code) ? `${s.combo}00${code.slice(6)}` : code);
  let chosen;
  const panel = editor(s, () => chosen());
  const known = new Map(s.actions.map((a) => [a.value, a.group === "Macros" ? t(a.label) : cap(a.label)]));
  const label = (code) => {
    if (!code) return t("Default");
    const m = modsOf(code);
    return [...MODS.filter(([, bit]) => (m | m >> 4) & bit).map(([n]) => t(n)), known.get(plain(code)) ?? t("Other")].join(" + ");
  };
  const box = el("div", { className: "block" });
  const draw = () => {
    const [groups, board] = keyboard(s, (b, k) => {
      const now = label(s.value[k.id]?.[layer]);
      b.title = `${cap(k.label)}: ${now}`;
      if (now !== cap(k.label)) b.append(el("span", { className: "now" }, now));
    }, (ids) => {
      if (!ids.length) return panel.replaceChildren(hint(t("Pick one or more to change what they do. The device does it by itself, without simulating input.")));
      const code = drafts[s.id] ?? s.value[ids[0]]?.[layer] ?? "";
      const pick = el("select", { ariaLabel: t("Function") }, ...(known.has(plain(code)) ? [] : [el("option", { value: code }, t("Other, factory"))]),
        ...[...Map.groupBy(s.actions, (a) => a.group)].map(([g, list]) => el("optgroup", { label: t(g) }, ...list.map((a) => el("option", { value: a.value }, known.get(a.value))))));
      pick.value = plain(code);
      const mods = MODS.map(([n, bit]) => [bit, el("input", { type: "checkbox", checked: !!((modsOf(code) | modsOf(code) >> 4) & bit) }), t(n)]);
      const combo = el("div", { className: "fields" }, ...mods.map(([, c, n]) => el("label", {}, c, n)));
      (pick.onchange = () => (combo.hidden = !isKey(pick.value)))();
      chosen = () => {
        const m = mods.reduce((a, [bit, c]) => a | (c.checked ? (modsOf(code) & bit << 4 || bit) : 0), 0);
        return combo.hidden ? pick.value : `${s.combo}${m.toString(16).padStart(2, "0")}${pick.value.slice(6)}`;
      };
      const send = () => {
        const next = chosen();
        if (!next) return say(t("Choose a function."), true);
        apply(s, Object.fromEntries(ids.map((id) => [id, { [layer]: next }])));
      };
      // Takes one key, so the keyboard is never trapped.
      const listen = button(t("Press the keys"), () => {
        capturing = true;
        listen.textContent = t("Press them now");
        listen.focus();
        // Ctrl+W closes the tab and the page cannot prevent it, only ask.
        const stay = (e) => e.preventDefault();
        const stop = () => { capturing = false; listen.onkeydown = listen.onblur = null; removeEventListener("beforeunload", stay); listen.textContent = t("Press the keys"); };
        addEventListener("beforeunload", stay);
        listen.onblur = stop;
        listen.onkeydown = (e) => {
          e.preventDefault();
          if (["Control", "Shift", "Alt", "AltGraph", "Meta"].includes(e.key)) return;
          stop();
          const key = state.soft.keys.find((k) => k.code === e.code);
          const found = s.actions.find((a) => isKey(a.value) && a.label === key?.label);
          if (!found) return say(t("That key cannot be recorded."), true);
          pick.value = found.value;
          const down = [e.ctrlKey, e.shiftKey, e.altKey, e.metaKey];
          mods.forEach(([, c], i) => (c.checked = down[i]));
          combo.hidden = false;
          panel.onchange();
        };
      }, { title: t("Browser shortcuts such as Ctrl+W cannot be caught: choose them from the list.") });
      const keys = state.soft && s.actions.some((a) => isKey(a.value));
      panel.replaceChildren(el("p", {}, names(s, ids)), el("div", { className: "row" }, el("div", { className: "fields" }, ...(keys ? [listen] : []), pick, combo), primary(t("Apply function"), send)));
    });
    if (s.layers.length > 1) groups.prepend(choice(t("Layer"), s.layers.map((label, i) => ({ value: "nf"[i], label: t(label) })), layer, async (l) => { if (await leave()) layers[s.id] = l; render(true); }));
    box.replaceChildren(row(s, groups), board, panel);
  };
  draw();
  return box;
}

const BUTTONS = ["Left click", "Right click", "Middle click", "Back", "Forward"];

function macros(s) {
  const list = s.value ?? [];
  const legends = new Map(s.keys.map((k) => [k.key, cap(k.label)]));
  const text = (e) => ({
    down: () => t("Press {}", legends.get(e.key)),
    up: () => t("Release {}", legends.get(e.key)),
    press: () => t("Press {}", t(BUTTONS[e.button - 1])),
    release: () => t("Release {}", t(BUTTONS[e.button - 1])),
    wheel: () => t(e.up ? "Scroll up" : "Scroll down"),
    wait: () => t("Wait {} ms", num(e.ms)),
  })[e.t]();
  const save = async (next) => {
    const before = s.value;
    const ok = await set(s, s.value = next);
    if (!ok) s.value = before;
    return ok;
  };
  // If the device refuses it, the recorder opens again with everything recorded.
  const edit = async (m) => {
    if (!s.soft && !(await trusted(s.device))) return;
    const saved = m;
    while ((m = await record(s, m, text, saved)) && !(await save([...(s.value ?? []).filter((o) => o.id !== m.id), m].sort((a, b) => a.id - b.id)))) await closed("macro");
  };
  const add = primary(t("New macro"), async () => {
    const used = new Set([...(s.value ?? []).map((m) => m.id), ...(s.taken ?? [])]);
    const id = Array.from({ length: s.max }, (_, i) => i + 1).find((i) => !used.has(i));
    if (!id) return say(t("There is room for {} macros at most.", s.max), true);
    edit({ id, name: t("Macro {}", id), events: [] });
  });
  const box = el("div", { className: "block" }, row(s, add));
  for (const m of list) {
    const change = button(t("Edit"), () => edit(m), { ariaLabel: t("Edit {}", m.name) });
    const del = button(t("Delete"), async () => { if (await ask(t("Delete the macro?"), t('"{}" will be deleted.', m.name), t("Delete"))) save((s.value ?? []).filter((o) => o.id !== m.id)); }, { ariaLabel: t("Delete {}", m.name) });
    const ms = m.events.reduce((a, e) => a + (e.ms ?? 0), 0);
    box.append(line(el("span", {}, s.soft ? `F${12 + m.id}: ${m.name}` : m.name, " ", el("small", {}, t("{} steps, {} s", m.events.length, num(ms / 1000)))), el("div", { className: "fields" }, change, del)));
  }
  if (!list.length) box.append(hint(s.soft ? t("No macros yet. The first one is launched with F13.") : t("No macros yet. Create one and then assign it to a key or a button.")));
  return box;
}

/// Records or edits a macro. Returns it, or nothing if cancelled. `saved` is what the device has.
function record(s, macro, text, saved) {
  const byCode = new Map(s.keys.map((k) => [k.code, k.key]));
  let events = [...macro.events];
  let last = 0;
  let on = false;
  const list = $("macro-steps");
  const area = $("macro-area");
  const fixed = $("macro-fixed");
  const push = (e) => {
    const now = performance.now();
    const ms = fixed.value === "" ? Math.min(Math.round(now - last), 60000) : fixed.valueAsNumber;
    if (events.length && last && ms > 0) events.push({ t: "wait", ms });
    last = now;
    events.push(e);
    draw();
  };
  const draw = () => {
    $("macro-count").textContent = t("{} steps", events.length);
    list.replaceChildren(...events.map((e, i) => {
      const del = button(t("Remove"), () => { events.splice(i, 1); draw(); (list.children[Math.min(i, events.length - 1)]?.querySelector("button") ?? $("macro-record")).focus(); }, { ariaLabel: t("Remove step {}, {}", i + 1, text(e)) });
      let what = el("span", {}, text(e));
      if (e.t === "wait") {
        const n = el("input", { type: "number", min: 1, max: 600000, step: 1, value: e.ms, required: true, ariaLabel: t("Delay of step {}, in milliseconds", i + 1) });
        n.onchange = () => n.reportValidity() && (events[i] = { t: "wait", ms: n.valueAsNumber });
        what = el("span", { className: "fields" }, t("Wait"), n, "ms");
      }
      return el("li", {}, el("div", { className: "field" }, what, del));
    }));
  };
  const held = new Set();
  let exit;
  const key = (e) => {
    if (!on) return;
    e.preventDefault();
    e.stopPropagation();
    const k = byCode.get(e.code);
    if (!k) return say(t("That key cannot be recorded."), true);
    if (e.repeat || (e.type === "keydown") === held.has(k)) return;
    clearTimeout(exit);
    if (e.type === "keydown" && e.code === "Escape") {
      const before = [...events];
      // The way out without a mouse. That Esc is not part of the macro.
      exit = setTimeout(() => { events = before; held.delete(k); stop(); $("macro-record").focus(); }, 1000);
    }
    e.type === "keydown" ? held.add(k) : held.delete(k);
    push({ t: e.type === "keydown" ? "down" : "up", key: k });
  };
  const stop = () => {
    if (!on) return;
    on = false;
    clearTimeout(exit);
    // Whatever is still held when stopping is released in the macro.
    held.forEach((k) => events.push({ t: "up", key: k }));
    mouse.forEach((b) => events.push({ t: "release", button: b }));
    held.clear();
    mouse.clear();
    last = 0;
    $("macro-record").textContent = t("Record");
    area.classList.remove("on");
    draw();
  };
  // Button order in the browser: left, middle, right, back, forward.
  const mouse = new Set();
  const click = (e) => {
    if (!on) return;
    e.preventDefault();
    const b = [1, 3, 2, 4, 5][e.button];
    if (!b || (e.type === "pointerdown") === mouse.has(b)) return;
    e.type === "pointerdown" ? mouse.add(b) : mouse.delete(b);
    push({ t: e.type === "pointerdown" ? "press" : "release", button: b });
  };
  const dialog = $("macro");
  $("macro-name").value = macro.name;
  $("macro-repeat").value = macro.repeat ?? "once";
  $("macro-repeat-field").hidden = !s.repeat;
  fixed.value = "";
  // Without this the button takes the focus, which stops the recording, and its click starts another.
  $("macro-record").onmousedown = (e) => on && e.preventDefault();
  $("macro-record").onclick = () => {
    if (on) return stop();
    on = true;
    $("macro-record").textContent = t("Stop");
    area.classList.add("on");
    area.focus();
  };
  $("macro-clear").onclick = () => { stop(); events = []; draw(); };
  area.onkeydown = area.onkeyup = key;
  area.onmousedown = area.onmouseup = (e) => on && e.preventDefault();
  area.onpointerdown = area.onpointerup = click;
  area.oncontextmenu = (e) => e.preventDefault();
  area.onwheel = (e) => { if (on && e.deltaY) { e.preventDefault(); push({ t: "wheel", up: e.deltaY < 0 }); } };
  area.onblur = stop;
  draw();
  dialog.returnValue = "";
  const drop = async () => {
    stop();
    const same = JSON.stringify([events, $("macro-name").value, $("macro-repeat").value]) === JSON.stringify([saved.events, saved.name, saved.repeat ?? "once"]);
    if (same || (await ask(t("Discard the changes?"), t("The macro is not saved yet."), t("Discard")))) dialog.close();
  };
  // While recording, Esc is just another key. Browsers stop asking `cancel` after a few, so the key itself is handled.
  dialog.oncancel = (e) => e.preventDefault();
  dialog.onkeydown = (e) => { if (e.key !== "Escape") return; e.preventDefault(); if (!on && !e.repeat) drop(); };
  $("macro-cancel").onclick = drop;
  dialog.querySelector("form").onsubmit = (e) => {
    stop();
    const bad = !$("macro-name").value.trim() ? t("Type a name.") : !events.length ? t("Record something first.") : events.length > 2000 ? t("There is room for {} steps at most.", 2000) : "";
    if (!bad) return;
    e.preventDefault();
    say(bad, true);
  };
  dialog.showModal();
  return new Promise((ok) => dialog.addEventListener("close", () => {
    stop();
    ok(dialog.returnValue === "save" ? { id: macro.id, name: $("macro-name").value.trim(), ...($("macro-repeat").value !== "once" && { repeat: $("macro-repeat").value }), events } : null);
  }, { once: true }));
}

const panel = (...rows) => el("div", { className: "panel" }, ...rows);
const title = (text, ...rest) => el("div", { className: "head" }, el("h2", {}, text), ...rest);

/// Macros run by the program, not by the device.
function software() {
  const s = state.soft;
  const flip = async (on) => {
    if (on && !(await ask(t("Turn on software macros?"), t("AllPeripheral will simulate input when you use one of their keys. Many games and tournaments forbid it and their anti-cheat may detect it. Turn them off before playing."), t("Turn on")))) return render(true);
    send("soft", { on: s.on = on, macros: s.macros }, on ? t("Macros on") : t("Macros off"));
  };
  return [
    title(t("Software macros")),
    ...(s.error ? [el("p", { className: "notice bad" }, t(s.error))] : []),
    panel(
      row({ label: t("Enabled"), help: t("Off by default. If your device stores macros in its own memory, use those: they need no program.") }, toggle(t("Turn on software macros"), s.on, flip)),
      macros({ id: "soft", soft: true, label: t("Macros"), help: t("Each macro is launched with a key from F13 to F24, which hardly any keyboard has. Assign that key to a mouse button or to a key in the page of the device. Pressing it again stops the macro."), value: s.macros, max: s.max, keys: s.keys })),
  ];
}

/// The definition of a VIA keyboard says where each key is. Without it only the lights are shown.
function definition(s) {
  const file = el("input", { type: "file", accept: ".json,application/json", hidden: true });
  file.onchange = async () => {
    let data;
    try {
      data = JSON.parse(await file.files[0].text());
    } catch {
      return say(t("The file is not valid JSON."), true);
    } finally {
      file.value = "";
    }
    if (!(await ask(t("Import definition"), t("Only use definitions from the manufacturer or from people you trust: their menus send orders to the keyboard."), t("Import")))) return;
    await send("definition", { device: current, definition: data }, t("Definition saved"));
    // The keyboard is read again in the background.
    setTimeout(poll, 700);
  };
  return row(s, el("div", { className: "fields" }, el("small", {}, t(s.value)), button(t("Import definition"), () => file.click()), file));
}

/// Profiles stored on this computer, and copies to the ones in the device.
function profiles(d) {
  const go = async (body, done) => (["save", "delete"].includes(body.action) || (await trusted())) && send("profile", { device: current, ...body }, done);
  const name = el("input", { type: "text", maxLength: 60, placeholder: t("Profile name"), ariaLabel: t("Profile name") });
  const add = primary(t("Save current settings"), async () => {
    const n = name.value.trim();
    if (!n) return say(t("Type a name."), true);
    if (Object.hasOwn(d.profiles, n) && !(await ask(t("Replace the profile?"), t('There is already a profile called "{}".', n), t("Replace")))) return;
    name.value = "";
    go({ action: "save", name: n }, t("Profile saved"));
  });
  name.onkeydown = (e) => { if (e.key === "Enter" && !e.isComposing) add.click(); };
  const rows = [row({ label: t("Profiles on this computer"), help: t("They keep the settings of the device, except macros and what is in its memory, such as the buttons and DPI stages of some mice.") }, el("div", { className: "fields" }, name, add))];
  for (const [n, now] of Object.entries(d.profiles)) {
    const load = button(now ? t("In use") : t("Use"), () => go({ action: "load", name: n }, t("Profile applied")), { ariaLabel: t("Use {}", n), disabled: now });
    const del = button(t("Delete"), async () => { if (await ask(t("Delete the profile?"), t('"{}" will be deleted from this computer.', n), t("Delete"))) go({ action: "delete", name: n }, t("Profile deleted")); }, { ariaLabel: t("Delete {}", n) });
    rows.push(line(n, el("div", { className: "fields" }, load, del)));
  }
  if (d.slots) {
    const slots = Array.from({ length: d.slots }, (_, i) => ({ value: i + 1, label: t("Onboard profile {}", i + 1) }));
    let slot = 1;
    const store = primary(t("Save to device"), async () => {
      if (await ask(t("Save to the memory of the device?"), t("The current settings will replace onboard profile {}. The first time, a copy of that profile is saved on this computer, without what the device does not let us read or write back.", slot), t("Save"))) go({ action: "store", slot }, t("Saved to the device"));
    });
    rows.push(row({ label: t("Device memory") }, el("div", { className: "fields" }, choice(t("Target onboard profile"), slots, slot, (n) => (slot = n)), store)));
  }
  return [panel(...rows)];
}

function preferences() {
  const ui = (change) => { say(""); send("ui", Object.assign(state.ui, change)); };
  const pickLang = choice(t("Language"), [{ value: null, label: t("Automatic") }, ...Object.entries(LANGS).map(([value, label]) => ({ value, label, lang: value }))], state.ui.lang, (lang) => ui({ lang }));
  const pickTheme = choice(t("Theme"), [{ value: null, label: t("System") }, { value: "light", label: t("Light theme") }, { value: "dark", label: t("Dark theme") }], state.ui.theme, (theme) => ui({ theme }));
  const file = el("input", { type: "file", accept: ".json,application/json", hidden: true });
  file.onchange = importSettings;
  const link = (label, href) => el("a", { href, target: "_blank", rel: "noreferrer" }, label);
  const prose = (heading, ...text) => el("div", { className: "prose" }, el("h3", {}, heading), ...text.map((x) => el("p", {}, x)));
  return [
    title(t("Preferences")),
    panel(
      row({ label: t("Start with the computer"), help: t("Applies your saved settings as soon as you sign in.") }, toggle(t("Start with the computer"), state.autostart, (on) => send("autostart", { on }, on ? t("It will start with the computer") : t("It will no longer start by itself")))),
      row({ label: t("Language") }, pickLang),
      row({ label: t("Theme") }, pickTheme),
      row({ label: t("Settings file"), help: t("A copy of what you have changed and of your profiles, to keep or to take to another computer.") }, el("div", { className: "fields" }, button(t("Export"), exportSettings), button(t("Import"), () => file.click()), file)),
      reporting(),
      row({ label: t("Quit AllPeripheral"), help: t("Your devices keep their current settings, but nothing is applied again until you open it.") }, button(t("Quit"), quit, { ariaLabel: t("Quit AllPeripheral") }))),
    panel(
      prose(`AllPeripheral ${state.version}`, "Copyright © 2026 IvelianK and contributors.", t("Offered without warranty, to the extent permitted by law. It is free software: you can redistribute and modify it under the GPL, version 3.")),
      el("div", { className: "fields" }, link(t("License"), "https://www.gnu.org/licenses/gpl-3.0.html"), link(t("Source code"), REPO), link(t("Supported devices"), `${REPO}/blob/main/docs/devices.md`), link(t("Third-party licenses"), `${REPO}/blob/main/THIRD_PARTY.md`)),
      prose(t("Privacy"), t("Everything stays on this computer. There are no accounts and no telemetry, and the program never connects to the internet. Your settings are stored in your user folder.")),
      prose(t("Games"), t("AllPeripheral configures the device and does not touch games, but it cannot guarantee what an anti-cheat will do. Some games forbid features of the device itself, such as Snap Tap or macros. Software macros simulate input: they are off by default and you should turn them off before playing.")),
      prose(t("Trademarks"), t("Product names belong to their owners and are only used to state compatibility. This project is not related to them.")),
    ),
  ];
}

/// What someone needs to say which device works or is missing. Shown before copying it.
async function report() {
  try {
    const { text } = await api("report");
    if (!(await ask(t("Device report"), t("It lists your devices and which settings were found, without serial numbers or the values you use. Nothing is sent: copy it and paste it wherever you want."), t("Copy"), text))) return;
    await navigator.clipboard.writeText(text);
    say(t("Copied"));
  } catch (e) {
    say(e.message, true);
  }
}
const reporting = () => row({ label: t("Device report"), help: t("Does a device work, fail or not show up? Tell us with this report.") }, el("div", { className: "fields" }, el("a", { href: `${REPO}/issues/new/choose`, target: "_blank", rel: "noreferrer" }, t("Report a problem")), button(t("Create"), report, { ariaLabel: t("Create device report") })));

async function exportSettings() {
  try {
    const url = URL.createObjectURL(new Blob([JSON.stringify(await api("export"), null, 2)], { type: "application/json" }));
    el("a", { href: url, download: "allperipheral.json" }).click();
    say(t("Exported: {}", "allperipheral.json"));
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  } catch (e) {
    say(e.message, true);
  }
}

async function importSettings(e) {
  const file = e.target.files[0];
  e.target.value = "";
  if (!file) return;
  try {
    const data = JSON.parse(await file.text());
    // The names come from the file: they must not pass for other lines.
    const flat = (s) => String(s).replace(/[\p{C}\p{Zl}\p{Zp}]/gu, " ");
    const lines = Object.entries(data.devices).flatMap(([id, d]) => {
      const profiles = Object.keys(d.profiles ?? {}).map(flat);
      const here = state.devices[id];
      const name = here?.name ?? flat(`${d.name} [${id}]`);
      const ids = new Set([d.settings, ...Object.values(d.others ?? {})].flatMap((s) => Object.keys(s ?? {})));
      const names = [...ids].map((id) => t(here?.settings.find((s) => s.id === id)?.label ?? flat(id)));
      return [...(names.length ? [`${name}: ${names.join(", ")}`] : []), ...(profiles.length ? [`${name}, ${t("Profiles")}: ${profiles.join(", ")}`] : [])];
    });
    // QMK: bootloader and erase the memory, in the current numbering and in the previous one.
    if (/"0000(7c00|7c03|5c00)"/i.test(JSON.stringify(data.devices))) lines.unshift(t("Careful: it assigns to a key the function that leaves the keyboard waiting for new firmware or erases its settings."));
    const macros = data.soft?.macros ?? [];
    if (macros.length) lines.push(state.soft.macros.length ? t("Software macros: not imported, because you already have some.") : `${t("Software macros")} (${t("Off")}): ${macros.map((m) => flat(m.name)).join(", ")}`);
    if (!lines.length) return say(t("The file has no settings."), true);
    const text = `${t("They replace the saved ones and are applied to the connected devices.")} ${t("Only import files from people you trust: they can change what your keys do and store macros that type for you.")}${Object.keys(data.devices).every((id) => state.devices[id]) ? "" : ` ${t("Those of devices that are not connected are applied when you connect them, even if their model is untested.")}`}`;
    if (!(await ask(t("Import these settings?"), text, t("Import"), lines.join("\n")))) return;
    for (const id in data.devices) if (!(await trusted(id))) return;
    send("import", data, t("Imported"));
  } catch {
    say(t("The file is not an AllPeripheral export."), true);
  }
}

async function quit() {
  if (!(await ask(t("Quit AllPeripheral?"), t("Your devices keep their current settings, but nothing is applied again until you open it."), t("Quit")))) return;
  try {
    await api("quit", {});
    stopped = true;
    document.body.replaceChildren(el("main", {}, title(t("AllPeripheral is closed")), el("p", { className: "empty" }, t("You can close this tab."))));
  } catch (e) {
    say(e.message, true);
  }
}

const LAST = ["Device memory", "Macros", "Profiles", "Information"];
const HEAVY = ["key_map", "key_travel", "macros"];
const ONBOARD = /^Onboard profile (\d+)$/;

function device(d) {
  const reset = button(t("Restore original"), async () => {
    if (await ask(t("Restore the original settings?"), t("{} will go back to the values it had before using AllPeripheral. Your profiles are kept. What the device does not let us read stays as it is.", d.name), t("Restore"))) send("reset", { device: current }, t("Restored"));
  });
  const parts = [title(d.name, reset)];
  if (d.error) parts.push(el("p", { className: "notice bad" }, t(d.error)));
  if (!d.verified && d.settings.length) parts.push(el("p", { className: "notice" }, t("Model not tested on real hardware yet.")));
  if (!d.settings.length) return parts;

  // The onboard profiles share one tab with the choice of the active one.
  const active = d.settings.find((s) => s.id === "profile");
  const isActive = (s) => s.id === "profile";
  const slots = [...new Set(d.settings.map((s) => s.group.match(ONBOARD)?.[1]).filter(Boolean))];
  const tabs = new Map();
  const has = (type) => d.settings.some((s) => s.type === type);
  const blind = d.settings.every((s) => s.type === "info" || d.unread.includes(s.id)) && d.unread.length > 1;
  if (blind) parts.push(el("p", { className: "notice" }, t("This device does not let its settings be read: you see the last ones sent.")));
  for (const s of d.settings.map((s) => ({ ...s, unread: !blind && d.unread.includes(s.id) }))) {
    const slot = s.group.match(ONBOARD)?.[1];
    // Two boards in one page are easy to mix up.
    const group = s.group === "Keys" && has("key_map") && has("key_travel") ? (s.type === "key_map" ? "Key assignments" : "Actuation") : s.group;
    const tab = slot ? "Device memory" : isActive(s) ? (slots.length ? "Device memory" : "Profiles") : group;
    if (!tabs.has(tab)) tabs.set(tab, []);
    tabs.get(tab).push(s);
  }
  // A few simple groups fit in one page; a tab for each would hide them.
  const simple = [...tabs].filter(([name]) => !LAST.includes(name));
  const rest = simple.flatMap(([, list]) => list);
  if (simple.length > 2 && rest.length <= 10 && !rest.some((s) => HEAVY.includes(s.type) || s.keys?.length)) {
    simple.forEach(([name]) => tabs.delete(name));
    tabs.set("Settings", rest);
  }
  if (d.settings.some((s) => s.type !== "info") && !tabs.has("Profiles")) tabs.set("Profiles", []);
  const memory = (k) => `${k} ${current}`;
  const names = [...tabs.keys()].sort((a, b) => LAST.indexOf(a) - LAST.indexOf(b));
  let tab = sessionStorage[memory("tab")];
  if (!tabs.has(tab)) tab = names[0];
  const open = (name) => async () => { if (!(await leave())) return; say(""); sessionStorage[memory("tab")] = name; clearPicks(); render(true); };
  parts.push(el("nav", { className: "tabs", ariaLabel: t("Sections") }, ...names.map((name) => button(t(name), open(name), name === tab ? { "aria-current": "page" } : {}))));

  let list = tabs.get(tab);
  if (tab === "Device memory") {
    let slot = sessionStorage[memory("slot")];
    if (!slots.includes(slot)) slot = slots.includes(String(active?.value)) ? String(active.value) : slots[0];
    const pick = choice(t("Profile to edit"), slots.map((n) => ({ value: n, label: +n === active?.value ? t("{} (active)", n) : n })), slot, async (n) => { if (!(await leave())) return render(true); sessionStorage[memory("slot")] = n; clearPicks(); render(true); });
    parts.push(panel(...(active ? [controls.choice(local(active))] : []), row({ label: t("Profile to edit"), help: t("What the device uses by itself, without this program.") }, pick)));
    list = list.filter((s) => !isActive(s) && s.group.match(ONBOARD)[1] === slot);
  }
  const info = list.filter((s) => s.type === "info" && s.id !== "definition");
  const draw = (s) => {
    const make = s.id === "definition" ? definition : controls[s.type];
    // A saved value that makes no sense, from an imported file, must not hide the rest of the page.
    try { return make(local(s)); } catch { return make(local({ ...s, value: null })); }
  };
  const groups = Map.groupBy(list.filter((s) => !info.includes(s)), (s) => (tab === "Settings" ? s.group : ""));
  for (const [name, some] of groups) parts.push(el("section", {}, ...(name ? [el("h3", {}, t(name))] : []), panel(...some.map(draw))));
  if (info.length) parts.push(panel(el("dl", {}, ...info.flatMap((s) => [el("dt", {}, t(s.label)), el("dd", {}, t(s.value ?? "Unknown"))]))));
  if (tab === "Profiles") parts.push(...profiles(d));
  return parts;
}
const local = (s) => ({ ...s, device: current, label: t(s.label), help: s.help && t(s.help) });
const clearPicks = () => { for (const o of [picks, drafts]) for (const k in o) delete o[k]; applied.clear(); };

function render(force = false) {
  const json = JSON.stringify([state, current, lang]);
  if (!state || (!force && json === shown)) return;
  shown = json;
  boards.clear();
  document.documentElement.style.colorScheme = state.ui.theme ?? "";
  const all = Object.entries(state.devices);
  const extra = [...(state.soft ? ["soft"] : []), "preferences"];
  if (state.devices[current]) seen = { id: current, name: state.devices[current].name };
  else if (!extra.includes(current) && !(all.length && seen && seen.id === current)) current = all[0]?.[0];
  // The keys of a board show values that change: they are known by their number.
  const mark = (e) => (e?.dataset.key ? `${e.parentNode.ariaLabel} ${e.dataset.key}` : e?.ariaLabel ?? (e?.closest("label") ?? e)?.textContent);
  const stops = () => [...document.querySelectorAll(":is(header, main) :is(a[href], button, input, select):not(:disabled, [type=file])")];
  const at = stops().indexOf(document.activeElement);
  const focus = mark(document.activeElement);
  const nth = stops().slice(0, Math.max(at, 0)).filter((e) => mark(e) === focus).length;
  const problem = () => $("main").querySelector(".notice.bad")?.textContent;
  const before = problem();
  const go = (id, picture, name, ...detail) => {
    const b = button(icon(picture), async () => { if (!(await leave())) return; say(""); current = sessionStorage.device = id; clearPicks(); render(true); scrollTo(0, 0); }, id === current ? { "aria-current": "page" } : {});
    b.append(el("span", { title: name }, name, ...detail));
    return b;
  };
  $("devices").replaceChildren(...all.map(([id, d]) => {
    const charge = d.settings.find((s) => s.id === "battery")?.value?.match(/^(\d+)\s?%/)?.[1];
    const b = go(id, d.category, d.name, el("small", {}, t({ keyboard: "Keyboard", mouse: "Mouse", headset: "Headset" }[d.category])));
    if (charge) b.append(el("small", { className: charge <= 15 ? "low" : "", title: t("Battery") }, `${charge}%`));
    return b;
  }), ...(state.soft ? [go("soft", "macros", t("Software macros"), el("small", {}, state.soft.on ? t("On") : t("Off")))] : []), go("preferences", "settings", t("Preferences")));
  $("devices").lastChild.classList.add("last");
  const parts = current === "soft" ? software() : current === "preferences" ? preferences() : state.devices[current] ? device(state.devices[current])
    : all.length ? [title(seen.name), el("p", { className: "notice bad" }, t("Not responding. It may be off, asleep or out of range."))]
    : [title(t("No compatible devices")), el("p", { className: "empty" }, t("Connect a compatible keyboard, mouse or headset. It will show up here without reloading the page. On Linux, check that the udev rules are installed.")), panel(reporting())];
  const notice = (text) => parts.unshift(el("p", { className: "notice" }, text));
  if (state.denied?.length) notice(t("No permission to open {}. On Linux, check that the udev rules are installed.", state.denied.join(", ")));
  if (state.aside) notice(t("Your settings could not be read. They were set aside in {} and the program started without them.", state.aside));
  for (const k in drafts) if (!boards.has(k)) delete drafts[k];
  const scrolled = [...document.querySelectorAll(".keys")].map((e) => e.scrollLeft);
  $("main").replaceChildren(...parts);
  document.querySelectorAll(".keys").forEach((e, i) => (e.scrollLeft = scrolled[i] ?? 0));
  // Redrawing gives the focus back to the same control.
  if (at >= 0) {
    const all = stops();
    (all.filter((e) => mark(e) === focus)[nth] ?? all[Math.min(at, all.length - 1)])?.focus({ preventScroll: true });
  }
  if (problem() && problem() !== before) say(problem(), true);
}

async function poll() {
  if (stopped || document.hidden || dirty() || !quiet() || $("ask").open || $("macro").open) return;
  const at = sent;
  try {
    const s = await api("state");
    if (dirty() || !quiet() || at !== sent) return;
    state = s;
    await setLang(state.ui.lang);
    render();
  } catch (error) {
    say(error.message, true);
  }
}

// Coming back to the tab reads the device again; meanwhile only the service is asked.
document.addEventListener("visibilitychange", () => !document.hidden && !stopped && api("refresh", {}).then(poll, () => {}));
addEventListener("pointerdown", () => (held = true), true);
for (const over of ["pointerup", "pointercancel", "blur"]) addEventListener(over, (e) => { if (e.type !== "blur" || e.target === window) held = false; }, true);
setInterval(poll, 3000);
// Only some browsers tell the layout.
Promise.all([setLang(null), navigator.keyboard?.getLayoutMap?.().then((m) => { if (/\p{Script=Latin}/u.test(m.get("KeyA"))) layout = m; }, () => {})]).then(poll);
