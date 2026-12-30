'use strict';
// Ansichten und Druck der Dokumente: Seiten zeichnen, Inhalt und Format einstellen, Stapeldruck.
/* global st, h, svg, btn, call, act, store, dialog, toast, guard, show, go, familyOf, T, $, pending, pickPerson, needUser, mediaUrl, views, report, stack, DEFAULTS, COMMON, LABELS, BOX, LIST_FORMATS, DOC_NAMES, COLORS, FONTS, PAPER, READABLE, NAME_FORMATS, HOUSE_FORMATS, MONTHS, touches, linkTouches, font, lead, sheet, Bestand, autoTitle, household, familyOf */

/** Aktueller Bestand; nach jeder Änderung frisch gelesen. */
async function data() {
  if (!st.db) {
    const version = st.dataNo;
    const [t, s] = await Promise.all([call('tables'), call('status', { user: store.get('user') })]);
    const db = new Bestand(t, s.labels, s.settings);
    db.pics = new Map();
    if (version !== st.dataNo) return data();
    st.db = db;
  }
  return st.db;
}
const canvas = document.createElement('canvas').getContext('2d');
const family = (f) => (f === 'Times New Roman' ? '"Times New Roman",Times,serif' : f === 'Courier New' ? '"Courier New",Courier,monospace' : 'Arial,Helvetica,sans-serif');
const css = (s) => `${s.i ? 'italic ' : ''}${s.b ? 700 : 400} ${s.s}px ${family(s.f)}`;
const widths = new Map();
/** Textbreite in Punkt. Gemessen wird groß, damit Rundungen der Schriftdarstellung nicht zählen. */
function textWidth(t, s) {
  const k = `${s.b ? 1 : 0}${s.i ? 1 : 0}${s.f}|${t}`;
  let w = widths.get(k);
  if (w === undefined) {
    if (widths.size > 60000) widths.clear();
    canvas.font = css({ ...s, s: 100 });
    w = canvas.measureText(t).width / 100;
    widths.set(k, w);
  }
  return w * s.s * 1.02;
}

const groupKey = () => `gruppe_${st.status.path || st.status.file || ''}`;
const readJson = (k, or) => { try { return JSON.parse(store.get(k)) ?? or; } catch { return or; } };
const group = () => {
  const own = readJson(groupKey(), null);
  if (Array.isArray(own)) return own;
  // Noch nichts gewählt: die Auswahl aus dem alten Programm.
  try { const old = JSON.parse(st.status.settings?.gruppe || '[]'); return Array.isArray(old) ? old : []; } catch { return []; }
};
/** Titel, Fußnote und Auswahl gehören zu einer Familiendatei. */
const optionsKey = (kind) => `druck_${st.status.path || st.status.file || ''}_${kind}`;
const printOptions = (kind) => {
  // Vorgabe, darüber die Einstellungen aus der Familiendatei (von der Übernahme), darüber die eigenen.
  let old = {};
  try { old = JSON.parse(st.status.settings?.[`druck_${kind}`] || '{}'); } catch { /* unlesbar: Vorgabe */ }
  const layers = [DEFAULTS[kind] || COMMON, old, readJson(optionsKey(kind), {})], o = Object.assign({}, ...layers);
  o.fonts = {};
  for (const l of layers) for (const [k, f] of Object.entries(l.fonts || {})) o.fonts[k] = { ...o.fonts[k], ...f };
  // Eine sekundäre Person aus einer anderen Datei gibt es hier nicht.
  if (o.direct && !st.db?.p.has(o.direct)) o.direct = null;
  return o;
};
const saveOptions = (kind, o) => store.set(optionsKey(kind), JSON.stringify(o));
const context = () => ({ person: st.person, couple: st.couple, group: group(), albumCouple: st.albumCouple });

// ---- Zeichnen ----
const ink = (name) => (name === 'Keine' ? 'none' : COLORS[name] || '#000');
const LINE = { dünn: 0.8, mittel: 1.8, dick: 3.2 };
function shape(x, y, w, ht, style, o) {
  const fill = ink(o.fill), stroke = ink(o.lineColor), out = [];
  const cut = (k, X = x, Y = y, W = w, H = ht) => `M${X + k} ${Y}H${X + W - k}Q${X + W - k} ${Y + k} ${X + W} ${Y + k}V${Y + H - k}Q${X + W - k} ${Y + H - k} ${X + W - k} ${Y + H}H${X + k}Q${X + k} ${Y + H - k} ${X} ${Y + H - k}V${Y + k}Q${X + k} ${Y + k} ${X + k} ${Y}Z`;
  const rect = (X, Y, W, H, a) => svg('rect', { x: X, y: Y, width: W, height: H, ...a });
  if (style === 'kein') return fill === '#fff' || fill === 'none' ? [] : [rect(x, y, w, ht, { fill })];
  if (style === 'schatten') out.push(rect(x + 3, y + 3, w, ht, { fill: ink(o.shadow) }));
  if (style === 'ecken') out.push(svg('path', { d: cut(4, x + 2.5, y + 2.5), fill: ink(o.shadow) }));
  if (style === 'ecken' || style === 'karte') out.push(svg('path', { d: cut(4), fill, stroke, 'stroke-width': 0.8 }));
  else out.push(rect(x, y, w, ht, { fill, stroke, 'stroke-width': 0.8 }));
  if (style === 'doppelt') out.push(rect(x + 2, y + 2, w - 4, ht - 4, { fill: 'none', stroke, 'stroke-width': 0.8 }));
  return out;
}
/** Umrandung der ganzen Seite in den sechs Formen des alten Programms. */
function borderArt(w, ht, o) {
  if (o.border === 'kein') return [];
  const a = { fill: 'none', stroke: ink(o.borderColor), 'stroke-width': 1 }, out = [];
  const ring = (d, k) => (k ? svg('path', { ...a, d: `M${d + k} ${d}H${w - d - k}V${d + k}H${w - d}V${ht - d - k}H${w - d - k}V${ht - d}H${d + k}V${ht - d - k}H${d}V${d + k}H${d + k}Z` }) : svg('rect', { ...a, x: d, y: d, width: w - 2 * d, height: ht - 2 * d }));
  const k = o.border === 'ecken' || o.border === 'zierecken' ? 12 : 0;
  out.push(ring(0.5, k));
  if (['doppelt', 'zier', 'zierecken'].includes(o.border)) out.push(ring(4, k));
  if (o.border === 'zier' || o.border === 'zierecken') {
    const m = w / 2;
    out.push(svg('path', { ...a, fill: ink(o.back) === 'none' ? '#fff' : ink(o.back), d: `M${m - 22} 4.5V-1H${m + 22}V4.5Z` }), svg('path', { ...a, d: `M${m - 14} 2l5 -3l5 3l5 -3l5 3l5 -3l5 3` }));
    if (o.border === 'zier') for (const [x, y] of [[0, 0], [w - 9, 0], [0, ht - 9], [w - 9, ht - 9]]) out.push(svg('rect', { ...a, x, y, width: 9, height: 9 }));
  }
  return out;
}
const words = (x, y, s, f, more = {}) => svg('text', { x, y, 'font-size': f.s, 'font-family': family(f.f), ...(f.b ? { 'font-weight': 700 } : {}), ...(f.i ? { 'font-style': 'italic' } : {}), ...(f.c && f.c !== 'Schwarz' ? { fill: ink(f.c) } : {}), 'xml:space': 'preserve', ...more }, s);
const picArt = (db, m, x, y, w, ht) => svg('image', { href: db.pics.get(m.id) || '', x, y, width: w, height: ht, preserveAspectRatio: 'xMidYMid meet' });
const owner = (id) => (id ? { 'data-id': id } : {});

