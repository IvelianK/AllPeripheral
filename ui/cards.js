// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Pages made of cards that can be moved, resized and hidden: the overview and the one of each device. And the search.
"use strict";

/// The page being rearranged, if any.
let arranging = null;
/// Hidden cards shown for a while because someone looked for them.
const revealed = new Set();
const HOME = "home";

/// A card: `width` in columns, from 1 to 4. An empty one is not shown.
const card = (id, name, width, ...body) => ({ id, name, width, body });

/// The cards in the order their owner wants. New ones go after the one they usually follow.
function ordered(page, cards) {
  const saved = state.layout[page] ?? [];
  const order = saved.flatMap((s) => { const c = cards.find((c) => c.id === s.id); return c ? [Object.assign(c, { width: s.width, hidden: !!s.hidden, at: s.at })] : []; });
  cards.forEach((c, i) => {
    if (order.includes(c)) return;
    const before = cards.slice(0, i).findLast((p) => order.includes(p));
    order.splice(before ? order.indexOf(before) + 1 : 0, 0, c);
  });
  return order;
}

async function saveCards(page, cards) {
  // Those that are not here now, such as the ones of a device that is off, keep what they had.
  const away = (state.layout[page] ?? []).filter((s) => !cards.some((c) => c.id === s.id));
  const was = new Map([...document.querySelectorAll(".arranging > .card")].map((e) => [e.dataset.card, e.getBoundingClientRect()]));
  const done = await send("layout", { page, cards: [...cards, ...away].map(({ id, width, hidden, at }) => ({ id, width, ...(hidden && { hidden }), ...(at && { at }) })) });
  // They are other elements now.
  for (const e of document.querySelectorAll(".arranging > .card")) if (was.has(e.dataset.card)) glide(e, was.get(e.dataset.card));
  return done;
}

function grid(page, cards) {
  const all = ordered(page, cards);
  const edit = arranging === page;
  const box = el("div", { className: `cards${edit ? " arranging" : ""}` });
  /// Keeps the places of `plan`, for pages as wide as this one.
  const keep = (plan) => {
    const shown = plan.map(({ e, at }) => { const c = all.find((c) => c.id === e.dataset.card); c.at = { ...c.at, [inARow(box)]: at }; return c; });
    return saveCards(page, [...shown, ...all.filter((c) => !shown.includes(c))]);
  };
  for (const c of all) {
    if (c.hidden && !revealed.has(`${page} ${c.id}`)) continue;
    const tool = (glyph, label, act, disabled = false) => button(glyph, act, { ariaLabel: `${label}: ${c.name}`, title: label, disabled });
    const move = (glyph, label, x, y) => tool(glyph, label, () => { const plan = nudge(box, e, x, y); if (plan) keep(plan); });
    const sheet = el("div", { className: "sheet" },
      el("div", { className: "top" }, ...(edit ? [el("span", { className: "handle", title: t("Drag to move"), "aria-hidden": "true" }, "⠿")] : []), el("h3", {}, c.name),
        ...(edit ? [el("div", { className: "tools" },
          move("←", t("Move left"), -1, 0), move("→", t("Move right"), 1, 0), move("↑", t("Move up"), 0, -1), move("↓", t("Move down"), 0, 1),
          tool("−", t("Narrower"), () => { c.width--; saveCards(page, all); }, c.width <= 1), tool("+", t("Wider"), () => { c.width++; saveCards(page, all); }, c.width >= 4),
          tool("×", t("Hide"), () => { revealed.delete(`${page} ${c.id}`); c.hidden = true; saveCards(page, all); }))] : [])),
      el("div", { className: "body", inert: edit }, ...c.body));
    const e = el("section", { className: "card", ariaLabel: c.name }, sheet);
    e.dataset.card = c.id;
    e.dataset.w = c.width;
    e.at = c.at;
    if (edit) drag(sheet, e, box, keep);
    watcher.observe(sheet);
    box.append(e);
  }
  const hidden = all.filter((c) => c.hidden);
  if (!edit) return [box];
  return [
    el("div", { className: "notice arrange" },
      el("p", {}, t("Drag a card anywhere. Leave a space above it to set it apart. Its buttons also move it, resize it and hide it.")),
      el("div", { className: "fields" }, ...(hidden.length ? [el("span", {}, t("Hidden:")), ...hidden.map((c) => button(`+ ${c.name}`, () => { c.hidden = false; saveCards(page, all); }, { ariaLabel: t("Show {}", c.name) }))] : []),
        button(t("Usual layout"), () => send("layout", { page, cards: null }, t("Usual layout restored")), { disabled: !state.layout[page] }),
        primary(t("Done"), () => { arranging = null; render(true); }))),
    box];
}

const arrange = (page) => (arranging === page ? [] : [button(t("Arrange"), () => { arranging = page; render(true); }, { title: t("Move, resize and hide the cards") })]);

/// The page is a grid of rows of `ROW` pixels. Spaces between cards are of whole steps, so that they line up.
const ROW = 8;
const STEP = 6;
/// How many steps a card can be left below everything else.
const SPARE = 4;
const inARow = (box) => +getComputedStyle(box).getPropertyValue("--in-a-row");

