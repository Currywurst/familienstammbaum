'use strict';
// Oberfläche. Text aus der Datenbank kommt immer als Textknoten in die Seite, nie als HTML.
const T = window.__TAURI__;
const $ = (s) => document.querySelector(s);
const st = { couple: null, neu: null, person: null, view: 'family', status: {}, db: null, dataNo: 0 };
const store = { get: (k) => localStorage.getItem(k) || '', set: (k, v) => localStorage.setItem(k, v) };

/** Befehle, die nur lesen. Nach allen anderen wird der Bestand neu geholt. */
const READS = new Set(['status', 'index', 'person', 'family', 'couple_for', 'ancestors', 'descendants', 'calendar', 'unassigned', 'import_info', 'history', 'parse_date', 'tables', 'export_gedcom', 'copy_to', 'backup_now', 'backups', 'plugins', 'run_plugin']);
async function call(cmd, args = {}) {
  if (READS.has(cmd)) return send(cmd, args);
  // Auch ein gescheiterter Befehl macht den Bestand ungültig; er könnte teilweise von anderen stammen.
  try { return await send(cmd, args); } finally { st.db = null; st.dataNo += 1; }
}
async function send(cmd, args) {
  if (T) return T.core.invoke('call', { cmd, args });
  const r = await (await fetch('/call', { method: 'POST', body: JSON.stringify({ cmd, args }) })).json();
  if (r.err) throw r.err;
  return r.ok;
}
const user = () => store.get('user');
const act = (cmd, args) => call(cmd, { user: user(), ...args });

function h(tag, props = {}, ...kids) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (v === undefined || v === null || v === false) continue;
    if (k.startsWith('on')) e.addEventListener(k.slice(2), v);
    else if (k in e && !k.startsWith('aria') && !['list', 'style', 'form'].includes(k)) e[k] = v;
    else e.setAttribute(k, v === true ? '' : v);
  }
  e.append(...kids.flat(9).filter((x) => x !== null && x !== undefined && x !== false));
  return e;
}
/** Bild aus dem alten Programm. */
const pict = (n, w, ht) => h('img', { src: `bild/${n}.png`, alt: '', width: w, height: ht, className: 'px' });

let toastTimer, verdraengt = null;
function toast(msg, good) {
  const t = $('#toast');
  t.textContent = String(msg);
  t.className = good ? 'good' : '';
  t.hidden = false;
  // Im Dialog muss die Meldung über dem Hintergrund liegen.
  ($('#dlg').open ? $('#dlg') : document.body).append(t);
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => { t.hidden = true; }, good ? 3000 : 9000);
}
const guard = (f) => async (...a) => { try { return await f(...a); } catch (e) { toast(e?.message || e); return undefined; } };

/** Zeigt einen Dialog. Ein schon offener wird ersetzt, ohne dass sein `onclose` läuft.
 *  Eine Frage gilt dann als abgebrochen (`verdraengt`): Bliebe sie offen, wartete `pending` für immer und nichts ginge mehr. */
function dialog(title, body, buttons = [], onclose) {
  const d = $('#dlg'), weg = verdraengt;
  verdraengt = null;
  weg?.();
  document.body.append($('#toast'));
  d.replaceChildren(
    h('header', {}, title, h('button', { type: 'button', onclick: () => d.close(), 'aria-label': 'Schließen' }, '✕')),
    h('div', { className: 'b' }, body), buttons.length ? h('div', { className: 'f' }, buttons) : null || '');
  // Das Ereignis „close“ kommt verspätet und träfe schon den nächsten Dialog. Deshalb wird sofort aufgeräumt.
  d.close = () => {
    if (!d.open) return;
    HTMLDialogElement.prototype.close.call(d);
    verdraengt = null;
    document.body.append($('#toast'));
    const f = onclose;
    onclose = null;
    f?.();
  };
  d.oncancel = (e) => { e.preventDefault(); d.close(); };
  d.className = '';
  if (!d.open) d.showModal();
  return d;
}
const btn = (t, f, main) => h('button', { type: 'button', className: main ? 'main' : '', onclick: guard(f) }, t);

/** Fragt Text ab; liefert null bei Abbruch. */
function ask(title, label, value = '', extra) {
  return new Promise((done) => {
    const i = h('input', { id: 'ask', value });
    const ok = () => { const v = i.value.trim(); if (v) { result = v; $('#dlg').close(); } else { toast('Bitte zuerst etwas eintragen.'); i.focus(); } };
    let result = null;
    // Ohne `preventDefault` drückt dieselbe Taste noch den ersten Knopf des Dialogs, der danach erscheint.
    i.addEventListener('keydown', (e) => { if (e.key === 'Enter') { e.preventDefault(); ok(); } });
    dialog(title, [h('label', { htmlFor: 'ask' }, label), i, extra], [btn('OK', ok, true), btn('Abbrechen', () => $('#dlg').close())], () => done(result));
    verdraengt = () => done(null);
    i.focus();
    i.select();
  });
}
function confirmBox(title, text, yes, more) {
  return new Promise((done) => {
    let r = false;
    dialog(title, [h('p', {}, text), more], [btn(yes, () => { r = true; $('#dlg').close(); }), btn('Abbrechen', () => $('#dlg').close(), true)], () => done(r));
    verdraengt = () => done(false);
    // Wie im alten Programm ist die harmlose Antwort vorgewählt.
    $('#dlg .main').focus();
  });
}
/** Zweistelliges Jahr nach Tag und Monat: fragt wie das alte Programm nach dem Jahrhundert. Eigenes Fenster, damit ein offener Dialog stehen bleibt. */
async function fullYear(text) {
  const m = /^((?:\D+\s)?\d{1,2}[./\s]\s*(?:\d{1,2}[./\s]|[a-zäö]{3,}\.?\s)\s*)(\d\d)$/i.exec(text.trim());
  if (!m) return text;
  const now = new Date().getFullYear(), years = [];
  for (let y = Math.floor(now / 100) * 100 + Number(m[2]); y >= 1000; y -= 100) if (y <= now) years.push(y);
  const wahl = h('select', { id: 'jahrwahl' }, years.map((y) => h('option', { value: y }, y)));
  let r = null;
  const d = h('dialog', { id: 'jahr' }, h('header', {}, 'Datumsfehler'), h('div', { className: 'b' }, h('label', { htmlFor: 'jahrwahl' }, 'Wählen Sie das gesamte Jahr aus:'), wahl),
    h('div', { className: 'f' }, btn('OK', () => { r = m[1] + wahl.value; d.close(); }, true), btn('Abbrechen', () => d.close())));
  document.body.append(d);
  await new Promise((done) => { d.addEventListener('close', done); d.showModal(); wahl.focus(); });
  d.remove();
  if (r === null) throw 'Nicht gespeichert, weil das Jahr noch nicht eindeutig ist.';
  return r;
}
async function needUser() {
  if (user()) return true;
  // Die Frage kommt oft mitten aus einem offenen Dialog. Der steht danach unverändert wieder da.
  const d = $('#dlg'), before = d.open && { body: [...d.childNodes], close: d.close, cancel: d.oncancel };
  const n = await ask('Wer arbeitet gerade?', 'Zum Speichern fehlt noch dein Name. Er steht im Verlauf bei jeder Änderung:');
  // Ein anderer Dialog hat die Frage verdrängt: Der bleibt stehen.
  if (before && !d.open) { d.replaceChildren(...before.body); d.close = before.close; d.oncancel = before.cancel; d.showModal(); }
  if (n) store.set('user', n);
  await refreshStatus();
  return !!n;
}

