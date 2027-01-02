// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Every microphone in one place: what the system offers, what its own device keeps, voice presets and help with the volume.
"use strict";

/// Each one replaces the filters of the microphone. They cut more than they raise, so that the voice does not clip.
const TONES = {
  "none": { "low_cut": 0, "voice": "none", "bands": [] },
  "natural": { "low_cut": 80, "voice": "none", "bands": [{ "kind": "peak", "freq": 300, "gain": -2, "q": 1 }, { "kind": "high_shelf", "freq": 8000, "gain": 1.5, "q": 0.71 }] },
  "clear": { "low_cut": 100, "voice": "none", "bands": [{ "kind": "peak", "freq": 250, "gain": -3, "q": 1 }, { "kind": "peak", "freq": 3500, "gain": 3, "q": 1 }] },
  "rumble": { "low_cut": 120, "voice": "none", "bands": [] },
  "radio": { "low_cut": 0, "voice": "radio", "bands": [] }
};
const tones = () => [["none", t("None")], ["natural", t("Natural")], ["clear", t("Clearer")], ["rumble", t("Without rumble")], ["radio", t("Radio")]].map(([value, label]) => ({ value, label }));

/// The hum of the mains and its first harmonics.
const hum = (hz) => (hz ? [1, 2, 3, 4, 5].map((n) => ({ kind: "notch", freq: hz * n, gain: 0, q: 30 })) : []);
const alike = (a, b) => ["kind", "freq", "gain", "q"].every((k) => a[k] === b[k]);

/// What the filters of a microphone amount to: which hum they take away and which preset the rest is, if any.
function voiceNow(tune) {
  const mains = [50, 60].find((hz) => hum(hz).every((h) => tune.bands.some((b) => alike(b, h)))) ?? 0;
  const rest = tune.bands.filter((b) => !hum(mains).some((h) => alike(b, h)));
  const flat = tune.graphic.every((g) => !g);
  const tone = Object.keys(TONES).find((n) => { const o = TONES[n]; return flat && o.low_cut === tune.low_cut && o.voice === tune.voice && o.bands.length === rest.length && o.bands.every((b, i) => alike(b, rest[i])); });
  return { mains, rest, tone };
}

function voiceRows(d, data) {
  const e = data.equalizer;
  // Where it does not exist, its card says so.
  if (!e) return [];
  const why = !has("sound") ? t("The voice presets need the Sound section, which is turned off in Preferences.") : !e.found || !e.on ? t("The voice presets need Equalizer APO. The card of the system equalizer says how to have it.") : !d.apo ? t("Equalizer APO is not on this microphone yet: tick it in its Device Selector, in the start menu.") : "";
  if (why) return [hint(why)];
  const { tune } = d;
  const { mains, rest, tone } = voiceNow(tune);
  const pick = async (name) => {
    if (!tone && !(await ask(t("Replace the filters?"), t("The curve, the filters and the voice effect of {} will be replaced.", d.name), t("Replace")))) return render(true);
    const o = TONES[name];
    saveTune(d, true, { ...o, graphic: [], bands: [...o.bands, ...hum(mains)], on: name !== "none" || !!mains || tune.denoise || tune.preamp !== 0 });
  };
  const clean = (hz) => saveTune(d, true, { bands: [...rest, ...hum(hz)], on: !!hz || tone !== "none" || tune.denoise || tune.preamp !== 0 });
  return [
    line(t("Voice preset"), choice(`${d.name}: ${t("Voice preset")}`, tones(), tune.on ? tone : "none", pick, t("Custom"))),
    row({ label: t("Mains hum"), help: t("The low buzz of a bad cable or power supply: 50 Hz in Europe and most of the world, 60 Hz in most of America.") },
      choice(`${d.name}: ${t("Mains hum")}`, [{ value: 0, label: t("Leave it") }, { value: 50, label: "50 Hz" }, { value: 60, label: "60 Hz" }], tune.on ? mains : 0, clean))];
}