/// Where each card goes: never over another, whatever their heights are now. One with a place keeps its column and the space above it;
/// the rest take the highest hole or, if somebody arranged the page and those spaces are on purpose, the shortest column.
function place(plan, columns) {
  const put = [];
  const under = (x, w) => Math.max(0, ...put.filter((p) => x < p.x + p.w && x + w > p.x).map((p) => p.y + p.h));
  const loose = plan.every((c) => !c.at);
  for (const c of plan) {
    const w = Math.min(c.w, columns);
    const free = Array.from({ length: columns - w + 1 }, (_, x) => x);
    let x, y;
    if (c.at) {
      x = Math.min(c.at[0], columns - w);
      y = under(x, w) + c.at[1] * STEP;
    } else if (loose) {
      const fits = (x, y) => put.every((p) => x >= p.x + p.w || x + w <= p.x || y >= p.y + p.h || y + c.h <= p.y);
      for (y of [0, ...put.map((p) => p.y + p.h)].sort((a, b) => a - b)) if ((x = free.find((x) => fits(x, y))) !== undefined) break;
    } else {
      x = free.reduce((best, x) => (under(x, w) < under(best, w) ? x : best));
      y = under(x, w);
    }
    put.push({ ...c, x, y, w });
  }
  return put;
}

const tall = (e) => Math.ceil((e.firstChild.offsetHeight + 2 * ROW) / ROW);
const planOf = (box) => [...box.querySelectorAll(":scope > .card")].map((e) => ({ e, w: +e.dataset.w, h: tall(e), at: e.at?.[inARow(box)] }));

/// Puts every card in its place. `box.plan` is the one being tried while a card is dragged.
function pack() {
  for (const box of document.querySelectorAll(".cards")) {
    const plan = box.plan ? box.plan.map((c) => ({ ...c, h: tall(c.e) })) : planOf(box);
    for (const c of place(plan, inARow(box))) {
      const area = `${c.y + 1} / ${c.x + 1} / span ${c.h} / span ${c.w}`;
      if (c.e.style.gridArea !== area) c.e.style.gridArea = area;
      if (c.e === box.held) box.ghost.style.gridArea = area;
    }
  }
}
const watcher = new ResizeObserver(() => pack());

const still = () => document.documentElement.dataset.motion === "off" || matchMedia("(prefers-reduced-motion: reduce)").matches;
/// From where it was to where it is.
function glide(e, was) {
  e.gliding?.cancel();
  const now = e.getBoundingClientRect();
  const [x, y] = [was.left - now.left, was.top - now.top];
  if (still() || (Math.abs(x) < 1 && Math.abs(y) < 1)) return;
  e.gliding = e.animate([{ transform: `translate(${x}px, ${y}px)` }, { transform: "none" }], { duration: 220, easing: "cubic-bezier(.2, .8, .2, 1)" });
}

/// The page as it is, with every card fixed in its place, and what comes of leaving `e` with its corner in a column and a row.
function trial(box, e) {
  const columns = inARow(box);
  const now = place(planOf(box), columns).sort((a, b) => a.y - b.y || a.x - b.x).map((c) => ({ ...c, at: [c.x, c.at?.[1] ?? 0] }));
  const me = now.find((c) => c.e === e);
  const rest = now.filter((c) => c !== me);
  const seen = place(rest, columns);
  const end = Math.max(0, ...seen.map((c) => c.y + c.h));
  const put = (column, row) => {
    const x = Math.max(0, Math.min(columns - me.w, column));
    const beside = (c) => x < c.x + c.w && x + me.w > c.x;
    // It goes before the first one of its columns that has its middle further down.
    const next = seen.findIndex((c) => beside(c) && c.y + c.h / 2 > row);
    const at = next < 0 ? rest.length : next;
    const top = Math.max(0, ...seen.slice(0, at).filter(beside).map((c) => c.y + c.h));
    const steps = (row - top) / STEP;
    const space = steps < 0.7 ? 0 : Math.min(Math.max(1, Math.round(steps)), Math.max(SPARE, Math.ceil((end - top) / STEP)), 255);
    return rest.toSpliced(at, 0, { ...me, at: [x, space] });
  };
  return { me, now, seen, beside: (c) => me.x < c.x + c.w && me.x + me.w > c.x, put };
}
const sameplan = (a, b) => a.every((c, i) => c.e === b[i].e && same(c.at, b[i].at));

/// One column or one step to a side, or nothing if it cannot go further.
function nudge(box, e, x, y) {
  const { me, now, seen, beside, put } = trial(box, e);
  // Up against another card, it goes over it.
  const above = y < 0 && !me.at[1] && seen.filter((c) => beside(c) && c.y + c.h <= me.y).at(-1);
  const plan = put(me.x + x, above ? above.y : me.y + y * STEP);
  return sameplan(plan, now) ? null : plan;
}

