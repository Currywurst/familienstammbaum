'use strict';
// Alle Ausgaben des alten Programms: Listen, Familienblatt, Kalender, Etiketten, Sammelalbum.
// Jede Funktion liefert Seiten aus einfachen Zeichenbefehlen. Bildschirm und Papier zeigen dasselbe.
/* global modern, inset, Satz, sheet, paginate, layout, boxesOf, lead, MM, COMMON, PRINT_DEFAULTS, font, wrap, picture, age, dateKey, MONTHS, yearOf, range, fold, baumTafel */
if (typeof module !== 'undefined') Object.assign(globalThis, require('./druck.js'), require('./daten.js'), require('./baum.js'));

const LIST_FORMATS = { custom: 'Selbstdefinierte Liste', marriage: 'Heirat', errors: 'Datenfehler', medical: 'Medizinische Informationen', address: 'Adresse', birthdays: 'Geburtstage der Personen, die noch am Leben sind', parents: 'Elternschaft' };
const LIST_TITLES = { custom: 'Liste', marriage: 'Heiratsliste', errors: 'Mögliche Datenfehler', medical: 'Liste mit medizinischen Informationen', address: 'Adressenliste', birthdays: 'Geburtstagsliste', parents: 'Elternliste' };
/** Etikettenbogen A4: Spalten, Reihen, Breite, Höhe, Abstände in Millimeter. Ränder ergeben sich durch Mitteln. */
const LABELS = {
  '3474': ['Avery Zweckform 3474, Etiketten 70 × 37', 3, 8, 70, 37, 0, 0], '3475': ['Avery Zweckform 3475, Etiketten 70 × 36', 3, 8, 70, 36, 0, 0], '3422': ['Avery Zweckform 3422, Etiketten 70 × 35', 3, 8, 70, 35, 0, 0],
  L7160: ['Avery Zweckform L7160, Adressetiketten 63,5 × 38,1', 3, 7, 63.5, 38.1, 2.5, 0], L7159: ['Avery Zweckform L7159, Adressetiketten 63,5 × 33,9', 3, 8, 63.5, 33.9, 2.5, 0], L7161: ['Avery Zweckform L7161, Adressetiketten 63,5 × 46,6', 3, 6, 63.5, 46.6, 2.5, 0],
  L7162: ['Avery Zweckform L7162, Adressetiketten 99,1 × 33,9', 2, 8, 99.1, 33.9, 2.5, 0], L7163: ['Avery Zweckform L7163, Adressetiketten 99,1 × 38,1', 2, 7, 99.1, 38.1, 2.5, 0], L7165: ['Avery Zweckform L7165, Versandetiketten 99,1 × 67,7', 2, 4, 99.1, 67.7, 2.5, 0],
  L7651: ['Avery Zweckform L7651, Mini-Etiketten 38,1 × 21,2', 5, 13, 38.1, 21.2, 2.5, 0], card: ['Visitenkarten 85 × 54, 10 Stück', 2, 5, 85, 54, 10, 0], post: ['Karteikarten A6, 4 Stück', 2, 2, 105, 148.5, 0, 0], own: ['Selbstdefiniert', 0, 0, 0, 0, 0, 0],
};
const ALBUM = { '3x2': [3, 2], '2x2': [2, 2], '2u1': null, '2x3': [2, 3], '3x3': [3, 3], own: null };
const SIZE10 = { text: { s: 10 }, name: { f: 'Times New Roman', s: 10 }, head: { s: 11 }, title: { s: 18 }, foot: { s: 10 }, page: { s: 10 } };
const DEFAULTS = {
  ...PRINT_DEFAULTS,
  baum: { ...PRINT_DEFAULTS.anc, tree: 'alle', mates: true, marks: true, mode: 'one', landscape: true, zoom: 'fit', border: 'kein', back: 'Weiß', margin: 0.7, fonts: { name: { s: 8.5 }, text: { f: 'Arial', s: 6.5 }, title: { s: 18 } } },
  odt: { ...COMMON, items: ['years'], fonts: { name: { f: 'Times New Roman', s: 8, b: 0 } }, border: 'einfach', gens: 99, indent: '.', indentCm: 0.6, numbers: true, firstGen: 1, maxLines: 0, blankLines: 0, spouses: true, repeat: true, direct: null, siblings: false },
  kin: { ...COMMON, fonts: SIZE10, items: ['birth'], grade: 'both', limit: true, up: 9, down: 9, cousins: 9, nearest: true, natural: false, sort: 'az', who: 'all', lines: false, nameOpt: { format: 2 } },
  list: { ...COMMON, fonts: SIZE10, format: 'custom', items: ['name', 'birth', 'death'], sort: 'az', who: 'all', caps: false, empty: false, lines: true, colWidth: 0, nameOpt: { format: 2 }, labels: 'ohne' },
  fgs: { ...COMMON, fonts: SIZE10, items: ['birth', 'death', 'father', 'mother', 'marriage_end', 'marriage_other'], labels: 'voll', emptyNames: true, blankKids: false, allSpouses: false, blank: false, creator: '', creator2: '', creator3: '', creator4: '', phone: '', date: '', box: 'rechteck' },
  lab: { ...COMMON, items: ['name', 'address'], labels: 'ohne', sheet: 'L7160', per: 'family', emptyLines: false, house: 0, who: 'all', sort: 'az', skip: 0, onlyWith: true, own: [2, 7, 99, 38, 2, 0], fonts: { text: { s: 10 }, name: { s: 11 } }, box: 'kein', nameOpt: {} },
  cal: { ...COMMON, fonts: { head: { s: 12 }, title: { s: 18 } }, border: 'doppelt', borderColor: 'Dunkelgrün', landscape: true, margin: 1, year: 0, month: -1, born: true, wed: true, ages: true, livingOnly: false, who: 'all', nameOpt: { nick: false }, box: 'rechteck' },
  book: { ...COMMON, layout: '2x2', own: [2, 2], sort: 'eigene', titleLine: true, dateLine: false, kindLine: false, textLine: false, pics: 'all' },
};
const DOC_NAMES = { anc: 'Ahnentafel', desc: 'Nachkommentafel', baum: 'Stammbaum', odt: 'Eingerückte Nachkommenliste', kin: 'Verwandtschaftsliste', cal: 'Kalender', fgs: 'Familienblatt', list: 'Liste', lab: 'Etiketten/Karten', book: 'Sammelalbum', family: 'Familienseite' };