/// The settings that the device of the microphone keeps, changed the same way as in its page.
function memoryRows(id, ids) {
  const d = state.devices[id];
  if (!d) return [];
  const draw = (s) => {
    if (s.type === "info") return line(t(s.label), el("span", { className: "soft" }, t(s.value ?? "Unknown")));
    const make = controls[s.type];
    const mine = { ...s, unread: d.unread.includes(s.id) };
    try { return make(local(mine, id)); } catch { return make(local({ ...mine, value: null }, id)); }
  };
  return [el("div", { className: "block", role: "group", ariaLabel: t("In the memory of {}", d.name) }, el("h4", {}, t("In the memory of {}", d.name)),
    ...(d.error ? [el("p", { className: "bad-text" }, t(d.error))] : []), ...visible(id, d).filter((s) => ids.includes(s.id)).map(draw),
    el("div", { className: "actions" }, button(t("All its settings"), () => go(id), { ariaLabel: `${t("All its settings")}: ${d.name}` })))];
}

function microphoneCard(d, data) {
  return deviceCard(d, true, data,
    ...(data.system === "windows" ? [row({ label: t("Format and enhancements"), help: t("Only Windows can change them.") }, el("a", { href: `ms-settings:sound-properties?endpointId=${d.id}`, ariaLabel: `${t("Open its settings in Windows")}: ${d.name}` }, t("Open its settings in Windows")))] : []),
    ...(d.device ? memoryRows(d.device, data.memory[d.device]) : []),
    ...voiceRows(d, data),
    ...(navigator.mediaDevices?.getUserMedia ? [el("div", { className: "actions" }, button(t("Test and adjust"), async () => {
      await startMic("", d);
      [...document.querySelectorAll(".card")].find((c) => c.dataset.card === "mic-test")?.scrollIntoView({ block: "center" });
    }, { ariaLabel: `${t("Test and adjust")}: ${d.name}` }))] : []));
}

// Help with the volume

/// How loud the highest moments of a voice should be: room is left for a laugh or a shout.
const GOOD = -12;

/// From the noise of the room and the highest peak of a voice, in dB, how much the volume should change. `null`: no voice was heard.
function advise(noise, peak, level) {
  // A noise alone also has peaks, about 12 dB above its level.
  if (!Number.isFinite(noise) || !Number.isFinite(peak) || peak < -55 || peak - noise < 18) return null;
  const clipped = peak > -0.1;
  // Of a clipped voice nobody knows how high it went.
  const wanted = clipped ? -12 : Math.abs(GOOD - peak) <= 4 ? 0 : GOOD - peak;
  const to = level ? Math.max(level.min, Math.min(level.max, level.now + wanted)) : null;
  const by = level ? to - level.now : wanted;
  return { clipped, wanted, to, by, short: Math.abs(wanted - by) >= 1, noisy: peak - noise < 30 };
}

const bareLabel = (s) => s.replace(/\s*\([\da-f]{4}:[\da-f]{4}\)$/i, "");
/// The microphone of the browser that is that one of the system. Only by its whole name, and if there is just one.
function browserMic(d, all) {
  const found = all.filter((m) => m.kind === "audioinput" && !["default", "communications"].includes(m.deviceId) && bareLabel(m.label) === d.name);
  return found.length === 1 && partData[current]?.devices.inputs.filter((i) => i.name === d.name).length === 1 ? found[0] : null;
}
/// And the other way around: the one of the system that is being tested.
function systemMic() {
  const name = bareLabel(mic.stream?.getAudioTracks()[0]?.label ?? "");
  const found = (partData[current]?.devices.inputs ?? []).filter((d) => name === d.name || (mic.id === "default" && name.endsWith(` - ${d.name}`)));
  return found.length === 1 ? found[0] : null;
}

const pause = (ms) => new Promise((ok) => setTimeout(ok, ms));

