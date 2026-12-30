'use strict';
// Vorgänge aus dem Menü: Suchen, Fehler suchen, Verbinden, Kopieren, Album, Quellen, Voreinstellungen.
/* global st, h, btn, call, act, store, dialog, ask, confirmBox, toast, guard, show, go, familyOf, parentsPage, T, $, pending, pickPerson, needUser, refreshStatus, field, rowField, views, page, start, opened, mediaUrl, data, group, groupKey, readJson, docKind, context, printOptions, people, fs, check, radios, select, line, whole, dateText, age, HOUSE_FORMATS, NAME_FORMATS, SALUTATIONS, FIELD_NAMES, fold, ZOOMS, saveOptions, DOC_NAMES, openPreview, when */

const close = () => $('#dlg').close();
const cancel = () => btn('Abbrechen', close);
/** Datei wählen. Im Entwicklungsserver gibt es keinen Dateidialog, dort wird der Pfad eingetippt. */
const openPath = (title, exts) => (T ? T.dialog.open({ title, filters: [{ name: title, extensions: exts }] }) : ask(title, 'Pfad:'));
const savePath = (title, name, ext) => (T ? T.dialog.save({ title, defaultPath: name, filters: [{ name: title, extensions: [ext] }] }) : ask(title, 'Pfad:', name));
const personName = (db, id) => (db.p.has(id) ? db.name(db.p.get(id)) : 'unbekannt');

// ---- Suchen ----
function findBar(open = true) {
  const bar = $('#find');
  if (!open) { bar.hidden = true; st.search = null; return; }
  if (!bar.hidden) { bar.querySelector('input,select:last-of-type')?.focus(); return; }
  bar.hidden = false;
  const s = st.search = { field: store.get('suche') || 'name', q: '', ids: null, i: -1 };
  const info = h('span', { role: 'status' }, '');
  const draw = guard(async () => {
    const db = await data(), all = db.fields(), f = all.find((x) => x.k === s.field) || all[0];
    s.field = f.k;
    const q = f.list ? h('select', { 'aria-label': 'Suchbegriff' }, f.list.map((v) => h('option', { value: v }, v))) : h('input', { 'aria-label': 'Suchbegriff', value: s.q, title: 'Leere Felder: =   Ausgefüllte: !=   Bereich: 1900..1950   Vor/nach: <1900, >1900   Unbekannt: ?' });
    const run = async (d) => {
      const now = await data(), key = `${s.field}|${q.value}|${st.dataNo}`;
      if (s.key !== key) { s.ids = now.sort(now.find(s.field, q.value), 'az'); s.i = d > 0 ? -1 : s.ids.length; s.key = key; }
      s.q = f.list ? '' : q.value;
      if (!s.ids.length) { info.textContent = 'Keine Person gefunden.'; return; }
      const to = s.i + d;
      if (to < 0 || to >= s.ids.length) { info.textContent = d > 0 ? 'Keine weitere Person gefunden.' : 'Keine vorherige Person gefunden.'; return; }
      s.i = to;
      info.textContent = `${personName(now, s.ids[to])}: ${to + 1} von ${s.ids.length}`;
      await familyOf({ id: s.ids[to] });
      q.focus();
    };
    q.addEventListener('keydown', (e) => { if (e.key === 'Enter') { e.preventDefault(); guard(run)(e.shiftKey ? -1 : 1); } if (e.key === 'Escape') findBar(false); });
    bar.replaceChildren(h('span', {}, 'Suchen'), h('select', { 'aria-label': 'Suchfeld', onchange: (e) => { s.field = e.target.value; s.key = null; store.set('suche', s.field); info.textContent = ''; draw(); } }, all.map((x) => h('option', { value: x.k, selected: x.k === s.field }, x.t))), h('span', {}, 'nach'), q,
      btn('Weitersuchen', () => run(1), true), btn('Vorherige suchen', () => run(-1)), btn('Suche neustarten', () => { s.key = null; return run(1); }), btn('Auswählen', async () => { const now = await data(), ids = now.find(s.field, q.value); store.set(groupKey(), JSON.stringify(ids)); toast(`${ids.length} Personen ausgewählt. Die Auswahl gilt für Listen, Etiketten, Kalender und Stapeldruck.`, true); }), btn('Abbrechen', () => findBar(false)), info);
    q.focus();
  });
  draw();
}
async function findMedia() {
  const db = await data();
  const felder = { title: 'Bildtitel', category: 'Kategorie', date: 'Herkunftsdatum', kind: 'Typ', description: 'Beschreibung' };
  const wo = h('select', { id: 'bildfeld' }, [['', 'Alle Textfelder'], ...Object.entries(felder)].map(([v, t]) => h('option', { value: v }, t)));
  const q = await ask('Bild/Objekt suchen', 'nach:', '', [h('label', { htmlFor: 'bildfeld' }, 'Suchen:'), wo]);
  if (!q) return;
  const hits = db.t.media.filter((m) => fold((wo.value ? [wo.value] : Object.keys(felder)).map((k) => (k === 'date' ? db.date(m.date) : m[k])).join(' ')).includes(fold(q)));
  if (!hits.length) throw 'Kein Bild/Objekt gefunden.';
  dialog('Gefundene Bilder/Objekte', h('div', { className: 'gruppe' }, hits.map((m) => btn(`${m.title || 'ohne Titel'}${m.category ? ` (${m.category})` : ''}: ${m.couple_id ? 'Heirat' : personName(db, m.person_id)}`, () => { close(); return album(m.couple_id ? { couple: m.couple_id } : { person: m.person_id }); }))), [btn('Schließen', close)]);
}