function autoTitle(kind, db, ctx, o) {
  const n = () => db.name(db.p.get(ctx.person));
  switch (kind) {
    case 'anc': return `Vorfahren von ${n()}`;
    case 'desc': case 'odt': return o.direct ? `Direkte Nachkommen von ${n()} bis ${db.name(db.p.get(o.direct))}` : `Nachkommen von ${n()}`;
    case 'baum': return o.tree === 'alle' ? 'Unser Stammbaum' : `Stammbaum: ${o.tree === 'anc' ? 'Vorfahren' : 'Nachkommen'} von ${n()}`;
    case 'kin': return `Verwandte von ${n()}`;
    case 'list': return LIST_TITLES[o.format];
    case 'fgs': return 'Familienblatt';
    case 'book': { const c = ctx.albumCouple && db.c.get(ctx.albumCouple); return `Sammelalbum für ${c ? [c.partner1, c.partner2].map((i) => i && db.name(db.p.get(i))).filter(Boolean).join(' und ') : n()}`; }
    default: return '';
  }
}
/** Gewählte Personen in der gewählten Reihenfolge. */
const people = (db, ctx, o) => db.sort(o.who === 'group' ? (ctx.group || []).filter((i) => db.p.has(i)) : [...db.p.keys()], o.sort);

/** Vollständiges Dokument. `ctx`: person, couple, group, albumCouple. */
function report(kind, db, ctx, o, width) {
  const title = kind === 'lab' || kind === 'cal' ? '' : o.titleMode === 'own' ? o.title : autoTitle(kind, db, ctx, o);
  if (kind === 'anc' || kind === 'desc' || kind === 'baum') {
    const t = kind === 'baum' ? baumTafel(db, ctx, o, width) : layout(kind, boxesOf(kind, db, ctx.person, o), o, width);
    if (o.mode === 'many' && o.border !== 'kein') inset(t, 16);
    const l = paginate(t, o, title);
    return { ...l, title, tree: t, pages: l.pages.map((tile) => ({ tile })) };
  }
  if (kind === 'lab') return labels(db, ctx, o, width);
  const s = sheet(o, title);
  // Ohne „Titel auf jeder Seite“ gehört der Platz ab Seite 2 dem Inhalt nicht; er bleibt frei, damit alle Seiten gleich stehen.
  const f = new Satz(s.cw, s.ch, width);
  const extra = { odt, kin, list, fgs, cal, book }[kind](f, db, ctx, o, width) || {};
  return { ...s, title, scale: 1, font: font(o, 'text').s, rows: 1, cols: 1, pages: f.pages.map((prims) => ({ prims })), ...extra };
}

