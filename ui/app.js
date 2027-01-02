// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
"use strict";
const $ = (id) => document.getElementById(id);
// The key arrives in the fragment, which never reaches the server, and is removed from the address bar. The browser may still keep it in its history.
if (location.hash.length > 1) {
  const [token, page] = location.hash.slice(1).split("/");
  sessionStorage.token = token;
  if (page) sessionStorage.device = page;
  history.replaceState(null, "", location.pathname);
}

const LANGS = { en: "English", es: "Español", de: "Deutsch", fr: "Français", it: "Italiano", pt: "Português", ja: "日本語", ko: "한국어", ru: "Русский", zh: "简体中文" };
const REPO = "https://github.com/IvelianK/AllPeripheral";

let state = null;
let stopped = false;
let shown = "";
let current = sessionStorage.device ?? "home";
/// The page on view, to tell its section when it opens and closes.
let opened;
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
  const writing = ["text", "number", "textarea"].includes(e?.type) && e.value !== e.defaultValue && !e.closest("dialog");
  return !busy && !held && !capturing && !writing;
}
/// Redraws now, or as soon as nothing would be lost by it.
const refreshed = () => (quiet() ? render(true) : (shown = ""));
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
  const c = label.length === 1 && !/\d/.test(label) && layout?.get(state.keys.find((k) => k.label === label)?.code);
  if (!c || !/^[\p{Script=Latin}\P{L}]$/u.test(c)) return t(label);
  const upper = c.toUpperCase();
  return upper.length === 1 ? upper : c;
}

/// The legend of a key of the device on view. The buttons of a controller are not keys: they do not follow the layout, and these three go by their name.
const padCap = (label) => (["Home", "Menu", "Start", "View"].includes(label) ? label : t(label));
const faceCap = (k) => (state.devices[current]?.category === "controller" ? padCap(k.label) : cap(k.label));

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
  $("search").title = `${t("Search")} (Ctrl+K)`;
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

/// A link to another site. `label`, if its text alone does not say enough.
function outside(text, href, label = text) {
  return el("a", { href, target: "_blank", rel: "noreferrer", ariaLabel: label }, text);
}

/// To compare what is typed: without accents or capitals.
const plainText = (s) => s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

function icon(name) {
  return shape("svg", { class: "icon", "aria-hidden": "true" }, shape("use", { href: `#i-${name}` }));
}

let timer;
/// With a dialog open, whatever is outside it is neither visible nor announced.
function float() {
  (document.querySelector("dialog[open]") ?? document.body).append($("status"));
  $("status").showPopover?.();
}
// What a dialog says as it closes is still read outside it.
for (const d of document.querySelectorAll("dialog")) d.addEventListener("close", () => d.contains($("status")) && float());

function say(text, bad = false) {
  float();
  $("status").textContent = "";
  if (text) $("status").append(el("span", {}, text));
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
    refreshed();
  }
}

/// What its owner has already been told: it is not said again.
const told = (what) => state.ui.seen.includes(what);
const remember = (what) => send("ui", { ...state.ui, seen: [...state.ui.seen, what] });
const retry = (device) => send("retry", { device }, t("Trying again…"));

const OFFLINE = "Not responding. It may be off, asleep or out of range.";
const ADVICE = () => t("Close the program of its maker if it is open, and try again.");
/// What went wrong with a device, and what to do about it.
const trouble = (error, device) => el("div", { className: "notice bad row" }, el("div", { className: "name" }, el("p", {}, t(error)), hint(ADVICE())), button(t("Try again"), () => retry(device)));

/// The form for a device in GitHub with what is known already written. Whoever opens it decides whether to send it.
function deviceForm(title, name, id) {
  const model = `${[...name].slice(0, 80).join("")} (${id})`.trim();
  return `${REPO}/issues/new?${new URLSearchParams({ template: "device.yml", title: `${title}: ${model}`, model, report: `AllPeripheral ${state.version}, ${state.system}` })}`;
}

/// The USB numbers of a device of ours and, unless it could be the one its owner gave it, its name.
const modelOf = (id, d) => [id.endsWith("-lamps") ? "" : d.name, id.slice(0, 9).replace("-", ":")];

/// Asks once for each model before changing one nobody has tested.
async function trusted(id = current) {
  await closed("ask");
  const d = state.devices[id];
  const model = d && [...`untested ${id.slice(0, 9)} ${d.name}`.replace(/\p{Cc}/gu, "")].slice(0, 200).join("");
  if (!d || d.verified || told(model)) return true;
  if (!(await ask(t("Untested model"), t("Nobody has tested {} with this app yet. Its commands come from other free projects, not from the manufacturer. Some may not work, and what the device does not let us read cannot be restored.", d.name), t("Continue")))) return false;
  await remember(model);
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
  const ok = await set(s, value);
  if (ok || !draft) return ok;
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

/// `live` hears every movement and `commit` only the last one.
function slider(label, { min, max, step, unit }, value, commit, live) {
  const show = (v) => (unit ? `${num(v)} ${t(unit)}` : num(v));
  const out = el("output", {}, value === null ? t("Unknown") : show(value));
  const r = el("input", { type: "range", min, max, step, ariaLabel: label });
  if (value !== null) r.value = value;
  r.ariaValueText = out.textContent;
  r.oninput = () => { r.ariaValueText = out.textContent = show(r.valueAsNumber); live?.(r.valueAsNumber); };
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
function choice(label, options, value, commit, other = t("Unknown")) {
  const known = options.some((o) => o.value === value);
  if (options.length <= 5 && options.reduce((n, o) => n + o.label.length, 0) <= 34) {
    const name = `seg-${++segs}`;
    return el("div", { className: "seg", role: "radiogroup", ariaLabel: label }, ...options.map((o) => {
      const r = el("input", { type: "radio", name, checked: o.value === value, ariaLabel: `${label}: ${o.label}` });
      r.onchange = () => commit(o.value);
      return el("label", {}, r, o.label);
    }));
  }
  if (options.length > 12) return longChoice(label, options, value, commit, other);
  const s = el("select", { ariaLabel: label }, ...(known ? [] : [el("option", { value: "", disabled: true, selected: true }, other)]), ...options.map((o, i) => el("option", { value: i, selected: o.value === value, ...(o.lang && { lang: o.lang }) }, o.label)));
  s.onchange = () => commit(options[s.value].value);
  return s;
}
const translated = (options) => options.map((o) => ({ value: o.value, label: t(o.label) }));

const row = (s, ...control) => el("div", { className: "row" }, el("div", { className: "name" }, el("span", {}, s.label, ...(s.value === null ? [el("small", {}, ` (${t("unknown")})`)] : s.unread ? [el("small", {}, ` (${t("last sent")})`)] : [])), ...(s.help ? [el("p", { className: "help" }, s.help)] : [])), ...control);
const line = (label, ...control) => el("div", { className: "row" }, el("span", {}, label), ...control);

const controls = {
  deck,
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
    if (s.options.some((o) => CARRIER.test(o.label))) return ownButton(s);
    const [on, off] = ["On", "Off"].map((l) => s.options.find((o) => o.label === l));
    if (on && off && s.options.length === 2) return row(s, toggle(s.label, s.value === null ? null : s.value === on.value, (v) => set(s, (v ? on : off).value)));
    return row(s, choice(s.label, translated(s.options), s.value, (v) => set(s, v)));
  },
  effect(s) {
    const v = s.value ?? {};
    const o = s.options.find((o) => o.value === v.effect);
    const start = (o) => {
      const n = { effect: o.value };
      if (o.colors) n.colors = [v.colors?.[0] ?? "#ffffff", v.colors?.[1] ?? "#ff7a33"].slice(0, o.exact ? o.colors : 1);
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
    if (o?.colors === 2 && !o.exact) {
      const labels = [t("Random colors"), t("One color"), t("Two colors")];
      f.append(choice(t("Number of colors"), labels.map((label, value) => ({ value, label })), v.colors?.length ?? 0, (k) => set(s, s.value = { ...s.value, colors: [...(s.value.colors ?? []), "#ffffff", "#ff7a33"].slice(0, k) })));
    }
    if (o?.speed) f.append(choice(t("Speed"), [1, 2, 3].map((value) => ({ value, label: t("Speed {}", value) })), v.speed, (speed) => set(s, s.value = { ...s.value, speed })));
    if (o?.direction) f.append(choice(t("Direction"), [{ value: 1, label: t("One way") }, { value: 2, label: t("The other way") }], v.direction, (direction) => set(s, s.value = { ...s.value, direction })));
    const byKey = s.options.find((o) => o.keys);
    if (byKey) f.append(button(t("Paint keys"), () => { sessionStorage[`mode ${s.device}`] = s.id; go(s.device, "drawing"); }));
    return row(s, f);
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
      return el("label", { title: t(l) }, out, r, /Hz/.test(l) ? t(l) : l.match(/\d+$/)?.[0] ?? t(l));
    });
    // Bands the device does not name.
    if (/\d$/.test(s.labels[0]) && !/Hz/.test(s.labels[0])) s = { ...s, help: [s.help, t("Low notes on the left, high notes on the right.")].filter(Boolean).join(" ") };
    return el("div", { className: "block" }, row(s, curves(s)), el("div", { className: "bands" }, ...bands), keepCurve(s));
  },
  key_travel: travel,
  key_map: keymap,
  macros,
};

/// Ready-made curves, in dB from 32 Hz to 16 kHz by octaves.
const CURVES = {
  Flat: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
  Bass: [6, 5, 4, 2, 0, 0, 0, 0, 0, 0],
  Voice: [-4, -3, -1, 1, 3, 4, 4, 3, 1, -1],
  "Footsteps (games)": [-4, -3, -2, -1, 0, 2, 5, 6, 4, 1],
  Music: [4, 3, 1, 0, -1, -1, 0, 2, 3, 4],
  Cinema: [5, 4, 2, 0, -1, 1, 3, 3, 2, 2],
};

/// A ready-made curve for the bands of a device, inside what it allows.
function fit(curve, { labels, min, max }) {
  return labels.map((l, i) => {
    const m = l.match(/([\d.]+)\s*(k?)Hz/i);
    // Bands without a name are taken as evenly spread.
    const octave = m ? Math.log2((m[1] * (m[2] ? 1000 : 1)) / 31.25) : labels.length > 1 ? (9 * i) / (labels.length - 1) : 4.5;
    const at = Math.min(9, Math.max(0, octave));
    const low = Math.min(8, Math.floor(at));
    const gain = curve[low] + (curve[low + 1] - curve[low]) * (at - low);
    return Math.max(min, Math.min(max, Math.round(gain * Math.min(1, max / 6)))) || 0;
  });
}