/** Der gezeichnete Stammbaum. Grün ist der Bestand, blau, was aus den Kirchenbüchern neu dazukam. */
const HOLZ = { alt: '#7a5230', neu: '#2f6fc4', laub: '#e4f0d4', blatt: '#f4faea', rand: '#6b8f3c', blattNeu: '#dbe9fb', randNeu: '#1f5fbf' };
function drawBaum(db, t, p, o) {
  const g = svg('svg', { viewBox: `${p.x} ${p.y} ${p.w} ${p.h}`, class: 'baum' }), near = (b, by) => touches({ x: b.x - by, y: b.y - by, w: b.w + 2 * by, h: b.h + 2 * by }, p);
  // Laub: ein breiter heller Streifen unter jedem Ast und eine Wolke um jedes Blatt ergeben zusammen die Krone.
  const cut = { x: p.x - 60, y: p.y - 60, w: p.w + 120, h: p.h + 120 }, wide = { x: p.x - t.laub, y: p.y - t.laub, w: p.w + 2 * t.laub, h: p.h + 2 * t.laub };
  g.append(svg('g', { transform: `translate(${t.ox} ${t.oy})`, fill: 'none', stroke: HOLZ.laub, 'stroke-width': t.laub, 'stroke-linecap': 'round' }, ...t.wood.filter((k, i) => linkTouches(t.links[i], wide)).map((k) => svg('path', { d: k.d, 'stroke-width': Math.min(t.laub, 60 + Math.hypot(...k.pts[0]) * 0.6) }))));
  for (const b of t.boxes) if (near(b, 80)) g.append(svg('ellipse', { cx: b.cx, cy: b.cy, rx: b.lw / 2 + 62, ry: b.lh / 2 + 56, transform: `rotate(${b.turn} ${b.cx} ${b.cy})`, fill: HOLZ.laub }));
  const w = t.trunk / 2, x = t.ox, y = t.oy, f = t.foot;
  g.append(svg('path', { d: `M${x - w * 6} ${y + f + 12}Q${x} ${y + f - 26} ${x + w * 6} ${y + f + 12}Z`, fill: '#a9c283' }),
    svg('path', { d: `M${x - w} ${y - 2}C${x - w * 0.8} ${y + f * 0.6} ${x - w * 1.1} ${y + f * 0.85} ${x - w * 2.6} ${y + f}Q${x - w * 1.3} ${y + f - w * 0.35} ${x - w * 0.7} ${y + f + 6}Q${x} ${y + f - w * 0.5} ${x + w * 0.8} ${y + f + 6}Q${x + w * 1.4} ${y + f - w * 0.35} ${x + w * 2.6} ${y + f}C${x + w * 1.1} ${y + f * 0.85} ${x + w * 0.8} ${y + f * 0.6} ${x + w} ${y - 2}Z`, fill: HOLZ.alt }),
    svg('circle', { cx: x, cy: y, r: w, fill: HOLZ.alt }));
  // Zeichenerklärung neben dem Stamm, damit sie auch auf dem Papier steht.
  if (t.neu && o.marks) [['★ blau: neu aus den Kirchenbüchern', HOLZ.randNeu], ['✓ im Kirchenbuch gefunden', '#000'], ['? weicht ab, bitte prüfen', '#000']].forEach(([s, fill], i) => {
    const z = Math.max(8, w * 0.42);
    g.append(words(x + w * 3, y + f - z * (3.6 - i * 1.35), s, { ...font(o, 'name'), s: z }, { fill }));
  });
  const wood = svg('g', { transform: `translate(${x} ${y})`, fill: 'none', 'stroke-linecap': 'round' });
  // Dicke Äste zuerst, neue Zweige obenauf, damit ihre Farbe zu sehen bleibt.
  t.wood.map((k, i) => [k, t.links[i]]).sort((a, b) => a[0].neu - b[0].neu || b[0].w - a[0].w).forEach(([k, l]) => { if (linkTouches(l, cut)) wood.append(svg('path', { d: k.d, stroke: k.neu ? HOLZ.neu : HOLZ.alt, 'stroke-width': k.neu ? Math.max(2.2, k.w) : k.w })); });
  g.append(wood);
  for (const b of t.boxes) {
    if (!near(b, 0)) continue;
    const X = -b.lw / 2, Y = -b.lh / 2, W = b.lw, H = b.lh, k = Math.min(9, H / 2);
    // Blattform: zwei runde, zwei spitze Ecken.
    const e = svg('g', { ...owner(b.id), transform: `translate(${b.cx} ${b.cy}) rotate(${b.turn})`, ...(b.neu ? { class: 'neu' } : {}) },
      svg('path', { d: `M${X} ${Y + k}Q${X} ${Y} ${X + k} ${Y}H${X + W}V${Y + H - k}Q${X + W} ${Y + H} ${X + W - k} ${Y + H}H${X}Z`, fill: b.neu ? HOLZ.blattNeu : HOLZ.blatt, stroke: b.neu ? HOLZ.randNeu : HOLZ.rand, 'stroke-width': b.neu ? 1.4 : 0.8 }));
    let z = Y + 2;
    for (const l of b.lines) {
      const neu = o.marks && db.fund(l.id) === 'neu';
      e.append(words(0, z + l.st.s * 0.95, l.s, l.st, { 'text-anchor': 'middle', ...owner(l.id), ...(neu ? { fill: '#123f86' } : {}) }));
      z += lead(l.st);
    }
    e.append(svg('title', {}, `${b.lines.map((l) => l.s).join('\n')}\n\nKlick: Familienseite`));
    g.append(e);
  }
  return g;
}
/** Zeichenerklärung zum Stammbaum. */
const legende = (t, o) => (t.neu && o.marks ? h('span', { className: 'leg' }, h('i', { style: `background:${HOLZ.blatt};border-color:${HOLZ.rand}` }), 'Bestand', h('i', { style: `background:${HOLZ.blattNeu};border-color:${HOLZ.randNeu}` }), `★ neu aus den Kirchenbüchern (${t.neu})`, h('b', {}, '✓'), 'im Kirchenbuch gefunden', h('b', {}, '?'), 'weicht ab, bitte prüfen') : null);
const HINWEIS = 'Klick auf ein Blatt: Familienseite · Ziehen: verschieben · Äste ohne Namen fassen Familien nur zusammen';
function drawTile(db, t, p, o) {
  if (t.art === 'baum') return drawBaum(db, t, p, o);
  const g = svg('svg', { viewBox: `${p.x} ${p.y} ${p.w} ${p.h}` }), head = font(o, 'head'), name = font(o, 'name'), text = font(o, 'text');
  if (o.mode === 'many' && o.border !== 'kein') g.append(svg('g', { transform: 'translate(2 2)' }, ...borderArt(t.w - 4, t.h - 4, o)));
  for (const c of t.cols) if (touches({ x: c.x - 100, y: c.y - 14, w: 204, h: 18 }, p)) {
    if (c.w) g.append(...shape(c.x, c.y - 4 - head.s, c.w, head.s + 9, o.box, o));
    g.append(words(c.x + (c.w ? 5 : 0), c.y, c.text, head, { 'text-anchor': c.left ? 'start' : 'middle' }));
  }
  const line = { fill: 'none', stroke: ink(o.lineColor), 'stroke-width': LINE[o.line] };
  for (const l of t.links) if (linkTouches(l, p)) g.append(svg('path', { d: `M${l.map((q) => q.join(' ')).join('L')}`, ...line }));
  for (const b of t.boxes) {
    if (!touches(b, p)) continue;
    const e = svg('g', owner(b.id), ...shape(b.x, b.y, b.w, b.h, o.box, o));
    const side = b.pic && o.picPlace !== 'center' ? b.pic.s + 5 : 0;
    let y = b.y + 5;
    if (b.pic) {
      const x = o.picPlace === 'center' ? b.x + (b.w - b.pic.s) / 2 : o.picPlace === 'right' ? b.x + b.w - 5 - b.pic.s : b.x + 5;
      e.append(picArt(db, b.pic.m, x, y, b.pic.s, b.pic.s));
      if (o.picPlace === 'center') y += b.pic.s + 5;
    }
    const x0 = b.x + 5 + (o.picPlace === 'right' ? 0 : side), w0 = b.w - 10 - side;
    const put = (s, f) => { const al = f.a || 'left'; e.append(words(al === 'center' ? x0 + w0 / 2 : al === 'right' ? x0 + w0 : x0, y + f.s * 0.95, s, f, { 'text-anchor': { left: 'start', center: 'middle', right: 'end' }[al] })); y += lead(f); };
    const rule = () => { e.append(svg('line', { x1: x0, x2: x0 + w0, y1: y + 3, y2: y + 3, stroke: ink(o.lineColor), 'stroke-width': 0.6 })); y += BOX.rule; };
    const [before, after] = b.sibs?.length ? b.sibs : [[], []];
    before.forEach((l) => { l.forEach((s) => put(s, name)); rule(); });
    b.name.forEach((s) => put(s, name));
    b.text.forEach((s) => put(s, text));
    after.forEach((l) => { rule(); l.forEach((s) => put(s, name)); });
    g.append(e);
  }
  return g;
}
function drawPage(db, prims, r, o, paper) {
  const g = svg('svg', { viewBox: `0 0 ${r.cw} ${r.ch}` });
  for (const x of prims) {
    if (x.t === 'text') g.append(words(x.x, x.y, x.s, x.st, { 'text-anchor': { center: 'middle', right: 'end' }[x.align] || 'start', ...owner(x.id) }));
    else if (x.t === 'line') g.append(svg('line', { x1: x.x1, y1: x.y1, x2: x.x2, y2: x.y2, stroke: '#000', 'stroke-width': x.sw }));
    else if (x.t === 'img') { if (x.frame) g.append(...shape(x.x, x.y, x.w, x.h, o.box, o)); g.append(picArt(db, x.m, x.x + 2, x.y + 2, x.w - 4, x.h - 4)); } else if (x.cell) g.append(svg('rect', { x: x.x, y: x.y, width: x.w, height: x.h, fill: ink(o.fill), stroke: ink(o.lineColor), 'stroke-width': LINE[o.line] }));
    else if (x.dash) { if (!paper) g.append(svg('rect', { x: x.x, y: x.y, width: x.w, height: x.h, fill: 'none', stroke: '#808080', 'stroke-dasharray': '2 2', class: 'noprint' })); } else g.append(...shape(x.x, x.y, x.w, x.h, o.box, o));
  }
  return g;
}
/** Lädt die Bilder, die ein Dokument braucht. Nicht darstellbare bleiben leer. */
async function loadPics(db, r) {
  const need = new Map();
  for (const p of r.pages) for (const x of p.prims || []) if (x.m) need.set(x.m.id, x.m);
  for (const b of r.tree?.boxes || []) if (b.pic) need.set(b.pic.m.id, b.pic.m);
  await Promise.all([...need.values()].filter((m) => !db.pics.has(m.id)).map(async (m) => db.pics.set(m.id, await mediaUrl(m).catch(() => ''))));
}
/** Länge in Millimeter; `--k` ist der Zoom am Bildschirm und der Ausgleich beim Drucken. */
const mm = (v) => `calc(${v}mm * var(--k))`;
/** Ein Blatt mit Titel, Inhalt, Fußnote und Seitenzahl. */
function sheetOf(db, r, o, i, no, body) {
  const p = r.pages[i], many = r.pages.length > 1, f = { t: font(o, 'title'), f: font(o, 'foot'), n: font(o, 'page') };
  const style = (x) => `font:${x.i ? 'italic ' : ''}${x.b ? 700 : 400} calc(${x.s}pt*var(--k))/1.22 ${family(x.f)};text-align:${x.a || 'center'};${x.c ? `color:${ink(x.c)}` : ''}`;
  const where = p.tile && many ? ` · Reihe ${p.tile.row}, Spalte ${p.tile.col}` : '';
  const back = ink(o.back);
  const frame = r.plain || o.border === 'kein' || (p.tile && o.mode === 'many') ? null : svg('svg', { class: 'pgr', viewBox: `0 0 ${r.cw + 16} ${(r.ph - 2 * r.m) * 72 / 25.4 + 16}`, style: `left:calc(${r.m}mm*var(--k) - 8pt*var(--k));top:calc(${r.m}mm*var(--k) - 8pt*var(--k));width:calc(${r.cw + 16}pt*var(--k))` }, ...borderArt(r.cw + 16, (r.ph - 2 * r.m) * 72 / 25.4 + 16, o));
  return h('div', { className: 'slot' }, h('div', { className: 'pg', style: `width:${mm(r.pw)};height:${mm(r.ph - 0.3)};padding:${mm(r.m)};background:${back === 'none' ? '#fff' : back}` }, frame,
    r.head ? h('div', { className: 'pgt', style: `height:${mm(r.head)};${style(f.t)}` }, i === 0 || o.titleAll ? r.title : '') : null,
    h('div', { className: 'pgb', style: `height:${mm(r.ph - 0.3 - 2 * r.m - r.head - r.foot)}` }, body),
    r.foot ? h('div', { className: 'pgf', style: `height:${mm(r.foot)}` }, h('span', { className: o.footBox && o.foot ? 'boxed' : '', style: style({ a: 'left', ...f.f }) }, o.foot), o.pageNo && no !== null && (many || no > 1 || o.firstNo > 1) ? h('span', { style: style({ a: 'right', ...f.n }) }, `Seite ${no}${where}`) : '') : null));
}
/** Die ganze Tafel am Stück, mit Titel und Fußnote. */
function wholeTree(db, r, o) {
  const t = r.tree, pt = (v) => `calc(${v * r.scale}pt*var(--k))`, g = drawTile(db, t, { x: 0, y: 0, w: t.w, h: t.h }, o);
  const edges = (a, size) => new Set(r.pages.flatMap(({ tile }) => [tile[a], tile[a] + tile[size]]));
  const dots = { stroke: '#404040', 'stroke-width': 0.8 / r.scale, 'stroke-dasharray': `${0.8 / r.scale} ${1.6 / r.scale}` };
  for (const x of edges('x', 'w')) g.append(svg('line', { x1: x, x2: x, y1: 0, y2: t.h, ...dots }));
  for (const y of edges('y', 'h')) g.append(svg('line', { x1: 0, x2: t.w, y1: y, y2: y, ...dots }));
  g.setAttribute('style', `display:block;width:${pt(t.w)};height:${pt(t.h)}`);
  const text = (f) => `font:${f.i ? 'italic ' : ''}${f.b ? 700 : 400} calc(${f.s}pt*var(--k))/1.22 ${family(f.f)};white-space:pre-line;${f.c ? `color:${ink(f.c)}` : ''}`;
  return h('div', { className: 'ganz noprint', style: ink(o.back) === 'none' ? '' : `background:${ink(o.back)}` }, r.title && h('div', { style: `${text(font(o, 'title'))};text-align:center;padding-bottom:12px` }, r.title), g,
    o.foot && h('div', { className: 'pgf', style: 'padding-top:12px' }, h('span', { className: o.footBox ? 'boxed' : '', style: text(font(o, 'foot')) }, o.foot)));
}
const drawBody = (db, r, o, i) => { const p = r.pages[i]; return p.tile ? drawTile(db, r.tree, p.tile, o) : drawPage(db, p.prims, r, o); };