function odt(f, db, ctx, o) {
  const st = font(o, 'text'), name = font(o, 'name');
  const ind = o.indentCm * 10 * MM, only = o.direct && new Set([ctx.person, o.direct, ...db.line(o.direct, true)]);
  const seen = new Set();
  const line = (p, depth, sign) => {
    const x = Math.min(depth * ind, f.w * 0.7);
    const lines = db.lines(p, o);
    const all = [`${sign}${db.name(p, o.nameOpt)}`, lines.join(', ')].filter(Boolean).join('   ');
    // Führungszeichen bis zur Einrückung, wie „......Kurt Hess“.
    if (o.indent && x > 4) {
      const one = Math.max(1, f.width(o.indent, st));
      f.need(lead(name));
      f.add({ t: 'text', x: 0, y: f.y + name.s * 0.95, s: o.indent.repeat(Math.floor((x - 2) / one)), st });
    }
    f.text(all, name, { x, id: p.id, gap: o.blankLines * lead(name), max: o.maxLines || Infinity });
  };
  const walk = (id, depth, path) => {
    const p = db.p.get(id), again = seen.has(id);
    if (!p) return;
    const no = o.numbers ? `${o.firstGen + depth}  ` : '';
    if (again && !o.repeat) { f.text(`${no}${db.name(p, o.nameOpt)} (bereits angegeben)`, name, { x: Math.min(depth * ind, f.w * 0.7), id }); return; }
    seen.add(id);
    line(p, depth, no);
    if (depth + 1 >= o.gens && !o.spouses) return;
    for (const c of db.couples(id)) {
      const q = db.p.get(db.partner(c, id));
      if (o.spouses && q) line(q, depth, '   + ');
      if (depth + 1 >= o.gens || path.has(id)) continue;
      const kids = db.children(c, id);
      for (const k of kids) {
        if (only && !only.has(k) && !(o.siblings && kids.some((x) => only.has(x)))) continue;
        if (only && !only.has(k)) line(db.p.get(k), depth + 1, o.numbers ? `${o.firstGen + depth + 1}  ` : '');
        else walk(k, depth + 1, new Set(path).add(id));
      }
    }
  };
  walk(ctx.person, 0, new Set());
  return { note: `${seen.size} Nachkommen einschließlich der Ausgangsperson` };
}

function kin(f, db, ctx, o) {
  const rows = db.kinship(ctx.person, { limit: o.limit, up: o.up, down: o.down, cousins: o.cousins, nearest: o.nearest, natural: o.natural });
  const wanted = o.who === 'group' && new Set(ctx.group || []);
  const byId = new Map();
  for (const r of rows) if (!wanted || wanted.has(r.id)) byId.set(r.id, [...(byId.get(r.id) || []), r]);
  let ids = db.sort([...byId.keys()], o.sort === 'grad' ? 'az' : o.sort);
  if (o.sort === 'grad') { const key = (i) => { const r = byId.get(i)[0]; return r.id === ctx.person ? -1 : r.civil ?? 1000; }; ids = ids.sort((a, b) => key(a) - key(b)); }
  const items = o.items.filter((k) => k !== 'name' && k !== 'picture'), all = new Map(db.items().map((i) => [i.k, i.t]));
  const cols = [{ t: 'Name' }, ...items.map((k) => ({ t: all.get(k) || k })), { t: `Verwandtschaft mit ${db.name(db.p.get(ctx.person))}` }, ...(o.grade === 'both' ? [{ t: 'Zivil', align: 'center' }, { t: 'Kanonisch', align: 'center' }] : [])];
  const roman = (n) => (n === null || n === undefined ? '' : ['', 'I', 'II', 'III', 'IV', 'V', 'VI', 'VII', 'VIII', 'IX', 'X'][n] || String(n));
  f.table(cols, ids.map((i) => { const p = db.p.get(i), r = byId.get(i); return { id: i, cells: [db.name(p, o.nameOpt), ...items.map((k) => cell(db, p, k, o)), r.map((x) => x.term).join('\n'), ...(o.grade === 'both' ? [r.map((x) => roman(x.civil)).join('\n'), r.map((x) => (x.canon ?? '') + '').join('\n')] : [])] }; }), font(o, 'text'), font(o, 'head'), { lines: o.lines });
  return { note: `${ids.length} Personen` };
}
const cell = (db, p, k, o) => db.get(p, k).map((e) => db.entry(e, o.show?.[k], o.sources)).filter(Boolean).join('\n');