function drag(sheet, e, box, keep) {
  sheet.onpointerdown = (down) => {
    // With a finger, the rest of the card moves the page.
    if (down.button || box.held || down.target.closest("button") || (down.pointerType === "touch" && !down.target.closest(".top"))) return;
    down.preventDefault();
    let at = down;
    let frame = 0;
    let test = null;
    const corner = e.getBoundingClientRect();
    const off = new AbortController();
    const on = (type, f, to = window) => to.addEventListener(type, f, { signal: off.signal });
    const mine = (f) => (p) => p.pointerId === down.pointerId && f(p);
    /// Puts the cards as `plan` says, and the ones that move get there little by little.
    const show = (plan) => {
      const was = new Map([...box.children].filter((c) => c !== e && c !== box.ghost).map((c) => [c, c.getBoundingClientRect()]));
      box.plan = plan;
      pack();
      for (const [c, r] of was) glide(c, r);
    };
    const follow = () => {
      frame = requestAnimationFrame(follow);
      // Near the edges, the page goes along.
      const edge = 70;
      const push = at.clientY < edge ? at.clientY - edge : at.clientY > innerHeight - edge ? at.clientY - innerHeight + edge : 0;
      if (push) document.scrollingElement.scrollBy({ top: Math.max(-edge, Math.min(edge, push)) / 4, behavior: "instant" });
      const page = box.getBoundingClientRect();
      const [left, top] = [at.clientX - down.clientX + corner.left, at.clientY - down.clientY + corner.top];
      const gap = parseFloat(getComputedStyle(box).columnGap);
      const plan = test.put(Math.round((left - page.left) / ((page.width + gap) / inARow(box))), (top - page.top) / ROW);
      if (!sameplan(plan, box.plan)) show(plan);
      const ghost = box.ghost.getBoundingClientRect();
      e.style.transform = `translate(${left - ghost.left}px, ${top - ghost.top}px)`;
    };
    const lift = () => {
      test = trial(box, e);
      box.held = e;
      box.plan = test.now;
      box.ghost = el("div", { className: "slot" });
      box.append(box.ghost);
      box.classList.add("dragging");
      e.gliding?.cancel();
      e.classList.add("moving");
      pack();
      follow();
    };
    const end = async (leave) => {
      off.abort();
      if (!test) return;
      cancelAnimationFrame(frame);
      const plan = box.plan;
      const changed = !leave && !sameplan(plan, test.now);
      if (leave) show(test.now);
      const was = e.getBoundingClientRect();
      e.style.transform = "";
      e.classList.replace("moving", "landing");
      glide(e, was);
      box.ghost.remove();
      box.classList.remove("dragging");
      // Until it lands nothing is drawn again.
      busy++;
      await e.gliding?.finished.catch(() => {});
      busy--;
      e.classList.remove("landing");
      box.held = box.ghost = null;
      if (changed) await keep(plan);
      box.plan = null;
      refreshed();
    };
    on("pointermove", mine((p) => {
      at = p;
      if (!test && Math.hypot(p.clientX - down.clientX, p.clientY - down.clientY) > 4) lift();
    }));
    on("pointerup", mine(() => end(false)));
    on("pointercancel", mine(() => end(true)));
    on("blur", (b) => b.target === window && end(true));
    on("keydown", (k) => { if (k.key === "Escape") { k.preventDefault(); end(true); } });
  };
}

const charge = (d) => { const n = d.settings.find((s) => s.id === "battery")?.value?.match(/^(\d+)\s?%/)?.[1]; return n === undefined ? null : +n; };
/// How much battery is left, drawn.
function battery(d) {
  const n = charge(d);
  if (n === null) return [];
  const text = t(d.settings.find((s) => s.id === "battery").value);
  const fill = el("span", {});
  fill.style.width = `${n}%`;
  return [el("div", { className: n <= (state.ui.battery || 15) ? "battery low" : "battery", title: t("Battery") }, el("i", { "aria-hidden": "true" }, fill), el("span", {}, text))];
}

const ONBOARD = /^Onboard profile (\d+)$/;
const slotOf = (s) => s.group.match(ONBOARD)?.[1];
/// The onboard profile on view: the one in use, unless its owner chose another since.
function slotShown(id, d) {
  const slots = [...new Set(d.settings.map(slotOf).filter(Boolean))];
  const active = String(d.settings.find((s) => s.id === "profile")?.value ?? "");
  const [picked, when] = (sessionStorage[`slot ${id}`] ?? "").split("@");
  return { slots, active, shown: when === active && slots.includes(picked) ? picked : slots.includes(active) ? active : slots[0] };
}
/// What makes sense now: one onboard profile, and not the switch that keeps the mouse out of its own memory.
function visible(id, d) {
  const { shown } = slotShown(id, d);
  const memory = d.settings.some((s) => s.id.startsWith("memory_"));
  // While the program sets the mouse, what its memory has besides the buttons is not what is in use.
  const managed = d.settings.some((s) => s.id === "managed" && s.value);
  return d.settings.filter((s) => (slotOf(s) ?? shown) === shown && !(s.id === "managed" && memory) && !(managed && slotOf(s) && s.type !== "key_map"));
}

/// What is changed most, for the overview.
const QUICK = [/^(dpi|memory_\d_dpi_1|stage_1|dpi_1)$/, /^brightness/, /sidetone/, /^(anc|noise|ambient)/, /volume/, /rate$/, /^snap_tap$/, /^vibration/, /./];
const quick = (id, d) => visible(id, d).filter((s) => ["toggle", "range", "choice"].includes(s.type) && !["profile", "managed"].includes(s.id))
  .sort((a, b) => QUICK.findIndex((q) => q.test(a.id)) - QUICK.findIndex((q) => q.test(b.id))).slice(0, 2);

const act = (action) => send("act", action, t("Done"));

