'use strict';
// Rechnen auf dem Bestand: Namen, Daten, Verwandtschaft, Fehlersuche, Dubletten, Suche.
// Liest nur, was `tables` liefert. Geändert wird ausschließlich über die Befehle des Kerns.
const MONTHS = ['Januar', 'Februar', 'März', 'April', 'Mai', 'Juni', 'Juli', 'August', 'September', 'Oktober', 'November', 'Dezember'];
const DATE_STYLES = { lang: '12. März 1921', kurz: '12. Mär 1921', punkt: '12.03.1921' };
const FIELD_NAMES = { husband: 'Ehemann', wife: 'Ehefrau', marriage: 'Heirat', married: 'Verheiratet', other: 'Fakt zur Heirat', circa: 'ca.', place: 'in' };
const SALUTATIONS = { m_married: 'Herr', m_single: 'Herr', m_child: '', w_married: 'Frau', w_single: 'Frau', w_child: '', age: '18' };

/** Dateien früherer Fassungen enthalten Zeiträume und „Nicht bekannt“ noch als Rohwert; siehe `date::modern` im Kern. */
function modern(iso) {
  if (!/^\?[0-9a-f]{8}$/.test(iso || '')) return iso;
  const v = parseInt(iso.slice(1), 16), a = v >>> 20, b = (v >>> 4) & 0xfff;
  if (v === 0x3c02) return '?';
  // „vor“, „ca.“ und „nach“ aus Dateien früherer Fassungen, siehe LegacyDate::decode.
  const y = v >>> 16, m = (v >>> 9) & 15, d = (v >>> 3) & 31, sign = '<~ >'[v & 7];
  if (sign && !(v & 0xe100) && y > 0 && y <= 2200 && m <= 12 && (m || !d)) {
    const two = (n) => String(n).padStart(2, '0');
    return sign.trim() + String(y).padStart(4, '0') + (m ? `-${two(m)}` : '') + (m && d ? `-${two(d)}` : '');
  }
  return (v & 0xf000f) === 4 && a > 0 && a < b && b <= 2200 ? [a, b].map((y) => String(y).padStart(4, '0')).join('/') : iso;
}
/** `1921-03-12`, `~1900`, `1700/1799`, `?` als Text im eingestellten Stil. */
function dateText(raw, s = {}) {
  const iso = modern(raw);
  if (!iso) return '';
  if (iso[0] === '?') return iso.length > 1 ? 'unklar' : 'Nicht bekannt';
  if (iso.includes('/')) return iso.replace('/', '-');
  const word = { '~': `${s.circa || 'ca.'} `, '<': 'vor ', '>': 'nach ' }[iso[0]] || '';
  const [y, m, d] = (word ? iso.slice(1) : iso).split('-').map(Number);
  // Alte englische Zählung: das Jahr begann am 25. März, deshalb 1731/32.
  const twin = s.double_year && y > 1000 && y <= Number(s.double_year) && (m === 1 || m === 2 || (m === 3 && d && d < 25));
  const year = twin ? `${y - 1}/${String(y % 100).padStart(2, '0')}` : y || '';
  if (!m) return word + year;
  // Monat vor Tag gibt es nur mit Monatsnamen: 3/12/1921 läse jeder anders.
  const us = s.date_order === 'MTJ', style = us && s.date_style !== 'kurz' ? 'lang' : s.date_style || 'lang';
  const month = style === 'lang' ? MONTHS[m - 1] : MONTHS[m - 1].slice(0, 3);
  if (style === 'punkt' && d && y) return `${word}${String(d).padStart(2, '0')}.${String(m).padStart(2, '0')}.${year}`;
  if (!d) return `${word}${month} ${year}`.trim();
  return us && y ? `${word}${month} ${d}, ${year}` : `${word}${d}. ${month} ${year}`.trim();
}

/** Tageszahl, für Abstände. Jahre sind immer mindestens dreistellig. */
const dayNo = (y, m, d) => Date.UTC(y, m - 1, d) / 864e5;
/** Frühester und spätester möglicher Tag oder null. */
function range(raw) {
  const iso = modern(raw);
  if (!iso || iso[0] === '?') return null;
  if (iso.includes('/')) { const [a, b] = iso.split('/').map(Number); return [dayNo(a, 1, 1), dayNo(b + 1, 1, 1) - 1]; }
  const c = '~<>'.includes(iso[0]) ? iso[0] : '';
  const [y, m, d] = (c ? iso.slice(1) : iso).split('-').map(Number);
  if (!y) return null;
  const last = m ? dayNo(m === 12 ? y + 1 : y, m === 12 ? 1 : m + 1, 1) - 1 : dayNo(y + 1, 1, 1) - 1;
  const lo = dayNo(y, m || 1, d || 1), hi = d ? lo : last;
  if (c === '<') return [-Infinity, hi];
  if (c === '>') return [lo, Infinity];
  return c === '~' ? [lo - 731, hi + 731] : [lo, hi];
}
const YEAR = 365.2425;
const yearOf = (iso) => Number(/\d{4}/.exec(modern(iso) || '')?.[0]) || 0;
/** Alter wie im alten Programm: volle Jahre; fehlende Tage und Monate zählen ab Jahresanfang, dann mit „(ca.)“. Leer ohne Zieldatum, „?“ wenn sich nichts rechnen lässt. */
function age(from, to) {
  if (!to) return '';
  const teile = (x) => { const iso = modern(x) || '', t = /^[~<>]?(\d{4})(?:-(\d\d))?(?:-(\d\d))?/.exec(iso); return t && Number(t[1]) ? { n: [t[1], t[2] || 1, t[3] || 1].map(Number), ca: !t[3] || iso.length !== 10 } : null; };
  const [a, b] = [teile(from), teile(to)];
  if (!a || !b) return '?';
  const voll = ([y, m, d], [Y, M, D]) => Y - y - (M < m || (M === m && D < d) ? 1 : 0);
  const n = voll(a.n, b.n), jahre = n < 0 ? -voll(b.n, a.n) : n;
  return `${jahre}${a.ca || b.ca ? ' (ca.)' : ''}`;
}
/** Frühestes Datum, oder leer, sobald eines fehlt: Dann ist offen, welches das erste war. */
const erstes = (l) => (l.every(Boolean) ? [...l].sort((a, b) => dateKey(a) - dateKey(b))[0] || '' : '');
/** Sortierschlüssel: ohne Datum zuletzt. */
const dateKey = (iso) => { const r = range(iso); return r ? (Number.isFinite(r[0]) ? r[0] : r[1] - 0.5) : Infinity; };
const fold = (s) => String(s || '').toLowerCase().replace(/ß/g, 'ss').normalize('NFD').replace(/[\u0300-\u036f]/g, '');
const today = () => { const n = new Date(); return `${n.getFullYear()}-${String(n.getMonth() + 1).padStart(2, '0')}-${String(n.getDate()).padStart(2, '0')}`; };

const NAME_FORMATS = ['Vorname 2. Vorname Nachname', 'Vorname 2. VN Nachname', 'Nachname, Vorname 2. Vorname', 'Vorname Nachname', 'VN 2. VN Nachname', 'VN Nachname', 'Nachname'];
const HOUSE_FORMATS = ['Johann und Erika Becker', 'J. und E. Becker', 'Johann Becker und Erika Muster', 'J. Becker und E. Muster', 'Johann und Erika', 'Becker, Johann und Erika', 'Familie Becker', 'Herr und Frau Becker'];