/// Listens to the silence and to the voice, and proposes. Nothing changes until it is accepted.
async function adjustVolume(text) {
  const { turn } = mic;
  const hear = async (words, seconds) => {
    mic.heard = [];
    const count = el("span", { "aria-hidden": "true" });
    text.replaceChildren(words, " ", count);
    for (let left = seconds; left > 0; left--) {
      count.textContent = left;
      await pause(1000);
      if (turn !== mic.turn) return null;
    }
    return mic.heard;
  };
  const quietPart = await hear(t("Stay quiet for a moment."), 3);
  const voice = quietPart && (await hear(t("Now speak as you usually do."), 6));
  mic.heard = null;
  if (!voice) return;
  // While it starts there is no sound at all, which is not a quiet room.
  const real = quietPart.map((h) => h.loud).filter((v) => v > -99).sort((a, b) => a - b);
  const noise = real[Math.floor(real.length / 2)] ?? -100;
  const peak = Math.max(...voice.map((h) => h.peak));
  const d = systemMic();
  const r = advise(noise, peak, d?.level);
  if (!r) return void (text.textContent = d?.muted ? t("It is muted in the system.") : t("No voice was heard over the noise. Is it the right microphone?"));
  const facts = `${r.clipped ? t("Your voice clips.") : t("Your voice reaches {} dB.", num(Math.round(peak)))} ${t("The noise of the room is at {} dB.", num(Math.round(noise)))}${r.noisy ? ` ${t("It is high next to your voice: get closer to the microphone.")}` : ""}`;
  const more = r.short ? ` ${r.wanted > 0 ? (d?.boost && d.boost.now < d.boost.max ? t("The volume does not go any higher: raise the boost too.") : t("The volume does not go any higher: get closer to the microphone.")) : t("The volume does not go any lower: move away from the microphone.")}` : "";
  const by = Math.round(r.by);
  if (!r.wanted) return void (text.textContent = `${facts} ${t("The volume is right.")}`);
  if (!d?.level || !by) return void (text.textContent = `${facts}${more || ` ${r.wanted > 0 ? t("Raise the volume of the microphone and measure again.") : t("Lower the volume of the microphone and measure again.")}`}`);
  text.textContent = facts + more;
  const change = by > 0 ? t("Raise the volume of {} by {} dB? It is now at {} %.", d.name, num(by), num(d.volume ?? 0)) : t("Lower the volume of {} by {} dB? It is now at {} %.", d.name, num(-by), num(d.volume ?? 0));
  if (!(await ask(t("Change the volume?"), `${facts}${more} ${change}`, t("Change")))) return;
  if (await soundSend(d, true, { do: "gain", value: r.to }, t("Done"))) text.textContent = t("Changed. Measure again to check it.");
}

/// It lives in the card of the test, which stays the same while it lasts.
function adjuster() {
  const text = el("p", { role: "status" });
  const start = button(t("Adjust the volume"), async () => {
    start.disabled = true;
    await adjustVolume(text);
    start.disabled = false;
  });
  return el("div", { className: "block" }, row({ label: t("Right volume"), help: t("It listens for nine seconds and proposes a volume. Nothing changes until you accept.") }, start), text);
}

PARTS.mics = {
  label: "Microphones", icon: "mic", every: 3000,
  view(data) {
    const { inputs } = data.devices;
    const lost = Object.keys(data.memory).filter((id) => state.devices[id] && !inputs.some((d) => d.device === id));
    const system = has("sound") ? equalizerCard({ ...data, devices: { ...data.devices, outputs: [] }, away: data.away.filter((d) => d.input) }) : [];
    system[0]?.body.push(hint(t("AllPeripheral has no noise gate of its own. If a microphone has one in its memory, it is in its card.")));
    return [title(t("Microphones"), el("div", { className: "fields" }, ...arrange("mics"))),
      ...(inputs.length ? [] : [el("p", { className: "empty" }, t("There is no microphone."))]),
      ...grid("mics", [...inputs.map((d) => microphoneCard(d, data)), ...(inputs.length ? [micCard()] : []),
        ...(lost.length ? [card("lost", t("Other devices with a microphone"), 1, hint(t("They have settings for it, but the system does not say for certain which microphone is theirs.")),
          ...lost.map((id) => line(state.devices[id].name, button(t("All its settings"), () => go(id), { ariaLabel: `${t("All its settings")}: ${state.devices[id].name}` }))))] : []), ...system])];
  },
  drawn: PARTS.sound.drawn,
  stop: stopMic,
};
