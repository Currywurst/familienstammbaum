'use strict';
// Prüft die KI-Anbindung eines gebauten Programms. Aufruf: node release/ki.js <programm> <ki.json>
const { spawn } = require('node:child_process');
const [exe, config] = process.argv.slice(2);
const p = spawn(exe, ['--mcp', config], { stdio: ['pipe', 'pipe', 'inherit'] });
const ask = (id, method, params) => p.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', id, method, params })}\n`);
const late = setTimeout(() => { console.error('Keine Antwort'); p.kill(); process.exit(1); }, 30000);
let text = '';
p.stdout.on('data', (d) => { text += d; });
p.on('error', (e) => { console.error(e); process.exit(1); });
p.on('close', (code) => {
  clearTimeout(late);
  const a = text.trim().split('\n').map((l) => JSON.parse(l)), r = a[1]?.result;
  if (code || a[0]?.result?.serverInfo?.name !== 'familienstammbaum' || r?.isError !== false || !(JSON.parse(r.content[0].text).personen > 0)) { console.error(code, text); process.exit(1); }
  console.log('KI-Anbindung antwortet,', JSON.parse(r.content[0].text).personen, 'Personen');
});
ask(1, 'initialize', { protocolVersion: '2025-11-25', capabilities: {}, clientInfo: { name: 'pruefung', version: '1' } });
ask(2, 'tools/call', { name: 'ueberblick', arguments: {} });
p.stdin.end();