/// The profile in use of a device, to change it.
function profilePick(id, d) {
  const all = targets(d);
  if (!all.length) return [];
  const saved = Object.entries(d.profiles).find(([, now]) => now)?.[0];
  const now = saved ? { saved } : { onboard: d.settings.find((s) => s.id === "profile")?.value };
  const known = all.find((o) => same(o.to, now));
  // "Profile 1" to "Profile 5" fit side by side with only the number.
  const short = all.every((o) => o.to.onboard !== undefined && /\d+$/.test(o.label));
  return [line(t("Profile"), choice(t("{}: profile", d.name), all.map((o) => ({ value: JSON.stringify(o.to), label: short ? o.label.match(/\d+$/)[0] : o.label })), known ? JSON.stringify(known.to) : null, async (v) => (await trusted(id)) ? act({ do: "profile", device: { id, name: d.name }, to: JSON.parse(v) }) : render(true), t("None")))];
}

function soundCard(a) {
  const part = (input) => {
    const all = a[input ? "inputs" : "outputs"];
    const level = input ? a.gain : a.volume;
    const off = input ? a.muted : a.silent;
    const name = input ? t("Microphone") : t("Volume");
    const pick = (role) => line(side(input, role), choice(side(input, role), all.map((d) => ({ value: d.id, label: d.name })), all.find((d) => d[role])?.id ?? null, (id) => send("audio", { input, id, role: a.calls ? role : "both" }, t("Done")), t("None")));
    return el("div", { className: "block" }, pick("sound"), ...(a.calls ? [pick("calls")] : []),
      ...(level === null && off === null ? [] : [el("div", { className: "volume" },
        ...(off === null ? [] : [el("button", { type: "button", ariaLabel: input ? t("Mute the microphone") : t("Mute the sound"), ariaPressed: String(off), title: off ? t("Muted") : t("On"), onclick: () => send("audio", { input, muted: !off }) }, icon(input ? "mic" : "speaker"))]),
        ...(level === null ? [] : [slider(name, { min: 0, max: 100, step: 1, unit: "%" }, level, (volume) => send("audio", { input, volume }))]))]));
  };
  return card("audio", t("Audio and microphone"), 1, part(false), part(true));
}

function sceneCard() {
  const go = (label, detail, action) => { const b = button("", () => act(action), { className: "tile" }); b.append(el("span", {}, label), ...detail); return b; };
  const mine = state.shortcuts.filter((s) => s.action.do !== "scene");
  const keysOf = (action) => state.shortcuts.filter((s) => same(s.action, action)).map((s) => el("kbd", {}, comboName(s.keys)));
  return card("scenes", t("Scenes and shortcuts"), 1,
    ...(state.scenes.length ? [el("div", { className: "tiles" }, ...state.scenes.map((s) => { const a = { do: "scene", name: s.name }; return go(s.name, keysOf(a), a); }))] : []),
    ...(mine.length ? [el("div", { className: "tiles" }, ...mine.map((s) => go(describe(s.action), [el("kbd", {}, comboName(s.keys))], s.action)))] : []),
    ...(state.scenes.length || mine.length ? [] : [hint(t("A scene changes several things at once: devices, lights, controllers and sound. A shortcut does it with a key."))]),
    el("div", { className: "actions" }, button(t("New scene"), () => editScene()), button(t("New shortcut"), () => editShortcut())));
}

/// What the lights card has chosen. It is an order, not something a device can tell.
const light = { effect: "static", color: "#ff7a33" };
const hasEffect = (d) => d.settings.some((s) => s.type === "effect");
/// The same effect and color for those devices, except the untested ones that are not accepted.
async function sameLight(devices, effect) {
  const some = [];
  for (const [id] of devices) if (await trusted(id)) some.push(id);
  if (!some.length) return render(true);
  if (await send("lights", { effect, color: light.color, devices: some }, t("Applied and saved")) && state.left?.length) say(t("Could not be applied to: {}", state.left.join(", ")), true);
}

/// They are off for a while: what the page shows is what they had.
const asleep = () => (state.asleep ? [el("div", { className: "notice row" }, el("div", { className: "name" }, el("p", {}, t("The lights are off for now.")), hint(t("They come back as they were."))), button(t("Turn the lights on"), () => act({ do: "lights" })))] : []);

/// When they go off by themselves.
function offRows() {
  const night = state.ui.night;
  const save = (night) => send("ui", { ...state.ui, night });
  const clock = (n) => `${String(Math.floor(n / 60)).padStart(2, "0")}:${String(n % 60).padStart(2, "0")}`;
  const time = (i, label) => {
    const c = el("input", { type: "time", value: clock(night[i]), required: true, ariaLabel: label });
    c.onchange = () => {
      const [h, m] = c.value.split(":").map(Number);
      const next = night.with(i, h * 60 + m);
      if (c.value && next[0] !== next[1]) return save(next);
      c.value = clock(night[i]);
      say(t("Choose two different times."), true);
    };
    return c;
  };
  const idle = state.ui.idle, rest = t("Turn them off when the computer is not used");
  return [
    line(t("Turn them off while the screen is locked"), toggle(t("Turn them off while the screen is locked"), state.ui.dark, (dark) => send("ui", Object.assign(state.ui, { dark })))),
    ...(state.system === "windows" ? [row({ label: rest, help: t("Playing with a controller does not count as using it.") }, choice(rest, [...new Set([0, 5, 10, 15, 30, 60, idle])].sort((a, b) => a - b).map((value) => ({ value, label: value ? t("{} min", value) : t("Never") })), idle, (idle) => send("ui", { ...state.ui, idle })))] : []),
    line(t("Turn them off at night"), toggle(t("Turn them off at night"), !!night, (on) => save(on ? [23 * 60, 7 * 60] : null))),
    ...(night ? [line(t("Between these times"), el("div", { className: "fields" }, time(0, t("Lights off at")), time(1, t("Lights back at"))))] : []),
  ];
}

