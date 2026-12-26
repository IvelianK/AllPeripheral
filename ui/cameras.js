// SPDX-FileCopyrightText: 2026 IvelianK
// SPDX-License-Identifier: GPL-3.0-or-later
// Cameras: their controls and a preview. The picture stays in this page: it is neither saved nor sent anywhere.
"use strict";

const preview = { key: null, device: "", size: "", fps: "", mirror: true, guide: false, light: false, turn: 0, stream: null, list: [] };

/// How to read the units the systems use for exposure and for movements.
const UNITS = {
  log2: (v) => (v < 0 ? `1/${num(2 ** -v)} s` : `${num(2 ** v)} s`),
  "100us": (v) => `${num(v / 10)} ms`,
  "50us": (v) => `${num(v / 20)} ms`,
  arcsec: (v) => `${num(Math.round(v / 360) / 10)}°`,
  "°": (v) => `${num(v)}°`,
};

function cameraControl(cam, c) {
  const label = t(c.label);
  const send = (value) => sendPart("cameras", { do: "set", camera: cam.key, id: c.id, value }, c.type === "press" ? t("Done") : t("Saved"));
  const options = translated(c.options ?? []);
  const parts = [];
  if (c.type === "press") parts.push(el("div", { className: "fields" }, ...options.map((o) => button(o.label, () => send(o.value), { ariaLabel: `${label}: ${o.label}` }))));
  else if (c.type === "toggle") parts.push(toggle(label, c.value, (on) => send(+on)));
  else if (c.type === "choice") parts.push(choice(label, options, c.value, send));
  else {
    const box = slider(label, { ...c, unit: UNITS[c.unit] ? "" : c.unit }, c.value, send);
    const [r, out] = box.children;
    const show = UNITS[c.unit];
    if (show) {
      r.oninput = () => (r.ariaValueText = out.textContent = show(r.valueAsNumber));
      if (c.value !== null) r.oninput();
    }
    parts.push(box);
  }
  if (c.auto !== null) {
    const start = [c.value, c.default, c.min ?? 0].find((v) => v !== null && (c.type !== "range" || (v >= c.min && v <= c.max && (v - c.min) % c.step === 0)));
    parts.push(el("label", {}, toggle(t("{}, automatic", label), c.auto, (on) => send(on ? null : start)), t("Automatic")));
  }
  const s = { label, help: c.help && t(c.help), value: c.type === "press" ? 0 : c.value, unread: cam.unread.includes(c.id) };
  return row(s, el("div", { className: "fields" }, ...parts));
}

function cameraProfiles(cam) {
  const order = (body, done) => sendPart("cameras", { camera: cam.key, ...body }, done);
  const name = el("input", { type: "text", maxLength: 60, ariaLabel: t("Profile name"), placeholder: t("Profile name") });
  const save = async () => {
    const n = name.value.trim();
    if (!n) return name.focus();
    if (cam.profiles.includes(n) && !(await ask(t("Replace the profile?"), t('"{}" will have what the camera has now.', n), t("Replace")))) return;
    if (await order({ do: "save", name: n }, t("Profile saved"))) { name.value = ""; refreshed(); }
  };
  return [
    row({ label: t("Apply when connected"), help: t("Many cameras forget their settings when unplugged. It sends what you chose here on startup and every time the camera appears.") }, toggle(t("Apply when connected"), cam.apply, (on) => order({ do: "apply", on }, t("Saved")))),
    row({ label: t("Profiles"), help: t("They keep every control of this camera, and which ones are automatic.") }, el("form", { className: "fields", onsubmit: (e) => { e.preventDefault(); save(); } }, name, button(t("Save"), save))),
    ...cam.profiles.map((n) => line(n, el("div", { className: "fields" },
      button(t("Use"), () => order({ do: "load", name: n }, t("Profile applied")), { ariaLabel: t("Use {}", n) }),
      button(t("Delete"), async () => { if (await ask(t("Delete the profile?"), t('"{}" will be deleted from this computer.', n), t("Delete"))) order({ do: "delete", name: n }, t("Profile deleted")); }, { ariaLabel: t("Delete {}", n) })))),
    row({ label: t("Factory values"), help: t("Everything goes back to automatic where the camera allows it, and to its factory value where not. The functions of this model stay as they are.") }, button(t("Reset"), async () => {
      if (await ask(t("Reset the camera?"), t("The controls of {} will go back to their factory values. Your profiles are kept.", cam.name), t("Reset"))) order({ do: "reset" }, t("Factory values restored"));
    })),
  ];
}