// ---- Fehler suchen ----
async function errorDialog() {
  const o = { names: true, dates: true, ...readJson('fehler', {}) };
  dialog('Fehler suchen', h('div', { className: 'gruppe' }, fs('Zu suchende Fehler', check('Namensfehler', o.names, (v) => { o.names = v; }), check('Unwahrsch. Geburts-, Todes- und Heiratsdaten', o.dates, (v) => { o.dates = v; })), btn('Alle ignorierten Fehler zurücksetzen', async () => { if (!(await needUser())) return; await act('reset_ignored'); toast('Ignorierte Fehler werden wieder gemeldet.', true); })),
    [btn('OK', () => { store.set('fehler', JSON.stringify(o)); return nextError(o, 0); }, true), cancel()]);
}
async function nextError(o, i) {
  await pending;
  const db = await data(), all = db.errors({ ...o, caps: o.names });
  if (!all.length) { dialog('Fehler suchen', h('p', {}, 'Es wurden keine möglichen Fehler gefunden.'), [btn('Schließen', close, true)]); return; }
  if (i >= all.length || i < 0) { dialog('Fehler suchen', h('p', {}, `Das Ende der Familiendatei ist erreicht. Offen sind noch ${all.length} mögliche Fehler.`), [btn('Von vorn beginnen', () => nextError(o, 0), true), btn('Schließen', close)]); return; }
  const e = all[i], p = db.p.get(e.id), here = () => nextError(o, i);
  const f = (name, label) => { const el = rowField('person', p, name, label, { id: `e_${name}`, after: here }); return [h('label', { htmlFor: el.id }, `${label}:`), el]; };
  const code = e.code.split(':'), other = code[1] && (/^(parent|mother|father)/.test(code[0]) ? db.p.get(Number(code[1])) : null), pair = code[1] && !other ? db.c.get(Number(code[1])) : null;
  const g = (row, table, name, label) => { const el = rowField(table, row, name, label, { id: `e_${table}${name}`, after: here }); return [h('label', { htmlFor: el.id }, `${label}:`), el]; };
  dialog(`Fehler suchen (${i + 1} von ${all.length})`, [h('p', { className: 'warn' }, e.text), h('div', { className: 'form' }, f('name', 'Name'), f('birth_date', 'Geburtsdatum'), f('death_date', 'Sterbedatum'),
    other ? [g(other, 'person', 'name', 'Elternteil'), g(other, 'person', 'birth_date', 'Geburtsdatum Elternteil'), g(other, 'person', 'death_date', 'Sterbedatum Elternteil')] : null, pair ? g(pair, 'couple', 'start_date', `${db.words.marriage}sdatum`) : null, e.fix ? [h('span', { className: 'rechts' }, 'Vorschlag:'), h('b', {}, Object.values(e.fix).join(' · '))] : null)],
  [btn('Weitersuchen', () => nextError(o, i + 1), true), btn('Vorheriger', () => nextError(o, i - 1)), e.fix ? btn('Autom. beheben', async () => { if (!(await needUser())) return; for (const [k, v] of Object.entries(e.fix)) await act('set_field', { table: 'person', id: p.id, field: k, old: p[k], new: v }); await here(); }) : null, btn('Fehler ignorieren', async () => { if (!(await needUser())) return; await act('ignore_error', { person: p.id, code: e.code, on: true }); await here(); }), btn('Zur Familienseite', async () => { close(); await familyOf(p); }), btn('Schließen', close)].filter(Boolean), guard(async () => { await pending; await show(); }));
}
/** Meldet nach einer Eingabe neue Auffälligkeiten; die Eingabe selbst bleibt gespeichert. */
async function checkEntries() {
  const o = { names: true, dates: true, ...readJson('pruefung', {}) };
  if (!o.names && !o.dates) return;
  const db = await data(), now = db.errors({ ...o, caps: o.names }).filter((e) => !['alone', 'double', 'family'].includes(e.code));
  const keys = new Set(now.map((e) => `${e.id}:${e.code}`)), before = st.known;
  st.known = keys;
  if (!before || st.knownFile !== st.status.path) { st.knownFile = st.status.path; return; }
  const fresh = now.filter((e) => !before.has(`${e.id}:${e.code}`));
  if (fresh.length) notice(`${personName(db, fresh[0].id)}: ${fresh[0].text}${fresh.length > 1 ? ` (und ${fresh.length - 1} weitere)` : ''}`, fresh[0]);
}
function notice(text, e) {
  const n = $('#hinweis');
  n.replaceChildren(h('b', {}, 'Bitte prüfen: '), h('span', {}, text), btn('Ist richtig', async () => { n.hidden = true; await act('ignore_error', { person: e.id, code: e.code, on: true }); }), btn('Schließen', () => { n.hidden = true; }));
  n.hidden = false;
}

// ---- Personen verbinden ----
async function duplicates(among, after) {
  await pending;
  const db = await data(), list = db.duplicates(among), by = (g) => list.filter((x) => x.group === g);
  const row = (x) => h('tr', {}, h('td', {}, personName(db, x.a)), h('td', {}, db.date(db.p.get(x.a).birth_date)), h('td', {}, db.date(db.p.get(x.b).birth_date)), h('td', {}, x.diff.filter((d) => d.hard).map((d) => d.t).join(', ') || 'keine'), h('td', {}, x.group === 'unmöglich' ? 'miteinander verwandt' : btn('Vergleichen...', () => mergeTwo(x.a, x.b, () => duplicates(among)))));
  const same = by('gleich'), open = by('prüfen');
  const block = (t, rows) => (rows.length ? [h('h2', {}, `${t} (${rows.length})`), h('div', { className: 'scroll', style: 'max-height:30vh' }, h('table', {}, h('thead', {}, h('tr', {}, ['Name', 'Geburt Person 1', 'Geburt Person 2', 'Widersprüche', ''].map((x) => h('th', {}, x)))), h('tbody', {}, rows.slice(0, 300).map(row))))] : null);
  dialog('Bericht zum Verbinden von Personen', [after || null, list.length ? null : h('p', {}, 'Es wurden keine doppelt vorhandenen Personen gefunden.'), block('Stimmen überein', same), block('Bitte einzeln vergleichen', open), block('Gleicher Name, aber nicht dieselbe Person', by('unmöglich'))],
    [same.length ? btn(`${same.length} übereinstimmende verbinden`, () => mergeAll(among, same.length), true) : null, open.length ? btn('Nacheinander vergleichen...', () => mergeNext(among)) : null, btn('Fertig', close)].filter(Boolean), guard(() => show()));
}
async function mergeAll(among, n) {
  if (!(await confirmBox('Personen verbinden', `${n} Paare haben gleichen Namen, gleiches Geburtsdatum und keine widersprüchlichen Angaben. Jetzt verbinden? Vorher wird gesichert, und jeder Schritt lässt sich über den Verlauf zurücknehmen.`, 'Verbinden')) || !(await needUser())) return duplicates(among);
  await call('backup_now');
  let done = 0;
  // Nach jedem Schritt neu suchen: eine verbundene Person kann ein weiteres Paar verändern.
  for (; done < n * 2; done++) {
    const x = (await data()).duplicates(among).find((y) => y.group === 'gleich');
    if (!x) break;
    await act('merge_persons', { keep: x.a, drop: x.b, take: [] });
    if (st.person === x.b) st.person = x.a;
  }
  await fixPlace();
  return duplicates(among, h('p', { className: 'warn' }, `${done} Paare wurden verbunden.`));
}
async function mergeNext(among) {
  const x = (await data()).duplicates(among).find((y) => y.group === 'prüfen');
  return x ? mergeTwo(x.a, x.b, () => mergeNext(among)) : duplicates(among);
}
/** Vergleich zweier Personen. Bei Widersprüchen wählt der Anwender, was gilt. */
async function mergeTwo(a, b, then) {
  const db = await data(), [p, q] = [db.p.get(a), db.p.get(b)], diff = db.differences(p, q), take = new Set();
  const show2 = (k, v) => (k.endsWith('_date') ? db.date(v) : /^(height_cm|weight_g)$/.test(k) ? db.measure(k, v) : v) || 'leer';
  const life = (x) => [db.name(x), db.date(x.birth_date) && `* ${db.date(x.birth_date)}`, ...['parents', 'spouses', 'children'].map((k) => { const t = db.get(x, k).map((e) => e.text).join(', '); return t && `${{ parents: 'Eltern', spouses: 'Ehepartner', children: 'Kinder' }[k]}: ${t}`; })].filter(Boolean).map((t, i) => h(i ? 'div' : 'b', {}, t));
  dialog('Personen verbinden', [h('p', {}, 'Bei diesen beiden Personen scheint es sich um dieselbe Person zu handeln:'), h('div', { className: 'paar' }, h('div', {}, h('u', {}, 'Person 1'), h('br'), life(p)), h('div', {}, h('u', {}, 'Person 2'), h('br'), life(q))),
    h('div', { className: 'scroll', style: 'max-height:36vh' }, h('table', {}, h('thead', {}, h('tr', {}, ['Feld', 'Person 1', 'Person 2'].map((t) => h('th', {}, t)))), h('tbody', {}, diff.map((d) => h('tr', {}, h('td', {}, d.t), ...(d.a && d.b ? [0, 1].map((i) => h('td', {}, h('label', { className: 'chk' }, h('input', { type: 'radio', name: `v_${d.k}`, checked: !i, onchange: () => { if (i) take.add(d.k); else take.delete(d.k); } }), show2(d.k, i ? d.b : d.a)))) : [h('td', {}, show2(d.k, d.a)), h('td', {}, show2(d.k, d.b))])))))),
    h('p', {}, 'Klicken Sie auf die Angabe, die Sie behalten wollen. Leere Felder werden ergänzt; Ehen, Kinder, Notizen und Bilder beider Personen bleiben erhalten.')],
  [btn('Verbinden', async () => { if (!(await needUser())) return; await act('merge_persons', { keep: a, drop: b, take: [...take] }); if (st.person === b) st.person = a; await fixPlace(); toast('Verbunden.', true); close(); if (then) await then(); else await show(); }, true), btn('Nicht verbinden', async () => { if (!(await needUser())) return; await act('ignore_error', { person: Math.min(a, b), code: `pair:${Math.max(a, b)}`, on: true }); close(); if (then) await then(); }), cancel()]);
}
async function mergePick() {
  await pending;
  if (st.person === null) throw 'Bitte zuerst eine Person auswählen.';
  const a = st.person, p = await pickPerson('Mit welcher Person verbinden?', 'OK', (r) => r.id !== a);
  if (p) await mergeTwo(a, p.id);
}
/** Zeigt nach Löschen oder Verbinden wieder auf eine vorhandene Familie. */
async function fixPlace() {
  const db = await data();
  if (!db.p.has(st.person)) st.person = null;
  if (!db.c.has(st.couple) && !(st.couple === null && db.p.has(st.neu?.partner ?? st.neu?.child))) {
    await refreshStatus();
    const von = st.couple !== null && st.von?.couple === st.couple ? st.von.neu.partner ?? st.von.neu.child : null;
    if (db.p.has(von)) { Object.assign(st, { person: von, couple: null, neu: st.von.neu }); return; }
    st.couple = (st.person ? db.couples(st.person)[0]?.id : st.status.first) ?? null;
    st.neu = st.couple === null && st.person ? { partner: st.person } : null;
  }
  if (st.albumCouple && !db.c.has(st.albumCouple)) st.albumCouple = null;
}