class Bestand {
  constructor(t, labels = [], settings = {}) {
    this.t = t;
    this.settings = settings;
    this.labels = labels;
    this.today = today();
    this.words = { ...FIELD_NAMES, ...Object.fromEntries(Object.entries(settings).filter(([k, v]) => k in FIELD_NAMES && v)) };
    this.p = new Map(t.person.map((x) => [x.id, x]));
    this.c = new Map(t.couple.map((x) => [x.id, x]));
    const group = (rows, key) => { const m = new Map(); for (const r of rows) if (r[key]) m.set(r[key], [...(m.get(r[key]) || []), r]); return m; };
    const order = [...t.child].sort((a, b) => a.position - b.position || a.id - b.id);
    this.kids = group(order, 'couple_id');
    this.up = group([...t.child].sort((a, b) => b.preferred - a.preferred || a.id - b.id), 'person_id');
    this.own = new Map();
    for (const c of t.couple) for (const p of new Set([c.partner1, c.partner2])) if (p) this.own.set(p, [...(this.own.get(p) || []), c]);
    for (const [p, list] of this.own) list.sort((a, b) => (b.id === this.p.get(p)?.preferred_couple) - (a.id === this.p.get(p)?.preferred_couple) || dateKey(a.start_date) - dateKey(b.start_date) || a.id - b.id);
    for (const k of ['event', 'note', 'media', 'source']) {
      this[k] = group(t[k], 'person_id');
      this[`${k}C`] = group(t[k], 'couple_id');
    }
    // Funde aus den Kirchenbüchern: Die Notiz beginnt mit „Kirchenbuch: …“. Wird sie gelöscht oder geändert, ist auch die Kennzeichnung weg.
    this.funde = new Map();
    for (const n of t.note) { const m = n.person_id && /^Kirchenbuch: (neu|passt wahrscheinlich|passt|weicht ab)\s*(\n|$)/.exec(n.text); if (m) this.funde.set(n.person_id, { neu: 'neu', passt: 'da', 'passt wahrscheinlich': 'wahr', 'weicht ab': 'ab' }[m[1]]); }
    this.ignored = new Set(t.ignored.map((x) => `${x.person_id}:${x.code}`));
  }
  date(iso) { return dateText(iso, this.settings); }
  /** Paare einer Person, das bevorzugte zuerst. */
  couples(id) { return this.own.get(id) || []; }
  /** Geschlecht nach dem Vornamen, sofern er im Bestand mehrfach und nur bei einem Geschlecht vorkommt. */
  sexOf(name) {
    const erster = (n) => fold(n).split(/[\s-]+/)[0], wort = erster(name);
    const l = wort ? this.t.person.filter((p) => p.sex && erster(p.given) === wort) : [];
    return l.length > 1 && l.every((p) => p.sex === l[0].sex) ? l[0].sex : '';
  }
  /** Text der Fußzeile zu einer Person auf der Familienseite, wie im alten Programm: Eltern bei Partnern, Ehepartner bei Kindern. */
  footer(id, child) {
    const name = (i) => (this.p.has(i) ? this.name(this.p.get(i)) : ''), cs = this.couples(id), { father, mother } = this.parents(id);
    const mates = cs.map((c) => this.partner(c, id)).filter(Boolean), kids = new Set(cs.flatMap((c) => this.children(c))).size;
    return [child ? `Ehepartner: ${name(mates[0])}` : `Eltern: ${[mother, father].map(name).filter(Boolean).join(' und ')}`, kids ? `Kinder: ${kids}` : '', mates.length ? `Ehepartner: ${mates.length}` : ''];
  }
  partner(c, id) { return c.partner1 === id ? c.partner2 : c.partner1; }
  children(c, by) {
    const hide = !by ? null : c.partner1 === by ? 'hide_father' : 'hide_mother';
    return (this.kids.get(c.id) || []).filter((k) => !hide || !k[hide]).map((k) => k.person_id);
  }
  /** Bevorzugte Eltern als `{father, mother, couple, link}`; `all` ohne Rücksicht auf ausgeblendete Beziehungen. */
  parents(id, all) {
    const l = this.up.get(id)?.[0], c = l && this.c.get(l.couple_id);
    return c ? { father: all || !l.hide_father ? c.partner1 : null, mother: all || !l.hide_mother ? c.partner2 : null, couple: c, link: l } : { father: null, mother: null };
  }
  /** Stand des Kirchenbuch-Abgleichs: `neu`, `da`, `wahr`, `ab` oder leer. */
  fund(id) { return this.funde.get(id) || ''; }
  siblings(id) { const { couple } = this.parents(id); return couple ? this.children(couple).filter((k) => k !== id) : []; }
  ended(c) { return ['Scheidung', 'Annullierung', 'Trennung'].includes(c.end_status); }
  /** Gilt als lebend: kein Todesdatum, keine Todesursache und nicht vor mehr als 110 Jahren geboren. */
  living(p) { return !p.death_date && !p.death_place && !p.cause_of_death && !(yearOf(p.birth_date) && yearOf(this.today) - yearOf(p.birth_date) > 110); }
  src(id, field, couple) { return ((couple ? this.sourceC : this.source).get(id) || []).find((s) => s.field === field)?.text || ''; }

  /** Name nach Format `f` (Nummer in NAME_FORMATS). */
  name(p, o = {}) {
    if (!p) return 'unbekannt';
    let family = p.family;
    if (o.married && p.sex === 'W') {
      const c = this.couples(p.id).find((x) => !this.ended(x)), h = c && this.p.get(this.partner(c, p.id));
      if (h?.family && c.start_status !== 'Freunde') family = h.family;
    }
    if (o.upper) family = family.toUpperCase();
    const g = p.given.split(' ').filter(Boolean), first = g[0] || '', rest = g.slice(1);
    const ini = (s) => (s ? `${s[0]}.` : '');
    const given = [p.given, [first, ...rest.map(ini)].join(' '), p.given, first, g.map(ini).join(' '), ini(first), ''][o.format || 0];
    const call = o.nick && p.alias ? ` (${p.alias})` : '';
    const title = o.title ? `${this.salutation(p)} ` : '';
    const text = o.format === 2 ? [family, `${title}${given}`.trim()].filter(Boolean).join(', ') : o.format === 6 ? `${title}${family}` : `${title}${[given, family].filter(Boolean).join(' ')}`;
    const ref = o.ref && p.reference_no ? `${p.reference_no} ` : '';
    return `${ref}${text.trim()}${p.suffix ? ` ${p.suffix}` : ''}${call}`.trim() || 'ohne Namen';
  }
  /** Titel der Person selbst, sonst die eingestellte Anrede. */
  salutation(p) {
    if (p.title) return p.title;
    const s = { ...SALUTATIONS, ...Object.fromEntries(Object.entries(this.settings).filter(([k]) => k.startsWith('sal_')).map(([k, v]) => [k.slice(4), v])) };
    const y = ((n) => (Number.isNaN(n) ? 99 : n))(parseInt(age(p.birth_date, this.today), 10));
    const kind = this.living(p) && y < Number(s.age) ? 'child' : this.couples(p.id).length ? 'married' : 'single';
    return p.sex ? s[`${p.sex.toLowerCase()}_${kind}`] : '';
  }
  sortName(p) { return `${fold(p.family)} ${fold(p.given)}`; }