/// The camera of the browser that is the one of the system. Chromium adds "(046d:085e)" to the name; the rest only give the name.
function sameCamera(list, cam, all) {
  const plain = (s) => s.toLowerCase().replace(/\([0-9a-f]{4}:[0-9a-f]{4}\)/, "").replace(/[^\p{L}\p{N}]+/gu, " ").trim();
  const usb = list.filter((d) => cam.id && d.label.toLowerCase().includes(`(${cam.id})`));
  const named = list.filter((d) => plain(d.label) === plain(cam.name));
  const near = list.filter((d) => plain(d.label) && (plain(d.label).includes(plain(cam.name)) || plain(cam.name).includes(plain(d.label))));
  const nth = (+cam.key.split("/")[1] || 1) - 1;
  const found = [usb, named, near].find((l) => l.length);
  return (found && (found[nth] ?? found[0])) ?? (list.length === 1 && all.length === 1 ? list[0] : undefined);
}

function previewStop() {
  preview.turn++;
  preview.stream?.getTracks().forEach((track) => track.stop());
  preview.stream = null;
  if (preview.video) preview.video.srcObject = null;
}

/// Turns it on, or on again with another camera, size or rate.
async function previewStart(cam, all) {
  previewStop();
  const mine = preview.turn;
  const late = () => mine !== preview.turn;
  const media = navigator.mediaDevices;
  const open = (video) => media.getUserMedia({ audio: false, video });
  let first = null;
  try {
    if (!media) throw new DOMException("", "NotSupportedError");
    const list = async () => (await media.enumerateDevices()).filter((d) => d.kind === "videoinput");
    preview.list = await list();
    // Without permission the browser does not say their names: any camera has to be opened first.
    if (preview.list.length && !preview.list.some((d) => d.label)) {
      first = await open(true);
      preview.list = await list();
      first.getTracks().forEach((track) => track.stop());
    }
    if (late()) return;
    if (!preview.list.some((d) => d.deviceId === preview.device)) preview.device = (cam ? sameCamera(preview.list, cam, all)?.deviceId : preview.list[0]?.deviceId) ?? "";
    if (!preview.device) {
      preview.turn++;
      say(t("The browser does not see this camera. Choose one in the preview."), true);
      return render(true);
    }
    const [w, h] = preview.size.split("x").map(Number);
    const stream = await open({ deviceId: { exact: preview.device }, resizeMode: { ideal: "none" }, ...(w && { width: { ideal: w }, height: { ideal: h } }), ...(preview.fps && { frameRate: { ideal: +preview.fps } }) });
    if (late()) return stream.getTracks().forEach((track) => track.stop());
    preview.stream = stream;
    stream.getVideoTracks()[0].onended = () => { if (preview.stream === stream) { previewStop(); render(true); } };
    previewBox();
    preview.video.srcObject = stream;
    await preview.video.play().catch(() => {});
    previewLoop(mine);
  } catch (e) {
    first?.getTracks().forEach((track) => track.stop());
    if (late()) return;
    previewStop();
    say({
      NotAllowedError: t("The browser did not allow it. Give this page permission to use the camera."),
      NotFoundError: t("The browser does not find any camera."),
      NotReadableError: t("The camera does not start. Another program may be using it."),
      NotSupportedError: t("This browser cannot show cameras."),
    }[e.name] ?? e.message, true);
  }
  render(true);
}

/// The picture and what goes over it. Always the same nodes, so that redrawing the page does not cut it.
function previewBox() {
  if (preview.box) return preview.box;
  preview.video = el("video", { muted: true, playsInline: true, ariaLabel: t("Preview") });
  preview.guides = el("div", { className: "guides", "aria-hidden": "true" });
  preview.bars = el("canvas", { width: 128, height: 40, role: "img" });
  preview.stats = el("p", { className: "help" });
  return (preview.box = el("div", { className: "preview" }, el("div", { className: "shot" }, preview.video, preview.guides), preview.bars, preview.stats));
}

