// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// The sound of the computer. The tests are made in the page: what the microphone hears is neither saved nor sent.
"use strict";

const APO = "https://sourceforge.net/projects/equalizerapo/";
const RNNOISE = "https://github.com/werman/noise-suppression-for-voice/releases";
const AUTOEQ = "https://autoeq.app/";
const OCTAVES = ["31 Hz", "63 Hz", "125 Hz", "250 Hz", "500 Hz", "1 kHz", "2 kHz", "4 kHz", "8 kHz", "16 kHz"];

/// Which equalizers are unfolded and what was pasted in them, so that a redraw does not lose it.
const soundOpen = new Set();
const pasted = {};

// Test tones

let tone = null;
function quietTone() {
  tone?.close();
  tone = null;
}

/// `side`: 0 left, 1 right, null both. With `sweep`, from the lowest note to the highest.
function playTone(side, sweep) {
  quietTone();
  const c = (tone = new AudioContext());
  const [now, long] = [c.currentTime + 0.05, sweep ? 12 : 1.5];
  const [note, level, both] = [c.createOscillator(), c.createGain(), c.createChannelMerger(2)];
  note.frequency.setValueAtTime(sweep ? 20 : 440, now);
  if (sweep) note.frequency.exponentialRampToValueAtTime(20000, now + long);
  // Moderate, and without clicks at the ends.
  level.gain.setValueAtTime(0, now);
  level.gain.linearRampToValueAtTime(0.12, now + 0.05);
  level.gain.setValueAtTime(0.12, now + long - 0.05);
  level.gain.linearRampToValueAtTime(0, now + long);
  note.connect(level);
  for (const n of side === null ? [0, 1] : [side]) level.connect(both, 0, n);
  both.connect(c.destination);
  note.onended = () => { if (tone === c) quietTone(); };
  note.start(now);
  note.stop(now + long);
}

function toneCard() {
  return card("test", t("Speaker test"), 1,
    el("div", { className: "tiles small" }, button(t("Left"), () => playTone(0)), button(t("Right"), () => playTone(1)), button(t("Both"), () => playTone(null)), button(t("Sweep"), () => playTone(null, true)), button(t("Stop"), quietTone)),
    hint(t("It plays on the default output, at a moderate level. The sweep goes from 20 Hz to 20 kHz: with every note at the same volume, nothing should buzz.")));
}

// Microphone test

const mic = { stream: null, id: "", all: [], clip: null, turn: 0 };

const decibels = (v) => 20 * Math.log10(Math.max(v, 1e-5));

function stopMic() {
  mic.turn++;
  cancelAnimationFrame(mic.frame);
  clearTimeout(mic.timer);
  mic.stream?.getTracks().forEach((track) => track.stop());
  mic.audio?.close();
  Object.assign(mic, { stream: null, audio: null, ear: null, clip: null, card: null, recording: null, heard: null });
}

/// `wanted`: one of the system, to be found among those of the browser.
async function startMic(id = "", wanted = null) {
  stopMic();
  const turn = mic.turn;
  const list = async () => (await navigator.mediaDevices.enumerateDevices()).filter((d) => d.kind === "audioinput");
  try {
    // Without permission yet, they come without a name.
    if (wanted) id = browserMic(wanted, await list())?.deviceId ?? "";
    if (turn !== mic.turn) return;
    // As it comes: the browser would hide the noise.
    const stream = await navigator.mediaDevices.getUserMedia({ audio: { echoCancellation: false, noiseSuppression: false, autoGainControl: false, ...(id && { deviceId: { exact: id } }) } });
    if (turn !== mic.turn || !["sound", "mics"].includes(current)) return stream.getTracks().forEach((track) => track.stop());
    mic.stream = stream;
    mic.id = stream.getAudioTracks()[0].getSettings().deviceId ?? id;
    const all = await list();
    if (turn !== mic.turn) return;
    mic.all = all.filter((d) => d.deviceId !== "communications");
    if (wanted && !id) {
      const found = browserMic(wanted, all);
      if (found && found.deviceId !== mic.id) return startMic(found.deviceId);
      if (!found) say(t("The browser does not say which of its microphones is this one. Choose it in the test."), true);
    }
    mic.audio = new AudioContext();
    mic.ear = mic.audio.createAnalyser();
    mic.ear.fftSize = 4096;
    mic.ear.smoothingTimeConstant = 0.7;
    mic.audio.createMediaStreamSource(stream).connect(mic.ear);
    stream.getAudioTracks()[0].onended = () => { if (mic.stream === stream) { stopMic(); render(true); } };
  } catch (e) {
    if (turn !== mic.turn) return;
    stopMic();
    say(e.name === "NotAllowedError" ? t("The browser does not have permission to use the microphone.") : e.name === "NotFoundError" ? t("There is no microphone.") : e.message, true);
  }
  render(true);
}

