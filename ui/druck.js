'use strict';
// Geometrie der Tafeln und Seiten. Reine Berechnung: `width(text, stil)` misst in Punkt.
// Längen in Punkt (1/72 Zoll), Seitenmaße in Millimeter.
const MM = 72 / 25.4;
const PAPER = { A6: [105, 148], A5: [148, 210], A4: [210, 297], A3: [297, 420], A2: [420, 594], A1: [594, 841], A0: [841, 1189] };
const FONTS = {
  text: { t: 'Text', f: 'Times New Roman', s: 8 }, name: { t: 'Namen', f: 'Arial', s: 10, b: 1 }, head: { t: 'Generationsbezeichnungen und Spaltentitel', f: 'Times New Roman', s: 8 },
  title: { t: 'Titel', f: 'Times New Roman', s: 14, b: 1, i: 1 }, foot: { t: 'Fußnote', f: 'Times New Roman', s: 8 }, page: { t: 'Seitenzahlen', f: 'Times New Roman', s: 8 },
};
const COLORS = { Schwarz: '#000', Blau: '#00f', Zyan: '#0ff', Grün: '#0f0', Magenta: '#f0f', Rot: '#f00', Gelb: '#ff0', Weiß: '#fff', Dunkelblau: '#000080', Dunkelzyan: '#008080', Dunkelgrün: '#008000', Dunkelmagenta: '#800080', Dunkelrot: '#800000', Dunkelgelb: '#808000', Dunkelgrau: '#808080', Hellgrau: '#c0c0c0' };
const COMMON = {
  titleMode: 'auto', title: '', titleAll: false, foot: '', footBox: false, pageNo: true, firstNo: 1, paper: 'A4', landscape: false, margin: 1.5, zoom: '1', fonts: {},
  box: 'rechteck', fill: 'Weiß', shadow: 'Dunkelgrau', line: 'dünn', lineColor: 'Schwarz', border: 'kein', borderColor: 'Schwarz', back: 'Weiß',
  labels: 'kurz', emptyNames: false, sources: false, show: {}, nameOpt: {}, picPlace: 'left', picWidth: 2,
};
// Vorgaben wie im alten Programm: wirkliche Größe, bei Bedarf auf mehreren Seiten zum Zusammenkleben.
const TREE = { ...COMMON, items: ['birth', 'marriage', 'death'], margin: 1, gens: 10, headings: true, repeat: true, mode: 'many', size: 100, overlap: true, center: true, same: false, link: 'abgetrennt', boxWidth: 5.3 };
const PRINT_DEFAULTS = {
  anc: { ...TREE, layout: 'gedrängt', siblings: true, empty: false, border: 'doppelt', borderColor: 'Dunkelgrün', back: 'Keine' },
  desc: { ...TREE, items: ['birth', 'death', 'marriage'], fonts: { name: { s: 11, b: 0 }, text: { a: 'center' }, head: { s: 10 } }, layout: 'automatisch', narrow: false, direct: null, siblings: false },
};
/** Kleinste Schrift in Punkt, die auf Papier noch gut lesbar ist. */
const READABLE = 5.5;
const BOX = { pad: 5, gapX: 24, gapY: 7, step: 50, rule: 7 };
const font = (o, k) => ({ ...FONTS[k], ...o.fonts?.[k] });
const lead = (st) => st.s * 1.22;

/** Bricht Text an Wortgrenzen um; Zeilenschaltungen bleiben. */
function wrap(text, max, st, width) {
  return String(text).split('\n').flatMap((par) => {
    const out = [];
    let cur = '';
    for (const word of par.split(/\s+/).filter(Boolean)) {
      const next = cur ? `${cur} ${word}` : word;
      if (cur && width(next, st) > max) { out.push(cur); cur = word; } else cur = next;
    }
    out.push(cur);
    // Ein einzelnes überlanges Wort wird geteilt statt abgeschnitten.
    return out.flatMap((l) => {
      const parts = [];
      let rest = l;
      while (width(rest, st) > max && rest.length > 1) {
        let n = rest.length - 1;
        while (n > 1 && width(rest.slice(0, n), st) > max) n--;
        parts.push(rest.slice(0, n));
        rest = rest.slice(n);
      }
      return [...parts, rest];
    });
  });
}

