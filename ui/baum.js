'use strict';
// Der gezeichnete Stammbaum: Stamm, Äste, Zweige und an jedem Zweig ein Blatt mit dem Namen.
// Reine Berechnung wie druck.js: `width(text, stil)` misst in Punkt. Winkel in Bogenmaß, 0 zeigt nach oben, positiv nach rechts.
/* global yearOf, font, lead */

const BAUM = { half: 1.95, gap: 48, pad: 5, room: 5, twig: 4 };

/**
 * Wer an welchem Zweig hängt. Liefert Wurzelknoten `{ id, mates: [id], kids: [Knoten] }`.
 * `alle`: Jede Person mit bekannten Eltern sitzt bei ihren Eltern. Kinder wachsen am Zweig des Vaters weiter; hat nur
 * die Mutter bekannte Eltern, an ihrem. Wer ohne Eltern eingeheiratet hat, steht mit auf dem Blatt des Ehepartners.
 */
function stammbaum(db, was, person) {
  const seen = new Set(), up = (id) => db.parents(id, true).couple;
  if (was === 'anc') {
    const node = (id, path) => ({ id, mates: [], kids: path.has(id) ? [] : (({ father, mother }) => [father, mother])(db.parents(id)).filter(Boolean).map((p) => node(p, new Set(path).add(id))) });
    return [node(person, new Set())];
  }
  const all = was === 'alle', done = new Set();
  const carrier = (c) => { const l = [c.partner1, c.partner2].filter((i) => db.p.has(i)); return l.find((i) => up(i)) ?? l[0]; };
  const node = (id) => {
    seen.add(id);
    const n = { id, mates: [], kids: [] };
    for (const c of db.couples(id)) {
      const mate = db.partner(c, id), mine = all ? carrier(c) === id : !done.has(c.id);
      if (mate && !n.mates.includes(mate)) n.mates.push(mate);
      if (!mine) continue;
      done.add(c.id);
      if (mate) seen.add(mate);
      for (const k of db.children(c)) if (!seen.has(k) && (!all || up(k) === c)) n.kids.push(node(k));
    }
    return n;
  };
  if (!all) return [node(person)];
  const roots = [];
  for (const c of db.c.values()) { const i = carrier(c); if (i && !seen.has(i) && !up(i)) roots.push(node(i)); }
  for (const i of db.p.keys()) if (!seen.has(i)) roots.push(node(i));
  return roots;
}