/** Eingabefeld, das beim Verlassen speichert. `save(alt, neu)` */
function field(o) {
  const shown = o.shown ?? o.value ?? '';
  const el = o.options
    ? h('select', { 'aria-label': o.label, id: o.id }, [...new Set([o.value ?? '', ...o.options])].map((v) => h('option', { value: v, selected: v === (o.value ?? '') }, v || '–')))
    : h(o.area ? 'textarea' : 'input', { 'aria-label': o.label, id: o.id, value: shown, placeholder: o.placeholder || '', spellcheck: false });
  if (o.quick) quick(el, o.quick);
  if (o.src) { el.addEventListener('focus', () => { st.src = o.src; }); if (o.marked) { el.classList.add('quelle'); el.title = 'Zu dieser Angabe ist eine Quelle eingetragen (Strg+Q)'; } }
  // `offen`: Eingabe steht da, wurde aber ohne Namen nicht gespeichert.
  let last = o.options ? o.value ?? '' : shown, offen = false;
  // `saved` meldet, dass gespeichert ist. Das Neuzeichnen danach darf selbst auf `pending` warten.
  const commit = guard(async (saved) => {
    if (el.value === last) return;
    const want = el.value;
    let after;
    try {
      if (!(await needUser())) { offen = true; el.classList.add('bad'); toast('Nicht gespeichert, weil der Name fehlt. Deine Eingabe steht noch im Feld.'); return; }
      offen = false;
      el.classList.remove('bad');
      last = want;
      await o.save(o.value ?? '', o.date ? await fullYear(want) : want);
      // Steht das Feld nicht mehr auf dem Bildschirm, ist auch nichts neu zu zeichnen.
      const box = el.closest('dialog');
      if (el.isConnected && (!box || box.open)) after = o.after?.();
    } catch (e) {
      last = shown;
      el.classList.add('bad');
      throw e;
    } finally { saved(); }
    await after;
  });
  const speichern = () => { pending = new Promise((saved) => { commit(saved).finally(saved); }); };
  el.addEventListener('change', speichern);
  // Ist der Name inzwischen da, holt das Verlassen des Feldes das Speichern nach.
  el.addEventListener('blur', () => { if (offen && user()) { offen = false; speichern(); } });
  el.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && el.value !== last) { e.preventDefault(); e.stopPropagation(); el.value = last; offen = false; el.classList.remove('bad'); }
    if (e.key === 'Enter' && !o.area) { e.preventDefault(); el.blur(); }
  });
  return el;
}
let pending = Promise.resolve();
/** Datum in der eingestellten Schreibweise; unlesbare Altwerte so, wie der Kern sie nennt. */
const shownDate = (r, name) => (r[`${name}_text`] !== undefined && r[name] && modern(r[name])[0] !== '?' ? dateText(r[name], st.status.settings) : r[`${name}_text`]);
const rowField = (table, r, name, label, extra = {}) => {
  const src = sourceOf(table, name), couple = table === 'couple';
  return field({
    label, value: r[name] ?? '', shown: shownDate(r, name), date: name.endsWith('_date'), quick: quickKind(table, name), ...(src ? { src: { owner: { [table]: r.id }, field: src }, marked: !!st.db?.src(r.id, src, couple) } : {}), ...extra,
    save: extra.save || ((old, neu) => act('set_field', { table, id: r.id, field: name, old, new: neu })),
    after: extra.after || (() => show()),
  });
};