/** Wandelt den Bestand in einen Baum aus Kästchen. `db` ist ein `Bestand`. */
function boxesOf(kind, db, id, o) {
  const seen = new Set();
  const names = db.p.has(id) ? o.nameOpt || {} : {};
  const box = (p, more = {}) => ({ id: p.id, name: db.name(p, names), lines: db.lines(p, o), pic: o.items.includes('picture') ? picture(db, p.id, o) : null, kids: [], ...more });
  const twice = (p) => { const again = seen.has(p.id); seen.add(p.id); return again && !o.repeat; };
  const blank = (left) => ({ name: '', lines: [], kids: left > 0 ? [0, 1].map((side) => ({ ...blank(left - 1), side })) : [] });
  const anc = (i, left, path) => {
    const p = db.p.get(i);
    if (!p) return o.empty && left >= 0 && o.gens <= 10 ? blank(left) : null;
    if (twice(p)) return { id: i, name: db.name(p, names), lines: ['bereits angegeben'], kids: [] };
    const { father, mother } = db.parents(i);
    // Ein Kreis in beschädigten Daten darf das Zeichnen nicht aufhängen.
    const deep = left > 0 && !path.has(i), next = new Set(path).add(i);
    return box(p, { kids: deep ? [anc(father, left - 1, next), anc(mother, left - 1, next)].map((k, i) => k && Object.assign(k, { side: i })).filter(Boolean) : [], more: left <= 0 && !!(father || mother) });
  };
  const only = kind === 'desc' && o.direct && new Set([id, o.direct, ...db.line(o.direct, true)]);
  const desc = (i, left, path) => {
    const p = db.p.get(i);
    if (twice(p)) return { id: i, name: db.name(p, names), lines: ['bereits angegeben'], kids: [] };
    const n = box(p), cs = db.couples(i);
    const next = new Set(path).add(i);
    n.lines = db.lines(p, { ...o, items: o.items.filter((k) => !['marriage', 'spouses'].includes(k)) });
    n.mates = [];
    cs.forEach((c) => {
      const q = db.p.get(db.partner(c, i)), own = db.children(c, i).filter((k) => db.p.has(k));
      const wed = o.items.includes('marriage') ? db.entry({ date: c.start_date, place: c.start_place }, o.show?.marriage) : '';
      if (q || wed) n.mates.push({ ...(q ? box(q) : { name: 'unbekannt', lines: [] }), couple: c.id });
      if (wed) n.mates.at(-1).lines = [...(q ? db.lines(q, { ...o, items: o.items.filter((k) => !['marriage', 'spouses'].includes(k)) }) : []), `${{ zeichen: '⚭ ', voll: `${db.words.marriage}: `, ohne: '' }[o.labels] ?? 'verh.: '}${wed}`];
      let kids = own;
      if (only) kids = kids.filter((k) => only.has(k) || (o.siblings && own.some((x) => only.has(x))));
      if (left <= 0 || path.has(i)) n.more ||= kids.length > 0;
      else n.kids.push(...kids.map((k) => { const x = only && !only.has(k) ? box(db.p.get(k)) : desc(k, left - 1, next); x.via = q || wed ? n.mates.length : 0; return x; }));
    });
    return n;
  };
  const root = kind === 'anc' ? anc(id, o.gens - 1, new Set()) : desc(id, o.gens - 1, new Set());
  root.me = true;
  if (kind === 'anc' && o.siblings) {
    // Wie im alten Programm im selben Kästchen, in der Reihenfolge der Geburt.
    const { link } = db.parents(id), order = link ? db.children(db.c.get(link.couple_id)) : [], me = order.indexOf(id);
    const of = (test) => db.siblings(id).filter((i) => test(order.indexOf(i))).map((i) => db.name(db.p.get(i), names));
    root.sibs = [of((i) => i >= 0 && i < me), of((i) => i < 0 || i > me)];
  }
  return root;
}
/** Bild einer Person: bevorzugtes Bild Nummer 1–3 oder nach Kategorie und Typ. */
function picture(db, id, o) {
  const list = (db.media.get(id) || []).filter((m) => m.mime.startsWith('image/')).sort((a, b) => a.position - b.position || a.id - b.id);
  const w = o.picWhich || 'for_tree1';
  if (w === 'category') return list.find((m) => (!o.picCategory || m.category === o.picCategory) && (!o.picKind || m.kind === o.picKind)) || null;
  return list.find((m) => m[w]) || (w === 'for_tree2' || w === 'for_tree3' ? null : list[0]) || null;
}

