'use strict';
// The page of the M5Stack Core2 emulator. One WebSocket carries everything: JSON text frames
// for control and state, binary frames for the display (1), audio out (2), microphone in (3),
// flash images (6), card images (7), downloads (8) and camera pictures (9). See esp-soc/src/machine/web.rs.

const $ = (id) => document.getElementById(id);
const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));
let ws = null;
let state = null;
const held = new Map();          // control id -> time until which the page's value wins over the state's
const downloads = new Map();     // request id -> { name, type }
let nextDownload = 1;

// ------------------------------------------------------------------ connection
function connect() {
  ws = new WebSocket(`${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}/ws`);
  ws.binaryType = 'arraybuffer';
  ws.onopen = () => chip('chip-link', 'connected', 'ok');
  ws.onclose = () => { chip('chip-link', 'disconnected', 'bad'); setTimeout(connect, 1000); };
  ws.onmessage = (e) => {
    if (typeof e.data === 'string') { let m; try { m = JSON.parse(e.data); } catch { return; } onText(m); }
    else onBinary(e.data);
  };
}
function send(message) { if (ws && ws.readyState === WebSocket.OPEN) ws.send(JSON.stringify(message)); }
function board(cmd) { send({ t: 'board', cmd }); }
function sendBinary(type, header, payload) {
  if (!ws || ws.readyState !== WebSocket.OPEN) return false;
  const out = new Uint8Array(1 + header.length + payload.byteLength);
  out[0] = type; out.set(header, 1); out.set(new Uint8Array(payload), 1 + header.length);
  ws.send(out);
  return true;
}
const u32le = (v) => [v & 255, (v >>> 8) & 255, (v >>> 16) & 255, (v >>> 24) & 255];
function chip(id, text, cls) { const c = $(id); c.textContent = text; c.className = 'chip' + (cls ? ' ' + cls : ''); }
function hold(id, ms = 1200) { held.set(id, performance.now() + ms); }
const isHeld = (id) => (held.get(id) || 0) > performance.now();

function onText(m) {
  switch (m.t) {
    case 'hello': $('log').textContent = ''; version = m.version || ''; setDevice(m.device || fallbackDevice(m)); break;
    case 'serial': if (m.src === 'uart0' || m.src === 'usb') lastSrc = m.src; termWrite(m.data); break;
    case 'state': state = m; onState(m); break;
    case 'log': logLine(m.msg, m.at); break;
  }
}
function onBinary(buffer) {
  const view = new DataView(buffer);
  switch (view.getUint8(0)) {
    case 1: onDisplay(buffer, view); break;
    case 2: onAudio(view); break;
    case 8: onDownload(buffer, view); break;
  }
}

// ------------------------------------------------------------------ display
const lcd = $('lcd');
const lcdCtx = lcd.getContext('2d');
let lcdImage = null;
// a monochrome glass's colours of an unlit and a lit pixel, from the description (null: show the colours as sent)
let palette = null;
function cssRgb(c) { const ctx = document.createElement('canvas').getContext('2d'); ctx.fillStyle = c; return hexRgb(ctx.fillStyle); }
function onDisplay(buffer, view) {
  const w = view.getUint16(1, true), h = view.getUint16(3, true);
  if (buffer.byteLength < 5 + w * h * 2) return;
  // a panel mounted turned: the picture is turned the same way (`screen_rotation`, clockwise)
  const rot = (dev && dev.look.screen_rotation) || 0, quarter = rot === 90 || rot === 270;
  const cw = quarter ? h : w, ch = quarter ? w : h;
  if (lcd.width !== cw || lcd.height !== ch) { lcd.width = cw; lcd.height = ch; lcdImage = null; }
  if (!lcdImage) lcdImage = lcdCtx.createImageData(cw, ch);
  const src = new Uint8Array(buffer, 5), dst = lcdImage.data;
  for (let i = 0, n = w * h; i < n; i++) {
    const x = i % w, y = (i - x) / w;
    const [X, Y] = rot === 90 ? [h - 1 - y, x] : rot === 180 ? [w - 1 - x, h - 1 - y] : rot === 270 ? [y, w - 1 - x] : [x, y];
    const o = 4 * (Y * cw + X);
    const p = src[2 * i] | (src[2 * i + 1] << 8);
    const r = p >> 11, g = (p >> 5) & 63, b = p & 31;
    if (palette) {
      const l = (r / 31 + g / 63 + b / 31) / 3, [d, w] = palette;
      dst[o] = d[0] + (w[0] - d[0]) * l; dst[o + 1] = d[1] + (w[1] - d[1]) * l; dst[o + 2] = d[2] + (w[2] - d[2]) * l; dst[o + 3] = 255;
      continue;
    }
    dst[o] = (r << 3) | (r >> 2); dst[o + 1] = (g << 2) | (g >> 4); dst[o + 2] = (b << 3) | (b >> 2); dst[o + 3] = 255;
  }
  lcdCtx.putImageData(lcdImage, 0, 0);
}