function lightCard() {
  const color = el("input", { type: "color", value: light.color, ariaLabel: t("Color") });
  color.onchange = () => { light.color = color.value; if (["static", "breathing"].includes(light.effect)) go(light.effect); };
  const go = (effect) => {
    light.effect = effect;
    return sameLight(Object.entries(state.devices).filter(([, d]) => hasEffect(d)), effect);
  };
  return card("lights", t("All the lights"), 1,
    el("div", { className: "tiles small" }, ...Object.entries(EFFECTS).map(([value, label]) => button(t(label), () => go(value), { ariaPressed: String(light.effect === value) })), el("label", { className: "fields" }, color, t("Color"))),
    hint(t("The same light on every device that has it.")),
    ...offRows());
}

const WHY = {
  unsupported: () => t("AllPeripheral does not know this model yet."),
  busy: () => t("Another program is using it. Close the one of its maker and try again."),
  permission: () => t("You have no permission to open it. On Linux, check that the udev rules are installed."),
  failed: () => `${t("It could not be opened.")} ${ADVICE()}`,
};
/// The first time, and never again once closed.
const welcome = () => (told("welcome") ? [] : [el("div", { className: "notice row" }, el("div", { className: "name" },
  el("p", {}, t("Welcome. What you change is applied at once and saved on this computer.")),
  hint(`${t("If the program of the maker of your devices is open, close it: two at once get in each other's way.")} ${t("You can close this page: AllPeripheral goes on next to the clock.")}`)), button(t("Got it"), () => remember("welcome")))]);

/// What is plugged in and cannot be set up, until its owner has seen it.
function unusableCard() {
  const all = state.unusable.filter((u) => !told(`device ${u.id}`));
  return all.length ? [card("unusable", t("Connected, but cannot be set up"), 1, ...all.map((u) => row({ label: u.name, help: WHY[u.why]() },
    el("div", { className: "fields" },
      ...(u.why === "unsupported" ? [outside(t("Ask for support"), deviceForm("Support request", u.name, u.id), `${t("Ask for support")}: ${u.name}`)] : [button(t("Try again"), () => retry(), { ariaLabel: `${t("Try again")}: ${u.name}` })]),
      button(t("Do not show again"), () => remember(`device ${u.id}`), { ariaLabel: `${t("Do not show again")}: ${u.name}` })))))] : [];
}

function home() {
  const all = Object.entries(state.devices);
  const cards = all.map(([id, d]) => card(id, d.name, 1,
    el("div", { className: "summary" }, el("button", { type: "button", className: `picture ${d.category}`, ariaLabel: t("Open {}", d.name), onclick: () => go(id) }, picture(d)),
      el("div", { className: "block" }, ...battery(d), ...(d.error ? [el("p", { className: "bad-text" }, t(d.error)), ...(d.error === OFFLINE ? [] : [hint(ADVICE())]), button(t("Try again"), () => retry(id), { ariaLabel: t("Try again with {}", d.name) })] : []), ...(d.missed?.length ? [el("p", { className: "bad-text" }, t("Not saved: {}", num(d.missed.length)))] : []), ...profilePick(id, d), button(isSimple(id) ? t("Macros, shortcuts and scenes") : t("All its settings"), () => go(id), { ariaLabel: `${isSimple(id) ? t("Macros, shortcuts and scenes") : t("All its settings")}: ${d.name}` }))),
    ...quick(id, d).map((s) => controls[s.type](local({ ...s, help: "" }, id)))));
  cards.push(...unusableCard());
  if (state.audio && has("sound")) cards.push(soundCard(state.audio));
  if (has("shortcuts")) cards.push(sceneCard());
  if (has("lights") && all.some(([, d]) => hasEffect(d))) cards.push(lightCard());
  return [
    title(t("Overview"), el("div", { className: "fields" }, ...arrange(HOME))),
    ...welcome(),
    ...asleep(),
    ...(all.length ? [] : [el("p", { className: "notice" }, `${t("No compatible devices")}. `, t("Connect a compatible keyboard, mouse or headset. It will show up here without reloading the page. On Linux, check that the udev rules are installed.")), panel(reporting())]),
    ...grid(HOME, cards)];
}

const STAGE = /^(?:Vertical DPI|DPI|Color), stage (\d+)$|^Stage (\d+)$/;
/// The stages of a mouse together, each with its color and its vertical DPI if they have one.
function stages(list) {
  const rows = Map.groupBy(list, (s) => +s.label.match(STAGE).slice(1).find(Boolean));
  const apartY = list.some((s) => /^Vertical/.test(s.label) && s.value !== list.find((o) => o.id === s.id.replace("_y", ""))?.value);
  const box = el("div", { className: `stages${apartY || sessionStorage.vertical ? " vertical" : ""}` });
  for (const [n, some] of rows) {
    const main = some.find((s) => s.type === "range" && !/^Vertical/.test(s.label));
    const parts = some.map((s) => {
      const e = controls[s.type](local(s)).lastChild;
      if (/^Vertical/.test(s.label)) { e.classList.add("y"); e.prepend(el("small", {}, t("Vertical"))); }
      return e;
    });
    // In a mouse that allows it, a stage at zero is skipped by the button that changes them.
    const on = main?.min === 0 && n > 1 ? [toggle(t("Use stage {}", n), main.value > 0, (on) => set(local(main), on ? 800 * n : 0))] : [];
    if (on.length && !main.value) parts.length = 0;
    box.append(el("div", { className: "stage" }, el("strong", {}, String(n)), ...parts, ...on));
  }
  if (list.some((s) => /^Vertical/.test(s.label)) && !apartY) {
    const label = el("label", {}, el("input", { type: "checkbox", checked: !!sessionStorage.vertical, onchange: (e) => { sessionStorage.vertical = e.target.checked ? 1 : ""; render(true); } }), t("Separate vertical DPI"));
    box.append(el("div", { className: "fields" }, label));
  }
  return box;
}

