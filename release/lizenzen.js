'use strict';
// Sammelt die Lizenztexte aller mitgelieferten Rust-Bausteine. Aufruf: node release/lizenzen.js <Zielsystem>... > release/LIZENZEN.txt
const { execFileSync } = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path');
const targets = process.argv.slice(2);
if (!targets.length) throw new Error('Zielsystem fehlt');
const texts = new Map(), list = new Map();
for (const target of targets) {
  const meta = JSON.parse(execFileSync('cargo', ['metadata', '--format-version', '1', '--locked', '--filter-platform', target], { maxBuffer: 1 << 28, stdio: ['ignore', 'pipe', 'inherit'] }));
  const byId = new Map(meta.packages.map((p) => [p.id, p])), nodes = new Map(meta.resolve.nodes.map((n) => [n.id, n]));
  const open = [meta.packages.find((p) => p.name === 'stammbaum-app').id], seen = new Set(open);
  while (open.length) {
    const id = open.pop(), p = byId.get(id);
    if (p.source) {
      const key = `${p.name} ${p.version}`, dir = path.dirname(p.manifest_path);
      if (!p.license && !p.license_file) throw new Error(`${key} hat keine Lizenzangabe`);
      list.set(key, p.license || 'siehe Text');
      for (const f of fs.readdirSync(dir).filter((f) => /^(licen[sc]e|copying|copyright|notice|unlicense)/i.test(f) && fs.statSync(path.join(dir, f)).isFile())) {
        const text = fs.readFileSync(path.join(dir, f), 'utf8').replace(/\r\n/g, '\n').trim();
        texts.set(text, (texts.get(text) || new Set()).add(key));
      }
    }
    // Reine Bau- und Testhilfen landen nicht im Programm.
    for (const d of nodes.get(id).deps) if (d.dep_kinds.some((k) => k.kind === null) && !seen.has(d.pkg)) { seen.add(d.pkg); open.push(d.pkg); }
  }
}
const line = '-'.repeat(78);
console.log(`Familienstammbaum steht unter der MIT-Lizenz (LICENSE).\nEs enthält diese freien Bausteine anderer. Ihr Quelltext liegt unter https://crates.io/crates/<Name>.\n\n${[...list].sort().map(([k, v]) => `${k}: ${v}`).join('\n')}\n`);
for (const [text, who] of texts) console.log(`${line}\n${[...who].sort().join(', ')}\n${line}\n${text}\n`);