// ---- Ansichten ----
const views = {
  async family() {
    if (st.couple === null && !st.neu) return empty();
    const db = await data(), w = db.words;
    const f = await familyPage(), neu = f.id === null;
    if (![f.partner1, f.partner2, ...f.children].some((p) => p?.id === st.person)) st.person = (f.partner1 || f.partner2 || f.children[0])?.id ?? null;
    // Lage und Größe aller Felder stammen aus der Maske FTWDLGFAMPAG des alten Programms.
    const at = (x, y, w, kid, cls = '') => h('div', { className: `a ${cls}`, style: `left:calc(var(--u)*${x});top:calc(var(--v)*${y});width:calc(var(--u)*${w})` }, kid);
    const label = (x, y, w, t, cls = 'e') => at(x, y, w, t, `l ${cls}`);
    const off = () => h('input', { disabled: true, 'aria-hidden': 'true' });
    const fuss = (...l) => $('#fuss').replaceChildren(...l.map((t) => h('span', {}, t)));
    const zeige = (p) => fuss(...db.footer(p.id, f.children.includes(p)));
    const focus = (p) => () => { st.person = p.id; zeige(p); };
    // Mit der Tab-Taste geht es nach einem neuen Namen in dessen nächstes Feld, das es erst nach dem Speichern gibt.
    const neuerName = (o, next) => {
      const el = field({ ...o, value: '', after: async () => { const tab = el.dataset.tab; await show(); const n = tab && document.querySelector(`#view [aria-label="${next}"], #view [aria-label^="${next} "]`); if (n) { n.focus(); n.select(); } } });
      el.addEventListener('keydown', (e) => { el.dataset.tab = e.key === 'Tab' && !e.shiftKey ? 'ja' : ''; });
      return el;
    };
    // Die Tab-Taste geht wie im alten Programm nur durch die Eingabefelder.
    const ib = (x, y, ic, full, title, f2) => at(x, y, 13, h('button', { type: 'button', tabIndex: -1, title, 'aria-label': title, disabled: !f2, onclick: f2 && guard(f2) }, pict(`${ic}-${full ? 'voll' : 'leer'}`)), 'ib');
    const hasMore = (p) => p.events.length || p.notes.length || ['alias', 'title', 'occupation', 'medical', 'cause_of_death', 'street1', 'city', 'phone', 'reference_no'].some((k) => p[k]);
    // Funde aus den Kirchenbüchern stehen blau da.
    const fund = (p, el) => { if (db.fund(p.id) === 'neu') { el.classList.add('kb'); el.title = 'Neu aus den Kirchenbüchern. Belege stehen unter „Mehr“ bei den Notizen.'; } return el; };
    const partner = (p, first) => {
      const l = `${first ? w.husband : w.wife}:`, y = first ? 12 : 64;
      // Ohne Person bleibt alles außer dem Namen grau, wie im alten Programm.
      if (!p) return [label(3, y, 50, l), at(55, y, 137, neuerName({ label: `${l} Name`, placeholder: 'Name eingeben', save: (_, name) => (neu ? found(f, first ? 'partner1' : 'partner2', name) : act('fill_partner', { couple: f.id, first, name })) }, `${l} Geburtsdatum:`)),
        [[193, 'Mehr', 20, 214, 'mehr'], [229, 'Album', 23, 253, 'album'], [267, 'Ehepartner', 38, 306, first ? 'frau' : 'mann']].map(([x, t, wd, bx, ic]) => [label(x, y, wd, t, 'e noprint aus'), ib(bx, y, ic, false, `${t} (${l} noch nicht eingetragen)`)]),
        ['Geburtsdatum:', 'Sterbedatum:'].map((t, i) => [label(1, y + 16 * (i + 1), 52, t, 'e aus'), at(55, y + 16 * (i + 1), 76, off()), label(132, y + 16 * (i + 1), 15, w.place, 'c aus'), at(149, y + 16 * (i + 1), 169, off())])];
      return h('div', { onfocusin: focus(p) }, label(3, y, 50, l), at(55, y, 137, fund(p, rowField('person', p, 'name', `${l} Name`))),
        label(193, y, 20, 'Mehr', 'e noprint'), ib(214, y, 'mehr', hasMore(p), `Mehr zu ${p.name}`, () => more(p.id)),
        label(229, y, 23, 'Album', 'e noprint'), ib(253, y, 'album', p.media.length, `Album von ${p.name}`, () => album({ person: p.id })),
        label(267, y, 38, 'Ehepartner', `e noprint${f.partner1 && f.partner2 || p.couples.length > 1 ? '' : ' aus'}`), ib(306, y, first ? 'frau' : 'mann', p.couples.length > 1, `Andere Ehepartner von ${p.name}`, f.partner1 && f.partner2 || p.couples.length > 1 ? () => otherSpouses(p.id) : null),
        [['Geburtsdatum:', 'birth'], ['Sterbedatum:', 'death']].map(([t, k], i) => [label(1, y + 16 * (i + 1), 52, t), at(55, y + 16 * (i + 1), 76, rowField('person', p, `${k}_date`, `${l} ${t} ${p.name}`)),
          label(132, y + 16 * (i + 1), 15, w.place, 'c'), at(149, y + 16 * (i + 1), 169, rowField('person', p, `${k}_place`, `Ort, ${t} ${p.name}`))]));
    };
    const kid = (p, i) => h('div', { className: 'k', onfocusin: focus(p) }, h('span', { className: 'n' }, `${i + 1}.`), fund(p, rowField('person', p, 'name', `Kind ${i + 1} Name`)),
      rowField('person', p, 'sex', `Kind ${i + 1} Geschlecht`, { save: (old, neu) => { const v = neu.trim().toUpperCase(); if (!['M', 'W', ''].includes(v)) throw 'Bitte M für männlich oder W für weiblich eingeben.'; return act('set_field', { table: 'person', id: p.id, field: 'sex', old, new: v }); } }), rowField('person', p, 'birth_date', `Kind ${i + 1} Geburtsdatum`),
      h('span', { className: 'ib' }, h('button', { type: 'button', tabIndex: -1, title: `Mehr zu ${p.name}`, 'aria-label': `Mehr zu ${p.name}`, onclick: guard(() => more(p.id)) }, pict(`mehr-${hasMore(p) ? 'voll' : 'leer'}`))),
      h('span', { className: 'ib' }, h('button', { type: 'button', tabIndex: -1, title: `Album von ${p.name}`, 'aria-label': `Album von ${p.name}`, onclick: guard(() => album({ person: p.id })) }, pict(`album-${p.media.length ? 'voll' : 'leer'}`))));
    const idle = () => ['mehr', 'album'].map((ic) => h('span', { className: 'ib' }, h('button', { type: 'button', disabled: true, 'aria-hidden': 'true' }, pict(`${ic}-leer`))));
    const kindName = neuerName({ label: 'Neues Kind Name', placeholder: 'Neues Kind', save: (_, name) => (neu ? found(f, 'child', name, db.sexOf(name)) : act('add_child', { couple: f.id, name, sex: db.sexOf(name) })) }, `Kind ${f.children.length + 1} Geschlecht`);
    nachname(kindName, db, db.p.get(f.partner1?.id)?.family);
    const blank = h('div', { className: 'k', onfocusin: () => fuss('', '', '') }, h('span', { className: 'n aus' }, `${f.children.length + 1}.`), kindName, off(), off(), ...idle());
    // Vier Zeilen sind immer zu sehen.
    const empties = Array.from({ length: Math.max(0, 3 - f.children.length) }, (_, i) => h('div', { className: 'k noprint' }, h('span', { className: 'n aus' }, `${f.children.length + 2 + i}.`), off(), off(), off(), ...idle()));
    const kids = h('div', { className: 'kids' }, f.children.map(kid), blank, empties);
    const box = h('div', { className: 'kasten noprint' }, h('i'), h('i'));

    // Reiter am rechten Rand: Eltern beider Partner, darunter die gerade sichtbaren Kinder.
    const tabs = h('div', { className: 'reiter noprint' });
    const tab = (cls, d, box, text, f2, title) => {
      const b = h('button', { type: 'button', tabIndex: -1, className: cls, title, 'aria-label': title, disabled: !f2, onclick: f2 && guard(f2), style: `left:${box[0] * 2}%;top:${box[1] / 4.68}%;width:${box[2] * 2}%;height:${box[3] / 4.68}%` }, h('span', {}, text));
      return [svg('path', { d, class: 'rt' }), b];
    };
    const BIG = [['M0 2L41 16Q46 18 46 23V107Q46 111 42 113L0 128Z', [0, 12, 46, 104]], ['M0 130L24 122L41 129Q46 132 46 137V221Q46 225 42 227L0 242Z', [0, 130, 46, 100]]];
    const SMALL = [['M0 246L14 241L20 243Q24 246 24 251V340Q24 345 20 347L0 354Z', [0, 247, 24, 98]], ['M25 238L36 233L42 234Q46 236 46 240V329Q46 333 42 335L25 342Z', [25, 238, 21, 98]], ['M0 357L14 353L20 355Q24 358 24 363V452Q24 457 20 459L0 466Z', [0, 359, 24, 98]], ['M25 347L36 341L42 342Q46 344 46 348V440Q46 444 42 446L25 453Z', [25, 348, 21, 98]]];
    const draw = () => {
      const first = Math.round(kids.scrollTop / (kids.firstChild?.offsetHeight || 1));
      const parts = [f.partner1, f.partner2].map((p, i) => tab('gross', ...BIG[i], p ? ['Eltern von', h('br'), p.name.split(' ')[0]] : '', p && (() => parentsPage(p.id)), `Eltern von ${p?.name || (i ? w.wife : w.husband)}`));
      // Vorn die ersten beiden Kinder, dahinter die nächsten; leere Reiter bleiben stehen.
      parts.push(...[0, 2, 1, 3].map((slot, i) => { const p = f.children[first + i]; return tab('', ...SMALL[slot], p ? p.name.split(' ')[0] : '', p && (() => familyOf(p)), p ? `Familie von ${p.name}` : 'Noch kein Kind'); }));
      tabs.replaceChildren(svg('svg', { viewBox: '0 0 50 468', preserveAspectRatio: 'none', 'aria-hidden': 'true' }, ...parts.map((x) => x[0])), ...parts.map((x) => x[1]));
    };
    kids.addEventListener('scroll', draw);
    draw();
    const jetzt = [f.partner1, f.partner2, ...f.children].find((p) => p?.id === st.person);
    if (jetzt) zeige(jetzt);
    const ehe = () => fuss('', f.children.length ? `Kinder: ${f.children.length}` : '', '');
    const wed = f.partner1 && f.partner2 || f.children.length || f.start_date || f.start_place || f.start_status || f.media.length || f.notes.length ? '' : ' aus';
    return h('div', { className: 'fam' }, h('div', { className: 'karte' }, ['ol', 'or', 'ul', 'ur'].map((e) => h('img', { src: `bild/ecke-${e}.png`, alt: '', className: `ecke ${e}` })), ['o', 'r', 'u', 'l'].map((e) => h('i', { className: `rand r${e}` })), h('div', { className: 'innen' },
      partner(f.partner1, true), partner(f.partner2, false),
      label(3, 116, 71, `${w.marriage}, Datum:`, `e${wed}`), h('div', { onfocusin: ehe }, at(78, 116, 80, neu ? off() : rowField('couple', f, 'start_date', 'Heiratsdatum')), label(170, 116, 57, 'Anfangsstatus:', `e${wed}`), at(230, 116, 88, neu ? off() : rowField('couple', f, 'start_status', 'Anfangsstatus', { options: st.status.statuses }))),
      label(3, 132, 71, `${w.marriage}, Ort:`, `e${wed}`), h('div', { onfocusin: ehe }, at(78, 132, 151, neu ? off() : rowField('couple', f, 'start_place', 'Heiratsort'))), label(233, 132, 20, 'Mehr', `e noprint${wed}`), ib(255, 132, 'mehr', f.end_date || f.end_status || f.end_place || f.other_date || f.other_place || f.notes.length, 'Mehr zur Ehe', neu ? null : () => moreCouple(f)),
      label(270, 132, 35, 'Album', `e noprint${wed}`), ib(306, 132, 'album', f.media.length, 'Album zur Heirat', neu ? null : () => album({ couple: f.id })),
      label(51, 146, 107, 'Kinder', 'c'), label(155, 146, 26, 'M/W', 'c'), label(176, 146, 90, 'Geburtsdatum', 'c'), box, kids)), tabs);
  },
  async hist() {
    const all = st.histAll || st.person === null;
    const p = st.person === null ? null : await call('person', { id: st.person }).catch(() => null);
    const rows = await call('history', { person: all ? null : st.person });
    const NAMES = { name: 'Name', alias: 'Spitzname', title: 'Titel', sex: 'Geschlecht', birth_date: 'Geburtsdatum', birth_place: 'Geburtsort', death_date: 'Sterbedatum', death_place: 'Sterbeort', occupation: 'Beruf', reference_no: 'Referenznummer', cause_of_death: 'Todesursache', medical: 'Medizinisches', height_cm: 'Größe', weight_g: 'Gewicht', street1: 'Straße', street2: 'Adresszusatz', city: 'Ort', region: 'Bundesland', postcode: 'Postleitzahl', country: 'Land', phone: 'Telefon', partner1: 'Ehemann', partner2: 'Ehefrau', start_date: 'Heiratsdatum', start_place: 'Heiratsort', start_status: 'Anfangsstatus', end_date: 'Ende', end_place: 'Ort des Endes', end_status: 'Endstatus', other_date: 'Weiteres Datum', other_place: 'Weiterer Ort', father_relation: 'Beziehung zum Vater', mother_relation: 'Beziehung zur Mutter', date: 'Datum', text: 'Text', person_id: 'Person', position: 'Reihenfolge', preferred: 'Bevorzugte Eltern', label: 'Bezeichnung', no_calendar: 'Nicht in Kalendern', preferred_couple: 'Bevorzugter Ehepartner', hide_father: 'Beziehung zum Vater nicht angeben', hide_mother: 'Beziehung zur Mutter nicht angeben', couple_id: 'Ehe', field: 'Feld', value: 'Einstellung', key: 'Einstellung', category: 'Kategorie', kind: 'Typ', description: 'Beschreibung', in_print: 'Im Ausdruck', in_show: 'Beim Abspielen', for_tree1: 'Bevorzugt 1 für Tafeln', for_tree2: 'Bevorzugt 2 für Tafeln', for_tree3: 'Bevorzugt 3 für Tafeln', for_label: 'Bevorzugt für Etiketten', for_sheet: 'Bevorzugt für Familienblätter', slot: 'Zeile', code: 'Hinweis' };
    const TAB = { person: 'Person', couple: 'Ehe', child: 'Kind', event: 'Ereignis', note: 'Notiz', media: 'Bild', event_label: 'Feldname', source: 'Quelle', ignored: 'Ignorierter Fehler', setting: 'Einstellung' };
    const db = await data(), who = (i) => (db.p.has(Number(i)) ? db.name(db.p.get(Number(i))) : `gelöschte Person ${i}`);
    const val = (r, v) => { if (v === null || v === '') return 'leer'; if (/^partner[12]$/.test(r.field) || r.field === 'person_id') return who(v); if (r.op === 'U' && /^(height_cm|weight_g)$/.test(r.field)) return st.db?.measure(r.field, v) ?? v; if (r.op === 'U') return r.field.endsWith('date') ? germanDate(v) : /^(no_|hide_|in_|for_)/.test(r.field) || r.field === 'preferred' ? (v === '1' ? 'ja' : 'nein') : v; const o = JSON.parse(v); return o.name || o.text || o.title || (o.date && germanDate(o.date)) || o.label || o.code || o.key || (o.person_id && who(o.person_id)) || (r.table === 'couple' && [o.partner1, o.partner2].filter(Boolean).map(who).join(' und ')) || TAB[r.table]; };
    const reset = (r) => async () => {
      const n = rows.filter((x) => x.set_id === r.set_id).length;
      if (!(await needUser()) || !(await confirmBox('Zurücksetzen', `Den Vorgang „${r.action}“ vom ${when(r.at)} (${n} ${n === 1 ? 'Eintrag' : 'Einträge'}) zurücksetzen? Der Verlauf bleibt vollständig erhalten.`, 'Zurücksetzen'))) return;
      await act('revert', { set: r.set_id });
      toast('Zurückgesetzt.', true);
      await show();
    };
    let prev = null;
    return page(all ? 'Verlauf der ganzen Familiendatei' : `Verlauf: ${p?.name || 'gelöschte Person'}`, [h('div', { className: 'scroll hist' }, h('table', {}, h('thead', {}, h('tr', {}, ['Wann', 'Wer', 'Was', all ? 'Bei' : '', 'Feld', 'Vorher', 'Nachher', ''].filter((x, i) => x || i === 7).map((t) => h('th', { scope: 'col' }, t)))),
      h('tbody', {}, rows.map((r) => { const first = r.set_id !== prev; prev = r.set_id; return h('tr', {}, h('td', {}, first ? when(r.at) : ''), h('td', {}, first ? r.user : ''), h('td', {}, first ? r.action : ''), all ? h('td', {}, r.subject) : null, h('td', {}, r.op === 'U' ? NAMES[r.field] || r.field : `${TAB[r.table]} ${r.op === 'I' ? 'neu' : 'entfernt'}`), h('td', {}, r.op === 'I' ? 'leer' : h('s', {}, val(r, r.old))), h('td', {}, h('b', {}, r.op === 'D' ? 'leer' : val(r, r.new))), h('td', {}, first && !['Übernahme der alten Datei', 'GEDCOM-Import', 'Aus anderer Familiendatei kopiert'].includes(r.action) ? btn('Zurücksetzen', reset(r)) : '')); })))),
      h('p', {}, `Zurücksetzen löscht nichts, es wird als neue Änderung eingetragen.${rows.length === 500 ? ' Gezeigt werden die letzten 500 Einträge.' : ''}`)], true,
      [btn(all ? 'Nur diese Person' : 'Ganze Familiendatei', () => { st.histAll = !all; return show(); })]);
  },
  async safe() {
    const [list, info, un, plugins] = await Promise.all([call('backups'), call('import_info'), call('unassigned'), call('plugins')]);
    const restore = (b) => async () => {
      if (!(await confirmBox('Wiederherstellen', `Die Familiendatei auf den Stand vom ${when(b.at)} zurückbringen? Auch der Verlauf springt auf diesen Stand zurück. Der jetzige Stand samt Verlauf wird vorher gesichert.`, 'Wiederherstellen'))) return;
      await call('restore', { file: b.file });
      st.couple = null;
      await start();
      toast('Wiederhergestellt und geprüft.', true);
    };
    const now = async () => { await call('backup_now'); await refreshStatus(); await show(); toast('Gesichert und geprüft.', true); };
    return page('Sicherung und Erweiterungen', [h('h2', {}, 'Sicherungen'), h('p', {}, 'Jede Sicherung wurde nach dem Schreiben wieder geöffnet und mit der Familiendatei verglichen.'),
      h('div', { className: 'scroll', style: 'max-height:320px' }, h('table', {}, h('tbody', {}, list.map((b) => h('tr', {}, h('td', {}, when(b.at)), h('td', {}, b.reason), h('td', {}, `${(b.bytes / 1048576).toFixed(1).replace('.', ',')} MB`), h('td', {}, btn('Wiederherstellen...', restore(b)))))))),
      un.notes.length ? [h('h2', {}, 'Notizen ohne Person'), un.notes.map((n) => h('div', { className: 'form', style: 'margin-bottom:12px;grid-template-columns:minmax(0,1fr) auto' }, h('pre', { style: 'white-space:pre-wrap;font:inherit;background:#fff;border:1px solid var(--line);padding:10px;margin:0' }, n.text), btn('Person zuordnen...', async () => { if (!(await needUser())) return; const p = await pickPerson('Wem gehört diese Notiz?'); if (p) { await act('set_field', { table: 'note', id: n.id, field: 'person_id', old: '', new: String(p.id) }); await show(); } })))] : null,
      info ? [h('h2', {}, 'Übernahme'), h('p', {}, `${info.name}, übernommen am ${when(info.at)}. Das Original liegt vollständig in der neuen Datei. ${info.findings.length} Stellen zum Nachsehen:`), h('details', {}, h('summary', {}, 'Prüfliste anzeigen'), h('ul', {}, info.findings.map((x) => h('li', {}, x))))] : null,
      h('h2', {}, 'Erweiterungen'), plugins.length ? plugins.map(([id, m]) => h('div', { className: 'head' }, h('div', {}, h('b', {}, `${m.name} ${m.version}`), h('div', {}, m.description)), btn('Ausführen', () => runPlugin(id, m)))) : h('p', {}, 'Es sind keine Erweiterungen installiert.')], false, [btn('Jetzt sichern', now, true)]);
  },
};
function svg(tag, attrs, ...kids) {
  const e = document.createElementNS('http://www.w3.org/2000/svg', tag);
  for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, v);
  e.append(...kids);
  return e;
}
const page = (title, body, print, buttons = []) => h('div', { className: 'sheet', style: 'max-width:1500px' }, h('div', { className: 'head' }, h('h1', {}, title), h('div', { className: 'row noprint' }, buttons, print ? btn('Drucken...', printNow) : null)), body);
function germanDate(raw) {
  const v = modern(raw);
  if (v[0] === '?' || v.includes('/')) return dateText(v);
  const pre = { '~': 'ca. ', '<': 'vor ', '>': 'nach ' }[v[0]] || '';
  return pre + v.slice(pre ? 1 : 0).split('-').reverse().join('.');
}
const when = (s) => `${s.slice(8, 10)}.${s.slice(5, 7)}.${s.slice(0, 4)} ${s.slice(11, 16)}`;
async function mediaUrl(m) {
  if (!T) return `/media/${m.id}`;
  return URL.createObjectURL(new Blob([await T.core.invoke('media', { id: m.id })], { type: m.mime }));
}
function empty() {
  return h('div', { className: 'sheet start' }, h('h1', {}, 'Noch keine Familie'), btn('Erste Person anlegen', newPerson, true));
}

