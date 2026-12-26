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
  /// Like the real thing: a managed mouse does not show its memory, and macros can be assigned.
  const seen = (d) => {
    const managed = d.settings.some((s) => s.id === "managed" && s.value);
    const macros = d.settings.find((s) => s.type === "macros")?.value ?? [];
    const actions = macros.map((m) => ({ group: "Macros", label: m.name, value: `macro${m.id}` }));
    return { ...d, settings: d.settings.filter((s) => !managed || (s.id !== "profile" && !s.id.startsWith("memory_"))).map((s) => (s.type === "key_map" ? { ...s, actions: [...s.actions, ...actions] } : s)) };
  };

  const actions = {
    state: () => {},
    refresh: () => {},
    quit: () => {},
    ui: (b) => void (state.ui = b),
    autostart: (b) => void (state.autostart = b.on),
    soft: (b) => void Object.assign(state.soft, b),
    set(b) {
      const all = state.devices[b.device].settings;
      const s = all.find((s) => s.id === b.setting);
      if (["dpi", "lod", "rate"].includes(s.id) && all.some((s) => s.id === "managed" && !s.value)) return fail(422, 'turn on "Managed by AllPeripheral" first');
      if (s.type === "macros" && b.value.some((m) => !m.name.trim() || !m.events.length)) return fail(422, "a macro must have 1 to 2000 steps");
      s.value = ["key_map", "key_travel"].includes(s.type) ? merge(s.value, b.value) : b.value;
    },
    reset(b) {
      state.devices[b.device] = structuredClone(first.devices[b.device]);
    },
    profile(b) {
      const d = state.devices[b.device];
      const mine = (saved[b.device] ??= {});
      if (b.action === "save") mine[b.name] = structuredClone(values(d));
      if (b.action === "delete") delete mine[b.name];
      if (b.action === "load") for (const s of d.settings) if (s.id in mine[b.name]) s.value = structuredClone(mine[b.name][s.id]);
    },
    import(b) {
      for (const [id, d] of Object.entries(b.devices)) {
        for (const s of state.devices[id]?.settings ?? []) if (s.id in (d.settings ?? {})) s.value = d.settings[s.id];
      }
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
    const name = String(url).match(/^\/api\/(\w+)$/)?.[1];
    if (!name) return real(url, options);
    first ??= await loaded;
    state ??= structuredClone(first);
    const body = options.body ? JSON.parse(options.body) : {};
    let out = { status: 200 };
    if (name === "report") out.body = { text: t("Not available in the demo") };
    else if (name === "export") out.body = { version: 1, devices: Object.fromEntries(Object.entries(state.devices).map(([id, d]) => [id, { name: d.name, settings: values(d) }])) };
    else {
      out = actions[name]?.(body) ?? out;
      for (const [id, d] of Object.entries(state.devices)) d.profiles = Object.fromEntries(Object.entries(saved[id] ?? {}).map(([n, v]) => [n, same(v, values(d))]));
      out.body ??= { ...state, devices: Object.fromEntries(Object.entries(state.devices).map(([id, d]) => [id, seen(d)])) };
    }
    return new Response(JSON.stringify(out.body), { status: out.status, headers: { "Content-Type": "application/json" } });
  };
}