/// The ready-made curves and those saved for this device.
function curves(s) {
  const mine = Object.entries(state.devices[s.device]?.curves ?? {}).filter(([, g]) => g.length === s.labels.length);
  const all = [...Object.entries(CURVES).map(([n, c]) => ({ label: t(n), gains: fit(c, s) })), ...mine.map(([label, gains]) => ({ label, gains, mine: true }))].map((c, value) => ({ ...c, value }));
  const same = (c) => c.gains.every((g, i) => g === s.value?.[i]);
  // Two curves can be the same: the saved one has the name its owner knows.
  const now = all.find((c) => c.mine && same(c)) ?? all.find(same);
  const del = now?.mine && button(t("Delete"), async () => { if (await ask(t("Delete the curve?"), t('"{}" will be deleted from this computer.', now.label), t("Delete"))) send("curve", { device: s.device, name: now.label, gains: null }, t("Curve deleted")); }, { ariaLabel: t("Delete {}", now.label) });
  return el("div", { className: "fields" }, choice(t("Curve"), all, now?.value, (i) => set(s, s.value = all[i].gains), s.value?.length ? t("Custom") : t("Unknown")), ...(del ? [del] : []));
}

function keepCurve(s) {
  const name = el("input", { type: "text", maxLength: 60, placeholder: t("Curve name"), ariaLabel: t("Curve name") });
  const add = button(t("Save curve"), async () => {
    const n = name.value.trim();
    if (!n) return say(t("Type a name."), true);
    if (!s.value?.length) return say(t("Move a band or choose a curve first."), true);
    if (Object.hasOwn(state.devices[s.device]?.curves ?? {}, n) && !(await ask(t("Replace the curve?"), t('There is already a curve called "{}".', n), t("Replace")))) return;
    name.value = "";
    send("curve", { device: s.device, name: n, gains: s.value }, t("Curve saved"));
  });
  name.onkeydown = (e) => { if (e.key === "Enter" && !e.isComposing) add.click(); };
  return el("div", { className: "fields" }, name, add);
}

/// A button that takes the next key, with what is held. One key only, so the keyboard is never trapped.
function listener(got) {
  const listen = button(t("Press the keys"), () => {
    capturing = true;
    // The shortcuts of the program would take theirs.
    if (state.shortcuts?.length) api("pause", { on: true }).catch(() => {});
    listen.textContent = t("Press them now");
    listen.focus();
    // Ctrl+W closes the tab and the page cannot prevent it, only ask.
    const stay = (e) => e.preventDefault();
    const stop = () => {
      capturing = false;
      listen.onkeydown = listen.onblur = null;
      removeEventListener("beforeunload", stay);
      listen.textContent = t("Press the keys");
      if (state.shortcuts?.length) api("pause", { on: false }).catch(() => {});
    };
    addEventListener("beforeunload", stay);
    listen.onblur = stop;
    listen.onkeydown = (e) => {
      e.preventDefault();
      if (["Control", "Shift", "Alt", "AltGraph", "Meta"].includes(e.key)) return;
      stop();
      got([...state.keys, ...state.media].find((k) => k.code === e.code), [e.ctrlKey, e.shiftKey, e.altKey, e.metaKey]);
    };
  }, { title: t("Browser shortcuts such as Ctrl+W cannot be caught: choose them from the list.") });
  return listen;
}

/// A board to pick keys on. `face` dresses each button and `edit` redraws the panel below.
function keyboard(s, face, edit, still = false) {
  // On a mouse the buttons go around its picture and one is picked at a time.
  const mouse = state.devices[current]?.category === "mouse" && s.keys.length < 40;
  const version = mouse ? [] : versionPick(s.keys);
  s = { ...s, keys: mouse ? laid(s.keys, state.devices[current].name) : versioned(s.keys) };
  const selected = picked(s.id);
  boards.add(s.id);
  const board = el("div", { className: "device-board", role: "group", ariaLabel: t("{}: keys", s.label) });
  const plate = el("div", { className: "keys" });
  const unit = (n) => `calc(var(--u) * ${n})`;
  const buttons = new Map();
  const inside = new Set(mouse ? [] : severals(s.keys).flat());
  const place = (e, { row, x, w, h = 1 }) => Object.assign(e.style, { left: unit(x), top: unit(row), width: `calc(var(--u) * ${w} - 4px)`, height: `calc(var(--u) * ${h} - 4px)` });
  for (const k of s.keys) {
    const single = !mouse && isControl(k) && !inside.has(k);
    const b = el("button", { type: "button" }, el("span", {}, (single && markOf(k)) || faceCap(k)));
    if (single) { b.classList.add("control", k.form); b.ariaLabel = cap(k.label); }
    if (!mouse && !inside.has(k)) place(b, k);
    // The Enter of two rows is wider in the first.
    if (k.id === 43 && k.h === 2) b.classList.add("iso");
    b.dataset.key = k.id;
    face(b, k);
    if (still) b.disabled = true;
    buttons.set(k.id, b);
  }
  const pieces = mouse ? [] : severals(s.keys).map((list) => ({ ...several(list, buttons), at: list[0] }));
  // What the arrows go through: keys and pieces.
  const cells = [...s.keys.filter((k) => !inside.has(k)).map((k) => ({ at: k, ids: [k.id], piece: buttons.get(k.id) })), ...pieces].sort((a, b) => a.at.row - b.at.row || a.at.x - b.at.x);
  if (mouse) {
    const names = (n) => el("div", { className: "names" }, ...s.keys.flatMap((k, i) => { if (k.x !== n) return []; buttons.get(k.id).prepend(el("i", { "aria-hidden": "true", "data-mark": i + 1 })); return [buttons.get(k.id)]; }));
    board.classList.add("around");
    board.append(names(0), mousePicture(s.keys), names(1));
  } else {
    pieces.forEach((p) => { place(p.piece, p.at); p.piece.disabled = still; });
    plate.append(...cells.map((c) => c.piece), ...missingFn(s.keys).map((k) => { const e = el("span", { className: "fixed", "aria-hidden": "true" }, "Fn"); place(e, k); return e; }));
    plate.style.height = unit(Math.max(...s.keys.map((k) => k.row + (k.h ?? 1))));
    plate.style.setProperty("--cols", Math.max(...s.keys.map((k) => k.x + k.w)));
    fitting.observe(plate);
    board.append(plate, ...(still ? [] : pieces.map((p) => p.strip)));
  }
  if (still) return [null, el("div", { className: "board" }, board)];
  // One stop for the Tab key; the arrows move between keys.
  let stop = cells.find((c) => c.ids.some((id) => selected.has(id))) ?? cells[0];
  const aim = (c) => {
    stop.piece.tabIndex = -1;
    stop = c;
    c.piece.tabIndex = 0;
  };
  cells.forEach((c) => (c.piece.tabIndex = -1));
  aim(stop);
  // There is no `onfocusin` property.
  board.addEventListener("focusin", (e) => { const c = cells.find((c) => c.piece === e.target); if (c) aim(c); });
  board.onkeydown = (e) => {
    const [dx, dy] = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key] ?? [];
    if (dx === undefined || !cells.some((c) => c.piece === e.target)) return;
    e.preventDefault();
    const mid = ({ at }) => [at.x + at.w / 2, at.row + (at.h ?? 1) / 2];
    const [x, y] = mid(stop);
    const far = (c) => {
      const [across, down] = [mid(c)[0] - x, mid(c)[1] - y];
      // In the same row if they overlap by more than a quarter of a key.
      const beside = Math.abs(down) < ((c.at.h ?? 1) + (stop.at.h ?? 1)) / 2 - 0.25;
      return dx ? (beside && across * dx > 0 ? across * dx : Infinity) : !beside && down * dy > 0 ? Math.round(down * dy * 2) * 50 + Math.abs(across) : Infinity;
    };
    cells.filter((c) => c !== stop && far(c) < Infinity).sort((a, b) => far(a) - far(b))[0]?.piece.focus();
  };
  const paint = () => {
    buttons.forEach((b, id) => (b.ariaPressed = selected.has(id)));
    for (const p of pieces) {
      p.strip.hidden = !p.ids.some((id) => selected.has(id));
      p.piece.ariaExpanded = !p.strip.hidden;
    }
    for (const e of board.querySelectorAll(".spot, .zone")) e.classList.toggle("on", selected.has(+e.dataset.key));
    const ids = [...selected].filter((id) => buttons.has(id));
    if (!ids.length) delete drafts[s.id];
    edit(ids);
    if (board.isConnected) pack();
  };
  const apart = new Set(mouse ? [] : s.keys.filter(isControl).map((k) => k.id));
  const begin = (id) => {
    // Keys can be changed together; the buttons of a mouse and the controls that are not keys, one by one.
    if (applied.delete(s.id) || (!selected.has(id) && (mouse || apart.has(id) || [...selected].some((i) => apart.has(i))))) { selected.clear(); delete drafts[s.id]; }
  };
  // What opens its window with a click is not let go by another one.
  const stays = (id, e) => mouse || (apart.has(id) && !e.target.closest(".control:has(.zone)"));
  const flip = (id, on) => {
    // Of a control, one action at a time.
    if (on) pieces.find((p) => p.ids.includes(id))?.ids.forEach((i) => selected.delete(i));
    on ? selected.add(id) : selected.delete(id);
    paint();
  };
  // Dragging the mouse over the keys picks several. With touch, dragging scrolls and tapping picks.
  let drag = null;
  const under = (e) => +document.elementFromPoint(e.clientX, e.clientY)?.closest("[data-key]")?.dataset.key || 0;
  board.onpointerdown = (e) => {
    const id = under(e);
    if (!id || e.button || e.pointerType === "touch") return;
    begin(id);
    drag = stays(id, e) || !selected.has(id);
    flip(id, drag);
  };
  board.onpointermove = (e) => {
    const id = drag !== null && !mouse && under(e);
    if (id && buttons.has(id) && !apart.has(id) && ![...selected].some((i) => apart.has(i)) && selected.has(id) !== drag) flip(id, drag);
  };
  board.onpointerup = board.onpointerleave = board.onpointercancel = () => (drag = null);
  // A click made with the keyboard has detail 0.
  board.onclick = (e) => {
    if (e.detail && e.pointerType !== "touch") return;
    // With the keyboard, a control opens on its first action and closes.
    const p = pieces.find((p) => p.piece === e.target);
    const id = p ? p.ids.find((id) => selected.has(id)) ?? p.ids[0] : +e.target.closest("[data-key]")?.dataset.key;
    if (!id) return;
    begin(id);
    flip(id, stays(id, e) || !selected.has(id));
    // On a phone the panel is below what is seen.
    if (e.detail) board.closest(".work").querySelector(".edit").scrollIntoView({ block: "nearest" });
  };
  const group = (label, ids) => button(label, () => { applied.delete(s.id); selected.clear(); ids.forEach((id) => selected.add(id)); paint(); }, { ariaLabel: `${s.label}: ${label}` });
  const wasd = ["W", "A", "S", "D"].flatMap((l) => s.keys.find((k) => k.label === l)?.id ?? []);
  paint();
  return [
    el("div", { className: "fields groups" }, ...(mouse ? [] : [...version, group(t("All"), s.keys.filter((k) => !apart.has(k.id)).map((k) => k.id)), ...(wasd.length === 4 ? [group(["W", "A", "S", "D"].map(cap).join(""), wasd)] : []), group(t("None"), [])])),
    el("div", { className: "board" }, board, ...(!layout && wasd.length ? [hint(t("Keys are named as on a US keyboard."))] : [])),
  ];
}

const names = (s, ids) => (ids.length > 8 ? t("{} keys", ids.length) : s.keys.filter((k) => ids.includes(k.id)).map(faceCap).join(", "));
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
  return el("div", { className: "block work" }, groups, board, panel);
}

