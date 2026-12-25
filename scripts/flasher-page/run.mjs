// The MicroStation Flasher, the web page that installs that firmware over Web Serial, against
// emulated boards: the page as it is, in headless Chrome, with `serial.js` for its port.
//
//   node scripts/flasher-page/run.mjs --page DIR [--bin M5EMU] [--chrome BIN] [--out DIR] [DEVICE...]
//
// DIR is the page's own directory (web/flash/public of its project). For each board of BOARDS an
// erased one starts; the page connects, installs the release that the board's proof runs
// (firmware.toml) after erasing everything, and restarts the board. The check then reads the
// emulator's flash file: it must hold the image, and the board must have started it and drawn.
// The page's GitHub is played by this script: one release, made of those files, from
// $M5EMU_FIRMWARE_DIR. Nothing goes to the network, and no serial port of the computer is opened.
import { spawn } from 'node:child_process';
import crypto from 'node:crypto';
import fs from 'node:fs';
import http from 'node:http';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(HERE, '../..');
const TAG = 'v0.5.0';
// device, the page's id of the board, its firmware
const BOARDS = [
  { device: 'core2-v1.3', id: 'core2-v13', file: 'm5stack/core2/core2-v13-0.5.0-full.bin' },
  { device: 'cores3', id: 'cores3', file: 'm5stack/cores3/cores3-0.5.0-full.bin' },
  { device: 'tab5-p4x', id: 'tab5-p4x', file: 'm5stack/tab5/tab5-p4x-0.5.0-full.bin' },
];
const TYPES = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript', '.css': 'text/css', '.svg': 'image/svg+xml' };

const opt = { bin: path.join(ROOT, 'target/release/m5emu'), out: path.join(ROOT, 'target/flasher-page'), chrome: process.env.CHROME || 'chromium', page: null };
const only = [];
for (let i = 2; i < process.argv.length; i++) {
  const name = process.argv[i].replace(/^--/, '');
  if (name === process.argv[i]) only.push(name);
  else if (name in opt) opt[name] = process.argv[++i];
  else throw new Error(`unknown option --${name}`);
}
if (!opt.page) throw new Error('--page DIR: the page\'s public directory');
const firmware = process.env.M5EMU_FIRMWARE_DIR || path.join(ROOT, 'firmware');
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function until(what, ms, check) {
  const end = Date.now() + ms;
  for (;;) {
    const v = await check();
    if (v) return v;
    if (Date.now() > end) throw new Error(`${what}: not within ${ms / 1000} s`);
    await sleep(200);
  }
}

/** The page, its releases, and its way to the emulator's port, which only takes its own origin. */
async function serve(files, emulator) {
  const sums = Object.entries(files).map(([n, b]) => `${crypto.createHash('sha256').update(b).digest('hex')}  ${n}\n`).join('');
  const assets = { ...files, 'checksums.txt': Buffer.from(sums) };
  const releases = [{ tag_name: TAG, prerelease: false, published_at: '2026-01-01T00:00:00Z', assets: Object.entries(assets).map(([name, b]) => ({ name, size: b.length })) }];
  const server = http.createServer((req, res) => {
    const at = new URL(req.url, 'http://x').pathname;
    const send = (type, body) => { res.writeHead(200, { 'content-type': type, 'content-length': body.length }); res.end(body); };
    if (at === '/api/releases') return send('application/json', Buffer.from(JSON.stringify(releases)));
    if (at.startsWith(`/fw/${TAG}/`) && assets[at.slice(TAG.length + 5)]) return send('application/octet-stream', assets[at.slice(TAG.length + 5)]);
    const file = path.resolve(opt.page, '.' + (at === '/' ? '/index.html' : decodeURIComponent(at)));
    if (file.startsWith(path.resolve(opt.page) + path.sep) && fs.existsSync(file) && fs.statSync(file).isFile()) {
      return send(TYPES[path.extname(file)] || 'application/octet-stream', fs.readFileSync(file));
    }
    res.writeHead(404).end();
  });
  server.on('upgrade', (req, socket, head) => {
    const to = net.connect(emulator, '127.0.0.1', () => {
      const lines = [`GET ${req.url} HTTP/1.1`, `Host: 127.0.0.1:${emulator}`];
      for (const h of ['upgrade', 'connection', 'sec-websocket-key', 'sec-websocket-version']) lines.push(`${h}: ${req.headers[h]}`);
      to.write(lines.join('\r\n') + '\r\n\r\n');
      to.write(head);
      socket.pipe(to).pipe(socket);
    });
    to.on('error', () => socket.destroy());
    socket.on('error', () => to.destroy());
  });
  await new Promise((r) => server.listen(0, '127.0.0.1', r));
  return { url: `http://127.0.0.1:${server.address().port}`, close: () => { server.closeAllConnections(); server.close(); } };
}

