'use strict';
const test = require('node:test');
const assert = require('node:assert');
const d = require('../ui/druck.js');
const b = require('../ui/berichte.js');
const { Bestand } = require('../ui/daten.js');
const { gross } = require('./bestand.js');

// Breite je Zeichen wie Arial im Mittel: genügt, um Umbruch und Überlauf zu prüfen.
const width = (s, st) => String(s).length * st.s * (st.b ? 0.58 : 0.52);
const db = gross(400);
const opt = (kind, more) => ({ ...b.DEFAULTS[kind], ...more });
const ctx = { person: 1, couple: 1, group: [1, 2, 3, 4, 5, 6, 7, 8] };
const texts = (r) => r.pages.flatMap((p) => p.prims || []).filter((x) => x.t === 'text');

test('Tafeln: kein Kästchen überlappt ein anderes, in keinem Format', () => {
  for (const kind of ['anc', 'desc']) for (const layout of kind === 'anc' ? ['enger', 'perfekt', 'gedrängt'] : ['automatisch', 'horizontal', 'einspaltig']) for (const link of ['abgetrennt', 'angrenzend']) for (const same of [false, true]) {
    const o = opt(kind, { layout, link, same, gens: 6, siblings: true, narrow: same, items: ['birth', 'death', 'marriage', 'occupation', 'picture'] });
    const t = d.layout(kind, d.boxesOf(kind, db, kind === 'anc' ? 390 : 1, o), o, width);
    assert.ok(t.boxes.length > 5);
    for (let i = 0; i < t.boxes.length; i++) {
      const x = t.boxes[i];
      assert.ok(Number.isFinite(x.x + x.y + x.w + x.h) && x.x >= -0.01 && x.y >= -0.01 && x.x + x.w <= t.w + 0.01 && x.y + x.h <= t.h + 0.01, `${kind} ${layout} ${link} außerhalb`);
      for (let j = i + 1; j < t.boxes.length; j++) {
        const y = t.boxes[j], hit = x.x < y.x + y.w - 0.01 && y.x < x.x + x.w - 0.01 && x.y < y.y + y.h - 0.01 && y.y < x.y + x.h - 0.01;
        assert.ok(!hit, `${kind} ${layout} ${link} ${same}: ${x.name} über ${y.name}`);
      }
    }
  }
});
test('Nachkommentafel: Ehepartner daneben, Kinder darunter, jede Ehe mit eigener Linie', () => {
  const { klein } = require('./bestand.js');
  const x = klein([[1, 'A X', 'M'], [2, 'B Y', 'W'], [3, 'C Z', 'W'], [4, 'K1 X', 'M'], [5, 'K2 X', 'M'], [6, 'K3 X', 'W'], [7, 'K4 X', 'W']], [[1, 1, 2, '1900', [4, 5]], [2, 1, 3, '1910', [6]], [3, 1, null, '', [7]]]);
  for (const layout of ['automatisch', 'horizontal', 'einspaltig']) {
    const o = opt('desc', { layout, gens: 3 }), t = d.layout('desc', d.boxesOf('desc', x, 1, o), o, width), at = Object.fromEntries(t.boxes.map((k) => [k.id, k]));
    assert.equal(t.boxes.length, 7);
    assert.ok(at[1].y === at[2].y && at[2].y === at[3].y && at[1].x < at[2].x && at[2].x < at[3].x);
    for (const k of [4, 5, 6, 7]) assert.ok(at[k].y > at[1].y + at[1].h);
    // Jede Linie endet oben oder links an einem Kind oder verbindet Eheleute; keine läuft durch ein fremdes Kästchen.
    for (const l of t.links) for (let i = 1; i < l.length; i++) for (const k of t.boxes) {
      const [x0, x1] = [l[i - 1][0], l[i][0]].sort((p, q) => p - q), [y0, y1] = [l[i - 1][1], l[i][1]].sort((p, q) => p - q);
      assert.ok(!(x1 > k.x + 0.5 && x0 < k.x + k.w - 0.5 && y1 > k.y + 0.5 && y0 < k.y + k.h - 0.5), `${layout}: Linie durch ${k.name}`);
    }
  }
});
test('Tafeln: jedes Kästchen liegt auf wenigstens einer Seite, eine Seite heißt eine Seite', () => {
  for (const kind of ['anc', 'desc']) {
    const o = opt(kind, { gens: 8, mode: 'many', size: 100 });
    const r = b.report(kind, db, { person: kind === 'anc' ? 390 : 1 }, o, width);
    for (const k of r.tree.boxes) assert.ok(r.pages.some(({ tile }) => d.touches(k, tile)));
    assert.ok(r.pages.length > 1);
    assert.equal(b.report(kind, db, { person: 1 }, opt(kind, { gens: 8, mode: 'one' }), width).pages.length, 1);
  }
});
test('Ahnentafel: leere Zweige, Wiederholung, Geschwister', () => {
  const n = (o, id = 1, x = db) => { const p = opt('anc', o); return d.layout('anc', d.boxesOf('anc', x, id, p), p, width).boxes.length; };
  assert.equal(n({ gens: 3 }), 1);
  assert.equal(n({ gens: 3, empty: true }), 7);
  assert.equal(n({ gens: 1 }, 390), 1);
  // Vater und Mutter sind Geschwister: die Großeltern stehen einmal oder zweimal da.
  const { klein } = require('./bestand.js');
  const x = klein([[1, 'Opa X', 'M'], [2, 'Oma X', 'W'], [3, 'Va X', 'M'], [4, 'Mu X', 'W'], [5, 'Ich X', 'M'], [6, 'Bru X', 'M']], [[1, 1, 2, '', [3, 4]], [2, 3, 4, '', [5, 6]]]);
  assert.equal(n({ gens: 3 }, 5, x), 7);
  // Geschwister stehen im Kästchen des Probanden, davor oder danach nach der Reihenfolge der Geburt.
  assert.equal(n({ gens: 3, siblings: true }, 5, x), 7);
  assert.deepEqual([5, 6].map((i) => d.boxesOf('anc', x, i, opt('anc', {})).sibs), [[[], ['Bru X']], [['Ich X'], []]]);
  const texts = d.boxesOf('anc', x, 5, opt('anc', { gens: 4, repeat: false }));
  assert.deepEqual(texts.kids[1].kids.map((k) => k.lines), [['bereits angegeben'], ['bereits angegeben']]);
});
test('Ahnentafel Abgetrennt: Stufen, Vater über und Mutter unter dem Kind, Linien frei', () => {
  for (const layout of ['enger', 'perfekt', 'gedrängt']) for (const id of [390, 377, 350]) {
    const o = opt('anc', { layout, gens: 7 }), root = d.boxesOf('anc', db, id, o), t = d.layout('anc', root, o, width);
    let pairs = 0;
    const walk = (k) => k.kids.forEach((p) => {
      pairs++;
      assert.equal(p.x, k.x + d.BOX.step);
      assert.ok(p.side ? p.y >= k.y + k.h : p.y + p.h <= k.y, `${layout} ${p.name}`);
      walk(p);
    });
    walk(root);
    assert.ok(pairs > 5 && t.links.length === pairs);
    // Die Linie eines Kindes läuft durch kein fremdes Kästchen.
    for (const l of t.links) for (const k of t.boxes) {
      const [y0, y1] = [l[0][1], l[1][1]].sort((p, q) => p - q), hit = l[0][0] > k.x + 0.5 && l[0][0] < k.x + k.w - 0.5 && y1 > k.y + 0.5 && y0 < k.y + k.h - 0.5;
      assert.ok(!hit, `${layout}: Linie durch ${k.name}`);
    }
  }
});
test('Jahre einer Person, ungenaue Angaben behalten ihren Zusatz', () => {
  const { klein } = require('./bestand.js');
  const x = klein([[1, 'A X', 'M', '1931-12-05', '2012-02-22'], [2, 'B X', 'M', '~1890'], [3, 'C X', 'M', '', '1700/1799'], [4, 'D X', 'M', '?', '?'], [5, 'E X', 'M', '0000-11-18']]);
  const years = (i) => x.lines(x.p.get(i), { items: ['years'], labels: 'kurz' });
  assert.deepEqual([1, 2, 3, 4, 5].map(years), [['1931 - 2012'], ['ca. 1890 -'], ['- 1700-1799'], [], []]);
});
test('Umbruch verliert keinen Text', () => {
  const text = 'Maria Magdalena Josefa Donaudampfschifffahrtsgesellschaftskapitänswitwe\nzweite  Zeile';
  const flat = (s) => s.replace(/\s/g, '');
  assert.equal(flat(d.wrap(text, 80, { s: 10, b: 1 }, width).join('')), flat(text));
  assert.ok(d.wrap(text, 80, { s: 10 }, width).every((l) => width(l, { s: 10 }) <= 80));
});
test('Fließende Dokumente: nichts läuft aus der Seite, nichts geht verloren', () => {
  const kinds = [['odt', {}], ['odt', { gens: 3, direct: 390, siblings: true }], ['kin', {}], ['kin', { grade: 'none', sort: 'grad' }], ['fgs', { allSpouses: true, blankKids: true, items: b.DEFAULTS.fgs.items.concat('notes', 'address', 'medical', 'marriage_notes') }], ['fgs', { blank: true }], ['book', {}], ['book', { layout: '2u1' }], ['book', { layout: '3x3' }],
    ...Object.keys(b.LIST_FORMATS).map((format) => ['list', { format }]), ['list', { items: ['name', 'birth', 'death', 'notes', 'address', 'children', 'parents', 'marriage'] }], ...[-1, 1, 12].map((month) => ['cal', { month, year: 2027 }])];
  for (const [kind, more] of kinds) for (const paper of ['A4', 'A5']) {
    const r = b.report(kind, db, ctx, opt(kind, { ...more, paper }), width), name = `${kind} ${JSON.stringify(more)} ${paper}`;
    assert.ok(r.pages.length, name);
    for (const p of r.pages) for (const x of p.prims) {
      const [bottom, right] = x.t === 'text' ? [x.y, x.align === 'left' || !x.align ? x.x + width(x.s, x.st) * 0.98 : x.x] : x.t === 'line' ? [x.y1, x.x2] : [x.y + x.h, x.x + x.w];
      assert.ok(bottom <= r.ch + 1.5, `${name}: zu tief ${bottom} > ${r.ch} ${x.s || x.t}`);
      assert.ok(right <= r.cw + 6, `${name}: zu breit ${right} > ${r.cw} ${x.s || x.t}`);
      assert.ok((x.x ?? x.x1) >= -0.5 && (x.y ?? x.y1) >= -0.5, name);
    }
  }
});
test('Liste enthält jede Person genau einmal, auch über Seitengrenzen', () => {
  const r = b.report('list', db, ctx, opt('list', { items: ['name'], nameOpt: {} }), width);
  const ids = new Set(texts(r).filter((x) => x.id).map((x) => x.id));
  assert.equal(ids.size, db.p.size);
  assert.ok(r.pages.length > 1);
  // Der Tabellenkopf steht auf jeder Seite.
  assert.equal(texts(r).filter((x) => x.s === 'Name').length, r.pages.length);
});
test('Sehr lange Notiz läuft über mehrere Seiten weiter', () => {
  const { klein } = require('./bestand.js');
  const long = Array.from({ length: 3000 }, (_, i) => `Wort${i}`).join(' ');
  const x = klein([[1, 'A B', 'M']], [], { note: [{ id: 1, person_id: 1, couple_id: null, text: long }] });
  for (const kind of ['list', 'fgs']) {
    const r = b.report(kind, x, { person: 1, couple: null }, opt(kind, { items: ['name', 'notes'] }), width);
    const got = texts(r).map((t) => t.s).join(' ');
    for (const w of ['Wort0', 'Wort1499', 'Wort2999']) assert.ok(got.includes(w), `${kind} ${w}`);
    assert.ok(r.pages.length > 2 && r.pages.length < 60);
  }
});
test('Etiketten: Lage auf dem Bogen, freie Plätze, Haushalte', () => {
  for (const sheet of Object.keys(b.LABELS)) {
    const r = b.report('lab', db, ctx, opt('lab', { sheet, onlyWith: false }), width);
    for (const p of r.pages) for (const x of p.prims) if (x.t === 'text') assert.ok(x.x > 0 && x.y > 0 && x.y <= 297 * d.MM && x.x <= 210 * d.MM, sheet);
  }
  const one = b.report('lab', db, ctx, opt('lab', { who: 'group', onlyWith: false }), width), skipped = b.report('lab', db, ctx, opt('lab', { who: 'group', onlyWith: false, skip: 21 }), width);
  assert.equal(skipped.pages.length, one.pages.length + 1);
  const { klein } = require('./bestand.js');
  const x = klein([[1, 'Johann Becker', 'M', '1970', '', { city: 'Ulm' }], [2, 'Erika Muster', 'W', '1972']], [[1, 1, 2, '2000']]);
  const [a, c] = [x.p.get(1), x.p.get(2)];
  assert.deepEqual([0, 1, 2, 3, 4, 5, 6, 7].map((f) => b.household(x, a, c, f)), ['Johann und Erika Becker', 'J. und E. Becker', 'Johann Becker und Erika Muster', 'J. Becker und E. Muster', 'Johann und Erika', 'Becker, Johann und Erika', 'Familie Becker', 'Herr und Frau Becker']);
  assert.deepEqual(texts(b.report('lab', x, { person: 1 }, opt('lab', {}), width)).map((t) => t.s), ['Johann und Erika Becker', 'Ulm']);
  assert.throws(() => b.report('lab', x, { person: 1 }, opt('lab', { sheet: 'own', own: [9, 9, 90, 90, 0, 0] }), width));
});
test('Kalender: Schalttag, Alter, Verstorbene, abgeschaltete Personen', () => {
  const { klein } = require('./bestand.js');
  const x = klein([[1, 'A Schalt', 'M', '2000-02-29'], [2, 'B Tot', 'W', '1900-02-01', '1950'], [3, 'C Aus', 'M', '1990-02-02', '', { no_calendar: 1 }], [4, 'D Später', 'M', '2030-02-03']], [[1, 1, 2, '1949-02-05']]);
  const t = (o) => texts(b.report('cal', x, { person: 1 }, opt('cal', { month: 1, year: 2027, ...o }), width)).map((q) => q.s).join(' ').replace(/ +/g, ' ');
  assert.match(t({}), /\(29\. Februar\) A Schalt \(27\)/);
  assert.match(t({ year: 2028 }), /(?<!\) )A Schalt \(28\)/);
  assert.match(t({}), /B Tot \(127\) †/);
  assert.ok(!t({ livingOnly: true }).includes('B Tot') && !t({}).includes('C Aus') && !t({}).includes('D Später'));
  assert.ok(!t({ who: 'none' }).includes('Schalt') && !t({ ages: false }).includes('(127)'));
});
test('Stapeldruck numeriert keine, fortlaufend oder je Person', () => {
  const docs = [{ pages: [1, 2] }, { pages: [1, 2, 3] }];
  assert.deepEqual(['keine', 'gesamt', 'person'].map((n) => b.stack(docs, n, 5).map((x) => x.no)), [[null, null, null, null, null], [5, 6, 7, 8, 9], [5, 6, 5, 6, 7]]);
});
test('Spaltenüberschriften', () => {
  assert.deepEqual([1, 3, 4, 5].map((n) => d.heading('anc', n)), ['Eltern', 'Urgroßeltern', '2fache Urgroßeltern', '3fache Urgroßeltern']);
});
test('Großer Bestand: 20000 Personen in vertretbarer Zeit', () => {
  const x = gross(20000), t0 = process.cpuUsage();
  x.errors({ names: true, dates: true, caps: true });
  x.duplicates();
  x.kinship(19000);
  b.report('list', x, ctx, opt('list', {}), width);
  // Rechenzeit statt Uhr: Die anderen Prüfungen laufen gleichzeitig.
  const t = process.cpuUsage(t0), ms = (t.user + t.system) / 1000;
  // Die Mietrechner von GitHub sind mehrfach langsamer als ein üblicher Rechner.
  assert.ok(ms < (process.env.CI ? 25000 : 8000), `${Math.round(ms)} ms`);
});