/// The keys with their colors. Under another effect, painting one leaves the rest as they were or in the color in use.
function painter(s) {
  let c;
  const all = s.value?.effect && s.options.find((o) => o.value === s.value.effect)?.keys;
  const custom = s.options.find((o) => o.keys).value;
  if (all && s.value.keys) drawings[current] = s.value.keys;
  const colors = drawings[current] ?? Object.fromEntries(s.keys.map((k) => [k.id, s.value?.colors?.[0] ?? "#ffffff"]));
  const panel = editor(s, () => c.value);
  const [groups, board] = keyboard(s, (b, k) => {
    const c = colors[k.id] ?? "#000000";
    b.style.background = c;
    // Above 0.179 black reads better than white.
    b.style.color = luma(c) > 0.179 ? "#000" : "#fff";
    b.title = `${cap(k.label)}: ${c}`;
  }, (ids) => {
    if (!ids.length) return panel.replaceChildren(hint(t("Click or drag over keys to change their color.")), ...(all ? [] : [hint(t("Now another effect is on: painting a key changes to the drawing."))]));
    c = el("input", { type: "color", value: drafts[s.id] ?? colors[ids[0]] ?? "#000000", ariaLabel: t("Color of the selected keys") });
    panel.replaceChildren(line(names(s, ids), el("div", { className: "fields" }, c, primary(t("Paint"), () => {
      // Kept now: the effect can change before the device answers.
      drawings[current] = { ...colors, ...Object.fromEntries(ids.map((id) => [id, c.value])) };
      apply(s, s.value = { effect: custom, keys: drawings[current] });
    }))));
  });
  return el("div", { className: "block work" }, groups, board, panel);
}

// Layer shown in each board.
const layers = {};
const MODS = [["Ctrl", 1], ["Shift", 2], ["Alt", 4], ["Win", 8]];

function keymap(s) {
  if (!s.value) return row(s);
  const layer = s.layers.length < 2 ? "n" : layers[s.id] ?? "n";
  const mouse = state.devices[current]?.category === "mouse";
  const panel = el("div", { className: "edit" });
  const box = el("div", { className: "block work" });
  let change;
  const [groups, board] = keyboard(s, (b, k) => {
    const now = functionName({ ...s, sends: k.sends }, s.value[k.id]?.[layer]);
    const why = stuck(sentAt(s, k, layer));
    b.title = `${faceCap(k)}: ${now}${why ? `. ${why}` : ""}`;
    b.classList.toggle("stuck", !!why);
    const always = APART.test(k.label) || mouse || why;
    if (!always && now === faceCap(k)) return;
    b.ariaLabel = b.title;
    b.append(" ", el("span", { className: "now" }, now), ...(mouse || isControl(k) ? [] : [pictureOf({ ...s, sends: k.sends }, s.value[k.id]?.[layer])]));
  }, (ids) => {
    change = undefined;
    const [one] = ids.length === 1 ? s.keys.filter((k) => k.id === ids[0] && k.sends !== undefined) : [];
    if (one) {
      const [parts, open] = fixedControl(s, one);
      change = open;
      return panel.replaceChildren(...parts);
    }
    if (!ids.length) return panel.replaceChildren(hint(mouse ? t("Pick a button to change what it does. The mouse does it by itself, without simulating input.") : t("Pick one or more to change what they do. The device does it by itself, without simulating input.")));
    const code = s.value[ids[0]]?.[layer] ?? "";
    change = async () => {
      const next = await pickFunction(s, code, t("Function of {}", names(s, ids)));
      if (next !== undefined && next !== code || next !== undefined && ids.length > 1) {
        if (await apply(s, Object.fromEntries(ids.map((id) => [id, { [layer]: next }])))) invite(s, sentBy(s, next), layer === "f" && s.layers[1]);
      }
    };
    panel.replaceChildren(el("h3", {}, names(s, ids)), el("p", { className: "now" }, functionName(s, code)), ...notes(s, sentBy(s, code)), primary(t("Change function"), change));
  });
  // The buttons of a mouse go one at a time: a click is enough.
  if (mouse) box.addEventListener("click", (e) => e.target.closest("[data-key]") && change?.());
  // Neither do the controls that are not keys. One with several actions opens its list first.
  else box.addEventListener("click", (e) => e.target.closest(".strip [data-key], .control[data-key]") && change?.());
  if (s.layers.length > 1) groups.prepend(choice(t("Layer"), s.layers.map((label, i) => ({ value: "nf"[i], label: t(label) })), layer, (l) => { layers[s.id] = l; render(true); }));
  box.append(groups, board, panel);
  return box;
}

/// On a key, the name of a function that does not fit gives way to its icon.
const fitting = new ResizeObserver((all) => {
  for (const { target } of all) {
    const keys = [...target.querySelectorAll(":scope > button:not(.control)")].filter((b) => b.querySelector(".now"));
    keys.forEach((b) => b.classList.remove("brief"));
    const tight = keys.filter((b) => { const a = b.getBoundingClientRect(); return [...b.children].some((e) => { const r = e.getBoundingClientRect(); return r.width && (r.left < a.left + 2 || r.right > a.right - 2 || r.top < a.top || r.bottom > a.bottom); }); });
    tight.forEach((b) => b.classList.add("brief"));
  }
});

const BUTTONS = ["Left click", "Right click", "Middle click", "Back", "Forward"];

/// What a step of a macro does.
function stepName(s, e) {
  const legend = (key) => cap(s.keys.find((k) => k.key === key)?.label ?? "?");
  return {
    down: () => t("Press {}", legend(e.key)),
    up: () => t("Release {}", legend(e.key)),
    press: () => t("Press {}", t(BUTTONS[e.button - 1])),
    release: () => t("Release {}", t(BUTTONS[e.button - 1])),
    wheel: () => t(e.up ? "Scroll up" : "Scroll down"),
    wait: () => t("Wait {} ms", num(e.ms)),
  }[e.t]();
}

async function saveMacros(s, next) {
  const before = s.value;
  const ok = await set(s, s.value = next);
  if (!ok) s.value = before;
  return ok;
}

/// If the device refuses it, the recorder opens again with everything recorded. Gives back the number of the macro once saved.
async function editMacro(s, m) {
  if (!s.soft && !(await trusted(s.device))) return;
  const saved = m, text = (e) => stepName(s, e);
  while ((m = await record(s, m, text, saved))) {
    if (await saveMacros(s, [...(s.value ?? []).filter((o) => o.id !== m.id), m].sort((a, b) => a.id - b.id))) return m.id;
    await closed("macro");
  }
}

function newMacro(s) {
  const used = new Set([...(s.value ?? []).map((m) => m.id), ...(s.taken ?? [])]);
  const id = Array.from({ length: s.max }, (_, i) => i + 1).find((i) => !used.has(i));
  if (!id) return void say(t("There is room for {} macros at most.", s.max), true);
  return editMacro(s, { id, name: t("Macro {}", id), events: [] });
}

