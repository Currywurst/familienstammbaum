'use strict';
// Bedient die echte Oberfläche in einem Chrome ohne Fenster gegen den echten Kern und prüft, was in der Datei steht.
const { test, describe } = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawn, execFileSync } = require('node:child_process');
const { chrome, open } = require('./browser.js');
const root = path.join(__dirname, '..');
const bin = [process.env.STAMMBAUM, 'target/debug/stammbaum', 'target/release/stammbaum'].filter(Boolean).map((p) => path.resolve(root, p)).filter((p) => fs.existsSync(p)).sort((a, b) => fs.statSync(b).mtimeMs - fs.statSync(a).mtimeMs)[0];
const skip = !chrome() ? 'kein Chrome gefunden' : !bin ? 'erst „cargo build“ ausführen' : false;
const PNG = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==';
const GED = ['0 HEAD', '1 CHAR UTF-8', '1 GEDC', '2 VERS 5.5',
  ...[[1, 'Karl /Muster/', 'M', '3 MAR 1901', 1], [2, 'Lia /Probe/', 'F', '7 JUL 1904', 1], [3, 'Otto /Muster/', 'M', '1 JAN 1930', 2], [4, 'Eva /Muster/', 'F', '5 MAY 1928', 0], [5, 'Ina /Beispiel/', 'F', '9 SEP 1931', 2], [6, 'Uwe /Muster/', 'M', '2 FEB 1960', 0], [7, 'Uwe /Muster/', 'M', '2 FEB 1960', 0]].flatMap(([i, n, s, b, f]) => [`0 @I${i}@ INDI`, `1 NAME ${n}`, `1 SEX ${s}`, '1 BIRT', `2 DATE ${b}`, ...(f ? [`1 FAMS @F${f}@`] : [])]),
  '0 @F1@ FAM', '1 HUSB @I1@', '1 WIFE @I2@', '1 CHIL @I3@', '1 CHIL @I4@', '0 @F2@ FAM', '1 HUSB @I3@', '1 WIFE @I5@', '1 CHIL @I6@', '0 TRLR', ''].join('\n');

let next = 0;
/** Jeder Fall bekommt eigenen Browser, eigenen Kern und eigene Datei; so laufen sie nebeneinander. */
async function start(t) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'stammbaum-bedienung-')), port = 12000 + (process.pid % 1000) * 20 + next++, url = `http://127.0.0.1:${port}/`;
  fs.copyFileSync(path.join(root, 'crates/core/tests/data/fassung2.stammbaum'), path.join(dir, 'start.stammbaum'));
  fs.writeFileSync(path.join(dir, 'muster.ged'), GED);
  const server = spawn(bin, ['testserver', path.join(dir, 'start.stammbaum'), path.join(root, 'ui'), String(port)], { stdio: ['ignore', 'pipe', 'inherit'] });
  let b;
  // Vor dem ersten Warten anmelden: Ein übrig gebliebener Kern hielte sonst den ganzen Prüflauf offen.
  t.after(async () => { try { await b?.close(); } finally { server.kill(); fs.rmSync(dir, { recursive: true, force: true }); } });
  await new Promise((ok, no) => { server.stdout.once('data', ok); server.once('exit', (c) => no(new Error(`Kern hat sich beendet: ${c}`))); });
  b = await open(url);
  const target = path.join(dir, 'muster.stammbaum');
  await b.run("localStorage.setItem('user', 'Test')");
  await b.run((s, d) => fetch('/call', { method: 'POST', body: JSON.stringify({ cmd: 'import_gedcom', args: { user: 'Test', source: s, target: d } }) }).then((r) => r.json()), path.join(dir, 'muster.ged'), target);
  await b.go(url);
  // Hilfen in der Seite. Meldungen des Programms gelten als Fehler, solange der Test sie nicht abholt.
  const arm = () => b.run(async () => {
    window.warte = (n = 60) => new Promise((r) => setTimeout(r, n));
    window.bis = async (f, was) => { for (let i = 0; i < 200; i++) { const x = f(); if (x) return x; await warte(20); } throw new Error(`nicht eingetreten: ${was || f}`); };
    // Ruhe ist erst, wenn 120 ms lang keine Anfrage an den Kern offen war; auf langsamen Rechnern dauert das.
    if (!window.offen) { window.offen = new Set(); const f = window.fetch; window.fetch = (...a) => { const x = f(...a), y = x.then((q) => q.clone().arrayBuffer()).catch(() => 0).finally(() => offen.delete(y)); offen.add(y); return x; }; }
    window.ruhe = async () => { await warte(); await pending; for (let still = 0, i = 0; still < 6 && i < 500; i++) { await warte(20); still = offen.size ? 0 : still + 1; } await pending; };
    window.meldung = () => { const m = $('#toast'), x = m.hidden ? '' : m.textContent; m.hidden = true; return x; };
    window.menu = async (kopf, text) => { const d = [...document.querySelectorAll('#menu details')].find((x) => x.firstChild.textContent === kopf); d.firstChild.click(); await warte(10); const k = [...d.querySelectorAll('button')].find((x) => x.firstChild.textContent.startsWith(text)); if (!k) throw new Error(`Menü ${kopf}: ${text} fehlt`); if (k.disabled) throw new Error(`Menü ${kopf}: ${text} ist gesperrt`); k.click(); await ruhe(); };
    window.knopf = async (text, wo = $('#dlg')) => { const k = [...wo.querySelectorAll('button')].find((x) => x.textContent.startsWith(text)); if (!k) throw new Error(`Knopf ${text} fehlt in: ${wo.textContent.slice(0, 200)}`); k.click(); await ruhe(); };
    window.feld = (label, wo = document) => { const e = wo.querySelector(`[aria-label="${label}"]`); if (!e) throw new Error(`Feld ${label} fehlt`); return e; };
    window.setze = async (e, v) => { e.focus(); if (e.type === 'checkbox' || e.type === 'radio') e.click(); else { e.value = v; e.dispatchEvent(new Event('input', { bubbles: true })); e.dispatchEvent(new Event('change', { bubbles: true })); } await ruhe(); };
    window.waehle = async (name) => { const q = await bis(() => $('#dlg').open && $('#dlg input'), 'Personenindex'); q.value = name; q.dispatchEvent(new Event('input', { bubbles: true })); await warte(); await knopf('OK'); };
    window.id = async (name, n = 0) => [...(await data()).p.values()].filter((p) => p.name === name)[n]?.id;
    await bis(() => st.status.open && $('#view').children.length, 'Start');
  });
  await arm();
  const clean = async () => { assert.deepEqual(b.errors, []); assert.equal(await b.run('meldung()'), ''); };
  const digest = () => execFileSync(bin, ['pruefen', target], { encoding: 'utf8' });
  return { b, dir, url, arm, clean, digest };
}