let ticket = 0;
async function show() {
  const mine = ++ticket;
  st.info = [];
  if ($('#toast').className !== 'good') $('#toast').hidden = true;
  const el = await views[st.view]();
  if (mine !== ticket) return;
  const v = $('#view');
  const [top, label] = [v.scrollTop, document.activeElement?.getAttribute('aria-label')];
  const same = v.dataset.view === st.view;
  v.replaceChildren(el);
  v.querySelectorAll('.fit').forEach((e) => e.fit());
  // Tafeln öffnen sich bei der gewählten Person.
  if (['anc', 'desc', 'baum'].includes(st.view) && !(same && v.dataset.person === String(st.person))) v.querySelector(`[data-id="${st.person}"]`)?.scrollIntoView({ block: 'center', inline: 'center' });
  const jump = v.scrollTop;
  v.dataset.view = st.view;
  v.scrollTop = same && v.dataset.person === String(st.person) ? top : ['anc', 'desc', 'baum'].includes(st.view) ? jump : same ? top : 0;
  v.dataset.person = st.person;
  if (st.view === 'family' && st.couple) store.set(`letzte_${st.status.path || st.status.file}`, String(st.couple));
  // Nach dem Speichern bleibt der Cursor in dem Feld, in das der Anwender gewechselt ist.
  if (same && label) [...v.querySelectorAll('[aria-label]')].find((e) => e.getAttribute('aria-label') === label)?.focus({ preventScroll: true });
  document.querySelectorAll('#tools button').forEach((b) => b.setAttribute('aria-pressed', String(b.dataset.v === (st.view === 'preview' ? st.preview : st.view))));
  document.querySelectorAll('#tools [data-v=groesser],#tools [data-v=kleiner]').forEach((b) => { b.hidden = !st.info.length; });
  if (st.view !== 'family') $('#fuss').replaceChildren();
  $('#info').replaceChildren(...st.info.map((t) => h('span', {}, t)));
  await refreshStatus();
  await checkEntries();
}
async function go(view, person) {
  await pending;
  if (person !== undefined) st.person = person;
  if (view !== 'album') st.albumCouple = null;
  if (st.person === null && (['anc', 'desc', 'odt', 'kin'].includes(view) || (view === 'album' && !st.albumCouple))) throw 'Bitte zuerst eine Person auswählen.';
  st.view = view;
  st.allPages = false;
  await show();
}
/** Wechselt zu einem Paar oder, mit `neu`, auf eine leere Familienseite: `{ partner: id }` oder `{ child: id }`. */
function goFamily(person, couple, neu = null) {
  Object.assign(st, { person, couple, neu });
  return go('family');
}
/** Familienseite einer Person; ohne Familie eine neue Seite, auf der nur sie steht. Wie im alten Programm. */
async function familyOf(p) {
  await pending;
  const [c] = (await data()).couples(p.id);
  return goFamily(p.id, c?.id ?? null, c ? null : { partner: p.id });
}
/** Seite der (bevorzugten) Eltern; ohne Eltern eine neue Seite mit der Person als Kind. */
async function parentsPage(id) {
  await pending;
  const [l] = (await data()).up.get(id) || [];
  return goFamily(id, l?.couple_id ?? null, l ? null : { child: id });
}
/** Inhalt der gezeigten Familienseite. Eine neue Seite hat `id: null` und steht noch nicht in der Datei. */
async function familyPage() {
  if (st.couple !== null) return call('family', { id: st.couple });
  if (!st.neu) throw 'Bitte zuerst eine Familienseite öffnen.';
  const p = await call('person', { id: st.neu.partner ?? st.neu.child }), wife = p.sex === 'W';
  const f = { id: null, partner1: null, partner2: null, children: [], media: [], notes: [] };
  if (st.neu.child) f.children.push(p); else f[wife ? 'partner2' : 'partner1'] = p;
  return f;
}
/** Legt das Paar einer neuen Seite an, samt der ersten eingetragenen Person. Liefert das Paar. */
async function found(f, role, name, sex = '') {
  if (f.id === null) {
    const neu = st.neu;
    f.id = await act('start_family', { origin: neu, role, name, sex });
    // `von`: Nach „Rückgängig“ geht es wieder auf die neue Seite.
    Object.assign(st, { couple: f.id, neu: null, von: { couple: f.id, neu } });
  }
  return f.id;
}
/** Ergänzt beim Tippen den Nachnamen des Vaters wie im alten Programm. Er steht markiert da: Entf oder ein anderer Nachname ersetzt ihn. */
function nachname(el, db, family) {
  if (!family) return;
  let gemeldet = true;
  const bekannt = new Set(db.t.person.map((p) => fold(p.family)).filter(Boolean));
  el.addEventListener('input', (e) => {
    const v = el.value, teile = v.trim().split(/\s+/), letztes = teile.at(-1);
    if (!e.inputType?.startsWith('insert') || el.selectionEnd !== v.length || !letztes) return;
    const anfang = teile.length > 1 && !v.endsWith(' ') && fold(family).startsWith(fold(letztes)) && family.length >= letztes.length;
    if (!anfang && teile.length > 1 && bekannt.has(fold(letztes))) return;
    el.value = anfang ? v + family.slice(letztes.length) : `${v}${v.endsWith(' ') ? '' : ' '}${family}`;
    el.setSelectionRange(v.length, el.value.length);
    gemeldet = false;
  });
  // Nach einer Ergänzung meldet der Browser die Änderung nicht zuverlässig selbst.
  el.addEventListener('change', () => { gemeldet = true; });
  el.addEventListener('blur', () => { if (!gemeldet) el.dispatchEvent(new Event('change')); });
}
const NOCH_LEER = 'Auf dieser neuen Seite ist noch nichts gespeichert. Trag zuerst einen Namen ein.';
/** Personenindex; liefert die gewählte Person oder null. */
async function pickPerson(title = 'Personenindex', okText = 'OK', only) {
  const db = await data(), settings = st.status.settings;
  const how = store.get('index_sort') || 'az', byId = new Map((await call('index')).map((r) => [r.id, r]));
  const all = db.sort([...byId.keys()], how).map((i) => ({ ...byId.get(i), birth: dateText(db.p.get(i).birth_date, settings), death: dateText(db.p.get(i).death_date, settings) })).filter((r) => !only || only(r));
  const keys = all.map((r) => fold(r.name));
  let rows = all, cur = Math.max(0, all.findIndex((r) => r.id === st.person)), result = null;
  const H = 34, inner = h('div', { className: 'ix' }), box = h('div', { className: 'scroll vlist', style: 'height:44vh' }, inner);
  const q = h('input', { id: 'ixq', autocomplete: 'off', placeholder: 'Nachname, Vorname' });
  const count = h('span');
  // Nur sichtbare Zeilen erzeugen: bleibt auch bei zehntausenden Personen flüssig.
  const draw = () => {
    const from = Math.max(0, Math.floor(box.scrollTop / H) - 5);
    inner.style.height = `${rows.length * H}px`;
    inner.replaceChildren(...rows.slice(from, from + 40).map((r, i) => h('button', { type: 'button', tabIndex: -1, style: `top:${(from + i) * H}px`, 'aria-current': String(from + i === cur), onclick: () => { cur = from + i; draw(); q.focus(); }, ondblclick: ok }, h('span', {}, r.name), h('span', {}, r.birth), h('span', {}, r.death))));
    count.textContent = `${rows.length} von ${all.length} Personen`;
  };
  const move = (to) => { cur = Math.max(0, Math.min(rows.length - 1, to)); if (cur * H < box.scrollTop) box.scrollTop = cur * H; if ((cur + 1) * H > box.scrollTop + box.clientHeight) box.scrollTop = (cur + 1) * H - box.clientHeight; draw(); };
  function ok() { if (rows[cur]) { result = rows[cur]; $('#dlg').close(); } }
  q.addEventListener('input', () => {
    const w = fold(q.value.trim());
    // Wie im alten Programm springt „Lindner, K“ zum Namen; mehrere Wörter dürfen auch frei stehen.
    const words = w.split(/[\s,]+/).filter(Boolean);
    rows = w ? all.filter((_, i) => keys[i].startsWith(w) || words.every((x) => keys[i].includes(x))) : all;
    if (w) rows = [...rows].sort((a, b) => Number(!fold(a.name).startsWith(w)) - Number(!fold(b.name).startsWith(w)));
    cur = 0; box.scrollTop = 0; draw();
  });
  q.addEventListener('keydown', (e) => { const d = { ArrowDown: 1, ArrowUp: -1, PageDown: 10, PageUp: -10 }[e.key]; if (d) { e.preventDefault(); move(cur + d); } if (e.key === 'Enter') { e.preventDefault(); ok(); } });
  box.addEventListener('scroll', draw);
  return new Promise((done) => {
    dialog(title, [h('div', { className: 'form', style: 'grid-template-columns:auto minmax(0,1fr);margin-bottom:12px' }, h('label', { htmlFor: 'ixq' }, 'Name:'), q), h('div', { className: 'ixh' }, h('span', {}, 'Name'), h('span', {}, 'Geburtsdatum'), h('span', {}, 'Sterbedatum')), box],
      [h('div', { className: 'row' }, btn(okText, ok, true), btn('Abbrechen', () => $('#dlg').close()), btn('Sortieren...', async () => { const o = await sortIndex(how); if (o) store.set('index_sort', o); done(await pickPerson(title, okText, only)); }), btn('Suchen...', () => { $('#dlg').close(); findBar(); })), count], () => done(result));
    draw(); move(cur); q.focus();
  });
}
/** Reihenfolge des Personenindex; null bei Abbruch. */
const sortIndex = (how) => new Promise((done) => {
  let v = how, ok = false;
  dialog('Personen sortieren', fs('Personen sortieren nach:', radios('ix', SORTS.slice(0, 4), v, (x) => { v = x; })), [btn('OK', () => { ok = true; $('#dlg').close(); }, true), btn('Abbrechen', () => $('#dlg').close())], () => done(ok ? v : null));
});
const openIndex = async () => { await pending; const p = await pickPerson('Personenindex', 'Gehe zu Familienseite'); if (p) await familyOf(p); };

