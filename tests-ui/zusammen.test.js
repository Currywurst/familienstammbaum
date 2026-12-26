'use strict';
const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');
const ui = path.join(__dirname, '..', 'ui'), read = (f) => fs.readFileSync(path.join(ui, f), 'utf8');
const files = [...read('index.html').matchAll(/<script src="([^"]+)"/g)].map((m) => m[1]);

test('Alle Oberflächendateien sind eingebunden und teilen sich Namen ohne Doppelung', () => {
  assert.deepEqual([...files].sort(), fs.readdirSync(ui).filter((f) => f.endsWith('.js')).sort());
  const seen = new Map();
  for (const f of files) for (const m of read(f).matchAll(/^(?:async )?(?:const|let|class|function)\s+([\p{L}\w$]+)/gmu)) {
    assert.ok(!seen.has(m[1]), `${m[1]} steht in ${seen.get(m[1])} und ${f}`);
    seen.set(m[1], f);
  }
});
test('Alle Bilder der Oberfläche sind vorhanden', () => {
  const all = files.map(read).join('\n'), names = new Set([...all.matchAll(/'([kulta]-[a-z0-9]+)'/g)].map((m) => m[1]));
  for (const v of ['kein', 'rechteck', 'karte', 'doppelt', 'ecken', 'schatten']) names.add(`k-${v}`);
  for (const v of ['kein', 'einfach', 'ecken', 'doppelt', 'zierecken', 'zier']) names.add(`u-${v}`);
  for (const m of read('app.js').match(/const TOOLS = .*/)[0].matchAll(/\['(\w+)', '/g)) names.add(m[1]);
  for (const n of names) assert.ok(fs.existsSync(path.join(ui, 'bild', `${n}.png`)), n);
});
test('Text aus der Datenbank wird nie als HTML eingesetzt', () => {
  for (const f of files) assert.ok(!/innerHTML|outerHTML|insertAdjacentHTML|document\.write/.test(read(f)), f);
});
test('Die Dateien laden in der Reihenfolge der Seite ohne fehlende Namen', () => {
  const any = () => new Proxy(function () {}, { get: (_, k) => (k === Symbol.toPrimitive ? () => '' : any()), apply: () => any(), construct: () => any(), set: () => true });
  const box = require('node:vm').createContext({ window: {}, document: any(), localStorage: { getItem: () => null, setItem() {} }, console, setTimeout, clearTimeout });
  for (const f of files) require('node:vm').runInContext(read(f), box, { filename: f });
});