  sort(ids, how) {
    const by = { az: (a, b) => this.sortName(a).localeCompare(this.sortName(b), 'de'), old: (a, b) => dateKey(a.birth_date) - dateKey(b.birth_date) || by.az(a, b) };
    by.za = (a, b) => by.az(b, a);
    // Personen ohne Datum stehen in beiden Richtungen am Ende.
    by.young = (a, b) => { const [x, y] = [dateKey(a.birth_date), dateKey(b.birth_date)]; return (x === Infinity) - (y === Infinity) || (x === y ? by.az(a, b) : y - x); };
    const list = ids.map((i) => this.p.get(i)).filter(Boolean);
    return (by[how] ? list.sort((a, b) => by[how](a, b) || a.id - b.id) : list).map((p) => p.id);
  }

  address(p) { return [p.street1, p.street2, [p.postcode, p.city].filter(Boolean).join(' '), p.region, p.country].filter(Boolean); }
  /** Eigene Anschrift, sonst wie im alten Programm die des Ehepartners (Ehe ohne Endstatus), der Mutter, des Vaters. `from` nennt, von wem. */
  home(p) {
    const own = this.address(p);
    if (own.length) return { lines: own };
    const [c] = this.couples(p.id);
    const { father, mother } = this.parents(p.id);
    for (const id of [c && !c.end_status && this.partner(c, p.id), mother, father]) {
      const q = this.p.get(id), a = q ? this.address(q) : [];
      if (a.length) return { lines: a, from: q };
    }
    return { lines: [] };
  }

  /** Verfügbare Objekte für Tafeln, Listen, Familienblatt und Etiketten. `d`: hat Datum und Ort. */
  items() {
    const w = this.words;
    return [
      { k: 'name', t: 'Name' }, { k: 'picture', t: 'Bild/Objekt' }, { k: 'years', t: 'Geburts- und Sterbejahr', bare: 1 },
      { k: 'birth', t: 'Geburt', s: 'geb.', z: '*', d: 1 }, { k: 'death', t: 'Tod', s: 'gest.', z: '†', d: 1 },
      { k: 'marriage', t: w.marriage, s: 'verh.', z: '⚭', d: 1 }, { k: 'marriage_end', t: `Ende der ${w.marriage === 'Heirat' ? 'Ehe' : w.marriage}`, s: 'Ende', z: '⚮', d: 1 }, { k: 'marriage_other', t: w.other, d: 1 },
      { k: 'marriage_status', t: 'Anfangsstatus der Beziehung', s: 'Anfangsstatus' }, { k: 'marriage_end_status', t: 'Endstatus der Beziehung', s: 'Endstatus' }, { k: 'marriage_ref', t: `Referenznummer für ${w.marriage}`, s: 'Ref.nr. Heirat' },
      { k: 'spouses', t: 'Ehepartner' }, { k: 'parents', t: 'Eltern' }, { k: 'father', t: 'Vater' }, { k: 'mother', t: 'Mutter' }, { k: 'parent_relation', t: 'Beziehung zu Eltern', s: 'Bez. zu Eltern' },
      { k: 'children', t: 'Kinder' }, { k: 'child_count', t: 'Anzahl der Kinder' }, { k: 'siblings', t: 'Geschwister' },
      ...this.labels.map((l, i) => ({ k: `event${i + 1}`, t: l, d: 1 })),
      { k: 'sex', t: 'Geschlecht' }, { k: 'title', t: 'Titel' }, { k: 'alias', t: 'Genannt' }, { k: 'occupation', t: 'Beruf' }, { k: 'reference_no', t: 'Referenznummer', s: 'Ref.nr.' },
      { k: 'address', t: 'Adresse', s: 'Adr.' }, { k: 'phone', t: 'Telefon', s: 'Tel.' },
      { k: 'street1', t: '1. Straßenangabe' }, { k: 'street2', t: '2. Straßenangabe' }, { k: 'postcode', t: 'Postleitzahl', s: 'PLZ' }, { k: 'city', t: 'Ort' }, { k: 'region', t: 'Bundesland/Kanton/Provinz', s: 'BL' }, { k: 'country', t: 'Land' },
      { k: 'cause_of_death', t: 'Todesursache' }, { k: 'medical', t: 'Medizinische Informationen', s: 'Mediz. Info' }, { k: 'height_cm', t: 'Größe', s: 'Gr.' }, { k: 'weight_g', t: 'Gewicht', s: 'Gew.' },
      { k: 'age', t: 'Alter' }, { k: 'age_death', t: 'Alter beim Tod', s: 'Alter b. Tod' }, { k: 'age_marriage', t: `Alter bei ${w.marriage}`, s: `Alter b. ${w.marriage}` }, { k: 'age_first', t: 'Alter bei Geburt des 1. Kindes', s: 'Alter b. 1. Geb.' }, { k: 'age_last', t: 'Alter bei Geburt des letzten Kindes', s: 'Alter b. letzter Geb.' },
      { k: 'notes', t: 'Notizen' }, { k: 'marriage_notes', t: `Notizen zur ${w.marriage}` },
    ];
  }
  measure(k, v) {
    const m = maß(k, v);
    if (!m) return v;
    if (this.settings.units === 'englisch') {
      if (k === 'height_cm') { const zoll = Math.round(m.n / 2.54); return `${Math.floor(zoll / 12)}' ${zoll % 12}"`; }
      return `${dezimal(Math.round((m.n / 453.592) * 10) / 10)} lb`;
    }
    return k === 'height_cm' ? `${dezimal(m.n)} cm` : `${dezimal(m.n / 1000)} kg`;
  }
  /** Inhalt eines Objekts: Liste aus `{date, place, text, src}`. */
  get(p, k) {
    const text = (t, src) => (t ? [{ text: t, src }] : []);
    const name = (id) => this.p.has(id) && this.name(this.p.get(id));
    const cs = this.couples(p.id), births = () => cs.flatMap((c) => this.children(c)).map((i) => this.p.get(i)?.birth_date).filter((d) => range(d)).sort((a, b) => dateKey(a) - dateKey(b));
    const both = (r, f, src) => (r[`${f}_date`] || r[`${f}_place`] ? [{ date: r[`${f}_date`], place: r[`${f}_place`], src }] : []);
    const up = this.parents(p.id);
    if (k.startsWith('event')) { const n = Number(k.slice(5)); return (this.event.get(p.id) || []).filter((e) => e.slot === n).map((e) => ({ date: e.date, place: e.text, src: this.src(p.id, k) })); }
    switch (k) {
      case 'name': return text(this.name(p), this.src(p.id, 'name'));
      case 'birth': case 'death': return both(p, k, this.src(p.id, k));
      case 'years': {
        // „1931 - 2012“, ungenaue Angaben mit ihrem Zusatz.
        const [b, d] = [p.birth_date, p.death_date].map((x) => { const y = modern(x) || ''; return y[0] === '?' || y.startsWith('0000') ? '' : this.date(y.includes('/') ? y : y.replace(/^([~<>]?\d{4}).*$/, '$1')); });
        return text((b || d) && `${b} -${d ? ` ${d}` : ''}`.trim());
      }
      case 'marriage': return cs.flatMap((c) => both(c, 'start', this.src(c.id, 'start', true)));
      case 'marriage_end': return cs.flatMap((c) => (c.end_date || c.end_place || c.end_status ? [{ date: c.end_date, place: c.end_place, text: c.end_status, src: this.src(c.id, 'end', true) }] : []));
      case 'marriage_other': return cs.flatMap((c) => both(c, 'other', this.src(c.id, 'other', true)));
      case 'marriage_status': return cs.flatMap((c) => text(c.start_status));
      case 'marriage_end_status': return cs.flatMap((c) => text(c.end_status));
      case 'marriage_ref': return cs.flatMap((c) => text(c.reference_no));
      case 'street1': case 'street2': case 'postcode': case 'city': case 'region': case 'country': { const q = this.home(p).from || p; return text(q[k], this.src(q.id, 'address')); }
      case 'phone': return text(p[k], this.src(p.id, 'address'));
      case 'cause_of_death': return text(p[k], this.src(p.id, 'cause'));
      case 'spouses': return cs.flatMap((c) => text(name(this.partner(c, p.id))));
      case 'parents': return text([up.father, up.mother].map(name).filter(Boolean).join(' und '));
      case 'father': case 'mother': return text(name(up[k]));
      case 'parent_relation': return text(up.link && [up.link.father_relation, up.link.mother_relation].filter(Boolean).join(' / '));
      case 'children': return text(cs.flatMap((c) => this.children(c)).map(name).filter(Boolean).join(', '));
      case 'child_count': return text(String(cs.reduce((n, c) => n + this.children(c).length, 0) || ''));
      case 'siblings': return text(this.siblings(p.id).map(name).filter(Boolean).join(', '));
      case 'sex': return text({ M: 'männlich', W: 'weiblich' }[p.sex]);
      case 'address': { const { lines, from } = this.home(p); return text(lines.join(', '), this.src((from || p).id, 'address')); }
      case 'height_cm': case 'weight_g': return text(this.measure(k, p[k]));
      case 'age': return text(this.living(p) && p.birth_date && age(p.birth_date, this.today));
      case 'age_death': return text(age(p.birth_date, p.death_date));
      case 'age_marriage': return text(age(p.birth_date, erstes(cs.map((c) => c.start_date))));
      case 'age_first': return text(age(p.birth_date, erstes(cs.flatMap((c) => this.children(c)).map((i) => this.p.get(i)?.birth_date))));
      case 'age_last': return text(age(p.birth_date, births().at(-1)));
      case 'notes': return (this.note.get(p.id) || []).map((n) => ({ text: n.text }));
      case 'marriage_notes': return cs.flatMap((c) => (this.noteC.get(c.id) || []).map((n) => ({ text: n.text })));
      case 'picture': return [];
      default: return text(p[k], this.src(p.id, k));
    }
  }
  /** Eine Angabe als Text. `show`: both, date oder place. */
  entry(e, show = 'both', sources = false) {
    const d = show !== 'place' && this.date(e.date), o = show !== 'date' && e.place;
    const t = [e.text, d, o && (d ? `${this.words.place} ${o}` : o)].filter(Boolean).join(' ');
    return t + (sources && e.src ? ` [Quelle: ${e.src.replace(/\s+/g, ' ')}]` : '');
  }
  /** Zeilen der gewählten Objekte. `o.labels`: zeichen, voll, kurz oder ohne. */
  lines(p, o) {
    const all = new Map(this.items().map((i) => [i.k, i]));
    return o.items.filter((k) => !['name', 'picture'].includes(k) && all.has(k)).flatMap((k) => {
      const i = all.get(k);
      const label = o.labels === 'ohne' || i.bare ? '' : o.labels === 'zeichen' ? (i.z ? `${i.z} ` : i.d ? `${i.t}: ` : '') : o.labels === 'kurz' ? `${i.s || i.t}: ` : `${i.t}: `;
      const found = this.get(p, k).map((e) => this.entry(e, o.show?.[k], o.sources)).filter(Boolean);
      return found.length ? found.map((t) => label + t) : o.emptyNames ? [`${label || `${i.t}: `}`.trim()] : [];
    });
  }