const ANC = ['Person', 'Eltern', 'Großeltern', 'Urgroßeltern'];
const DESC = ['Person', 'Kinder', 'Enkel', 'Urenkel'];
const heading = (kind, d) => (kind === 'anc' ? ANC : DESC)[d] || `${d - 2}fache Ur${kind === 'anc' ? 'großeltern' : 'enkel'}`;

/** Verteilt die Kästchen. Ergebnis: `boxes`, `links` (Linienzüge), `cols` (Beschriftungen), `w`, `h`. */
function layout(kind, root, o, width) {
  const W = o.boxWidth * 10 * MM, over = o.link === 'überlappend' ? BOX.pad * 2 : 0;
  const gapX = o.link === 'angrenzend' ? 0 : over ? -over : BOX.gapX;
  const fName = font(o, 'name'), fText = font(o, 'text'), pic = Math.min(o.picWidth * 10 * MM, W - 2 * BOX.pad);
  const down = kind === 'desc', slim = down && o.narrow;
  const stairs = !down && o.link === 'abgetrennt';
  const top = o.headings && !down ? lead(font(o, 'head')) * (stairs ? 2 : 1) + 9 : 0;
  const all = [];
  let depth = 0;
  const measure = (n, d) => {
    depth = Math.max(depth, d);
    n.d = d;
    all.push(n);
    const side = n.pic && o.picPlace !== 'center';
    const inner = W - 2 * BOX.pad - (down ? 0 : over) - (side ? pic + BOX.pad : 0);
    n.nameLines = wrap(n.name, inner, fName, width);
    n.textLines = n.lines.flatMap((l) => wrap(l, inner, fText, width));
    if (n.more) n.textLines.push('weitere vorhanden');
    n.sibLines = (n.sibs || []).map((list) => list.map((s) => wrap(s, inner, fName, width)));
    const text = Math.max(1, n.nameLines.length) * lead(fName) + n.textLines.length * lead(fText) + n.sibLines.flat().reduce((s, l) => s + l.length * lead(fName) + BOX.rule, 0);
    n.h = 2 * BOX.pad + (side ? Math.max(text, pic) : text + (n.pic ? pic + BOX.pad : 0));
    // Ohne gleiche Größe ist jedes Kästchen nur so breit wie sein Inhalt.
    const wide = Math.max(24, ...[...n.nameLines, ...n.sibLines.flat(2)].map((l) => width(l, fName)), ...n.textLines.map((l) => width(l, fText)), n.pic && !side ? pic : 0);
    n.w = stairs && !o.same ? Math.min(W, wide + 2 * BOX.pad + (side ? pic + BOX.pad : 0) + 2) : W;
    n.mates?.forEach((m) => { m.kids = []; measure(m, d); });
    n.kids.forEach((k) => measure(k, d + 1));
  };
  measure(root, 0);
  if (o.same) { const h = Math.max(...all.map((n) => n.h)); all.forEach((n) => { n.h = h; }); }
  const boxes = [], links = [];
  const put = (n, x, y) => { n.x = x; n.y = y; const b = { x, y, w: n.w, h: n.h, sibs: n.sibLines, name: n.nameLines, text: n.textLines, me: n.me, id: n.id, pic: n.pic && { m: n.pic, s: pic } }; boxes.push(b); return b; };
  const step = W + gapX, centre = (n) => n.y + n.h / 2;

  if (down) {
    // Wie im alten Programm: Generationen untereinander, Ehepartner als eigenes Kästchen daneben.
    const row = Array(depth + 1).fill(0), g = slim ? 6 : 16, mg = slim ? 8 : 14, tick = 9, stackGap = 7;
    const own = (n) => W + (n.mates?.length || 0) * (W + mg), rowH = (n) => Math.max(n.h, ...(n.mates || []).map((m) => m.h));
    // Mitte zwischen den Eheleuten; ohne Ehepartner unter dem Kästchen.
    const joint = (n, j) => (j ? j * (W + mg) - mg / 2 : W / 2);
    const prepare = (n) => {
      n.kids.forEach(prepare);
      const flat = n.kids.length > 1 && n.kids.every((k) => !k.kids.length && k.via === n.kids[0].via);
      n.stack = o.layout === 'einspaltig' ? flat : o.layout === 'automatisch' && flat && n.kids.length > 2;
      n.kids.forEach((k, i) => { if (!n.stack || !i) row[k.d] = Math.max(row[k.d], rowH(k)); });
      const w0 = own(n);
      if (n.stack) { n.from = joint(n, n.kids[0].via) + tick; n.L = 0; n.R = Math.max(w0, n.from + Math.max(...n.kids.map(own))); return; }
      const K = n.kids.reduce((s, k) => s + k.R - k.L, 0) + g * Math.max(0, n.kids.length - 1);
      const js = n.kids.map((k) => joint(n, k.via)), mid = js.length ? (Math.min(...js) + Math.max(...js)) / 2 : 0;
      n.from = mid - K / 2;
      n.L = Math.min(0, n.kids.length ? n.from : 0);
      n.R = Math.max(w0, n.kids.length ? n.from + K : 0);
    };
    prepare(root);
    row[0] = rowH(root);
    const couples = Math.max(1, ...all.map((n) => n.mates?.length || 0)), space = BOX.gapX + (couples - 1) * 4;
    const at = row.map((_, d) => row.slice(0, d).reduce((s, h) => s + h + space, 0));
    const lab = o.headings && depth ? 104 : 0;
    let bottom = 0;
    const place = (n, x, y) => {
      put(n, x, y);
      n.mates?.forEach((m, j) => { put(m, x + (j + 1) * (W + mg), y); links.push([[m.x - mg, y + 12], [m.x, y + 12]]); });
      bottom = Math.max(bottom, y + rowH(n));
      if (n.stack) {
        const jx = x + joint(n, n.kids[0].via);
        let ky = at[n.d + 1];
        for (const k of n.kids) { place(k, x + n.from, ky); links.push([[jx, k === n.kids[0] ? y + (k.via ? 12 : n.h) : ky - stackGap], [jx, ky + 12], [k.x, ky + 12]]); ky += rowH(k) + stackGap; }
        // Durchgehende Linie an der Spalte entlang.
        links.push([[jx, at[n.d + 1] + 12], [jx, n.kids.at(-1).y + 12]]);
        return;
      }
      let kx = x + n.from;
      for (const k of n.kids) {
        place(k, kx - k.L, at[k.d]);
        kx += k.R - k.L + g;
        // Kinder verschiedener Ehen hängen an eigenen Querlinien.
        const jx = x + joint(n, k.via), bus = at[k.d] - space / 2 + (Math.max(1, k.via) - 1 - (couples - 1) / 2) * 4;
        links.push([[jx, y + (k.via ? 12 : n.h)], [jx, bus], [k.x + W / 2, bus], [k.x + W / 2, k.y]]);
      }
    };
    place(root, lab - root.L, 0);
    return { boxes, links, gens: depth + 1, cols: lab ? row.map((_, d) => ({ x: 4, y: at[d] + 14, text: heading(kind, d), left: true, w: Math.min(96, width(heading(kind, d), font(o, 'head')) + 12) })).slice(1) : [], w: lab + root.R - root.L, h: bottom };
  }

  if (stairs) {
    const height = ancestorStairs(root, all, depth, o.layout);
    all.forEach((n) => { n.y += top; put(n, n.d * BOX.step, n.y); });
    for (const n of all) for (const k of n.kids) {
      const x = n.x + BOX.step / 2;
      links.push([[x, k.side ? n.y + n.h : n.y], [x, centre(k)], [k.x, centre(k)]]);
    }
    const cols = o.headings ? Array.from({ length: depth + 1 }, (_, d) => ({ x: d * BOX.step, y: lead(font(o, 'head')) * (1 + (d % 2)), text: heading(kind, d), left: true })) : [];
    return { boxes, links, cols, gens: depth + 1, w: Math.max(...boxes.map((b) => b.x + b.w), ...cols.map((c) => c.x + width(c.text, font(o, 'head')))), h: top + height };
  }
  const perfect = o.layout === 'perfekt' && depth <= 11;
  let height;
  if (perfect) {
    const slot = Math.max(...all.map((n) => n.h)) + BOX.gapY, H = slot * 2 ** depth;
    // Vater oben, Mutter unten: der Platz fehlender Ahnen bleibt frei.
    const walk = (n, i) => { n.y = ((i + 0.5) * H) / 2 ** n.d - n.h / 2; n.kids.forEach((k, j) => walk(k, 2 * i + (n.kids.length === 1 ? 0 : j))); };
    walk(root, 0);
    height = H - BOX.gapY / 2;
  } else if (o.layout === 'gedrängt') {
    // Umrisse je Spalte: Teilbäume rücken so nah zusammen, wie es ohne Überlappung geht.
    const pack = (n) => {
      const parts = n.kids.map(pack);
      const acc = [];
      n.kids.forEach((k, i) => {
        const c = parts[i];
        let shift = 0;
        c.forEach(([t], d) => { if (acc[d]) shift = Math.max(shift, acc[d][1] + BOX.gapY - t); });
        // Kinder bleiben in ihrer Reihenfolge untereinander.
        if (i === 0) shift = -c[0][0];
        const move = (m) => { m.y += shift; m.kids.forEach(move); };
        move(k);
        c.forEach(([t, b], d) => { acc[d] = acc[d] ? [Math.min(acc[d][0], t + shift), Math.max(acc[d][1], b + shift)] : [t + shift, b + shift]; });
      });
      const mid = n.kids.length ? (centre(n.kids[0]) + centre(n.kids.at(-1))) / 2 : 0;
      n.y = mid - n.h / 2;
      return [[n.y, n.y + n.h], ...acc];
    };
    const c = pack(root), lo = Math.min(...c.map((x) => x[0]));
    all.forEach((n) => { if (n.y !== undefined) n.y -= lo; });
    height = Math.max(...c.map((x) => x[1])) - lo;
  } else {
    const block = (n) => { n.sum = n.kids.reduce((s, k) => s + block(k), 0) + BOX.gapY * Math.max(0, n.kids.length - 1); n.block = Math.max(n.h, n.sum); return n.block; };
    block(root);
    const walk = (n, y) => { n.y = y + (n.block - n.h) / 2; let at = y + (n.block - n.sum) / 2; for (const k of n.kids) { walk(k, at); at += k.block + BOX.gapY; } };
    walk(root, 0);
    height = root.block;
  }
  all.forEach((n) => { n.y += top; });
  // Von hinten nach vorn, damit beim Überlappen das jüngere Kästchen vollständig lesbar bleibt.
  [...all].sort((a, b) => b.d - a.d).forEach((n) => put(n, n.d * step, n.y));
  for (const n of all) for (const k of n.kids) {
    const x = n.x + W, mid = gapX > 0 ? x + gapX / 2 : x;
    if (gapX > 0) links.push([[x, centre(n)], [mid, centre(n)], [mid, centre(k)], [k.x, centre(k)]]);
    else links.push([[x - over / 2, centre(n)], [x - over / 2, centre(k)]]);
  }
  const cols = o.headings ? Array.from({ length: depth + 1 }, (_, d) => ({ x: d * step + W / 2, y: lead(font(o, 'head')), text: heading(kind, d) })) : [];
  return { boxes, links, cols, gens: depth + 1, w: depth * step + W, h: top + height };
}