/** Bildschirmansicht der Familienseite als ein Blatt. */
async function familySheet(r) {
  const live = await views.family();
  live.querySelectorAll('.noprint, .ib').forEach((e) => e.remove());
  live.querySelectorAll('input, select').forEach((e) => { if (e.placeholder && !e.value) (e.closest('.k') || e).remove(); else e.replaceWith(h('span', { className: 'val' }, e.value)); });
  const body = h('div', { className: 'fit' }, live);
  // `show` ruft das gleich nach dem Einhängen auf: Ein sofort folgender Druck darf kein unskaliertes Blatt erwischen.
  body.fit = () => {
    const [w, ht] = [(r.pw - 2 * r.m) * 96 / 25.4, (r.ph - 2 * r.m - r.head - r.foot) * 96 / 25.4];
    body.style.transform = `scale(calc(${Math.min(w / body.offsetWidth, ht / body.offsetHeight)} * var(--k)))`;
  };
  return body;
}

// ---- Seitenansicht ----
/**
 * Der Mac druckt 0,8 statt 0,75 Punkt je Pixel; der Faktor stellt die echte Größe wieder her. Er rundet die
 * Seitenhöhe außerdem ab: Ein Blatt in voller Höhe ergäbe ein leeres Zwischenblatt, deshalb 1 mm Luft im Rand.
 */
const paperStyle = (r, zoom) => h('style', {}, `@page{size:${r.pw}mm ${r.ph}mm;margin:0}@media screen{.pgs{--k:${zoom}}.slot{width:${mm(r.pw)};height:${mm(r.ph - 0.3)}}}@media print{.slot{height:calc(${r.ph - 1}mm*var(--k))}.pgs{--k:${/Mac(?!.*Chrome)/.test(navigator.userAgent) ? 0.9375 : 1}}}`);
const ZOOMS = [['fit', 'Auf Fenstergröße'], ['0.25', '25 %'], ['0.5', '50 %'], ['0.75', '75 %'], ['1', 'Tatsächliche Größe'], ['2', '200 %'], ['4', '400 %']];
const fitZoom = (r, side) => Math.max(0.1, Math.min(1.6, ($('#view').clientWidth - side) / (r.pw * 96 / 25.4)));

