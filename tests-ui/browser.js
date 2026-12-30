'use strict';
// Steuert einen Chrome ohne Fenster über dessen Fernsteuerung. Keine Zusatzpakete nötig.
const { spawn } = require('node:child_process');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');

/** Pfad eines vorhandenen Chrome oder null. `CHROME` geht vor. */
function chrome() {
  const cache = path.join(os.homedir(), 'Library/Caches/ms-playwright'), found = fs.existsSync(cache) ? fs.readdirSync(cache).filter((d) => d.startsWith('chromium_headless_shell')).sort().reverse().flatMap((d) => fs.readdirSync(path.join(cache, d)).map((x) => path.join(cache, d, x))).flatMap((d) => (fs.existsSync(d) && fs.statSync(d).isDirectory() ? ['chrome-headless-shell', 'headless_shell'].map((n) => path.join(d, n)) : [])) : [];
  return [process.env.CHROME, ...found, 'C:/Program Files/Google/Chrome/Application/chrome.exe', '/usr/bin/google-chrome', '/usr/bin/chromium', '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome'].find((p) => p && fs.existsSync(p)) || null;
}
async function open(url, size) {
  // Auf langsamen Rechnern kommt Chrome manchmal nicht hoch; ein zweiter Anlauf genügt dann.
  try { return await start(url, size); } catch (e) { console.error(`Chrome, zweiter Anlauf: ${e.message}`); return start(url, size); }
}
async function start(url, { width = 1440, height = 900 } = {}) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'stammbaum-chrome-'));
  const p = spawn(chrome(), ['--headless=new', '--remote-debugging-port=0', `--user-data-dir=${dir}`, `--window-size=${width},${height}`, '--no-first-run', '--no-default-browser-check', '--disable-background-networking', 'about:blank'], { stdio: ['ignore', 'ignore', 'pipe'] });
  const gone = new Promise((r) => { p.on('exit', r); p.on('error', r); });
  const end = async () => { p.kill('SIGKILL'); await gone;
    // Hilfsprozesse von Chrome schreiben manchmal noch kurz weiter. Ein Rest im Zwischenordner ist kein Testfehler.
    try { fs.rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 }); } catch (e) { console.error(`Zwischenordner bleibt liegen: ${e.message}`); }
  };
  try { return await connect(p, gone, end, url, width, height); } catch (e) { await end(); throw e; }
}
async function connect(p, gone, end, url, width, height) {
  const ws = await new Promise((ok, no) => { let t = ''; const late = setTimeout(() => no(new Error(`Chrome antwortet nicht: ${t}`)), 45000); p.stderr.on('data', (d) => { t += d; const m = /ws:\/\/127\.0\.0\.1:(\d+)/.exec(t); if (m) { clearTimeout(late); ok(m[1]); } }); p.on('error', no); gone.then(() => { clearTimeout(late); no(new Error(`Chrome hat sich beendet: ${t}`)); }); });
  const tab = await (await fetch(`http://127.0.0.1:${ws}/json/new?${encodeURIComponent('about:blank')}`, { method: 'PUT' })).json();
  const s = new WebSocket(tab.webSocketDebuggerUrl);
  await new Promise((ok, no) => { s.addEventListener('open', ok); s.addEventListener('error', () => no(new Error('Verbindung zu Chrome scheitert'))); });
  let n = 0;
  const open_ = new Map(), errors = [], load = [];
  let lost = false;
  s.addEventListener('close', () => { lost = true; for (const [, no] of open_.values()) no(new Error('Verbindung zu Chrome verloren')); open_.clear(); load.splice(0).forEach((f) => f()); });
  s.addEventListener('message', (e) => {
    const m = JSON.parse(e.data);
    if (m.id) { const [ok, no] = open_.get(m.id); open_.delete(m.id); if (m.error) no(new Error(m.error.message)); else ok(m.result); }
    if (m.method === 'Runtime.exceptionThrown') errors.push(m.params.exceptionDetails.exception?.description || m.params.exceptionDetails.text);
    if (m.method === 'Page.loadEventFired') load.splice(0).forEach((f) => f());
  });
  const send = (method, params = {}) => new Promise((ok, no) => { if (lost) { no(new Error('Verbindung zu Chrome verloren')); return; } n += 1; open_.set(n, [ok, no]); s.send(JSON.stringify({ id: n, method, params })); });
  await send('Runtime.enable'); await send('Page.enable');
  // Ohne Fenster gilt die Seite sonst als inaktiv, Felder melden dann keinen Fokus.
  await send('Emulation.setFocusEmulationEnabled', { enabled: true });
  await send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: false });
  const go = async (to) => { const done = new Promise((r) => load.push(r)); await send('Page.navigate', { url: to }); await done; };
  await go(url);
  return {
    errors, go, send,
    /** Führt `f` in der Seite aus; Zeichenketten gelten als Ausdruck. */
    async run(f, ...args) {
      let late;
      const slow = new Promise((_, no) => { late = setTimeout(() => no(new Error(`Seite antwortet nach 40 s nicht: ${String(f).slice(0, 120)}`)), 40000); });
      const r = await Promise.race([slow, send('Runtime.evaluate', { expression: typeof f === 'string' ? f : `(${f})(...${JSON.stringify(args)})`, awaitPromise: true, returnByValue: true, userGesture: true })]).finally(() => clearTimeout(late));
      if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || String(r.exceptionDetails.exception?.value));
      return r.result.value;
    },
    async shot(file) { fs.writeFileSync(file, Buffer.from((await send('Page.captureScreenshot', { format: 'png' })).data, 'base64')); },
    async pdf(file) { fs.writeFileSync(file, Buffer.from((await send('Page.printToPDF', { preferCSSPageSize: true, printBackground: true })).data, 'base64')); },
    async key(key, mods = 0) { for (const type of ['keyDown', 'keyUp']) await send('Input.dispatchKeyEvent', { type, key, modifiers: mods, ...(key.length === 1 && !mods && type === 'keyDown' ? { text: key } : {}), ...(key === 'Enter' && type === 'keyDown' ? { text: '\r', windowsVirtualKeyCode: 13 } : {}), ...(key === 'Tab' ? { windowsVirtualKeyCode: 9 } : {}) }); },
    async type(text) { await send('Input.insertText', { text }); },
    async close() { s.close(); await end(); },
  };
}
module.exports = { chrome, open };
