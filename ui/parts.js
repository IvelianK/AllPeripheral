// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Sections with a page and an address of their own. They only ask and work while their page is open.
"use strict";

/// Each section: `{ label, icon, view(data) -> nodes, every?, stop?() }`. `every` is how often it asks, in ms; 0, only once.
const PARTS = {};
/// What each one last answered.
const partData = {};
let partTimer;

const has = (id) => !state.ui.off.includes(id);

async function loadPart(id, body) {
  const seen = JSON.stringify(partData[id]);
  partData[id] = await api(`part/${id}`, body);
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
    return false;
  } finally {
    busy--;
    render(true);
  }
}

function openPart(id) {
  clearTimeout(partTimer);
  const p = PARTS[id];
  if (!p || p.own) return;
  const turn = async () => {
    if (current !== id || stopped) return;
    if (!document.hidden && quiet() && !document.querySelector("dialog[open]")) await loadPart(id).catch((e) => say(e.message, true));
    if (p.every && current === id) partTimer = setTimeout(turn, p.every);
  };
  turn();
}

const showPart = (id) => (PARTS[id].own || partData[id] ? PARTS[id].view(partData[id]) : [title(t(PARTS[id].label)), hint(t("Loading…"))]);