/** Gemeinsame Ansicht aller Dokumente. `panel`: Druckvorschau mit Einstellungen daneben. */
async function documentView(kind, panel) {
  const db = await data(), o = printOptions(kind);
  const set = (c) => { saveOptions(kind, { ...printOptions(kind), ...c }); return show(); };
  let r, wrong = '';
  if (kind === 'family') r = { ...sheet(o, o.titleMode === 'own' ? o.title : ''), title: o.titleMode === 'own' ? o.title : '', font: 99, pages: [{}] };
  else {
    try { r = report(kind, db, context(), o, textWidth); } catch (e) {
      if (typeof e !== 'string') throw e;
      wrong = e;
      r = { ...sheet(o, ''), title: '', font: 99, pages: [{ prims: [] }] };
    }
  }
  await loadPics(db, r);
  st.paper = [r.pw, r.ph];
  const LIMIT = 400, count = Math.min(r.pages.length, st.allPages ? Infinity : LIMIT);
  const bodies = kind === 'family' ? [await familySheet(r)] : null;
  const pages = Array.from({ length: count }, (_, i) => sheetOf(db, r, o, i, o.firstNo + i, bodies ? bodies[i] : drawBody(db, r, o, i)));
  const baum = kind === 'baum';
  const small = r.tree && r.font < READABLE && (!baum || panel);
  let zoom = o.zoom === 'fit' ? (baum && !panel ? Math.min(fitZoom(r, 60), Math.max(0.1, ($('#view').clientHeight - 125) / (r.ph * 96 / 25.4))) : fitZoom(r, panel ? 392 : 60)) : Number(o.zoom);
  const zoomBox = h('select', { 'aria-label': 'Zoom', style: 'width:200px', onchange: guard((e) => set({ zoom: e.target.value })) }, ZOOMS.map(([v, tx]) => h('option', { value: v, selected: v === String(o.zoom) }, tx)));
  const frei = h('option', { value: 'frei', hidden: true });
  zoomBox.append(frei);
  if (baum && !ZOOMS.some(([v]) => v === String(o.zoom))) { frei.textContent = `${Math.round(zoom * 100)} %`; frei.hidden = false; frei.selected = true; }
  // Der Stammbaum wird stufenlos vergrößert, ohne ihn neu zu zeichnen.
  const near = (k, x, y) => {
    const v = $('#view'), b = box.getBoundingClientRect(), a = v.getBoundingClientRect(), old = zoom;
    const [cx, cy] = [x ?? a.left + v.clientWidth / 2, y ?? a.top + v.clientHeight / 2], [px, py] = [(cx - b.left) / old, (cy - b.top) / old];
    zoom = Math.max(0.1, Math.min(MAXZOOM, k));
    look.replaceWith(look = paperStyle(r, zoom));
    const c = box.getBoundingClientRect();
    v.scrollBy(c.left + px * zoom - cx, c.top + py * zoom - cy);
    saveOptions(kind, { ...printOptions(kind), zoom: String(Math.round(zoom * 1000) / 1000) });
    frei.hidden = false;
    frei.textContent = `${Math.round(zoom * 100)} %`;
    zoomBox.value = 'frei';
  };
  let look = paperStyle(r, zoom);
  const step = (d) => { if (baum) return near(zoom * (d > 0 ? 1.5 : 1 / 1.5)); const list = ZOOMS.slice(1).map(([v]) => Number(v)); const next = d > 0 ? list.find((v) => v > zoom + 0.01) : list.findLast((v) => v < zoom - 0.01); return next && set({ zoom: String(next) }); };
  const month = kind === 'cal' && !panel ? [btn('Voriger Monat', () => shiftMonth(-1)), btn('Nächster Monat', () => shiftMonth(1))] : [];
  const listKind = kind === 'list' && !panel ? h('select', { 'aria-label': 'Listenformat', style: 'width:auto', onchange: guard((e) => set({ format: e.target.value })) }, Object.entries(LIST_FORMATS).map(([k, t]) => h('option', { value: k, selected: k === o.format }, t))) : null;
  const which = baum && !panel ? h('select', { 'aria-label': 'Welcher Baum', style: 'width:auto', onchange: guard((e) => set({ tree: e.target.value, zoom: 'fit' })) }, BAUM_ARTEN(db).map(([k, t]) => h('option', { value: k, selected: k === o.tree }, t))) : null;
  const bar = h('div', { className: `row noprint${baum && !panel ? ' fest' : ''}` }, baum && !panel ? null : h('span', {}, `${r.pages.length} ${r.pages.length === 1 ? 'Seite' : 'Seiten'}${r.note ? ` · ${r.note}` : ''}`), which, baum ? legende(r.tree, o) : null, baum && !panel ? h('span', { className: 'leg klein-text' }, HINWEIS) : null, listKind, month, h('span', { style: 'margin-left:auto' }, 'Zoom:'), h('button', { type: 'button', className: 'klein', title: 'Verkleinern', 'aria-label': 'Verkleinern', onclick: guard(() => step(-1)) }, '−'), zoomBox, h('button', { type: 'button', className: 'klein', title: 'Vergrößern', 'aria-label': 'Vergrößern', onclick: guard(() => step(1)) }, '+'));
  const warn = wrong ? h('div', { className: 'warn noprint', role: 'status' }, wrong) : small ? h('div', { className: 'warn noprint', role: 'status' }, 'Für diese Menge ist auf einer Seite nicht genug Platz, die Schrift wird sehr klein.', h('div', { className: 'row' }, btn('Mehrere Seiten', () => set({ mode: 'many' })), baum ? null : btn('Weniger Generationen', () => set({ gens: Math.max(1, Math.min(o.gens, Math.max(...r.tree.boxes.map((b) => b.d || 0), o.gens)) - 1) })))) : null;
  // Am Bildschirm ist die Tafel wie im alten Programm ein Stück, mit gepunkteten Seitengrenzen. Gedruckt werden die Seiten.
  const tiled = r.tree && r.pages.length > 1 && !panel;
  const size = r.tree ? [r.tree.w, r.tree.h].map((x) => (x * r.scale / 72 * 2.54).toFixed(1).replace('.', ',')) : null;
  st.info = baum ? [`Personen: ${r.tree.people}`, `Generationen: ${r.tree.gens}`] : [wrong ? '' : r.title || DOC_NAMES[kind], r.tree ? `Generationen: ${r.tree.gens}` : `Seiten: ${r.pages.length}`, size && `Größe: ${size.join(' x ')} cm`].filter(Boolean);
  st.zoom = (d) => step(d);
  const box = h('div', { className: `pgs${tiled ? ' tafel' : ''}` }, tiled ? wholeTree(db, r, o) : null, pages, count < r.pages.length ? h('div', { className: 'warn' }, `Gezeigt werden ${count} von ${r.pages.length} Seiten.`, btn('Alle Seiten zeigen', () => { st.allPages = true; return show(); })) : null);
  box.addEventListener('click', (e) => { const id = Number(e.target.closest('[data-id]')?.dataset.id); if (id && !baum && kind !== 'family') { st.person = kind === 'anc' || kind === 'desc' || kind === 'odt' || kind === 'kin' ? st.person : id; st.marked = id; mark(box, id); } });
  if (baum) steuern(box, near, () => zoom);
  else box.addEventListener('dblclick', guard(async (e) => { const id = Number(e.target.closest('[data-id]')?.dataset.id); if (id && kind !== 'family') await familyOf({ id }); }));
  const main = h('div', { className: 'pvp' }, bar, warn, box);
  if (!panel) return h('div', { className: 'doc' }, main, look);
  return h('div', { className: 'pv' }, h('div', { className: 'pvo noprint' }, h('h1', {}, `Druckvorschau ${DOC_NAMES[kind]}`), r.title && h('div', {}, r.title),
    h('div', { className: 'row' }, btn('Drucken...', printPages, true), btn('Schließen', () => go(kind === 'book' ? 'album' : kind))),
    OPTS[kind].map((g) => { const G = GROUPS[g], c = G.panel ? G.panel(kind, o, set, db) : G.body(kind, o, set, db); return c && h('fieldset', {}, h('legend', {}, plainTitle(G, kind)), c); })),
  main, look);
}
const MAXZOOM = 40;
const BAUM_ARTEN = (db) => { const p = db.p.get(st.person), n = p ? db.name(p) : ''; return [['alle', 'Alle Personen'], ...(p ? [['desc', `Nachkommen von ${n}`], ['anc', `Vorfahren von ${n}`]] : [])]; };
/** Stammbaum mit der Maus: ziehen verschiebt, Rad mit Strg oder zwei Finger vergrößern, ein Klick auf ein Blatt öffnet die Familienseite. */
function steuern(box, near, zoom) {
  const v = $('#view');
  let from = null, moved = false;
  box.addEventListener('pointerdown', (e) => { if (e.button) return; from = [e.clientX, e.clientY, v.scrollLeft, v.scrollTop]; moved = false; });
  box.addEventListener('pointermove', (e) => {
    if (!from || !(e.buttons & 1)) { from = null; return; }
    const [dx, dy] = [e.clientX - from[0], e.clientY - from[1]];
    if (!moved && Math.hypot(dx, dy) < 5) return;
    if (!moved) { moved = true; box.setPointerCapture(e.pointerId); }
    v.scrollTo(from[2] - dx, from[3] - dy);
  });
  box.addEventListener('pointerup', () => { from = null; });
  box.addEventListener('wheel', (e) => { if (!e.ctrlKey && !e.metaKey) return; e.preventDefault(); near(zoom() * Math.exp(-Math.max(-60, Math.min(60, e.deltaY)) / 120), e.clientX, e.clientY); }, { passive: false });
  // Safari und das Programm auf dem Mac melden zwei Finger als Geste.
  let start = 1;
  box.addEventListener('gesturestart', (e) => { e.preventDefault(); start = zoom(); });
  box.addEventListener('gesturechange', (e) => { e.preventDefault(); near(start * e.scale, e.clientX, e.clientY); });
  box.addEventListener('click', guard(async (e) => { const id = Number(e.target.closest('[data-id]')?.dataset.id); if (id && !moved) await familyOf({ id }); }));
}
const mark = (box, id) => box.querySelectorAll('[data-id]').forEach((e) => e.classList.toggle('mark', Number(e.dataset.id) === id));
function shiftMonth(d) {
  const o = printOptions('cal'), n = new Date();
  if (Number(o.month) === 12) { saveOptions('cal', { ...o, year: (Number(o.year) || n.getFullYear()) + d }); return show(); }
  const t = new Date(Number(o.year) || n.getFullYear(), (Number(o.month) < 0 ? n.getMonth() : Number(o.month)) + d, 1);
  saveOptions('cal', { ...o, year: t.getFullYear(), month: t.getMonth() });
  return show();
}

// ---- Drucken ----
const DOCS = ['anc', 'desc', 'baum', 'odt', 'kin', 'cal', 'fgs', 'list', 'lab'];
const docKind = () => (st.view === 'preview' ? st.preview : st.view === 'album' ? 'book' : DOCS.includes(st.view) || st.view === 'family' ? st.view : null);
async function openPreview(kind = docKind()) {
  await pending;
  if (!kind) { st.paper = [210, 297]; return printPages(); }
  if (st.view === 'preview' && st.preview === kind) return undefined;
  if (st.person === null && ['anc', 'desc', 'odt', 'kin'].includes(kind)) throw 'Bitte zuerst eine Person auswählen.';
  if (kind === 'baum') saveOptions(kind, { ...printOptions(kind), zoom: 'fit' });
  st.preview = kind;
  st.view = 'preview';
  return show();
}
async function printPages() {
  // Der Mac liest das Seitenformat nicht aus der Seite; das Programm stellt es im Druckdialog ein.
  const [w, ht] = st.paper || [210, 297];
  if (docKind() && !st.allPages && document.querySelector('.pgs .warn')) { st.allPages = true; await show(); }
  if (T) await T.core.invoke('paper', { width: w, height: ht });
  await window.print();
}
/** „Drucken“: druckt das Dokument der Ansicht; das Album und Listen ohne Seiten gehen über die Vorschau. */
async function printNow() {
  await pending;
  if (['family', 'album', 'baum'].includes(st.view)) { await openPreview(); if (st.preview === 'baum') return; }
  // Erst zeichnen lassen: der Maßstab der Seite wird im nächsten Bild gesetzt.
  await new Promise((r) => setTimeout(r, 80));
  await printPages();
}
views.preview = () => (st.preview === 'batch' ? batchView() : documentView(st.preview, true));
for (const k of DOCS) views[k] = () => documentView(k, false);