function list(f, db, ctx, o) {
  const st = font(o, 'text'), head = font(o, 'head');
  const ids = people(db, ctx, o), n = (id) => (db.p.has(id) ? db.name(db.p.get(id), o.nameOpt) : '');
  const each = (cols, make) => { const rows = ids.map((i) => { const c = make(db.p.get(i)); return c && { id: i, cells: c }; }).filter(Boolean); f.table(cols, rows, st, head, { lines: o.lines }); return rows.length; };
  let count, unit = 'Personen';
  if (o.format === 'custom') {
    const all = new Map(db.items().map((i) => [i.k, i])), items = o.items.filter((k) => all.has(k) && k !== 'picture'), w = o.colWidth ? o.colWidth * 10 * MM : 0;
    count = each(items.map((k) => ({ t: all.get(k).t, w })), (p) => items.map((k) => (k === 'name' ? db.name(p, o.nameOpt) : cell(db, p, k, o))));
  } else if (o.format === 'marriage') {
    const set = new Set(ids), order = new Map(ids.map((x, i) => [x, i]));
    const cs = [...db.c.values()].filter((c) => c.partner1 && c.partner2 && (set.has(c.partner1) || set.has(c.partner2))).sort((a, b) => (order.get(a.partner1) ?? 1e9) - (order.get(b.partner1) ?? 1e9) || a.id - b.id);
    f.table([{ t: db.words.husband }, { t: db.words.wife }, { t: `${db.words.marriage}sdatum` }, { t: `${db.words.marriage}sort` }, { t: 'Endstatus' }], cs.map((c) => ({ id: c.partner1, cells: [n(c.partner1), n(c.partner2), db.date(c.start_date), c.start_place, [c.end_status, db.date(c.end_date)].filter(Boolean).join(', ')] })), st, head, { lines: o.lines });
    count = cs.length; unit = 'Ehen';
  } else if (o.format === 'errors') {
    const by = new Map();
    for (const e of db.errors({ names: true, dates: true, caps: o.caps, empty: o.empty })) by.set(e.id, [...(by.get(e.id) || []), e.text]);
    count = each([{ t: 'Name' }, { t: 'Geburtsdatum' }, { t: 'Möglicher Fehler' }], (p) => by.has(p.id) && [db.name(p, o.nameOpt), db.date(p.birth_date), by.get(p.id).join('\n')]);
  } else if (o.format === 'medical') {
    count = each([{ t: 'Name' }, { t: 'Geburtsdatum' }, { t: 'Medizinische Informationen' }], (p) => {
      const t = ['height_cm', 'weight_g', 'cause_of_death', 'medical'].flatMap((k) => db.get(p, k).map((e) => (k === 'medical' ? e.text : `${{ height_cm: 'Größe', weight_g: 'Gewicht', cause_of_death: 'Todesursache' }[k]}: ${e.text}`)));
      return t.length > 0 && [db.name(p, o.nameOpt), db.date(p.birth_date), t.join('\n')];
    });
  } else if (o.format === 'address') {
    count = each([{ t: 'Name' }, { t: 'Adresse' }, { t: 'Telefon' }], (p) => (db.address(p).length || p.phone) && [db.name(p, o.nameOpt), db.address(p).join('\n'), p.phone]);
  } else if (o.format === 'birthdays') {
    count = each([{ t: 'Name' }, { t: 'Geburtstag' }, { t: 'Nächster Geburtstag' }, { t: 'Alter dann', align: 'right' }], (p) => {
      if (!db.living(p) || !p.birth_date || modern(p.birth_date)[0] === '?') return null;
      const [y, m, d] = p.birth_date.split('-').map(Number), now = db.today;
      if (!d || !y) return [db.name(p, o.nameOpt), db.date(p.birth_date), '', ''];
      const md = p.birth_date.slice(5), Y = Number(now.slice(0, 4)) + (md < now.slice(5) ? 1 : 0);
      return [db.name(p, o.nameOpt), db.date(p.birth_date), `${d}. ${MONTHS[m - 1]} ${Y}`, String(Y - y)];
    });
  } else {
    count = each([{ t: 'Name' }, { t: 'Vater' }, { t: 'Beziehung' }, { t: 'Mutter' }, { t: 'Beziehung' }], (p) => {
      const ls = db.up.get(p.id) || [];
      if (!ls.length) return null;
      const c = ls.map((l) => db.c.get(l.couple_id));
      return [db.name(p, o.nameOpt), c.map((x) => n(x.partner1)).join('\n'), ls.map((l) => l.father_relation).join('\n'), c.map((x) => n(x.partner2)).join('\n'), ls.map((l) => l.mother_relation).join('\n')];
    });
  }
  return { note: `${count} ${unit}` };
}

