'use strict';
// Bestände für die Tests. Alle Personen sind erfunden.
const d = require('../ui/daten.js');

/** Kurzform: Personen als [id, Name, Geschlecht, Geburt, Tod], Paare als [id, a, b, Datum, [Kinder], Endstatus]. */
function klein(persons, couples = [], more = {}) {
  const person = persons.map(([id, name, sex = '', birth_date = '', death_date = '', extra = {}]) => {
    const w = name.split(' ');
    return { id, name, sex, birth_date, death_date, given: w.slice(0, -1).join(' ') || w[0], family: w.length > 1 ? w.at(-1) : '', suffix: '', title: '', alias: '', birth_place: '', death_place: '', occupation: '', medical: '', cause_of_death: '', reference_no: '', phone: '', height_cm: '', weight_g: '', street1: '', street2: '', city: '', region: '', postcode: '', country: '', preferred_couple: null, ...extra };
  });
  let k = 0;
  const child = couples.flatMap(([id, , , , kids = []]) => kids.map((x, i) => ({ id: ++k, couple_id: id, person_id: x.id || x, position: i, preferred: 1, father_relation: '', mother_relation: '', hide_father: 0, hide_mother: 0, ...(x.id ? { ...x, id: k } : {}) })));
  const couple = couples.map(([id, partner1, partner2, start_date = '', , end_status = '']) => ({ id, partner1, partner2, start_date, start_place: '', start_status: '', end_date: '', end_place: '', end_status, other_date: '', other_place: '', reference_no: '' }));
  const b = new d.Bestand({ person, couple, child, event: [], note: [], media: [], source: [], ignored: [], ...more }, ['Taufe']);
  b.today = '2026-06-15';
  return b;
}
/** Zufälliger, in sich stimmiger Bestand mit `n` Personen; bei gleichem `n` immer derselbe. */
function gross(n) {
  let seed = 11;
  const rnd = (k) => (seed = (seed * 48271) % 2147483647) % k;
  const V = ['Karl Heinz', 'Eva', 'Johann', 'Maria Magdalena', 'Otto', 'Ina', 'Uwe Peter Paul', 'Lia'], N = ['Muster', 'Beispiel', 'von der Heide', 'Probe-Langenscheidt', 'Test'];
  const day = (y) => `${y}-${String(1 + rnd(12)).padStart(2, '0')}-${String(1 + rnd(28)).padStart(2, '0')}`;
  const persons = [], couples = [], born = [];
  for (let i = 1; i <= n; i++) {
    const year = 1700 + Math.floor((i / n) * 300);
    born[i] = year;
    persons.push([i, `${V[(rnd(4) * 2) + (i % 2 ? 0 : 1)]} ${N[rnd(5)]}`, i % 2 ? 'M' : 'W', day(year), year < 1930 ? day(year + 40 + rnd(40)) : '', { occupation: rnd(3) ? '' : 'Schreinermeister', birth_place: rnd(2) ? 'Musterstadt an der Beispielach' : '', city: rnd(3) ? '' : 'Ulm', street1: rnd(3) ? '' : 'Musterweg 1' }]);
  }
  const gen = Math.max(4, Math.floor(n / 12));
  for (let i = 1; i + 1 <= n; i += 2) couples.push([couples.length + 1, i, i + 1, day(born[i] + 24), []]);
  for (let i = gen + 1; i <= n; i++) couples[Math.max(0, Math.floor((i - gen - rnd(Math.min(gen, i - gen))) / 2))][4].push(i);
  const pic = (id, person_id, couple_id) => ({ id, person_id, couple_id, title: `Bild ${id}`, mime: 'image/png', category: '', kind: 'Foto', date: '', description: '', position: id, in_print: 1, for_tree1: 0, for_tree2: 0, for_tree3: 0, for_label: 0, for_sheet: 0 });
  return klein(persons, couples, { media: Array.from({ length: 11 }, (_, i) => pic(i + 1, 1, null)), note: [{ id: 1, person_id: 1, couple_id: null, text: 'Lange Notiz. '.repeat(400) }, { id: 2, person_id: null, couple_id: 1, text: 'Zur Heirat.' }] });
}
module.exports = { klein, gross };