async function recordMic(listen) {
  const { stream, audio, turn } = mic;
  const parts = [];
  const r = new MediaRecorder(stream);
  r.ondataavailable = (e) => parts.push(e.data);
  r.onstop = async () => {
    if (turn !== mic.turn) return;
    mic.recording = null;
    mic.clip = await audio.decodeAudioData(await new Blob(parts).arrayBuffer()).catch(() => null);
    if (turn !== mic.turn) return;
    listen.disabled = !mic.clip;
    if (mic.clip) listen.click();
    else say(t("Nothing could be recorded."), true);
  };
  mic.recording = r;
  r.start();
  mic.timer = setTimeout(() => r.state === "recording" && r.stop(), 5000);
}

function playClip() {
  mic.playing?.stop();
  mic.playing = mic.audio.createBufferSource();
  mic.playing.buffer = mic.clip;
  mic.playing.connect(mic.audio.destination);
  mic.playing.start();
}

function listenMic(canvas, level, texts) {
  const { ear, audio, turn } = mic;
  const wave = new Float32Array(ear.fftSize);
  const notes = new Float32Array(ear.frequencyBinCount);
  const past = [];
  let [clipped, told, top] = [0, 0, -100];
  const draw = (now) => {
    if (turn !== mic.turn) return;
    mic.frame = requestAnimationFrame(draw);
    ear.getFloatTimeDomainData(wave);
    let [peak, sum] = [0, 0];
    for (const v of wave) { peak = Math.max(peak, Math.abs(v)); sum += v * v; }
    if (peak >= 0.99) clipped = now;
    top = Math.max(top, decibels(peak));
    const loud = decibels(Math.sqrt(sum / wave.length));
    level.value = Math.max(0, loud + 80);
    const box = canvas.getBoundingClientRect();
    const [w, h] = [box.width, box.height].map((n) => Math.round(n * devicePixelRatio));
    if (canvas.width !== w || canvas.height !== h) Object.assign(canvas, { width: w, height: h });
    const g = canvas.getContext("2d");
    g.clearRect(0, 0, w, h);
    g.fillStyle = getComputedStyle(canvas).color;
    ear.getFloatFrequencyData(notes);
    // From 40 Hz to 16 kHz, each octave as wide as the next.
    const bars = Math.max(1, Math.floor(w / (6 * devicePixelRatio)));
    const bin = (i) => (40 * 400 ** (i / bars) * ear.fftSize) / audio.sampleRate;
    for (let i = 0; i < bars; i++) {
      let v = -120;
      for (let b = Math.floor(bin(i)); b <= bin(i + 1) && b < notes.length; b++) v = Math.max(v, notes[b]);
      const tall = Math.max(0, Math.min(1, (v + 110) / 90)) * h;
      g.fillRect((i * w) / bars, h - tall, w / bars - devicePixelRatio, tall);
    }
    if (now - told < 250) return;
    told = now;
    past.push(loud);
    mic.heard?.push({ loud, peak: top });
    if (past.length > 40) past.shift();
    // The quietest moments of the last ten seconds are the noise of the room.
    const floor = past.toSorted((a, b) => a - b)[Math.floor(past.length / 10)];
    texts.peak.textContent = t("{} dB", num(Math.round(top)));
    top = -100;
    texts.noise.textContent = past.length < 12 ? "…" : `${t("{} dB", num(Math.round(floor)))}, ${floor < -60 ? t("quiet") : floor < -45 ? t("noticeable") : t("loud")}`;
    texts.clip.textContent = clipped && now - clipped < 3000 ? t("Too loud: it is clipping. Lower the gain or move away.") : "";
  };
  mic.frame = requestAnimationFrame(draw);
}