function fgs(f, db, ctx, o) {
  const st = font(o, 'text'), bold = font(o, 'name'), W = f.w, L = Math.min(W * 0.28, 130);
  const c = o.blank ? null : db.c.get(ctx.couple), all = new Map(db.items().map((i) => [i.k, i]));
  const label = (i) => `${o.labels === 'kurz' ? i.s || i.t : { birth: 'Geboren', death: 'Gestorben' }[i.k] || i.t}:`;
  const pair = (l, v, id) => f.row([{ s: l, x: 0, w: L, st, align: 'right' }, { s: v, x: L, w: W - L, st: { ...st, b: 0 } }], { pad: 1.5, id });
  const own = new Set(['name', 'picture', 'marriage', 'marriage_end', 'marriage_other', 'marriage_notes', 'children', 'child_count', 'spouses', 'notes', 'address', 'phone', 'medical', 'height_cm', 'weight_g', 'cause_of_death']);
  const line = (p, k) => {
    const found = p ? db.get(p, k).map((e) => db.entry(e, o.show?.[k], o.sources)).filter(Boolean) : [];
    if (found.length) found.forEach((v) => pair(label(all.get(k)), v, p.id));
    else if (o.emptyNames) pair(label(all.get(k)), '');
  };
  const block = (title, p) => {
    f.need(60);
    f.rule({ sw: 1.2 });
    f.space(3);
    const pic = p && o.items.includes('picture') && (db.media.get(p.id) || []).filter((m) => m.mime.startsWith('image/')).sort((a, b) => b.for_sheet - a.for_sheet || a.position - b.position)[0];
    const y0 = f.y, page = f.page, s = o.picWidth * 10 * MM;
    f.row([{ s: title, x: 0, w: L, st: bold, align: 'right' }, { s: p ? db.name(p, o.nameOpt) : '', x: L, w: W - L - (pic ? s : 0), st: bold }], { pad: 2, id: p?.id });
    if (pic) { f.need(s); f.add({ t: 'img', x: W - s, y: f.page === page ? y0 : f.y, w: s, h: s, m: pic }); }
    o.items.filter((k) => all.has(k) && !own.has(k)).forEach((k) => line(p, k));
    if (pic && f.page === page) f.y = Math.max(f.y, y0 + s + 4);
  };
  const others = (p) => { const list = p ? db.couples(p.id).filter((x) => x.id !== c?.id).map((x) => db.p.get(db.partner(x, p.id))).filter(Boolean) : []; if (o.allSpouses && (list.length || o.emptyNames)) pair('Andere Ehepartner:', list.map((q) => db.name(q, o.nameOpt)).join(', ')); };
  const [h, w] = [db.p.get(c?.partner1), db.p.get(c?.partner2)];
  // Ohne Ehe steht die Person allein auf dem Blatt.
  const solo = !c && !o.blank ? db.p.get(ctx.person) : null;
  if (solo) block(solo.sex === 'W' ? `${db.words.wife}:` : `${db.words.husband}:`, solo);
  else {
    block(`${db.words.husband}:`, h); others(h);
    block(`${db.words.wife}:`, w); others(w);
    f.rule({ sw: 1.2 }); f.space(3);
    const mar = [[`${db.words.marriage}:`, c && { date: c.start_date, place: c.start_place, src: db.src(c.id, 'start', true) }]];
    if (o.items.includes('marriage_end')) mar.push(['Ende der Ehe:', c && { text: c.end_status, date: c.end_date, place: c.end_place, src: db.src(c.id, 'end', true) }]);
    if (o.items.includes('marriage_other')) mar.push([`${db.words.other}:`, c && { date: c.other_date, place: c.other_place, src: db.src(c.id, 'other', true) }]);
    for (const [l, e] of mar) { const v = e ? db.entry(e, 'both', o.sources) : ''; if (v || o.emptyNames) pair(l, v); }
    f.need(50); f.rule({ sw: 1.2 }); f.space(3);
    f.text('KINDER', bold);
    const kids = c ? db.children(c).map((i) => db.p.get(i)).filter(Boolean) : [];
    const kid = (p, i) => {
      f.need(34); f.rule({ sw: 0.4 });
      f.row([{ s: `${i + 1}.`, x: 0, w: 22, st: bold, align: 'right' }, { s: p?.sex || '', x: 22, w: 22, st, align: 'center' }, { s: p ? db.name(p, o.nameOpt) : '', x: 44, w: W - 44, st: bold }], { pad: 2, id: p?.id });
      for (const k of ['birth', 'death', 'marriage'].filter((x) => x === 'marriage' || o.items.includes(x))) {
        if (k !== 'marriage') { line(p, k); continue; }
        const cs = p ? db.couples(p.id).slice(0, o.allSpouses ? 99 : 1) : [];
        cs.forEach((x) => { const q = db.p.get(db.partner(x, p.id)); const v = db.entry({ date: x.start_date, place: x.start_place }); if (q || v) { pair('Ehepartner:', q ? db.name(q, o.nameOpt) : '', q?.id); if (v || o.emptyNames) pair(`${db.words.marriage}:`, v); } });
        if (!cs.length && !p && o.emptyNames) { pair('Ehepartner:', ''); pair(`${db.words.marriage}:`, ''); }
      }
    };
    kids.forEach(kid);
    if (o.blankKids || o.blank) for (let i = 0; i < 3; i++) kid(null, kids.length + i);
  }
  const persons = solo ? [solo] : [h, w].filter(Boolean);
  const part = (title, rows) => { const r = rows.filter(([, v]) => v); if (!r.length) return; f.need(40); f.rule({ sw: 1.2 }); f.space(3); f.text(title, bold, { gap: 2 }); r.forEach(([l, v]) => { if (l) pair(l, v); else f.text(v, st, { gap: 4 }); }); };
  for (const p of persons) {
    const n = db.name(p, o.nameOpt), get = (k) => cell(db, p, k, o);
    if (o.items.includes('address') || o.items.includes('phone')) part(`Adresse und Telefon: ${n}`, [['Adresse:', o.items.includes('address') && db.address(p).join('\n')], ['Telefon:', o.items.includes('phone') && p.phone]]);
    const med = ['height_cm', 'weight_g', 'cause_of_death', 'medical'].filter((k) => o.items.includes(k));
    if (med.length) part(`Medizinische Informationen: ${n}`, med.map((k) => [label(all.get(k)), get(k)]));
    if (o.items.includes('notes')) part(`Notizen: ${n}`, (db.note.get(p.id) || []).map((x) => ['', x.text]));
  }
  if (c && o.items.includes('marriage_notes')) part(`Notizen zur ${db.words.marriage}`, (db.noteC.get(c.id) || []).map((x) => ['', x.text]));
  const made = [o.creator, o.creator2, o.creator3, o.creator4, o.phone && `Telefon: ${o.phone}`, o.date && `Datum: ${o.date}`].filter(Boolean);
  if (made.length) { f.need(20 + made.length * lead(st)); f.rule({ sw: 1.2 }); f.space(3); pair('Erstellt von:', made.join('\n')); }
  f.rule({ sw: 1.2 });
}