function macros(s) {
  const list = s.value ?? [];
  const save = (next) => saveMacros(s, next);
  const edit = (m) => editMacro(s, m);
  const add = primary(t("New macro"), () => newMacro(s));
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
const pair = (...panels) => el("div", { className: "pair" }, ...panels);
const title = (text, ...rest) => el("div", { className: "head" }, el("h2", {}, text), ...rest);

/// Turns the software macros on, asking first, or off.
async function flipSoft(on) {
  if (on && !(await ask(t("Turn on software macros?"), t("AllPeripheral will simulate input when you use one of their keys. Many games and tournaments forbid it and their anti-cheat may detect it. Turn them off before playing."), t("Turn on")))) return void render(true);
  return send("soft", { on, macros: state.soft.macros }, on ? t("Macros on") : t("Macros off"));
}

/// The macros run by the program, as a setting.
const softMacros = () => ({
  id: "soft", soft: true, label: t("Macros"), help: t("To launch one, pick a button in the page of its device. Each macro also has its own key, from F13 to F24. Launching it again stops it."),
  value: state.soft.macros, max: state.soft.max, keys: state.keys, taken: state.shortcuts.map((o) => o.keys.key - F13 + 1),
});

/// Macros run by the program, not by the device.
function software() {
  const s = state.soft;
  return [
    title(t("Software macros")),
    ...(s.error ? [el("p", { className: "notice bad" }, t(s.error))] : []),
    panel(
      row({ label: t("Enabled"), help: t("Off by default. If your device stores macros in its own memory, use those: they need no program.") }, toggle(t("Turn on software macros"), s.on, flipSoft)),
      macros(softMacros())),
  ];
}

/// Opens the editor of a shortcut or a scene. It closes once `save` says it went well.
/// Asked for from inside another one, it takes its place and gives it back as it was.
function editing(heading, fields, save, then) {
  const dialog = $("edit"), form = dialog.querySelector("form"), body = $("edit-fields");
  const under = dialog.open && { heading: $("edit-title").textContent, fields: [...body.childNodes], top: dialog.scrollTop, cancel: $("edit-cancel").onclick, submit: form.onsubmit, esc: dialog.oncancel, focus: document.activeElement };
  const leave = () => {
    if (!under) return dialog.close();
    $("edit-title").textContent = under.heading;
    body.replaceChildren(...under.fields);
    [$("edit-cancel").onclick, form.onsubmit, dialog.oncancel, dialog.scrollTop] = [under.cancel, under.submit, under.esc, under.top];
    under.focus.focus();
  };
  $("edit-title").textContent = heading;
  body.replaceChildren(...fields);
  $("edit-cancel").onclick = leave;
  dialog.oncancel = under ? (e) => { e.preventDefault(); leave(); } : null;
  form.onsubmit = async (e) => { e.preventDefault(); if (await save()) leave(); };
  if (under) return void body.querySelector("input, select, button")?.focus();
  dialog.showModal();
  if (then) dialog.addEventListener("close", () => then(), { once: true });
}

const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
/// What a device can change to.
function targets(d) {
  const onboard = d?.settings.find((s) => s.id === "profile")?.options ?? [];
  return [...Object.keys(d?.profiles ?? {}).map((n) => ({ to: { saved: n }, label: n })), ...onboard.map((o) => ({ to: { onboard: o.value }, label: t(o.label) }))];
}
const target = (d, to) => targets(d).find((o) => same(o.to, to))?.label ?? to.saved ?? t("Onboard profile {}", to.onboard);
/// The options as a list to choose from, with the one in use even if it is no longer there.
const asChoice = (options, to) => [...options, ...(to && !options.some((o) => same(o.to, to)) ? [{ to, label: target(null, to) }] : [])].map((o) => ({ value: JSON.stringify(o.to), label: o.label }));
const side = (input, role) => t(role === "calls" ? (input ? "Input for calls" : "Output for calls") : input ? "Audio input" : "Audio output");
const MOD_NAMES = () => (state.system === "macos" ? ["Ctrl", "Shift", "Option", "Cmd"] : MODS.map(([n]) => t(n)));

function comboName({ mods, key }) {
  const k = [...state.keys, ...state.media].find((k) => k.key === key);
  return [...MOD_NAMES().filter((_, i) => mods & (1 << i)), k ? cap(k.label) : "?"].join(" + ");
}

/// The settings of a device that a shortcut can change: those of a single value, and none that wears its memory.
const turnable = (d) => (d?.settings ?? []).filter((s) => ["toggle", "range", "choice"].includes(s.type) && s.id !== "profile" && !s.id.startsWith("memory_") && !s.options?.some((o) => CARRIER.test(o.label)));
/// What `how` does to a setting, which may not be there: its device can be away.
function turning(s, how) {
  const say1 = (v) => (typeof v === "boolean" && !s?.options ? t(v ? "On" : "Off") : s?.options?.some((o) => o.value === v) ? t(s.options.find((o) => o.value === v).label) : typeof v === "number" ? num(v) : String(v));
  return how.add !== undefined ? `${how.add > 0 ? "+" : "−"}${num(Math.abs(how.add))}` : how.next.map(say1).join(" / ");
}
/// The last part of a path, or a whole address.
const targetName = (target) => (/^[a-z][a-z\d+.-]+:/i.test(target) ? target : target.replace(/[\\/]+$/, "").split(/[\\/]/).at(-1) || target);

/// What a shortcut does, in a line.
function describe(a) {
  if (a.do === "open") return t("Open {}", targetName(a.target));
  if (a.do === "set") { const d = state.devices[a.device.id], s = d?.settings.find((s) => s.id === a.setting.id); return `${d?.name ?? a.device.name}: ${t(s?.label ?? a.setting.name)} ${turning(s, a.how)}`; }
  if (a.do === "lights") return t("Turn the lights off or on");
  if (a.do === "mute") return t("Mute or unmute the microphone");
  if (a.do === "macro") return `${t("Macro")}: ${state.soft?.macros.find((m) => m.id === a.id)?.name ?? "?"}`;
  if (a.do === "scene") return `${t("Scene")}: ${a.name}`;
  if (a.do === "profile") return `${state.devices[a.device.id]?.name ?? a.device.name}: ${a.to.step ? t(a.to.step === "next" ? "Next profile" : "Previous profile") : target(state.devices[a.device.id], a.to)}`;
  const names = a.devices.map((d) => d.name);
  const which = names.length === 1 ? names[0] : names.length === 2 ? names.join(" / ") : `${t(a.step === "next" ? "Next" : "Previous")} (${names.join(", ")})`;
  return `${side(a.input, a.role)}${a.role === "both" && state.audio?.calls ? ` (${t("also for calls")})` : ""}: ${which}`;
}

const saveShortcuts = (list, done) => send("shortcuts", { list: list.map(({ keys, action }) => ({ keys, action })) }, done);

/// `fixed` are the keys when a button of a device is going to send them, `then` what follows once saved, and `end` when it closes.
/// For a key of a deck, `own` says what it does now, the heading, more fields and how it is saved.
function editShortcut(at, fixed, then, end, own) {
  const old = own ? own.action && { action: own.action } : state.shortcuts[at];
  const able = Object.entries(state.devices).filter(([, d]) => targets(d).length);
  const all = Object.entries(state.devices).filter(([, d]) => targets(d).length || canKeep(d));
  const audio = state.audio;
  // One draft for each kind, to come back to it.
  const drafts = {
    profile: { do: "profile", device: (able[0] ?? all[0]) && { id: (able[0] ?? all[0])[0], name: (able[0] ?? all[0])[1].name }, to: { step: "next" } },
    output: { do: "audio", input: false, role: "both", step: "next", devices: [] },
    input: { do: "audio", input: true, role: "both", step: "next", devices: [] },
    scene: { do: "scene", name: state.scenes[0]?.name },
    mute: { do: "mute" },
    lights: { do: "lights" },
    macro: { do: "macro", id: state.soft?.macros[0]?.id },
    set: { do: "set" },
    open: { do: "open", target: "" },
    none: { do: "none" },
  };
  const kindOf = (a) => (a.do === "audio" ? (a.input ? "input" : "output") : a.do);
  let kind = old ? kindOf(old.action) : own ? "none" : able.length ? "profile" : "output";
  if (old) drafts[kind] = structuredClone(old.action);
  const part = el("div", { className: "part" });
  /// A profile being made here, if any: it is also saved with the shortcut.
  let making;
  const fresh = (what, make) => button(t("New…"), make, { ariaLabel: `${t("New…")} ${what}` });
  const redraw = {
    profile(a) {
      if (!a.device) return [hint(t("No devices connected."))];
      const here = all.map(([id, d]) => ({ value: id, label: d.name }));
      if (!here.some((o) => o.value === a.device.id)) here.push({ value: a.device.id, label: `${a.device.name} (${t("not connected")})` });
      const steps = [{ to: { step: "next" }, label: t("Next profile") }, { to: { step: "previous" }, label: t("Previous profile") }];
      const d = state.devices[a.device.id], some = targets(d);
      const make = canKeep(d) && (making || !some.length) && maker(keepNow(a.device.id), t("Profile"), some.map((o) => o.label), (to) => { a.to = to; making = null; draw(); }, some.length ? () => { making = null; draw(); } : null);
      making = make || null;
      return [
        line(t("Device"), here.length === 1 ? el("span", {}, here[0].label) : choice(t("Device"), here, a.device.id, (id) => { a.device = { id, name: state.devices[id]?.name ?? a.device.name }; a.to = { step: "next" }; making = null; draw(); })),
        ...(d && !some.length ? [] : [line(t("Change to"), el("div", { className: "fields" }, choice(t("Change to"), asChoice([...steps, ...targets(state.devices[a.device.id])], a.to), JSON.stringify(a.to), (v) => (a.to = JSON.parse(v))), ...(canKeep(d) && !make ? [fresh(t("Profile"), () => { making = true; draw(); making.called.focus(); })] : [])))]),
        ...(make ? [make.view] : []),
      ];
    },
    audio(a) {
      const now = audio?.[a.input ? "inputs" : "outputs"] ?? [];
      const all = [...now.map(({ id, name }) => ({ id, name, here: true })), ...a.devices.filter((d) => !now.some((n) => n.id === d.id))];
      const boxes = all.map((d) => {
        const c = el("input", { type: "checkbox", checked: a.devices.some((o) => o.id === d.id) });
        c.onchange = () => {
          const on = new Set(a.devices.map((o) => o.id));
          c.checked ? on.add(d.id) : on.delete(d.id);
          a.devices = all.filter((o) => on.has(o.id)).map(({ id, name }) => ({ id, name }));
          order.hidden = a.devices.length < 3;
        };
        return el("label", {}, c, el("span", {}, d.name, ...(d.here ? [] : [el("small", {}, ` (${t("not connected")})`)])));
      });
      const order = line(t("Direction"), choice(t("Direction"), [{ value: "next", label: t("Next") }, { value: "previous", label: t("Previous") }], a.step, (v) => (a.step = v)));
      order.hidden = a.devices.length < 3;
      return [
        ...(audio?.calls ? [line(t("Changes"), choice(t("Changes"), [{ value: "both", label: t("Sound and calls") }, { value: "sound", label: t("Only sound") }, { value: "calls", label: t("Only calls") }], a.role, (v) => (a.role = v)))] : []),
        el("div", { className: "checks", role: "group", ariaLabel: t("Audio devices") }, ...boxes),
        hint(all.length ? t("With one device it goes straight to it. With two it switches between them. With more it goes through them in order, skipping those not connected.") : t("No audio devices were found.")),
        order,
      ];
    },
    scene(a) {
      const add = (b) => { b.onclick = () => editScene(undefined, (name) => { a.name = name; draw(); }); return b; };
      return a.name ? [line(t("Scene"), el("div", { className: "fields" }, choice(t("Scene"), [...new Set([...state.scenes.map((s) => s.name), a.name])].map((n) => ({ value: n, label: n })), a.name, (v) => (a.name = v)), add(fresh(t("Scene")))))] : [line(t("No scenes yet."), add(button(t("New scene"))))];
    },
    macro(a) {
      const add = (b) => { b.onclick = async () => { const id = await newMacro(softMacros()); if (id) { a.id = id; draw(); } }; return b; };
      return a.id ? [line(t("Macro"), el("div", { className: "fields" }, choice(t("Macro"), state.soft.macros.map((m) => ({ value: m.id, label: m.name })), a.id, (v) => (a.id = v)), add(fresh(t("Macro"))))), ...(state.soft.on ? [] : [line(t("Software macros are turned off."), button(t("Turn on"), async () => { if (await flipSoft(true)) draw(); }, { ariaLabel: t("Turn on software macros") }))])] : [line(t("No macros yet."), add(button(t("New macro"))))];
    },
    set(a) {
      const here = Object.entries(state.devices).filter(([, d]) => turnable(d).length).map(([id, d]) => ({ value: id, label: d.name }));
      const own = (id) => state.devices[id]?.settings.some((s) => s.id === "managed" && !s.value);
      const first = here.find((o) => !own(o.value)) ?? here[0];
      a.device ??= first && { id: first.value, name: first.label };
      if (!a.device) return [hint(t("No devices connected."))];
      if (!here.some((o) => o.value === a.device.id)) here.push({ value: a.device.id, label: `${a.device.name} (${t("not connected")})` });
      const all = turnable(state.devices[a.device.id]);
      const start = (s) => {
        a.setting = { id: s.id, name: s.label };
        a.how = s.type === "toggle" ? { next: [false, true] } : s.type === "choice" ? { next: s.options.map((o) => o.value) } : { add: /dpi/i.test(s.label) ? 100 : Math.max(1, Math.round((s.max - s.min) / s.step / 20)) * s.step };
      };
      if (!a.setting) start(all.find((s) => s.id === "dpi") ?? all.find((s) => s.id === "brightness") ?? all[0]);
      const s = all.find((s) => s.id === a.setting.id);
      return [
        line(t("Device"), here.length === 1 ? el("span", {}, here[0].label) : choice(t("Device"), here, a.device.id, (id) => { a.device = { id, name: here.find((o) => o.value === id).label }; delete a.setting; draw(); })),
        line(t("Setting"), all.length ? longChoice(t("Setting"), all.map((s) => ({ value: s.id, label: t(s.label), group: t(s.group) })), a.setting.id, (id) => { start(all.find((s) => s.id === id)); draw(); }, t(a.setting.name)) : el("span", {}, t(a.setting.name))),
        ...(own(a.device.id) ? [hint(t('This mouse works with its own memory, which is not made to change many times a day. Turn on "Managed by AllPeripheral" in its page to change its DPI and the rest from here.'))] : []),
        ...(s ? turn(s, a) : [line(t("Change to"), el("span", {}, turning(s, a.how)))]),
      ];
    },
    open(a) {
      const path = el("input", { type: "text", maxLength: 1000, value: a.target, ariaLabel: t("Program, file or address"), autocapitalize: "off", spellcheck: false });
      path.oninput = () => (a.target = path.value.trim().replace(/^"(.*)"$/, "$1"));
      return [
        el("label", { className: "field" }, t("Program, file or address"), path),
        hint(`${t("The whole path of a program, a file or a folder, or an address such as https://example.com.")} ${state.system === "windows" ? t("In File Explorer, right-click it, choose Copy as path and paste it here.") : ""}`),
        hint(t("It opens as with a double click, and closing AllPeripheral does not close it.")),
      ];
    },
    none: () => [],
    mute: () => [hint(t("It mutes the default microphone in the system, for every program. The icon shows it."))],
    lights: () => [hint(t("All of them go off, and come back as they were when it is pressed again or when you choose a light."))],
  };
  const taking = () => t("With one value it goes straight to it. With two it switches between them. With more it goes through them in order.");
  /// How a setting changes: a step, or some of its values.
  const turn = (s, a) => {
    if (s.type === "toggle") return [line(t("Change to"), choice(t("Change to"), [["Switch", [false, true]], ["On", [true]], ["Off", [false]]].map(([label, value]) => ({ value: JSON.stringify(value), label: t(label) })), JSON.stringify(a.how.next), (v) => (a.how = { next: JSON.parse(v) })))];
    if (s.type === "choice") return [
      el("div", { className: "checks", role: "group", ariaLabel: t("Change to") }, ...s.options.map((o) => {
        const c = el("input", { type: "checkbox", checked: a.how.next.includes(o.value) });
        c.onchange = () => (a.how = { next: s.options.map((p) => p.value).filter((v) => (v === o.value ? c.checked : a.how.next.includes(v))) });
        return el("label", {}, c, el("span", {}, t(o.label)));
      })),
      hint(taking()),
    ];
    const way = a.how.next ? "values" : a.how.add < 0 ? "down" : "up";
    const exact = (label, value, min, set) => { const e = el("input", { type: "number", min, max: s.max, step: s.step, value, required: true, ariaLabel: label }); e.oninput = () => set(e.valueAsNumber); return e; };
    const now = Math.min(s.max, Math.max(s.min, s.value ?? s.min));
    return [
      line(t("How it changes"), choice(t("How it changes"), [{ value: "up", label: t("Raise") }, { value: "down", label: t("Lower") }, { value: "values", label: t("Choose values") }], way, (v) => {
        const by = Math.abs(a.how.add || s.step);
        a.how = v === "values" ? { next: [now] } : { add: v === "up" ? by : -by };
        draw();
      })),
      ...(way === "values" ? [
        line(t("Values"), el("div", { className: "fields" }, ...a.how.next.map((v, i) => exact(`${t("Value")} ${i + 1}`, v, s.min, (n) => (a.how.next[i] = n))),
          ...(a.how.next.length < 8 ? [button("+", () => { a.how.next.push(a.how.next.at(-1)); draw(); }, { ariaLabel: t("Add a value"), title: t("Add a value") })] : []),
          ...(a.how.next.length > 1 ? [button("−", () => { a.how.next.pop(); draw(); }, { ariaLabel: t("Remove a value"), title: t("Remove a value") })] : []))),
        hint(taking()),
      ] : [line(t("Each time"), exact(t("Each time"), Math.abs(a.how.add), s.step, (n) => (a.how.add = way === "up" ? n : -n)))]),
    ];
  };
  const draw = () => {
    // Whoever goes with the keyboard stays where they were.
    const at = part.contains(document.activeElement) && document.activeElement.ariaLabel;
    part.replaceChildren(...redraw[drafts[kind].do](drafts[kind]));
    if (at) ([...part.querySelectorAll("[aria-label]")].find((e) => e.ariaLabel === at) ?? part.querySelector("button, input, select"))?.focus();
  };
  draw();
  const what = [...(own ? [["none", "Nothing"]] : []), ["profile", "Change the profile of a device"], ["set", "Change a setting of a device"], ["output", "Change the audio output"], ["input", "Change the audio input"], ["scene", "Apply a scene"], ["mute", "Mute or unmute the microphone"], ["lights", "Turn the lights off or on"], ["open", "Open a program, a file or a web page"], ...(state.soft && has("soft") ? [["macro", "Launch a software macro"]] : [])].map(([value, label]) => ({ value, label: t(label) }));

  const usable = [...state.keys, ...state.media].filter((k) => k.group !== "Modifiers" && k.code !== "BackslashUS");
  let chosen = (fixed ?? old?.keys)?.key;
  const slot = el("span", {});
  const put = (k) => { chosen = k; slot.replaceChildren(longChoice(t("Key"), usable.map((k) => ({ value: k.key, label: cap(k.label), group: t(k.group) })), chosen, (v) => { put(v); check(); }, t("Choose a key"))); };
  const mods = MOD_NAMES().map((n, i) => [el("input", { type: "checkbox", checked: !!((fixed ?? old?.keys)?.mods & (1 << i)) }), n]);
  const keys = () => ({ mods: mods.reduce((a, [c], i) => a | (c.checked ? 1 << i : 0), 0), key: chosen });
  const warn = hint(t("Ctrl + Alt is the same as AltGr: check that this key does not type a character you use."));
  const check = () => {
    const now = keys();
    const typed = !["F keys", "Editing and navigation", "Numeric keypad", "Media", "Mouse"].includes(usable.find((k) => k.key === now.key)?.group);
    warn.hidden = !(state.system === "windows" && now.key && typed && (now.mods & 13) === 5);
  };
  const listen = listener((k, down) => {
    if (!usable.includes(k)) return say(t("That key cannot be recorded."), true);
    put(k.key);
    mods.forEach(([c], i) => (c.checked = down[i]));
    check();
  });
  const combo = el("div", { className: "part" }, line(t("Keys"), listen), el("div", { className: "fields" }, ...mods.map(([c, n]) => el("label", {}, c, n)), slot), warn);
  combo.addEventListener("change", check);
  put(chosen);
  check();
  editing(own ? own.heading : at === undefined ? t("New shortcut") : t("Edit shortcut"), [line(t("Action"), choice(t("Action"), what, kind, (v) => { kind = v; making = null; draw(); })), part, ...(own ? own.fields : fixed && !fixed.free ? [] : [combo])], async () => {
    const action = drafts[kind];
    if (action.do === "profile" && !action.device) return say(t("No devices connected."), true);
    // What was being created is not lost.
    if (action.do === "profile" && making && (making.called.value.trim() || !targets(state.devices[action.device.id]).length) && !(await making.save())) return;
    if (action.do === "scene" && !action.name) return say(t("There are no scenes yet. Create one first."), true);
    if (action.do === "audio" && !action.devices.length) return say(t("Choose at least one audio device."), true);
    if (action.do === "macro" && !action.id) return say(t("No macros yet."), true);
    if (action.do === "set" && !action.device) return say(t("No devices connected."), true);
    if (action.do === "set" && !action.how.next?.length && !action.how.add) return say(t("Choose at least one value."), true);
    if (action.do === "open" && !action.target) return say(t("Write what to open."), true);
    if (!own && !chosen) return say(t("Choose a key"), true);
    // It would go back from the second one, and never reach what follows.
    if (action.how?.next) action.how.next = [...new Set(action.how.next)];
    if (["profile", "set"].includes(action.do) && !(await trusted(action.device.id))) return;
    if (own) return own.save(action.do === "none" ? null : action);
    const list = [...state.shortcuts];
    list.splice(at ?? list.length, 1, { keys: keys(), action });
    const ok = await saveShortcuts(list, t("Shortcut saved"));
    if (ok) then?.();
    return ok;
  }, end);
}

/// A device whose settings can be kept in a profile.
const canKeep = (d) => !!d && !d.offline && d.settings.some((s) => s.type !== "info");
const keepNow = (id) => ({
  help: state.devices[id].category === "headset" ? t("It keeps the settings the headset has now, with its equalizer.") : t("It keeps the settings the device has now."),
  save: async (n) => ((await send("profile", { device: id, action: "save", name: n }, t("Profile saved"))) ? { saved: n } : undefined),
});

/// Fields to save something new without leaving a dialog. `make`: `{ help, fields?, save(name) }`, where `save` gives the value to choose, which goes to `done`.
function maker(make, what, taken, done, cancel) {
  const called = el("input", { type: "text", maxLength: 40, placeholder: t("Name"), ariaLabel: `${t("Name")}: ${what}` });
  const save = async () => {
    const n = called.value.trim();
    if (!n) return say(t("Type a name."), true), called.focus(), false;
    if (taken.includes(n) && !(await ask(t("Replace the profile?"), t('There is already a profile called "{}".', n), t("Replace")))) return false;
    const made = await make.save(n);
    if (made === undefined) return false;
    done(made);
    return true;
  };
  called.onkeydown = (e) => { if (e.key === "Enter") { e.preventDefault(); if (!e.isComposing) save(); } };
  const view = el("div", { className: "making" }, hint(make.help), ...(make.fields?.() ?? []), el("div", { className: "fields" }, called, button(t("Save and choose"), save, { ariaLabel: `${t("Save and choose")}: ${what}` }), ...(cancel ? [button(t("Cancel"), cancel, { ariaLabel: `${t("Cancel")}: ${what}` })] : [])));
  return { called, save, view };
}

/// What a scene does with something: one of `options`, or nothing. With `make`, a new one can be saved without leaving.
function scenePick(label, options, now, set, make, waiting) {
  const box = el("div", { className: "part" });
  const draw = (making) => {
    const all = options();
    const has = now === undefined || all.some((o) => same(o.value, now));
    const list = [{ value: null, label: t("Do not change") }, ...all.map((o) => ({ ...o, value: JSON.stringify(o.value) })), ...(has ? [] : [{ value: JSON.stringify(now), label: now.name ?? now.saved ?? (now.onboard !== undefined ? target(null, now) : String(now)) }])];
    const pick = list.length < 2 ? el("span", { className: "soft" }, t("Do not change")) : choice(typeof label === "string" ? label : label[0], list, now === undefined ? null : JSON.stringify(now), (v) => { now = v === null ? undefined : JSON.parse(v); set(now); });
    const name = typeof label === "string" ? label : label[0];
    const open = button(t("New…"), () => draw(true), { ariaLabel: `${t("New…")} ${name}`, hidden: making });
    box.replaceChildren(line(typeof label === "string" ? label : el("span", {}, label[0], el("small", {}, ` ${label[1]}`)), el("div", { className: "fields" }, pick, ...(make ? [open] : []))));
    waiting.delete(box);
    if (!making) return;
    const { called, save, view } = maker(make, name, all.map((o) => o.label), (made) => { set((now = made)); draw(); }, () => draw());
    waiting.set(box, () => (called.value.trim() ? save() : true));
    box.append(view);
    called.focus();
  };
  draw();
  return box;
}

/// A look for all the lights, made without leaving the scene.
function sceneLight() {
  const look = { effect: "static", colors: [light.color], level: shared(lit()) ?? 80 };
  const colors = el("div", { className: "fields" });
  const paint = () => {
    colors.hidden = !["static", "breathing"].includes(look.effect);
    colors.replaceChildren(...look.colors.map((c, i) => { const e = el("input", { type: "color", value: c, ariaLabel: `${t("Color")} ${i + 1}` }); e.onchange = () => (look.colors[i] = e.value); return e; }),
      ...(look.colors.length < 6 ? [button("+", () => { look.colors.push(look.colors.at(-1)); paint(); }, { ariaLabel: t("Add a color"), title: t("Add a color") })] : []),
      ...(look.colors.length > 1 ? [button("−", () => { look.colors.pop(); paint(); }, { ariaLabel: t("Remove a color"), title: t("Remove a color") })] : []));
  };
  paint();
  return {
    help: t("It is also kept in the page of the lights. With several colors, each device takes one."),
    fields: () => [line(t("Effect"), choice(t("Effect"), Object.entries(EFFECTS).filter(([value]) => value !== "off").map(([value, label]) => ({ value, label: t(label) })), look.effect, (v) => { look.effect = v; paint(); })), line(t("Color"), colors), line(t("Brightness"), slider(t("Brightness"), { min: 0, max: 100, step: 1, unit: "%" }, look.level, (v) => (look.level = v)))],
    async save(name) { const made = { name, ...structuredClone(look) }; return (await keepLook(made)) ? made : undefined; },
  };
}

let opening;
/// `then` receives the name of the scene once saved.
async function editScene(at, then) {
  const mine = (opening = {});
  // They are only asked for in their pages.
  await Promise.all(["controllers", "sound"].filter(has).map((id) => loadPart(id).catch(() => {})));
  // Asked for twice, or from a dialog that was closed meanwhile.
  if (mine !== opening || (then && !$("edit").open)) return;
  const old = state.scenes[at];
  const scene = structuredClone(old ?? { name: "", profiles: {}, audio: [] });
  scene.controllers ??= {};
  const waiting = new Map();
  const name = el("input", { type: "text", maxLength: 60, required: true, value: scene.name });
  const away = (text) => `${text} (${t("not connected")})`;
  const put = (all, key) => (v) => { if (v === undefined) delete all[key]; else all[key] = v; };
  const group = (label, ...rows) => el("section", { className: "part" }, el("h3", {}, label), ...rows);
  const devices = [...new Set([...Object.keys(state.devices), ...Object.keys(scene.profiles)])].map((id) => {
    const d = state.devices[id];
    const kind = d && t({ keyboard: "Keyboard", mouse: "Mouse", headset: "Headset", controller: "Controller", deck: "Stream controller", accessory: "Accessory" }[d.category] ?? "Device");
    return scenePick(d ? [d.name, kind] : away(state.names[id] ?? id), () => targets(state.devices[id]).map((o) => ({ value: o.to, label: o.label })), scene.profiles[id], put(scene.profiles, id), d && !d.offline && keepNow(id), waiting);
  });
  const plain = (name, effect, colors, level = null) => ({ name, effect, colors, level });
  const lights = lit().length || scene.lights ? [scenePick(t("All the lights"), () => [
    { value: plain(t("Off"), "off", []), label: t("Off") },
    ...looks().map((l) => ({ value: plain(l.name, l.effect, l.colors, l.level), label: l.name, group: t("Saved lights") })),
    ...PALETTES.map(([label, colors]) => ({ value: plain(label(), "static", colors), label: label(), group: t("Palettes") })),
  ], scene.lights, put(scene, "lights"), sceneLight(), waiting)] : [hint(t("No connected device has lights that can be changed."))];
  const known = has("controllers") ? partData.controllers?.controllers ?? [] : [];
  const pads = [...new Set([...known.map((c) => c.id), ...Object.keys(scene.controllers)])].map((id) => {
    const c = known.find((c) => c.id === id);
    const saved = () => partData.controllers?.controllers.find((c) => c.id === id)?.saved ?? [];
    return scenePick(c?.connected ? c.name : away(c?.name ?? id), () => saved().map((p) => ({ value: p.name, label: p.name })), scene.controllers[id], put(scene.controllers, id), c && {
      help: t("It keeps the dead zones, curves, buttons and lights that the page of the controller has now."),
      save: async (n) => ((await sendPart("controllers", { do: "keep", id, name: n }, t("Profile saved"))) ? n : undefined),
    }, waiting);
  });
  const sounds = [false, true].flatMap((input) => (state.audio?.calls ? ["sound", "calls"] : ["both"]).map((role) => {
    const covers = (s) => s.input === input && (s.role === role || s.role === "both" || role === "both");
    const now = scene.audio.find(covers)?.device;
    const all = state.audio?.[input ? "inputs" : "outputs"] ?? [];
    const options = [{ value: null, label: t("Do not change") }, ...all.map((d) => ({ value: d.id, label: d.name })), ...(now && !all.some((d) => d.id === now.id) ? [{ value: now.id, label: away(now.name) }] : [])];
    const pick = { input, role, device: now };
    return { pick, view: line(side(input, role), choice(side(input, role), options, now?.id ?? null, (id) => (pick.device = id === null ? undefined : all.find((d) => d.id === id) ?? now))) };
  }));
  const tuned = has("sound") && partData.sound ? [scenePick(t("Volume and equalizer"), () => partData.sound.profiles.map((p) => ({ value: p.name, label: p.name })), scene.sound, put(scene, "sound"), {
    help: t("It keeps the volume, the balance and the equalizer that every audio device has now."),
    save: async (n) => ((await sendPart("sound", { do: "keep", name: n }, t("Profile saved"))) ? n : undefined),
  }, waiting)] : [];
  editing(old ? t("Edit scene") : t("New scene"), [
    el("label", { className: "field" }, t("Name"), name),
    group(t("Devices"), ...(devices.length ? devices : [hint(t("No devices connected."))])),
    group(t("Lights"), ...lights),
    ...(has("controllers") || pads.length ? [group(t("Controllers"), ...(pads.length ? pads : [hint(t("Connect a controller to choose its profile."))]))] : []),
    group(t("Sound"), ...(state.audio ? sounds.map((s) => s.view) : []), ...tuned),
  ], async () => {
    // What was being created is not lost.
    for (const save of [...waiting.values()]) if (!(await save())) return;
    scene.name = name.value.trim();
    if (state.audio) scene.audio = sounds.filter((s) => s.pick.device).map(({ pick: { input, role, device } }) => ({ input, role, device: { id: device.id, name: device.name } }));
    for (const id of Object.keys(scene.profiles)) if (!(await trusted(id))) return;
    if (scene.lights) for (const [id] of lit()) if (!(await trusted(id))) return;
    const list = [...state.scenes];
    list.splice(at ?? list.length, 1, scene);
    const ok = await send("scenes", { list }, t("Scene saved"));
    if (ok) then?.(scene.name);
    return ok;
  });
}

/// The order that does it from a shortcut of the desktop, a Stream Deck or a scheduled task, with the quotes of each system.
function orderOf(a) {
  // A number with a sign goes up or down.
  const word = (v) => (typeof v === "boolean" ? (v ? "on" : "off") : v < 0 ? `=${v}` : String(v));
  const words = a.do === "scene" ? ["--scene", a.name] : ["--set", a.device.id, a.setting.id, ...(a.how.add === undefined ? a.how.next.map(word) : [`${a.how.add > 0 ? "+" : ""}${a.how.add}`])];
  // PowerShell and the command prompt read these even between quotes, and a name can come from someone else's file.
  if (words.some((w) => (state.system === "windows" ? /["\u201c-\u201e%$`\p{C}]/u : /\p{C}/u).test(w))) throw new Error(t("The name has signs that a terminal would misread. Change it first."));
  const quoted = (s) => (state.system === "windows" ? `"${s.replace(/(\\*)"/g, '$1$1\\"').replace(/\\+$/, "$&$&")}"` : `'${s.replaceAll("'", "'\\''")}'`);
  return [state.program ?? "allperipheral", ...words].map((w) => (/^--?\w+$/.test(w) ? w : quoted(w))).join(" ");
}
async function copyOrder(a) {
  try {
    await navigator.clipboard.writeText(orderOf(a));
    say(t("Copied"));
  } catch (e) {
    say(e.message, true);
  }
}

/// Keys that work in any program, and sets of changes made at once.
const rowTools = () => {
  const actions = (name, tryIt, edit, del, ...more) => el("div", { className: "fields" }, ...more, button(t("Try"), tryIt, { ariaLabel: t("Try {}", name) }), button(t("Edit"), edit, { ariaLabel: t("Edit {}", name) }), button(t("Delete"), del, { ariaLabel: t("Delete {}", name) }));
  const drop = async (list, i, name, heading, save) => { if (await ask(heading, t('"{}" will be deleted.', name), t("Delete"))) save(list.toSpliced(i, 1)); };
  const copy = (name, a) => button(t("Copy command"), () => copyOrder(a), { ariaLabel: `${t("Copy command")}: ${name}`, title: t("To launch it from a shortcut of the desktop, a Stream Deck or a scheduled task.") });
  return { actions, drop, copy };
};

function shortcutRow(s, i) {
  const { actions, drop, copy } = rowTools();
  const name = comboName(s.keys);
  return el("div", { className: "row" },
    el("div", { className: "name" }, el("span", {}, el("kbd", {}, name), ` ${describe(s.action)}`), ...(s.busy ? [el("p", { className: "bad-text" }, t("Another program or the system already uses these keys: choose others."))] : [])),
    actions(name, () => send("act", s.action, t("Done")), () => editShortcut(i), () => drop(state.shortcuts, i, name, t("Delete the shortcut?"), (l) => saveShortcuts(l, t("Shortcut deleted"))), ...(s.action.do === "set" ? [copy(name, s.action)] : [])));
}

function control() {
  const { actions, drop, copy } = rowTools();
  const shortcuts = state.shortcuts.map(shortcutRow);
  const scenes = state.scenes.map((s, i) => line(s.name, actions(s.name, () => send("act", { do: "scene", name: s.name }, t("Done")), () => editScene(i), () => drop(state.scenes, i, s.name, t("Delete the scene?"), (list) => send("scenes", { list }, t("Scene deleted"))),
    copy(s.name, { do: "scene", name: s.name }))));
  return [
    title(t("Shortcuts and scenes")),
    ...(state.shortcut_error ? [el("p", { className: "notice bad" }, t("The shortcuts do not work: {}.", t(state.shortcut_error)))] : []),
    pair(panel(
      row({ label: t("Shortcuts"), help: [t("Keys that work in any program: they change profiles, settings or audio, or open something. Only this program receives them. The same keys can do several things."), ...(state.system === "linux" ? [t("On Wayland the desktop asks before accepting them and may assign other keys.")] : [])].join(" ") }, primary(t("New shortcut"), () => editShortcut())),
      ...(shortcuts.length ? shortcuts : [hint(t("No shortcuts yet."))])),
    panel(
      row({ label: t("Scenes"), help: t("A scene changes profiles, lights, controllers and sound at once. Launch it with a shortcut or from the icon of the program.") }, primary(t("New scene"), () => editScene())),
      ...(scenes.length ? scenes : [hint(t("No scenes yet."))]))),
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
  const file = el("input", { type: "file", accept: ".json,application/json", hidden: true });
  file.onchange = importProfiles;
  const rows = [row({ label: t("Profiles on this computer"), help: t("They do not include macros or what is in the memory of the device, such as the buttons and DPI stages of some mice.") }, el("div", { className: "fields" }, name, add, button(t("Import"), () => file.click(), { ariaLabel: `${t("Import")}: ${t("Profiles")}` }), file))];
  for (const [n, now] of Object.entries(d.profiles)) {
    const load = button(now ? t("In use") : t("Use"), () => go({ action: "load", name: n }, t("Profile applied")), { ariaLabel: t("Use {}", n), disabled: now });
    const del = button(t("Delete"), async () => { if (await ask(t("Delete the profile?"), t('"{}" will be deleted from this computer.', n), t("Delete"))) go({ action: "delete", name: n }, t("Profile deleted")); }, { ariaLabel: t("Delete {}", n) });
    rows.push(line(n, el("div", { className: "fields" }, load, button(t("Export"), () => exportProfile(n), { ariaLabel: t("Export {}", n) }), del)));
  }
  if (d.slots) {
    const slots = Array.from({ length: d.slots }, (_, i) => ({ value: i + 1, label: t("Onboard profile {}", i + 1) }));
    let slot = 1;
    const store = primary(t("Save to device"), async () => {
      if (await ask(t("Save to the memory of the device?"), t("The current settings will replace onboard profile {}. The first time, what can be read and restored of that profile is saved on this computer.", slot), t("Save"))) go({ action: "store", slot }, t("Saved to the device"));
    });
    rows.push(row({ label: t("Device memory") }, el("div", { className: "fields" }, choice(t("Target onboard profile"), slots, slot, (n) => (slot = n)), store)));
  }
  return rows;
}

/// Whose battery the icon of the program shows.
function batteryIcon(ui) {
  const name = t("Battery in the icon"), now = state.ui.icon;
  const all = Object.entries(state.devices).filter(([, d]) => d.settings.some((s) => /^battery(_left|_right)?$/.test(s.id))).map(([value, d]) => ({ value, label: d.name }));
  if (now && now !== "lowest" && !all.some((o) => o.value === now)) all.push({ value: now, label: state.names?.[now] ? `${state.names[now]} (${t("not connected")})` : t("not connected") });
  return choice(name, [{ value: "", label: t("Off") }, { value: "lowest", label: t("The lowest one") }, ...all], now, (icon) => ui({ icon }));
}

function preferences() {
  const ui = (change) => { say(""); send("ui", Object.assign(state.ui, change)); };
  const pickLang = choice(t("Language"), [{ value: null, label: t("Automatic") }, ...Object.entries(LANGS).map(([value, label]) => ({ value, label, lang: value }))], state.ui.lang, (lang) => ui({ lang }));
  const file = el("input", { type: "file", accept: ".json,application/json", hidden: true });
  file.onchange = importSettings;
  const prose = (heading, ...text) => el("div", { className: "prose" }, el("h3", {}, heading), ...text.map((x) => el("p", {}, x)));
  return [
    title(t("Preferences")),
    pair(panel(...appearance(ui)), el("div", { className: "stack" }, panel(...sectionSwitches(ui)), panel(
      row({ label: t("Start with the computer"), help: t("Applies your saved settings as soon as you sign in.") }, toggle(t("Start with the computer"), state.autostart, (on) => send("autostart", { on }, on ? t("It will start with the computer") : t("It will no longer start by itself")))),
      row({ label: t("Look for new versions"), help: t("Off by default. On each start it asks GitHub for the latest version and tells you if there is a new one. It downloads nothing. GitHub sees your IP address.") }, el("div", { className: "fields" }, ...(state.ui.updates && state.update ? [el("small", { title: state.update.error ?? "" }, state.update.error ? t("Could not check") : state.update.version ? t("{} is available", state.update.version) : t("Up to date"))] : []), toggle(t("Look for new versions"), state.ui.updates, (updates) => ui({ updates })))),
      row({ label: t("Low battery warning"), help: t("A notification when a device goes down to this level.") }, choice(t("Low battery warning"), [...new Set([0, 10, 15, 20, 30, state.ui.battery])].sort((a, b) => a - b).map((value) => ({ value, label: value ? `${value} %` : t("Never") })), state.ui.battery, (battery) => ui({ battery }))),
      row({ label: t("Say when one is fully charged"), help: t("A notification, up to ten minutes later.") }, toggle(t("Say when one is fully charged"), state.ui.charged, (charged) => ui({ charged }))),
      row({ label: t("Battery in the icon"), help: t("How much is left, next to the clock. Point at the icon to see every device.") }, batteryIcon(ui)),
      row({ label: t("On-screen message"), help: t("After a shortcut, it says for a moment what has changed.") }, toggle(t("On-screen message"), state.ui.sign, (sign) => ui({ sign }))),
      row({ label: t("Language") }, pickLang),
      row({ label: t("Settings file"), help: t("A copy of what you have changed and of your profiles, to keep or to take to another computer.") }, el("div", { className: "fields" }, button(t("Export"), () => exportSettings("allperipheral.json", (all) => all)), button(t("Import"), () => file.click()), file)),
      reporting(),
      row({ label: t("Quit AllPeripheral"), help: t("Your devices keep their current settings, but nothing is applied again until you open it.") }, button(t("Quit"), quit, { ariaLabel: t("Quit AllPeripheral") }))))),
    panel(
      prose(`AllPeripheral ${state.version}`, "Copyright © 2026 IvelianK and contributors.", t("Offered without warranty, to the extent permitted by law. It is free software: you can redistribute and modify it under the GPL, version 3.")),
      el("div", { className: "fields" }, outside(t("License"), "https://www.gnu.org/licenses/gpl-3.0.html"), outside(t("Source code"), REPO), outside(t("Supported devices"), `${REPO}/blob/main/docs/devices.md`), outside(t("Third-party licenses"), `${REPO}/blob/main/THIRD_PARTY.md`)),
      prose(t("Privacy"), t("Everything stays on this computer. There are no accounts and no telemetry. The program only connects to the internet if you ask it to look for new versions. Your settings are stored in your user folder.")),
      prose(t("Games"), t("AllPeripheral does not touch games, but it cannot guarantee what an anti-cheat will do. Some games forbid Snap Tap or macros even when the device itself runs them. Software macros simulate input: turn them off before playing.")),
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

/// Hands over a file with what `pick` takes from the settings.
async function exportSettings(name, pick) {
  try {
    const url = URL.createObjectURL(new Blob([JSON.stringify(pick(await api("export")), null, 2)], { type: "application/json" }));
    el("a", { href: url, download: name }).click();
    say(t("Exported: {}", name));
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  } catch (e) {
    say(e.message, true);
  }
}

/// One profile, in a file that Preferences can also import.
function exportProfile(profile) {
  const id = current;
  return exportSettings(`${`${state.devices[id].name} - ${profile}`.replace(/[^\p{L}\p{N} ()_-]+/gu, "_")}.json`, ({ version, app, devices: { [id]: d } }) => ({ version, app, devices: { [id]: { name: d.name, profiles: { [profile]: d.profiles[profile] } } } }));
}

/// The names come from a file: they must not pass for other lines.
const flat = (s) => String(s).replace(/[\p{C}\p{Zl}\p{Zp}]/gu, " ");
/// QMK: bootloader and erase the memory, in the current numbering and in the previous one.
const careful = (data) => (/"0000(7c00|7c03|5c00)"/i.test(JSON.stringify(data)) ? [t("Careful: it assigns to a key the function that leaves the keyboard waiting for new firmware or erases its settings.")] : []);

/// The most that the service takes at once.
const MAX_FILE = 16 << 20;
/// What the service understands of an export. The error says what is wrong with the file, or with the service.
async function readExport(file) {
  const text = await file.text().catch(() => { throw new Error(t("The file could not be read.")); });
  let raw;
  try {
    raw = JSON.parse(text);
  } catch {
    throw new Error(t("The file is not valid JSON."));
  }
  if (typeof raw?.version !== "number") throw new Error(t("The file is not an AllPeripheral export."));
  if (raw.version > 1) throw new Error(t("The file is from a newer version of AllPeripheral."));
  const { size } = new Blob([JSON.stringify(raw)]);
  if (size > MAX_FILE) throw new Error(t("That file is too big."));
  // The others take no time.
  if (size > MAX_FILE / 16) say(t("Reading the file…"));
  const data = await api("read", raw);
  if (size > MAX_FILE / 16) say("");
  // The service leaves out the ones it does not understand.
  data.lost = ["shortcuts", "scenes"].some((k) => (raw[k]?.length ?? 0) > (data[k]?.length ?? 0));
  return data;
}

/// Takes the profiles for this device out of any export. They are kept, not applied.
async function importProfiles(e) {
  const file = e.target.files[0], id = current, d = state.devices[id];
  e.target.value = "";
  if (!file) return;
  let version, devices, lost_keys;
  try {
    ({ version, devices, lost_keys } = await readExport(file));
  } catch (e) {
    return say(e.message, true);
  }
  const all = Object.entries(devices).filter(([, d]) => Object.keys(d?.profiles ?? {}).length);
  // The same mouse is another device on another port of its receiver.
  const { profiles } = (all.find(([other]) => other === id) ?? all.find(([other, o]) => o.name === d.name && other.slice(0, 4) === id.slice(0, 4)))?.[1] ?? {};
  if (!profiles) return say(all.length ? t("Those profiles are for another device: {}.", all.map(([id, d]) => flat(d.name || id)).join(", ")) : t("The file has no profiles."), true);
  const lines = Object.entries(profiles).map(([n, p]) => `${flat(n)}: ${Object.keys(p ?? {}).map((id) => t(d.settings.find((s) => s.id === id)?.label ?? flat(id))).join(", ")}`);
  const text = [t("They are saved with the profiles of this device. Nothing changes until you use one."), ...(Object.keys(profiles).some((n) => Object.hasOwn(d.profiles, n)) ? [t("Those with the same name are replaced.")] : []), t("Only import files from people you trust: they can change what your keys do."), ...(lost_keys ? [t("Some keys of a stream controller are not imported, because this version does not understand them.")] : [])];
  if (await ask(t("Import these profiles?"), text.join(" "), t("Import"), [...openings(Object.entries(profiles).map(([n, p]) => [n, p, d.settings.find((s) => s.type === "deck")?.keys])), ...careful(profiles), ...lines].join("\n"))) send("import", { version, devices: { [id]: { name: d.name, profiles } } }, t("Imported"));
}

async function importSettings(e) {
  const file = e.target.files[0];
  e.target.value = "";
  if (!file) return;
  try {
    const { lost, lost_keys, ...data } = await readExport(file);
    const lines = Object.entries(data.devices).flatMap(([id, d]) => {
      const profiles = Object.keys(d.profiles ?? {}).map(flat);
      const here = state.devices[id];
      const name = here?.name ?? flat(`${d.name} [${id}]`);
      const ids = new Set([d.settings, ...Object.values(d.others ?? {})].flatMap((s) => Object.keys(s ?? {})));
      const names = [...ids].map((id) => t(here?.settings.find((s) => s.id === id)?.label ?? flat(id)));
      const curves = Object.keys(d.curves ?? {}).map(flat);
      return [...(names.length ? [`${name}: ${names.join(", ")}`] : []), ...(curves.length ? [`${name}, ${t("Curves")}: ${curves.join(", ")}`] : []), ...(profiles.length ? [`${name}, ${t("Profiles")}: ${profiles.join(", ")}`] : [])];
    });
    const add = (heading, names) => names.length && lines.push(`${heading}: ${names.map(flat).join(", ")}`);
    // A name and, if there are any, those of its profiles.
    const model = (name, profiles) => `${name}${Object.keys(profiles ?? {}).length ? ` (${Object.keys(profiles).join(", ")})` : ""}`;
    /// What stays out, and why.
    const out = [];
    const macros = data.soft?.macros ?? [];
    if (state.soft?.macros.length) out.push(...(macros.length ? [t("Software macros: not imported, because you already have some.")] : []));
    else add(`${t("Software macros")} (${t("Off")})`, macros.map((m) => m.name));
    const mine = (s) => state.scenes.some((o) => o.name === s.name);
    const scenes = data.scenes ?? [];
    add(t("Scenes"), scenes.filter((s) => !mine(s)).map((s) => s.name));
    if (scenes.some(mine)) out.push(t("Scenes: those with a name you already have are not imported."));
    const shortcuts = data.shortcuts ?? [];
    if (state.shortcuts.length) out.push(...(shortcuts.length ? [t("Shortcuts: not imported, because you already have some.")] : []));
    else add(t("Shortcuts"), shortcuts.map((s) => comboName(s.keys)));
    const { profiles: pads = {}, named = {} } = data.controllers ?? {};
    add(t("Controllers"), [...new Set([...Object.keys(pads), ...Object.keys(named)])].map((id) => model(partData.controllers?.controllers.find((c) => c.id === id)?.name ?? id, named[id])));
    const tunes = Object.values(data.sound?.tunes ?? {}), cameras = Object.values(data.cameras?.cameras ?? {});
    add(t("Equalizer"), tunes.map((d) => d.name));
    add(`${t("Sound")}, ${t("Profiles")}`, Object.keys(data.sound?.profiles ?? {}));
    add(t("Cameras"), cameras.map((c) => model(c.name, c.profiles)));
    add(t("Order of the cards"), Object.keys(data.layout ?? {}).map((id) => (id === HOME ? t("Overview") : PARTS[id] ? t(PARTS[id].label) : state.devices[id]?.name ?? (data.devices[id]?.name || id))));
    if (lost) out.push(t("Some shortcuts or scenes are not imported, because this version does not understand them."));
    if (lost_keys) out.push(t("Some keys of a stream controller are not imported, because this version does not understand them."));
    if (!lines.length) return say(out.join(" ") || t("The file has no settings."), true);
    lines.unshift(...careful(data.devices));
    // What a key would open comes first: it is the one thing here that starts other programs.
    if (!state.shortcuts.length) lines.unshift(...shortcuts.filter((s) => s.action?.do === "open").map((s) => t("Careful: {} opens {}", flat(comboName(s.keys)), flat(s.action.target))));
    lines.unshift(...openings(Object.entries(data.devices).flatMap(([id, d]) => {
      const here = state.devices[id];
      return [d.settings, ...Object.values(d.others ?? {}), ...Object.values(d.profiles ?? {})].map((settings) => [here?.name ?? flat(d.name || id), settings, here?.settings.find((s) => s.type === "deck")?.keys]);
    })));
    const changed = Object.keys(data.devices).filter((id) => [data.devices[id].settings, ...Object.values(data.devices[id].others ?? {})].some((s) => Object.keys(s ?? {}).length));
    const text = [
      ...(changed.length || tunes.length || cameras.length ? [t("They replace the saved ones and are applied to the connected devices.")] : []),
      t("Only import files from people you trust: they can change what your keys do and store macros that type for you."),
      ...(changed.every((id) => state.devices[id]) ? [] : [t("Those of devices that are not connected are applied when you connect them, even if their model is untested.")]),
    ].join(" ");
    if (!(await ask(t("Import these settings?"), text, t("Import"), [...lines, ...out].join("\n")))) return;
    for (const id of changed) if (!(await trusted(id))) return;
    send("import", data, t("Imported"));
  } catch (e) {
    say(e.message, true);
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

const local = (s, device = current) => ({ ...s, device, label: t(s.label), help: s.help && t(s.help) });
const clearPicks = () => { for (const o of [picks, drafts]) for (const k in o) delete o[k]; applied.clear(); };

function render(force = false) {
  const json = JSON.stringify([state, current, lang]);
  if (!state || (!force && json === shown)) return;
  shown = json;
  boards.clear();
  wear(state.ui.look);
  const all = Object.entries(state.devices);
  const mine = Object.keys(PARTS).filter(has);
  const extra = [HOME, ...(has("shortcuts") ? ["shortcuts"] : []), ...(state.soft && has("soft") ? ["soft"] : []), ...mine, "preferences"];
  if (state.devices[current]) seen = { id: current, name: state.devices[current].name };
  else if (!extra.includes(current) && seen?.id !== current) current = HOME;
  // The keys of a board show values that change: they are known by their number.
  const mark = (e) => (e?.dataset.key ? `${e.closest("[role=group]")?.ariaLabel} ${e.dataset.key}` : e?.ariaLabel ?? (e?.closest("label") ?? e)?.textContent);
  const stops = () => [...document.querySelectorAll(":is(header, main) :is(a[href], button, input, select, textarea, summary):not(:disabled, [type=file])")];
  const at = stops().indexOf(document.activeElement);
  const focus = mark(document.activeElement);
  const nth = stops().slice(0, Math.max(at, 0)).filter((e) => mark(e) === focus).length;
  const problem = () => $("main").querySelector("p.notice.bad, .notice.bad p")?.textContent;
  const before = problem();
  const page = (id, picture, name, ...detail) => {
    const b = button(icon(picture), () => go(id), id === current ? { "aria-current": "page" } : {});
    if (!state.devices[id]) b.classList.add("short");
    b.append(el("span", { title: name }, name, ...detail));
    return b;
  };
  $("devices").replaceChildren(page(HOME, "home", t("Overview")), ...all.map(([id, d]) => {
    const left = charge(d);
    const b = page(id, ({ controller: "controllers", accessory: "lights" })[d.category] ?? d.category, d.name, el("small", {}, t({ keyboard: "Keyboard", mouse: "Mouse", headset: "Headset", controller: "Controller", deck: "Stream controller", accessory: "Accessory" }[d.category])));
    if (left !== null) b.append(el("small", { className: left <= (state.ui.battery || 15) ? "low" : "", title: t("Battery") }, `${left}%`));
    return b;
  }), ...(has("shortcuts") ? [page("shortcuts", "shortcuts", t("Shortcuts and scenes"))] : []), ...(state.soft && has("soft") ? [page("soft", "macros", t("Software macros"), el("small", {}, state.soft.on ? t("On") : t("Off")))] : []), ...mine.map((id) => page(id, PARTS[id].icon, t(PARTS[id].label))), page("preferences", "settings", t("Preferences")));
  $("devices").lastChild.classList.add("last");
  // On a narrow screen the list folds into a button with the name of the page.
  const [drawn, name] = $("devices").querySelector("[aria-current]")?.children ?? [];
  const where = name?.title ?? seen?.name ?? "";
  $("menu").replaceChildren(...(drawn ? [drawn.cloneNode(true)] : []), el("span", {}, where));
  $("menu").ariaLabel = `${t("Menu")}: ${where}`;
  // Before the new cards ask to be watched.
  watcher.disconnect();
  const parts = current === "shortcuts" ? control() : current === "soft" ? software() : current === "preferences" ? preferences() : current === HOME ? home() : PARTS[current] ? showPart(current) : state.devices[current] ? device(state.devices[current])
    : [title(seen.name), trouble(OFFLINE)];
  // Under the title, like the rest of them.
  const above = (e) => parts.splice(1, 0, e);
  const notice = (text) => above(el("p", { className: "notice" }, text));
  if (state.update?.version) above(el("p", { className: "notice" }, t("AllPeripheral {} is available", state.update.version), ". ", el("a", { href: state.update.url, target: "_blank", rel: "noreferrer" }, t("See what is new and download it"))));
  if (state.aside) {
    const { now, file } = state.aside;
    notice(now === "rest" ? t("Some of your settings could not be read. The others are in use, and the file as it was is in {}.", file) : now === "copy" ? t("Your settings could not be read. They were set aside in {} and the last copy is in use.", file) : t("Your settings could not be read. They were set aside in {} and the program started without them.", file));
  }
  for (const k in drafts) if (!boards.has(k)) delete drafts[k];
  const scrolled = [...document.querySelectorAll(".keys")].map((e) => e.scrollLeft);
  // The ones that do not remember it themselves.
  const folds = () => [...$("main").querySelectorAll("details")].filter((e) => !e.ontoggle);
  const unfolded = opened === current ? folds().filter((e) => e.open).map((e) => e.firstChild.textContent) : [];
  // Only when arriving, not each time something changes.
  $("main").classList.toggle("enter", opened !== current);
  const down = scrollY;
  $("main").replaceChildren(...parts);
  for (const e of folds()) if (unfolded.includes(e.firstChild.textContent)) e.open = true;
  PARTS[current]?.drawn?.();
  pack();
  document.querySelectorAll(".keys").forEach((e, i) => (e.scrollLeft = scrolled[i] ?? 0));
  // Until the cards had their place, the page was too short to stay where it was.
  if (opened === current && scrollY !== down) scrollTo({ top: down, behavior: "instant" });
  // Redrawing gives the focus back to the same control.
  if (at >= 0) {
    const all = stops();
    (all.filter((e) => mark(e) === focus)[nth] ?? all[Math.min(at, all.length - 1)])?.focus({ preventScroll: true });
  }
  if (problem() && problem() !== before) say(problem(), true);
  if (opened !== current) {
    // It may have been opened from somewhere else, and the list be long.
    $("devices").querySelector("[aria-current]")?.scrollIntoView({ block: "nearest" });
    PARTS[opened]?.stop?.();
    openPart(opened = current);
  }
}

/// The service did not answer the last time.
let lost = false;
async function poll() {
  if (stopped || document.hidden || dirty() || testing || !quiet() || document.querySelector("dialog[open]")) return;
  const at = sent;
  try {
    const s = await api("state");
    if (lost) say("");
    lost = false;
    if (dirty() || !quiet() || at !== sent) return;
    state = s;
    await setLang(state.ui.lang);
    render();
  } catch (error) {
    // Said once, and it stays until there is an answer.
    if ($("status").textContent !== error.message) say(error.message, true);
    clearTimeout(timer);
    lost = true;
    if (!state && !$("main").firstChild) $("main").append(title("AllPeripheral"), el("p", { className: "notice bad" }, error.message));
  }
}

$("search").onclick = search;
$("menu").onclick = () => ($("menu").ariaExpanded = String($("menu").ariaExpanded !== "true"));
// Coming back to the tab reads the device again; meanwhile only the service is asked.
document.addEventListener("visibilitychange", () => !document.hidden && !stopped && api("refresh", {}).then(poll, () => {}));
addEventListener("pointerdown", () => (held = true), true);
for (const over of ["pointerup", "pointercancel", "blur"]) addEventListener(over, (e) => { if (e.type !== "blur" || e.target === window) held = false; }, true);
setInterval(poll, 3000);
// Only some browsers tell the layout.
Promise.all([setLang(null), navigator.keyboard?.getLayoutMap?.().then((m) => { if (/\p{Script=Latin}/u.test(m.get("KeyA"))) layout = m; }, () => {})]).then(poll);