function micCard() {
  const name = t("Microphone test");
  if (!navigator.mediaDevices?.getUserMedia) return card("mic-test", name, 1, hint(t("This browser does not let the page use the microphone.")));
  if (!mic.stream || !mic.ear) return card("mic-test", name, 1, hint(t("See the level, the spectrum and the noise of a microphone, and listen to yourself. It is not saved and does not leave this page.")), el("div", { className: "actions" }, primary(t("Start the test"), () => startMic(mic.id))));
  // The same nodes while it lasts: the page is redrawn with every change of the system.
  if (mic.card) return card("mic-test", name, 1, ...mic.card);
  const canvas = el("canvas", { className: "spectrum", role: "img", ariaLabel: t("Spectrum of the microphone") });
  const level = el("meter", { min: 0, max: 80, high: 74, optimum: 40, ariaLabel: t("Level") });
  const texts = { peak: el("output"), noise: el("output"), clip: el("p", { className: "bad-text", role: "status" }) };
  const listen = button(t("Listen"), playClip, { disabled: true });
  const rec = button(t("Record 5 seconds"), () => { if (!mic.recording) { recordMic(listen); rec.disabled = true; rec.textContent = t("Recording…"); setTimeout(() => { rec.disabled = false; rec.textContent = t("Record 5 seconds"); }, 5000); } });
  mic.card = [
    ...(mic.all.length > 1 ? [line(t("Microphone"), choice(t("Microphone"), mic.all.map((d, i) => ({ value: d.deviceId, label: d.label || `${t("Microphone")} ${i + 1}` })), mic.id, startMic))] : []),
    canvas, level, line(t("Peak"), texts.peak), line(t("Background noise"), texts.noise), texts.clip,
    el("div", { className: "actions" }, rec, listen, button(t("Stop"), () => { stopMic(); render(true); })),
    ...(current === "mics" ? [adjuster()] : []),
    hint(t("Use headphones to listen, or the microphone will hear the speakers. It is not saved and does not leave this page.")),
  ];
  listenMic(canvas, level, texts);
  return card("mic-test", name, 1, ...mic.card);
}

// Devices

/// The page of the microphones shows the same thing from its own address.
const soundSend = (d, input, body, done) => sendPart(current === "mics" ? "mics" : "sound", { id: d.id, input, ...body }, done);

/// It is changed here too: the next change may come before the answer to this one.
const saveTune = (d, input, change) => soundSend(d, input, { do: "tune", tune: Object.assign(d.tune, change) }, t("Applied and saved"));

function format({ rate, channels, bits }) {
  return [`${num(rate / 1000)} kHz`, ...(bits ? [t("{} bits", bits)] : []), ...(channels === 1 ? [t("mono")] : channels === 2 ? [t("stereo")] : channels ? [t("{} channels", channels)] : [])].join(", ");
}