// ---- Dateien ----
/** Personen des Dokuments, das gerade zu sehen ist. */
async function viewPersons() {
  const db = await data(), kind = docKind(), o = printOptions(kind), id = st.person;
  if (kind === 'anc') return [id, ...db.line(id, true)];
  if (kind === 'desc' || kind === 'odt') return [id, ...db.line(id, false)];
  if (kind === 'kin') return db.kinship(id, o).map((r) => r.id);
  if (kind === 'list' || kind === 'lab') return people(db, context(), o);
  const c = db.c.get(st.couple);
  return c ? [c.partner1, c.partner2, ...db.children(c)].filter(Boolean) : id ? [id] : [];
}
async function copyDialog() {
  await pending;
  const mine = await viewPersons(), kind = docKind(), o = { who: 'all', format: 'stammbaum' };
  dialog('Familiendatei kopieren/exportieren', h('div', { className: 'gruppe' }, fs('Personen', radios('cp', [['all', `Alle Personen (${st.status.persons})`], ['view', `Personen in ${DOC_NAMES[kind] || 'dieser Familie'} (${mine.length})`], ['group', `Ausgewählte Personen (${group().length})`]], o.who, (v) => { o.who = v; })),
    fs('Dateiformat', radios('cf', [['stammbaum', 'Neue Familiendatei'], ['utf8', 'GEDCOM, für andere Ahnenprogramme'], ['ansi', 'GEDCOM im Windows-Zeichensatz, für alte Programme']], o.format, (v) => { o.format = v; }))),
  [btn('OK', async () => {
    const only = o.who === 'all' ? null : o.who === 'view' ? mine : group();
    if (only && !only.length) throw 'Es sind keine Personen ausgewählt.';
    if (!(await needUser())) return;
    close();
    const ged = o.format !== 'stammbaum', path = await savePath('Kopieren/Exportieren nach', `Kopie.${ged ? 'ged' : 'stammbaum'}`, ged ? 'ged' : 'stammbaum');
    if (!path) return;
    const r = ged ? await call('export_gedcom', { path, only, ansi: o.format === 'ansi' }) : await act('copy_to', { path, only });
    dialog('Fertig', [h('p', {}, `${r.persons} Personen wurden geschrieben nach ${path}`), r.media ? h('p', {}, `Bilder: ${r.media}, im Ordner neben der GEDCOM-Datei.`) : null, r.replaced ? h('p', { className: 'warn' }, `${r.replaced} Zeichen gibt es im Windows-Zeichensatz nicht; dort steht ein Fragezeichen.`) : null], [btn('OK', close, true)]);
  }, true), cancel()]);
}
async function importGedcom() {
  if (!(await needUser())) return;
  const source = await openPath('GEDCOM-Datei auswählen', ['ged', 'GED']);
  if (!source) return;
  const target = await savePath('Neue Familiendatei speichern unter', 'Import.stammbaum', 'stammbaum');
  if (!target) return;
  const r = await act('import_gedcom', { source, target });
  opened(target);
  await start();
  report2('Übernahme abgeschlossen', `${r.persons} Personen und ${r.couples} Ehen wurden übernommen. Die GEDCOM-Datei ist unverändert.`, r.findings);
}
const report2 = (title, text, findings) => dialog(title, [h('p', {}, text), findings?.length ? [h('p', {}, `${findings.length} Stellen bitte ansehen:`), h('div', { className: 'scroll', style: 'max-height:40vh' }, h('ul', {}, findings.map((x) => h('li', {}, x))))] : null], [btn('OK', close, true)]);
async function appendFile() {
  await pending;
  if (!(await needUser())) return;
  const path = await openPath('Datei anhängen', ['stammbaum', 'ftw', 'FTW', 'fbk', 'FBK', 'ged', 'GED']);
  if (!path || !(await confirmBox('Datei anhängen', `Alle Personen aus ${path.split(/[\\/]/).pop()} an diese Familiendatei anhängen? Vorher wird gesichert. Die andere Datei wird nur gelesen.`, 'Anhängen'))) return;
  const r = await act('append', { path });
  await duplicates(new Set(r.ids), h('p', { className: 'warn' }, `${r.persons} Personen und ${r.couples} Ehen wurden angehängt.${r.findings.length ? ` ${r.findings.length} Hinweise beim Lesen.` : ''}`));
}
async function fileStatus() {
  await pending;
  await refreshStatus();
  const s = st.status, n = (x) => Number(x).toLocaleString('de-DE');
  const rows = [['Familiendatei', s.path], ['Größe', `${n(Math.round(s.bytes / 1024))} KB`], ['Personen', n(s.persons)], ['Textdatensätze', n(s.notes)], ['Bilder/Objekte', n(s.media)], ['Letzte Sicherung', s.backup ? when(s.backup.at) : 'keine']];
  dialog('Familiendateistatus', h('table', {}, h('tbody', {}, rows.map(([a, b]) => h('tr', {}, h('th', { scope: 'row' }, a), h('td', {}, b))))), [btn('OK', close, true)]);
}
async function deleteMany() {
  await pending;
  const ids = await viewPersons(), kind = docKind(), db = await data();
  if (kind === 'family' || !kind) throw 'Bitte zuerst eine Tafel oder Liste mit den Personen öffnen, die gelöscht werden sollen.';
  if (ids.length >= db.p.size) throw 'Mit „Personen löschen“ können Sie nicht alle Personen aus der Familiendatei löschen.';
  if (!(await confirmBox(`Personen in ${DOC_NAMES[kind]} löschen`, `${ids.length} Personen mit allen Angaben löschen? Vorher wird gesichert, und der Verlauf kann den Vorgang zurücknehmen.`, 'Löschen')) || !(await needUser())) return;
  await call('backup_now');
  await act('delete_persons', { ids });
  await fixPlace();
  await go('family');
  toast(`${ids.length} Personen gelöscht. „Rückgängig“ holt sie zurück.`, true);
}

