'use strict';
// Druckt jedes Dokument mit der Webansicht des Mac in eine PDF-Datei. Chrome druckt anders und übersieht leere Blätter.
const { test, before, after } = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawn, execFile, execFileSync } = require('node:child_process');
const root = path.join(__dirname, '..');
const bin = [process.env.STAMMBAUM, 'target/debug/stammbaum', 'target/release/stammbaum'].filter(Boolean).map((p) => path.resolve(root, p)).filter((p) => fs.existsSync(p)).sort((a, b) => fs.statSync(b).mtimeMs - fs.statSync(a).mtimeMs)[0];
const swift = process.platform === 'darwin' && (() => { try { return !!execFileSync('xcrun', ['--find', 'swiftc'], { stdio: 'pipe' }); } catch { return false; } })();
const skip = process.platform !== 'darwin' ? 'nur auf dem Mac' : !swift ? 'swiftc fehlt' : !bin ? 'erst „cargo build“ ausführen' : false;

/** Fünf Generationen mit je drei Kindern: genug für mehrere Seiten und Plakate. */
function family() {
  const people = [], couples = [];
  const add = (sex, year, famc) => { people.push({ sex, year, famc }); return people.length; };
  const grow = (id, year, depth) => {
    const wife = add('F', year + 2), f = { h: id, w: wife, kids: [] };
    couples.push(f);
    const no = couples.length;
    for (let i = 0; i < 3 && depth < 5; i++) { const k = add('M', year + 25 + i * 2, no); f.kids.push(k); grow(k, year + 25 + i * 2, depth + 1); }
  };
  grow(add('M', 1800), 1800, 1);
  return ['0 HEAD', '1 CHAR UTF-8', '1 GEDC', '2 VERS 5.5',
    ...people.flatMap((p, i) => [`0 @I${i + 1}@ INDI`, `1 NAME Person${i + 1} /Muster/`, `1 SEX ${p.sex}`, '1 BIRT', `2 DATE ${(i % 28) + 1} DEC ${p.year}`, '2 PLAC Musterstadt', ...(p.famc ? [`1 FAMC @F${p.famc}@`] : [])]),
    ...couples.flatMap((f, i) => [`0 @F${i + 1}@ FAM`, `1 HUSB @I${f.h}@`, `1 WIFE @I${f.w}@`, ...f.kids.map((k) => `1 CHIL @I${k}@`)]), '0 TRLR', ''].join('\n');
}

let dir, server, url;
before(async () => {
  if (skip) return;
  dir = fs.mkdtempSync(path.join(os.tmpdir(), 'stammbaum-druck-'));
  execFileSync('xcrun', ['swiftc', path.join(__dirname, 'mac-druck.swift'), '-o', path.join(dir, 'druck')], { stdio: 'pipe' });
  fs.copyFileSync(path.join(root, 'crates/core/tests/data/fassung2.stammbaum'), path.join(dir, 'start.stammbaum'));
  fs.writeFileSync(path.join(dir, 'muster.ged'), family());
  const port = 18000 + (process.pid % 1500);
  url = `http://127.0.0.1:${port}/`;
  server = spawn(bin, ['testserver', path.join(dir, 'start.stammbaum'), path.join(root, 'ui'), String(port)], { stdio: ['ignore', 'pipe', 'inherit'] });
  await new Promise((r) => server.stdout.once('data', r));
  const r = await fetch(`${url}call`, { method: 'POST', body: JSON.stringify({ cmd: 'import_gedcom', args: { user: 'Test', source: path.join(dir, 'muster.ged'), target: path.join(dir, 'muster.stammbaum') } }) });
  assert.ok(r.ok, await r.text());
});
after(() => { server?.kill(); if (dir) fs.rmSync(dir, { recursive: true, force: true }); });

const root1 = "st.person = [...(await data()).p.values()].find((p) => p.name === 'Person1 Muster').id";
const many = (paper, landscape) => `saveOptions('desc', { ...printOptions('desc'), mode: 'many', paper: '${paper}', landscape: ${landscape} }); await go('desc')`;
const cases = {
  Ahnentafel: ["await go('anc')", 1], Nachkommentafel: ["await go('desc')", 1], Stammbaum: ["await go('baum')", 1], 'Eingerückte Liste': ["await go('odt')", 2], Verwandtschaft: ["await go('kin')", 2],
  Kalender: ["await go('cal')", 1], Familienblatt: ["await go('fgs')", 1], Liste: ["await go('list')", 2],
  Familienseite: ["await go('family'); await openPreview(); if (!document.querySelector('.fit').style.transform) throw 'nicht eingepasst'", 1],
  'Plakat A4 quer': [many('A4', true), 3], 'Plakat A4 hoch': [many('A4', false), 3], 'Plakat A5 quer': [many('A5', true), 3], 'Plakat A3 hoch': [many('A3', false), 2],
};
test('Mac: jedes Dokument druckt genau seine Blätter, keines leer', { skip, concurrency: 4 }, async (t) => {
  await Promise.all(Object.entries(cases).map(([name, [js, least]], i) => t.test(name, async () => {
    const out = await new Promise((done) => execFile(path.join(dir, 'druck'), [url, `${root1}; ${js}`, path.join(dir, `${i}.pdf`)], (e, o) => done({ code: e?.code ?? 0, text: o.trim() })));
    assert.equal(out.code, 0, `${name}: ${out.text}`);
    assert.ok(Number(out.text.split(' ')[0]) >= least, `${name}: ${out.text}`);
  })));
});