// ------------------------------------------------------------------ touch and keys
const glass = $('glass');
const fingers = new Map();       // pointer id -> finger slot (0 or 1)
function touchAt(slot, e, down) {
  const [tw, th] = dev.look.touch;
  // the pointer in the glass, turned back into the panel's own axes
  const fx = e.offsetX / glass.clientWidth, fy = e.offsetY / glass.clientHeight, rot = dev.look.screen_rotation || 0;
  const [u, v] = rot === 90 ? [fy, 1 - fx] : rot === 180 ? [1 - fx, 1 - fy] : rot === 270 ? [1 - fy, fx] : [fx, fy];
  const x = clamp(Math.floor(u * tw), 0, tw - 1);
  const y = clamp(Math.floor(v * th), 0, th - 1);
  if (slot === 0) send({ t: 'touch', x, y, down: down ? 1 : 0 });
  else board({ t: 'touch', id: slot, x, y, down });
}
glass.addEventListener('pointerdown', (e) => {
  if (!dev || !dev.look.touch) return;
  const used = [...fingers.values()];
  const slot = [0, 1].find((s) => !used.includes(s));
  if (slot === undefined) return;
  glass.setPointerCapture(e.pointerId);
  fingers.set(e.pointerId, slot);
  touchAt(slot, e, true);
  e.preventDefault();
});
glass.addEventListener('pointermove', (e) => { if (fingers.has(e.pointerId)) touchAt(fingers.get(e.pointerId), e, true); });
for (const type of ['pointerup', 'pointercancel']) {
  glass.addEventListener(type, (e) => {
    if (!fingers.has(e.pointerId)) return;
    touchAt(fingers.get(e.pointerId), e, false);
    fingers.delete(e.pointerId);
  });
}

// ------------------------------------------------------------------ the device, drawn from its description
// The emulator describes the device it runs (the hello message's `device`): the body in
// millimetres, where the screen, the keys and the lamps are, which parts it has. Nothing here
// knows a particular board.
let dev = null;
let version = '';
let GPIO_PINS = [];
const pct = (v, total) => `${(v / total * 100).toFixed(3)}%`;
function place(el, [x, y, w, h], look) {
  el.style.left = pct(x, look.width); el.style.top = pct(y, look.height); el.style.width = pct(w, look.width); el.style.height = pct(h, look.height);
}
/** The centre of rectangle `at` lies outside the body's rounded outline (a key on the rim of a
 *  round device sticks out there although its rectangle is inside the bounding box). */