// ---- Ehepartner und Eltern ----
const listBox = (rows, size = 7) => h('select', { size, className: 'liste' }, rows.map(([v, t]) => h('option', { value: v }, t)));
async function otherSpouses(id) {
  await pending;
  const db = await data(), p = db.p.get(id), cs = db.couples(id), box = listBox(cs.map((c, i) => [c.id, `${i === 0 ? '✓ ' : '   '}${personName(db, db.partner(c, id))}${c.start_date ? `, ${db.date(c.start_date)}` : ''}`]));
  if (cs.length) box.value = cs.some((c) => c.id === st.couple) ? st.couple : cs[0].id;
  const to = async (c) => { close(); st.person = id; st.couple = c; await go('family'); };
  box.addEventListener('dblclick', () => box.value && guard(to)(Number(box.value)));
  dialog(`Ehepartner von ${db.name(p)}`, h('div', { className: 'gruppe' }, h('div', {}, 'Ehepartner wählen, zu dem gewechselt werden soll:'), box, cs.length ? h('div', {}, `✓ Bevorzugter Ehepartner: ${personName(db, db.partner(cs[0], id))}`) : null,
    h('div', { className: 'row' }, btn('Neuen Ehepartner eingeben...', async () => { if (!(await needUser())) return; const name = await ask('Neuer Ehepartner', `Name des Ehepartners von ${db.name(p)}:`); if (name) await to(await act('add_partner', { person: id, name })); }), btn('Vorhandene Person anfügen...', async () => { if (!(await needUser())) return; const q = await pickPerson(`Ehepartner von ${db.name(p)}`, 'OK', (r) => r.id !== id); if (q) await to(await act('link_partners', { person: id, other: q.id })); }),
      cs.length > 1 ? btn('Hervorgehobener Ehepartner als bevorzugter Ehepartner', async () => { if (!box.value) throw 'Bitte zuerst einen Ehepartner anklicken.'; if (!(await needUser())) return; await act('prefer_couple', { person: id, couple: Number(box.value) }); await otherSpouses(id); }) : null)),
  [btn('OK', () => (box.value ? to(Number(box.value)) : close()), true), cancel()]);
}
async function otherParents(id) {
  await pending;
  const db = await data(), p = db.p.get(id), ls = db.up.get(id) || [], name = db.name(p);
  if (!ls.length) return parentsPage(id);
  const text = (c) => `${personName(db, c.partner1)} und ${personName(db, c.partner2)}`;
  // Art der Beziehung wie im alten Programm als Buchstabe, etwa (N) für „Natürlich“.
  const art = (l) => { const c = db.c.get(l.couple_id), k = (i, r) => `${personName(db, i)}${i && r ? ` (${r[0]})` : ''}`; return `${k(c.partner1, l.father_relation)} und ${k(c.partner2, l.mother_relation)}`; };
  const box = listBox(ls.map((l, i) => [l.couple_id, `${i === 0 ? '✓ ' : '   '}${art(l)}`]));
  box.value = ls[0].couple_id;
  const to = async (c) => { close(); st.couple = c; st.person = id; await go('family'); };
  box.addEventListener('dblclick', () => box.value && guard(to)(Number(box.value)));
  dialog(`Eltern von ${name}`, h('div', { className: 'gruppe' }, h('div', {}, 'Eltern, zu denen gewechselt werden soll:'), box, h('div', {}, `✓ Bevorzugte Eltern: ${text(db.c.get(ls[0].couple_id))}`), h('div', { className: 'row' }, btn('Neue Eltern erstellen...', () => newParents(id)), ls.length > 1 ? btn('Hervorgehobene Eltern als bevorzugte Eltern', async () => { if (!(await needUser())) return; await act('prefer_parents', { person: id, couple: Number(box.value) }); await otherParents(id); }) : null)),
    [btn('OK', () => to(Number(box.value)), true), cancel()]);
}
async function newParents(id) {
  const db = await data(), up = db.parents(id, true), rel = st.status.relations, o = { kind: 'both', f: 'Natürlich', m: 'Natürlich' };
  const kinds = [['both', 'Zwei neue Elternteile'], ...(up.mother ? [['father', `Weiterer Vater (mit ${personName(db, up.mother)} als Mutter)`]] : []), ...(up.father ? [['mother', `Weitere Mutter (mit ${personName(db, up.father)} als Vater)`]] : [])];
  const box = h('div', { className: 'gruppe' });
  const draw = () => box.replaceChildren(fs('Erstellen', radios('np', kinds, o.kind, (v) => { o.kind = v; draw(); })), fs(`Beziehung von ${db.name(db.p.get(id))}`, select('Beziehung zum Vater:', rel.map((r) => [r, r]), o.f, (v) => { o.f = v; }), select('Beziehung zur Mutter:', rel.map((r) => [r, r]), o.m, (v) => { o.m = v; })));
  draw();
  dialog('Neue Eltern erstellen', box, [btn('OK', async () => {
    if (!(await needUser())) return;
    st.couple = await act('add_more_parents', { child: id, with: o.kind === 'both' ? null : o.kind === 'father' ? up.mother : up.father, with_is_father: o.kind === 'mother', father_relation: o.f, mother_relation: o.m });
    close();
    await go('family');
  }, true), cancel()]);
}