function deviceCard(d, input, data, ...more) {
  const calls = data.devices.calls;
  const use = (role, label) => (d[role] ? el("span", { className: "tag" }, label) : button(label, () => soundSend(d, input, { do: "choose", role: calls ? role : "both" }, t("Done")), { ariaLabel: t("Use {} for: {}", d.name, label) }));
  return card(`${input ? "in" : "out"} ${d.id}`, d.name, 1,
    line(t("Default for"), el("div", { className: "fields" }, ...(calls ? [use("sound", t("Sound")), use("calls", t("Calls"))] : [use("sound", t("Everything"))]))),
    ...(d.volume === null && d.muted === null ? [hint(t("The volume of this device cannot be changed from the system."))] : [el("div", { className: "volume" },
      ...(d.muted === null ? [] : [el("button", { type: "button", ariaLabel: t("Mute {}", d.name), ariaPressed: String(d.muted), title: d.muted ? t("Muted") : t("On"), onclick: () => soundSend(d, input, { do: "mute", on: !d.muted }) }, icon(input ? "mic" : "speaker"))]),
      ...(d.volume === null ? [] : [slider(t("{}: volume", d.name), { min: 0, max: 100, step: 1, unit: "%" }, d.volume, (value) => soundSend(d, input, { do: "volume", value }))]))]),
    ...(d.balance === null || !d.volume ? [] : [row({ label: t("Balance"), help: t("Below 0, louder on the left; above, on the right.") }, slider(t("{}: balance", d.name), { min: -100, max: 100, step: 5 }, d.balance, (value) => soundSend(d, input, { do: "balance", value })))]),
    ...(d.boost ? [row({ label: t("Microphone boost"), help: t("It raises the noise as well. Use it only if the volume is not enough.") }, slider(t("{}: microphone boost", d.name), { ...d.boost, step: d.boost.step || 1, unit: "dB" }, d.boost.now, (value) => soundSend(d, input, { do: "boost", value })))] : []),
    ...(typeof d.agc === "boolean" ? [row({ label: t("Automatic gain"), help: t("The driver raises and lowers the volume by itself.") }, toggle(t("{}: automatic gain", d.name), d.agc, (on) => soundSend(d, input, { do: "agc", on })))] : []),
    ...(d.format ? [line(t("Format"), el("span", { className: "soft" }, format(d.format)))] : []),
    ...(d.enhanced === null ? [] : [line(t("System enhancements"), el("span", { className: "soft" }, d.enhanced ? t("On") : t("Off")))]),
    ...more,
    ...(has("sound") && data.equalizer?.on && data.equalizer.found && d.apo ? [tuner(d, input, data)] : []));
}

const filterKinds = () => [["peak", t("Peak")], ["low_shelf", t("Low shelf")], ["high_shelf", t("High shelf")], ["low_pass", t("Low pass")], ["high_pass", t("High pass")], ["notch", t("Notch")]].map(([value, label]) => ({ value, label }));
const voices = () => [["none", t("Off")], ["radio", t("Radio")], ["phone", t("Phone")], ["deep", t("Deep")], ["bright", t("Bright")], ["echo", t("Echo")], ["room", t("Room")]].map(([value, label]) => ({ value, label }));