/** Headless Chrome over the DevTools protocol's pipe, one page. */
async function chrome(script) {
  const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'flasher-page-'));
  const proc = spawn(opt.chrome, ['--headless=new', '--no-sandbox', '--disable-gpu', '--no-first-run', '--remote-debugging-pipe', `--user-data-dir=${profile}`, 'about:blank'],
    { stdio: ['ignore', 'ignore', 'pipe', 'pipe', 'pipe'] });
  let stderr = '';
  proc.stderr.on('data', (d) => { stderr += d; });
  const gone = new Promise((_, no) => { proc.on('error', no); proc.on('exit', () => no(new Error(`Chrome ended: ${stderr.slice(-800)}`))); });
  gone.catch(() => {});
  const waiting = new Map();
  let [next, buffer, session] = [1, '', undefined];
  proc.stdio[4].on('data', (d) => {
    buffer += d;
    for (let at; (at = buffer.indexOf('\0')) >= 0; buffer = buffer.slice(at + 1)) {
      const m = JSON.parse(buffer.slice(0, at));
      const w = waiting.get(m.id);
      waiting.delete(m.id);
      if (w) (m.error ? w.no(new Error(m.error.message)) : w.yes(m.result));
    }
  });
  const send = (method, params = {}) => Promise.race([gone, new Promise((yes, no) => {
    waiting.set(next, { yes, no });
    proc.stdio[3].write(JSON.stringify({ id: next++, method, params, sessionId: session }) + '\0');
  })]);
  const { targetId } = await send('Target.createTarget', { url: 'about:blank' });
  session = (await send('Target.attachToTarget', { targetId, flatten: true })).sessionId;
  await send('Page.enable');
  await send('Emulation.setDeviceMetricsOverride', { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });
  await send('Page.addScriptToEvaluateOnNewDocument', { source: script });
  return {
    goto: (url) => send('Page.navigate', { url }),
    async eval(expression) {
      const r = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true });
      if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text);
      return r.result.value;
    },
    async shot(file) { fs.writeFileSync(file, Buffer.from((await send('Page.captureScreenshot', { format: 'png' })).data, 'base64')); },
    async close() { proc.kill(); await gone.catch(() => {}); fs.rmSync(profile, { recursive: true, force: true }); },
  };
}

async function freePort() {
  const s = net.createServer();
  await new Promise((r) => s.listen(0, '127.0.0.1', r));
  const { port } = s.address();
  await new Promise((r) => s.close(r));
  return port;
}