const TABPIC = { Fakten: 'fakten', Adresse: 'adresse', Medizinisch: 'medizin', Notizen: 'notizen' };
const TABNAME = { Medizinisch: 'Mediz. Info', Abstammung: 'Abst.' };
/** Seite „Mehr zu“ wie im alten Programm: gelbe Karte, Knöpfe untereinander am rechten Rand. */
const mehrSeite = (titel, tabs, tab, open) => { dialog(titel, [h('div', { className: 'seite' }, tabs[tab]()), h('div', { className: 'tabs', role: 'tablist' }, Object.keys(tabs).map((t) => h('button', { type: 'button', role: 'tab', 'aria-selected': String(t === tab), onclick: guard(() => open(t)) }, TABPIC[t] && pict(TABPIC[t], 41, 25), TABNAME[t] || t)))], [btn('Schließen', () => $('#dlg').close(), true)], guard(async () => { await pending; await show(); })).className = 'mehr'; };
/** Notizen einer Person oder Ehe; jede hat einen Knopf zum Löschen. */
const notes = (list, owner, again) => [list.map((n) => h('div', { className: 'notiz' }, rowField('note', n, 'text', 'Notiz', { area: true, after: again, src: { owner, field: 'note' }, marked: !!st.db?.src(Object.values(owner)[0], 'note', 'couple' in owner) }), btn('Löschen', async () => { if (!(await confirmBox('Notiz löschen', 'Diese Notiz löschen? Über den Verlauf lässt sich das zurücknehmen.', 'Löschen'))) return again(); if (await needUser()) await act('delete_note', { id: n.id }); return again(); }))),
  !list.length && field({ label: 'Neue Notiz', value: '', area: true, placeholder: 'Neue Notiz', save: (_, text) => act('add_note', { owner, text }), after: again })];
