// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Stands in for the service: same answers as the API, kept in this tab. Nothing is sent anywhere.
"use strict";
{
  const real = window.fetch;
  const loaded = real("state.json").then((r) => r.json());
  let state;
  let first;
  const fail = (status, error) => ({ status, body: { error } });
  const merge = (old, next) => Object.fromEntries(Object.entries(old).map(([k, v]) => [k, { ...v, ...next[k] }]));
  const values = (d) => Object.fromEntries(d.settings.filter((s) => s.type !== "info" && !s.id.startsWith("memory_")).map((s) => [s.id, s.value]));
  const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
  const saved = {};
  const past = {};
  /// Like the real thing: a managed mouse does not show its memory, and macros can be assigned.
  const seen = (d) => {
    const managed = d.settings.some((s) => s.id === "managed" && s.value);
    const macros = d.settings.find((s) => s.type === "macros")?.value ?? [];
    const actions = macros.map((m) => ({ group: "Macros", label: m.name, value: `macro${m.id}` }));
    return { ...d, settings: d.settings.filter((s) => !managed || (s.id !== "profile" && !s.id.startsWith("memory_"))).map((s) => (s.type === "key_map" ? { ...s, actions: [...s.actions, ...actions] } : s)) };
  };

  /// Changes what the page shows, as the service would.
  function perform(a) {
    if (a.do === "macro" || a.do === "open") return;
    if (a.do === "set") {
      const s = state.devices[a.device.id]?.settings.find((s) => s.id === a.setting.id);
      const all = a.how.next;
      if (s) s.value = all ? all[(all.indexOf(s.value) + 1) % all.length] : Math.min(s.max, Math.max(s.min, s.value + a.how.add));
    }
    if (a.do === "lights") state.asleep = !state.asleep;
    if (a.do === "mute") state.audio.muted = !state.audio.muted;
    if (a.do === "scene") {
      const scene = state.scenes.find((s) => s.name === a.name);
      for (const [id, to] of Object.entries(scene?.profiles ?? {})) if (state.devices[id]) change(id, to);
      for (const s of scene?.audio ?? []) sound(s.input, s.role, s.device.id);
      if (scene?.lights) paint(scene.lights);
      for (const [id, name] of Object.entries(scene?.controllers ?? {})) part("controllers", { do: "use", id, name });
      if (scene?.sound) part("sound", { do: "use", name: scene.sound });
    }
    if (a.do === "profile") change(a.device.id, a.to);
    if (a.do === "audio") {
      const all = state.audio[a.input ? "inputs" : "outputs"].filter((d) => a.devices.some((o) => o.id === d.id));
      const at = all.findIndex((d) => d[a.role === "calls" ? "calls" : "sound"]);
      const next = a.step === "next" ? (at + 1) % all.length : (at < 0 ? all.length : at + all.length) - 1;
      if (all.length) sound(a.input, a.role, all[next % all.length].id);
    }
  }
  function paint({ effect, colors, level }) {
    state.asleep = false;
    let next = 0;
    for (const d of Object.values(state.devices)) for (const s of d.settings) {
      const o = s.type === "effect" && s.options.find((o) => o.value === effect);
      if (o) s.value = { effect, ...(o.colors && { colors: Array.from({ length: o.exact ? o.colors : 1 }, () => colors[next++ % colors.length] ?? "#ffffff") }), ...(o.speed && { speed: 2 }), ...(o.direction && { direction: 1 }) };
      if (level !== null && /brightness$/.test(s.id) && s.type === "range") s.value = Math.round(s.min + ((s.max - s.min) * level) / 100);
    }
  }
  function sound(input, role, id) {
    for (const d of state.audio[input ? "inputs" : "outputs"]) {
      if (role !== "calls") d.sound = d.id === id;
      if (role !== "sound") d.calls = d.id === id;
    }
  }
  function change(id, to) {
    const all = Object.keys(saved[id] ?? {});
    const slot = state.devices[id].settings.find((s) => s.id === "profile");
    const turn = (list, now) => list[(list.indexOf(now) + (to.step === "next" ? 1 : list.length - 1)) % list.length];
    if (to.onboard !== undefined) slot.value = to.onboard;
    else if (to.saved || all.length) actions.profile({ device: id, action: "load", name: to.saved ?? turn(all, all.find((n) => same(saved[id][n], values(state.devices[id])))) });
    else if (slot) slot.value = turn(slot.options.map((o) => o.value), slot.value);
  }

  /// Sections with an address of their own. Each one takes the orders of its page.
  const kept = {};
  /// Saves, uses or deletes a profile with a name. `now` gives or takes what it keeps.
  function named(page, b, now) {
    const all = (kept[page] ??= {});
    if (b.do === "keep") all[b.name] = structuredClone(now());
    if (b.do === "use" && all[b.name]) now(structuredClone(all[b.name]));
    if (b.do === "drop") delete all[b.name];
    return Object.entries(all).map(([name, v]) => ({ name, on: same(v, now()) }));
  }
  const orders = {
    sound(p, b) {
      const every = [...p.devices.outputs, ...p.devices.inputs];
      if (["keep", "use", "drop"].includes(b.do)) return void (p.profiles = named("sound", b, (v) => (v ? every.forEach((d, i) => Object.assign(d, v[i])) : every.map(({ volume, balance, tune }) => ({ volume, balance, tune })))));
      const all = p.devices[b.input ? "inputs" : "outputs"];
      const d = all.find((d) => d.id === b.id);
      if (b.do === "equalizer") p.equalizer.on = p.equalizer.applied = b.on;
      if (b.do === "volume" || b.do === "balance") d[b.do] = b.value;
      if (b.do === "mute") d.muted = b.on;
      if (b.do === "boost") d.boost.now = b.value;
      if (b.do === "agc") d.agc = b.on;
      if (b.do === "gain") [d.level.now, d.volume] = [b.value, Math.round((100 * (b.value - d.level.min)) / (d.level.max - d.level.min))];
      if (b.do === "tune") d.tune = b.tune;
      if (b.do === "forget") d.tune = { ...d.tune, on: false, bands: [], graphic: [], preamp: 0, low_cut: 0, denoise: false, voice: "none" };
      if (b.do === "import") return fail(422, t("Not available in the demo"));
      if (b.do === "choose") {
        sound(b.input, b.role, b.id);
        for (const o of all) Object.assign(o, { ...(b.role !== "calls" && { sound: o === d }), ...(b.role !== "sound" && { calls: o === d }) });
      }
    },
    controllers(p, b) {
      const c = p.controllers.find((c) => c.id === b.id);
      if (b.do === "save") c.profile = b.profile;
      if (["keep", "use", "drop", "save"].includes(b.do)) c.saved = named(c.id, b, (v) => (v ? (c.profile = v) : c.profile));
      if (b.do === "turn") return fail(422, t("Not available in the demo"));
    },
    cameras(p, b) {
      const c = p.cameras.find((c) => c.key === b.camera);
      const kept = (saved[b.camera] ??= {});
      const now = () => Object.fromEntries(c.controls.map((s) => [s.id, [s.value, s.auto]]));
      const put = (all) => c.controls.forEach((s) => ([s.value, s.auto] = all[s.id] ?? [s.value, s.auto]));
      const s = c?.controls.find((s) => s.id === b.id);
      if (b.do === "set") Object.assign(s, b.value === null ? { auto: true } : { value: b.value, ...(s.auto !== null && { auto: false }) });
      if (b.do === "apply") c.apply = b.on;
      if (b.do === "reset") c.controls.forEach((s) => Object.assign(s, s.auto !== null ? { auto: true } : s.default !== null && { value: s.default }));
      if (b.do === "save") kept[b.name] = now();
      if (b.do === "load" && kept[b.name]) put(kept[b.name]);
      if (b.do === "delete") c.profiles = c.profiles.filter((n) => n !== b.name);
      if (b.do === "save") c.profiles = [...new Set([...c.profiles, b.name])].sort();
    },
    firmware: () => {},
  };
  // The keys of the shortcuts, if the browser gets them.
  let paused = false, hold = false, count = 0;
  const last = [];
  addEventListener("keydown", (e) => {
    const key = !paused && !e.repeat && [...state?.keys ?? [], ...state?.media ?? []].find((k) => k.code === e.code)?.key;
    const mods = e.ctrlKey + 2 * e.shiftKey + 4 * e.altKey + 8 * e.metaKey;
    const all = key ? state.shortcuts.filter((s) => s.keys.key === key && s.keys.mods === mods && !s.busy) : [];
    if (!all.length) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    count++;
    last.unshift({ mods, key });
    last.length = Math.min(last.length, 32);
    if (!hold) all.forEach((s) => perform(s.action));
  }, true);

  /// The page of the microphones is another view of the sound.
  const part = (page, body, id = page === "mics" ? "sound" : page) => orders[id](state.parts[id], body) ?? { status: 200, body: state.parts[id] };

  const actions = {
    state: () => {},
    refresh: () => {},
    retry: () => {},
    layout: (b) => void (b.cards ? (state.layout[b.page] = b.cards) : delete state.layout[b.page]),
    audio(b) {
      if (b.id) sound(b.input, b.role, b.id);
      if (b.volume !== undefined) state.audio[b.input ? "gain" : "volume"] = b.volume;
      if (b.muted !== undefined) state.audio[b.input ? "muted" : "silent"] = b.muted;
    },
    lights(b) {
      if (b.effect !== "off") state.asleep = false;
      state.left = [];
      for (const d of b.devices.map((id) => state.devices[id])) {
        const s = d?.settings.find((s) => s.type === "effect");
        if (!s) continue;
        const o = s.options.find((o) => o.value === b.effect);
        if (o) s.value = { effect: o.value, ...(o.colors && { colors: [b.color] }), ...(o.speed && { speed: 2 }), ...(o.direction && { direction: 1 }) };
        else state.left.push(d.name);
      }
    },
    save(b) {
      if (b.give_up) return;
      const d = state.devices[b.device];
      const mine = d.settings.filter((s) => past[b.device]?.some((p) => p.id === s.id));
      state.saved = { device: b.device, saved: mine.length, memory: mine.filter((s) => s.id.startsWith("memory_")).length, unseen: [], waiting: [] };
    },
    undo(b) {
      const d = state.devices[b.device];
      const last = past[b.device]?.pop();
      if (!last) return fail(422, "there is nothing to undo");
      d.settings.find((s) => s.id === last.id).value = last.before;
    },
    quit: () => {},
    pause: (b) => void (paused = b.on),
    heard(b) {
      hold = b.hold;
      return { status: 200, body: { count, last } };
    },
    ui: (b) => void (state.ui = b),
    shortcuts: (b) => void (state.shortcuts = b.list.map((s) => ({ ...s, busy: false }))),
    scenes: (b) => (b.list.some((s, i) => b.list.findIndex((o) => o.name === s.name) !== i) ? fail(422, "there is already a scene with that name") : void (state.scenes = b.list)),
    curve(b) {
      const mine = (state.devices[b.device].curves ??= {});
      if (b.gains) mine[b.name] = b.gains;
      else delete mine[b.name];
    },
    act: (a) => (a.do === "open" ? fail(422, t("Not available in the demo")) : perform(a)),
    autostart: (b) => void (state.autostart = b.on),
    soft: (b) => void Object.assign(state.soft, b),
    set(b) {
      const all = state.devices[b.device].settings;
      const s = all.find((s) => s.id === b.setting);
      if (["dpi", "lod", "rate"].includes(s.id) && all.some((s) => s.id === "managed" && !s.value)) return fail(422, 'turn on "Managed by AllPeripheral" first');
      if (s.type === "macros" && b.value.some((m) => !m.name.trim() || !m.events.length)) return fail(422, "a macro must have 1 to 2000 steps");
      (past[b.device] ??= []).push({ id: s.id, what: s.label, at: Math.floor(Date.now() / 1000), before: structuredClone(s.value) });
      if (s.type === "effect" ? b.value.effect !== "off" : /(^|_)brightness$/.test(s.id) && b.value) state.asleep = false;
      const down = all.find((o) => o.id !== s.id && o.id.replace("_y", "") === s.id);
      if (down && down.value === s.value) down.value = b.value;
      if (s.type === "deck") for (const id in b.value) delete s.names[id];
      s.value = ["key_map", "key_travel", "deck"].includes(s.type) ? merge(s.value, b.value) : b.value;
    },
    reset(b) {
      delete past[b.device];
      state.devices[b.device] = structuredClone(first.devices[b.device]);
    },
    profile(b) {
      const d = state.devices[b.device];
      const mine = (saved[b.device] ??= {});
      if (b.action === "save") mine[b.name] = structuredClone(values(d));
      if (b.action === "delete") delete mine[b.name];
      if (b.action === "load") for (const s of d.settings) if (s.id in mine[b.name]) s.value = structuredClone(mine[b.name][s.id]);
    },
    read: (b) => ({ status: 200, body: { devices: {}, ...b } }),
    import(b) {
      for (const [id, d] of Object.entries(b.devices)) {
        for (const s of state.devices[id]?.settings ?? []) if (s.id in (d.settings ?? {})) s.value = d.settings[s.id];
        Object.assign((saved[id] ??= {}), d.profiles);
      }
      state.scenes.push(...(b.scenes ?? []).filter((s) => state.scenes.every((o) => o.name !== s.name)));
      if (!state.shortcuts.length) actions.shortcuts({ list: b.shortcuts ?? [] });
    },
    definition: () => fail(422, "Not available in the demo"),
  };

  addEventListener("DOMContentLoaded", () => {
    const note = document.createElement("p");
    note.className = "demo";
    const text = document.createElement("span");
    const get = document.createElement("a");
    get.href = "https://github.com/IvelianK/AllPeripheral";
    text.textContent = "Demo with example devices: changes stay in this tab.";
    get.textContent = "Get AllPeripheral";
    // The interface translates whatever carries this mark.
    text.dataset.t = get.dataset.t = "";
    note.append(text, " ", get);
    document.querySelector("header h1").after(note);
  });

  window.fetch = async (url, options = {}) => {
    const name = String(url).match(/^\/api\/(\w+(?:\/\w+)?)$/)?.[1];
    if (!name) return real(url, options);
    first ??= await loaded;
    state ??= structuredClone(first);
    const body = options.body ? JSON.parse(options.body) : {};
    let out = { status: 200 };
    if (name === "report") out.body = { text: t("Not available in the demo") };
    else if (name.startsWith("part/")) out = part(name.slice(5), body);
    else if (name === "export") out.body = { version: 1, devices: Object.fromEntries(Object.entries(state.devices).map(([id, d]) => [id, { name: d.name, settings: values(d), profiles: saved[id] ?? {} }])) };
    else {
      out = actions[name]?.(body) ?? out;
      for (const [id, d] of Object.entries(state.devices)) Object.assign(d, { steps: (past[id] ?? []).map(({ what, at }) => ({ what, at })).reverse() }).profiles = Object.fromEntries(Object.entries(saved[id] ?? {}).map(([n, v]) => [n, same(v, values(d))]));
      out.body ??= { ...state, devices: Object.fromEntries(Object.entries(state.devices).map(([id, d]) => [id, seen(d)])) };
    }
    return new Response(JSON.stringify(out.body), { status: out.status, headers: { "Content-Type": "application/json" } });
  };
}