function tuner(d, input, data) {
  const { tune } = d;
  const save = (change) => saveTune(d, input, change);
  const gains = () => (tune.graphic.length ? tune.graphic : OCTAVES.map(() => 0));
  const graphic = gains();
  const all = Object.entries(CURVES).map(([n, gains], value) => ({ value, label: t(n), gains }));
  const sliders = graphic.map((v, i) => {
    const out = el("output", {}, num(v));
    const r = el("input", { type: "range", min: -12, max: 12, step: 0.5, ariaLabel: `${d.name}, ${OCTAVES[i]}` });
    r.value = v;
    r.oninput = () => (out.textContent = num(r.valueAsNumber));
    r.onchange = () => save({ on: true, graphic: gains().with(i, r.valueAsNumber) });
    return el("label", { title: OCTAVES[i] }, out, r, OCTAVES[i].replace(" Hz", "").replace(" kHz", "k"));
  });
  const filters = tune.bands.map((b, i) => {
    const put = (change) => save({ bands: tune.bands.with(i, { ...tune.bands[i], ...change }) });
    const n = i + 1;
    const field = (label, key, min, max, step) => {
      const e = el("input", { type: "number", min, max, step, value: b[key], defaultValue: b[key], ariaLabel: t("Filter {}: {}", n, label) });
      e.onchange = () => { if (e.value !== "" && e.valueAsNumber >= min && e.valueAsNumber <= max) put({ [key]: e.valueAsNumber }); else e.value = b[key]; };
      return el("label", {}, label, e);
    };
    return el("li", { className: "fields" }, choice(t("Filter {}: {}", n, t("Type")), filterKinds(), b.kind, (kind) => put({ kind })),
      field("Hz", "freq", 10, 22000, "any"), ...(["peak", "low_shelf", "high_shelf"].includes(b.kind) ? [field("dB", "gain", -30, 30, 0.1)] : []), field("Q", "q", 0.1, 50, 0.01),
      button(t("Remove"), () => save({ bands: tune.bands.toSpliced(i, 1) }), { ariaLabel: t("Remove filter {}", n) }));
  });
  const text = el("textarea", { rows: 3, value: pasted[d.id] ?? "", ariaLabel: t("Text of ParametricEQ.txt"), placeholder: "Preamp: -6.2 dB\nFilter 1: ON PK Fc 105 Hz Gain 2.1 dB Q 0.70", spellcheck: false });
  text.oninput = () => (pasted[d.id] = text.value);
  const take = async (words) => { if (await soundSend(d, input, { do: "import", text: words }, t("Applied and saved"))) { delete pasted[d.id]; render(true); } };
  const file = el("input", { type: "file", accept: ".txt", hidden: true });
  file.onchange = async () => { const f = file.files[0]; if (f && f.size < 65536) take(await f.text()); else if (f) say(t("That file is too big."), true); };
  const box = el("details", { className: "tuner", open: soundOpen.has(d.id) }, el("summary", {}, t("Equalizer"), el("small", {}, ` ${tune.on ? t("On") : t("Off")}`)),
    line(t("Use the equalizer"), toggle(t("{}: equalizer", d.name), tune.on, (on) => save({ on }))),
    ...(input ? [
      line(t("Low-cut filter"), slider(t("Low-cut filter"), { min: 0, max: 400, step: 10, unit: "Hz" }, tune.low_cut, (low_cut) => save({ on: true, low_cut }))),
      row({ label: t("Noise reduction"), help: data.equalizer.denoiser ? (d.format && d.format.rate !== 48000 ? t("It only works at 48 kHz: change the format of the microphone in Windows.") : t("With RNNoise. It also silences the microphone while nobody speaks.")) : t("It needs RNNoise. Follow the steps below.") }, toggle(t("Noise reduction"), tune.denoise && data.equalizer.denoiser, (denoise) => save({ on: true, denoise }))),
      line(t("Voice effect"), choice(t("Voice effect"), voices(), tune.voice, (voice) => save({ on: true, voice }))),
    ] : []),
    line(t("Curve"), choice(t("Curve"), all, all.find((c) => c.gains.every((g, i) => g === graphic[i]))?.value, (i) => save({ on: true, graphic: all[i].gains }), t("Custom"))),
    el("div", { className: "bands" }, ...sliders),
    el("div", { className: "block" }, el("h4", {}, t("Filters")), ...(filters.length ? [el("ol", { className: "filters" }, ...filters)] : []),
      el("div", { className: "actions" }, button(t("Add a filter"), () => save({ on: true, bands: [...tune.bands, { kind: "peak", freq: 1000, gain: 0, q: 1 }] }), { disabled: tune.bands.length >= 32 }), button(t("Reset"), async () => { if (await ask(t("Reset the equalizer?"), t("The curve and the filters of {} will be deleted.", d.name), t("Reset"))) soundSend(d, input, { do: "forget" }, t("Done")); }))),
    row({ label: input ? t("Extra gain") : t("Preamp"), help: input ? t("Above 0 it can clip: check it with the microphone test.") : t("Applied: {} dB. It is lowered on its own so that the curve does not clip.", num(d.preamp)) }, slider(input ? t("Extra gain") : t("Preamp"), { min: -20, max: input ? 20 : 0, step: 0.5, unit: "dB" }, Math.max(-20, Math.min(input ? 20 : 0, tune.preamp)), (preamp) => save({ on: true, preamp }))),
    ...(input ? [] : [el("div", { className: "block" }, el("h4", {}, t("In-ears and headphones")),
      el("p", { className: "help" }, t("AutoEq has corrections for thousands of models. Choose yours and the parametric equalizer for Equalizer APO, download the file and open it here. It replaces the curve and the filters."), " ", outside("autoeq.app", AUTOEQ)),
      text, el("div", { className: "actions" }, button(t("Apply the text"), () => take(text.value)), button(t("Open a file"), () => file.click()), file))]));
  box.ontoggle = () => soundOpen[box.open ? "add" : "delete"](d.id);
  return box;
}

const steps = (...all) => el("ol", { className: "steps" }, ...all.map((s) => el("li", {}, ...[s].flat())));