function offBody([x, y, w, h], look) {
  const r = Math.min(look.corner, look.width / 2, look.height / 2);
  const cx = x + w / 2, cy = y + h / 2;
  const dx = Math.max(r - cx, cx - (look.width - r), 0), dy = Math.max(r - cy, cy - (look.height - r), 0);
  return dx * dx + dy * dy > r * r;
}
/** For an emulator that sends no description: a bare screen. */
function fallbackDevice(m) {
  const [w, h] = m.lcd && m.lcd[0] ? m.lcd : [320, 240];
  return { id: m.board, title: m.board, summary: '', parts: [], panels: [], expansion: [],
    look: { width: 54, height: 54 * h / w + 14, corner: 4, color: '#2b2d31', screen: [5, 5, 44, 44 * h / w], pixels: [w, h], touch: null, keys: [], lamps: [], ports: [], holes: [], label: '', label_at: [0, 0] } };
}
function setDevice(d) {
  dev = d;
  const look = d.look, el = $('device');
  document.title = `${d.title} — emulator`;
  $('title').textContent = d.title;
  $('title').title = [d.summary, d.chip ? `${d.chip.package}, ${d.chip.flash_mb} MB flash${d.chip.psram_mb ? `, ${d.chip.psram_mb} MB PSRAM` : ''}` : '', version ? `m5emu ${version}` : ''].filter(Boolean).join('\n');
  for (const old of el.querySelectorAll('.key, .mark, .lamp, .brand, .port, .hole')) old.remove();
  const scale = Math.min(400 / look.width, 430 / look.height);            // pixels per millimetre
  el.style.width = `${Math.round(look.width * scale)}px`;
  el.style.aspectRatio = `${look.width} / ${look.height}`;
  el.style.borderRadius = `${look.corner * scale}px`;
  el.style.setProperty('--body', look.color);
  // the glass covers the touch panel, which may reach beyond the pixels
  const [sx, sy, sw, sh] = look.screen;
  const th = look.touch && !look.screen_rotation ? sh * look.touch[1] / look.pixels[1] : sh;
  place(glass, [sx, sy, sw, th], look);
  glass.classList.toggle('touch', !!look.touch);
  place($('bezel'), look.cover || [sx - 1.1, sy - 1.1, sw + 2.2, th + 2.2], look);
  // a device without a display says pixels [0, 0]: no glass, no bezel
  const screenless = !look.pixels[0] || !look.pixels[1];
  glass.style.display = $('bezel').style.display = screenless ? 'none' : '';
  const quarter = look.screen_rotation === 90 || look.screen_rotation === 270;
  lcd.style.aspectRatio = quarter ? `${look.pixels[1]} / ${look.pixels[0]}` : `${look.pixels[0]} / ${look.pixels[1]}`;
  // the glass as the description says: its outline, how it makes light, its colours
  const round = look.screen_shape === 'round';
  glass.classList.toggle('round', round); $('bezel').classList.toggle('round', round);
  // a rectangle with rounded corners: the glass masked to them, the bezel around them
  const corner = !round && look.screen_corner ? look.screen_corner * scale : 0;
  glass.style.borderRadius = corner ? `${corner}px` : '';
  $('bezel').style.borderRadius = look.cover ? `${(look.cover_corner || 0) * scale}px` : corner ? `${corner + 1.1 * scale}px` : '';
  glass.dataset.kind = look.screen_kind || 'backlit';
  // an LED matrix draws each pixel as a round LED: the mask's cells are the glass's pixels
  glass.style.setProperty('--px-w', quarter ? look.pixels[1] : look.pixels[0]);
  glass.style.setProperty('--px-h', quarter ? look.pixels[0] : look.pixels[1]);
  palette = look.palette ? look.palette.map(cssRgb) : null;
  for (const k of look.keys) {
    if (k.kind === 'touch') {
      const mark = document.createElement('i');
      mark.className = 'mark'; mark.title = `${k.label}: a marked area of the touch panel`;
      place(mark, k.at, look); el.append(mark);
      // without a point on the panel it is a key the touch controller reports as one
      if (!k.touch) {
        mark.classList.add('key-mark');
        mark.addEventListener('pointerdown', (e) => { mark.setPointerCapture(e.pointerId); mark.classList.add('down'); board({ t: 'key', name: k.id, down: true }); });
        for (const type of ['pointerup', 'pointercancel']) mark.addEventListener(type, () => { if (mark.classList.contains('down')) { mark.classList.remove('down'); board({ t: 'key', name: k.id, down: false }); } });
      }
      continue;
    }
    if (k.kind === 'encoder') {
      // a knob or wheel: under the bezel and the glass, so that only its rim outside them takes the
      // mouse; the wheel turns it a detent per notch (down = clockwise), a click on its right half
      // turns it clockwise, on its left half counter-clockwise
      const knob = document.createElement('button');
      knob.className = 'key encoder';
      knob.title = `${k.label}: turn with the mouse wheel, or click its left / right half`;
      if (Math.abs(k.at[2] - k.at[3]) < 0.5) knob.classList.add('round');
      place(knob, k.at, look);
      knob.addEventListener('wheel', (e) => { e.preventDefault(); if (e.deltaY) board({ t: 'encoder', name: k.id, steps: e.deltaY > 0 ? 1 : -1 }); }, { passive: false });
      knob.addEventListener('pointerdown', (e) => { const r = knob.getBoundingClientRect(); board({ t: 'encoder', name: k.id, steps: e.clientX >= r.left + r.width / 2 ? 1 : -1 }); });
      el.prepend(knob);
      continue;
    }
    const key = document.createElement('button');
    const side = k.at[0] < 0 || k.at[1] < 0 || k.at[0] + k.at[2] > look.width || k.at[1] + k.at[3] > look.height || offBody(k.at, look);
    // a key under the glass (a screen that is pressed as a whole): see-through, over the picture
    const onGlass = !look.touch && k.at[0] >= sx && k.at[1] >= sy && k.at[0] + k.at[2] <= sx + sw && k.at[1] + k.at[3] <= sy + sh;
    key.className = `key${side ? ' side' : ''}${onGlass ? ' glass' : ''}`;
    key.textContent = side || onGlass ? '' : k.label;
    key.title = k.id === 'power' ? 'Power key' : `Key ${k.label}`;
    place(key, k.at, look);
    key.addEventListener('pointerdown', (e) => { key.setPointerCapture(e.pointerId); key.classList.add('down'); board({ t: 'key', name: k.id, down: true }); });
    for (const type of ['pointerup', 'pointercancel']) key.addEventListener(type, () => { if (key.classList.contains('down')) { key.classList.remove('down'); board({ t: 'key', name: k.id, down: false }); } });
    el.append(key);
  }
  for (const m of look.lamps) {
    const lamp = document.createElement('span');
    lamp.className = 'lamp'; lamp.dataset.source = m.source; lamp.dataset.color = m.color || '';
    place(lamp, m.at, look); el.append(lamp);
  }
  // connectors and openings of the enclosure: drawn and named, nothing else
  for (const p of look.ports || []) {
    const port = document.createElement('span');
    port.className = `port ${p.kind}`; port.dataset.kind = p.kind;
    port.title = `${p.label}${p.pins && p.pins.length ? ': ' + p.pins.map(([pin, name]) => `${name} G${pin}`).join(', ') : ''}`;
    if (p.color) port.style.setProperty('--port', p.color);
    place(port, p.at, look); el.append(port);
  }
  for (const h of look.holes || []) {
    const hole = document.createElement('span');
    hole.className = `hole ${h.kind} ${h.shape || 'round'}`; hole.title = h.label || h.kind;
    place(hole, h.at, look); el.append(hole);
  }
  if (look.label) {
    const brand = document.createElement('span');
    brand.className = 'brand'; brand.textContent = look.label;
    brand.style.left = pct(look.label_at[0], look.width); brand.style.top = pct(look.label_at[1], look.height);
    el.append(brand);
  }
  // controls only for the parts there are
  const has = (part) => d.parts.includes(part);
  document.querySelector('[data-tab="power"]').hidden = !has('power');
  const sensors = ['imu', 'rtc', 'env', 'light', 'mag'];
  for (const part of sensors) $(`part-${part}`).hidden = !has(part);
  $('sensors-none').hidden = sensors.some(has) || has('camera');
  $('part-speaker').hidden = !has('speaker'); $('part-mic').hidden = !has('mic');
  $('part-sd').hidden = !has('sd');
  $('part-camera').hidden = !has('camera');
  $('lcd-variant').innerHTML = d.panels.map((name) => `<option>${name}</option>`).join('');
  $('lcd-variant-field').hidden = d.panels.length < 2;
  const hints = [];
  if (look.touch) hints.push('Drag on the screen to touch.');
  const marks = look.keys.filter((k) => k.kind === 'touch').map((k) => k.label);
  if (marks.length) hints.push(`The marks under it are the ${marks.join(' / ')} buttons.`);
  if (look.keys.some((k) => k.kind === 'push')) hints.push('Keys are pressed for as long as the mouse button is held.');
  if (look.keys.some((k) => k.kind === 'encoder')) hints.push('Turn a knob with the mouse wheel over its rim, or click its left or right half.');
  hints.push('Drop a firmware image anywhere on the page to flash it.');
  $('stage-hint').textContent = hints.join(' ');
  buildGpio(d.expansion || []);
}
function hexRgb(hex) { const n = parseInt(hex.slice(1), 16); return [n >> 16, (n >> 8) & 255, n & 255]; }
$('btn-reset').addEventListener('click', () => send({ t: 'reset' }));
$('btn-pause').addEventListener('click', () => send({ t: 'run', action: state && !state.running ? 'resume' : 'pause' }));

