// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Themes: colors, transparency, size, corners and motion.
"use strict";

const BASE = { style: "glass", dark: null, accent: null, back: null, clear: 35, size: 100, round: 14, motion: true };
/// Ready-made themes. The size and the motion are of whoever looks, not of the theme.
const LOOKS = {
  Glass: {},
  Relief: { style: "relief", clear: 0, round: 16 },
  Plain: { style: "plain", clear: 0, round: 10 },
  Midnight: { dark: true, accent: "#8ab0ff", back: "#0d1222", clear: 45, round: 18 },
  Forest: { dark: true, accent: "#63d69a", back: "#0c1813", clear: 40, round: 14 },
  Ember: { style: "relief", dark: true, accent: "#ff7a33", back: "#1d1411", clear: 0, round: 12 },
  Terminal: { style: "plain", dark: true, accent: "#5be36d", back: "#080b08", clear: 0, round: 0 },
  Sky: { style: "relief", dark: false, accent: "#0a5fc4", back: "#dfe8f2", clear: 0, round: 18 },
  Orchid: { dark: false, accent: "#9a1f86", back: "#f0dcec", clear: 45, round: 22 },
  Paper: { style: "plain", dark: false, accent: "#8a4210", back: "#efe8d9", clear: 0, round: 4 },
};
const ready = (name) => ({ ...BASE, ...LOOKS[name] });