  // ---- Verwandtschaft ----

  /** Alle Verwandten von `id` mit Abstand `a` nach oben und `b` nach unten zum nächsten gemeinsamen Vorfahren. */
  kinship(id, o = {}) {
    const max = (v) => (o.limit === false ? 99 : v ?? 99);
    const natural = (l, side) => !l[`hide_${side}`] && (!o.natural || ['', 'Natürlich', 'Nicht bekannt'].includes(l[`${side}_relation`]));
    const ups = (x) => (this.up.get(x) || []).flatMap((l) => { const c = this.c.get(l.couple_id); return [['partner1', 'father'], ['partner2', 'mother']].filter(([k, s]) => c?.[k] && natural(l, s)).map(([k]) => ({ id: c[k], couple: c.id })); });
    const downs = (x) => (this.own.get(x) || []).flatMap((c) => (this.kids.get(c.id) || []).filter((l) => natural(l, c.partner1 === x ? 'father' : 'mother')).map((l) => ({ id: l.person_id, couple: c.id })));
    // Vorfahren mit kürzestem Abstand; `line` sind die eigenen Zweige zu jedem Vorfahren.
    const dist = new Map([[id, 0]]), via = new Map();
    for (let level = [id], a = 1; level.length; a++) {
      const next = [];
      for (const x of level) for (const u of ups(x)) {
        if (!via.has(u.id)) via.set(u.id, new Set());
        via.get(u.id).add(u.couple);
        if (!dist.has(u.id)) { dist.set(u.id, a); next.push(u.id); }
      }
      level = next;
    }
    const found = new Map();
    const add = (r) => { const list = found.get(r.id) || []; if (!list.some((x) => x.a === r.a && x.b === r.b && x.of === r.of)) list.push(r); found.set(r.id, list); };
    for (const [anc, a] of dist) {
      if (a > max(o.up)) continue;
      add({ id: anc, a, b: 0 });
      // Zweige, die selbst Vorfahren enthalten, haben einen näheren gemeinsamen Vorfahren.
      const seen = new Set([anc]), fresh = (k, b) => !dist.has(k) || a + b < dist.get(k);
      for (let level = downs(anc).filter((k) => fresh(k.id, 1)).map((k) => ({ id: k.id, half: a > 0 && !via.get(anc)?.has(k.couple) })), b = 1; level.length; b++) {
        if (a === 0 ? b > max(o.down) : Math.min(a, b) - 1 > max(o.cousins)) break;
        const next = [];
        for (const k of level) {
          if (seen.has(k.id)) continue;
          seen.add(k.id);
          add({ id: k.id, a, b, half: k.half });
          for (const n of downs(k.id)) if (fresh(n.id, b + 1)) next.push({ id: n.id, half: k.half });
        }
        level = next;
      }
    }
    // Ist jemand über beide Eltern gleich verwandt, zählt die volle Verwandtschaft vor der halben.
    const near = (x, y) => (x.a + x.b) - (y.a + y.b) || Boolean(x.half) - Boolean(y.half);
    for (const [k, list] of found) {
      list.sort(near);
      const full = list.filter((r) => !r.half || !list.some((x) => !x.half && x.a === r.a && x.b === r.b));
      found.set(k, full);
    }
    const blood = new Set(found.keys());
    const me = this.p.get(id);
    for (const c of this.couples(id)) {
      const s = this.partner(c, id);
      if (!s) continue;
      add({ id: s, spouse: c });
      // Eltern, Großeltern und Geschwister des Ehepartners, dazu dessen Kinder aus anderen Ehen.
      const { father, mother, couple } = this.parents(s);
      for (const q of [father, mother]) {
        if (!q || blood.has(q)) continue;
        add({ id: q, a: 1, b: 0, inlaw: true });
        const g = this.parents(q);
        for (const r of [g.father, g.mother]) if (r && !blood.has(r)) add({ id: r, a: 2, b: 0, inlaw: true });
      }
      if (couple) for (const q of this.children(couple)) if (q !== s && !blood.has(q)) add({ id: q, a: 1, b: 1, inlaw: true });
      for (const c2 of this.couples(s)) if (c2 !== c) for (const q of this.children(c2)) if (!blood.has(q)) add({ id: q, a: 0, b: 1, of: s });
    }
    for (const b of blood) {
      if (b === id) continue;
      const r = found.get(b)[0];
      for (const c of this.couples(b)) {
        const s = this.partner(c, b);
        if (!s || blood.has(s) || s === id) continue;
        if (r.b <= 1 && r.a <= 1 && r.b > 0) add({ id: s, a: r.a, b: r.b, inlaw: true });
        else add({ id: s, spouse: c, of: b });
      }
    }
    const out = [];
    for (const [k, list] of found) {
      const p = this.p.get(k);
      if (!p) continue;
      for (const r of o.nearest === false ? list : list.slice(0, 1)) {
        const bloodline = !r.spouse && !r.inlaw && !r.of;
        out.push({ ...r, id: k, term: k === id ? 'Ausgangsperson' : this.term(r, p, me), civil: bloodline && k !== id ? r.a + r.b : null, canon: bloodline && k !== id ? Math.max(r.a, r.b) : null });
      }
    }
    return out;
  }
  term(r, p) {
    const g = { M: 0, W: 1 }[p.sex] ?? 2;
    const of = (id) => { const q = this.p.get(id); return q ? this.name(q) : 'unbekannt'; };
    if (r.spouse) {
      const c = r.spouse;
      const w = c.start_status === 'Freunde' ? ['Freund', 'Freundin', 'Freund/in'] : c.start_status === 'Partner' ? ['Partner', 'Partnerin', 'Partner/in'] : [this.words.husband, this.words.wife, 'Ehepartner'];
      const ex = this.ended(c) ? (w[0] === 'Ehemann' ? ['Ex-Mann', 'Ex-Frau', 'Ex-Partner'][g] : `Ex-${w[g]}`) : w[g];
      return r.of ? `${ex} von ${of(r.of)}` : ex;
    }
    const base = kinTerm(r.a, r.b, g);
    if (r.of) return `${base} von ${of(r.of)}`;
    return `${r.half ? `Halb-${base}` : base}${r.inlaw ? ' (verschwägert)' : ''}`;
  }