/// The changes that can be undone, the last one first.
function changes(d) {
  const back = async (n) => { for (let i = 0; i < n; i++) if (!(await send("undo", { device: current }, t("Undone")))) return; };
  const clock = new Intl.DateTimeFormat(lang, { hour: "2-digit", minute: "2-digit" });
  return d.steps.slice(0, 8).map((s, i) => line(el("span", {}, t(s.what), " ", el("small", {}, clock.format(s.at * 1000))), button(i ? t("Go back to before") : t("Undo"), () => back(i + 1), { ariaLabel: `${i ? t("Go back to before") : t("Undo")}: ${t(s.what)}` })));
}

/// The device drawn with what can be picked on it: functions, travel or colors, one at a time.
function workbench(d, list) {
  const isMouse = d.category === "mouse";
  const maps = list.filter((s) => s.type === "key_map");
  const modes = [
    ...maps.map((s) => ({ id: s.id, label: maps.length > 1 ? t(s.label) : t("Functions"), view: () => keymap(local(s)) })),
    ...(d.launch ? [{ id: "launch", label: t(d.launch.label), view: () => launcher(local(d.launch)) }] : []),
    ...list.filter((s) => s.type === "key_travel").map((s) => ({ id: s.id, label: t("Actuation"), view: () => travel(local(s)) })),
    ...list.filter((s) => s.type === "effect" && s.options.some((o) => o.keys)).map((s) => ({ id: s.id, label: t("Colors"), view: () => painter(local(s)) })),
    ...(["headset", "controller", "deck", "accessory"].includes(d.category) ? [] : [{ id: "test", label: t("Test"), view: () => tester(d, (isMouse ? undefined : d.launch?.keys) ?? list.find((s) => s.type === "key_map")?.keys ?? list.find((s) => s.keys?.length > 20 && s.type !== "macros")?.keys ?? []) }]),
  ];
  if (!modes.length) return null;
  const now = modes.find((m) => m.id === sessionStorage[`mode ${current}`]) ?? modes[0];
  const { slots, active, shown } = slotShown(current, d);
  const profile = d.settings.find((s) => s.id === "profile");
  const bar = [];
  if (modes.length > 1) bar.push(choice(t("What to change on the drawing"), modes.map((m) => ({ value: m.id, label: m.label })), now.id, async (id) => { if (await leave()) { stopTest(); sessionStorage[`mode ${current}`] = id; clearPicks(); } render(true); }));
  if (slots.length) {
    bar.push(el("div", { className: "fields" }, el("span", {}, t("Onboard profile")), choice(t("Profile to edit"), slots.map((n) => ({ value: n, label: n === active ? `${n} ✓` : n })), shown, async (n) => { if (await leave()) { sessionStorage[`slot ${current}`] = `${n}@${active}`; clearPicks(); } render(true); }),
      ...(profile && shown !== active && profile.options.some((o) => String(o.value) === shown) ? [button(t("Use it on the device"), () => set(local(profile), +shown))] : [])));
  }
  let view;
  try { view = now.view(); } catch { view = hint(t("Unknown")); }
  const managed = d.settings.find((s) => s.id === "managed");
  return card("drawing", isMouse ? t("Mouse") : ["controller", "headset"].includes(d.category) ? t("Buttons") : t("Keyboard"), 4,
    ...(managed?.value && slots.length ? [el("div", { className: "notice row" }, el("p", {}, t("This mouse is not using its own memory. Keep everything in the mouse and its buttons and stages will work on any computer.")), button(t("Keep everything in the mouse"), () => set(local(managed), false)))] : []),
    el("div", { className: "bar" }, ...bar), view);
}

const ORDER = ["Profile", "DPI stages", "Performance", "Sound", "Sticks", "Triggers", "Lighting"];
const SIDE = /^(Left|Right) ([^:]+): /;
/// The settings of the left and right of the same thing go side by side, under its name. The rest stay as they are.
function bySides(list, draw) {
  const parts = [], done = new Set();
  const of = (s) => s.label.match(SIDE) ?? [];
  for (const s of list) {
    if (done.has(s)) continue;
    const [, , what] = of(s), both = what ? ["Left", "Right"].map((side) => list.filter((o) => of(o)[1] === side && of(o)[2] === what)) : [];
    if (!both.length || both.some((l) => !l.length)) { parts.push(draw(s)); continue; }
    parts.push(el("div", { className: "sides" }, ...both.map((some) => {
      let name;
      const rows = some.map((s) => {
        done.add(s);
        const e = draw(s), label = e.querySelector(".name > span")?.firstChild, [, whose, rest] = t(s.label).match(/^(.+?)\s*[:：]\s*(.+)$/s) ?? [];
        name ??= whose;
        if (label && rest) label.data = rest[0].toLocaleUpperCase(lang) + rest.slice(1);
        return e;
      });
      return el("div", { className: "side", role: "group", ariaLabel: name }, el("h4", {}, name), ...rows);
    })));
  }
  return parts;
}

