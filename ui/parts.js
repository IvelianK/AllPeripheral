// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Sections with a page and an address of their own. They only ask and work while their page is open.
"use strict";

/// Each section: `{ label, icon, view(data) -> nodes, every?, drawn?(), stop?() }`. `every` is how often it asks, in ms; 0, only once.
const PARTS = {};
/// What each one last answered.
const partData = {};
/// Why each one could not be asked the last time.
const partError = {};
let partTimer;
/// Which visit to a page is asking, so that an earlier one does not go on.
let partVisit = 0;
/// How many orders have been sent. Only the answer to the last one says how things are.
let orders = 0;
/// They go one after the other: the program could otherwise take the second one first.
let lastOrder = Promise.resolve();

const has = (id) => !state.ui.off.includes(id);

async function loadPart(id, body) {
  const seen = JSON.stringify(partData[id]);
  const at = body ? ++orders : orders;
  const ask = () => api(`part/${id}`, body);
  const answer = await (body ? (lastOrder = lastOrder.then(ask, ask)) : ask());
  if (at !== orders) return;
  delete partError[id];
  partData[id] = answer;
  if (current === id && (body || JSON.stringify(partData[id]) !== seen)) quiet() ? render(true) : (shown = "");
}

/// Sends an order to a section and shows what it answers.
async function sendPart(id, body, done) {
  busy++;
  try {
    await loadPart(id, body);
    if (done) say(done);
    return true;
  } catch (e) {
    say(e.message, true);
    // What the page had already changed may not be so.
    await loadPart(id).catch(() => {});
    return false;
  } finally {
    busy--;
    refreshed();
  }
}

function openPart(id) {
  clearTimeout(partTimer);
  const p = PARTS[id];
  const mine = ++partVisit;
  if (!p || p.own) return;
  const turn = async () => {
    if (mine !== partVisit || stopped) return;
    if (!document.hidden && quiet() && !document.querySelector("dialog[open]")) await loadPart(id).catch((e) => {
      // It is asked again and again: said once.
      if (partError[id] === e.message) return;
      partError[id] = e.message;
      if (partData[id]) say(e.message, true);
      else if (current === id) render(true);
    });
    if (p.every && mine === partVisit) partTimer = setTimeout(turn, p.every);
  };
  turn();
}

const showPart = (id) => (PARTS[id].own || partData[id] ? PARTS[id].view(partData[id]) : [title(t(PARTS[id].label)), partError[id] ? el("p", { className: "notice bad" }, partError[id]) : hint(t("Loading…"))]);

/// Profiles with a name of a section. `list` says which ones there are and which is in use, and `order` sends one to the program.
function keptProfiles(list, order, help) {
  const name = el("input", { type: "text", maxLength: 60, placeholder: t("Profile name"), ariaLabel: t("Profile name") });
  const add = primary(t("Save current settings"), async () => {
    const n = name.value.trim();
    if (!n) return say(t("Type a name."), true);
    if (list.some((p) => p.name === n) && !(await ask(t("Replace the profile?"), t('There is already a profile called "{}".', n), t("Replace")))) return;
    name.value = "";
    order({ do: "keep", name: n }, t("Profile saved"));
  });
  name.onkeydown = (e) => { if (e.key === "Enter" && !e.isComposing) add.click(); };
  return [
    row({ label: t("Profiles on this computer"), help }, el("div", { className: "fields" }, name, add)),
    ...list.map(({ name: n, on }) => line(n, el("div", { className: "fields" },
      button(on ? t("In use") : t("Use"), () => order({ do: "use", name: n }, t("Profile applied")), { ariaLabel: t("Use {}", n), disabled: on }),
      button(t("Delete"), async () => { if (await ask(t("Delete the profile?"), t('"{}" will be deleted from this computer.', n), t("Delete"))) order({ do: "drop", name: n }, t("Profile deleted")); }, { ariaLabel: t("Delete {}", n) })))),
  ];
}