/// Counts the frames that arrive and, if asked, draws how much of the picture is dark or bright.
function previewLoop(mine) {
  const { video, bars, stats } = preview;
  const small = el("canvas", { width: 96, height: 54 }).getContext("2d", { willReadFrequently: true });
  const draw = bars.getContext("2d");
  const frames = () => video.getVideoPlaybackQuality?.().totalVideoFrames;
  let since = performance.now(), before = frames(), last = 0;
  const step = (now) => {
    if (mine !== preview.turn || !preview.stream) return;
    requestAnimationFrame(step);
    if (now - since >= 1000) {
      const rate = before === undefined ? null : ((frames() - before) * 1000) / (now - since);
      stats.textContent = video.videoWidth ? (rate === null ? t("{} × {} px", video.videoWidth, video.videoHeight) : t("{} × {} px, {} frames per second", video.videoWidth, video.videoHeight, num(Math.round(rate)))) : t("Waiting for the picture…");
      [since, before] = [now, frames()];
    }
    if (!preview.light || !video.videoWidth || now - last < 200) return;
    last = now;
    small.drawImage(video, 0, 0, 96, 54);
    const { data } = small.getImageData(0, 0, 96, 54);
    const levels = new Uint32Array(64);
    for (let i = 0; i < data.length; i += 4) levels[(0.2126 * data[i] + 0.7152 * data[i + 1] + 0.0722 * data[i + 2]) >> 2]++;
    const top = Math.max(...levels);
    draw.clearRect(0, 0, 128, 40);
    draw.fillStyle = getComputedStyle(bars).color;
    levels.forEach((n, i) => { const h = (n / top) * 40; draw.fillRect(i * 2, 40 - h, 2, h); });
    const share = (from, to) => Math.round((levels.slice(from, to).reduce((a, b) => a + b, 0) * 100) / (data.length / 4));
    bars.title = bars.ariaLabel = t("Without detail: {}% in the shadows, {}% in the lights", share(0, 2), share(62, 64));
  };
  requestAnimationFrame(step);
}

function takePhoto() {
  const { video, mirror } = preview;
  if (!video.videoWidth) return;
  const c = el("canvas", { width: video.videoWidth, height: video.videoHeight });
  const draw = c.getContext("2d");
  if (mirror) draw.setTransform(-1, 0, 0, 1, c.width, 0);
  draw.drawImage(video, 0, 0);
  c.toBlob((blob) => {
    if (!blob) return say(t("The photo could not be saved."), true);
    const url = URL.createObjectURL(blob);
    const name = `camera-${new Date().toISOString().slice(0, 19).replace(/\D/g, "-")}.png`;
    el("a", { href: url, download: name }).click();
    say(t("Exported: {}", name));
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  }, "image/png");
}

function previewCard(cam, all) {
  const start = () => previewStart(cam, all);
  const again = (key) => (v) => { preview[key] = v; preview.stream ? start() : render(true); };
  const on = !!preview.stream;
  const known = preview.list.filter((d) => d.label);
  const pick = known.length > 1 || (known.length && !preview.device) ? [line(t("Camera in the preview"), choice(t("Camera in the preview"), known.map((d) => ({ value: d.deviceId, label: d.label })), preview.device, (v) => { preview.device = v; start(); }))] : [];
  if (!on) return [
    el("p", {}, t("See the picture while you adjust the controls. Your browser will ask for permission.")),
    hint(t("The picture stays in this page: it is neither saved nor sent. It turns off when you leave.")),
    ...pick, el("div", { className: "fields" }, primary(t("Turn on the preview"), start))];
  const box = previewBox();
  box.classList.toggle("mirror", preview.mirror);
  preview.guides.hidden = !preview.guide;
  preview.bars.hidden = !preview.light;
  // What the camera says it can do. Not every browser asks it.
  const caps = preview.stream.getVideoTracks()[0]?.getCapabilities?.() ?? {};
  const sizes = [[640, 360], [640, 480], [1280, 720], [1920, 1080], [2560, 1440], [3840, 2160]].filter(([w, h]) => w <= (caps.width?.max ?? 3840) && h <= (caps.height?.max ?? 2160)).map(([w, h]) => ({ value: `${w}x${h}`, label: `${w} × ${h}` }));
  const rates = [15, 24, 30, 50, 60, 90, 120].filter((n) => n <= Math.ceil(caps.frameRate?.max ?? 60)).map((n) => ({ value: String(n), label: String(n) }));
  const usual = { value: "", label: t("Automatic") };
  const flip = (key) => (v) => { preview[key] = v; render(true); };
  return [box, ...pick,
    line(t("Resolution"), choice(t("Resolution"), [usual, ...sizes], preview.size, again("size"))),
    line(t("Frames per second"), choice(t("Frames per second"), [usual, ...rates], preview.fps, again("fps"))),
    row({ label: t("Mirror"), help: t("Only here and in the photo. Other programs see the picture as the camera sends it.") }, toggle(t("Mirror"), preview.mirror, flip("mirror"))),
    line(t("Framing grid"), toggle(t("Framing grid"), preview.guide, flip("guide"))),
    row({ label: t("Light histogram"), help: t("Dark on the left, bright on the right. If it piles up at one end, that part of the picture loses detail.") }, toggle(t("Light histogram"), preview.light, flip("light"))),
    el("div", { className: "fields" }, button(t("Save a photo"), takePhoto), button(t("Turn off the preview"), () => { previewStop(); render(true); }))];
}