/** Stapeldruck: dasselbe Dokument für viele Personen, in gewählter Reihenfolge. */
async function batchDialog() {
  let kind = docKind();
  if (!['anc', 'desc', 'odt', 'kin', 'fgs', 'family'].includes(kind)) kind = 'fgs';
  if (kind === 'family') kind = 'fgs';
  const o = { kind, who: 'group', numbers: 'person', first: 1, sort: 'az', ...readJson('stapel', {}), kind };
  const n = h('span', {}), info = () => { n.textContent = `${group().length} Personen ausgewählt`; };
  const kindBox = select('Dokument', ['fgs', 'anc', 'desc', 'odt', 'kin'].map((k) => [k, DOC_NAMES[k]]), o.kind, (v) => { o.kind = v; });
  info();
  const body = h('div', { style: 'display:grid;gap:12px' }, kindBox,
    fs('Personen', radios('who', [['all', 'Alle Personen'], ['group', 'Ausgewählte Personen:']], o.who, (v) => { o.who = v; }), h('div', { className: 'row' }, btn('Anzugebende Personen...', async () => { await peopleDialog(); await batchDialog(); }), n)),
    fs('Seitennumerierung', radios('num', [['keine', 'Seiten nicht numerieren'], ['gesamt', 'Seiten nacheinander numerieren für gesamte Druckausgabe (z.B. 1, 2, 3, 4)'], ['person', 'Seiten getrennt numerieren für jede Person (z.B. 1, 2, 1, 2)']], o.numbers, (v) => { o.numbers = v; }), line('Anfangsseite:', o.first, (v) => { o.first = whole(v, 1, 9999, 'Anfangsseite'); })),
    select('Reihenfolge', SORTS, o.sort, (v) => { o.sort = v; }));
  dialog('Stapeldrucken', body, [btn('OK', async () => {
    store.set('stapel', JSON.stringify(o));
    if (o.who === 'group' && !group().length) throw 'Es sind keine Personen ausgewählt.';
    $('#dlg').close();
    st.batch = o; st.preview = 'batch'; st.view = 'preview';
    await show();
  }, true), btn('Abbrechen', () => $('#dlg').close())]);
}
async function batchView() {
  const b = st.batch, db = await data(), o = printOptions(b.kind);
  let ids = db.sort(b.who === 'all' ? [...db.p.keys()] : group(), b.sort);
  const docs = [], seen = new Set();
  for (const id of ids) {
    const couple = db.couples(id)[0]?.id ?? null;
    // Eheleute teilen sich ein Familienblatt.
    if (b.kind === 'fgs' && couple) { if (seen.has(couple)) continue; seen.add(couple); }
    docs.push(report(b.kind, db, { ...context(), person: id, couple }, o, textWidth));
  }
  const all = stack(docs, b.numbers, Number(b.first)), LIMIT = 300, count = st.allPages ? all.length : Math.min(all.length, LIMIT);
  for (const d of docs) await loadPics(db, d);
  const r = docs[0] || { ...sheet(o, ''), pages: [] };
  st.paper = [r.pw, r.ph];
  const zoom = fitZoom(r, 60);
  return h('div', { className: 'doc' }, h('div', { className: 'pvp' }, h('div', { className: 'row noprint' }, h('span', {}, `Stapeldruck: ${docs.length} × ${DOC_NAMES[b.kind]}, ${all.length} Seiten`), btn('Drucken...', printPages, true), btn('Einstellungen...', batchDialog), btn('Schließen', () => go(b.kind))),
    h('div', { className: 'pgs' }, all.slice(0, count).map((x) => sheetOf(db, x.doc, { ...o, pageNo: b.numbers !== 'keine', firstNo: 2 }, x.index, x.no, drawBody(db, x.doc, o, x.index))), count < all.length ? h('div', { className: 'warn' }, `Gezeigt werden ${count} von ${all.length} Seiten.`, btn('Alle Seiten zeigen', () => { st.allPages = true; return show(); })) : null)), paperStyle(r, zoom));
}

// ---- Bausteine der Einstellungen ----
let serial = 0;
const fs = (title, ...x) => h('fieldset', {}, h('legend', {}, title), x);
const check = (text, on, f) => h('label', { className: 'chk' }, h('input', { type: 'checkbox', checked: on, onchange: guard((e) => f(e.target.checked)) }), text);
const radios = (name, list, cur, f) => { const id = `${name}${++serial}`; return h('div', { className: 'radios' }, list.map(([v, t, img]) => h('label', { className: `chk${img ? ' bild' : ''}` }, h('input', { type: 'radio', name: id, checked: String(v) === String(cur), onchange: guard(() => f(v)) }), img ? h('img', { src: `bild/${img}.png`, alt: '', className: 'px' }) : null, h('span', {}, t)))); };
const select = (label, list, cur, f) => h('label', { className: 'opt' }, label, h('select', { onchange: guard((e) => f(e.target.value)) }, list.map(([v, t]) => h('option', { value: v, selected: String(v) === String(cur) }, t))));
const line = (label, value, f, area) => h('label', { className: `opt${area ? ' breit' : ''}` }, label, h(area ? 'textarea' : 'input', { value: value ?? '', onchange: guard((e) => f(area ? e.target.value : e.target.value.trim())) }));
/** Prüft eine Eingabe als ganze Zahl oder Kommazahl in Grenzen. */
function whole(v, min, max, what) { const n = Number(String(v).replace(',', '.')); if (!Number.isInteger(n) || n < min || n > max) throw `${what}: bitte eine ganze Zahl von ${min} bis ${max} eingeben.`; return n; }
function real(v, min, max, what) { const n = Number(String(v).replace(',', '.')); if (!Number.isFinite(n) || v === '' || n < min || n > max) throw `${what}: bitte eine Zahl von ${String(min).replace('.', ',')} bis ${String(max).replace('.', ',')} eingeben.`; return n; }
const komma = (n) => String(n).replace('.', ',');
const colorList = (none) => [...(none ? [['Keine', 'Keine']] : []), ...Object.keys(COLORS).map((c) => [c, c])];
const SORTS = [['az', 'Nachname (A bis Z)'], ['za', 'Nachname (Z bis A)'], ['old', 'Geburtsdatum (ältestes zuerst)'], ['young', 'Geburtsdatum (jüngstes zuerst)'], ['keine', 'Personen nicht sortieren']];
const plainTitle = (G, kind) => (typeof G.title === 'function' ? G.title(kind) : G.title);