async function more(id, tab = 'Fakten') {
  await pending;
  const p = await call('person', { id });
  st.person = id;
  await data();
  const again = () => more(id, tab);
  st.reopen = again;
  const f = (name, label, extra) => { const el = rowField('person', p, name, label, { id: `m_${name}`, after: again, ...extra }); return [h('label', { htmlFor: el.id }, `${label}:`), el]; };
  const mass = (name, label) => {
    const m = maß(name, p[name]), shown = m ? dezimal(name === 'height_cm' ? m.n : m.n / 1000) : p[name];
    return [f(name, label, { shown, save: (old, neu) => act('set_field', { table: 'person', id, field: name, old, new: maßLesen(name, neu) }) }), m?.alt && [h('span'), h('span', { className: 'hinweis' }, `Im alten Programm stand hier „${m.alt}“, vermutlich im falschen Feld eingetragen.`)]];
  };
  const tabs = {
    Fakten: () => [h('div', { className: 'ev' }, h('span'), h('span', {}, 'Datum (freiwillig)'), h('span', {}, 'Bemerkung/Ort'), st.status.labels.map((l, i) => {
      const e = p.events.find((x) => x.slot === i + 1) || {};
      const one = (k, t) => field({ label: `${l} ${t}`, value: e[k] || '', shown: k === 'date' && e.date ? shownDate(e, 'date') : undefined, date: k === 'date', quick: k === 'text' ? `fakt${i + 1}` : undefined, src: { owner: { person: id }, field: `event${i + 1}` }, marked: !!st.db.src(id, `event${i + 1}`), save: (old, neu) => act('set_event', { person: id, slot: i + 1, field: k, old, new: neu }), after: again });
      return [field({ label: `Bezeichnung Zeile ${i + 1}`, value: l, save: (old, neu) => act('set_field', { table: 'event_label', id: i + 1, field: 'label', old, new: neu }), after: async () => { await refreshStatus(); await again(); } }), one('date', 'Datum'), one('text', 'Bemerkung')];
    })), (p.occupation || st.db.src(id, 'occupation')) && h('div', { className: 'form', style: 'margin-top:14px' }, f('occupation', 'Beruf'))],
    Adresse: () => h('div', { className: 'form' }, f('street1', '1. Straßenangabe'), f('street2', '2. Straßenangabe'), f('city', 'Ort'), f('region', 'BL/Kanton/Provinz'), f('postcode', 'Postleitzahl'), f('country', 'Land'), f('phone', 'Telefon')),
    Medizinisch: () => h('div', { className: 'form' }, mass('height_cm', 'Größe (cm)'), mass('weight_g', 'Gewicht (kg)'), f('cause_of_death', 'Todesursache'), f('medical', 'Medizinische Informationen', { area: true })),
    Abstammung: () => {
      const flag = (table, r, k, t) => check(t, !!r[k], async (on) => { if (await needUser()) await act('set_field', { table, id: r.id, field: k, old: String(r[k]), new: on ? '1' : '0' }); await again(); });
      const rel = (l, k, i) => { const el = rowField('child', l, `${k}_relation`, `Beziehung ${k} ${i}`, { id: `r_${k}${i}`, after: again, options: ['', ...st.status.relations] }); return [h('label', { htmlFor: el.id }, `Beziehung zu ${l[k] || (k === 'father' ? 'Vater' : 'Mutter')}:`), el, h('span'), flag('child', l, `hide_${k}`, 'Diese Beziehung nicht in Tafeln und Verwandtschaftsliste angeben')]; };
      return [h('div', { className: 'form' }, f('title', 'Titel (Prof., Dr., Dipl.-Ing., Pfarrer usw.)'), f('alias', 'Spitzname/Pseudonym (Genannt)'), f('reference_no', 'Referenznummer'), f('sex', 'Geschlecht', { options: ['M', 'W', ''] }), h('span'), flag('person', p, 'no_calendar', 'Nicht in Kalendern angeben'), p.parent_links.map((l, i) => ['father', 'mother'].map((k) => rel(l, k, i)))), h('div', { className: 'row', style: 'margin-top:14px' }, btn('Andere Eltern...', () => { $('#dlg').close(); return otherParents(id); }), btn('Andere Ehepartner...', () => { $('#dlg').close(); return otherSpouses(id); }))];
    },
    Notizen: () => notes(p.notes, { person: id }, again),
  };
  mehrSeite(`Mehr zu ${p.name}`, tabs, tab, (t) => more(id, t));
}
async function moreCouple(c, tab = 'Fakten') {
  await pending;
  const f = await call('family', { id: c.id }), w = (await data()).words;
  const again = () => moreCouple(f, tab);
  st.reopen = again;
  const x = (name, label, extra) => { const el = rowField('couple', f, name, label, { id: `c_${name}`, after: again, ...extra }); return [h('label', { htmlFor: el.id }, `${label}:`), el]; };
  const tabs = {
    Fakten: () => h('div', { className: 'form' }, x('start_status', 'Anfangsstatus', { options: st.status.statuses }), x('end_status', 'Endstatus', { options: ['', ...st.status.end_statuses] }), x('end_date', 'Datum des Endes'), x('end_place', 'Ort des Endes'), x('other_date', `${w.other}: Datum`), x('other_place', `${w.other}: Bemerkung/Ort`), x('reference_no', 'Referenznummer')),
    Notizen: () => notes(f.notes, { couple: f.id }, again),
  };
  mehrSeite(`Mehr zur ${w.marriage}`, tabs, tab, (t) => moreCouple(f, t));
}
async function runPlugin(id, m) {
  const o = await call('run_plugin', { id });
  dialog(m.name, [h('pre', { style: 'white-space:pre-wrap;font:inherit' }, o.text), o.proposals.length ? h('table', {}, h('thead', {}, h('tr', {}, ['Person', 'Feld', 'Bisher', 'Vorschlag'].map((t) => h('th', {}, t)))), h('tbody', {}, o.proposals.map((p) => h('tr', {}, [p.person, p.field, p.old, p.new].map((v) => h('td', {}, String(v))))))) : null],
    [o.proposals.length ? btn(`${o.proposals.length} Vorschläge übernehmen`, async () => { if (!(await needUser())) return; await act('apply_plugin', { id, proposals: o.proposals }); $('#dlg').close(); await show(); }, true) : null, btn('Schließen', () => $('#dlg').close())].filter(Boolean));
}