/**
 * Ahnentafel „Abgetrennt“: Jede Generation rückt um eine Stufe ein, der Vater steht über, die Mutter unter
 * dem Kind. Setzt `y` aller Kästchen und liefert die Höhe. Kästchen reichen über mehrere Stufen, deshalb
 * wird je Stufe gemerkt, von wo bis wo sie belegt ist.
 */
function ancestorStairs(root, all, depth, style) {
  const centre = (n) => n.y + n.h / 2, gap = BOX.gapY;
  if (style === 'perfekt' && depth <= 11) {
    // Gleiche Abstände: der Platz fehlender Ahnen bleibt frei.
    const H = (Math.max(...all.map((n) => n.h)) + gap) * 2 ** (depth + 1);
    const walk = (n, i) => { n.y = ((i + 0.5) * H) / 2 ** n.d - n.h / 2; n.kids.forEach((k) => walk(k, 2 * i + k.side)); };
    walk(root, 0);
  } else {
    const move = (n, by) => { n.y += by; n.kids.forEach((k) => move(k, by)); };
    const shifted = (c, by) => c.map(([a, b]) => [a + by, b + by]);
    /** So weit muss `b` nach unten, um unter `a` frei zu stehen. */
    const under = (a, b) => a.reduce((m, x, i) => (b[i] ? Math.max(m, x[1] + gap - b[i][0]) : m), -Infinity);
    const pack = (n) => {
      n.y = 0;
      let own = [];
      for (let i = n.d; i < n.d + Math.max(1, Math.ceil((n.w + 4) / BOX.step)); i++) own[i] = [0, n.h];
      const [f, m] = [0, 1].map((side) => n.kids.find((k) => k.side === side));
      let cf = [], cm = [];
      if (f) { cf = pack(f); const by = -under(cf, own); move(f, by); cf = shifted(cf, by); }
      if (m) { cm = pack(m); const by = Math.max(under(own, cm), under(cf, cm)); move(m, by); cm = shifted(cm, by); }
      if (f && m) {
        // Möglichst in die Mitte zwischen den Eltern, aber ohne eines der Kästchen zu berühren.
        const by = Math.max(0, Math.min((centre(f) + centre(m)) / 2 - centre(n), -under(own, cm)));
        n.y += by;
        own = shifted(own, by);
      }
      const out = [];
      for (const c of [own, cf, cm]) c.forEach(([a, b], i) => { out[i] = out[i] ? [Math.min(out[i][0], a), Math.max(out[i][1], b)] : [a, b]; });
      // Auch die Linien zu den Eltern brauchen Platz.
      out[n.d] = [Math.min(out[n.d][0], f ? centre(f) : Infinity), Math.max(out[n.d][1], m ? centre(m) : -Infinity)];
      if (style === 'gedrängt') return out;
      const [lo, hi] = [Math.min(...out.filter(Boolean).map((x) => x[0])), Math.max(...out.filter(Boolean).map((x) => x[1]))];
      return out.map(() => [lo, hi]);
    };
    pack(root);
  }
  const lo = Math.min(...all.map((n) => n.y));
  all.forEach((n) => { n.y -= lo; });
  return Math.max(...all.map((n) => n.y + n.h));
}