// ---- Einstellungen: jede Gruppe ist Dialog im Menü und Abschnitt der Druckvorschau ----
const GROUPS = {
  items: {
    title: (k) => ({ anc: 'In jedem Kästchen anzugebende Objekte', desc: 'In jedem Kästchen anzugebende Objekte', odt: 'In jedem Eintrag anzugebende Objekte', kin: 'Anzugebende Objekte', fgs: 'Im Familienblatt anzugebende Objekte', list: 'In Liste anzugebende Objekte', lab: 'Auf jedem Etikett/jeder Karte anzugebende Objekte' }[k]),
    body: itemsBody,
    panel: (kind, o, set, db) => { const all = new Map(db.items().map((i) => [i.k, i.t])); return [h('div', {}, o.items.filter((k) => all.has(k)).map((k) => all.get(k)).join(', ') || 'keine'), btn('Ändern...', () => openGroup('items', kind))]; },
    when: (kind, o) => kind !== 'list' || o.format === 'custom',
  },
  calItems: {
    title: 'Im Kalender anzugebende Objekte',
    body: (kind, o, set) => [
      line('Jahr:', o.year || new Date().getFullYear(), (v) => set({ year: whole(v, 1583, 9999, 'Jahr') })),
      select('Monat:', [[-1, 'Aktueller Monat'], ...MONTHS.map((m, i) => [i, m]), [12, 'Alle Monate']], o.month, (v) => set({ month: Number(v) })),
      check('Geburtstage', o.born, (v) => set({ born: v })), check('Hochzeitstage', o.wed, (v) => set({ wed: v })), check('Alter bzw. Anzahl der Jahre angeben', o.ages, (v) => set({ ages: v })), check('Nur Personen angeben, die noch am Leben sind', o.livingOnly, (v) => set({ livingOnly: v })), nameBody(o, set)],
  },
  people: {
    title: (k) => ({ list: 'In Liste anzugebende Personen', lab: 'Auf Etiketten/Karten anzugebende Personen', kin: 'In Verwandtschaftsliste anzugebende Personen' }[k] || 'Anzugebende Personen'),
    body: (kind, o, set) => [radios('who', [['all', 'Alle Personen'], ['group', `Ausgewählte Personen: ${group().length}`], ...(kind === 'cal' ? [['none', 'Keine Personen']] : [])], o.who, (v) => set({ who: v })), btn('Anzugebende Personen...', async () => { if (await peopleDialog()) { saveOptions(kind, { ...printOptions(kind), who: 'group' }); await show(); } })],
  },
  line: {
    title: 'Angeben',
    body: (kind, o, set, db) => { const p = db.p.get(st.person), q = db.p.get(o.direct); return [radios('dir', [['', `Alle Nachkommen von ${db.name(p)}`], ['1', `Direkte Nachkommen nur von ${db.name(p)} bis ${q ? db.name(q) : '...'}`]], q ? '1' : '', async (v) => (v && !q ? pickDirect(kind) : set({ direct: v ? o.direct : null }))), btn('Sekundäre Person ändern...', () => pickDirect(kind)), check('Geschwister der direkten Nachkommen angeben', o.siblings, (v) => set({ siblings: v }))]; },
  },
  title: {
    title: 'Titel und Fußnote',
    body: (kind, o, set, db) => {
      let auto = '';
      try { auto = autoTitle(kind, db, context(), o); } catch { /* ohne Person kein Titel */ }
      return [radios('tm', [['auto', `Automatischer Titel${auto ? `: ${auto}` : ''}`], ['own', 'Selbstdefinierter Titel:']], o.titleMode, (v) => set({ titleMode: v })), line('Titel:', o.title, (v) => set({ title: v, titleMode: v ? 'own' : 'auto' }), true), check('Titel auf jeder Seite', o.titleAll, (v) => set({ titleAll: v })), line('Fußnote:', o.foot, (v) => set({ foot: v }), true), check('Fußnote umranden', o.footBox, (v) => set({ footBox: v })), check('Seitenzahl angeben', o.pageNo, (v) => set({ pageNo: v })), line('Anfangsseite:', o.firstNo, (v) => set({ firstNo: whole(v, 1, 9999, 'Anfangsseite') })),
        kind === 'fgs' ? h('fieldset', {}, h('legend', {}, 'Informationen zum Ersteller'), [['creator', 'Name:'], ['creator2', 'Adresse:'], ['creator3', ''], ['creator4', ''], ['phone', 'Telefon:'], ['date', 'Datum:']].map(([k, t]) => line(t, o[k], (v) => set({ [k]: v })))) : null];
    },
  },
  baum: {
    title: 'Welcher Stammbaum',
    body: (kind, o, set, db) => [radios('tree', BAUM_ARTEN(db), o.tree, (v) => set({ tree: v })), check('Ehepartner mit auf das Blatt schreiben', o.mates, (v) => set({ mates: v })), check('Funde aus den Kirchenbüchern kennzeichnen', o.marks, (v) => set({ marks: v }))],
  },
  gens: {
    title: 'Anzahl der anzuzeigenden Generationen',
    body: (kind, o, set) => (kind === 'kin' ? [check('Größe der Verwandtschaftsliste begrenzen auf:', o.limit, (v) => set({ limit: v })), ['up', 'down', 'cousins'].map((k, i) => line(['Generationen von Vorfahren:', 'Generationen von Nachkommen:', 'Grad der Vettern/Kusinen:'][i], o[k], (v) => set({ [k]: whole(v, 0, 99, 'Anzahl') })))] : line('Anzahl der Generationen:', o.gens, (v) => set({ gens: whole(v, 1, kind === 'odt' ? 250 : 99, 'Anzahl der Generationen') }))),
  },
  options: {
    title: 'Optionen',
    body: (kind, o, set) => {
      const c = (k, t) => check(t, o[k], (v) => set({ [k]: v }));
      return {
        anc: () => [c('headings', 'Spalten als „Eltern“, „Großeltern“ etc. beschriften'), c('repeat', 'Doppelt vorkommende Ahnen bei jedem Auftreten angeben'), c('siblings', 'Geschwister des Probanden angeben'), c('empty', 'Leere Zweige angeben')],
        desc: () => [c('headings', 'Generationen als „Kinder“, „Enkel“ usw. beschriften'), c('repeat', 'Doppelt vorkommende Nachkommen bei jedem Auftreten angeben')],
        odt: () => [c('spouses', 'Ehepartner ausdrucken'), c('repeat', 'Doppelt vorkommende Nachkommen bei jedem Auftreten angeben')],
        kin: () => [radios('grade', [['both', 'Kanonischen und zivilen Grad angeben'], ['none', 'Nur die Bezeichnung angeben']], o.grade, (v) => set({ grade: v })), c('nearest', 'Nur engste Verwandtschaft angeben'), c('natural', 'Nur natürliche Eltern berücksichtigen'), c('lines', 'Linien zwischen den Zeilen')],
        list: () => [c('lines', 'Linien zwischen den Zeilen'), o.format === 'errors' ? [c('caps', 'Fehler bei Namensgroßschreibung angeben'), c('empty', 'Leergelassene Geburts- und Heiratsfelder angeben')] : null],
        lab: () => [radios('per', [['family', 'Ein Etikett/eine Karte pro Familie'], ['person', 'Ein Etikett/eine Karte pro Person']], o.per, (v) => set({ per: v })), o.per === 'family' ? select('Name des Haushalts:', HOUSE_FORMATS.map((t, i) => [i, t]), o.house, (v) => set({ house: Number(v) })) : null, c('emptyLines', 'Leere Zeilen drucken, wenn Felder leer'), c('onlyWith', 'Personen ohne Adresse weglassen'), line('Freie Plätze auf dem ersten Bogen:', o.skip, (v) => set({ skip: whole(v, 0, 200, 'Freie Plätze') }))],
        fgs: () => [c('emptyNames', 'Namen leerer Felder angeben'), c('blankKids', 'Leere Reihen für weitere Kinder'), radios('sp', [['', 'Nur bevorzugten Ehepartner angeben'], ['1', 'Alle Ehepartner angeben']], o.allSpouses ? '1' : '', (v) => set({ allSpouses: !!v })), c('blank', 'Leeres Formular zum Ausfüllen')],
        book: () => [c('titleLine', 'Bildtitel angeben'), c('kindLine', 'Kategorie und Typ angeben'), c('dateLine', 'Herkunftsdatum angeben'), c('textLine', 'Beschreibung angeben')],
      }[kind]?.();
    },
  },
  format: {
    title: (k) => ({ list: 'Listenformat', fgs: 'Familienblattformat', book: 'Sammelalbumformat', lab: 'Format' }[k] || 'Tafelformat'),
    body: (kind, o, set) => {
      const pages = () => [radios('mode', [['one', 'Auf eine Seite'], ['many', 'Mehrere Seiten zum Zusammenkleben']], o.mode, (v) => set({ mode: v })), o.mode === 'many' ? [select('Größe:', [50, 75, 100, 125, 150, 200].map((v) => [v, `${v} %`]), o.size, (v) => set({ size: Number(v) })), check('Überlappende Seiten (1 cm)', o.overlap, (v) => set({ overlap: v }))] : null];
      const tail = () => [check('Tafel zentriert', o.center, (v) => set({ center: v })), check('Alle Kästchen gleich groß', o.same, (v) => set({ same: v }))];
      return {
        anc: () => [fs('Typ', pages()), fs('Verbindungen', radios('link', [['abgetrennt', 'Abgetrennt', 't-abgetrennt'], ['überlappend', 'Überlappend', 't-ueberlappend'], ['angrenzend', 'Angrenzend', 't-angrenzend']], o.link, (v) => set({ link: v }))), fs('Layout', radios('lay', [['perfekt', 'Perfekt', 't-perfekt'], ['enger', 'Enger', 't-enger'], ['gedrängt', 'Gedrängt', 't-gedraengt']], o.layout, (v) => set({ layout: v }))), tail()],
        baum: () => [pages(), check('Baum zentriert', o.center, (v) => set({ center: v }))],
        desc: () => [fs('Typ', pages(), radios('nw', [['', 'Normale Breite'], ['1', 'Reduzierte Breite']], o.narrow ? '1' : '', (v) => set({ narrow: !!v }))), fs('Layout', radios('lay', [['automatisch', 'Automatisch', 't-automatisch'], ['horizontal', 'Horizontal', 't-horizontal'], ['einspaltig', 'Einspaltig', 't-einspaltig']], o.layout, (v) => set({ layout: v }))), tail()],
        odt: () => [line('Einrückung mit folgendem Zeichen:', o.indent, (v) => set({ indent: v.slice(0, 1) })), line('Einrückung jeder Generation durch (in cm):', komma(o.indentCm), (v) => set({ indentCm: real(v, 0, 10, 'Einrückung') })), check('Generationsnummern vor jedem Namen eines Nachkommen', o.numbers, (v) => set({ numbers: v })), line('Anfangs-Generationsnummer:', o.firstGen, (v) => set({ firstGen: whole(v, 0, 999, 'Generationsnummer') })), line('Maximale Höhe (in Reihen) für jede Person (0 = beliebig):', o.maxLines, (v) => set({ maxLines: whole(v, 0, 99, 'Höhe') })), line('Anzahl von leeren Zeilen zwischen Personen:', o.blankLines, (v) => set({ blankLines: whole(v, 0, 9, 'Leere Zeilen') }))],
        list: () => radios('format', Object.entries(LIST_FORMATS), o.format, (v) => set({ format: v })),
        lab: () => [select('Bogen:', Object.entries(LABELS).map(([k, v]) => [k, v[0]]), o.sheet, (v) => set({ sheet: v })), o.sheet === 'own' ? ['Spalten', 'Reihen', 'Breite (mm)', 'Höhe (mm)', 'Abstand waagrecht (mm)', 'Abstand senkrecht (mm)'].map((t, i) => line(`${t}:`, komma(o.own[i]), (v) => set({ own: o.own.map((x, k) => (k === i ? (i < 2 ? whole(v, 1, 40, t) : real(v, i < 4 ? 6 : 0, 297, t)) : x)) }))) : null],
        book: () => [radios('al', [['3x2', '3 × 2', 'a-3x2'], ['2x2', '2 × 2', 'a-2x2'], ['2u1', '2 über 1', 'a-2u1'], ['2x3', '2 × 3', 'a-2x3'], ['3x3', '3 × 3', 'a-3x3'], ['own', 'Selbstdefiniert']], o.layout, (v) => set({ layout: v })), o.layout === 'own' ? ['nebeneinander:', 'untereinander:'].map((t, i) => line(t, o.own[i], (v) => set({ own: o.own.map((x, k) => (k === i ? whole(v, 1, 9, 'Anzahl') : x)) }))) : null],
      }[kind]?.();
    },
  },
  width: {
    title: (k) => (k === 'list' ? 'Maximale Breite für jede Spalte' : k === 'lab' || k === 'fgs' ? 'Maximale Breite für jedes Bild/Objekt' : 'Maximale Breite für jedes Kästchen und Bild/Objekt'),
    body: (kind, o, set) => [kind === 'list' ? line('Breite jeder Spalte in cm (0 = nach Inhalt):', komma(o.colWidth), (v) => set({ colWidth: real(v, 0, 20, 'Breite') })) : null, kind === 'anc' || kind === 'desc' ? line('Maximale Kästchenbreite (in cm):', komma(o.boxWidth), (v) => set({ boxWidth: real(v, 2, 15, 'Kästchenbreite') })) : null, kind !== 'list' ? line('Maximale Bild-/Objektbreite (in cm):', komma(o.picWidth), (v) => set({ picWidth: real(v, 0.5, 12, 'Bildbreite') })) : null],
  },
  style: {
    title: (k) => (['anc', 'desc', 'cal', 'book', 'lab'].includes(k) ? 'Kästchen-/Linien-/Umrandungsstil' : 'Umrandungsstil'),
    body: (kind, o, set) => {
      const tree = kind === 'anc' || kind === 'desc', boxes = tree || kind === 'book' || kind === 'lab', color = (k, t, none = true) => select(t, colorList(none), o[k], (v) => set({ [k]: v }));
      return [boxes ? fs('Kästchenstil', radios('box', [['kein', 'Kein'], ['rechteck', ''], ['karte', ''], ['doppelt', ''], ['ecken', ''], ['schatten', '']].map(([v, t]) => [v, t, `k-${v}`]), o.box, (v) => set({ box: v })), color('fill', 'Füllfarbe:'), color('shadow', 'Schattenfarbe:', false)) : null,
        tree || kind === 'cal' ? fs('Linienstil', radios('ln', [['dünn', '', 'l-duenn'], ['mittel', '', 'l-mittel'], ['dick', '', 'l-dick']], o.line, (v) => set({ line: v })), color('lineColor', 'Linienfarbe:', false), kind === 'cal' ? color('fill', 'Füllfarbe:') : null) : null,
        kind !== 'lab' ? fs('Umrandungsstil', radios('rd', ['kein', 'einfach', 'ecken', 'doppelt', 'zierecken', 'zier'].map((v) => [v, '', `u-${v}`]), o.border, (v) => set({ border: v })), color('borderColor', 'Umrandungsfarbe:', false), color('back', 'Hintergrundfarbe:')) : null];
    },
  },
  fonts: {
    title: 'Textschrift/-größe/-stil',
    body: (kind, o, set) => {
      const keys = { anc: ['title', 'foot', 'page', 'head', 'name', 'text'], desc: ['title', 'foot', 'page', 'head', 'name', 'text'], baum: ['title', 'foot', 'page', 'name', 'text'], odt: ['title', 'foot', 'page', 'name', 'text'], lab: ['name', 'text'], book: ['title', 'foot', 'page', 'text'], fgs: ['title', 'foot', 'page', 'name', 'text'] }[kind] || ['title', 'foot', 'page', 'head', 'text'];
      st.fontKey = keys.includes(st.fontKey) ? st.fontKey : keys[0];
      const k = st.fontKey, f = font(o, k), put = (c) => set({ fonts: { ...o.fonts, [k]: { ...o.fonts?.[k], ...c } } });
      const tree = kind === 'anc' || kind === 'desc', align = tree ? ['title', 'name', 'text'].includes(k) : k === 'title';
      return [select('Objekt:', keys.map((x) => [x, FONTS[x].t]), k, (v) => { st.fontKey = v; return set({}); }), select('Schrift:', ['Arial', 'Times New Roman', 'Courier New'].map((x) => [x, x]), f.f, (v) => put({ f: v })), line('Größe:', komma(f.s), (v) => put({ s: real(v, 4, 72, 'Schriftgröße') })), select('Stil:', [['00', 'Normal'], ['10', 'Fett'], ['01', 'Kursiv'], ['11', 'Fett Kursiv']], `${f.b ? 1 : 0}${f.i ? 1 : 0}`, (v) => put({ b: Number(v[0]), i: Number(v[1]) })), select('Farbe:', colorList(false), f.c || 'Schwarz', (v) => put({ c: v })),
        align ? select('Ausrichtung:', [['left', 'Links'], ['center', 'Zentriert'], ['right', 'Rechts']], f.a || (k === 'title' ? 'center' : 'left'), (v) => put({ a: v })) : null, btn('Standardschriften', () => set({ fonts: DEFAULTS[kind]?.fonts || {} }))];
    },
  },
  sort: {
    title: (k) => ({ list: 'Liste sortieren', lab: 'Etiketten/Karten sortieren', book: 'Sammelalbum sortieren' }[k] || 'Sortieren'),
    body: (kind, o, set) => radios('sort', kind === 'book' ? [['title', 'Bildtitel (A bis Z)'], ['title-za', 'Bildtitel (Z bis A)'], ['category', 'Kategorie (A bis Z)'], ['category-za', 'Kategorie (Z bis A)'], ['date', 'Herkunftsdatum (ältestes zuerst)'], ['date-za', 'Herkunftsdatum (jüngstes zuerst)'], ['eigene', 'Eigene Reihenfolge']] : kind === 'kin' ? [...SORTS.slice(0, 4), ['grad', 'Verwandtschaftsgrad (nächste zuerst)']] : SORTS, o.sort, (v) => set({ sort: v })),
  },
  page: {
    title: 'Seite einrichten',
    body: (kind, o, set) => (kind === 'lab' ? null : [select('Papier:', Object.keys(PAPER).map((k) => [k, k]), o.paper, (v) => set({ paper: v })), radios('dir', [['', 'Hochformat'], ['1', 'Querformat']], o.landscape ? '1' : '', (v) => set({ landscape: !!v })), line('Ränder (in cm):', komma(o.margin), (v) => set({ margin: real(v, 0.4, 5, 'Ränder') }))]),
    when: (kind) => kind !== 'lab',
  },
};
const OPTS = {
  anc: ['items', 'gens', 'options', 'format', 'width', 'title', 'style', 'fonts', 'page'], desc: ['items', 'line', 'gens', 'options', 'format', 'width', 'title', 'style', 'fonts', 'page'],
  baum: ['baum', 'format', 'title', 'style', 'fonts', 'page'],
  odt: ['items', 'line', 'gens', 'options', 'format', 'title', 'style', 'fonts', 'page'], kin: ['items', 'people', 'gens', 'options', 'sort', 'title', 'style', 'fonts', 'page'],
  cal: ['calItems', 'people', 'title', 'style', 'fonts', 'page'], fgs: ['items', 'options', 'width', 'title', 'style', 'fonts', 'page'], list: ['format', 'items', 'people', 'options', 'width', 'sort', 'title', 'style', 'fonts', 'page'],
  lab: ['format', 'items', 'people', 'options', 'width', 'sort', 'style', 'fonts'], book: ['format', 'options', 'sort', 'title', 'style', 'fonts', 'page'], family: ['title', 'page'],
};
async function pickDirect(kind) {
  const db = await data(), below = new Set(db.line(st.person, false));
  if (!below.size) throw 'Für diese Person sind keine Nachkommen eingetragen.';
  const p = await pickPerson('Sekundäre Person', 'OK', (r) => below.has(r.id));
  if (p) saveOptions(kind, { ...printOptions(kind), direct: p.id });
  await show();
}
/** Öffnet eine Gruppe als Dialog. Erst „OK“ übernimmt; Eingaben dazwischen zeigt der Dialog sofort. */
async function openGroup(key, kind = docKind()) {
  if (!kind || !OPTS[kind].includes(key)) throw 'Diese Einstellung gibt es in dieser Ansicht nicht.';
  const db = await data(), G = GROUPS[key];
  let o = printOptions(kind);
  const box = h('div', { className: 'gruppe' });
  const draw = () => { const el = G.body(kind, o, (c) => { o = { ...o, ...c }; draw(); }, db); box.replaceChildren(...[el].flat(9).filter(Boolean)); };
  draw();
  dialog(plainTitle(G, kind), box, [btn('OK', async () => { document.activeElement?.blur(); saveOptions(kind, o); $('#dlg').close(); if (docKind() === kind) await show(); else await go(kind); }, true), btn('Standard', () => { const d = DEFAULTS[kind] || COMMON, before = { ...o }; o = { ...d }; if (key !== 'items') o.items = before.items; draw(); }), btn('Abbrechen', () => $('#dlg').close())]);
}