// ---- Vorgänge aus dem Menü ----
async function newPerson() {
  if (!(await needUser())) return;
  const sex = h('select', { id: 'nsex' }, [['', 'Geschlecht offen'], ['M', 'männlich'], ['W', 'weiblich']].map(([v, t]) => h('option', { value: v }, t)));
  const name = await ask('Nicht verwandte Person hinzufügen', 'Name:', '', [h('label', { htmlFor: 'nsex' }, 'Geschlecht:'), sex]);
  if (name) await more(await act('add_person', { name, sex: sex.value }));
}
const selected = async () => { if (st.person === null) throw 'Bitte zuerst eine Person auswählen.'; return call('person', { id: st.person }); };
async function deletePerson() {
  const p = await selected();
  if (!(await confirmBox('Person löschen', `${p.name} mit allen Angaben löschen? Über den Verlauf lässt sich das zurücksetzen.`, 'Löschen')) || !(await needUser())) return;
  await act('delete_person', { id: p.id });
  await fixPlace();
  await go('family');
}
/** Kind anfügen wie im alten Programm: mit Rückfrage, auf Wunsch samt Geschwistern, und mit der Beziehung, wenn es schon Eltern hat. */
async function attachChild(f, id) {
  const db = await data(), name = db.name(db.p.get(id)), { couple, father, mother } = db.parents(id, true);
  const sibs = couple ? db.children(couple).filter((k) => k !== id && !f.children.some((c) => c.id === k)) : [];
  const o = { siblings: false, father_relation: 'Stief', mother_relation: 'Stief' }, rel = st.status.relations.map((r) => [r, r]);
  const more = [
    sibs.length ? check(`Auch die Geschwister anfügen: ${sibs.map((k) => db.name(db.p.get(k))).join(', ')}`, false, (v) => { o.siblings = v; }) : null,
    father || mother ? h('fieldset', {}, h('legend', {}, 'Beziehung bestimmen'), select(`Beziehung zu ${f.partner1?.name || 'Vater'}:`, rel, 'Stief', (v) => { o.father_relation = v; }), select(`Beziehung zu ${f.partner2?.name || 'Mutter'}:`, rel, 'Stief', (v) => { o.mother_relation = v; })) : null];
  if (!(await confirmBox('Kind anfügen', `Möchten Sie ${name} wirklich als Kind auf dieser Familienseite anfügen?`, 'Anfügen', more))) return;
  await act('attach_child', { couple: await found(f), person: id, siblings: o.siblings, ...(father || mother ? { father_relation: o.father_relation, mother_relation: o.mother_relation } : {}) });
}
async function childAction(what) {
  await pending;
  const f = await familyPage();
  if (!(await needUser())) return undefined;
  if (what === 'attach') { const p = await pickPerson('Kind anfügen', 'OK', (r) => ![f.partner1?.id, f.partner2?.id, ...f.children.map((k) => k.id)].includes(r.id)); if (p) await attachChild(f, p.id); return go('family'); }
  if (f.id === null && what !== 'add') throw NOCH_LEER;
  if (what === 'sort') { await act('sort_children', { couple: f.id }); await go('family'); toast('Die Kinder stehen jetzt in der Reihenfolge ihrer Geburt.', true); return undefined; }
  const i = f.children.findIndex((k) => k.id === st.person), c = f.children[i];
  if (what === 'add') {
    const sex = h('select', { id: 'nsex' }, [['', 'Geschlecht offen'], ['M', 'männlich'], ['W', 'weiblich']].map(([v, t]) => h('option', { value: v }, t)));
    const name = await ask('Kind einfügen', c ? `Name des Kindes, das vor ${c.name} eingefügt wird:` : 'Name des Kindes:', '', [h('label', { htmlFor: 'nsex' }, 'Geschlecht:'), sex]);
    if (name) await act('insert_child', { couple: await found(f), name, sex: sex.value, at: c ? i : f.children.length });
    return go('family');
  }
  if (!c) throw 'Bitte zuerst in die Zeile des Kindes klicken.';
  if (what === 'detach') { if (await confirmBox('Kind abtrennen', `${c.name} von dieser Familie trennen? Die Person selbst bleibt erhalten.`, 'Abtrennen')) await act('detach_child', { couple: f.id, person: c.id }); return go('family'); }
  let to = i;
  const others = f.children.filter((k) => k !== c);
  dialog('Kind verschieben', select(`${c.name} verschieben:`, [...others.map((k, n) => [n, `vor ${k.name}`]), [others.length, 'ans Ende']], i, (v) => { to = Number(v); }), [btn('OK', async () => { $('#dlg').close(); await act('move_child_to', { couple: f.id, person: c.id, at: to }); await go('family'); }, true), btn('Abbrechen', () => $('#dlg').close())]);
  return undefined;
}
async function partnerAction(what) {
  await pending;
  const f = await familyPage();
  if (!(await needUser())) return;
  if (what === 'attach') {
    if (f.partner1 && f.partner2) throw 'Auf dieser Familienseite stehen schon zwei Ehepartner. Einen weiteren gibt es über „Andere Ehepartner“.';
    const p = await pickPerson('Ehepartner anfügen', 'OK', (r) => ![f.partner1?.id, f.partner2?.id, ...f.children.map((k) => k.id)].includes(r.id));
    const one = f.partner1 || f.partner2;
    if (p && one && !(await confirmBox('Ehepartner anfügen', `Möchten Sie ${p.name} wirklich zum Ehepartner von ${one.name} machen?`, 'Anfügen'))) return;
    if (p) await act('attach_partner', { couple: await found(f), first: !f.partner1, person: p.id });
  } else {
    if (f.id === null) throw NOCH_LEER;
    const p = [f.partner1, f.partner2].find((x) => x?.id === st.person);
    if (!p) throw 'Bitte zuerst in das Feld des Ehepartners klicken, der abgetrennt werden soll.';
    if (!(await confirmBox('Ehepartner abtrennen', `${p.name} von dieser Familie trennen? Die Person selbst bleibt erhalten.${f.children.length ? ` Die Kinder auf dieser Seite haben ${p.name} dann nicht mehr als Elternteil.` : ''}`, 'Abtrennen'))) return;
    await act('detach_partner', { couple: f.id, person: p.id });
  }
  await fixPlace();
  await go('family');
}
async function undo() { await pending; if (!(await needUser())) return; await act('undo'); await fixPlace(); toast('Rückgängig gemacht.', true); await show(); }
async function openFile() { const p = await openPath('Familiendatei öffnen', ['stammbaum']); if (p) { await call('open', { path: p }); opened(p); await start(); } }
async function importFile() {
  const source = await openPath('Alte Familiendatei auswählen', ['ftw', 'FTW', 'fbk', 'FBK']);
  if (!source) return;
  const target = await savePath('Neue Familiendatei speichern unter', 'Familie.stammbaum', 'stammbaum');
  if (!target) return;
  const r = await call('import', { source, target });
  opened(target);
  await start();
  dialog('Übernahme abgeschlossen', [h('p', {}, `${r.persons} Personen und ${r.couples} Ehen wurden übernommen. Die alte Datei ist unverändert.`), h('p', {}, `${r.findings.length} Stellen bitte ansehen. Die Liste steht unter Sicherung.`)], [btn('OK', () => $('#dlg').close(), true)]);
}
async function newFile() { const p = await savePath('Neue Familiendatei', 'Familie.stammbaum', 'stammbaum'); if (p) { await call('new', { path: p }); opened(p); await start(); } }
const opened = (p) => { store.set('file', p); Object.assign(st, { couple: null, neu: null, person: null, view: 'family', albumCouple: null, known: null, src: null }); $('#hinweis').hidden = true; findBar(false); };
const changeUser = async () => { const n = await ask('Wer arbeitet gerade?', 'Name für den Verlauf:', user()); if (n) { store.set('user', n); await refreshStatus(); } };