/** Papiermaß und nutzbare Fläche. Kopf und Fuß in Millimeter. */
function sheet(o, title) {
  const [a, b] = PAPER[o.paper] || PAPER.A4;
  const [pw, ph] = o.landscape ? [b, a] : [a, b];
  const m = o.margin * 10, head = title ? (lead(font(o, 'title')) * title.split('\n').length + 6) / MM : 0;
  const foot = (o.foot || o.pageNo ? (lead(font(o, 'foot')) * Math.max(1, (o.foot || '').split('\n').length) + (o.footBox ? 12 : 6)) / MM : 0);
  return { pw, ph, m, head, foot, cw: (pw - 2 * m) * MM, ch: (ph - 2 * m - head - foot) * MM };
}

/** Rückt die Tafel ein, damit rundum Platz für die Umrandung ist. */
function inset(t, by) {
  for (const b of [...t.boxes, ...t.cols]) { b.x += by; b.y += by; }
  t.links = t.links.map((l) => l.map(([x, y]) => [x + by, y + by]));
  return Object.assign(t, { w: t.w + 2 * by, h: t.h + 2 * by });
}

/** Teilt die Tafel auf Seiten auf. Koordinaten der Ausschnitte in Punkt der Tafel. */
function paginate(t, o, title = '') {
  const s = sheet(o, title), { cw, ch } = s, small = font(o, 'text').s;
  if (o.mode === 'one') {
    const scale = Math.min(cw / t.w, ch / t.h, 1.5);
    const w = cw / scale, h = ch / scale;
    return { ...s, scale, font: small * scale, pages: [{ x: o.center ? (t.w - w) / 2 : 0, y: o.center ? (t.h - h) / 2 : 0, w, h, row: 1, col: 1 }], rows: 1, cols: 1 };
  }
  // Auf mehreren Seiten umgibt die Umrandung die ganze Tafel, nicht jede Seite.
  const framed = o.border !== 'kein', edge = [[0, 0], [t.w, 0], [t.w, t.h], [0, t.h], [0, 0]];
  const scale = o.size / 100, over = o.overlap ? 10 * MM / scale : 0;
  const [w, h] = [cw / scale, ch / scale];
  const count = (total, size) => Math.max(1, Math.ceil((total - over - 0.01) / (size - over)));
  const [cols, rows] = [count(t.w, w), count(t.h, h)];
  // Zentriert heißt: der freie Rest verteilt sich auf beide Seiten.
  const x0 = o.center ? (t.w - (cols * (w - over) + over)) / 2 : 0, y0 = o.center ? (t.h - (rows * (h - over) + over)) / 2 : 0;
  const pages = [];
  for (let r = 0; r < rows; r++) for (let c = 0; c < cols; c++) {
    const p = { x: x0 + c * (w - over), y: y0 + r * (h - over), w, h, row: r + 1, col: c + 1 };
    if (t.boxes.some((k) => touches(k, p)) || t.links.some((l) => linkTouches(l, p)) || (framed && linkTouches(edge, p))) pages.push(p);
  }
  return { ...s, scale, font: small * scale, pages, rows, cols };
}
const touches = (k, p) => k.x < p.x + p.w && k.x + k.w > p.x && k.y < p.y + p.h && k.y + k.h > p.y;
const linkTouches = (l, p) => l.some((a, i) => { const b = l[i + 1]; return b && touches({ x: Math.min(a[0], b[0]) - 0.5, w: Math.abs(a[0] - b[0]) + 1, y: Math.min(a[1], b[1]) - 0.5, h: Math.abs(a[1] - b[1]) + 1 }, p); });