/** Ecken eines gedrehten Blatts, etwas eingerückt gegen Rundungen. */
const ecken = (x) => { const a = x.turn * Math.PI / 180, [c, s] = [Math.cos(a), Math.sin(a)]; return [[-1, -1], [1, -1], [1, 1], [-1, 1]].map(([i, j]) => { const [u, v] = [i * (x.lw / 2 - 0.5), j * (x.lh / 2 - 0.5)]; return [x.cx + u * c - v * s, x.cy + u * s + v * c]; }); };
const trifft = (A, B) => { for (const [P, Q] of [[A, B], [B, A]]) for (let i = 0; i < 4; i++) { const [p, q] = [P[i], P[(i + 1) % 4]], n = [q[1] - p[1], p[0] - q[0]], f = (l) => l.map((x) => x[0] * n[0] + x[1] * n[1]); const [a, b] = [f(P), f(Q)]; if (Math.max(...a) <= Math.min(...b) || Math.max(...b) <= Math.min(...a)) return false; } return true; };

test('Stammbaum: jede Person sitzt am Baum, kein Blatt verdeckt ein anderes', () => {
  for (const [tree, person] of [['alle', 1], ['desc', 1], ['anc', 390]]) for (const mates of [true, false]) {
    const r = b.report('baum', db, { person }, opt('baum', { tree, mates }), width), t = r.tree;
    assert.equal(r.pages.length, 1);
    if (tree === 'alle' && mates) assert.deepEqual([...new Set(t.boxes.flatMap((x) => x.lines.map((l) => l.id)))].sort((x, y) => x - y), [...db.p.keys()].sort((x, y) => x - y));
    if (tree === 'alle') assert.equal(new Set(t.boxes.map((x) => x.id)).size, t.boxes.length, 'jeder hat nur ein eigenes Blatt');
    const e = t.boxes.map(ecken);
    t.boxes.forEach((x, i) => {
      assert.ok(e[i].every(([X, Y]) => X >= 0 && Y >= 0 && X <= t.w && Y <= t.h), `${x.lines[0].s} außerhalb`);
      for (let j = i + 1; j < e.length; j++) assert.ok(!trifft(e[i], e[j]), `${tree}: ${x.lines[0].s} über ${t.boxes[j].lines[0].s}`);
    });
    assert.ok(t.wood.every((k) => k.pts.flat().every(Number.isFinite) && k.w > 0));
  }
});