/** Haushaltsname in einem der Formate; `a` und `b` sind die Eheleute. */
function household(db, a, b, format, o) {
  const f = (p) => p.given.split(' ')[0], i = (p) => (f(p) ? `${f(p)[0]}.` : ''), up = (t) => (o?.upper ? t.toUpperCase() : t);
  const fam = a.family || b.family, other = b.family && fold(b.family) !== fold(a.family) && !o?.married ? b.family : fam;
  switch (format) {
    case 1: return `${i(a)} und ${i(b)} ${up(fam)}`;
    case 2: return `${f(a)} ${up(fam)} und ${f(b)} ${up(other)}`;
    case 3: return `${i(a)} ${up(fam)} und ${i(b)} ${up(other)}`;
    case 4: return `${f(a)} und ${f(b)}`;
    case 5: return `${up(fam)}, ${f(a)} und ${f(b)}`;
    case 6: return `Familie ${up(fam)}`;
    case 7: return `${db.salutation(a)} und ${db.salutation(b)} ${up(fam)}`.trim();
    default: return `${f(a)} und ${f(b)} ${up(fam)}`;
  }
}
function labels(db, ctx, o, width) {
  const own = (o.own || []).map(Number), [, cols, rows, w, h, gx, gy] = o.sheet === 'own' ? ['', ...own] : LABELS[o.sheet];
  if (!(cols > 0 && rows > 0 && w > 5 && h > 5 && cols * w + (cols - 1) * gx <= 210.5 && rows * h + (rows - 1) * gy <= 297.5)) throw 'Diese Maße passen nicht auf ein Blatt A4.';
  const x0 = Math.max(0, (210 - cols * w - (cols - 1) * gx) / 2), y0 = Math.max(0, (297 - rows * h - (rows - 1) * gy) / 2);
  const ids = people(db, ctx, o), set = new Set(ids), done = new Set(), out = [];
  for (const id of ids) {
    if (done.has(id)) continue;
    const p = db.p.get(id);
    let who = [p], name = db.name(p, o.nameOpt);
    if (o.per === 'family') {
      const c = db.couples(id).find((x) => !db.ended(x) && set.has(db.partner(x, id)) && !done.has(db.partner(x, id))), q = c && db.p.get(db.partner(c, id));
      // Eheleute mit verschiedenen eigenen Anschriften bekommen je ein Etikett.
      if (q && (!db.address(p).length || !db.address(q).length || db.address(p).join() === db.address(q).join())) { who = c.partner1 === id ? [p, q] : [q, p]; name = household(db, ...who, Number(o.house), o.nameOpt); }
    }
    const home = who.map((x) => db.home(x)).sort((a, b) => (a.from ? 1 : 0) - (b.from ? 1 : 0)).find((x) => x.lines.length) || { lines: [] };
    who.forEach((x) => done.add(x.id));
    if (o.items.includes('address') && o.onlyWith && !home.lines.length) continue;
    const st = font(o, 'text'), lines = [];
    for (const k of o.items) {
      if (k === 'name') lines.push([name, font(o, 'name')]);
      else if (k === 'address') { if (o.emptyLines) lines.push(...['street1', 'street2'].map((x) => [(home.from || who[0])[x] || ' ', st])); lines.push(...(o.emptyLines ? home.lines.slice(-3).filter((x) => ![who[0].street1, who[0].street2, home.from?.street1, home.from?.street2].includes(x)) : home.lines).map((x) => [x, st])); }
      else if (k !== 'picture') { const v = who.map((x) => db.lines(x, { ...o, items: [k] }).join(', ')).filter(Boolean).join(' / '); if (v || o.emptyLines) lines.push([v || ' ', st]); }
    }
    out.push({ id: who[0].id, lines, guess: !!home.from && who.every((x) => !db.address(x).length), pic: o.items.includes('picture') && picture(db, who[0].id, { picWhich: 'for_label' }) });
  }
  const pages = [];
  let cut = 0;
  out.forEach((e, i) => {
    const at = i + Number(o.skip || 0), n = at % (cols * rows), page = Math.floor(at / (cols * rows));
    while (pages.length <= page) pages.push([]);
    const X = (x0 + (n % cols) * (w + gx)) * MM, Y = (y0 + Math.floor(n / cols) * (h + gy)) * MM, W = w * MM, H = h * MM, pad = Math.min(8, W * 0.06);
    if (o.box !== 'kein') pages[page].push({ t: 'rect', x: X + 2, y: Y + 2, w: W - 4, h: H - 4, frame: true });
    // Angenommene Anschriften bekommen am Bildschirm eine gepunktete Umrandung.
    if (e.guess) pages[page].push({ t: 'rect', x: X + 1, y: Y + 1, w: W - 2, h: H - 2, dash: true, screen: true });
    const s = e.pic ? Math.min(H - 2 * pad, o.picWidth * 10 * MM) : 0;
    if (e.pic) pages[page].push({ t: 'img', x: X + pad, y: Y + pad, w: s, h: s, m: e.pic });
    // Zu viel Text wird verkleinert, nie abgeschnitten.
    let k = 1, set2;
    for (;;) {
      set2 = e.lines.flatMap(([t, st]) => wrap(t, W - 2 * pad - s, { ...st, s: st.s * k }, width).map((l) => [l, { ...st, s: st.s * k }]));
      if (set2.reduce((a, [, st]) => a + lead(st), 0) <= H - 2 * pad || k < 0.45) break;
      k -= 0.05;
    }
    if (k < 1) cut++;
    let y = Y + pad;
    for (const [l, st] of set2) { pages[page].push({ t: 'text', x: X + pad + s + (s ? 4 : 0), y: y + st.s * 0.95, s: l, st, id: e.id }); y += lead(st); }
  });
  if (!pages.length) pages.push([]);
  return { pw: 210, ph: 297, m: 0, head: 0, foot: 0, cw: 210 * MM, ch: 297 * MM, title: '', plain: true, scale: 1, font: font(o, 'text').s, rows: 1, cols: 1, pages: pages.map((prims) => ({ prims })), note: `${out.length} Etiketten/Karten${cut ? `, davon ${cut} mit verkleinerter Schrift` : ''}` };
}

