'use strict';
// Bedient das laufende, installierte Programm über die Fernsteuerung seiner Webansicht (Windows: WebView2).
// Aufruf: node release/bedienen.js <Port>. Das Programm muss mit einer Musterdatei offen sein.
const port = process.argv[2];
const ende = setTimeout(() => { console.error('Das Programm antwortet nicht mehr.'); process.exit(1); }, 90000);
const pause = (n) => new Promise((r) => setTimeout(r, n));
(async () => {
  let seite;
  for (let i = 0; i < 40 && !seite; i++) { seite = await fetch(`http://127.0.0.1:${port}/json`).then((r) => r.json()).then((l) => l.find((x) => x.type === 'page')).catch(() => null); if (!seite) await pause(500); }
  if (!seite) throw new Error('Webansicht nicht erreichbar');
  const s = new WebSocket(seite.webSocketDebuggerUrl), offen = new Map();
  let n = 0;
  await new Promise((r) => s.addEventListener('open', r));
  s.addEventListener('message', (e) => { const m = JSON.parse(e.data); offen.get(m.id)?.(m); offen.delete(m.id); });
  const send = (method, params) => new Promise((ok, no) => { offen.set(++n, (m) => (m.error ? no(new Error(m.error.message)) : ok(m.result))); s.send(JSON.stringify({ id: n, method, params })); });
  const run = async (expression) => { const r = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true }); if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text); return r.result.value; };
  const klick = async (sel, text = '') => {
    const q = await run(`(() => { const e = [...document.querySelectorAll(${JSON.stringify(sel)})].find((x) => x.textContent.startsWith(${JSON.stringify(text)})); if (!e) return null; const r = e.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })()`);
    if (!q) throw new Error(`Nicht gefunden: ${sel} ${text}`);
    for (const type of ['mousePressed', 'mouseReleased']) await send('Input.dispatchMouseEvent', { type, x: q[0], y: q[1], button: 'left', clickCount: 1 });
    await pause(700);
  };
  const soll = async (was, expression) => { if (!(await run(expression))) throw new Error(`${was}: ${await run("document.querySelector('#dlg').innerText.slice(0, 300)")}`); console.log(`in Ordnung: ${was}`); };
  await run("localStorage.removeItem('user')");
  await run('(async () => { const d = await data(), p = [...d.p.values()].find((x) => !d.t.note.some((n) => n.person_id === x.id)); await familyOf({ id: p.id }); await more(p.id); })()');
  for (const [tab, feld] of [['Adresse', '#m_city'], ['Mediz. Info', '#m_height_cm'], ['Abst.', '#m_title'], ['Notizen', 'textarea']]) { await klick('#dlg [role=tab]', tab); await soll(`Reiter ${tab}`, `!!document.querySelector('#dlg ${feld}')`); }
  const vorher = await run('data().then((d) => d.t.note.length)');
  await klick('#dlg [aria-label="Neue Notiz"]');
  await send('Input.insertText', { text: 'Probe' });
  await klick('#dlg .f button', 'Schließen');
  await soll('Frage nach dem Namen', "/Wer arbeitet/.test(document.querySelector('#dlg').textContent)");
  await send('Input.insertText', { text: 'Test' });
  await klick('#dlg .f button', 'OK');
  await soll('Notiz gespeichert', `data().then((d) => d.t.note.length === ${vorher + 1})`);
  await klick('#dlg .f button', 'Schließen');
  await soll('Dialog geschlossen', "!document.querySelector('#dlg').open");
  await klick('#tools button', 'Index');
  await soll('Personenindex', "!!document.querySelector('#ixq')");
  await run("document.querySelector('#dlg').close()");
  clearTimeout(ende);
  process.exit(0);
})().catch((e) => { console.error(e); process.exit(1); });
