// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// All the devices with lights on one page: one look for all of them or for some, and the quick settings of each one.
"use strict";

/// Where the saved looks are kept: `layout` holds any page, and each look is the name of a card.
const SAVED_LIGHTS = "light looks";
/// Names that some brands give to the effects of `lights`. The same ones as `same_light` in the service.
const ALIKE = {
  static: ["solid", "fixed", "steady", "on"], breathing: ["breath", "breathe", "pulse"],
  spectrum: ["cycle", "color_cycle", "neon", "rainbow"], wave: ["rainbow_wave", "color_wave", "rainbow_horizontal"],
};
/// The ones that can be asked of several devices at once.
const EFFECTS = { off: "Off", static: "Static", breathing: "Breathing", spectrum: "Spectrum", wave: "Wave" };
const PALETTES = [
  [() => t("Sunset"), ["#ff3c00", "#ff9a00", "#ff2d78"]], [() => t("Ocean"), ["#0050ff", "#00c8ff", "#00ffb0"]], [() => t("Forest"), ["#00a030", "#8cff00", "#ffc800"]],
  [() => t("Neon"), ["#ff00c8", "#00ffe1", "#7a00ff"]], [() => t("Ice"), ["#ffffff", "#9fdcff", "#3c8cff"]], [() => t("Fire"), ["#ff0000", "#ff5a00", "#ffb400"]],
];
/// Devices left out of the changes made to several at once.
const spared = new Set();
let palette = null;

const isLevel = (s) => s.type === "range" && /(^|_)brightness$|^bright_(?!screen|battery)|^light_level$|^backlight_level$/.test(s.id);
const isLight = (s) => s.type === "effect" || isLevel(s);
const lit = () => Object.entries(state.devices).filter(([id, d]) => visible(id, d).some(isLight));
const marked = () => lit().filter(([id]) => !spared.has(id));
const levelOf = (s) => Math.round(((s.value - s.min) / (s.max - s.min)) * 100);
/// The brightness they share, if they do.
function shared(devices) {
  const all = new Set(devices.flatMap(([id, d]) => visible(id, d).filter(isLevel).map((s) => (s.value === null ? null : levelOf(s)))));
  return all.size === 1 ? [...all][0] : null;
}

/// Sends `orders(settings, device)`, pairs of setting and value, to each device, and names the ones that did not take them.
async function relight(devices, orders) {
  const failed = [];
  for (const [id, d] of devices) {
    if (!(await trusted(id))) continue;
    busy++;
    sent++;
    try {
      const list = orders(visible(id, d));
      if (!list.length) failed.push(d.name);
      const lock = d.settings.find((s) => s.id === "light_control" && s.value === false);
      for (const [setting, value] of [...(lock && list.length ? [[lock.id, true]] : []), ...list]) state = await api("set", { device: id, setting, value });
    } catch {
      failed.push(d.name);
    } finally {
      busy--;
    }
  }
  if (failed.length) {
    state = await api("state").catch(() => state);
    say(t("Could not be applied to: {}", failed.join(", ")), true);
  } else if (devices.length) say(t("Applied and saved"));
  refreshed();
}

const levels = (list, level) => list.filter(isLevel).map((s) => [s.id, s.min + Math.round((((s.max - s.min) * level) / 100) / s.step) * s.step]);

/// Each light takes the next one of `colors`. `level`, in percent, leaves the brightness alone if null.
async function shine(devices, effect, colors, level = null) {
  let next = 0;
  await relight(devices, (list) => {
    const orders = list.filter((s) => s.type === "effect").flatMap((s) => {
      const o = s.options.find((o) => o.value === effect) ?? s.options.find((o) => ALIKE[effect]?.includes(o.value));
      if (!o) return [];
      const v = { effect: o.value };
      if (o.colors) v.colors = Array.from({ length: o.exact ? o.colors : 1 }, () => colors[next++ % colors.length]);
      if (o.speed) v.speed = s.value?.speed ?? 2;
      if (o.direction) v.direction = s.value?.direction ?? 1;
      return [[s.id, v]];
    });
    // What has no way to turn off goes dark.
    if (effect === "off" && !orders.length) return levels(list, 0);
    return level === null || (effect !== "off" && !orders.length) ? orders : [...orders, ...levels(list, level)];
  });
}

const looks = () => (state.layout[SAVED_LIGHTS] ?? []).flatMap((c) => { try { const [name, effect, colors, level] = JSON.parse(c.id); return [{ name, effect, colors, level }]; } catch { return []; } });
const saveLooks = (list, done) => send("layout", { page: SAVED_LIGHTS, cards: list.length ? list.map((l) => ({ id: JSON.stringify([l.name, l.effect, l.colors, l.level]), width: 1 })) : null }, done);

const chips = (colors) => el("span", { className: "chips", "aria-hidden": "true" }, ...colors.map((c) => { const e = el("i", {}); e.style.background = c; return e; }));

/// Saves it, and the scenes that had the one with that name take it too.
async function keepLook(look) {
  const done = await saveLooks([...looks().filter((l) => l.name !== look.name), look], t("Saved"));
  if (done && state.scenes.some((s) => s.lights?.name === look.name)) await send("scenes", { list: state.scenes.map((s) => (s.lights?.name === look.name ? { ...s, lights: look } : s)) });
  return done;
}