/// The cards of a device, each with the settings of a group.
function sections(d) {
  const list = visible(current, d);
  const blind = d.settings.every((s) => s.type === "info" || d.unread.includes(s.id)) && d.unread.length > 1;
  const unread = (s) => ({ ...s, unread: !blind && d.unread.includes(s.id) });
  const bench = workbench(d, list);
  const heavy = new Set(["key_map", "key_travel"]);
  const info = list.filter((s) => s.type === "info" && s.id !== "definition");
  const groups = new Map();
  const bySlot = d.settings.some(slotOf);
  for (const s of list) {
    if (heavy.has(s.type) || info.includes(s) || (s.id === "profile" && bySlot)) continue;
    const group = STAGE.test(s.label) || s.id.endsWith("_level") ? "DPI stages" : slotOf(s) ? (s.type === "effect" ? "Lighting" : "Performance") : s.group;
    if (!groups.has(group)) groups.set(group, []);
    groups.get(group).push(unread(s));
  }
  const draw = (s) => {
    const make = s.id === "definition" ? definition : controls[s.type];
    // A saved value that makes no sense, from an imported file, must not hide the rest of the page.
    try { return make(local(s)); } catch { return make(local({ ...s, value: null })); }
  };
  const first = (g) => { const i = ORDER.indexOf(g); return i < 0 ? ORDER.length : i; };
  const cards = [...groups].sort(([a], [b]) => (a === "Macros") - (b === "Macros") || first(a) - first(b)).map(([group, some]) => {
    const steps = some.filter((s) => STAGE.test(s.label));
    const together = steps.length > 1 ? steps : [];
    const rest = bySides(some.filter((s) => !together.includes(s)), draw);
    const wide = together.length || some.some((s) => s.type === "bands") || rest.some((e) => e.className === "sides");
    return card(group, t(group), some.some((s) => s.type === "deck") ? 4 : wide ? 2 : 1, ...(together.length ? [stages(together)] : []), ...rest);
  });
  const facts = info.filter((s) => s.id !== "battery");
  const about = card("Information", t("Information"), 1, el("div", { className: `summary ${d.category}` }, ...(bench ? [] : [picture(d)]), el("div", { className: "block" }, ...battery(d), el("dl", {}, ...facts.flatMap((s) => [el("dt", {}, t(s.label)), el("dd", {}, t(s.value ?? "Unknown"))])))));
  const own = d.settings.some((s) => s.type !== "info") ? [card("Profiles", t("Profiles"), 1, ...profiles(d))] : [];
  const past = changes(d);
  // The one that grows goes last, so that the rest stay where they were.
  return [...(bench ? [bench] : d.category === "deck" ? [] : [about]), ...cards, ...own, ...(bench && facts.length ? [about] : []), card("changes", t("Recent changes"), 1, ...(past.length ? past : [hint(t("What you change shows up here, to undo it."))]))];
}

function device(d) {
  if (isSimple(current)) return simplePage(d);
  const reset = button(t("Restore original"), async () => {
    if (await ask(t("Restore the original settings?"), t("{} will go back to the values it had before using AllPeripheral. Your profiles are kept. What the device does not let us read stays as it is.", d.name), t("Restore"))) send("reset", { device: current }, t("Restored"));
  });
  const undo = button(t("Undo"), () => send("undo", { device: current }, t("Undone")), { disabled: !d.steps.length, title: d.steps.length ? t(d.steps[0].what) : "" });
  const usable = d.settings.length > 0;
  const parts = [title(d.name, ...battery(d), el("div", { className: "fields" }, ...(usable ? [undo, ...arrange(current)] : []), reset))];
  if (d.error && !d.missed?.some((m) => m.text === d.error)) parts.push(trouble(d.error, current));
  if (!d.verified && usable) parts.push(el("div", { className: "notice row" }, el("p", {}, t("Model not tested on real hardware yet.")), outside(t("Did it work for you?"), deviceForm("Device report", ...modelOf(current, d)), t("Did it work for you? It opens a form on GitHub, and you decide whether to send it."))));
  if (d.unread.length > 1 && d.settings.every((s) => s.type === "info" || d.unread.includes(s.id))) parts.push(el("p", { className: "notice" }, t("This device does not let its settings be read: you see the last ones sent.")));
  if (usable) parts.push(...grid(current, sections(d)), saveBar(d));
  return parts;
}

/// Opens a page and, in it, a card or a row of the preferences.
async function go(id, at) {
  if (!(await leave())) return;
  if (id !== current) { stopTest(); arranging = null; }
  const menu = $("menu").ariaExpanded === "true";
  $("menu").ariaExpanded = "false";
  say("");
  current = sessionStorage.device = id;
  clearPicks();
  if (at) revealed.add(`${id} ${at}`);
  render(true);
  // What was pressed is no longer on view.
  if (menu) $("main").focus({ preventScroll: true });
  const e = at && ([...document.querySelectorAll(".card")].find((c) => c.dataset.card === at) ?? [...$("main").querySelectorAll(".row, h3")].find((r) => (r.querySelector(".name > span, :scope > span") ?? r).textContent === at));
  if (!e) return scrollTo(0, 0);
  e.scrollIntoView({ block: "center" });
  e.classList.add("found");
  e.querySelector("button, input, select")?.focus({ preventScroll: true });
}