function cal(f, db, ctx, o, width) {
  const now = db.today.split('-').map(Number), year = Number(o.year) || now[0];
  const months = Number(o.month) === 12 ? [...Array(12).keys()] : [Number(o.month) < 0 ? now[1] - 1 : Number(o.month)];
  const ids = o.who === 'none' ? [] : o.who === 'group' ? ctx.group || [] : [...db.p.keys()];
  const set = new Set(ids), events = new Map(), leap = new Date(year, 1, 29).getMonth() === 1;
  const put = (iso, text, id, old) => {
    if (!/^\d{4}-\d\d-\d\d$/.test(iso) || iso.startsWith('0000')) return;
    let [y, m, d] = iso.split('-').map(Number);
    if (y > year) return;
    let pre = '';
    if (m === 2 && d === 29 && !leap) { d = 28; pre = '(29. Februar) '; }
    const k = `${m - 1}-${d}`;
    events.set(k, [...(events.get(k) || []), { s: `${pre}${text}${o.ages && year > y ? ` (${year - y})` : ''}${old ? ' †' : ''}`, id }]);
  };
  for (const i of set) {
    const p = db.p.get(i);
    if (!p || p.no_calendar) continue;
    const alive = db.living(p);
    if (o.born && (alive || !o.livingOnly)) put(p.birth_date, db.name(p, o.nameOpt), i, !alive);
    if (o.wed) for (const c of db.couples(i)) {
      const q = db.p.get(db.partner(c, i));
      if (!q || q.no_calendar || db.ended(c) || (c.partner1 !== i && set.has(c.partner1))) continue;
      const both = db.living(p) && db.living(q);
      if (both || !o.livingOnly) put(c.start_date, `⚭ ${[c.partner1, c.partner2].map((x) => db.name(db.p.get(x), o.nameOpt)).join(' und ')}`, i, !both);
    }
  }
  const title = font(o, 'title'), head = font(o, 'head'), base = font(o, 'text'), cw = f.w / 7;
  months.forEach((m, n) => {
    if (n) f.next();
    f.text(o.titleMode === 'own' && o.title ? `${o.title} – ${MONTHS[m]} ${year}` : `${MONTHS[m]} ${year}`, title, { align: 'center', gap: 4 });
    ['Montag', 'Dienstag', 'Mittwoch', 'Donnerstag', 'Freitag', 'Samstag', 'Sonntag'].forEach((d, i) => f.add({ t: 'text', x: (i + 0.5) * cw, y: f.y + head.s, s: d, st: head, align: 'center' }));
    f.y += lead(head) + 2;
    const lead0 = (new Date(year, m, 1).getDay() + 6) % 7, days = new Date(year, m + 1, 0).getDate(), weeks = Math.ceil((lead0 + days) / 7);
    const top = f.y, room = f.h - top;
    // Schrift so weit verkleinern, bis alle Namen des Monats auf das Blatt passen.
    let st = base, hs, cells;
    for (;;) {
      cells = Array.from({ length: days }, (_, d) => (events.get(`${m}-${d + 1}`) || []).flatMap((e) => wrap(e.s, cw - 8, st, width).map((s, i) => ({ s: i ? `  ${s}` : s, id: e.id }))));
      hs = Array.from({ length: weeks }, (_, w) => Math.max(...cells.slice(Math.max(0, w * 7 - lead0), (w + 1) * 7 - lead0).map((c) => c.length)) * lead(st) + lead(head) + 6);
      if (hs.reduce((a, b) => a + b, 0) <= room || st.s <= 3) break;
      st = { ...st, s: st.s - 0.25 };
    }
    const need = hs.reduce((a, b) => a + b, 0), even = room / weeks;
    // Gleich hohe Wochen, solange der Platz reicht; sonst bekommt jede, was sie braucht.
    const hh = hs.every((x) => x <= even) ? hs.map(() => even) : hs.map((x) => (x * room) / Math.max(need, 1));
    let y = top;
    for (let w = 0; w < weeks; w++) {
      for (let i = 0; i < 7; i++) {
        const d = w * 7 + i - lead0;
        f.add({ t: 'rect', x: i * cw, y, w: cw, h: hh[w], cell: true });
        if (d < 0 || d >= days) continue;
        f.add({ t: 'text', x: i * cw + 4, y: y + head.s, s: String(d + 1), st: head });
        cells[d].forEach((l, k) => f.add({ t: 'text', x: i * cw + 4, y: y + lead(head) + 2 + k * lead(st) + st.s * 0.9, s: l.s, st, id: l.id }));
      }
      y += hh[w];
    }
    f.y = y;
  });
  return { note: '' };
}