const channels = (c) => [1, 3, 5].map((i) => parseInt(c.slice(i, i + 2), 16));
const blend = (a, b, much) => { const [x, y] = [a, b].map(channels); return `#${x.map((v, i) => Math.round(v * (1 - much) + y[i] * much).toString(16).padStart(2, "0")).join("")}`; };
/// Relative luminance.
const luma = (c) => { const [r, g, b] = channels(c).map((v) => (v <= 10 ? v / 3294.6 : ((v / 255 + 0.055) / 1.055) ** 2.4)); return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
const contrast = (a, b) => (Math.max(luma(a), luma(b)) + 0.05) / (Math.min(luma(a), luma(b)) + 0.05);
/// The color, as close as it can be while it can be read on that one.
function legible(c, on, ratio = 4.5) {
  const end = luma(on) < 0.18 ? "#ffffff" : "#000000";
  for (let i = 0; i <= 20; i++) { const n = blend(c, end, i / 20); if (contrast(n, on) >= ratio) return n; }
  return end;
}
/// A background in the middle leaves no text that can be read on it: it goes to the side it is closer to.
function tamed(c) {
  const night = luma(c) < 0.18;
  for (let i = 0; i <= 40; i++) { const n = blend(c, night ? "#000000" : "#ffffff", i / 40); if (night ? luma(n) <= 0.05 : luma(n) >= 0.5) return n; }
}

const system = matchMedia("(prefers-color-scheme: dark)");
const isNight = (look) => (look.back ? luma(look.back) < 0.18 : look.dark ?? (state?.ui.theme ? state.ui.theme === "dark" : system.matches));

/// The colors of a theme. The same as `Look::sized` in `src/tray/look.rs`.
function colorsOf(look) {
  const night = isNight(look);
  let [bg, panel, raised, line, edge, text, soft, accent, bad] = night
    ? ["#161719", "#1f2124", "#2a2c30", "#34373c", "#74777d", "#edebe5", "#a5a49d", "#ff7a33", "#ff8fa6"]
    : ["#eceae4", "#f8f7f3", "#fffefb", "#d3cfc4", "#87837a", "#1b1c1e", "#5c5a53", "#b83c00", "#a3123a"];
  if (look.back) {
    bg = tamed(look.back);
    const up = (n) => blend(bg, "#ffffff", n);
    [panel, raised, line, edge] = night ? [up(0.05), up(0.1), up(0.16), up(0.45)] : [up(0.6), up(0.9), blend(bg, "#000000", 0.12), blend(bg, "#000000", 0.45)];
  }
  if (look.accent) accent = look.accent;
  // What is written can be over any of the surfaces: the worst one decides.
  const worst = night ? raised : bg;
  const tint = blend(panel, accent, night ? 0.16 : 0.14);
  accent = legible(accent, night ? raised : blend(bg, accent, 0.14));
  return { night, bg, panel, raised, line, edge, text, soft: legible(soft, worst), accent, tint, bad: legible(bad, worst), "on-accent": contrast("#ffffff", accent) >= 4.5 ? "#ffffff" : "#17181a" };
}

/// Puts a theme on the page.
function wear(look) {
  const root = document.documentElement, { night, ...colors } = colorsOf(look);
  root.style.colorScheme = night ? "dark" : "light";
  for (const [k, v] of Object.entries(colors)) root.style.setProperty(`--${k}`, v);
  root.style.setProperty("--solid", `${100 - look.clear}%`);
  root.style.setProperty("--r", `${look.round}px`);
  root.style.fontSize = `${look.size}%`;
  root.dataset.style = look.style;
  root.dataset.motion = look.motion ? "on" : "off";
}
system.addEventListener("change", () => state && wear(state.ui.look));

/// A small picture of a theme, with its own colors.
function sample(look) {
  const c = colorsOf(look), radius = `${Math.min(look.round, 18) / 2}px`;
  const e = (className, style, ...children) => { const n = el("span", { className }, ...children); Object.assign(n.style, style); return n; };
  const card = (...children) => e("mini", { background: look.style === "glass" ? `color-mix(in srgb, ${c.panel} ${100 - look.clear}%, transparent)` : c.panel, borderColor: c.line, borderRadius: radius }, ...children);
  const bar = (color, width) => e("bit", { background: color, width });
  return e(`sample ${look.style}`, { background: look.style === "glass" ? `radial-gradient(circle at 85% 0%, ${blend(c.bg, c.accent, 0.45)}, ${c.bg} 70%)` : c.bg, borderRadius: radius }, card(bar(c.text, "70%"), bar(c.soft, "45%")), card(bar(c.accent, "60%"), bar(c.soft, "80%")));
}

/// The part of the preferences about the appearance. `ui` saves a change.
function appearance(ui) {
  const now = state.ui.look;
  const change = (part) => ui({ look: { ...state.ui.look, ...part } });
  const live = (part) => wear({ ...state.ui.look, ...part });
  const theme = (label, look, ...more) => {
    const full = { ...look, size: now.size, motion: now.motion };
    const b = button("", () => ui({ look: full }), { className: "option theme", ariaPressed: same(sorted(full), sorted(now)) });
    b.append(sample(full), el("span", {}, label));
    return more.length ? el("div", { className: "own" }, b, ...more) : b;
  };
  const sorted = (o) => Object.entries(o).sort();
  const color = (label, key, normal) => {
    const p = el("input", { type: "color", value: now[key] ?? normal, ariaLabel: label });
    p.oninput = () => live({ [key]: p.value });
    p.onchange = () => change({ [key]: p.value });
    return line(label, el("div", { className: "fields" }, ...(now[key] ? [button(t("Default"), () => change({ [key]: null }), { ariaLabel: `${label}: ${t("Default")}` })] : []), p));
  };
  const range = (label, key, min, max, step, unit) => line(label, slider(label, { min, max, step, unit }, now[key], (v) => change({ [key]: v }), (v) => live({ [key]: v })));
  const colors = colorsOf(now);
  const name = el("input", { type: "text", maxLength: 60, placeholder: t("Theme name"), ariaLabel: t("Theme name") });
  const keep = button(t("Save theme"), async () => {
    const n = name.value.trim();
    if (!n) return say(t("Type a name."), true);
    if (Object.hasOwn(state.ui.looks, n) && !(await ask(t("Replace the theme?"), t('There is already a theme called "{}".', n), t("Replace")))) return;
    name.value = "";
    ui({ looks: { ...state.ui.looks, [n]: state.ui.look } });
  });
  name.onkeydown = (e) => { if (e.key === "Enter" && !e.isComposing) keep.click(); };
  const own = Object.entries(state.ui.looks).map(([n, look]) => theme(n, look, button(t("Delete"), async () => {
    if (await ask(t("Delete the theme?"), t('"{}" will be deleted.', n), t("Delete"))) ui({ looks: Object.fromEntries(Object.entries(state.ui.looks).filter(([o]) => o !== n)) });
  }, { ariaLabel: t("Delete {}", n) })));
  return [
    el("div", { className: "block" }, el("h3", {}, t("Appearance")), hint(t("It also changes the panel of the icon.")), el("div", { className: "options themes" }, ...Object.keys(LOOKS).map((n) => theme(t(n), ready(n))), ...own)),
    el("div", { className: "block" },
      line(t("Style"), choice(t("Style"), [["glass", "Glass"], ["relief", "Relief"], ["plain", "Plain"]].map(([value, label]) => ({ value, label: t(label) })), now.style, (style) => change({ style }))),
      line(t("Light or dark"), choice(t("Light or dark"), [[null, "System"], ["light", "Light theme"], ["dark", "Dark theme"]].map(([value, label]) => ({ value, label: t(label) })), now.back || now.dark !== null ? (colors.night ? "dark" : "light") : state.ui.theme, (theme) => ui({ theme, look: { ...now, dark: null, back: null } }))),
      color(t("Color"), "accent", colors.accent),
      color(t("Background"), "back", colors.bg),
      ...(now.style === "glass" ? [range(t("Transparency"), "clear", 0, 80, 5, "%")] : []),
      range(t("Size"), "size", 80, 140, 5, "%"),
      range(t("Corners"), "round", 0, 28, 1, "px"),
      line(t("Animations"), toggle(t("Animations"), now.motion, (motion) => change({ motion })))),
    line(t("Save these settings as a theme"), el("div", { className: "fields" }, name, keep)),
  ];
}

/// What each section does, for who decides whether to have it.
const SECTIONS = {
  shortcuts: ["Shortcuts and scenes", "shortcuts", "Keys that work in any program, and changes made at once."],
  soft: ["Software macros", "macros", "Macros run by the program, for any button."],
  sound: ["Sound", "sound", "Volume, equalizer and microphone of any device."],
  mics: ["Microphones", "mic", "Settings, voice and volume of each microphone."],
  lights: ["Lights", "lights", "All the lights at once."],
  controllers: ["Controllers", "controllers", "Tests and settings for gamepads."],
  cameras: ["Cameras", "cameras", "Picture and controls of webcams."],
  firmware: ["Updates", "firmware", "Firmware version of each device."],
};

function sectionSwitches(ui) {
  const flip = (id, on) => ui({ off: on ? state.ui.off.filter((o) => o !== id) : [...state.ui.off, id] });
  const list = Object.entries(SECTIONS).filter(([id]) => id !== "soft" || state.soft);
  return [
    el("div", { className: "block" }, el("h3", {}, t("Sections")), hint(t("What you turn off disappears from the menu and stops working, but keeps its settings."))),
    ...list.map(([id, [label, picture, help]]) => el("div", { className: "row" }, el("div", { className: "fields what" }, icon(picture), el("div", { className: "name" }, el("span", {}, t(label)), el("small", {}, t(help)))), toggle(t(label), has(id), (on) => flip(id, on)))),
  ];
}