// ------------------------------------------------------------------ console
const term = $('term');
// typed keys go to the console chosen beside the line, or to the one that printed last
let lastSrc = 'uart0';
const termSrc = () => ($('term-src').value === 'auto' ? lastSrc : $('term-src').value);
let termText = '';
let termDirty = false;
function termWrite(data) {
  // enough of a terminal for boot logs and a REPL: colours dropped, backspace and CR honoured
  data = data.replace(/\x1b\[[0-9;?]*[A-Za-z]/g, '').replace(/\r\n/g, '\n');
  for (const ch of data) {
    if (ch === '\b') { if (termText.length && termText[termText.length - 1] !== '\n') termText = termText.slice(0, -1); }
    else if (ch === '\r' || ch === '\x07') { /* ignored */ }
    else termText += ch;
  }
  if (termText.length > 300000) termText = termText.slice(-200000);
  if (!termDirty) { termDirty = true; requestAnimationFrame(termRender); }
}
function termRender() {
  termDirty = false;
  const pinned = term.scrollTop + term.clientHeight >= term.scrollHeight - 30;
  term.textContent = termText;
  if (pinned) term.scrollTop = term.scrollHeight;
}
const KEYS = { Enter: '\r', Backspace: '\x7f', Tab: '\t', Escape: '\x1b', ArrowUp: '\x1b[A', ArrowDown: '\x1b[B', ArrowRight: '\x1b[C', ArrowLeft: '\x1b[D', Delete: '\x1b[3~', Home: '\x1b[H', End: '\x1b[F' };
term.addEventListener('keydown', (e) => {
  let data = null;
  if (e.ctrlKey && !e.altKey && !e.metaKey && e.key.length === 1) {
    const k = e.key.toLowerCase();
    if (k === 'v') return;                                   // paste is handled below
    if (k === 'c' && String(getSelection())) return;         // copy a selection
    if (k >= 'a' && k <= 'z') data = String.fromCharCode(k.charCodeAt(0) - 96);
  } else if (KEYS[e.key]) data = KEYS[e.key];
  else if (e.key.length === 1 && !e.metaKey) data = e.key;
  if (data === null) return;
  e.preventDefault();
  send({ t: 'key', src: termSrc(), data });
});
term.addEventListener('paste', (e) => { e.preventDefault(); const text = e.clipboardData.getData('text'); if (text) send({ t: 'key', src: termSrc(), data: text.replace(/\r?\n/g, '\r') }); });
$('line-form').addEventListener('submit', (e) => {
  e.preventDefault();
  const eol = $('eol').value.replace('\\r', '\r').replace('\\n', '\n');
  send({ t: 'key', src: termSrc(), data: $('line').value + eol });
  $('line').value = '';
});
$('term-clear').addEventListener('click', () => { termText = ''; termRender(); });
function logLine(msg, at) { const log = $('log'); log.textContent += `${(at ? new Date(at) : new Date()).toLocaleTimeString()}  ${msg}\n`; log.scrollTop = log.scrollHeight; }

// ------------------------------------------------------------------ tabs
// The open tab is in the address (`#wifi`), so a link or a reload comes back to it.
function showTab(tab) {
  if (![...$('tabs').children].some((b) => b.dataset.tab === tab)) return;
  for (const b of $('tabs').children) b.classList.toggle('on', b.dataset.tab === tab);
  for (const p of document.querySelectorAll('.panel')) p.classList.toggle('on', p.id === `tab-${tab}`);
}
$('tabs').addEventListener('click', (e) => {
  const tab = e.target.dataset && e.target.dataset.tab;
  if (!tab) return;
  showTab(tab);
  history.replaceState(null, '', `#${tab}`);
});
window.addEventListener('hashchange', () => showTab(location.hash.slice(1)));
showTab(location.hash.slice(1));

// ------------------------------------------------------------------ state
function table(id, rows) { $(id).innerHTML = rows.map(([k, v]) => `<tr><td>${k}</td><td>${v}</td></tr>`).join(''); }
function fmtBytes(n) { return n >= 1 << 20 ? `${(n / (1 << 20)).toFixed(0)} MB` : `${(n / 1024).toFixed(0)} KB`; }

function onState(s) {
  const b = s.board || {};
  const power = b.power || {}, batt = b.battery || {};
  chip('chip-run', !s.powered ? 'powered off' : s.running ? 'running' : 'paused', !s.powered ? 'bad' : s.running ? 'ok' : 'warn');
  chip('chip-time', `${s.time.toFixed(1)} s`);
  chip('chip-speed', s.speed == null ? '—' : `${Math.round(s.speed * 100)} % of real time`, s.speed != null && s.speed < 0.9 ? 'warn' : '');
  chip('chip-wifi', s.wifi && s.wifi.ssid ? `WiFi “${s.wifi.ssid}”${s.wifi.secured ? ' 🔒' : ''}` : 'WiFi off');
  $('btn-pause').textContent = s.running ? 'Pause' : 'Resume';

  const device = $('device');
  const out = b.outputs || {};
  if (!isHeld('pw-usb')) $('pw-usb').checked = !!power.usb;
  if (!isHeld('pw-bus')) $('pw-bus').checked = !!power.bus5v;
  if (!isHeld('pw-batt')) $('pw-batt').checked = !!batt.present;
  if (!isHeld('pw-level') && batt.level != null) $('pw-level').value = Math.round(batt.level);
  $('pw-level-out').textContent = batt.level != null ? `${batt.level.toFixed(1)} %` : '—';
  const level = (v) => v >= 0.999 ? 'on' : v <= 0.001 ? 'off' : `${Math.round(v * 100)} %`;
  $('pw-title').textContent = power.chip ? `${power.chip} readings` : 'Power';
  table('pw-table', [
    ['Board', power.on ? 'on' : 'off'],
    ['Battery', batt.present ? `${(batt.mv / 1000).toFixed(3)} V, ${batt.charging ? `charging ${batt.charge_ma} mA` : batt.discharge_ma > 0 ? `discharging ${batt.discharge_ma} mA` : 'idle'}` : 'not fitted'],
    ['System load', `${power.load_ma} mA`],
    ['5 V output', power.ext5v ? 'on' : 'off'],
    ['Backlight', `${Math.round((b.backlight ?? 0) * 100)} %`],
    ...Object.entries(out).map(([name, v]) => [name[0].toUpperCase() + name.slice(1), level(v)]),
    ['Display', b.lcd ? `${b.lcd.variant}${b.lcd.supplied ? '' : ', unpowered'}${b.lcd.reset ? ', in reset' : ''}${b.lcd.sleeping ? ', asleep' : ''}${b.lcd.on ? '' : ', display off'}` : '—'],
  ]);

  device.classList.toggle('off', !s.powered);
  const backlight = s.powered ? (b.backlight ?? 1) : 0;
  // only a backlit glass is dimmed by its backlight; an OLED's picture carries its own brightness,
  // a reflective one is lit by the room, and e-paper keeps its picture without power
  const kind = dev ? dev.look.screen_kind || 'backlit' : 'backlit';
  const shade = kind === 'backlit' ? backlight : kind === 'epaper' ? 1 : s.powered ? 1 : 0;
  lcd.style.filter = `brightness(${shade.toFixed(3)})`;
  device.classList.toggle('shake', s.powered && out.vibration > 0);
  for (const lamp of device.querySelectorAll('.lamp')) {
    const source = lamp.dataset.source;
    let rgb = null, lum = 0;
    if (source.startsWith('strip:')) {
      const [, id, n] = source.split(':');
      const c = b.leds && b.leds[id] && b.leds[id][Number(n)];
      if (c && s.powered && Math.max(...c) > 0) { lum = Math.max(...c) / 255; rgb = c.map((v) => Math.round(255 * Math.sqrt(v / 255))); }
    } else {
      lum = s.powered ? (out[source] ?? 0) : 0;
      if (lum > 0.02) rgb = hexRgb(lamp.dataset.color || '#4ade80').map((v) => Math.round(v * (0.4 + 0.6 * lum)));
    }
    lamp.style.setProperty('--lum', lum);
    lamp.style.setProperty('--glow', rgb ? `rgb(${rgb.join(',')})` : 'transparent');
    lamp.style.background = rgb ? `rgb(${rgb.join(',')})` : '';
  }
  // a device without a display has no backlight or frames to speak of
  const glassless = !(dev && dev.look.pixels[0]);
  $('stage-info').innerHTML = [...(glassless || kind !== 'backlit' ? [] : [`backlight ${Math.round(backlight * 100)} %`]), ...Object.entries(out).map(([name, v]) => `${name} ${level(v)}`), ...(glassless ? [] : [`${s.frames} frames`])].map((t) => `<span>${t}</span>`).join('');

  if (b.imu) table('imu-table', [['Acceleration', b.imu.accel.map((v) => `${v.toFixed(2)} g`).join('&emsp;')], ['Rotation', b.imu.gyro.map((v) => `${v.toFixed(0)} °/s`).join('&emsp;')]]);
  if (b.camera) {
    const c = b.camera;
    table('cam-table', [['Sensor', c.chip], ['Output', c.streaming ? `${c.width} × ${c.height} ${c.format}${c.pattern ? ', test pattern' : ''}` : 'off'],
                        ['Looking at', { test: 'the test card', image: 'a picture', live: 'the webcam' }[c.source] || c.source], ['Frames on the bus', c.frames]]);
  }
  if (b.rtc != null) $('rtc-now').textContent = new Date(b.rtc * 1000).toISOString().replace('T', ' ').replace('.000Z', ' UTC');
  $('wifi-report').textContent = s.wifi && s.wifi.ssid ? (s.wifi.report || 'no traffic yet').replace(/\[emu\] /g, '') : 'no access point';
  if (s.wifi && s.wifi.ssid) {
    const w = s.wifi, at = p => p ? `${p[0].toFixed(1)}, ${p[1].toFixed(1)} m, floor ${p[2]}` : '—';
    table('world-table', [['Profile', w.profile || '—'], ['Signal', w.rssi != null ? `${Math.round(w.rssi)} dBm` : '—'], ['SNR', w.snr != null ? `${w.snr.toFixed(1)} dB` : 'fixed link'],
                          ['Data rate', w.rate_mbps != null ? `${w.rate_mbps} Mbit/s` : '—'], ['Access point', at(w.ap_at)], ['Device', at(w.device_at)]]);
  }
  if (b.sd) table('sd-table', b.sd.present ? [['Card', fmtBytes(b.sd.bytes)], ['Blocks read', b.sd.reads], ['Blocks written', b.sd.writes]] : [['Card', 'slot empty']]);
  if (b.lcd && !isHeld('lcd-variant')) $('lcd-variant').value = b.lcd.variant;

  const levels = BigInt('0x' + (s.gpio_in || '0'));
  for (const [pin] of GPIO_PINS) { const dot = $(`gpio-level-${pin}`); if (dot) dot.className = 'level' + ((levels >> BigInt(pin)) & 1n ? ' high' : ''); }
}

// ------------------------------------------------------------------ power panel
$('pw-usb').addEventListener('change', (e) => { hold('pw-usb'); board({ t: 'power', usb: e.target.checked }); });
$('pw-bus').addEventListener('change', (e) => { hold('pw-bus'); board({ t: 'power', bus5v: e.target.checked }); });
$('pw-batt').addEventListener('change', (e) => { hold('pw-batt'); board({ t: 'battery', present: e.target.checked }); });
$('pw-level').addEventListener('input', (e) => { hold('pw-level', 2000); board({ t: 'battery', level: Number(e.target.value) }); });

// ------------------------------------------------------------------ sensors
const imu = { pitch: 0, roll: 0, gyro: [0, 0, 0] };
function gravity() {
  const p = imu.pitch * Math.PI / 180, r = imu.roll * Math.PI / 180;
  return [Math.sin(r) * Math.cos(p), -Math.sin(p), Math.cos(r) * Math.cos(p)];
}
function imuSend(accel = gravity()) {
  board({ t: 'imu', accel, gyro: imu.gyro });
  $('device').style.transform = `rotateX(${clamp(imu.pitch, -55, 55)}deg) rotateY(${clamp(imu.roll, -55, 55)}deg)`;
}
for (const axis of ['pitch', 'roll']) {
  $(`imu-${axis}`).addEventListener('input', (e) => { imu[axis] = Number(e.target.value); $(`imu-${axis}-out`).textContent = `${imu[axis]}°`; imuSend(); });
}
['x', 'y', 'z'].forEach((axis, i) => {
  $(`gyro-${axis}`).addEventListener('input', (e) => { imu.gyro[i] = Number(e.target.value); $(`gyro-${axis}-out`).textContent = imu.gyro[i]; imuSend(); });
});
$('imu-flat').addEventListener('click', () => {
  imu.pitch = imu.roll = 0; imu.gyro = [0, 0, 0];
  for (const id of ['imu-pitch', 'imu-roll', 'gyro-x', 'gyro-y', 'gyro-z']) { $(id).value = 0; $(id).dispatchEvent(new Event('input')); }
});
$('imu-shake').addEventListener('click', () => {
  let n = 0;
  const timer = setInterval(() => {
    if (++n > 20) { clearInterval(timer); imuSend(); return; }
    const g = gravity();
    board({ t: 'imu', accel: g.map((v) => v + (Math.random() - 0.5) * 5), gyro: [0, 1, 2].map(() => (Math.random() - 0.5) * 600) });
  }, 30);
});
function onMotion(e) {
  const a = e.accelerationIncludingGravity, r = e.rotationRate;
  if (!a || a.x == null) return;
  board({ t: 'imu', accel: [a.x / 9.80665, a.y / 9.80665, a.z / 9.80665], gyro: r ? [r.alpha || 0, r.beta || 0, r.gamma || 0] : [0, 0, 0] });
}
$('imu-device').addEventListener('change', async (e) => {
  if (!e.target.checked) { removeEventListener('devicemotion', onMotion); imuSend(); return; }
  try {
    if (typeof DeviceMotionEvent === 'undefined') throw new Error('no motion sensors here');
    if (typeof DeviceMotionEvent.requestPermission === 'function' && await DeviceMotionEvent.requestPermission() !== 'granted') throw new Error('permission denied');
    addEventListener('devicemotion', onMotion);
  } catch (err) { e.target.checked = false; logLine(`motion sensors: ${err.message}`); }
});
$('rtc-sync').addEventListener('click', () => board({ t: 'rtc', unix: Math.floor(Date.now() / 1000) }));

// environment, light, magnetic field: each slider sends its quantity
const envUnits = { temperature: ' °C', humidity: ' %', pressure: ' hPa', gas: ' kΩ' };
for (const q of Object.keys(envUnits)) {
  $(`env-${q}`).addEventListener('input', (e) => { const v = Number(e.target.value); $(`env-${q}-out`).textContent = `${q === 'pressure' ? v.toFixed(0) : v}${envUnits[q]}`; board({ t: 'env', [q]: v }); });
}
// illuminance on a log scale: 10^slider - 1 lux, 0 .. 100 000
$('light-lux').addEventListener('input', (e) => { const lux = Math.round(10 ** Number(e.target.value) - 1); $('light-lux-out').textContent = `${lux} lx`; board({ t: 'light', lux }); });
for (const q of ['infrared', 'proximity']) {
  $(`light-${q}`).addEventListener('input', (e) => { const v = Number(e.target.value); $(`light-${q}-out`).textContent = `${Math.round(v * 100)} %`; board({ t: 'light', [q]: v }); });
}
const magField = () => ['x', 'y', 'z'].map((a) => Number($(`mag-${a}`).value));
for (const a of ['x', 'y', 'z']) {
  $(`mag-${a}`).addEventListener('input', (e) => { $(`mag-${a}-out`).textContent = e.target.value; board({ t: 'mag', field: magField() }); });
}

// ------------------------------------------------------------------ WiFi
$('wifi-apply').addEventListener('click', () => {
  send({ t: 'wifi', ssid: $('wifi-ssid').value, psk: $('wifi-psk').value, channel: Number($('wifi-chan').value) || 6, internet: $('wifi-inet').checked, profile: $('wifi-profile').value });
});
$('world-send').addEventListener('click', () => { const cmd = $('world-cmd').value.trim(); if (cmd) send({ t: 'world', cmd }); });
$('world-cmd').addEventListener('keydown', e => { if (e.key === 'Enter') $('world-send').click(); });

// ------------------------------------------------------------------ audio out
let audio = null, gain = null, playAt = 0;
function meter(id, peak) { $(id).style.width = `${Math.round(clamp(peak, 0, 1) * 100)}%`; }
$('spk-enable').addEventListener('click', () => {
  if (!audio) { audio = new AudioContext(); gain = audio.createGain(); gain.connect(audio.destination); }
  audio.resume();
  gain.gain.value = $('spk-volume').value / 100;
  $('spk-enable').textContent = 'Sound enabled';
  $('spk-enable').classList.add('active');
});
$('spk-volume').addEventListener('input', (e) => { if (gain) gain.gain.value = e.target.value / 100; });
function onAudio(view) {
  const rate = view.getUint32(1, true), channels = view.getUint8(5) || 1;
  const frames = Math.floor((view.byteLength - 6) / 2 / channels);
  if (frames <= 0) return;
  const samples = new Float32Array(frames);
  let peak = 0;
  for (let i = 0; i < frames; i++) {
    let sum = 0;
    for (let c = 0; c < channels; c++) sum += view.getInt16(6 + (i * channels + c) * 2, true);
    const v = sum / channels / 32768;
    samples[i] = v;
    if (Math.abs(v) > peak) peak = Math.abs(v);
  }
  const amplifier = !state || !state.board || state.board.speaker !== false;
  meter('spk-meter', amplifier ? peak : 0);
  $('spk-info').textContent = `${rate} Hz, ${channels === 1 ? 'mono' : 'stereo'}${amplifier ? '' : ' — amplifier shut down by the firmware'}`;
  if (!audio || !amplifier || rate < 3000 || rate > 192000) return;
  const buffer = audio.createBuffer(1, frames, rate);
  buffer.copyToChannel(samples, 0);
  const source = audio.createBufferSource();
  source.buffer = buffer;
  source.connect(gain);
  // keep a short lead; start over when we fell behind or ran far ahead
  const now = audio.currentTime;
  if (playAt < now + 0.01 || playAt > now + 0.75) playAt = now + 0.09;
  source.start(playAt);
  playAt += frames / rate;
}

// ------------------------------------------------------------------ camera
// What the camera looks at: the test card, a picture, or this computer's webcam. Pictures go
// to the board as RGBA (binary type 9): width, height, a live flag, the pixels.
let webcam = null;
function camSend(source, w, h, live) {
  const canvas = $('cam-canvas');
  canvas.width = w; canvas.height = h;
  const g = canvas.getContext('2d', { willReadFrequently: true });
  g.drawImage(source, 0, 0, w, h);
  return sendBinary(9, [...u32le(w), ...u32le(h), live ? 1 : 0], g.getImageData(0, 0, w, h).data.buffer);
}
function camFit(w, h, max = 640) { const k = Math.min(1, max / Math.max(w, h)); return [Math.max(1, Math.round(w * k)), Math.max(1, Math.round(h * k))]; }
function camStop() {
  if (!webcam) return;
  clearInterval(webcam.timer); webcam.stream.getTracks().forEach((t) => t.stop()); webcam = null;
  $('cam-webcam').textContent = 'Use webcam';
}
$('cam-test').addEventListener('click', () => { camStop(); board({ t: 'camera', source: 'test' }); });
$('cam-load').addEventListener('click', async () => {
  const f = $('cam-file').files[0];
  if (!f) return;
  camStop();
  try { const img = await createImageBitmap(f); camSend(img, ...camFit(img.width, img.height), false); logLine(`camera: showing ${f.name}`); }
  catch (e) { logLine(`camera: ${f.name} is not a picture the browser reads`); }
});
$('cam-webcam').addEventListener('click', async () => {
  if (webcam) { camStop(); board({ t: 'camera', source: 'test' }); return; }
  try {
    const stream = await navigator.mediaDevices.getUserMedia({ video: { width: 640, height: 480 }, audio: false });
    const video = document.createElement('video');
    video.srcObject = stream; video.muted = true; await video.play();
    // five frames a second: enough to aim, and what an emulated sensor gets through
    const timer = setInterval(() => { if (video.videoWidth) camSend(video, ...camFit(video.videoWidth, video.videoHeight), true); }, 200);
    webcam = { stream, timer };
    $('cam-webcam').textContent = 'Stop webcam';
  } catch (e) { logLine(`camera: no webcam (${e.message})`); }
});

// ------------------------------------------------------------------ microphone
const MIC_RATE = 16000;
let mic = null;
function micSend(floats) {
  const out = new Int16Array(floats.length);
  let peak = 0;
  for (let i = 0; i < floats.length; i++) { const v = clamp(floats[i], -1, 1); out[i] = Math.round(v * 32767); if (Math.abs(v) > peak) peak = Math.abs(v); }
  meter('mic-meter', peak);
  sendBinary(3, u32le(MIC_RATE), out.buffer);
}
function micStop() {
  if (!mic) return;
  if (mic.timer) clearInterval(mic.timer);
  if (mic.node) mic.node.disconnect();
  if (mic.stream) mic.stream.getTracks().forEach((t) => t.stop());
  if (mic.context) mic.context.close();
  mic = null;
  meter('mic-meter', 0);
  $('mic-info').textContent = 'silent';
  $('mic-stop').disabled = true;
}
$('mic-stop').addEventListener('click', micStop);
$('mic-enable').addEventListener('click', async () => {
  micStop();
  try {
    if (!navigator.mediaDevices) throw new Error('needs a page on localhost or HTTPS');
    const stream = await navigator.mediaDevices.getUserMedia({ audio: { channelCount: 1, echoCancellation: false, noiseSuppression: false, autoGainControl: false } });
    const context = new AudioContext();
    const source = context.createMediaStreamSource(stream);
    const node = context.createScriptProcessor(2048, 1, 1);
    // average the input down to 16 kHz
    const ratio = context.sampleRate / MIC_RATE;
    let phase = 0, sum = 0, count = 0;
    node.onaudioprocess = (e) => {
      const input = e.inputBuffer.getChannelData(0), out = [];
      for (let i = 0; i < input.length; i++) {
        sum += input[i]; count++; phase += 1;
        if (phase >= ratio) { phase -= ratio; out.push(sum / count); sum = 0; count = 0; }
      }
      micSend(out);
    };
    source.connect(node);
    node.connect(context.destination);            // the node only runs while connected; its output is silence
    mic = { stream, context, node };
    $('mic-info').textContent = `live, ${context.sampleRate} Hz → ${MIC_RATE} Hz`;
    $('mic-stop').disabled = false;
  } catch (err) { $('mic-info').textContent = `microphone unavailable: ${err.message}`; }
});
$('mic-tone').addEventListener('click', () => {
  micStop();
  let phase = 0;
  const chunk = MIC_RATE / 20;
  const timer = setInterval(() => {
    const out = new Float32Array(chunk);
    for (let i = 0; i < chunk; i++) { out[i] = 0.5 * Math.sin(phase); phase += 2 * Math.PI * 1000 / MIC_RATE; }
    micSend(out);
  }, 50);
  mic = { timer };
  $('mic-info').textContent = '1 kHz test tone';
  $('mic-stop').disabled = false;
});

// ------------------------------------------------------------------ storage, firmware, downloads
function flash(file, offsetText) {
  const offset = offsetText && offsetText.trim() ? Number(offsetText.trim()) : 0xffffffff;
  if (!Number.isFinite(offset) || offset < 0) { logLine(`flash offset "${offsetText}" is not a number`); return; }
  file.arrayBuffer().then((data) => {
    if (sendBinary(6, u32le(offset >>> 0), data)) logLine(`sent ${file.name} (${fmtBytes(data.byteLength)})`); else logLine('not connected');
  });
}
$('fw-flash').addEventListener('click', () => { const f = $('fw-file').files[0]; if (f) flash(f, $('fw-offset').value); });
addEventListener('dragover', (e) => { e.preventDefault(); document.body.classList.add('dragging'); });
addEventListener('dragleave', (e) => { if (!e.relatedTarget) document.body.classList.remove('dragging'); });
addEventListener('drop', (e) => {
  e.preventDefault();
  document.body.classList.remove('dragging');
  const f = e.dataTransfer.files[0];
  if (f) flash(f, '');
});
function request(what, name, type) { const id = nextDownload++; downloads.set(id, { name, type }); send({ t: 'get', what, id }); }
function save(blob, name) {
  const a = document.createElement('a');
  a.href = URL.createObjectURL(blob); a.download = name;
  document.body.append(a); a.click(); a.remove();
  setTimeout(() => URL.revokeObjectURL(a.href), 10000);
}
function onDownload(buffer, view) {
  const pending = downloads.get(view.getUint32(1, true));
  if (!pending) return;
  downloads.delete(view.getUint32(1, true));
  save(new Blob([new Uint8Array(buffer, 5)], { type: pending.type }), pending.name);
}
$('flash-save').addEventListener('click', () => request('flash', 'flash.bin', 'application/octet-stream'));
$('sd-save').addEventListener('click', () => request('sd', 'sdcard.img', 'application/octet-stream'));
$('sd-eject').addEventListener('click', () => board({ t: 'sd', action: 'eject' }));
$('sd-blank').addEventListener('click', () => board({ t: 'sd', action: 'insert', megabytes: 64 }));
$('sd-load').addEventListener('click', () => { const f = $('sd-file').files[0]; if (f) f.arrayBuffer().then((data) => sendBinary(7, [], data)); });
$('shot').addEventListener('click', () => lcd.toBlob((blob) => save(blob, `${dev ? dev.id : 'screen'}.png`), 'image/png'));
$('lcd-variant').addEventListener('change', (e) => { hold('lcd-variant'); board({ t: 'lcd', variant: e.target.value }); });

// ------------------------------------------------------------------ GPIO
function buildGpio(pins) {
  GPIO_PINS = pins;
  const body = $('gpio-table').tBodies[0];
  body.innerHTML = '';
  for (const [pin, name] of pins) {
    const row = body.insertRow();
    row.innerHTML = `<td>G${pin}</td><td>${name}</td><td><span class="level" id="gpio-level-${pin}"></span></td>` +
      `<td><button data-pin="${pin}" data-level="0">Low</button> <button data-pin="${pin}" data-level="1">High</button> <button data-pin="${pin}" data-release="1">Release</button></td>`;
  }
  // ADC1 is on GPIO 32..39
  const sliders = $('adc-sliders');
  sliders.innerHTML = '';
  for (const [pin] of pins.filter(([pin]) => pin >= 32 && pin <= 39)) {
    const label = document.createElement('label');
    label.className = 'slider';
    label.innerHTML = `G${pin} <input type="range" min="0" max="4095" value="2048"> <output>2048</output>`;
    label.querySelector('input').addEventListener('input', (e) => { label.querySelector('output').textContent = e.target.value; send({ t: 'adc', pin, raw: Number(e.target.value) }); });
    sliders.append(label);
  }
}
$('gpio-table').tBodies[0].addEventListener('click', (e) => {
  const d = e.target.dataset;
  if (!d || d.pin === undefined) return;
  if (d.release) send({ t: 'gpio', pin: Number(d.pin), release: 1 }); else send({ t: 'gpio', pin: Number(d.pin), level: Number(d.level) });
});

connect();