const edit = (what) => () => { if (!document.execCommand(what) && what === 'paste') throw 'Bitte zum Einfügen Strg+V drücken.'; };
/** Menü wie im alten Programm. Einträge, deren Text von der Ansicht abhängt, werden beim Aufklappen gebildet. */
const MENU = () => {
  const k = docKind() || 'family', has = (g) => OPTS[k]?.includes(g) && (!GROUPS[g].when || GROUPS[g].when(k, printOptions(k)));
  const group = (g, text) => [`${text || plainTitle(GROUPS[g], has(g) ? k : 'anc')}...`, () => openGroup(g, k), '', !has(g)];
  const off = !st.status.open, name = DOC_NAMES[k], listed = ['anc', 'desc', 'odt', 'kin', 'list', 'lab'].includes(k);
  return [
    ['Datei', [['Neue Familiendatei...', newFile, 'Strg+N'], ['Familiendatei öffnen...', openFile, 'Strg+F'], ['Familiendatei sichern...', () => go('safe'), '', off], ['Familiendatei kopieren/exportieren...', copyDialog, '', off], null, ['Alte Familiendatei übernehmen...', importFile], ['Aus GEDCOM-Datei importieren...', importGedcom], ['Datei anhängen/verbinden...', appendFile, '', off], null, ['Druckvorschau', () => openPreview(), '', off], [`${name} drucken...`, printNow, 'Strg+D', off], ['Stapeldrucken...', batchDialog, '', off], ['Seite einrichten...', () => openGroup('page', k), '', off || !has('page')], null, ['Beenden', () => T.core.invoke('quit'), 'Alt+F4', !T]]],
    ['Bearbeiten', [['Rückgängig', undo, 'Strg+Z', !st.status.undo], null, ['Ausschneiden', edit('cut'), 'Strg+X'], ['Kopieren', edit('copy'), 'Strg+C'], ['Einfügen', edit('paste'), 'Strg+V'], null, ['Nach Person suchen...', () => findBar(), 'Strg+S', off], ['Nach Bild/Objekt suchen...', findMedia, '', off], ['Fehler suchen...', errorDialog, '', off], null, ['Gehe zu...', openIndex, 'F2', off], null, ['Verlauf dieser Person', () => { st.histAll = false; return go('hist'); }, '', off], ['Verlauf der Familiendatei', () => { st.histAll = true; return go('hist'); }, '', off]]],
    ['Ansicht', [['Personenindex...', openIndex, 'F2', off], null, ...['family', 'baum', 'anc', 'desc', 'odt', 'kin', 'cal', 'fgs', 'list', 'lab'].map((v) => [DOC_NAMES[v], () => go(v), '', off]), ['Sammelalbum', async () => { await selected(); return album({ person: st.person }); }, '', off], [`Sammelalbum zur Heirat`, () => { if (st.couple === null) throw 'Bitte zuerst eine Familienseite öffnen.'; return album({ couple: st.couple }); }, '', off], null, ['Mehr zu', async () => more((await selected()).id), '', off], ['Mehr zur Heirat', () => { if (st.couple === null) throw 'Bitte zuerst eine Familienseite öffnen.'; return moreCouple({ id: st.couple }); }, '', off], ['Quelle', sourceDialog, 'Strg+Q', off], null, ['Zoom...', zoomDialog, '', off]]],
    ['Personen', [['Nicht verwandte Person hinzufügen', newPerson, '', off], null, ['Kind abtrennen', () => childAction('detach'), '', off], ['Ehepartner abtrennen', () => partnerAction('detach'), '', off], ['Kind anfügen...', () => childAction('attach'), '', off], ['Ehepartner anfügen...', () => partnerAction('attach'), '', off], null, ['Kind einfügen...', () => childAction('add'), '', off], ['Kind verschieben...', () => childAction('move'), '', off], ['Person löschen...', deletePerson, '', off], [`Personen${listed ? ` in ${name}` : ''} löschen...`, deleteMany, '', off || !listed], null, ['Kinder sortieren', () => childAction('sort'), '', off], null, ['Andere Ehepartner...', async () => otherSpouses((await selected()).id), '', off], ['Andere Eltern...', async () => otherParents((await selected()).id), '', off], null, ['Doppelt vorhandene Personen verbinden...', () => duplicates(), '', off], ['Zwei einzelne Personen verbinden...', mergePick, '', off]]],
    ['Bild/Objekt', [['Bild aus Datei einfügen...', () => insertMedia(true), '', off], ['Objekt einfügen...', () => insertMedia(false), '', off], null, ['Mehr zum Bild/Objekt...', () => mediaInfo(), '', st.view !== 'album'], ['Sammelalbum abspielen', async () => play(albumMedia(await data()).filter((m) => m.in_show)), '', st.view !== 'album']]],
    ['Inhalt', [group(k === 'cal' ? 'calItems' : 'items'), group('people'), group('line', 'Angeben'), group('title'), group('gens'), null, group('options')]],
    ['Format', [group('format'), group('width'), null, group('sort'), null, group('style'), group('fonts')]],
    ['Voreinst.', [['Name für den Verlauf...', changeUser], null, ['Start...', PREFS.start], ['Feldnamen...', PREFS.fields, '', off], ['Daten und Maße...', PREFS.dates, '', off], ['Titel...', PREFS.titles, '', off], ['Schnellfelder...', PREFS.quick], ['Fehlerüberprüfung...', PREFS.errors], ['Hilfesymbole...', PREFS.help], null, ['KI-Anbindung...', kiDialog, '', off], ['Sicherung und Erweiterungen', () => go('safe'), '', off]]],
    ['?', [['Inhalt', helpDialog, 'F1'], null, ['Familiendateistatus', fileStatus, 'Alt+F1', off], ['Nach Updates suchen...', () => findUpdate(true), '', !T], ['Info zu Familienstammbaum', async () => { const v = T ? ` ${await T.app.getVersion()}` : ''; dialog('Info', h('p', {}, `Familienstammbaum, neue Ausgabe${v}. Datei: ${st.status.path || 'keine'}`), [btn('OK', () => $('#dlg').close(), true)]); }]]],
  ];
};
const TOOLS = [['index', 'Index', openIndex, 'Personenindex'], ['family', 'Fam.ste', null, 'Familienseite'], ['album', 'Album', () => selected().then(() => album({ person: st.person })), 'Sammelalbum'], ['baum', 'Baum', null, 'Stammbaum als gezeichneter Baum'], ['anc', 'Ahnen', null, 'Ahnentafel'], ['desc', 'Nachk.', null, 'Nachkommentafel'], ['odt', 'Einger.', null, 'Eingerückte Nachkommenliste'], ['kin', 'Verw.', null, 'Verwandtschaftsliste'], ['cal', 'Kalend.', null, 'Kalender'], ['fgs', 'Fam.bl.', null, 'Familienblatt'], ['list', 'Liste', null, 'Liste'], ['lab', 'Etik.', null, 'Etiketten/Karten'], ['groesser', 'Vergr.', () => st.zoom?.(1), 'Vergrößern'], ['kleiner', 'Verkl.', () => st.zoom?.(-1), 'Verkleinern'], ['find', 'Suchen', () => findBar(), 'Nach Person suchen'], ['preview', 'Vorschau', () => openPreview(), 'Druckvorschau'], ['print', 'Drucken', () => printNow(), 'Drucken'], ['safe', 'Sichern', null, 'Sicherung und Erweiterungen'], ['hist', 'Verlauf', null, 'Verlauf: wer hat wann was geändert']];

function chrome() {
  const drop = (items) => h('div', {}, items.map((i) => (i ? h('button', { type: 'button', disabled: i[3], onmousedown: (e) => e.preventDefault(), onclick: guard(() => { closeMenus(); return i[1](); }) }, h('span', {}, i[0]), h('span', {}, i[2] || '')) : h('hr'))));
  $('#menu').replaceChildren(...MENU().map(([t], n) => {
    const d = h('details', {}, h('summary', { onmousedown: (e) => e.preventDefault() }, t), h('div'));
    // Vor dem Aufklappen füllen, damit Texte und Sperren zur Ansicht passen.
    d.firstChild.addEventListener('click', () => { if (!d.open) d.lastChild.replaceWith(drop(MENU()[n][1])); closeMenus(d); });
    d.firstChild.addEventListener('mouseenter', () => { const open = $('#menu details[open]'); if (open && open !== d) { open.open = false; d.lastChild.replaceWith(drop(MENU()[n][1])); d.open = true; } });
    return d;
  }));
  $('#tools').replaceChildren(...TOOLS.map(([v, t, f, title]) => h('button', { type: 'button', title, 'data-v': v, onclick: guard(f || (() => go(v))) }, pict(v, 41, 25), t)));
  tips();
  $('#who').addEventListener('click', guard(changeUser));
  document.addEventListener('click', (e) => { if (!e.target.closest('#menu')) closeMenus(); });
  document.addEventListener('keydown', (e) => {
    const k = e.key.toLowerCase(), c = e.ctrlKey || e.metaKey;
    // Quellen gibt es auch zu Feldern in „Mehr zu“.
    if ($('#dlg').open) { if (e.ctrlKey && k === 'q' && $('#dlg').querySelector('.tabs')) { e.preventDefault(); guard(async () => { document.activeElement?.blur(); await sourceDialog(); })(); } return; }
    if (e.key === 'Escape') closeMenus();
    // In einem gerade geänderten Feld gehört Strg+Z dem Textfeld.
    const typing = e.target.matches?.('input,textarea') && e.target.value !== e.target.defaultValue;
    const needs = (x) => (st.status.open ? x : null);
    const f = e.key === 'F2' ? needs(openIndex) : e.key === 'F1' ? (e.altKey ? needs(fileStatus) : helpDialog) : !c || e.shiftKey || e.altKey ? null : { z: typing ? null : needs(undo), d: needs(printNow), f: openFile, n: newFile, s: needs(() => findBar()), q: needs(sourceDialog) }[k];
    if (f) { e.preventDefault(); guard(f)(); }
  });
}
function closeMenus(except) { document.querySelectorAll('#menu details[open]').forEach((d) => { if (d !== except) d.open = false; }); }
async function refreshStatus() {
  st.status = await call('status', { user: user() });
  const b = st.status.backup;
  $('#saved').textContent = st.status.open ? `Alles gespeichert · ${b ? `letzte Sicherung ${when(b.at)}, geprüft` : 'noch keine Sicherung'}` : 'Keine Familiendatei geöffnet';
  $('#who').textContent = user() ? `Es arbeitet: ${user()}` : 'Wer arbeitet gerade?';
  document.title = st.status.open ? `Familienstammbaum – ${st.status.file}` : 'Familienstammbaum';
}
async function start() {
  await refreshStatus();
  if (!st.status.open) {
    $('#view').dataset.view = '';
    $('#view').replaceChildren(h('div', { className: 'sheet start' }, h('h1', {}, 'Familienstammbaum'), btn('Alte Familiendatei übernehmen...', importFile, true), btn('Familiendatei öffnen...', openFile), btn('Aus GEDCOM-Datei importieren...', importGedcom), btn('Neue Familiendatei...', newFile)));
    return;
  }
  if (st.couple === null || st.couple === undefined) {
    st.neu = null;
    // Wie im alten Programm: weiter bei der zuletzt gezeigten Familie.
    const last = Number(store.get(`letzte_${st.status.path || st.status.file}`));
    st.couple = last && (await data()).c.has(last) ? last : st.status.first;
  }
  await show();
}
// Erst wenn alle Dateien der Oberfläche geladen sind.
document.addEventListener('DOMContentLoaded', () => {
  chrome();
  guard(async () => {
    const last = store.get('file');
    if (T && last && store.get('start') !== 'nein' && !(await call('status', { user: '' })).open) await call('open', { path: last }).catch((e) => toast(e));
    await start();
    if (T && store.get('updates') !== 'nein') await findUpdate(false);
  })();
});