// ---- Sammelalbum ----
async function album(o) {
  await pending;
  st.albumCouple = o.couple || null;
  if (o.person) st.person = o.person;
  return go('album');
}
const albumOwner = () => (st.albumCouple ? { couple: st.albumCouple } : { person: st.person });
const albumMedia = (db) => [...((st.albumCouple ? db.mediaC.get(st.albumCouple) : db.media.get(st.person)) || [])].sort((a, b) => a.position - b.position || a.id - b.id);
views.album = async () => {
  const db = await data(), list = albumMedia(db), free = st.albumCouple ? [] : db.t.media.filter((m) => !m.person_id && !m.couple_id);
  const c = db.c.get(st.albumCouple), title = c ? [c.partner1, c.partner2].filter(Boolean).map((i) => personName(db, i)).join(' und ') : personName(db, st.person);
  const pic = async (m, i, all) => {
    const src = m.mime.startsWith('image/') ? await mediaUrl(m) : null;
    const move = async (d) => { if (!(await needUser())) return; const n = all.map((x) => x.id), j = i + d; [n[i], n[j]] = [n[j], n[i]]; await act('order_media', { order: n }); await show(); };
    return h('figure', { className: m.id === st.mediaId ? 'mark' : '', onclick: (e) => { st.mediaId = m.id; document.querySelectorAll('figure.mark').forEach((x) => x.classList.remove('mark')); e.currentTarget.classList.add('mark'); } }, src ? h('img', { src, alt: m.title, ondblclick: () => play(all, i) }) : h('p', {}, `Objekt ohne Vorschau (${m.mime})`), rowField('media', m, 'title', `Bildtitel ${i + 1}`, { placeholder: 'Bildtitel' }),
      h('div', { className: 'row noprint' }, btn('Mehr...', () => mediaInfo(m.id)), all === list ? [h('button', { type: 'button', className: 'klein', title: 'Nach vorn', 'aria-label': 'Nach vorn', disabled: !i, onclick: guard(() => move(-1)) }, '◄'), h('button', { type: 'button', className: 'klein', title: 'Nach hinten', 'aria-label': 'Nach hinten', disabled: i === all.length - 1, onclick: guard(() => move(1)) }, '►')] : btn('Hierher zuordnen', async () => { if (!(await needUser())) return; await act('set_field', { table: 'media', id: m.id, field: 'person_id', old: '', new: String(st.person) }); await show(); })));
  };
  return page(`Sammelalbum für ${title}`, [list.length ? h('div', { className: 'pics' }, await Promise.all(list.map(pic))) : h('p', {}, 'Dieses Sammelalbum enthält noch keine Bilder/Objekte.'),
    free.length ? [h('h2', {}, 'Ohne Zuordnung'), h('div', { className: 'pics' }, await Promise.all(free.map(pic)))] : null], false, [btn('Bild aus Datei einfügen...', () => insertMedia(true), true), list.length ? btn('Abspielen', () => play(list.filter((m) => m.in_show), 0)) : null, btn('Druckvorschau', () => openPreview('book'))].filter(Boolean));
};
const base64 = (file) => new Promise((ok, no) => { const r = new FileReader(); r.onload = () => ok(r.result.slice(r.result.indexOf(',') + 1)); r.onerror = () => no(`${file.name} ist nicht lesbar.`); r.readAsDataURL(file); });
async function insertMedia(image) {
  await pending;
  if (st.view !== 'album') { if (st.person === null) throw 'Bitte zuerst eine Person auswählen.'; await album({ person: st.person }); }
  if (!(await needUser())) return;
  const owner = albumOwner(), input = h('input', { type: 'file', multiple: true, accept: image ? 'image/*' : '', hidden: true, id: 'datei' });
  document.body.append(input);
  input.addEventListener('change', guard(async () => {
    const files = [...input.files];
    input.remove();
    for (const f of files) await act('add_media', { owner, title: f.name.replace(/\.[^.]+$/, ''), data: await base64(f) });
    await show();
    if (files.length) toast(files.length === 1 ? 'Eingefügt.' : `${files.length} Bilder/Objekte eingefügt.`, true);
  }));
  input.addEventListener('cancel', () => input.remove());
  input.click();
}
async function mediaInfo(id = st.mediaId) {
  await pending;
  const db = await data(), m = db.t.media.find((x) => x.id === id);
  if (!m) throw 'Bitte zuerst ein Bild/Objekt anklicken.';
  const again = () => mediaInfo(id);
  const f = (name, label, extra) => { const el = rowField('media', m, name, label, { id: `b_${name}`, after: again, ...extra }); return [h('label', { htmlFor: el.id }, `${label}:`), el]; };
  const flag = (k, t) => check(t, !!m[k], async (on) => { if (!(await needUser())) return again(); await (k.startsWith('for_') ? act('prefer_media', { id, purpose: k, on }) : act('set_field', { table: 'media', id, field: k, old: String(m[k]), new: on ? '1' : '0' })); return again(); });
  dialog('Mehr zum Bild/Objekt', [h('div', { className: 'form' }, f('title', 'Bildtitel'), f('category', 'Kategorie', { quick: 'kategorie' }), f('date', 'Herkunftsdatum', { shown: db.date(m.date), date: true }), f('kind', 'Typ', { options: ['', 'Bild', 'Foto-CD-Bild', 'Sound-Clip', 'Tabelle', 'Video-Clip', 'TV-Dokument', 'Anderes OLE-Objekt', 'Foto', 'Dokument', 'Zeichnung', 'Karte', 'Wappen'] }), f('description', 'Beschreibung', { area: true })),
    fs('Drucken', flag('in_print', 'In Sammelalbumausdruck angeben'), flag('for_tree1', 'Bevorzugtes Bild/Objekt 1 für Tafeln'), flag('for_tree2', 'Bevorzugtes Bild/Objekt 2 für Tafeln'), flag('for_tree3', 'Bevorzugtes Bild/Objekt 3 für Tafeln'), flag('for_label', 'Bevorzugtes Bild/Objekt für Etiketten/Karten'), flag('for_sheet', 'Bevorzugtes Bild/Objekt für Familienblätter')), fs('Sammelalbum abspielen', flag('in_show', 'Beim Abspielen angeben'))],
  [btn('OK', close, true), btn('Bild/Objekt löschen...', async () => { if (!(await confirmBox('Löschen', `„${m.title || 'ohne Titel'}“ aus dem Sammelalbum löschen? Über den Verlauf lässt sich das zurücknehmen.`, 'Löschen')) || !(await needUser())) return; await act('delete_media', { id }); await show(); })], guard(async () => { await pending; await show(); }));
}
function play(list, i = 0) {
  if (!list.length) throw 'In diesem Sammelalbum ist nichts zum Abspielen vorgesehen.';
  let timer, run = false, sek = Number(store.get('schau_sek')) || 5;
  const box = h('div', { className: 'schau' }), auto = btn('Automatisch', () => { run = !run; auto.textContent = run ? 'Anhalten' : 'Automatisch'; tick(); });
  const tick = () => { clearTimeout(timer); if (run) timer = setTimeout(() => step(1), sek * 1000); };
  const draw = guard(async () => { const m = list[i], src = m.mime.startsWith('image/') ? await mediaUrl(m) : null; box.replaceChildren(src ? h('img', { src, alt: m.title }) : h('p', {}, 'Objekt ohne Vorschau'), h('div', {}, [m.title, m.date && dateText(m.date, st.status.settings)].filter(Boolean).join(', '))); });
  const step = (d) => { i = (i + d + list.length) % list.length; draw(); tick(); };
  dialog('Sammelalbum abspielen', [box, h('div', { className: 'form', style: 'margin-top:10px' }, line('Zeit zwischen Bildern/Objekten (in Sekunden):', String(sek), (v) => { sek = whole(v, 1, 600, 'Zeit'); store.set('schau_sek', String(sek)); tick(); }))], [btn('Zurück', () => step(-1)), auto, btn('Weiter', () => step(1), true), btn('Schließen', close)], () => clearTimeout(timer));
  draw();
}