function nameBody(o, set) {
  const n = o.nameOpt || {}, put = (c) => set({ nameOpt: { ...n, ...c } });
  return fs('Optionen: Name', select('Format:', NAME_FORMATS.map((t, i) => [i, t]), n.format || 0, (v) => put({ format: Number(v) })), check('Anrede angeben', n.title, (v) => put({ title: v })), check('Bei Frauen Ehenamen verwenden', n.married, (v) => put({ married: v })), check('Referenznummer und Namen angeben', n.ref, (v) => put({ ref: v })), check('„Genannt“ verwenden (falls verfügbar)', n.nick, (v) => put({ nick: v })), check('Nachname nur Großbuchstaben', n.upper, (v) => put({ upper: v })));
}
const picks = (list, size) => h('select', { multiple: true, size, className: 'liste' }, list.map(([v, t]) => h('option', { value: v }, t)));
const chosen = (el) => [...el.selectedOptions].map((x) => x.value);
/** „Anzugebende Objekte“: links Vorrat, rechts Auswahl in Reihenfolge, darunter Optionen des markierten Objekts. */
function itemsBody(kind, o, set, db) {
  const all = new Map(db.items().map((i) => [i.k, i])), named = ['anc', 'desc', 'odt', 'kin', 'fgs'].includes(kind);
  // In Tafeln steht der Name immer; er lässt sich einstellen, aber nicht abwählen.
  const items = (named ? ['name', ...o.items.filter((k) => k !== 'name')] : o.items).filter((k) => all.has(k));
  const left = picks([...all.values()].filter((i) => !items.includes(i.k) && !(i.k === 'picture' && ['kin', 'list', 'odt'].includes(kind))).map((i) => [i.k, i.t]), 13), right = picks(items.map((k) => [k, all.get(k).t]), 13);
  left.ariaLabel = 'Verfügbare Objekte'; right.ariaLabel = 'Anzugebende Objekte';
  if (items.includes(st.itemKey)) right.value = st.itemKey; else st.itemKey = items[0];
  const cur = all.get(st.itemKey);
  const add = () => { const c = chosen(left); if (c.length) { st.itemKey = c[0]; set({ items: [...items, ...c] }); } };
  const drop = () => { const c = chosen(right).filter((k) => !(named && k === 'name')); set({ items: items.filter((k) => !c.includes(k)) }); };
  const move = (d) => { const i = items.indexOf(st.itemKey), j = i + d; if (i < 0 || j < (named ? 1 : 0) || j >= items.length || (named && i === 0)) return; const n = [...items]; [n[i], n[j]] = [n[j], n[i]]; set({ items: n }); };
  left.addEventListener('dblclick', add); right.addEventListener('dblclick', drop);
  right.addEventListener('change', () => { const c = chosen(right); if (c.length === 1) { st.itemKey = c[0]; set({}); } });
  const tree = kind === 'anc' || kind === 'desc';
  const opt = !cur ? null : cur.k === 'name' ? nameBody(o, set) : cur.k === 'picture' ? fs('Optionen: Bild/Objekt', radios('pw', [['for_tree1', 'Bevorzugtes Bild/Objekt 1'], ['for_tree2', 'Bevorzugtes Bild/Objekt 2'], ['for_tree3', 'Bevorzugtes Bild/Objekt 3'], ['category', 'Nach Kategorie und Typ:']], o.picWhich || 'for_tree1', (v) => set({ picWhich: v })), o.picWhich === 'category' ? [select('Kategorie:', [['', 'alle'], ...distinct(db.t.media, 'category')], o.picCategory || '', (v) => set({ picCategory: v })), select('Typ:', [['', 'alle'], ...distinct(db.t.media, 'kind')], o.picKind || '', (v) => set({ picKind: v }))] : null, tree ? select('Bild-/Objektplazierung:', [['left', 'links'], ['center', 'oben in der Mitte'], ['right', 'rechts']], o.picPlace, (v) => set({ picPlace: v })) : null)
    : cur.d ? fs(`Optionen: ${cur.t}`, radios('sh', [['both', 'Datum und Bemerkung/Ort'], ['date', 'Nur Datum'], ['place', 'Nur Bemerkung/Ort']], o.show?.[cur.k] || 'both', (v) => set({ show: { ...o.show, [cur.k]: v } }))) : null;
  return [h('div', { className: 'zwei' }, h('div', {}, 'Verfügbare Objekte:', left), h('div', { className: 'mitte' }, btn('>', add), btn('<', drop), btn('<<', () => set({ items: named ? ['name'] : [] }))), h('div', {}, 'Anzugebende Objekte:', right), h('div', { className: 'mitte' }, btn('Vor', () => move(-1)), btn('Zurück', () => move(1)))), opt,
    fs('Felder', select('Feldnamen:', [...(['anc', 'desc', 'odt'].includes(kind) ? [['zeichen', 'Zeichen (*, †, ⚭)']] : []), ['voll', 'Vollständig'], ['kurz', 'Abgekürzt'], ['ohne', 'Keine']], o.labels, (v) => set({ labels: v })), kind === 'list' ? null : check('Namen leerer Felder angeben', o.emptyNames, (v) => set({ emptyNames: v })), check('Quelleninformationen angeben', o.sources, (v) => set({ sources: v })))];
}
const distinct = (rows, k) => [...new Set(rows.map((r) => r[k]).filter(Boolean))].sort().map((v) => [v, v]);