  // ---- Fehlersuche ----

  /** Mögliche Fehler; `o.names`, `o.dates`, `o.caps`, `o.empty`, `o.all` (auch ignorierte). */
  errors(o = { names: true, dates: true }) {
    const out = [];
    const twins = new Map();
    for (const p of this.t.person) { const k = `${fold(this.name(p))}|${p.sex}|${p.birth_date}`; if (p.name && p.birth_date) twins.set(k, (twins.get(k) || 0) + 1); }
    for (const p of this.t.person) {
      // Aus dem alten Programm: dort gilt „Fehler ignorieren“ für die ganze Gruppe.
      const quiet = { name: this.ignored.has(`${p.id}:names`), date: this.ignored.has(`${p.id}:dates`) };
      const add = (code, text, more = {}) => { if (o.all || !(quiet[more.kind] || this.ignored.has(`${p.id}:${code}`))) out.push({ id: p.id, code, text, ...more }); };
      if (o.names !== false) nameErrors(p, this, o).forEach((e) => add(e.code, e.text, { field: 'name', kind: 'name', fix: e.fix }));
      if (o.dates !== false) {
        dateErrors(p, this).forEach((e) => add(e.code, e.text, { field: e.field || 'birth_date', kind: 'date' }));
        if (!this.couples(p.id).length && !(this.up.get(p.id) || []).length) add('alone', 'Keine Eltern, keine Kinder und keine Ehepartner', { kind: 'date' });
        if (twins.get(`${fold(this.name(p))}|${p.sex}|${p.birth_date}`) > 1) add('double', 'Mögliche doppelte Person', { kind: 'date' });
      }
      if (o.empty) {
        if (!p.birth_date) add('empty_birth', 'Geburtsdatum fehlt', { kind: 'empty' });
        for (const c of this.couples(p.id)) if (!c.start_date) add(`empty_marriage:${c.id}`, `${this.words.marriage}sdatum mit ${this.name(this.p.get(this.partner(c, p.id)))} fehlt`, { kind: 'empty' });
      }
      if (o.caps) for (const [k, t] of [['birth_place', 'Geburtsort'], ['death_place', 'Sterbeort'], ['city', 'Ort'], ['title', 'Titel'], ['occupation', 'Beruf']]) if (/^\p{Ll}/u.test(p[k])) add(`caps:${k}`, `Groß-/Kleinschreibung von ${t} ist u.U. nicht korrekt`, { field: k, kind: 'caps', fix: { [k]: p[k][0].toUpperCase() + p[k].slice(1) } });
    }
    return out;
  }

  // ---- Doppelt vorhandene Personen ----