document.addEventListener("visibilitychange", () => {
  if (document.hidden && preview.stream) { previewStop(); render(true); }
});

PARTS.cameras = {
  label: "Cameras", icon: "cameras", every: 3000,
  stop: previewStop,
  // Without its card, there would be no way to turn it off.
  drawn() {
    if (preview.stream && preview.box && !preview.box.isConnected) previewStop();
  },
  view({ cameras, away, controls }) {
    const cam = cameras.find((c) => c.key === preview.key) ?? cameras[0];
    const twins = (c) => (cameras.filter((o) => o.name === c.name).length > 1 ? `${c.name} (${cameras.filter((o) => o.name === c.name).indexOf(c) + 1})` : c.name);
    const pick = cameras.length > 1 ? [line(t("Camera"), choice(t("Camera"), cameras.map((c) => ({ value: c.key, label: twins(c) })), cam.key, (k) => {
      const on = !!preview.stream;
      previewStop();
      [preview.key, preview.device, preview.size, preview.fps] = [k, "", "", ""];
      on ? previewStart(cameras.find((c) => c.key === k), cameras) : render(true);
    }))] : [];
    const groups = [...new Set((cam?.controls ?? []).map((c) => c.group))];
    const cards = [card("preview", t("Preview"), 2, ...previewCard(cam, cameras))];
    if (cam?.error) cards.push(card("controls", t("Controls"), 1, el("p", { className: "bad-text" }, t(cam.error))));
    for (const g of groups) cards.push(card(g, t(g), 1, ...cam.controls.filter((c) => c.group === g).map((c) => cameraControl(cam, c))));
    if (cam?.controls.length) cards.push(card("profiles", t("Profiles and startup"), 1, ...cameraProfiles(cam)));
    if (away.length) cards.push(card("away", t("Not connected"), 1, ...away.map((c) => line(c.name, button(t("Forget"), async () => {
      if (await ask(t("Forget the camera?"), t("What is saved of {} on this computer will be deleted, with its profiles.", c.name), t("Forget"))) sendPart("cameras", { do: "forget", camera: c.key }, t("Forgotten"));
    }, { ariaLabel: t("Forget {}", c.name) })))));
    return [
      title(t("Cameras"), el("div", { className: "fields" }, ...(controls && cam ? [button(t("Read again"), () => sendPart("cameras", { do: "read" }, t("Done")), { title: t("Shows what other programs have changed") })] : []), ...arrange("cameras"))),
      ...(!controls ? [el("p", { className: "notice" }, t("macOS does not let programs change the controls of a camera. The preview does work."))]
        : !cam ? [el("p", { className: "notice" }, t("No camera is connected. When you plug one in, it appears here."))]
        : !cam.controls.length && !cam.error ? [el("p", { className: "notice" }, t("This camera does not offer any control. It happens with the ones made by programs."))] : []),
      ...pick, ...grid("cameras", controls && !cam ? cards.filter((c) => c.id !== "preview") : cards)];
  },
};