function book(f, db, ctx, o) {
  const src = ctx.albumCouple ? db.mediaC.get(ctx.albumCouple) : db.media.get(ctx.person);
  const by = { eigene: (a, b) => a.position - b.position || a.id - b.id, title: (a, b) => a.title.localeCompare(b.title, 'de'), category: (a, b) => a.category.localeCompare(b.category, 'de'), date: (a, b) => dateKey(a.date) - dateKey(b.date) };
  const [key, dir] = o.sort.split('-');
  const pics = [...(src || [])].filter((m) => m.in_print || o.pics === 'every').sort((a, b) => by[key](a, b) * (dir === 'za' ? -1 : 1) || a.id - b.id);
  const st = font(o, 'text'), g = 12;
  // „2 über 1“: oben zwei Bilder, darunter eines in der Mitte.
  const [cols, rows] = o.layout === 'own' ? o.own.map((x) => Math.min(9, Math.max(1, Math.round(Number(x)) || 1))) : ALBUM[o.layout] || [2, 2];
  const slots = o.layout === '2u1' ? [[0, 0, 0.5, 0.5], [0.5, 0, 0.5, 0.5], [0.25, 0.5, 0.5, 0.5]] : Array.from({ length: cols * rows }, (_, i) => [(i % cols) / cols, Math.floor(i / cols) / rows, 1 / cols, 1 / rows]);
  pics.forEach((m, i) => {
    if (i && i % slots.length === 0) f.next();
    const [x, y, w, h] = slots[i % slots.length].map((v, k) => v * (k % 2 ? f.h : f.w));
    const text = [o.titleLine && m.title, o.kindLine && [m.category, m.kind].filter(Boolean).join(', '), o.dateLine && db.date(m.date), o.textLine && m.description].filter(Boolean).flatMap((t) => wrap(t, w - g, st, f.width)).slice(0, 8);
    const H = h - g - text.length * lead(st);
    if (m.mime.startsWith('image/')) f.add({ t: 'img', x: x + g / 2, y: y + g / 2, w: w - g, h: H - 4, m, frame: o.box !== 'kein' });
    else { f.add({ t: 'rect', x: x + g / 2, y: y + g / 2, w: w - g, h: H - 4, frame: true }); f.add({ t: 'text', x: x + w / 2, y: y + H / 2, s: m.kind || 'Objekt', st, align: 'center' }); }
    text.forEach((l, k) => f.add({ t: 'text', x: x + w / 2, y: y + g / 2 + H + k * lead(st) + st.s * 0.8, s: l, st, align: 'center' }));
  });
  if (!pics.length) f.text('Dieses Sammelalbum enthält keine Bilder/Objekte.', st);
  return { note: `${pics.length} Bilder/Objekte` };
}

/** Hängt mehrere Dokumente aneinander. `numbers`: keine, gesamt oder person. */
function stack(docs, numbers, first = 1) {
  let n = first;
  return docs.flatMap((d) => { if (numbers === 'person') n = first; return d.pages.map((p, i) => ({ doc: d, index: i, no: numbers === 'keine' ? null : n++ })); });
}

if (typeof module !== 'undefined') module.exports = { report, stack, household, autoTitle, DEFAULTS, LABELS, LIST_FORMATS, LIST_TITLES, DOC_NAMES, ALBUM };