async function install(board) {
  const image = fs.readFileSync(path.join(firmware, board.file));
  const out = path.join(opt.out, board.device);
  fs.rmSync(out, { recursive: true, force: true });
  fs.mkdirSync(out, { recursive: true });
  const [port, flash] = [await freePort(), path.join(out, 'flash.bin')];
  const [console_, errors] = ['live.out', 'live.err'].map((n) => path.join(out, n));
  const emulator = spawn(opt.bin, ['--device', board.device, '--port', String(port), '--no-internet', '--seconds', '1800', '--flash', flash],
    { stdio: ['ignore', fs.openSync(console_, 'w'), fs.openSync(errors, 'w')] });
  let [server, browser] = [];
  try {
    const api = (p) => fetch(`http://127.0.0.1:${port}/api/${p}`);
    // (there is none until the machine runs)
    const described = await until('the emulator', 30000, () => api('device').then((r) => r.json()).then((d) => d.device).catch(() => null));
    const usb = described.usb.filter((u) => u.kind !== 'otg');
    server = await serve({ [`${board.id}-${TAG.slice(1)}-full.bin`]: image }, port);
    const ports = usb.map((u) => ({ url: `${server.url.replace('http', 'ws')}/api/serial?port=${u.port}`, vid: u.vid, pid: u.pid }));
    browser = await chrome(`window.m5emuSerial = ${JSON.stringify({ ports })};\n${fs.readFileSync(path.join(HERE, 'serial.js'), 'utf8')}`);
    const $ = (id) => `document.getElementById('${id}')`;
    // an error the page shows ends the wait
    const shows = (what, ms, expression) => until(what, ms, async () => {
      const banner = await browser.eval(`${$('banner')} && !${$('banner')}.hidden ? ${$('banner-title')}.textContent + ': ' + ${$('banner-body')}.textContent : ''`);
      if (banner) throw new Error(`the page says: ${banner}`);
      return browser.eval(`!!(${expression})`);
    });
    const began = Date.now();
    let again = 0;
    try {
      await browser.goto(server.url);
      await shows('the page', 20000, `document.readyState === 'complete' && document.querySelector('#rows tr:not(.skeleton)')`);
      // The ESP32's ROM loses most of the sync requests by itself (crates/soc/esp32/README.md), so
      // the page may ask its user to connect again; the result says how often.
      for (;; again++) {
        await browser.eval(`${$('connect')}.click()`);
        try { await shows('the connection', 120000, `!${$('device-info')}.hidden`); break; } catch (e) {
          if (again === 5 || !/did not answer/.test(e.message)) throw e;
        }
      }
      // the page asks which board it is, unless it proposes one
      await sleep(500);
      if (await browser.eval(`${$('picker')}.open`)) await browser.eval(`${$(`pick-${board.id}`)}.click()`);
      await shows('the board chosen', 5000, `${$('board')}.dataset.id === '${board.id}'`);
      await browser.eval(`document.querySelector('input[name="mode"][value="erase"]').click()`);
      await browser.shot(path.join(out, 'connected.png'));
      await shows('Install', 5000, `!${$('install')}.disabled`);
      await browser.eval(`${$('install')}.click()`);
      await shows('the end of the install', 900000, `!${$('done')}.hidden`);
    } finally {
      await browser.shot(path.join(out, 'end.png')).catch(() => {});
      fs.writeFileSync(path.join(out, 'page.log'), await browser.eval(`[...${$('log')}.children].map((l) => l.textContent).join('\\n')`).catch(() => ''));
    }
    const took = Math.round((Date.now() - began) / 1000);
    const text = () => fs.readFileSync(console_, 'latin1');
    await until('the start of the firmware', 30000, () => /SPI_FAST_FLASH_BOOT/.test(text().slice(text().lastIndexOf('rst:0x'))));
    // m5emu writes the file every few seconds; the firmware's own data lies behind the image or in
    // its partitions, which the image leaves erased
    const wrong = () => { const got = fs.readFileSync(flash); for (let i = 0; i < image.length; i++) if (image[i] !== 0xff && got[i] !== image[i]) return i; return -1; };
    await until('the image in the flash', 20000, () => fs.existsSync(flash) && wrong() < 0);
    await sleep(8000);
    const screen = Buffer.from(await (await api('screenshot.bmp')).arrayBuffer());
    fs.writeFileSync(path.join(out, 'screen.bmp'), screen);
    if (new Set(screen.subarray(54)).size < 4) throw new Error('the screen is blank');
    return `installed in ${took} s${again ? `, connected on try ${again + 1}` : ''}`;
  } finally {
    if (browser) await browser.close();
    if (server) server.close();
    emulator.kill();
  }
}

let failed = 0;
for (const board of BOARDS.filter((b) => !only.length || only.includes(b.device))) {
  try { console.log(`  pass  ${board.device}: ${await install(board)}`); } catch (e) { failed++; console.log(`  FAIL  ${board.device}: ${e.message} (${path.join(opt.out, board.device)})`); }
}
process.exit(failed ? 1 : 0);