// ---- Quellen ----
const SOURCE_NAMES = { name: 'Name', birth: 'Geburt', death: 'Tod', start: 'Heirat', end: 'Ende der Ehe', other: 'Fakt zur Heirat', occupation: 'Beruf', cause: 'Todesursache', address: 'Adresse', medical: 'Medizinische Informationen', note: 'Notizen' };
/** Welche Quelle gehört zu einem Feld der Eingabemaske? */
function sourceOf(table, name) {
  if (table === 'couple') return /^(start|end|other)_/.exec(name)?.[1];
  if (table !== 'person') return null;
  if (/^(street|city|region|postcode|country|phone)/.test(name)) return 'address';
  if (name === 'cause_of_death') return 'cause';
  if (/^(medical|height|weight)/.test(name)) return 'medical';
  return /^(birth|death)_/.exec(name)?.[1] || (['name', 'occupation'].includes(name) ? name : null);
}
async function sourceDialog() {
  await pending;
  const s = st.src;
  if (!s) throw 'Bitte zuerst in das Feld klicken, zu dem die Quelle gehört.';
  const db = await data(), couple = 'couple' in s.owner, id = couple ? s.owner.couple : s.owner.person, old = db.src(id, s.field, couple);
  const who = couple ? [db.c.get(id)?.partner1, db.c.get(id)?.partner2].filter(Boolean).map((x) => personName(db, x)).join(' und ') : personName(db, id);
  const label = s.field.startsWith('event') ? st.status.labels[Number(s.field.slice(5)) - 1] : SOURCE_NAMES[s.field];
  const area = h('textarea', { id: 'quelle', value: old, style: 'height:180px' });
  const back = $('#dlg').open && st.reopen;
  dialog(`Quelle: ${label}`, [h('label', { htmlFor: 'quelle' }, `Woher stammt die Angabe „${label}“ zu ${who}?`), area], [btn('OK', async () => { if (area.value !== old) { if (!(await needUser())) return; await act('set_source', { owner: s.owner, field: s.field, old, new: area.value }); } close(); await (back ? back() : show()); }, true), btn('Abbrechen', () => { close(); return back ? back() : undefined; })]);
  quick(area, 'quellen');
  area.focus();
}

// ---- Schnellfelder ----
const FACTS = Array.from({ length: 13 }, (_, i) => `fakt${i + 1}`);
const QUICK = { adresse: 'Adreßfelder', orte: 'Geburts-, Todes- und Heiratsorte', tod: 'Todesursache', ...Object.fromEntries(FACTS.map((k, i) => [k, `Fakt ${i + 1} - Bemerkung/Ort`])), namen: 'Namensfelder', kategorie: 'Bild-/Objektkategorie', quellen: 'Quellen' };
const quickOn = () => { const own = readJson('schnell', {}); return { orte: true, adresse: true, tod: true, ...Object.fromEntries(FACTS.map((k) => [k, !!own.fakten])), namen: false, kategorie: true, quellen: false, ...own }; };
const quickKind = (table, name) => (/_place$/.test(name) ? 'orte' : /^(street|city|region|country)/.test(name) ? 'adresse' : { cause_of_death: 'tod', name: 'namen', category: 'kategorie' }[name]);
/** Ergänzt beim Tippen aus den letzten 50 Einträgen; der ergänzte Teil ist markiert und verschwindet mit der nächsten Taste. */
function quick(el, kind) {
  const key = `schnell_${kind}`;
  el.addEventListener('input', (e) => {
    if (e.inputType !== 'insertText' || !quickOn()[kind] || el.selectionStart !== el.value.length || el.value.length < 2) return;
    const typed = el.value, hit = [...readJson(key, [])].sort((a, b) => a.localeCompare(b, 'de')).find((x) => x.toLowerCase().startsWith(typed.toLowerCase()));
    if (hit && hit.length > typed.length) { el.value = typed + hit.slice(typed.length); el.setSelectionRange(typed.length, el.value.length); }
  });
  el.addEventListener('change', () => { const v = el.value.trim(); if (v) store.set(key, JSON.stringify([v, ...readJson(key, []).filter((x) => x !== v)].slice(0, 50))); });
}

