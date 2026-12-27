// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Pads of keys with a screen: what each key does, which is the same as a shortcut, and what it shows.
"use strict";

/// Most of them only have a number.
const called = (label) => (/^\d+$/.test(label) ? t("Key {}", label) : t(label));

/// The keys as they are on the device, each one with what it shows.
function deck(s) {
  const face = (k) => {
    const v = s.value?.[k.id] ?? {}, screen = s.screens.includes(k.id);
    const text = v.text || s.names[k.id] || (v.do ? describe(v.do) : "");
    const b = button("", () => editKey(s, k), { ariaLabel: [...new Set([called(k.label), text || t("Nothing"), ...(v.do ? [describe(v.do)] : [])])].join(": ") });
    b.dataset.key = k.id;
    b.title = v.do ? `${called(k.label)}: ${describe(v.do)}` : called(k.label);
    if (k.form === "dial") b.append(el("i", { "aria-hidden": "true" }, markOf(k)));
    b.append(el("span", {}, text || (k.form === "dial" || screen ? "" : t(k.label))));
    if (screen || s.lights.includes(k.id)) {
      const color = /^#[\da-f]{6}$/i.test(v.color) ? v.color : "#000000";
      b.classList.add("lit");
      b.style.background = color;
      b.style.color = luma(color) > 0.179 ? "#000" : "#fff";
    }
    return b;
  };
  const places = Map.groupBy(s.keys, (k) => `${k.row} ${k.x}`);
  const board = el("div", { className: "deck", role: "group", ariaLabel: s.label }, ...[...places.values()].map((some) => {
    const [k] = some;
    const place = some.length > 1 ? el("div", { className: "dial", role: "group", ariaLabel: t(nameOf(k)) }, ...some.map(face)) : face(k);
    // In halves: the pedals are not all the same width.
    place.style.gridArea = `${k.row + 1} / ${2 * k.x + 1} / auto / span ${2 * k.w}`;
    return place;
  }));
  board.style.setProperty("--cols", Math.max(...s.keys.map((k) => k.x + k.w)));
  return el("div", { className: "block" },
    hint(t("Choose a key to say what it does. Each profile of this device keeps all its keys: with one that changes the profile you have several pages.")),
    el("div", { className: "deck-board" }, board),
    hint(`${t("Close the program of its maker, or each key would do two things.")} ${s.screens.length ? t("When AllPeripheral closes, the device goes back to its own screen.") : ""}`),
    // The other systems do say it.
    ...(state.system === "linux" ? [hint(t("If the system does not say whether it is locked, the keys only change the page, the brightness, the lights and the audio output."))] : []));
}

function editKey(s, k) {
  const v = s.value?.[k.id] ?? {}, screen = s.screens.includes(k.id);
  const text = el("input", { type: "text", maxLength: 60, value: v.text ?? "", ariaLabel: t("Text on the key") });
  const color = el("input", { type: "color", value: v.color || "#000000", ariaLabel: t("Color") });
  // The button that opened it is drawn again.
  const back = () => document.querySelector(`.deck [data-key="${k.id}"]`)?.focus();
  editShortcut(undefined, undefined, undefined, back, {
    heading: called(k.label),
    action: v.do,
    fields: [
      ...(screen ? [el("label", { className: "field" }, t("Text on the key"), text), hint(t("Empty, it shows the name of what it does."))] : []),
      ...(screen || s.lights.includes(k.id) ? [line(t("Color"), color)] : []),
    ],
    save: (action) => set(s, { [k.id]: { do: action, ...(screen && { text: text.value.trim() }), ...((screen || s.lights.includes(k.id)) && { color: color.value === "#000000" ? "" : color.value }) } }),
  });
}

/// What the keys of a file would open. Each entry: name of the device, its settings and, if it is here, its keys.
function openings(entries) {
  const all = entries.flatMap(([name, settings, keys]) => Object.entries(settings?.deck_keys ?? {}).filter(([, v]) => v?.do?.do === "open").map(([id, v]) => {
    const label = keys?.find((k) => String(k.id) === id)?.label;
    return t("Careful: {} opens {}", flat(`${name}, ${called(label ?? id)}`), flat(v.do.target));
  }));
  return [...new Set(all)];
}