  /** Unterschiedliche Angaben zweier Personen: `{k, t, a, b, hard}`. */
  differences(p, q) {
    const f = { title: 'Titel', alias: 'Genannt', sex: 'Geschlecht', birth_date: 'Geburtsdatum', birth_place: 'Geburtsort', death_date: 'Sterbedatum', death_place: 'Sterbeort', occupation: 'Beruf', reference_no: 'Referenznummer', cause_of_death: 'Todesursache', medical: 'Medizinische Informationen', height_cm: 'Größe', weight_g: 'Gewicht', street1: '1. Straßenangabe', street2: '2. Straßenangabe', city: 'Ort', region: 'Bundesland', postcode: 'Postleitzahl', country: 'Land', phone: 'Telefon', name: 'Name' };
    const out = Object.entries(f).filter(([k]) => p[k] !== q[k]).map(([k, t]) => ({ k, t, a: p[k], b: q[k], hard: !!p[k] && !!q[k] }));
    for (let n = 1; n <= 13; n++) {
      const [a, b] = [p, q].map((x) => (this.event.get(x.id) || []).find((e) => e.slot === n));
      const show = (e) => (e ? this.entry({ date: e.date, place: e.text }) : '');
      if (show(a) !== show(b)) out.push({ k: `event${n}`, t: this.labels[n - 1] || `Fakt ${n}`, a: show(a), b: show(b), hard: !!a && !!b && ((a.date && b.date && a.date !== b.date) || (a.text && b.text && a.text !== b.text)) });
    }
    return out;
  }
  /** Personenpaare, die dieselbe sein könnten. `group`: gleich, prüfen oder unmöglich. */
  duplicates(among) {
    const names = new Map();
    for (const p of this.t.person) {
      const k = fold(this.name(p));
      if (p.given && p.family) names.set(k, [...(names.get(k) || []), p]);
    }
    const known = new Map(), spans = new Map();
    const span = (v) => { let r = spans.get(v); if (r === undefined) spans.set(v, r = range(v)); return r; };
    const relatives = (p) => { if (!known.has(p.id)) known.set(p.id, relativesOf(p)); return known.get(p.id); };
    const relativesOf = (p) => {
      const n = (i) => fold(this.name(this.p.get(i)));
      const up = this.parents(p.id, true);
      return { up: [up.father, up.mother].filter((x) => this.p.has(x)).map(n), side: this.couples(p.id).map((c) => this.partner(c, p.id)).filter((x) => this.p.has(x)).map(n), kids: this.couples(p.id).flatMap((c) => this.children(c)).map(n) };
    };
    const out = [];
    const apart = (x, y) => { const r = span(x), s = span(y); return r && s && (r[0] > s[1] || s[0] > r[1]); };
    for (const list of names.values()) for (let i = 0; i < list.length; i++) for (let j = i + 1; j < list.length; j++) {
      const [a, b] = [list[i], list[j]];
      if (among && !(among.has(a.id) !== among.has(b.id))) continue;
      if (a.sex && b.sex && a.sex !== b.sex) continue;
      if (apart(a.birth_date, b.birth_date) || apart(a.death_date, b.death_date)) continue;
      // Schon verglichen und als verschiedene Personen bestätigt.
      if (this.ignored.has(`${Math.min(a.id, b.id)}:pair:${Math.max(a.id, b.id)}`) || [a, b].every((x) => this.ignored.has(`${x.id}:not_double`))) continue;
      const [ra, rb] = [relatives(a), relatives(b)];
      const share = ['up', 'side', 'kids'].filter((k) => ra[k].some((x) => rb[k].includes(x)));
      const sameBirth = a.birth_date && a.birth_date === b.birth_date;
      // Nur der Name genügt nicht: in vielen Familien heißt jede Generation gleich.
      if (!sameBirth && !share.length) continue;
      const diff = this.differences(a, b);
      // Vorfahr und Nachkomme oder Eheleute können nie dieselbe Person sein.
      const bad = this.isAncestor(a.id, b.id) || this.isAncestor(b.id, a.id) || this.couples(a.id).some((c) => this.partner(c, a.id) === b.id);
      const exact = sameBirth && /^\d{4}-\d\d-\d\d$/.test(a.birth_date);
      const group = bad ? 'unmöglich' : exact && !diff.some((d) => d.hard) ? 'gleich' : 'prüfen';
      out.push({ a: a.id, b: b.id, group, diff, share, score: (sameBirth ? 2 : 0) + share.length });
    }
    return out.sort((x, y) => y.score - x.score || x.a - y.a);
  }
  isAncestor(a, id, seen = new Set()) {
    for (const l of this.up.get(id) || []) {
      const c = this.c.get(l.couple_id);
      for (const q of [c?.partner1, c?.partner2]) {
        if (!q || seen.has(q)) continue;
        if (q === a) return true;
        seen.add(q);
        if (this.isAncestor(a, q, seen)) return true;
      }
    }
    return false;
  }
  /** Vorfahren oder Nachkommen in der Reihenfolge der Generationen, ohne die Person selbst. */
  line(id, up) {
    const seen = new Set([id]);
    for (let level = [id]; level.length;) {
      const next = [];
      for (const x of level) {
        const { father, mother } = this.parents(x);
        for (const q of up ? [father, mother] : this.couples(x).flatMap((c) => this.children(c, x))) if (q && !seen.has(q)) { seen.add(q); next.push(q); }
      }
      level = next;
    }
    seen.delete(id);
    return [...seen];
  }

  // ---- Suche ----

  /** Durchsuchbare Felder; `date`: Datumsangabe, `list`: feste Werte. */
  fields() {
    const plain = this.items().filter((i) => !['picture', 'name', 'sex'].includes(i.k));
    return [{ k: 'name', t: 'Name' }, { k: 'all', t: 'Alle Textfelder' }, { k: 'sex', t: 'Geschlecht', list: ['männlich', 'weiblich', 'Unbekannt'] },
      ...plain.flatMap((i) => (i.d ? [{ k: `${i.k}|date`, t: `${i.t}: Datum`, date: true }, { k: `${i.k}|place`, t: `${i.t}: Ort/Bemerkung` }] : [{ k: i.k, t: i.t }])),
      { k: 'living', t: 'Noch am Leben', list: ['Ja', 'Nein'] }, { k: 'sources', t: 'Quellen' }, { k: 'media', t: 'Bildtitel' }];
  }
  /** Personen, auf die eine Suchangabe zutrifft. Ungültige Angaben werfen einen Text. */
  find(field, query, among = this.t.person.map((p) => p.id)) {
    const q = query.trim();
    if (!q) throw 'Die Suchangabe fehlt.';
    const [k, part] = field.split('|');
    const values = (p) => {
      if (k === 'all') return [p.name, p.alias, p.title, p.occupation, p.medical, p.cause_of_death, p.birth_place, p.death_place, p.reference_no, p.phone, ...this.address(p), ...(this.event.get(p.id) || []).map((e) => e.text), ...(this.note.get(p.id) || []).map((n) => n.text), ...this.couples(p.id).flatMap((c) => [c.start_place, c.end_place, c.other_place, c.reference_no, ...(this.noteC.get(c.id) || []).map((n) => n.text)])];
      // Gesucht wird in den eigenen Angaben, nicht in übernommenen Anschriften.
      if (k === 'address') return [this.address(p).join(', ')];
      if (/^(street[12]|city|region|postcode|country)$/.test(k)) return [p[k]];
      if (k === 'living') return [this.living(p) ? 'Ja' : 'Nein'];
      if (k === 'sex') return [this.get(p, 'sex')[0]?.text || 'Unbekannt'];
      if (k === 'name') return [this.name(p), this.name(p, { format: 2 }), p.name];
      if (k === 'sources') return (this.source.get(p.id) || []).map((s) => s.text);
      if (k === 'media') return (this.media.get(p.id) || []).map((m) => m.title);
      return this.get(p, k).map((e) => (part ? e[part] || '' : e.text));
    };
    const test = matcher(q, part === 'date');
    return among.filter((id) => { const v = values(this.p.get(id)).filter(Boolean); return test(v); });
  }
}

/** Verwandtschaftsgrad aus den Abständen zum gemeinsamen Vorfahren; `g`: 0 männlich, 1 weiblich, 2 offen. */
function kinTerm(a, b, g) {
  const ur = (n, w, f) => (n <= 0 ? w : n === 1 ? `Ur${w[0].toLowerCase()}${w.slice(1)}` : `${n}fache${f ? '' : 'r'} Ur${w[0].toLowerCase()}${w.slice(1)}`);
  const fem = g === 1;
  if (a === 0 && b === 0) return 'Ausgangsperson';
  if (b === 0) return a === 1 ? ['Vater', 'Mutter', 'Vater/Mutter'][g] : ur(a - 2, ['Großvater', 'Großmutter', 'Großvater/-mutter'][g], fem);
  if (a === 0) return b === 1 ? ['Sohn', 'Tochter', 'Kind'][g] : ur(b - 2, ['Enkel', 'Enkelin', 'Enkel'][g], fem);
  if (a === 1 && b === 1) return ['Bruder', 'Schwester', 'Bruder/Schwester'][g];
  if (b === 1) return a === 2 ? ['Onkel', 'Tante', 'Onkel/Tante'][g] : ur(a - 3, ['Großonkel', 'Großtante', 'Großonkel/-tante'][g], fem);
  if (a === 1) return b === 2 ? ['Neffe', 'Nichte', 'Neffe/Nichte'][g] : ur(b - 3, ['Großneffe', 'Großnichte', 'Großneffe/-nichte'][g], fem);
  const n = Math.abs(a - b);
  return `${['Vetter', 'Kusine', 'Vetter/Kusine'][g]} ${Math.min(a, b) - 1}. Grades${n ? ` (${n} ${n === 1 ? 'Generation' : 'Generationen'} versetzt)` : ''}`;
}