// ---- Voreinstellungen ----
/** Speichert geänderte Einstellungen der Familiendatei. */
async function saveSettings(o) {
  const cur = st.status.settings, diff = Object.entries(o).filter(([k, v]) => (cur[k] || '') !== v);
  if (diff.length && !(await needUser())) return;
  for (const [key, value] of diff) await act('set_setting', { key, value });
  close();
  await refreshStatus();
  await show();
}
const PREFS = {
  start() {
    const o = { last: store.get('start') !== 'nein', updates: store.get('updates') !== 'nein' };
    dialog('Voreinstellungen: Start', h('div', { className: 'gruppe' }, check('Zuletzt benutzte Familiendatei beim Start öffnen', o.last, (v) => { o.last = v; }), check('Beim Start nach Updates suchen (fragt bei GitHub nach, ohne Familiendaten)', o.updates, (v) => { o.updates = v; }), fs('Dateien', h('p', {}, 'Sicherungskopien entstehen von selbst: beim Öffnen, beim Schließen und vor jedem größeren Vorgang. Jede wird nach dem Schreiben geprüft. Das lässt sich nicht abschalten.'), btn('Sicherungen ansehen', () => { close(); return go('safe'); }))), [btn('OK', () => { store.set('start', o.last ? '' : 'nein'); store.set('updates', o.updates ? '' : 'nein'); close(); }, true), cancel()]);
  },
  fields() {
    const s = st.status.settings, labels = [...st.status.labels], o = Object.fromEntries(Object.keys(FIELD_NAMES).map((k) => [k, s[k] || '']));
    const T2 = { husband: 'Ehemann:', wife: 'Ehefrau:', marriage: 'Heirat:', married: 'Verheiratet:', other: 'Fakt zur Heirat:', circa: 'Ca.:', place: 'in:' };
    dialog('Voreinstellungen: Feldnamen', h('div', { className: 'zwei gleich' }, h('div', { className: 'gruppe' }, labels.map((l, i) => line(`Fakt ${i + 1}:`, l, (v) => { labels[i] = v; }))), h('div', { className: 'gruppe' }, Object.entries(T2).map(([k, t]) => line(t, o[k] || FIELD_NAMES[k], (v) => { o[k] = v === FIELD_NAMES[k] ? '' : v; })))), [btn('Alles außer den Fakten auf Standard', () => saveSettings(Object.fromEntries(Object.keys(o).map((k) => [k, ''])))), btn('OK', async () => { if (labels.some((l, i) => l !== st.status.labels[i])) { if (!(await needUser())) return; await act('set_labels', { labels }); } await saveSettings(o); }, true), cancel()]);
  },
  dates() {
    const s = st.status.settings, o = { date_order: s.date_order || '', date_style: s.date_style || '', units: s.units || '', double_year: s.double_year || '' }, demo = h('b');
    const box = h('div', { className: 'gruppe' });
    const draw = () => { demo.textContent = dateText('1921-03-12', { ...s, ...o }); box.replaceChildren(fs('Datumsformat', radios('do', [['', 'Tag, Monat, Jahr'], ['MTJ', 'Monat, Tag, Jahr']], o.date_order, (v) => { o.date_order = v; draw(); }), select('Stil:', [['', '12. März 1921'], ['kurz', '12. Mär 1921'], ...(o.date_order ? [] : [['punkt', '12.03.1921']])], o.date_style, (v) => { o.date_style = v; draw(); }), h('div', {}, 'Beispiel: ', demo)), fs('Maßsystem', radios('ma', [['', 'Metrisch (cm, kg)'], ['englisch', 'Englisch (Fuß, Pfund)']], o.units, (v) => { o.units = v; })), fs('Doppelte Daten', line('Stichjahr (leer = keine doppelten Daten):', o.double_year, (v) => { o.double_year = v && String(whole(v, 1500, 1930, 'Stichjahr')); }), h('p', {}, 'Tage vom 1. Januar bis 24. März bis zu diesem Jahr stehen dann als 1731/32. In England und seinen Kolonien galt das bis 1752; für deutsche Daten bleibt das Feld leer.'))); };
    draw();
    dialog('Voreinstellungen: Daten und Maße', box, [btn('OK', () => saveSettings(o), true), cancel()]);
  },
  titles() {
    const s = st.status.settings, o = Object.fromEntries(Object.keys(SALUTATIONS).map((k) => [`sal_${k}`, s[`sal_${k}`] ?? '']));
    const row = (k, t) => line(t, o[`sal_${k}`] || SALUTATIONS[k], (v) => { o[`sal_${k}`] = v === SALUTATIONS[k] ? '' : v; });
    dialog('Voreinstellungen: Titel', h('div', { className: 'gruppe' }, h('div', { className: 'zwei gleich' }, fs('Männer', row('m_married', 'Verheiratet:'), row('m_single', 'Unverheiratet:'), row('m_child', 'Kinder:')), fs('Frauen', row('w_married', 'Verheiratet:'), row('w_single', 'Unverheiratet:'), row('w_child', 'Kinder:'))), line('Kinder sind Personen unter ... Jahren:', o.sal_age || SALUTATIONS.age, (v) => { o.sal_age = String(whole(v, 1, 99, 'Alter')); })), [btn('OK', () => saveSettings(o), true), btn('Standardwerte verwenden', () => saveSettings(Object.fromEntries(Object.keys(o).map((k) => [k, ''])))), cancel()]);
  },
  quick() {
    const o = quickOn(), box = h('div', { className: 'gruppe' });
    const draw = () => box.replaceChildren(fs('Schnellfelder verwenden für', Object.entries(QUICK).map(([k, t]) => check(t, o[k], (v) => { o[k] = v; })), h('div', { className: 'row' }, btn('Alle', () => { for (const k in QUICK) o[k] = true; draw(); }), btn('Keine', () => { for (const k in QUICK) o[k] = false; draw(); }))), h('p', {}, 'Beim Tippen ergänzt das Programm aus den letzten 50 Einträgen des Feldes. Die Entf-Taste entfernt den Vorschlag.'));
    draw();
    dialog('Voreinstellungen: Schnellfelder', box, [btn('OK', () => { store.set('schnell', JSON.stringify(o)); close(); }, true), cancel()]);
  },
  errors() {
    const o = { names: true, dates: true, ...readJson('pruefung', {}) };
    dialog('Voreinstellungen: Fehlerüberprüfung', h('div', { className: 'gruppe' }, fs('Zu überprüfende Fehler bei der Dateneingabe', check('Namensfehler', o.names, (v) => { o.names = v; }), check('Unwahrscheinliche Geburts-, Todes- und Heiratsdaten', o.dates, (v) => { o.dates = v; }))), [btn('OK', () => { store.set('pruefung', JSON.stringify(o)); st.known = null; close(); }, true), cancel()]);
  },
  help() {
    const o = { tips: store.get('tips') !== 'nein' };
    dialog('Voreinstellungen: Hilfesymbole', h('div', { className: 'gruppe' }, check('Tips zur Symbolleiste anzeigen', o.tips, (v) => { o.tips = v; })), [btn('OK', () => { store.set('tips', o.tips ? '' : 'nein'); close(); tips(); }, true), cancel()]);
  },
};
function tips() { const on = store.get('tips') !== 'nein'; document.querySelectorAll('#tools button').forEach((b) => { b.dataset.tip ||= b.title; b.title = on ? b.dataset.tip : ''; }); }
async function zoomDialog() {
  const kind = docKind();
  if (!kind || st.view === 'family' || st.view === 'album') throw 'Zoom gibt es in den Tafeln, Listen und in der Druckvorschau.';
  let z = String(printOptions(kind).zoom);
  dialog('Zoom', h('div', { className: 'gruppe' }, radios('zo', ZOOMS, z, (v) => { z = v; })), [btn('OK', async () => { saveOptions(kind, { ...printOptions(kind), zoom: z }); close(); await show(); }, true), cancel()]);
}
/** Sucht nach einer neueren Ausgabe. Beim Start stören weder Fehler noch „alles aktuell“. */
async function findUpdate(asked) {
  let u;
  try { u = await T.core.invoke('update_check'); } catch (e) { if (asked) throw e; return; }
  if (!u) { if (asked) toast('Du hast die neueste Version.', true); return; }
  if (!asked && store.get('update_nicht') === u.version) return;
  const show = () => updateDialog(u);
  if (asked) { show(); return; }
  const n = $('#hinweis');
  n.replaceChildren(h('span', {}, `Es gibt ein Update: Version ${u.version}`), btn('Ansehen...', () => { n.hidden = true; show(); }, true), btn('Später', () => { n.hidden = true; }));
  n.hidden = false;
}
function updateDialog(u) {
  dialog('Update verfügbar', h('div', { className: 'gruppe' }, h('p', {}, `Version ${u.version} ist erschienen. Du benutzt Version ${u.current}.`), u.notes && h('p', { style: 'white-space:pre-line;max-height:40vh;overflow:auto' }, u.notes), h('p', {}, 'Vor dem Einspielen wird deine Familiendatei gesichert. Danach startet das Programm neu.')),
    [btn('Jetzt installieren', () => installUpdate(u), true), btn('Später', close), btn('Diese Version überspringen', () => { store.set('update_nicht', u.version); close(); })]);
}
async function installUpdate(u) {
  await pending;
  const path = st.status.path, bar = h('progress', { max: 100, value: 0, style: 'width:100%' }), text = h('p', {}, 'Das Update wird geladen...');
  // Während des Einspielens darf nichts mehr eingegeben werden.
  const d = dialog('Update wird installiert', [text, bar]);
  d.querySelector('header button').remove();
  d.oncancel = (e) => e.preventDefault();
  const progress = new T.core.Channel();
  progress.onmessage = (n) => { bar.value = n; if (n >= 100) text.textContent = 'Die Familiendatei wird gesichert, dann startet das Programm neu...'; };
  try { await T.core.invoke('update_install', { version: u.version, progress }); } catch (e) {
    d.close();
    // Die Familiendatei kann schon geschlossen sein.
    if (path && !(await call('status', { user: user() })).open) await call('open', { path });
    await start();
    throw e;
  }
}
/** Freigabe der Familiendatei für KI-Programme (MCP). Nur lesend, ab Werk aus. */
async function kiDialog() {
  let s = await call('ki_status');
  const an = s.hier && s.freigabe.an, w = { an, lebende: an && s.freigabe.lebende, notizen: an && s.freigabe.notizen };
  const box = h('div', { className: 'gruppe' });
  const exe = s.eintrag.command, lose = /AppTranslocation|^\/Volumes\//.test(exe);
  const kopie = (t, text) => btn(t, async () => { await navigator.clipboard.writeText(text); toast('Kopiert.', true); });
  const wahl = (k, t, hint) => { const c = check(t, w[k], (v) => { w[k] = v; draw(); }); return h('div', {}, c, h('p', { className: 'klein' }, hint)); };
  const draw = () => {
    const nur = `${s.lebende} von ${s.personen} Personen leben vermutlich noch.`;
    box.replaceChildren(
      h('p', {}, 'Ein KI-Programm wie Claude kann Fragen zu deiner Familiendatei beantworten, zum Beispiel „Wer hatte die meisten Söhne?“. Es kann nur lesen und nichts ändern.'),
      h('p', {}, h('b', {}, 'Was die KI liest, geht an ihren Anbieter.'), ' Adressen, Telefonnummern, medizinische Angaben und Bilder gibt das Programm nie heraus.'),
      ...(s.freigabe.an && !s.hier ? [h('p', {}, `Zurzeit ist eine andere Datei freigegeben: ${s.freigabe.datei}. Mit OK gilt die Auswahl hier nur noch für die geöffnete Datei.`)] : []),
      wahl('an', 'Diese Familiendatei für KI-Programme freigeben', 'Lässt sich jederzeit wieder abschalten und wirkt sofort.'),
      ...(w.an ? [
        wahl('lebende', 'Auch lebende Personen', `${nur} Ohne Haken sieht die KI von ihnen nur, dass es sie gibt. Frag sie am besten vorher.`),
        wahl('notizen', 'Auch Notizen, Quellen und Texte zu Ereignissen', 'Darin können auch Namen lebender Personen stehen.'),
      ] : []));
  };
  draw();
  const speichern = async () => { s = await call('ki_set', w); };
  const verbinden = () => dialog('Mit KI-Programm verbinden', h('div', { className: 'gruppe' },
    lose && h('p', {}, h('b', {}, 'Bitte das Programm zuerst in den Ordner „Programme“ ziehen und von dort starten.'), ' Sonst findet die KI es später nicht mehr.'),
    h('h2', {}, 'Claude Desktop'),
    s.claude === null ? h('p', {}, 'Auf diesem Rechner nicht gefunden. In Claude lässt sich der Eintrag unter Einstellungen, Entwickler, „Konfiguration bearbeiten“ von Hand einfügen.')
      : h('p', {}, s.claude ? 'Ist eingetragen. Falls die Anbindung in Claude fehlt, Claude ganz beenden und neu starten.' : 'Der Knopf trägt die Anbindung in die Einstellungen von Claude ein. Danach Claude ganz beenden und neu starten.'),
    h('div', { className: 'row' }, s.claude === false ? btn('In Claude eintragen', async () => { await call('ki_claude'); s = await call('ki_status'); toast('Eingetragen. Bitte Claude ganz beenden und neu starten.', true); verbinden(); }, true) : null,
      kopie('Eintrag kopieren', JSON.stringify({ mcpServers: { familienstammbaum: s.eintrag } }, null, 2))),
    h('h2', {}, 'Claude Code'), h('p', {}, 'Diesen Befehl in das Terminal einfügen:'),
    h('div', { className: 'row' }, kopie('Befehl kopieren', ['claude mcp add --scope user familienstammbaum --', ...[exe, ...s.eintrag.args].map((x) => `"${x}"`)].join(' '))),
    h('h2', {}, 'Andere Programme'), h('p', {}, 'Jedes Programm, das MCP über „stdio“ unterstützt, kann dieselben Angaben verwenden:'),
    h('pre', { style: 'white-space:pre-wrap;overflow-wrap:anywhere;font-size:13px' }, `${exe}\n${s.eintrag.args.join('\n')}`)), [btn('Schließen', close, true)]);
  dialog('KI-Anbindung', box, [btn('OK', async () => { await speichern(); close(); toast(w.an ? 'Die Familiendatei ist für KI-Programme freigegeben.' : 'Die KI-Anbindung ist ausgeschaltet.', true); }, true),
    btn('Verbinden...', async () => { await speichern(); verbinden(); }), cancel()]);
}
function helpDialog() {
  const rows = [['F2', 'Personenindex öffnen, Name tippen, Eingabetaste'], ['Strg+S', 'Nach Person suchen'], ['Strg+Q', 'Quelle zum aktuellen Feld'], ['Strg+Z', 'Letzten Vorgang rückgängig machen'], ['Strg+D', 'Drucken'], ['Strg+N / Strg+F', 'Neue Familiendatei / Familiendatei öffnen'], ['Alt+F1', 'Familiendateistatus'], ['Eingabetaste', 'Feld übernehmen'], ['Esc', 'Eingabe im Feld verwerfen']];
  const more = [['Stammbaum', 'Der Knopf „Baum“ zeichnet alle Personen als Baum. Ein Klick auf ein Blatt öffnet die Familienseite, Ziehen verschiebt, die Lupen oder zwei Finger vergrößern. Kinder wachsen am Zweig des Vaters weiter; hat nur die Mutter bekannte Eltern, an ihrem. Funde aus den Kirchenbüchern sind blau und tragen einen Stern, ihre Belege stehen unter „Mehr“ bei den Notizen. Beginnt die Notiz einer Person nicht mehr mit „Kirchenbuch: neu“, verschwindet die Kennzeichnung.'], ['Daten eingeben', 'Alles wird beim Verlassen des Feldes gespeichert. Daten gehen als 12.3.1921, März 1921, 1921, ca. 1900, vor 1900, nach 1900, 1700-1799 oder ? für nicht bekannt.'], ['Zu Eltern und Kindern', 'Die Reiter am rechten Rand der Familienseite führen zu den Eltern und zu den Familien der Kinder.'], ['KI-Anbindung', 'Unter „Voreinst.“ lässt sich die Familiendatei für KI-Programme wie Claude freigeben, nur zum Lesen. Ab Werk ist das ausgeschaltet.'], ['Tafeln und Listen', 'Doppelklick auf einen Namen öffnet die Familienseite. „Inhalt“ und „Format“ bestimmen, was darin steht und wie es aussieht.'], ['Viele auf einmal drucken', '„Datei“, „Stapeldrucken“: dasselbe Dokument für ausgewählte Personen.'], ['Etwas ging schief', '„Rückgängig“ nimmt Vorgänge einzeln zurück. Der Verlauf zeigt, wer wann was geändert hat. Unter „Sichern“ liegen geprüfte Sicherungen.']];
  dialog('Hilfe', [h('h2', { style: 'margin-top:0' }, 'Tasten'), h('table', {}, h('tbody', {}, rows.map(([a, b]) => h('tr', {}, h('th', { scope: 'row' }, a), h('td', {}, b))))), more.map(([a, b]) => [h('h2', {}, a), h('p', {}, b)]), h('p', {}, 'Auf dem Mac steht die Befehlstaste (⌘) für Strg.')], [btn('Schließen', close, true)]);
}