describe('Bedienung im Browser', { skip, concurrency: Math.max(1, Math.min(4, Math.floor(os.cpus().length / 2))) }, () => {

  test('Jede Ansicht, jede Vorschau und jede Optionsgruppe geht auf', { timeout: 120000 }, async (t) => {
    const { b, dir, clean, digest } = await start(t);
    const bad = await b.run(async () => {
      const out = [];
      const look = async (n) => { await warte(20); const m = meldung(); if (m) out.push(`${n}: ${m}`); };
      for (const v of ['family', 'baum', 'anc', 'desc', 'odt', 'kin', 'cal', 'fgs', 'list', 'lab', 'album', 'hist', 'safe']) {
        if (v === 'album') await album({ person: st.person }); else await go(v, st.person);
        await look(v);
        if (!$('#view').textContent.trim()) out.push(`${v}: leer`);
        const k = docKind();
        if (['hist', 'safe', 'family'].includes(v)) continue;
        await openPreview();
        await look(`Vorschau ${v}`);
        if (!document.querySelector('.pg')) out.push(`Vorschau ${v}: keine Seite`);
        for (const g of OPTS[k]) {
          if (GROUPS[g].when && !GROUPS[g].when(k, printOptions(k))) continue;
          await openGroup(g, k);
          if (!$('#dlg').open) { out.push(`${k}/${g}: kein Dialog`); continue; }
          for (let i = 0; i < 60; i++) { const c = $('#dlg').querySelectorAll('input[type=checkbox],input[type=radio]')[i]; if (!c) break; c.click(); await warte(0); if (!$('#dlg').open) break; }
          await look(`${k}/${g}`);
          if ($('#dlg').open) $('#dlg').close();
        }
      }
      await go('family');
      return out;
    });
    assert.deepEqual(bad, []);
    await clean();
  });

  test('Eingaben auf der Familienseite landen in der Datei', { timeout: 120000 }, async (t) => {
    const { b, dir, clean, digest } = await start(t);
    const r = await b.run(async () => {
      await familyOf({ id: await id('Karl Muster') });
      const c = (await data()).couples(await id('Karl Muster'))[0];
      st.couple = c.id; await show();
      const datum = [...document.querySelectorAll('#view input')].find((e) => e.value === '3. März 1901');
      await setze(datum, '4.3.1901');
      const p = (await data()).p.get(await id('Karl Muster'));
      const ort = [...document.querySelectorAll('#view input')].find((e) => e.value === '4. März 1901');
      return [p.birth_date, !!ort, st.status.undo !== null];
    });
    assert.deepEqual(r, ['1901-03-04', true, true]);
    await clean();
    // Unsinn wird abgelehnt und nicht gespeichert.
    const q = await b.run(async () => { await setze([...document.querySelectorAll('#view input')].find((e) => e.value === '4. März 1901'), '31.2.1901'); const m = meldung(); await show(); return [m, (await data()).p.get(await id('Karl Muster')).birth_date]; });
    assert.match(q[0], /31|Datum/);
    assert.equal(q[1], '1901-03-04');
  });

  test('Stammbaum: Klick führt zur Familienseite, Ziehen und Zoomen nicht, zurück am selben Zweig', { timeout: 120000 }, async (t) => {
    const { b, clean, digest } = await start(t);
    const before = await digest();
    await b.run(async () => { await go('baum', await id('Uwe Muster')); st.zoom(1); });
    const blatt = (name) => b.run(async (n) => { const e = document.querySelector(`.baum g[data-id="${await id(n)}"]`); e.scrollIntoView({ block: 'center', inline: 'center' }); await warte(); const r = e.querySelector('text').getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; }, name);
    const maus = (type, x, y, buttons) => b.send('Input.dispatchMouseEvent', { type, x, y, button: 'left', buttons, clickCount: 1 });
    let [x, y] = await blatt('Uwe Muster');
    await maus('mousePressed', x, y, 1); await maus('mouseMoved', x - 30, y - 30, 1); await maus('mouseMoved', x - 60, y - 40, 1); await maus('mouseReleased', x - 60, y - 40, 0);
    assert.equal(await b.run('ruhe().then(() => st.view)'), 'baum');
    const zoom = await b.run("printOptions('baum').zoom");
    assert.notEqual(zoom, 'fit');
    [x, y] = await blatt('Eva Muster');
    await maus('mousePressed', x, y, 1); await maus('mouseReleased', x, y, 0);
    assert.deepEqual(await b.run("ruhe().then(async () => [st.view, st.person === await id('Eva Muster')])"), ['family', true]);
    assert.equal(await b.run("go('baum').then(() => printOptions('baum').zoom)"), zoom);
    // „Drucken“ zeigt erst die Vorschau.
    assert.deepEqual(await b.run('printNow().then(() => [st.view, st.preview])'), ['preview', 'baum']);
    assert.equal(await digest(), before);
    await clean();
  });

  test('Kinder: sortieren, verschieben, einfügen, abtrennen, anfügen, rückgängig', { timeout: 120000 }, async (t) => {
    const { b, dir, clean, digest } = await start(t);
    const kids = () => b.run(async () => { const d = await data(); return d.children(d.c.get(st.couple)).map((i) => d.p.get(i).name); });
    assert.deepEqual(await kids(), ['Otto Muster', 'Eva Muster']);
    await b.run("menu('Personen', 'Kinder sortieren')"); await b.run('meldung()');
    assert.deepEqual(await kids(), ['Eva Muster', 'Otto Muster']);
    await b.run(async () => { st.person = await id('Eva Muster'); await menu('Personen', 'Kind verschieben'); const s = $('#dlg select'); await setze(s, s.options[s.options.length - 1].value); await knopf('OK'); });
    assert.deepEqual(await kids(), ['Otto Muster', 'Eva Muster']);
    await b.run(async () => { st.person = await id('Eva Muster'); await menu('Personen', 'Kind einfügen'); $('#ask').value = 'Neu Muster'; await knopf('OK'); });
    assert.deepEqual(await kids(), ['Otto Muster', 'Neu Muster', 'Eva Muster']);
    await b.run(async () => { st.person = await id('Neu Muster'); await menu('Personen', 'Kind abtrennen'); await knopf('Abtrennen'); });
    assert.deepEqual(await kids(), ['Otto Muster', 'Eva Muster']);
    await b.run(async () => { await menu('Personen', 'Kind anfügen'); await waehle('Neu'); await knopf('Anfügen'); });
    assert.deepEqual(await kids(), ['Otto Muster', 'Eva Muster', 'Neu Muster']);
    for (let i = 0; i < 5; i++) { await b.run("menu('Bearbeiten', 'Rückgängig')"); await b.run('meldung()'); }
    assert.deepEqual(await kids(), ['Otto Muster', 'Eva Muster']);
    assert.equal(await b.run("id('Neu Muster')") ?? null, null);
    await clean();
  });

  test('Quelle, Notiz und Fakten zur Heirat', { timeout: 120000 }, async (t) => {
    const { b, dir, clean, digest } = await start(t);
    const r = await b.run(async () => {
      const [name] = [...document.querySelectorAll('#view input')].filter((e) => e.value === 'Karl Muster');
      name.focus(); await menu('Ansicht', 'Quelle'); (await bis(() => $('#quelle'), 'Quelle')).value = 'Kirchenbuch Seite 3'; await knopf('OK');
      await menu('Ansicht', 'Mehr zur Heirat');
      await setze($('#c_other_place'), 'Rathaus');
      await setze($('#c_reference_no'), 'E 12');
      await knopf('Notizen');
      await setze(feld('Neue Notiz'), 'Schöne Feier');
      $('#dlg').close(); await ruhe();
      const d = await data(), c = d.c.get(st.couple);
      return [d.src(await id('Karl Muster'), 'name'), c.other_place, c.reference_no, d.t.note.find((n) => n.couple_id === c.id)?.text, !!document.querySelector('input.quelle')];
    });
    assert.deepEqual(r, ['Kirchenbuch Seite 3', 'Rathaus', 'E 12', 'Schöne Feier', true]);
    await clean();
  });

  test('Bilder: zur Person und zur Heirat, Reihenfolge, Vorzug, Löschen', { timeout: 120000 }, async (t) => {
    const { b, dir, clean, digest } = await start(t);
    const r = await b.run(async (png) => {
      const put = async () => { await insertMedia(true); const f = document.querySelector('#datei'), t = new DataTransfer(); for (const n of ['eins.png', 'zwei.png']) t.items.add(new File([Uint8Array.from(atob(png), (c) => c.charCodeAt(0))], n, { type: 'image/png' })); f.files = t.files; f.dispatchEvent(new Event('change')); await bis(() => /eingefügt/.test($('#toast').textContent) && !$('#toast').hidden, 'Einfügen'); meldung(); };
      const p = await id('Karl Muster'), c = st.couple;
      await album({ person: p }); await put();
      await album({ couple: c }); await put();
      let d = await data(); const zahl = [d.media.get(p).length, d.mediaC.get(c).length];
      await knopf('►', document.querySelector('figure'));
      d = await data(); const folge = albumMedia(d).map((m) => m.title);
      await knopf('Mehr...', document.querySelector('figure'));
      await setze([...$('#dlg').querySelectorAll('label.chk')].find((x) => /Familienblätter/.test(x.textContent)).querySelector('input'));
      d = await data(); const vorzug = d.t.media.filter((m) => m.for_sheet).map((m) => m.title);
      await knopf('Bild/Objekt löschen'); await knopf('Löschen');
      return [...zahl, folge, vorzug, albumMedia(await data()).length];
    }, PNG);
    assert.deepEqual(r, [2, 2, ['zwei', 'eins'], ['zwei'], 1]);
    await clean();
  });

  test('Suchen, Fehler suchen, Verbinden', { timeout: 120000 }, async (t) => {
    const { b, dir, clean, digest } = await start(t);
    const r = await b.run(async () => {
      await go('family');
      await menu('Bearbeiten', 'Nach Person suchen');
      await bis(() => $('#find input'), 'Suchleiste'); $('#find input').value = 'Muster';
      await knopf('Weitersuchen', $('#find')); const eins = $('#find').textContent.match(/\d+ von \d+/)?.[0];
      await knopf('Weitersuchen', $('#find')); const zwei = $('#find').textContent.match(/\d+ von \d+/)?.[0];
      await knopf('Abbrechen', $('#find'));
      await menu('Bearbeiten', 'Fehler suchen'); await knopf('OK'); const fehler = $('#dlg').textContent; $('#dlg').close(); await ruhe();
      const vorher = (await data()).p.size;
      await menu('Personen', 'Doppelt vorhandene'); await bis(() => /Bericht/.test($('#dlg').textContent), 'Bericht');
      await knopf('1 übereinstimmende'); await knopf('Verbinden'); await bis(() => /1 Paare wurden verbunden/.test($('#dlg').textContent), 'Verbunden');
      $('#dlg').close(); await ruhe();
      return [eins, zwei, /Fehler suchen/.test(fehler), vorher - (await data()).p.size, (await data()).parents(await id('Uwe Muster')).father === await id('Otto Muster')];
    });
    assert.deepEqual(r, ['1 von 5', '2 von 5', true, 1, true]);
    await clean();
  });

  test('Kind mit Eltern anfügen: Geschwister und Beziehung wie im alten Programm; zweistelliges Jahr', { timeout: 120000 }, async (t) => {
    const { b, clean } = await start(t);
    const r = await b.run(async () => {
      const otto = await id('Otto Muster'), eva = await id('Eva Muster'), alt = st.couple;
      const neu = await act('add_partner', { person: await act('add_person', { name: 'Paul Pflege', sex: 'M' }), name: 'Pia Pflege' });
      st.couple = neu; await go('family');
      await menu('Personen', 'Kind anfügen'); await waehle('Otto');
      const frage = $('#dlg').textContent, vor = document.activeElement.textContent, wahl = [...$('#dlg').querySelectorAll('select')].map((s) => s.value);
      const haken = $('#dlg input[type=checkbox]'); haken.click();
      await setze($('#dlg select'), 'Pflege'); await knopf('Anfügen');
      const d = await data(), l = d.t.child.filter((c) => c.couple_id === neu).map((c) => [c.person_id === otto ? 'Otto' : c.person_id === eva ? 'Eva' : '?', c.father_relation, c.mother_relation]);
      return { frage: frage.includes('Geschwister') && frage.includes('Beziehung zu Paul Pflege'), vor, wahl, l, bleibt: d.children(d.c.get(alt)).length };
    });
    assert.deepEqual(r, { frage: true, vor: 'Abbrechen', wahl: ['Stief', 'Stief'], l: [['Otto', 'Pflege', 'Stief'], ['Eva', 'Pflege', 'Stief']], bleibt: 2 });
    const j = await b.run(async () => {
      const lauf = async (text, was) => { const p = fullYear(text).catch((e) => `!${e}`); const s = $('#jahrwahl'); if (!s) return p; const l = [...s.options].map((x) => x.value); if (was) s.value = was; [...$('#jahr').querySelectorAll('button')].find((x) => x.textContent === (was ? 'OK' : 'Abbrechen')).click(); return [l.slice(0, 2), await p]; };
      const n = new Date().getFullYear(), y = String((n - 2) % 100).padStart(2, '0');
      return [(await lauf(`5.3.${y}`, String(n - 102)))[1] === `5.3.${n - 102}`, (await lauf('um 3. Mai 99', '1899'))[1], (await lauf('3 mai 99'))[1][0], await lauf('5.3.1731/32'), await lauf('18. November'), await lauf('1924')];
    });
    assert.deepEqual(j, [true, 'um 3. Mai 1899', '!', '5.3.1731/32', '18. November', '1924']);
    await clean();
  });

  test('Ehepartner und Eltern: weitere anlegen, bevorzugen, abtrennen', { timeout: 120000 }, async (t) => {
    const { b, dir, clean, digest } = await start(t);
    const r = await b.run(async () => {
      const otto = await id('Otto Muster');
      await otherSpouses(otto); await knopf('Neuen Ehepartner'); $('#ask').value = 'Zweite Frau'; await knopf('OK');
      const d = await data(), zahl = d.couples(otto).length;
      await otherSpouses(otto); const box = $('#dlg select'); box.value = d.couples(otto)[1].id; await knopf('Hervorgehobener');
      const vorn = (await data()).name((await data()).p.get((await data()).partner((await data()).couples(otto)[0], otto)));
      $('#dlg').close();
      const uwe = await id('Uwe Muster');
      await newParents(uwe); await knopf('OK');
      const eltern = (await data()).up.get(uwe).length;
      const db = await data(); st.couple = db.couples(otto).find((c) => db.p.get(db.partner(c, otto)).name === 'Zweite Frau').id;
      await go('family'); st.person = await id('Zweite Frau');
      await menu('Personen', 'Ehepartner abtrennen'); await knopf('Abtrennen');
      return [zahl, vorn, eltern, (await data()).couples(await id('Zweite Frau')).length];
    });
    assert.deepEqual(r, [2, 'Zweite Frau', 2, 0]);
    await clean();
  });

  test('Einstellungen aus der alten Datei gelten, eigene gehen vor; fehlender Partner bleibt grau', { timeout: 120000 }, async (t) => {
    const { b, clean } = await start(t);
    const r = await b.run(async () => {
      await act('set_setting', { key: 'druck_odt', value: JSON.stringify({ foot: 'Erstellt von Anton', footBox: true, gens: 2, fonts: { title: { s: 20 } } }) });
      await familyOf({ id: await id('Karl Muster') }); await go('odt');
      const o = printOptions('odt'), fuss = $('#view .boxed').textContent;
      saveOptions('odt', { ...o, foot: 'Eigene' }); await go('odt');
      const eigen = $('#view .boxed').textContent;
      await act('set_setting', { key: 'druck_odt', value: 'kaputt' }); await go('odt');
      await familyOf({ id: await id('Karl Muster') }); const c = st.couple;
      const allein = await call('family', { id: c });
      return [o.gens, o.fonts.title.s, o.fonts.name.s, fuss, eigen, store.get(`letzte_${st.status.path || st.status.file}`) === String(c), document.querySelectorAll('.kasten i').length, document.querySelectorAll('.reiter button').length, document.querySelectorAll('.kids .k').length >= 4, !!allein];
    });
    assert.deepEqual(r, [2, 20, 8, 'Erstellt von Anton', 'Eigene', true, 2, 6, true, true]);
    await clean();
  });

  test('Personenauswahl der alten Datei gilt, bis eine eigene getroffen ist', { timeout: 120000 }, async (t) => {
    const { b, clean } = await start(t);
    const r = await b.run(async () => {
      const k = await id('Karl Muster'), leer = group().length;
      await act('set_setting', { key: 'gruppe', value: JSON.stringify([k]) }); await go('odt');
      const alt = group();
      store.set(groupKey(), '[]'); const eigen = group().length;
      store.set(groupKey(), 'kaputt'); await act('set_setting', { key: 'gruppe', value: '{' }); await go('odt');
      return [leer, alt[0] === k && alt.length, eigen, group().length];
    });
    assert.deepEqual(r, [0, 1, 0, 0]);
    await clean();
  });

  test('Medizinisch und Notizen, solange noch kein Name eingetragen ist', { timeout: 120000 }, async (t) => {
    const { b, clean } = await start(t);
    await b.run("localStorage.removeItem('user')");
    await b.run(async () => { await more(await id('Karl Muster'), 'Notizen'); });
    // Echte Tasten und Klicks: Nur sie lösen aus, was der Browser danach noch von selbst tut.
    const klick = async (sel, text = '') => { const [x, y] = await b.run((s, w) => { const q = [...document.querySelectorAll(s)].find((e) => e.textContent.startsWith(w)).getBoundingClientRect(); return [q.x + q.width / 2, q.y + q.height / 2]; }, sel, text); for (const type of ['mousePressed', 'mouseReleased']) await b.send('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount: 1 }); await b.run('warte(400)'); };
    const lage = () => b.run("[$('#dlg').open, $('#dlg header').firstChild.textContent, meldung()]");
    await klick('#dlg textarea'); await b.type('Alte Notiz');
    await klick('#dlg .f button', 'Schließen');
    assert.deepEqual(await lage(), [true, 'Wer arbeitet gerade?', '']);
    await klick('#dlg .f button', 'OK');
    assert.deepEqual(await lage(), [true, 'Wer arbeitet gerade?', 'Bitte zuerst etwas eintragen.']);
    await klick('#dlg .f button', 'Abbrechen');
    const [offen, titel, text] = await lage();
    assert.deepEqual([offen, titel, /Nicht gespeichert/.test(text), await b.run("feld('Neue Notiz').value")], [true, 'Mehr zu Karl Muster', true, 'Alte Notiz']);
    await klick('#dlg textarea'); await b.type('!');
    await klick('#dlg [role=tab]', 'Mediz. Info');
    await b.type('Eva'); await b.key('Enter'); await b.run('ruhe()');
    assert.deepEqual(await lage(), [true, 'Mehr zu Karl Muster', '']);
    const notiz = await b.run('data().then((d) => d.t.note.map((n) => n.text))');
    assert.deepEqual([notiz.length, notiz[0].replace('!', '')], [1, 'Alte Notiz']);
    const r = await b.run(async () => {
      const k = await id('Karl Muster');
      await act('set_field', { table: 'person', id: k, field: 'height_cm', old: '', new: '17800' });
      await more(k, 'Medizinisch');
      const alt = [$('#m_height_cm').value, /178 m/.test($('#dlg').textContent)];
      await setze($('#m_weight_g'), '72,5');
      const p = (await data()).p.get(k), gut = [p.height_cm, p.weight_g, $('#m_weight_g').value];
      await setze($('#m_height_cm'), 'riesig');
      return [alt, gut, /Zentimetern/.test(meldung()), (await data()).p.get(k).height_cm];
    });
    assert.deepEqual(r, [['178', true], ['17800', '72500', '72,5'], true, '17800']);
    await clean();
  });

  test('Ein Dialog, der die Frage nach dem Namen verdrängt, hält das Programm nicht an', { timeout: 120000 }, async (t) => {
    const { b, clean } = await start(t);
    const r = await b.run(async () => {
      localStorage.removeItem('user');
      const k = await id('Karl Muster');
      await more(k, 'Notizen');
      const e = feld('Neue Notiz'); e.value = 'Text'; e.dispatchEvent(new Event('change', { bubbles: true }));
      await bis(() => /Wer arbeitet/.test($('#dlg').textContent), 'Namensfrage');
      confirmBox('Dazwischen', 'Kommt ungefragt', 'Ja');
      await warte(200);
      $('#dlg').close();
      const lebt = await Promise.race([more(k, 'Fakten').then(() => 'lebt'), warte(3000).then(() => 'hängt')]);
      meldung();
      return [lebt, $('#dlg').open];
    });
    assert.deepEqual(r, ['lebt', true]);
    await clean();
  });

  test('Reiter in „Mehr“ bleiben beim Umschalten an derselben Stelle', { timeout: 120000 }, async (t) => {
    const { b, clean } = await start(t);
    const r = await b.run(async () => {
      const orte = [];
      for (const tab of ['Fakten', 'Adresse', 'Medizinisch', 'Abstammung', 'Notizen']) {
        await more(await id('Karl Muster'), tab);
        orte.push([...document.querySelectorAll('#dlg .tabs button')].map((e) => { const q = e.getBoundingClientRect(); return [Math.round(q.x), Math.round(q.y)].join(); }).join(' '));
      }
      return orte;
    });
    assert.equal(new Set(r).size, 1, r.join('\n'));
    await clean();
  });

  test('Voreinstellungen wirken sofort und stehen in der Datei', { timeout: 120000 }, async (t) => {
    const { b, dir, clean, digest } = await start(t);
    const r = await b.run(async () => {
      await menu('Voreinst.', 'Feldnamen'); const f = [...$('#dlg').querySelectorAll('input')].find((e) => e.value === 'Ehemann'); await setze(f, 'Gatte'); await knopf('OK');
      await familyOf({ id: await id('Karl Muster') });
      const name = /Gatte:/.test($('#view').textContent);
      await menu('Voreinst.', 'Daten und Maße'); await setze([...$('#dlg').querySelectorAll('input[type=radio]')][1]); await knopf('OK');
      const datum = [...document.querySelectorAll('#view input')].some((e) => e.value === 'März 3, 1901');
      const feld1 = [...document.querySelectorAll('#view input')].find((e) => e.value === 'März 3, 1901'); await setze(feld1, 'März 5, 1901');
      return [name, datum, (await data()).p.get(await id('Karl Muster')).birth_date, st.status.settings.husband];
    });
    assert.deepEqual(r, [true, true, '1901-03-05', 'Gatte']);
    await clean();
  });

  test('Ausfuhr, Kopie, Anhängen; alle Dateien sind danach in Ordnung', { timeout: 120000 }, async (t) => {
    const { b, dir, clean, digest } = await start(t);
    const r = await b.run(async (d) => {
      const n = (await data()).p.size;
      const aus = async (format, datei) => { await menu('Datei', 'Familiendatei kopieren'); await setze([...$('#dlg').querySelectorAll('input[type=radio]')].at(format)); await knopf('OK'); $('#ask').value = datei; await knopf('OK'); await bis(() => /geschrieben/.test($('#dlg').textContent), datei); $('#dlg').close(); await ruhe(); };
      await aus(-3, `${d}/kopie.stammbaum`); await aus(-2, `${d}/aus.ged`);
      await menu('Datei', 'Datei anhängen'); $('#ask').value = `${d}/aus.ged`; await knopf('OK'); await knopf('Anhängen'); await bis(() => /angehängt/.test($('#dlg').textContent), 'Anhängen');
      $('#dlg').close(); await ruhe();
      const m = (await data()).p.size;
      await undo(); meldung(); await ruhe();
      return [m === 2 * n, (await data()).p.size === n];
    }, dir);
    assert.deepEqual(r, [true, true]);
    assert.match(digest(), /in Ordnung/);
    assert.match(execFileSync(bin, ['pruefen', path.join(dir, 'kopie.stammbaum')], { encoding: 'utf8' }), /in Ordnung/);
    await clean();
  });

  test('Stapeldruck und Druck erzeugen Seiten', { timeout: 120000 }, async (t) => {
    const { b, dir, clean, digest } = await start(t);
    const r = await b.run(async () => { window.seiten = 0; window.print = () => { window.seiten = document.querySelectorAll('.pg').length; }; await go('anc', await id('Uwe Muster')); await printNow(); const eins = seiten; await menu('Datei', 'Stapeldrucken'); return [eins, $('#dlg').open]; });
    assert.equal(r[1], true);
    assert.ok(r[0] >= 1);
    await b.run("$('#dlg').close()");
    await clean();
  });

  test('Reiter rechts wie im alten Programm: ohne Zwischenfenster, neue Seite erst beim Eintragen gespeichert', { timeout: 120000 }, async (t) => {
    const { b, clean, digest } = await start(t);
    const r = await b.run(async () => {
      const out = {}, paare = async () => (await data()).c.size;
      const reiter = async (label) => { const k = document.querySelector(`.reiter [aria-label="${label}"]`); if (!k || k.disabled) throw new Error(`Reiter ${label} fehlt`); k.click(); await ruhe(); if ($('#dlg').open) throw new Error(`Fenster bei ${label}: ${$('#dlg').textContent}`); };
      const seite = () => ['Ehemann: Name', 'Ehefrau: Name', 'Kind 1 Name', 'Kind 2 Name'].map((l) => document.querySelector(`[aria-label="${l}"]`)?.value ?? null);
      const vorher = await paare(), schritt = st.status.undo;
      await familyOf({ id: await id('Karl Muster') });
      await reiter('Familie von Otto Muster'); out.kind = seite();
      await reiter('Eltern von Otto Muster'); out.eltern = seite();
      // Kind ohne Partner: neue Seite, Heirat noch gesperrt.
      await reiter('Familie von Eva Muster'); out.neu = seite(); out.heirat = !!document.querySelector('[aria-label="Heiratsdatum"]');
      await reiter('Eltern von Eva Muster'); out.zurueck = seite();
      // Ohne Eltern: neue Seite mit der Person als Kind.
      await reiter('Eltern von Karl Muster'); out.ohne = seite();
      out.nurAngesehen = [await paare() - vorher, JSON.stringify(st.status.undo) === JSON.stringify(schritt)];
      await setze(feld('Ehefrau: Name'), 'Olga Alt'); out.mutter = [seite(), await paare() - vorher];
      await familyOf({ id: await id('Eva Muster') });
      await setze(feld('Ehemann: Name'), 'Emil Neu'); out.mann = [seite(), await paare() - vorher, st.couple !== null];
      // Rückgängig nimmt Paar und Person in einem Schritt zurück, die Seite bleibt bei der Person.
      await undo(); await ruhe(); meldung(); out.undo = [seite(), await paare() - vorher, await id('Emil Neu')];
      await setze(feld('Neues Kind Name'), 'Ute Muster'); out.allein = [seite(), await paare() - vorher];
      out.tab = [...document.querySelectorAll('.fam button')].filter((k) => k.tabIndex !== -1 && !k.disabled).map((k) => k.outerHTML);
      return out;
    });
    const eltern = ['Karl Muster', 'Lia Probe', 'Otto Muster', 'Eva Muster'];
    assert.deepEqual(r, {
      kind: ['Otto Muster', 'Ina Beispiel', 'Uwe Muster', null], eltern, neu: ['', 'Eva Muster', null, null], heirat: false, zurueck: eltern, ohne: ['', '', 'Karl Muster', null], nurAngesehen: [0, true],
      mutter: [['', 'Olga Alt', 'Karl Muster', null], 1], mann: [['Emil Neu', 'Eva Muster', null, null], 2, true], undo: [['', 'Eva Muster', null, null], 1, null], allein: [['', 'Eva Muster', 'Ute Muster', null], 2], tab: [],
    });
    await clean();
    digest();
  });

  test('Neues Kind: Nachname des Vaters, Geschlecht nur bei eindeutigem Vornamen, Fußzeile', { timeout: 120000 }, async (t) => {
    const { b, clean, digest } = await start(t);
    const tippe = async (text, taste) => { for (const c of text) await b.send('Input.insertText', { text: c }); if (taste) { for (const type of ['rawKeyDown', 'keyUp']) await b.send('Input.dispatchKeyEvent', { type, key: taste, code: taste, windowsVirtualKeyCode: { Tab: 9, Delete: 46, Enter: 13 }[taste] }); await new Promise((r) => setTimeout(r, 700)); } };
    const jetzt = () => b.run(async () => { await ruhe(); return [document.activeElement.getAttribute('aria-label'), document.activeElement.value, [...document.querySelectorAll('#fuss span')].map((s) => s.textContent)]; });
    const frei = () => b.run(async () => { feld('Neues Kind Name').focus(); });
    const out = await b.run(async () => {
      const karl = await id('Karl Muster');
      await familyOf({ id: karl }); feld('Ehemann: Name').focus(); await ruhe();
      const f = () => [...document.querySelectorAll('#fuss span')].map((s) => s.textContent), l = [f()];
      feld('Kind 1 Name').focus(); l.push(f()); feld('Heiratsdatum').focus(); l.push(f());
      await familyOf({ id: await id('Otto Muster') }); feld('Ehemann: Name').focus(); l.push(f());
      await familyOf({ id: karl });
      // Otto kommt danach zweimal vor, beide männlich.
      await act('add_person', { name: 'Otto Probe', sex: 'M' }); await go('family');
      return l;
    });
    assert.deepEqual(out, [['Eltern: ', 'Kinder: 2', 'Ehepartner: 1'], ['Ehepartner: Ina Beispiel', 'Kinder: 1', 'Ehepartner: 1'], ['', 'Kinder: 2', ''], ['Eltern: Lia Probe und Karl Muster', 'Kinder: 1', 'Ehepartner: 1']]);
    await frei(); await tippe('Otto');
    assert.deepEqual((await jetzt()).slice(0, 2), ['Neues Kind Name', 'Otto Muster']);
    await tippe('', 'Tab');
    assert.deepEqual(await jetzt(), ['Kind 3 Geschlecht', 'M', ['Ehepartner: ', '', '']]);
    await frei(); await tippe('Zoe Marie', 'Tab');
    assert.deepEqual((await jetzt()).slice(0, 2), ['Kind 4 Geschlecht', '']);
    await frei(); await tippe('Hans Beispiel', 'Tab');
    await frei(); await tippe('Udo', 'Delete'); await tippe('', 'Enter');
    await frei(); await tippe('Ida Mu', 'Tab');
    assert.deepEqual(await b.run(async () => (await familyPage()).children.slice(2).map((k) => k.name + k.sex)), ['Otto MusterM', 'Zoe Marie Muster', 'Hans Beispiel', 'Udo', 'Ida Muster']);
    await clean();
    digest();
  });

  test('KI-Anbindung: ab Werk aus, Freigabe gilt sofort und nur für diese Datei', { timeout: 120000 }, async (t) => {
    const { b, dir, clean, digest } = await start(t);
    const config = path.join(dir, 'ki.json');
    const frage = () => { const l = execFileSync(bin, ['--mcp', config], { encoding: 'utf8', input: `${JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name: 'personen_suchen', arguments: { text: 'muster' } } })}\n` }); return JSON.parse(l).result; };
    const haken = (n, an) => b.run(async (i, on) => { const c = document.querySelectorAll('#dlg input[type=checkbox]')[i]; if (c.checked !== on) c.click(); await ruhe(); return document.querySelectorAll('#dlg input[type=checkbox]').length; }, n, an);
    assert.equal(frage().isError, true);
    await b.run(async () => { await menu('Voreinst.', 'KI-Anbindung'); });
    assert.equal(await b.run("document.querySelectorAll('#dlg input[type=checkbox]').length"), 1);
    assert.equal(await haken(0, true), 3);
    assert.equal(frage().isError, true);
    await b.run(async () => { await knopf('OK'); });
    const ohne = JSON.parse(frage().content[0].text).treffer;
    await b.run(async () => { await menu('Voreinst.', 'KI-Anbindung'); });
    await haken(1, true);
    const text = await b.run(async () => { await knopf('Verbinden...'); return $('#dlg').textContent; });
    assert.match(text, /--mcp/);
    const mit = JSON.parse(frage().content[0].text).treffer;
    assert.ok(mit > ohne, `${mit} ${ohne}`);
    await b.run(async () => { await knopf('Schließen'); await menu('Voreinst.', 'KI-Anbindung'); });
    await haken(0, false);
    await b.run(async () => { await knopf('OK'); meldung(); });
    assert.equal(frage().isError, true);
    await clean();
    digest();
  });

  test('Neue Familienseite: Menü „Personen“ und mehrere Elternpaare', { timeout: 120000 }, async (t) => {
    const { b, clean, digest } = await start(t);
    const r = await b.run(async () => {
      const eva = await id('Eva Muster'), karl = await id('Karl Muster'), out = [];
      await familyOf({ id: eva });
      await childAction('detach').catch((e) => out.push(/noch nichts gespeichert/.test(e)));
      await menu('Personen', 'Ehepartner anfügen'); await waehle('Beispiel, Ina'); await knopf('Anfügen');
      out.push((await data()).couples(eva).length);
      await parentsPage(karl); await menu('Personen', 'Kind anfügen'); await waehle('Beispiel, Ina'); await knopf('Anfügen');
      out.push((await familyPage()).children.map((k) => k.name));
      // Zwei Elternpaare: Der Reiter geht zum bevorzugten, „Andere Eltern“ zeigt die Auswahl.
      const uwe = await id('Uwe Muster'), erste = (await data()).up.get(uwe)[0].couple_id;
      await newParents(uwe); await knopf('OK');
      await parentsPage(uwe); out.push(st.couple === erste, $('#dlg').open);
      st.person = uwe; await menu('Personen', 'Andere Eltern'); out.push($('#dlg header').firstChild.textContent); $('#dlg').close();
      return out;
    });
    assert.deepEqual(r, [true, 1, ['Karl Muster', 'Ina Beispiel'], true, false, 'Eltern von Uwe Muster']);
    await clean();
    digest();
  });

  test('Tastatur wie im alten Programm', { timeout: 120000 }, async (t) => {
    const { b, clean } = await start(t);
    const key = async (k, vk, modifiers = 0) => { for (const type of ['rawKeyDown', 'keyUp']) await b.send('Input.dispatchKeyEvent', { type, key: k, windowsVirtualKeyCode: vk, modifiers }); await b.run('ruhe()'); };
    const title = () => b.run("$('#dlg').open ? $('#dlg header').firstChild.textContent : ''");
    const [ALT, CTRL] = [1, 2];
    for (const [k, vk, m, want] of [['F2', 113, 0, 'Personenindex'], ['F1', 112, 0, 'Hilfe'], ['F1', 112, ALT, 'Familiendateistatus']]) {
      await key(k, vk, m);
      assert.equal(await title(), want);
      await key('Escape', 27);
      assert.equal(await title(), '');
    }
    await key('s', 83, CTRL);
    assert.equal(await b.run("$('#find').hidden"), false);
    await key('Escape', 27);
    assert.equal(await b.run("$('#find').hidden"), true);
    await key('F2', 113);
    await b.type('Beispiel');
    await b.run('ruhe()');
    await b.key('Enter');
    await b.run('ruhe()');
    assert.equal(await b.run("(async () => (await data()).p.get(st.person).name)()"), 'Ina Beispiel');
    // Nochmal „Vorschau“ darf nicht drucken.
    assert.equal(await b.run("(async () => { let n = 0; window.print = () => { n++; }; await openPreview(); await openPreview(); return n; })()"), 0);
    await clean();
  });

  for (const view of ['family', 'neu', 'anc', 'list', 'cal', 'album']) test(`Alle Menüpunkte lassen sich öffnen: ${view}`, { timeout: 120000 }, async (t) => {
    const { b, dir, clean, digest } = await start(t);
    const bad = await b.run(async (v) => {
      const eva = await id('Eva Muster'), zeige = () => (v === 'album' ? album({ person: st.person }) : v === 'neu' ? familyOf({ id: eva }) : go(v, st.person));
      const out = [], never = /^(Beenden|Neue Familiendatei|Ausschneiden|Kopieren|Einfügen|Rückgängig|Familiendatei öffnen|Alte Familien|Aus GEDCOM|.*drucken|Nicht verwandte)/;
      {
        await zeige();
        for (const [kopf, items] of MENU()) for (const i of items) {
          if (!i || i[3] || never.test(i[0])) continue;
          await zeige();
          let e = ''; try { await Promise.race([i[1](), warte(150)]); } catch (x) { e = x?.stack || String(x); }
          await warte(20);
          if (/TypeError|ReferenceError|undefined|\[object/.test(e + $('#dlg').textContent + meldung())) out.push(`${v} ${kopf}/${i[0]}: ${e}`);
          if ($('#dlg').open) $('#dlg').close();
          await warte(20); document.querySelector('#datei')?.remove(); if ($('#dlg').open) $('#dlg').close();
        }
      }
      return out;
    }, view);
    assert.deepEqual(bad, []);
    assert.deepEqual(b.errors, []);
    assert.match(digest(), /in Ordnung/);
  });
  test('Namensfrage aus „Mehr“ heraus: Eingabe bleibt, der Dialog steht danach wieder da', async (t) => {
    const { b, clean } = await start(t);
    const r = await b.run(async () => {
      localStorage.removeItem('user');
      const k = await id('Karl Muster');
      more(k);
      const f = await bis(() => document.querySelector('[aria-label="Fakt 1 Bemerkung"]'), 'Mehr');
      f.value = 'Probe äöü'; f.dispatchEvent(new Event('change', { bubbles: true }));
      const q = await bis(() => $('#ask'), 'Namensfrage');
      q.value = 'Neu'; await knopf('OK');
      const wieder = $('#dlg').open && $('#dlg header').textContent;
      await knopf('Schließen');
      return [wieder, $('#dlg').open, JSON.stringify((await call('person', { id: k }))).includes('Probe äöü'), localStorage.getItem('user')];
    });
    assert.match(r[0], /Mehr zu Karl Muster/);
    assert.deepEqual(r.slice(1), [false, true, 'Neu']);
    await clean();
  });
  test('Update: Hinweis, Überspringen, Fehler beim Einspielen lässt die Datei offen', { timeout: 120000 }, async (t) => {
    const { b, url, arm, clean, digest } = await start(t);
    // Stellt die Hülle des Programms nach; alles andere geht an den echten Kern.
    await b.send('Page.addScriptToEvaluateOnNewDocument', { source: `window.neu = { version: '9.9.9', current: '0.1.0', notes: 'Zeile eins' };
      window.__TAURI__ = { app: { getVersion: async () => '0.1.0' }, core: { Channel: class {}, invoke: async (cmd, args) => {
        if (cmd === 'update_check') return window.neu;
        if (cmd === 'update_install') { args.progress.onmessage(100); window.balken = document.querySelector('#dlg progress').value; window.zu = true; throw 'Signatur falsch'; }
        if (args.cmd === 'open') window.zu = false;
        const r = await (await fetch('/call', { method: 'POST', body: JSON.stringify(args) })).json();
        if (r.err) throw r.err;
        return args.cmd === 'status' && window.zu ? { ...r.ok, open: false } : r.ok; } } };` });
    await b.go(url); await arm();
    const r = await b.run(async () => {
      const n = await bis(() => !$('#hinweis').hidden && $('#hinweis'), 'Hinweis'), out = [n.textContent];
      await knopf('Ansehen', n);
      out.push($('#dlg').textContent.includes('Zeile eins'));
      await knopf('Jetzt installieren');
      const m = await bis(() => meldung(), 'Meldung');
      out.push(m, window.balken, $('#dlg').open, (await call('status', { user: '' })).open);
      await menu('?', 'Nach Updates suchen'); await knopf('Diese Version überspringen');
      await findUpdate(false); out.push($('#hinweis').hidden);
      window.neu = null; await menu('?', 'Nach Updates suchen'); out.push(meldung());
      return out;
    });
    assert.match(r[0], /Version 9\.9\.9/);
    assert.deepEqual(r.slice(1), [true, 'Signatur falsch', 100, false, true, true, 'Du hast die neueste Version.']);
    await clean();
    assert.match(digest(), /in Ordnung/);
  });
});