function saveLook() {
  const name = el("input", { type: "text", maxLength: 40, required: true });
  editing(t("Save these lights"), [el("label", { className: "field" }, t("Name"), name)], () => {
    const look = { name: name.value.trim(), effect: light.effect, colors: palette ?? [light.color], level: shared(marked()) };
    return look.name ? keepLook(look) : false;
  });
}

function together(all) {
  const some = marked();
  const none = !some.length;
  const go = async (effect) => {
    light.effect = effect;
    return palette || !some.every(([, d]) => hasEffect(d)) ? shine(some, effect, palette ?? [light.color]) : sameLight(some, effect);
  };
  const colored = () => (["static", "breathing"].includes(light.effect) ? light.effect : "static");
  const color = el("input", { type: "color", value: light.color, ariaLabel: t("Color"), disabled: none });
  color.onchange = () => { light.color = color.value; palette = null; go(colored()); };
  const level = slider(t("Brightness"), { min: 0, max: 100, step: 1, unit: "%" }, shared(some), (v) => relight(some.filter(([id, d]) => visible(id, d).some(isLevel)), (list) => levels(list, v)));
  level.firstChild.disabled = !some.some(([id, d]) => visible(id, d).some(isLevel));
  return card("together", t("All the lights"), 2,
    el("div", { className: "tiles small" }, ...Object.entries(EFFECTS).map(([value, label]) => button(t(label), () => go(value), { ariaPressed: String(light.effect === value), disabled: none })), el("label", { className: "fields" }, color, t("Color"))),
    line(t("Brightness"), level),
    el("div", { className: "fields", role: "group", ariaLabel: t("Change together") }, el("span", {}, t("Change together")), ...all.map(([id, d]) => el("label", {}, el("input", { type: "checkbox", checked: !spared.has(id), onchange: (e) => { spared[e.target.checked ? "delete" : "add"](id); render(true); } }), d.name))),
    line(t("Turn them off while the screen is locked"), toggle(t("Turn them off while the screen is locked"), state.ui.dark, (dark) => send("ui", Object.assign(state.ui, { dark })))),
    ...nightRows());
}

function palettes() {
  const none = !marked().length;
  const tile = (name, colors, act, pressed, detail = []) => { const b = button("", act, { className: "tile", disabled: none, ...(pressed !== undefined && { ariaPressed: String(pressed) }) }); b.append(el("span", {}, name), chips(colors), ...detail); return b; };
  const mine = looks();
  const drop = async (l) => { if (await ask(t("Delete these lights?"), t('"{}" will be deleted.', l.name), t("Delete"))) saveLooks(mine.filter((o) => o.name !== l.name), t("Deleted")); };
  return [
    card("palettes", t("Palettes"), 1,
      el("div", { className: "tiles small" }, ...PALETTES.map(([name, colors]) => tile(name(), colors, () => { palette = colors; light.effect = "static"; shine(marked(), "static", colors); }, palette === colors))),
      hint(t("Each device takes one of the colors."))),
    card("looks", t("Saved lights"), 1,
      ...(mine.length ? mine.map((l) => el("div", { className: "row" },
        tile(l.name, ["static", "breathing"].includes(l.effect) ? l.colors : [], () => { light.effect = l.effect; light.color = l.colors[0]; palette = l.colors.length > 1 ? l.colors : null; shine(marked(), l.effect, l.colors, l.level); }, undefined, [el("small", {}, [t(EFFECTS[l.effect] ?? l.effect), ...(l.level === null ? [] : [`${num(l.level)} %`])].join(", "))]),
        button(t("Delete"), () => drop(l), { ariaLabel: t("Delete {}", l.name) }))) : [hint(t("Keep here the effect, the colors and the brightness chosen for all of them."))]),
      el("div", { className: "actions" }, button(t("Save these lights"), saveLook, { disabled: none }))),
  ];
}

/// The lights of one device. Its keys are painted on its page.
function ofDevice([id, d]) {
  const rows = visible(id, d).filter((s) => isLight(s) || s.id === "light_control").map((s) => {
    if (s.type !== "effect") return controls[s.type](local({ ...s, help: "" }, id));
    const now = s.value?.effect;
    if (s.value?.keys) drawings[id] = s.value.keys;
    const painted = s.options.some((o) => o.keys);
    // Without `keys`, the value would not be that of this device.
    const e = controls.effect(local({ ...s, help: "", options: s.options.filter((o) => !o.keys), value: s.value && { ...s.value, keys: undefined } }, id));
    if (painted) e.lastChild.append(button(t("Paint keys"), () => { sessionStorage[`mode ${id}`] = s.id; go(id, "drawing"); }, { ariaPressed: String(!!s.options.find((o) => o.value === now)?.keys) }));
    return e;
  });
  return card(id, d.name, 1, ...rows, el("div", { className: "actions" }, button(t("All its settings"), () => go(id), { ariaLabel: `${t("All its settings")}: ${d.name}` })));
}

PARTS.lights = {
  // Everything it needs is in `state`.
  own: true, label: "Lights", icon: "lights",
  view() {
    const all = lit();
    if (!all.length) return [title(t("Lights")), hint(t("No connected device has lights that can be changed."))];
    return [
      title(t("Lights"), el("div", { className: "fields" }, button(t("Turn all off"), () => { light.effect = "off"; shine(all, "off", []); }), ...arrange("lights"))),
      ...asleep(),
      ...grid("lights", [together(all), ...palettes(), ...all.map(ofDevice)])];
  },
};