/** „Anzugebende Personen“: eine Auswahl, gemeinsam für Listen, Etiketten, Kalender und Stapeldruck. */
async function peopleDialog() {
  const db = await data();
  let picked = group().filter((i) => db.p.has(i)), sort = store.get('gruppe_sort') || 'az', field = 'name', result = false;
  const text = (p) => [db.name(p, { format: 2 }), db.date(p.birth_date)].filter(Boolean).join('   *');
  const order = db.sort([...db.p.keys()], 'az');
  const left = picks([], 15), right = picks([], 15), n = h('span'), q = h('input', { 'aria-label': 'Suchbegriff' }), jump = h('input', { 'aria-label': 'Name' });
  const fill = (el, ids) => el.replaceChildren(...ids.map((i) => h('option', { value: i }, text(db.p.get(i)))));
  const draw = () => { const s = new Set(picked); picked = db.sort(picked, sort); fill(left, order.filter((i) => !s.has(i))); fill(right, picked); n.textContent = `Angegebene Anzahl: ${picked.length}`; };
  const add = (ids) => { const s = new Set(picked); ids.forEach((i) => s.add(i)); picked = [...s]; draw(); }, drop = (ids) => { const s = new Set(ids); picked = picked.filter((i) => !s.has(i)); draw(); };
  const nums = (el) => chosen(el).map(Number), one = () => { const i = [...nums(left), ...nums(right)][0]; if (!i) throw 'Bitte zuerst eine Person in einer der Listen anklicken.'; return i; };
  jump.addEventListener('input', () => { const w = fold(jump.value).split(/[\s,]+/).filter(Boolean); const hit = [...left.options].find((x) => fold(x.textContent).startsWith(fold(jump.value))) || [...left.options].find((x) => w.every((y) => fold(x.textContent).includes(y))); left.selectedIndex = -1; if (hit && w.length) { hit.selected = true; hit.scrollIntoView({ block: 'center' }); } });
  jump.addEventListener('keydown', (e) => { if (e.key === 'Enter') { e.preventDefault(); add(nums(left)); jump.select(); } });
  left.addEventListener('dblclick', () => add(nums(left))); right.addEventListener('dblclick', () => drop(nums(right)));
  draw();
  const body = [h('label', { className: 'opt' }, 'Name:', jump), h('div', { className: 'zwei' }, h('div', {}, 'Verfügbare Personen:', left), h('div', { className: 'mitte' }, btn('>', () => add(nums(left))), btn('>>', () => add(order)), btn('<', () => drop(nums(right))), btn('<<', () => drop([...picked]))), h('div', {}, 'Sie haben folgende Personen angegeben:', right)),
    fs('Suchen', h('div', { className: 'suchzeile' }, h('select', { 'aria-label': 'Suchfeld', onchange: (e) => { field = e.target.value; } }, db.fields().map((f) => h('option', { value: f.k }, f.t))), q, btn('Suchen >', () => add(db.find(field, q.value))), btn('< Suchen', () => drop(db.find(field, q.value, picked))))),
    h('div', { className: 'row' }, btn('Vorfahren >', () => add([one(), ...db.line(one(), true)])), btn('Nachkommen >', () => add([one(), ...db.line(one(), false)])), btn('Vorfahren und Nachkommen der aktuellen Person >', () => { if (st.person) add([st.person, ...db.line(st.person, true), ...db.line(st.person, false)]); })),
    select('Sortierung:', SORTS, sort, (v) => { sort = v; draw(); }), n];
  return new Promise((done) => dialog('Anzugebende Personen', h('div', { className: 'gruppe' }, body), [btn('OK', () => { store.set(groupKey(), JSON.stringify(picked)); store.set('gruppe_sort', sort); result = true; $('#dlg').close(); }, true), btn('Abbrechen', () => $('#dlg').close())], () => done(result)));
}
