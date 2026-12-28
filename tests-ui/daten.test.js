'use strict';
const test = require('node:test');
const assert = require('node:assert');
const d = require('../ui/daten.js');

const { klein: db } = require('./bestand.js');
const family = () => db([
  [1, 'Opa Alt', 'M', '1880-01-01'], [2, 'Oma Alt', 'W', '1885'], [3, 'Vater Alt', 'M', '1910-05-05'], [4, 'Mutter Neu', 'W', '1912'], [5, 'Onkel Alt', 'M', '1912'], [6, 'Tante Fremd', 'W'],
  [7, 'Ich Alt', 'M', '1940-02-29'], [8, 'Bruder Alt', 'M', '1942'], [9, 'Vetter Alt', 'M', '1941'], [10, 'Neffe Alt', 'M', '1970'], [11, 'Halb Alt', 'W', '1950'], [12, 'Zweite Frau', 'W'],
  [13, 'Frau Ander', 'W', '1943'], [14, 'Kind Alt', 'W', '1970'], [15, 'Schwiegervater Ander', 'M'], [16, 'Schwager Ander', 'M'], [17, 'Vetterkind Alt', 'W', '1965'], [18, 'Schwiegersohn Los', 'M'], [19, 'Uropa Alt', 'M'], [20, 'Stiefkind Ander', 'W'], [21, 'Erster Mann', 'M'], [22, 'Fremder Mensch', 'M'],
], [[1, 1, 2, '1909', [3, 5]], [2, 3, 4, '1939', [7, 8]], [3, 5, 6, '', [9]], [4, 3, 12, '1949', [11]], [5, 8, null, '', [10]], [6, 7, 13, '1965', [14]], [7, 15, null, '', [13, 16]], [8, 9, null, '', [17]], [9, 18, 14], [10, 19, null, '', [1]], [11, 21, 13, '1960', [20], 'Scheidung']]);

