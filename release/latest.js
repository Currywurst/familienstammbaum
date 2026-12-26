'use strict';
// Schreibt latest.json, die Datei, nach der das Programm beim Start fragt.
// Aufruf: node release/latest.js <ordner> <besitzer/projekt> <version> <notizen.md>
const fs = require('node:fs');
const path = require('node:path');
const [dir, repo, version, notes] = process.argv.slice(2);
const files = fs.readdirSync(dir);
const entry = (end) => {
  const found = files.filter((f) => f.endsWith(end));
  if (found.length !== 1) throw new Error(`Erwartet genau eine Datei *${end}, gefunden: ${found.length}`);
  const signature = fs.readFileSync(path.join(dir, `${found[0]}.sig`), 'utf8').trim();
  if (!signature) throw new Error(`Signatur zu ${found[0]} ist leer`);
  return { signature, url: `https://github.com/${repo}/releases/download/v${version}/${encodeURIComponent(found[0])}` };
};
const mac = entry('.app.tar.gz'), win = entry('-setup.exe');
const out = { version, notes: fs.readFileSync(notes, 'utf8').trim(), pub_date: new Date().toISOString(), platforms: { 'darwin-aarch64': mac, 'darwin-x86_64': mac, 'windows-x86_64': win } };
fs.writeFileSync(path.join(dir, 'latest.json'), `${JSON.stringify(out, null, 2)}\n`);