/** Fließender Satz: Zeilen, Tabellen und Linien, die von selbst auf die nächste Seite laufen. */
class Satz {
  constructor(w, h, width) { Object.assign(this, { w, h, width, pages: [[]], y: 0 }); }
  get page() { return this.pages.at(-1); }
  next() { this.pages.push([]); this.y = 0; this.onpage?.(); }
  /** Neue Seite, wenn der Rest nicht reicht. Auf leerer Seite nie, sonst liefe es endlos. */
  need(h) { if (this.y + h > this.h + 0.01 && this.y > (this.start || 0)) this.next(); }
  space(h) { this.y += h; }
  add(p) { this.page.push(p); return p; }
  text(s, st, { x = 0, w = this.w - x, align = 'left', id, gap = 0, max = Infinity } = {}) {
    let lines = wrap(s, w, st, this.width);
    if (lines.length > max) lines = [...lines.slice(0, max - 1), `${lines[max - 1]} …`];
    for (const l of lines) {
      this.need(lead(st));
      this.add({ t: 'text', x: align === 'center' ? x + w / 2 : align === 'right' ? x + w : x, y: this.y + st.s * 0.95, s: l, st, align, id });
      this.y += lead(st);
    }
    this.y += gap;
  }
  rule(o = {}) { this.add({ t: 'line', x1: o.x || 0, y1: this.y, x2: (o.x || 0) + (o.w ?? this.w), y2: this.y, sw: o.sw || 0.6 }); }
  /** Eine Zeile aus Zellen `{s, x, w, st, align, id}`; hohe Zeilen werden geteilt, wenn sie auf keine Seite passen. */
  row(cells, { pad = 3, line = false, id } = {}) {
    let parts = cells.map((c) => ({ ...c, lines: wrap(c.s, c.w - 2 * pad, c.st, this.width) }));
    const tall = (q) => Math.max(...q.map((c) => c.lines.length * lead(c.st)), 1) + 2 * pad;
    this.need(tall(parts) <= this.h - (this.start || 0) ? tall(parts) : 3 * Math.max(...parts.map((c) => lead(c.st))) + 2 * pad);
    while (parts.some((c) => c.lines.length)) {
      const room = Math.max(1, Math.floor((this.h - this.y - 2 * pad) / Math.max(...parts.map((c) => lead(c.st)))));
      const now = parts.map((c) => ({ ...c, lines: c.lines.slice(0, room) })), h = tall(now);
      for (const c of now) c.lines.forEach((l, i) => l && this.add({ t: 'text', x: c.align === 'right' ? c.x + c.w - pad : c.align === 'center' ? c.x + c.w / 2 : c.x + pad, y: this.y + pad + i * lead(c.st) + c.st.s * 0.95, s: l, st: c.st, align: c.align, id: c.id ?? id }));
      this.y += h;
      if (line) this.rule({ sw: 0.3 });
      parts = parts.map((c) => ({ ...c, lines: c.lines.slice(room) }));
      if (parts.some((c) => c.lines.length)) this.next();
    }
  }
  /** Tabelle mit wiederholtem Kopf. `cols`: `{t, w?, align?}`, Breite in Punkt oder nach Inhalt. */
  table(cols, rows, st, head, opt = {}) {
    const need = cols.map((c, i) => (c.w ? c.w : Math.min(this.w * 0.45, 8 + Math.max(...[...c.t.split(' ')].map((x) => this.width(x, head)), ...rows.slice(0, 2000).map((r) => Math.max(...String(r.cells[i] ?? '').split('\n').map((x) => this.width(x, st))))))));
    const fixed = cols.reduce((s, c, i) => s + (c.w ? need[i] : 0), 0), free = need.reduce((s, x) => s + x, 0) - fixed;
    const k = free > 0 ? Math.max(0.05, (this.w - fixed) / free) : 1;
    let wide = need.map((x, i) => (cols[i].w ? x : x * (k < 1 ? k : Math.min(k, 1.6))));
    // Zu eng: schmale Spalten behalten ihr längstes Wort, die breiten geben Platz ab.
    const least = cols.map((c, i) => (c.w ? need[i] : Math.min(need[i], 8 + Math.max(...c.t.split(' ').map((x) => this.width(x, head)), ...rows.slice(0, 2000).flatMap((r) => String(r.cells[i] ?? '').split(/\s+/).map((x) => this.width(x, st)))))));
    const floor = least.reduce((s, x) => s + x, 0);
    if (k < 1 && floor <= this.w) { const rest = need.reduce((s, x, i) => s + x - least[i], 0) || 1; wide = need.map((x, i) => least[i] + ((x - least[i]) * (this.w - floor)) / rest); }
    const xs = wide.map((_, i) => wide.slice(0, i).reduce((s, x) => s + x, 0));
    const cells = (list, style) => cols.map((c, i) => ({ s: list[i] ?? '', x: xs[i], w: wide[i], st: style, align: c.align }));
    const header = () => { const before = this.onpage; this.onpage = null; this.row(cells(cols.map((c) => c.t), head)); this.rule(); this.start = this.y; this.onpage = before; };
    this.onpage = header;
    header();
    for (const r of rows) this.row(cells(r.cells, r.bold ? { ...st, b: 1 } : st), { line: opt.lines, id: r.id });
    this.onpage = null;
    this.start = 0;
  }
}

if (typeof module !== 'undefined') module.exports = { wrap, boxesOf, layout, inset, paginate, sheet, heading, touches, linkTouches, picture, font, lead, Satz, COMMON, PRINT_DEFAULTS, FONTS, COLORS, PAPER, BOX, MM, READABLE };