test('Zeiträume und „Nicht bekannt“: Rechnen, Suchen, Sortieren', () => {
  assert.deepEqual(d.range('1700/1799'), [d.dayNo(1700, 1, 1), d.dayNo(1800, 1, 1) - 1]);
  assert.deepEqual(d.range('?6a407074'), d.range('1700/1799'));
  assert.equal(d.range('?00003c02'), null);
  for (const [raw, iso] of [['?073a0628', '<1850-03-05'], ['?073d0001', '~1853'], ['?07450e01', '~1861-07'], ['?073b0863', '>1851-04-12']]) assert.deepEqual(d.range(raw), d.range(iso));
  assert.equal(d.yearOf('?6a407074'), 1700);
  assert.equal(d.isoOf('1700-1799'), '1700/1799');
  assert.equal(d.isoOf('1799-1700'), null);
  assert.equal(d.age('1700/1799', '1820'), '120 (ca.)');
  const hit = (q, ...v) => v.map((x) => d.matcher(q, true)([x]));
  assert.deepEqual(hit('< 1800', '1700/1799', '?6a407074', '1790/1810', '?'), [true, true, false, false]);
  assert.deepEqual(hit('Nicht bekannt', '?', '?00003c02', '?6a407074', '1900'), [true, true, false, false]);
});
test('Verwandtschaft: Bezeichnung, kanonischer und ziviler Grad', () => {
  const r = Object.fromEntries(family().kinship(7).map((x) => [x.id, [x.term, x.civil, x.canon]]));
  assert.deepEqual(r, {
    7: ['Ausgangsperson', null, null], 3: ['Vater', 1, 1], 4: ['Mutter', 1, 1], 1: ['Großvater', 2, 2], 2: ['Großmutter', 2, 2], 19: ['Urgroßvater', 3, 3],
    8: ['Bruder', 2, 1], 11: ['Halb-Schwester', 2, 1], 5: ['Onkel', 3, 2], 6: ['Ehefrau von Onkel Alt', null, null], 9: ['Vetter 1. Grades', 4, 2], 17: ['Kusine 1. Grades (1 Generation versetzt)', 5, 3],
    10: ['Neffe', 3, 2], 14: ['Tochter', 1, 1], 18: ['Sohn (verschwägert)', null, null], 13: ['Ehefrau', null, null], 15: ['Vater (verschwägert)', null, null], 16: ['Bruder (verschwägert)', null, null],
    20: ['Tochter von Frau Ander', null, null], 12: ['Ehefrau von Vater Alt', null, null],
  });
});
test('Verwandtschaft: Grenzen, natürliche Eltern, Fernstufen', () => {
  const f = family();
  const ids = (o) => f.kinship(7, o).map((x) => x.id);
  assert.ok(!ids({ up: 1 }).includes(1) && !ids({ cousins: 0 }).includes(9) && !ids({ down: 0 }).includes(14));
  f.up.get(7)[0].father_relation = 'Adoptiert';
  assert.ok(!f.kinship(7, { natural: true }).some((x) => x.id === 1));
  assert.deepEqual([[4, 0], [5, 0], [0, 4], [3, 1], [4, 1], [5, 1], [1, 4], [3, 3]].map(([a, b]) => d.kinTerm(a, b, 1)), ['2fache Urgroßmutter', '3fache Urgroßmutter', '2fache Urenkelin', 'Großtante', 'Urgroßtante', '2fache Urgroßtante', 'Urgroßnichte', 'Kusine 2. Grades']);
});
test('Verwandtschaft endet auch bei Ahnenverlust und stimmt mit einer Gegenrechnung überein', () => {
  // Zufällige Bestände; geprüft gegen das kürzeste a+b über alle gemeinsamen Vorfahren.
  let seed = 7;
  const rnd = (n) => (seed = (seed * 48271) % 2147483647) % n;
  for (let run = 0; run < 40; run++) {
    const n = 30, persons = Array.from({ length: n }, (_, i) => [i + 1, `P${i} X`, i % 2 ? 'W' : 'M']);
    const kids = new Map();
    for (let i = 6; i <= n; i++) { const a = 1 + rnd(i - 2), b = 1 + rnd(i - 2); if (a !== b) kids.set(`${a}-${b}`, [...(kids.get(`${a}-${b}`) || []), i]); }
    const f = db(persons, [...kids].map(([k, v], i) => [i + 1, ...k.split('-').map(Number), '', v]));
    const up = (id) => { const m = new Map([[id, 0]]); let l = [id]; for (let a = 1; l.length; a++) { const x = []; for (const q of l) { const p = f.parents(q); for (const r of [p.father, p.mother]) if (r && !m.has(r)) { m.set(r, a); x.push(r); } } l = x; } return m; };
    const me = 1 + rnd(n), mine = up(me);
    const got = new Map(f.kinship(me).filter((x) => x.civil).map((x) => [x.id, x.civil]));
    for (let q = 1; q <= n; q++) {
      if (q === me) continue;
      const best = Math.min(...[...up(q)].filter(([k]) => mine.has(k)).map(([k, v]) => v + mine.get(k)));
      assert.equal(got.get(q), Number.isFinite(best) ? best : undefined, `Lauf ${run}: ${me} und ${q}`);
    }
  }
});
test('Fehlersuche findet, was das Handbuch nennt', () => {
  const codes = (b, o) => b.errors(o).map((e) => `${e.id}:${e.code}`).sort();
  const b = db([
    [1, 'Karl Muster', 'M', '1900-01-01', '1895-01-01'], [2, 'Eva Muster', 'W', '1950', '1960'], [3, 'Kind Muster', 'M', '1961-05-01'], [4, 'Alter Mann', 'M', '1800', '1950'], [5, 'Kind Zwei', 'W', '1955'],
    [6, 'Dr. Hans Titel', 'M'], [7, 'hans klein', 'M'], [8, 'Ina GROSS', 'W'], [9, 'Otto-- Strich', 'M'], [10, "D'A'B Zuviel", 'M'], [11, 'Kai \\Offen', 'M'], [12, 'Udo.. Punkt', 'M'], [13, 'Max "Mäxchen" Nick', 'M'], [14, 'Lia Zahl3', 'W'], [15, 'Einzeln', 'M'],
  ], [[1, 1, 2, '1958', [3, 5]]]);
  const got = codes(b);
  for (const c of ['1:death_before_birth', '2:young_marriage:1', '1:dead_marriage:1', '3:mother_dead:2', '3:father_dead:1', '3:parent_young:2', '3:parent_old:1', '4:old', '5:before_marriage:1', '1:order:1', '2:maiden:1', '6:title', '7:caps', '8:caps', '9:hyphen', '10:apostrophe', '11:backslash', '12:dots', '13:nick', '14:chars', '15:family', '15:alone']) assert.ok(got.includes(c), `${c} fehlt in ${got}`);
  assert.deepEqual(b.errors().find((e) => e.code === 'title').fix, { name: 'Hans Titel', title: 'Dr.' });
  assert.deepEqual(b.errors().find((e) => e.id === 7 && e.code === 'caps').fix, { name: 'Hans Klein' });
});
test('Fehlersuche meldet bei stimmigen und bei ungenauen Angaben nichts', () => {
  const b = db([[1, 'Karl von der Heide', 'M', '1900-03-01', '1970'], [2, 'Eva Probe', 'W', '~1902', '>1970'], [3, 'Kind Heide', 'W', '1925'], [4, 'Zweites Heide', 'M', '1925'], [5, 'Drittes Heide-Probe', 'M', '<1950'], [6, 'Hans Wilhelm III Probe', 'M', '?']], [[1, 1, 2, '1925', [3, 4, 5, 6]]]);
  assert.deepEqual(b.errors({ names: true, dates: true, caps: true }).map((e) => e.code), []);
  assert.deepEqual(b.errors({ names: false, dates: false, empty: true }).map((e) => `${e.id}`), []);
  // Ignorierte Fehler verschwinden.
  const c = db([[1, 'Karl Muster', 'M', '1900', '1800']], [], { ignored: [{ person_id: 1, code: 'alone' }] });
  assert.deepEqual(c.errors().map((e) => e.code), ['death_before_birth']);
  // Aus dem alten Programm übernommen: gilt je Person für die ganze Gruppe.
  const old = (...codes) => db([[1, 'Ina / Ort', 'W', '1900', '1800']], [], { ignored: codes.map((code) => ({ person_id: 1, code })) });
  assert.deepEqual(old().errors().map((e) => e.code).sort(), ['alone', 'chars', 'death_before_birth']);
  assert.deepEqual(old('names').errors().map((e) => e.code).sort(), ['alone', 'death_before_birth']);
  assert.deepEqual(old('dates').errors().map((e) => e.code), ['chars']);
  assert.equal(old('names', 'dates').errors({ names: true, dates: true, all: true }).length, 3);
});
test('Doppelte Personen: gleich, zu prüfen, unmöglich', () => {
  const b = db([[1, 'Karl Muster', 'M', '1900-01-01'], [2, 'Karl Muster', 'M', '1900-01-01'], [3, 'Eva Probe', 'W', '1900'], [4, 'Eva Probe', 'W', '1900', '1950'], [5, 'Paul Lang', 'M', '1900'], [6, 'Paul Lang', 'M', '1900'], [7, 'Ina Weit', 'W', '1800'], [8, 'Ina Weit', 'W', '1900'], [9, 'Uwe Dran', 'M', '1900-01-01', '', { city: 'Ulm' }], [10, 'Uwe Dran', 'M', '1900-01-01', '', { city: 'Bonn' }]], [[1, 5, null, '', [6]]]);
  assert.deepEqual(Object.fromEntries(b.duplicates().map((x) => [`${x.a}-${x.b}`, x.group])), { '1-2': 'gleich', '3-4': 'prüfen', '5-6': 'unmöglich', '9-10': 'prüfen' });
  assert.deepEqual(b.duplicates(new Set([2, 3, 4])).map((x) => x.a), [1]);
  const known = (...ids) => db([[1, 'Karl Muster', 'M', '1900-01-01'], [2, 'Karl Muster', 'M', '1900-01-01']], [], { ignored: ids.map((person_id) => ({ person_id, code: 'not_double' })) }).duplicates().length;
  assert.deepEqual([known(), known(1), known(1, 2)], [1, 1, 0]);
});
test('Suche versteht die Angaben des alten Programms', () => {
  const b = db([[1, 'Karl Müller', 'M', '1988-10-02'], [2, 'Eva Muller', 'W', '<1988-10-02'], [3, 'Udo Strauß', 'M', '1990'], [4, 'Ina Lose', 'W', '~1988-10-02'], [5, 'Kai Ohne', ''], [6, 'Leo Frage', 'M', '?'], [7, 'Zoe Alt', 'W', '1900']]);
  const f = (q, k = 'birth|date') => b.find(k, q);
  assert.deepEqual(f('2.10.1988'), [1, 4]);
  assert.deepEqual(f('VOR 2.10.1988'), [2, 7]);
  assert.deepEqual(f('<=2.10.1988'), [1, 2, 7]);
  assert.deepEqual(f('>2.10.1988'), [3]);
  assert.deepEqual(f('UM 2.10.1988'), [4]);
  assert.deepEqual(f('1988..1990'), [1, 3]);
  assert.deepEqual(f('='), [5]);
  assert.deepEqual(f('!=').length, 6);
  assert.deepEqual(f('?'), [6]);
  assert.deepEqual(f('muller', 'name'), [1, 2]);
  assert.deepEqual(f('strauss, udo', 'name'), [3]);
  assert.deepEqual(f('weiblich', 'sex'), [2, 4, 7]);
  // Auch ungenaue Alter („37 (ca.)“) zählen mit; Person 7 gilt nicht mehr als lebend.
  assert.deepEqual(f('>35', 'age'), [1, 2, 3, 4]);
  for (const q of ['', '32.1.1900', 'Quark 1900', '..1900x']) assert.throws(() => f(q));
});
test('Datum: Anzeige, Spanne, Alter', () => {
  assert.deepEqual(['1921-03-12', '~1900', '<1900-05', '0000-11-18', '?', '', '1700/1799', '?6a407074', '?00003c02', '?12345678'].map((x) => d.dateText(x)), ['12. März 1921', 'ca. 1900', 'vor Mai 1900', '18. November', 'Nicht bekannt', '', '1700-1799', '1700-1799', 'Nicht bekannt', 'unklar']);
  assert.equal(d.dateText('1921-03-12', { date_order: 'MTJ', date_style: 'punkt' }), 'März 12, 1921');
  assert.equal(d.dateText('1921-03-12', { date_style: 'punkt' }), '12.03.1921');
  assert.deepEqual(['1732-02-22', '1732-03-25', '1760-01-01', '1700-01-05'].map((x) => d.dateText(x, { double_year: '1752' })), ['22. Februar 1731/32', '25. März 1732', '1. Januar 1760', '5. Januar 1699/00']);
  assert.equal(d.age('1940-02-29', '1941-02-28'), '0');
  assert.equal(d.age('1940-02-29', '1941-03-01'), '1');
  assert.deepEqual([d.age('1940', '1990-01-01'), d.age('1862-02-23', '1888'), d.age('', '1990'), d.age('1940', '')], ['50 (ca.)', '25 (ca.)', '?', '']);
  const k = db([[1, 'A B', 'M', '1900-05-01'], [2, 'C B', 'M', '1930-05-01'], [3, 'D B', 'M']], [[1, 1, null, '1920-05-01', [2]], [2, 1, null, '1925-05-01', [3]]]), w = (f) => k.get(k.p.get(1), f)[0]?.text;
  // Beim undatierten Kind bleibt offen, welches das erste war.
  assert.deepEqual([w('age_marriage'), w('age_first'), w('age_last')], ['20', undefined, '30']);
  assert.equal(d.range('1900-02')[1] - d.range('1900-02')[0], 27);
});
test('Namen, Anrede, Anschrift und Sortierung', () => {
  const b = db([[1, 'Johann Karl Becker', 'M', '1980', '', { city: 'Ulm', postcode: '89073', alias: 'Hans' }], [2, 'Erika Muster', 'W', ''], [3, 'Andi Becker', 'M', '2020']], [[1, 1, 2, '2005', [3]]]);
  const n = (id, o) => b.name(b.p.get(id), o);
  assert.deepEqual([0, 1, 2, 3, 4, 5, 6].map((format) => n(1, { format })), ['Johann Karl Becker', 'Johann K. Becker', 'Becker, Johann Karl', 'Johann Becker', 'J. K. Becker', 'J. Becker', 'Becker']);
  assert.equal(n(2, { married: true, title: true }), 'Frau Erika Becker');
  assert.equal(n(1, { nick: true, upper: true }), 'Johann Karl BECKER (Hans)');
  assert.equal(b.salutation(b.p.get(3)), '');
  assert.deepEqual([b.home(b.p.get(3)).lines, b.home(b.p.get(3)).from.id], [['89073 Ulm'], 1]);
  // Ohne eigene Anschrift gilt erst die des Ehepartners, dann die der Mutter, dann die des Vaters.
  const h = (end, mutter) => { const x = db([[1, 'A B', 'M', '', '', { city: 'Ulm' }], [2, 'C B', 'W', '', '', { city: mutter }], [3, 'D B', 'M'], [4, 'E F', 'W', '', '', { city: 'Rom' }]], [[1, 1, 2, '', [3]], [2, 3, 4, '', [], end]]); return x.get(x.p.get(3), 'city')[0].text; };
  assert.deepEqual([h('', 'Bonn'), h('Scheidung', 'Bonn'), h('Scheidung', '')], ['Rom', 'Bonn', 'Ulm']);
  assert.deepEqual([b.sort([1, 2, 3], 'az'), b.sort([1, 2, 3], 'young'), b.sort([3, 1], 'keine')], [[3, 1, 2], [3, 1, 2], [3, 1]]);
});
test('Größe und Gewicht: falsches Feld des alten Programms, Anzeige, Eingabe', () => {
  const b = db([[1, 'Karl Muster', 'M', '']]), m = (k, v) => b.measure(k, v);
  assert.deepEqual(['17800', '162', '56', '178,5', '40', '99999', 'groß', ''].map((v) => m('height_cm', v)), ['178 cm', '162 cm', '56 cm', '178,5 cm', '40 cm', '99999 cm', 'groß', '']);
  assert.deepEqual(['72000', '55000', '3425000', '3425', '80500'].map((v) => m('weight_g', v)), ['72 kg', '55 kg', '3,425 kg', '3,425 kg', '80,5 kg']);
  assert.deepEqual([d.maß('height_cm', '17800'), d.maß('height_cm', '162')], [{ n: 178, alt: '178 m' }, { n: 162 }]);
  assert.deepEqual(['178', '1,78', '178 cm', '56', ' '].map((v) => d.maßLesen('height_cm', v)), ['178', '178', '178', '56', '']);
  assert.deepEqual(['72', '3,425', '80.5 kg'].map((v) => d.maßLesen('weight_g', v)), ['72000', '3425', '80500']);
  for (const [k, v] of [['height_cm', '17800'], ['height_cm', 'groß'], ['weight_g', '72000'], ['weight_g', '-3']]) assert.throws(() => d.maßLesen(k, v));
  b.settings.units = 'englisch';
  assert.deepEqual([m('height_cm', '182.8'), m('weight_g', '72000')], ["6' 0\"", '158,7 lb']);
});