function equalizerCard(data) {
  const e = data.equalizer;
  const name = t("System equalizer");
  const both = [...data.devices.outputs, ...data.devices.inputs];
  if (!both.length) return [];
  if (!e) return [card("equalizer", name, 1, hint(data.system === "linux" ? t("Not available on Linux yet. EasyEffects does it for every program with PipeWire.") : t("macOS has no equalizer for every program, and AllPeripheral does not install one.")))];
  const flip = async (on) => {
    if (on && !(await ask(t("Use Equalizer APO?"), t("AllPeripheral adds one line to its config.txt and keeps its own file next to it. Turning it off removes both. It is another program: some games with anti-cheat may not accept it."), t("Turn on")))) return render(true);
    sendPart(current, { do: "equalizer", on }, t("Applied and saved"));
  };
  if (!e.found) return [card("equalizer", name, 2,
    hint(t("Windows has no equalizer for every program. Equalizer APO is a free one that AllPeripheral can manage. It is optional, and AllPeripheral neither downloads nor installs it.")),
    steps([t("Download it from its official page:"), " ", outside("sourceforge.net/projects/equalizerapo", APO)], t("Install it. It asks for administrator permission."), t("In the Device Selector that opens at the end, tick the outputs and microphones you want to equalize."), t("Restart the computer and come back here.")),
    ...(e.on ? [line(t("Use Equalizer APO"), toggle(t("Use Equalizer APO"), true, flip))] : []))];
  const missing = both.filter((d) => !d.apo).map((d) => d.name);
  return [card("equalizer", name, 2,
    row({ label: t("Use Equalizer APO"), help: t("The equalizer of each device is in its card. Turning it off here leaves Equalizer APO as it was.") }, toggle(t("Use Equalizer APO"), e.on, flip)),
    ...(e.writable ? [] : [el("p", { className: "bad-text" }, t("This user cannot write in {}. Give it permission in the properties of that folder, or install Equalizer APO again.", e.folder))]),
    ...(e.on && !e.applied && e.writable ? [el("p", { className: "bad-text" }, t("Equalizer APO is not reading the settings of AllPeripheral.")), el("div", { className: "actions" }, button(t("Apply again"), () => sendPart(current, { do: "equalizer", on: true }, t("Applied and saved"))))] : []),
    ...(missing.length ? [hint(t("Without equalizer: {}. To add them, tick them in Equalizer APO Device Selector, in the start menu.", missing.join(", ")))] : []),
    hint(t("What is already in its config.txt keeps working and adds up with this.")),
    ...(e.denoiser ? [] : [el("details", {}, el("summary", {}, t("Noise reduction for the microphone")), steps(
      [t("Download win-rnnoise.zip from its official page:"), " ", outside("github.com/werman/noise-suppression-for-voice", RNNOISE)],
      t("Copy rnnoise_mono.dll, from the vst folder, to {}", e.plugins), t("Set the microphone to 48000 Hz in the sound settings of Windows.")))]),
    ...data.away.map((d) => line(`${d.name} (${t("not connected")})`, button(t("Remove"), () => sendPart(current, { do: "forget", id: d.id, input: d.input }, t("Removed")), { ariaLabel: t("Delete {}", d.name) }))))];
}

PARTS.sound = {
  label: "Sound", icon: "sound", every: 3000,
  view(data) {
    const { outputs, inputs: all } = data.devices;
    // With a page of their own they are not here twice.
    const inputs = has("mics") ? [] : all;
    return [title(t("Sound"), el("div", { className: "fields" }, ...(all.length && !inputs.length ? [button(t("Microphones"), () => go("mics"))] : []), ...arrange("sound"))),
      ...(outputs.length || all.length ? [] : [el("p", { className: "empty" }, t("There are no audio devices."))]),
      ...grid("sound", [...outputs.map((d) => deviceCard(d, false, data)), ...(outputs.length ? [toneCard()] : []), ...inputs.map((d) => deviceCard(d, true, data)), ...(inputs.length ? [micCard()] : []), card("profiles", t("Sound profiles"), 1, ...keptProfiles(data.profiles, (body, done) => sendPart("sound", body, done), t("They keep the volume, the balance and the equalizer of every device, but not whether it is muted. A scene can change them."))), ...equalizerCard(data)])];
  },
  // Without its card, there would be no way to turn it off.
  drawn() {
    if (mic.card && !mic.card[0].isConnected) stopMic();
  },
  stop() {
    quietTone();
    stopMic();
  },
};