/// Everything that can be looked for: pages, settings of each device and scenes.
function index() {
  const pages = [[HOME, "Overview"], ...(has("shortcuts") ? [["shortcuts", "Shortcuts and scenes"]] : []), ...(state.soft && has("soft") ? [["soft", "Software macros"]] : []), ...Object.keys(PARTS).filter(has).map((id) => [id, PARTS[id].label]), ["preferences", "Preferences"]].map(([id, label]) => ({ label: t(label), extra: label, where: "", open: () => go(id) }));
  const prefs = ["Start with the computer", "Look for new versions", "Low battery warning", "Say when one is fully charged", "Battery in the icon", "On-screen message", "Language", "Appearance", "Light or dark", "Color", "Transparency", "Size", "Animations", "Sections", "Settings file", "Device report"].map((label) => ({ label: t(label), extra: label, where: t("Preferences"), open: () => go("preferences", t(label)) }));
  const cards = [...(state.audio && has("sound") ? [["audio", "Audio and microphone"]] : []), ...(has("lights") ? [["lights", "All the lights"], ["lights", "Turn them off at night"]] : [])].map(([id, label]) => ({ label: t(label), extra: label, where: t("Overview"), open: () => go(HOME, id) }));
  const scenes = (has("shortcuts") ? state.scenes : []).map((s) => ({ label: s.name, extra: "scene", where: t("Scenes"), open: () => act({ do: "scene", name: s.name }) }));
  const devices = Object.entries(state.devices).flatMap(([id, d]) => {
    const list = visible(id, d);
    const at = (s) => (["key_map", "key_travel"].includes(s.type) ? "drawing" : s.type === "info" && s.id !== "definition" ? "Information" : STAGE.test(s.label) || s.id.endsWith("_level") ? "DPI stages" : slotOf(s) ? (s.type === "effect" ? "Lighting" : "Performance") : s.group);
    const buttons = list.filter((s) => s.type === "key_map").flatMap((s) => (d.category === "mouse" ? s.keys : s.keys.filter((k) => APART.test(k.label))).map((k) => ({ label: cap(k.label), extra: `${k.label} button`, where: d.name, open: async () => { sessionStorage[`mode ${id}`] = s.id; await go(id, "drawing"); picks[s.id] = new Set([k.id]); render(true); } })));
    return [{ label: d.name, extra: d.category, where: "", open: () => go(id) },
      ...(d.launch ? [{ label: t(d.launch.label), extra: d.launch.label, where: d.name, open: () => { sessionStorage[`mode ${id}`] = "launch"; return go(id, "drawing"); } }] : []),
      ...list.filter((s) => s.id !== "profile" || !d.settings.some(slotOf)).map((s) => ({ label: t(s.label), extra: `${s.label} ${s.group}`, where: d.name, open: () => { if (at(s) === "drawing") sessionStorage[`mode ${id}`] = s.id; return go(id, at(s)); } })),
      ...buttons, { label: t("Test"), extra: "test buttons double click polling", where: d.name, open: () => { sessionStorage[`mode ${id}`] = "test"; return go(id, "drawing"); } }].filter((e) => !["headset", "controller", "deck", "accessory"].includes(d.category) || !/^test /.test(e.extra));
  });
  return [...pages, ...devices, ...cards, ...scenes, ...prefs];
}

function search() {
  if (!state || document.querySelector("dialog[open]") || capturing || testing) return;
  const all = index();
  const [input, list] = [$("find-text"), $("find-list")];
  let found = [];
  let at = 0;
  const mark = () => [...list.children].forEach((e, i) => { e.ariaSelected = String(i === at); if (i === at) { input.setAttribute("aria-activedescendant", e.id); e.scrollIntoView({ block: "nearest" }); } });
  const open = (e) => { $("find").close(); e.open(); };
  const draw = () => {
    const words = plainText(input.value).split(/\s+/).filter(Boolean);
    const score = (e) => (plainText(e.label).startsWith(words[0] ?? "") ? 0 : 1);
    found = all.filter((e) => { const text = plainText(`${e.label} ${e.where} ${e.extra}`); return words.every((w) => text.includes(w)); }).sort((a, b) => score(a) - score(b)).slice(0, 40);
    at = 0;
    list.replaceChildren(...found.map((e, i) => { const li = el("li", { role: "option", id: `find-${i}` }, el("span", {}, e.label), el("small", {}, e.where)); li.onclick = () => open(e); return li; }));
    $("find-none").hidden = !!found.length;
    input.removeAttribute("aria-activedescendant");
    mark();
  };
  input.value = "";
  input.oninput = draw;
  input.onkeydown = (e) => {
    const by = { ArrowDown: 1, ArrowUp: -1 }[e.key];
    if (by && found.length) { e.preventDefault(); at = (at + by + found.length) % found.length; mark(); }
    if (e.key === "Enter" && !e.isComposing) { e.preventDefault(); if (found[at]) open(found[at]); }
  };
  input.ariaLabel = input.placeholder = t("Search settings, devices and scenes");
  draw();
  $("find").showModal();
}
addEventListener("keydown", (e) => { if ((e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && e.key.toLowerCase() === "k") { e.preventDefault(); search(); } });