test('Stammbaum: Funde aus den Kirchenbüchern sind gekennzeichnet, die Notiz entscheidet', () => {
  const p = (id, name) => ({ id, name, given: name.split(' ')[0], family: name.split(' ')[1], suffix: '', sex: 'M', birth_date: `${1780 + id * 5}`, death_date: '' });
  const note = (person_id, text) => ({ id: person_id, person_id, couple_id: null, text });
  const x = new Bestand({ person: [p(1, 'Alt Muster'), p(2, 'Neu Muster'), p(3, 'Da Muster'), p(4, 'Ab Muster'), p(5, 'Frei Muster')], couple: [{ id: 9, partner1: 1, partner2: null, start_date: '' }], child: [2, 3, 4, 5].map((i) => ({ id: i, couple_id: 9, person_id: i, position: i, preferred: 1 })), event: [], media: [], source: [], ignored: [], note: [note(2, 'Kirchenbuch: neu\nBelege'), note(3, 'Kirchenbuch: passt wahrscheinlich'), note(4, 'Kirchenbuch: weicht ab\nx'), note(5, 'Kirchenbuch: neulich gesehen')] });
  const t = b.report('baum', x, { person: 1 }, opt('baum', {}), width).tree, of = (i) => t.boxes.find((k) => k.id === i);
  assert.deepEqual([1, 2, 3, 4, 5].map((i) => of(i).lines[0].s), ['Alt Muster', '★ Neu Muster', '✓ Da Muster', '? Ab Muster', 'Frei Muster']);
  assert.deepEqual([t.neu, of(2).neu, of(3).neu, t.wood.filter((k) => k.neu).length], [1, true, false, 1]);
  assert.equal(b.report('baum', x, { person: 1 }, opt('baum', { marks: false }), width).tree.boxes.filter((k) => k.neu).length, 0);
});