/** Der ganze Baum als Zeichnung: `boxes` (Blätter), `wood` (Äste), Maße in Punkt. */
function baumTafel(db, ctx, o, width) {
  const roots = stammbaum(db, o.tree, ctx.person), name = font(o, 'name'), text = font(o, 'text'), one = o.tree !== 'alle';
  const all = [], walk = (n, parent) => { n.parent = parent; all.push(n); n.kids.forEach((k) => walk(k, n)); n.size = 1 + n.kids.reduce((s, k) => s + k.size, 0); n.deep = 1 + Math.max(0, ...n.kids.map((k) => k.deep)); };
  roots.forEach((r) => walk(r, null));

  // ---- Blätter beschriften ----
  const sign = (id) => ({ neu: '★ ', da: '✓ ', wahr: '✓ ', ab: '? ' }[o.marks ? db.fund(id) : ''] || '');
  const years = (p) => { const [a, b] = [yearOf(p.birth_date), yearOf(p.death_date)]; return a || b ? `${a ? `* ${a}` : ''}${a && b ? '  ' : ''}${b ? `† ${b}` : ''}` : ''; };
  for (const n of all) {
    const p = db.p.get(n.id);
    n.neu = o.marks && db.fund(n.id) === 'neu';
    n.lines = [{ id: n.id, s: sign(n.id) + db.name(p), st: name }];
    if (years(p)) n.lines.push({ id: n.id, s: years(p), st: text });
    if (o.mates) for (const m of n.mates) {
      const mate = `⚭ ${sign(m)}${db.name(db.p.get(m))}`, y = years(db.p.get(m));
      if (y && width(`${mate}  ${y}`, text) > 105) n.lines.push({ id: m, s: mate, st: text }, { id: m, s: y, st: text });
      else n.lines.push({ id: m, s: `${mate}${y ? `  ${y}` : ''}`, st: text });
    }
    n.w = Math.max(...n.lines.map((l) => width(l.s, l.st))) + 2 * BAUM.pad + 8;
    n.h = n.lines.reduce((s, l) => s + lead(l.st), 0) + 4;
  }

  // ---- Äste ----
  const long = Math.max(...all.map((n) => n.w)), step = long + BAUM.gap, total = roots.reduce((s, n) => s + n.size, 0);
  const T = 3.2 * Math.sqrt(total), thick = (n) => 1.2 + T * (n / total) ** 0.62;
  // Kleine Zweige teilen sich zu mehreren einen Ast ohne Namen; sonst ginge für jeden ein eigener bis zum Stamm.
  const limbs = [], small = { 1: [], 2: [] };
  for (const n of [...roots].sort((a, b) => b.size - a.size || a.id - b.id)) (one || n.size > 24 ? limbs : small[n.size > 5 ? 1 : 2]).push(n);
  for (const [l, by] of [[small[1], 3], [small[2], 7]]) {
    // Neue und alte Zweige getrennt, damit ein blauer Ast nur Neues trägt.
    for (const neu of [false, true]) { const x = l.filter((n) => n.neu === neu); for (let i = 0; i < x.length; i += by) { const kids = x.slice(i, i + by); limbs.push({ kids, neu, size: kids.reduce((s, k) => s + k.size, 0), deep: Math.max(...kids.map((k) => k.deep)), id: 0 }); } }
  }
  limbs.sort((a, b) => b.size - a.size);

  // ---- Winkel: Äste so dicht nebeneinander und so weit innen, wie ihre Umrisse es erlauben ----
  const place = (r0, from) => {
    const r = (d) => r0 + d * step, busy = [];
    // Umriss: je Ring [links, rechts] bezogen auf den Winkel des Knotens.
    const shape = (n, d) => {
      let out = new Map();
      n.kids.forEach((k) => {
        const s = shape(k, n.id ? d + 1 : d);
        let at = 0;
        if (out.size) { at = -Infinity; for (const [e, [a]] of s) if (out.has(e)) at = Math.max(at, out.get(e)[1] - a); }
        k.off = at;
        for (const [e, [a, b]] of s) { const x = out.get(e); out.set(e, x ? [Math.min(x[0], a + at), Math.max(x[1], b + at)] : [a + at, b + at]); }
      });
      if (n.kids.length) {
        const mid = (n.kids[0].off + n.kids.at(-1).off) / 2;
        n.kids.forEach((k) => { k.off -= mid; });
        out = new Map([...out].map(([e, [a, b]]) => [e, [a - mid, b - mid]]));
      }
      if (n.id) { const own = (n.h + BAUM.room) / Math.max(r(d), 1) / 2; out.set(d, [-own, own]); }
      return out;
    };
    let deep = 0;
    const put = [];
    for (const n of limbs) {
      for (let d = n.size > 24 ? Math.max(0, from - n.deep) : 0; ; d++) {
        const s = [...shape(n, d)], half = BAUM.twig + thick(n.size) / 2;
        // Unter jedem Ast bleibt der Weg zum Stamm frei.
        for (let e = 0; e < d; e++) s.push([e, [-half / r(e), half / r(e)]]);
        const lo = one ? -Infinity : -BAUM.half - Math.min(...s.map(([, [a]]) => a)), hi = one ? Infinity : BAUM.half - Math.max(...s.map(([, [, b]]) => b));
        const slide = (dir) => {
          let at = Math.min(hi, Math.max(lo, 0));
          for (let moved = true; moved;) {
            moved = false;
            for (const [e, [a, b]] of s) for (const [x, y] of busy[e] || []) if (at + a < y - 1e-9 && at + b > x + 1e-9) { at = dir > 0 ? y - a : x - b; moved = true; }
            if (at > hi + 1e-9 || at < lo - 1e-9) return NaN;
          }
          return at;
        };
        if (lo > hi) { if (d > from + 3) return null; continue; }
        // Von der Mitte nach beiden Seiten: So wird die Krone rund.
        const [x, y] = [slide(1), slide(-1)], at = Number.isNaN(x) ? y : Number.isNaN(y) || Math.abs(x) <= Math.abs(y) ? x : y;
        if (Number.isNaN(at)) { if (d > from + 3) return null; continue; }
        for (const [e, [a, b]] of s) { (busy[e] ||= []).push([at + a, at + b]); deep = Math.max(deep, e); }
        const turn = (k, a, e) => { put.push([k, a, e]); k.kids.forEach((c) => turn(c, a + c.off, k.id ? e + 1 : e)); };
        turn(n, at, d);
        break;
      }
    }
    return { r, deep, put, reach: r(deep + 1) };
  };
  let best = null;
  if (one) best = place(40, 0);
  // Große Äste brauchen außen Platz, die kleinen füllen das Innere. Gesucht ist die kleinste Krone, in die alles passt.
  else {
    // Hohe Äste beginnen weiter innen, damit alle etwa gleich weit hinausreichen.
    for (let k = 1; !best && k < 1e3; k *= 4) for (const q of [240, 360, 500, 650, 800].map((x) => x * k)) for (let top = 1, more = 3; top < 40 && more; top++) {
      if (best && q + top * step > best.reach) break;
      const x = place(q, top);
      if (x) { more -= 1; if (!best || x.reach < best.reach) best = Object.assign(x, { q, top }); }
    }
  }
  const { r } = best;
  for (const [n, a, d] of best.put) Object.assign(n, { a, d });
  if (one) { const a = all.map((n) => n.a), m = (Math.min(...a) + Math.max(...a)) / 2, f = Math.max(1, Math.min(1.7, 1.45 / Math.max(0.01, ...a.map((x) => Math.abs(x - m))))); all.forEach((n) => { n.a = (n.a - m) * f; }); }

  // ---- Holz ----
  const at = (a, q) => [Math.sin(a) * q, -Math.cos(a) * q], wood = [];
  const branch = (a0, q0, a1, q1, n, neu) => {
    const m = (q0 + q1) / 2, [p0, p1, p2, p3] = [at(a0, q0), at(a0, m), at(a1, m), at(a1, q1)];
    const pts = Array.from({ length: 9 }, (_, i) => { const t = i / 8, u = 1 - t; return [0, 1].map((k) => u * u * u * p0[k] + 3 * u * u * t * p1[k] + 3 * u * t * t * p2[k] + t * t * t * p3[k]); });
    wood.push({ d: `M${p0.map(fix).join(' ')}C${[p1, p2, p3].map((p) => p.map(fix).join(' ')).join(' ')}`, pts, w: thick(n), neu });
  };
  const mid = (n) => r(n.d) + long / 2;
  for (const n of all) if (n.kids.length) {
    const from = mid(n) + n.w / 2;
    branch(n.a, mid(n) - n.w / 2, n.a, from, n.size, n.neu);
    n.kids.forEach((k) => branch(n.a, from, k.a, mid(k) - k.w / 2, k.size, k.neu));
  }
  // Jeder Ast kommt gerade von innen; im Inneren der Krone gabelt sich das Holz vom Stamm her.
  const inner = one ? 0 : r(0) * 0.9;
  for (const n of limbs) {
    const q = n.id ? mid(n) - n.w / 2 : r(n.d) - BAUM.gap * 0.7;
    if (q > inner) branch(n.a, inner, n.a, q, n.size, n.neu);
    if (!n.id) n.kids.forEach((k) => branch(n.a, Math.max(q, inner), k.a, mid(k) - k.w / 2, k.size, k.neu));
  }
  const fork = (l, a, q) => {
    const n = l.reduce((s, x) => s + x.size, 0);
    if (l.length === 1) return branch(a, q, l[0].a, inner, n, l[0].neu);
    let i = 1, sum = l[0].size;
    while (i < l.length - 1 && sum + l[i].size / 2 < n / 2) sum += l[i++].size;
    for (const g of [l.slice(0, i), l.slice(i)]) {
      if (g.length === 1) { fork(g, a, q); continue; }
      const s = g.reduce((t, x) => t + x.size, 0), b = g.reduce((t, x) => t + x.a * x.size, 0) / s, to = q + (inner - q) * 0.36;
      branch(a, q, b, to, s, g.every((x) => x.neu));
      fork(g, b, to);
    }
    return undefined;
  };
  if (!one) fork([...limbs].sort((a, b) => a.a - b.a), 0, 0);

  // ---- Blätter und Maße ----
  const boxes = all.map((n) => {
    const q = mid(n), [x, y] = at(n.a, q), s = Math.abs(Math.sin(n.a)), c = Math.abs(Math.cos(n.a));
    const w = n.w * s + n.h * c, h = n.w * c + n.h * s;
    // Die Schrift läuft am Zweig entlang und steht nie auf dem Kopf.
    return { id: n.id, x: x - w / 2, y: y - h / 2, w, h, cx: x, cy: y, lw: n.w, lh: n.h, turn: n.a * 180 / Math.PI + (n.a < 0 ? 90 : -90), left: n.a < 0, lines: n.lines, neu: n.neu, d: n.d };
  });
  const trunk = thick(total) * (one ? 1.1 : 1.7), reach = Math.max(...boxes.map((b) => Math.hypot(b.cx, b.cy)));
  const laub = one ? 160 : Math.max(560, reach * 0.22), edge = laub / 2 - 40;
  const drop = Math.max(...boxes.map((b) => b.y + b.h), 0), foot = Math.max(drop + 30, reach * 0.36, 150);
  const x0 = Math.min(...boxes.map((b) => b.x), -trunk * 3) - edge, x1 = Math.max(...boxes.map((b) => b.x + b.w), trunk * 3) + edge, y0 = Math.min(...boxes.map((b) => b.y)) - edge, y1 = Math.max(foot + 40, drop + edge);
  for (const b of boxes) { b.x -= x0; b.y -= y0; b.cx -= x0; b.cy -= y0; }
  const links = wood.map((k) => k.pts.map(([x, y]) => [x - x0, y - y0]));
  links.push([[-x0, -y0], [-x0, foot - y0]]);
  return { art: 'baum', boxes, wood, links, cols: [], ox: -x0, oy: -y0, foot, trunk, w: x1 - x0, h: y1 - y0, gens: Math.max(...roots.map((n) => n.deep)), laub, people: new Set(all.flatMap((n) => [n.id, ...(o.mates ? n.mates : [])])).size, neu: [...new Set(all.flatMap((n) => [n.id, ...n.mates]))].filter((i) => db.fund(i) === 'neu').length };
}
const fix = (x) => Math.round(x * 10) / 10;

if (typeof module !== 'undefined') module.exports = { stammbaum, baumTafel };