const TITLES = /^(herrn?|frau|fräulein|dr|prof|professor|dipl|ing|pfarrer|pater|bischof|graf|gräfin|baron|baronin|freiherr|hauptmann|major|oberst|general|sir)\.?$/i;
const LOWER = /^(von|vom|van|de|der|den|dem|zu|zum|zur|und|am|im|in|auf|aus|la|le|du|di|da|del|dos|ten|ter|genannt|gen\.?|geb\.?)$/;
function nameErrors(p, db, o = {}) {
  const out = [], n = p.name, add = (code, text, fix) => out.push({ code, text, fix: fix && fix !== n ? { name: fix } : undefined });
  if (!n.trim()) return [{ code: 'name_missing', text: 'Der Name fehlt.' }];
  const words = n.replace(/\\/g, ' ').split(/\s+/).filter(Boolean);
  if ((n.match(/['’]/g) || []).length > 1) add('apostrophe', 'In diesem Namen sind u.U. zu viele Apostrophe.');
  if (/--|(^|\s)-|-(\s|$)/.test(n)) add('hyphen', 'In diesem Namen ist u.U. ein falsch plazierter Bindestrich.', n.replace(/-{2,}/g, '-').replace(/(^|\s)-+/g, '$1').replace(/-+(\s|$)/g, '$1').trim());
  if (words.some((w) => TITLES.test(w))) {
    const kept = words.filter((w) => !TITLES.test(w)).join(' ');
    out.push({ code: 'title', text: 'Im Namensfeld befindet sich u.U. ein Titel.', fix: !p.title && !n.includes('\\') && kept ? { name: kept, title: words.filter((w) => TITLES.test(w)).join(' ') } : undefined });
  }
  if (/[~!@#$%^&*_+=|:;"<>/[\]{}\d]/.test(n)) add('chars', 'Der Name enthält u.U. ein ungültiges Zeichen.');
  if (((n.match(/\\/g) || []).length) % 2) add('backslash', 'Der Name hat nicht passende rückwärtige Schrägstriche.');
  if (/\.\.|(^|\s)\./.test(n)) add('dots', 'In diesem Namen sind u.U. falsch plazierte Punkte.', n.replace(/\.{2,}/g, '.').replace(/(^|\s)\.+/g, '$1').trim());
  if (/[()"„“]/.test(n)) add('nick', 'Der Name enthält u.U. einen Spitznamen/ein Pseudonym.');
  if (words.length > 1 && !p.family && !n.includes('\\')) add('family', 'Der Nachname fehlt u.U.');
  else if (words.length === 1) add('family', 'Der Nachname fehlt u.U.');
  if (o.caps !== false) {
    const cap = (w) => w.split('-').map((x) => (x ? x[0].toUpperCase() + x.slice(1).toLowerCase() : x)).join('-');
    const bad = (w) => (/^\p{Ll}/u.test(w) && !LOWER.test(w)) || (w.replace(/[^\p{L}]/gu, '').length > 2 && w === w.toUpperCase() && !/^[IVX]+\.?$/.test(w));
    if (words.some(bad)) add('caps', 'Der Name hat u.U. zu viele oder zu wenige Großbuchstaben.', n.split(' ').map((w) => (bad(w) ? cap(w) : w)).join(' '));
  }
  if (p.sex === 'W' && p.family) for (const c of db.couples(p.id)) {
    const h = db.p.get(db.partner(c, p.id));
    // Trägt auch der Vater diesen Namen, ist es der Geburtsname.
    const f = db.p.get(db.parents(p.id, true).father);
    if (h && fold(h.family) === fold(p.family) && fold(f?.family) !== fold(p.family)) add(`maiden:${c.id}`, 'Sie haben u.U. den Ehe- statt den Geburtsnamen eingegeben.');
  }
  return out;
}

function dateErrors(p, db) {
  const out = [], add = (code, text, field) => out.push({ code, text, field });
  const nm = (x) => db.name(x);
  const b = range(p.birth_date), d = range(p.death_date);
  /** Sicher früher bzw. sicher um mehr als `y` Jahre auseinander: ungenaue Angaben zählen zugunsten der Eingabe. */
  const before = (x, y) => x && y && x[1] < y[0];
  const more = (x, y, years) => x && y && y[0] - x[1] > years * YEAR;
  const less = (x, y, years) => x && y && y[1] - x[0] < years * YEAR;
  if (before(d, b)) add('death_before_birth', 'Sterbedatum liegt vor Geburtsdatum', 'death_date');
  if (more(b, d, 120)) add('old', 'Das Sterbedatum ist mehr als 120 Jahre nach dem Geburtsdatum.', 'death_date');
  for (const e of db.event.get(p.id) || []) {
    const r = range(e.date), l = db.labels[e.slot - 1] || `Fakt ${e.slot}`;
    if (before(r, b)) add(`event_before:${e.slot}`, `${l} liegt vor dem Geburtsdatum`);
    if (before(d, r) && !/beerdig|begr|bestatt|einäscher|testament|grab|beisetz/i.test(l)) add(`event_after:${e.slot}`, `${l} liegt nach dem Sterbedatum`);
  }
  for (const c of db.couples(p.id)) {
    const m = range(c.start_date), s = db.p.get(db.partner(c, p.id));
    if (b && m && less(b, m, 13)) add(`young_marriage:${c.id}`, `Bei ${db.words.marriage} mit ${nm(s)} jünger als 13`);
    if (before(d, m)) add(`dead_marriage:${c.id}`, `${db.words.marriage} mit ${nm(s)} liegt nach dem Sterbedatum`, 'death_date');
    const births = db.children(c).map((k) => range(db.p.get(k)?.birth_date)).filter(Boolean);
    // Nur einmal melden, beim ersten Partner.
    if ((c.partner1 || c.partner2) === p.id && births.some((x, i) => i && before(x, births[i - 1]))) add(`order:${c.id}`, 'Kinderliste nicht in Reihenfolge der Geburt');
  }
  for (const l of db.up.get(p.id) || []) {
    const c = db.c.get(l.couple_id);
    if (!c || !b) continue;
    const own = (r) => ['', 'Natürlich', 'Nicht bekannt'].includes(r);
    for (const [q, mum, rel] of [[c.partner1, false, l.father_relation], [c.partner2, true, l.mother_relation]]) {
      const x = db.p.get(q);
      if (!x || !own(rel)) continue;
      const [xb, xd] = [range(x.birth_date), range(x.death_date)];
      if (less(xb, b, 13)) add(`parent_young:${q}`, `Geboren, als ${mum ? 'Mutter' : 'Vater'} ${nm(x)} unter 13 war`);
      if (more(xb, b, 51)) add(`parent_old:${q}`, `Geboren, als ${mum ? 'Mutter' : 'Vater'} ${nm(x)} über 50 war`);
      if (mum && before(xd, b)) add(`mother_dead:${q}`, `Geburtsdatum liegt nach Sterbedatum von ${nm(x)}`);
      if (!mum && more(xd, b, 10 / 12)) add(`father_dead:${q}`, `Geburtsdatum liegt zu lang nach Sterbedatum von ${nm(x)}`);
    }
    const m = range(c.start_date), both = own(l.father_relation) && own(l.mother_relation);
    const pair = [c.partner1, c.partner2].filter(Boolean).map((i) => nm(db.p.get(i))).join(' und ');
    if (both && before(b, m)) add(`before_marriage:${c.id}`, `Geburtsdatum liegt vor dem Hochzeitsdatum von ${pair}`);
    if (both && more(m, b, 20)) add(`late:${c.id}`, `Geburtsdatum liegt mehr als 20 Jahre nach dem Hochzeitsdatum von ${pair}`);
  }
  return out;
}

/** Versteht `=`, `!=`, `<`, `<=`, `>`, `>=`, `VOR`, `NACH`, `UM`, `..`, `?` wie im alten Programm. */
function matcher(q, date) {
  if (q === '=') return (v) => !v.length;
  if (q === '!=') return (v) => v.length > 0;
  const day = (s) => { const iso = isoOf(s); if (!iso) throw 'Diese Suchangabe enthält ein nicht verständliches Wort oder Zeichen.'; return range(iso); };
  const num = (s) => { const n = Number(s.replace(',', '.')); if (Number.isNaN(n) || !s) throw 'Diese Suchangabe enthält ein nicht verständliches Wort oder Zeichen.'; return n; };
  const one = (s) => {
    const m = /^(<=|>=|<|>|VOR |NACH |UM |CIRCA |CA\.? )\s*(.+)$/i.exec(s);
    if (!date) {
      if (!m || !/^[<>]/.test(m[1])) return null;
      const n = num(m[2].trim()), f = { '<': (x) => x < n, '<=': (x) => x <= n, '>': (x) => x > n, '>=': (x) => x >= n }[m[1]];
      return (x) => { const y = parseFloat(String(x).replace('ca. ', '').replace(',', '.')); return !Number.isNaN(y) && f(y); };
    }
    if (/^(\?|unbekannt|nicht bekannt)$/i.test(s)) return (x) => modern(x)[0] === '?';
    if (!m) { const r = day(s); return (x) => { const y = range(x); return !!y && !'<>'.includes(x[0]) && y[0] >= r[0] - (x[0] === '~' ? 731 : 0) && y[1] <= r[1] + (x[0] === '~' ? 731 : 0); }; }
    const r = day(m[2]), op = m[1].trim().toUpperCase();
    if (/^(UM|CA|CIRCA)/.test(op)) return (x) => x[0] === '~' && range(x)[0] + 731 >= r[0] && range(x)[1] - 731 <= r[1];
    const f = { '<': (y) => y[1] < r[0], VOR: (y) => y[1] < r[0], '<=': (y) => y[1] <= r[1], '>': (y) => y[0] > r[1], NACH: (y) => y[0] > r[1], '>=': (y) => y[0] >= r[0] }[op];
    return (x) => {
      const y = range(x);
      // „vor 1900“ in der Datei gehört zu allem vor 1900, obwohl der Tag offen ist.
      return !!y && (f(y) || (x[0] === '<' && op !== '>' && op !== '>=' && op !== 'NACH' && y[1] <= r[1]) || (x[0] === '>' && ['>', '>=', 'NACH'].includes(op) && y[0] >= r[0]));
    };
  };
  if (q.includes('..')) {
    let [a, b] = q.split('..').map((s) => s.trim());
    if (!/^[<>]/.test(a)) a = `>=${a}`;
    if (!/^[<>]/.test(b)) b = `<=${b}`;
    const [f, g] = [one(a), one(b)];
    if (!f || !g) throw 'Diese Suchangabe enthält ein nicht verständliches Wort oder Zeichen.';
    return (v) => v.some((x) => f(x) && g(x));
  }
  const f = one(q);
  if (f) return (v) => v.some(f);
  const words = fold(q).split(/[\s,]+/).filter(Boolean);
  return (v) => v.some((x) => { const y = fold(x); return words.every((w) => y.includes(w)); });
}
/** Suchdatum in die gespeicherte Form: 2.10.1988, Oktober 1988, 2. Oktober 1988, 1988. */
function isoOf(s) {
  const t = s.trim();
  let m = /^(\d{3,4})\s*[-–/]\s*(\d{3,4})$/.exec(t);
  if (m) return Number(m[1]) < Number(m[2]) ? `${m[1].padStart(4, '0')}/${m[2].padStart(4, '0')}` : null;
  m = /^(\d{1,2})[.-](\d{1,2})[.-](\d{3,4})$/.exec(t);
  const two = (n) => String(n).padStart(2, '0'), four = (n) => String(n).padStart(4, '0');
  const ok = (y, mo, d) => (mo >= 1 && mo <= 12 && d >= 1 && d <= new Date(Date.UTC(2000 + (y % 400), mo, 0)).getUTCDate() ? `${four(y)}-${two(mo)}-${two(d)}` : null);
  if (m) return ok(+m[3], +m[2], +m[1]);
  if (/^\d{3,4}$/.test(t)) return four(t);
  m = /^(?:(\d{1,2})\.?\s+)?([a-zä]+)\.?\s+(\d{3,4})$/i.exec(t);
  const mo = m && MONTHS.findIndex((x) => m[2].length > 2 && fold(x).startsWith(fold(m[2]))) + 1;
  if (!mo) return null;
  return m[1] ? ok(+m[3], mo, +m[1]) : `${four(m[3])}-${two(mo)}`;
}

const dezimal = (n) => String(Number(n.toFixed(3))).replace('.', ',');
/** Größe in cm oder Gewicht in g, wie es gemeint ist; null, wenn dort keine Zahl steht.
 *  Das alte Programm hatte je zwei Felder, „m“ und „cm“ sowie „kg“ und „g“. Steht die Zahl im falschen, kommen 178 m
 *  oder 3425 kg heraus. Gespeichert bleibt der alte Wert, `alt` nennt ihn so, wie er dort stand. */
function maß(k, v) {
  if (!v || !/^\d+([.,]\d+)?$/.test(v)) return null;
  const n = Number(v.replace(',', '.')), [teil, von, bis, name] = k === 'height_cm' ? [100, 20, 300, 'm'] : [1000, 300, 650000, 'kg'];
  return n > bis && n / teil >= von && n / teil <= bis ? { n: n / teil, alt: `${dezimal(n / teil)} ${name}` } : { n };
}
/** Eingabe in cm (auch „1,78“ für Meter) oder kg als gespeicherter Wert in cm oder g. */
function maßLesen(k, t) {
  const v = t.trim().replace(/\s*(cm|kg|m)$/i, '');
  if (!v) return '';
  const n = /^\d+([.,]\d+)?$/.test(v) ? Number(v.replace(',', '.')) : NaN, w = k === 'height_cm' ? (n < 3 ? n * 100 : n) : n * 1000;
  if (!(k === 'height_cm' ? w >= 20 && w <= 300 : w >= 300 && w <= 650000)) throw new Error(k === 'height_cm' ? 'Bitte die Größe in Zentimetern eingeben, zum Beispiel 178.' : 'Bitte das Gewicht in Kilogramm eingeben, zum Beispiel 72 oder 3,4.');
  return String(Number(w.toFixed(3)));
}
if (typeof module !== 'undefined') module.exports = { maß, maßLesen, Bestand, modern, dateText, range, age, kinTerm, matcher, isoOf, fold, dateKey, yearOf, MONTHS, NAME_FORMATS, HOUSE_FORMATS, SALUTATIONS, FIELD_NAMES, dayNo };
