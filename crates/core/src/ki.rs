//! Anbindung für KI-Programme über MCP (Model Context Protocol), nur lesend.
//!
//! Die KI sieht nie die Familiendatei. Für jede Anfrage entsteht im Arbeitsspeicher eine bereinigte Kopie,
//! in der nur steht, was der Anwender freigegeben hat. Schreiben ist so auch bei Fehlern hier nicht möglich.

use crate::error::{Error, Result};
use crate::model::{plain_name, split_name};
use crate::{schema, store};
use rusqlite::hooks::{AuthAction, AuthContext, Authorization};
use rusqlite::limits::Limit;
use rusqlite::types::ValueRef;
use rusqlite::{params, Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Freigabe je Rechner, abgelegt im Datenordner des Programms. Gilt für genau eine Familiendatei.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default)]
pub struct Freigabe {
    pub an: bool,
    pub lebende: bool,
    pub notizen: bool,
    pub datei: PathBuf,
}

impl Freigabe {
    /// Fehlt die Datei oder ist sie unlesbar, ist nichts freigegeben.
    pub fn load(path: &Path) -> Self {
        std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let part = path.with_extension("teil");
        std::fs::write(&part, serde_json::to_vec_pretty(self).map_err(|e| Error::user(e.to_string()))?)?;
        Ok(std::fs::rename(part, path)?)
    }
}

/// Einstellungsdatei von Claude Desktop, sofern das Programm hier schon einmal gelaufen ist.
pub fn claude_config() -> Option<PathBuf> {
    let base = if cfg!(target_os = "macos") {
        PathBuf::from(std::env::var_os("HOME")?).join("Library/Application Support")
    } else {
        PathBuf::from(std::env::var_os("APPDATA")?)
    };
    let dir = base.join("Claude");
    dir.is_dir().then(|| dir.join("claude_desktop_config.json"))
}

/// Eintrag, mit dem ein KI-Programm dieses Programm startet.
pub fn entry(exe: &Path, config: &Path) -> Value {
    json!({ "command": exe, "args": ["--mcp", config] })
}

/// Trägt die Anbindung in die Einstellungen von Claude Desktop ein. Alles andere darin bleibt, vom alten Stand bleibt eine Kopie.
pub fn register(settings: &Path, entry: &Value) -> Result<()> {
    let old = match std::fs::read(settings) {
        Ok(b) => Some(b),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    let unclear = || {
        Error::user("Die Einstellungen von Claude haben einen unbekannten Aufbau. Es wurde nichts geändert; bitte den Eintrag von Hand einfügen.")
    };
    let mut v = match &old {
        Some(b) if !b.trim_ascii().is_empty() => serde_json::from_slice(b).map_err(|_| unclear())?,
        _ => json!({}),
    };
    let servers = v.as_object_mut().ok_or_else(unclear)?.entry("mcpServers").or_insert_with(|| json!({}));
    servers.as_object_mut().ok_or_else(unclear)?.insert("familienstammbaum".into(), entry.clone());
    if let Some(b) = old {
        std::fs::write(settings.with_extension("json.vor-familienstammbaum"), b)?;
    }
    let part = settings.with_extension("teil");
    std::fs::write(&part, serde_json::to_vec_pretty(&v).map_err(|e| Error::user(e.to_string()))?)?;
    Ok(std::fs::rename(part, settings)?)
}

const AUS: &str = "Die KI-Anbindung ist ausgeschaltet. Einschalten lässt sie sich im Programm Familienstammbaum im Menü „Voreinst.“ unter „KI-Anbindung...“.";
const VERBORGEN: &str = "Lebende Person";

const TABELLEN: &str = "
CREATE TABLE person(id INTEGER PRIMARY KEY, name TEXT, vornamen TEXT, nachname TEXT, spitzname TEXT, titel TEXT, geschlecht TEXT,
  geburt TEXT, geburt_jahr INTEGER, geburtsort TEXT, tod TEXT, tod_jahr INTEGER, sterbeort TEXT, todesursache TEXT, beruf TEXT,
  lebt INTEGER, verborgen INTEGER);
CREATE TABLE ehe(id INTEGER PRIMARY KEY, ehemann INTEGER, ehefrau INTEGER, status TEXT, beginn TEXT, beginn_jahr INTEGER, beginn_ort TEXT,
  ende TEXT, ende_ort TEXT, ende_art TEXT);
CREATE TABLE kind(ehe INTEGER, person INTEGER, reihenfolge INTEGER, beziehung_vater TEXT, beziehung_mutter TEXT, bevorzugt INTEGER);
CREATE TABLE ereignis(person INTEGER, art TEXT, datum TEXT, jahr INTEGER, text TEXT);
CREATE TABLE notiz(person INTEGER, ehe INTEGER, text TEXT);
CREATE TABLE quelle(person INTEGER, ehe INTEGER, feld TEXT, text TEXT);
CREATE VIEW elternteil AS
  SELECT k.person AS kind, e.ehemann AS elter, 'Vater' AS rolle, k.bevorzugt FROM kind k JOIN ehe e ON e.id = k.ehe WHERE e.ehemann IS NOT NULL
  UNION ALL
  SELECT k.person, e.ehefrau, 'Mutter', k.bevorzugt FROM kind k JOIN ehe e ON e.id = k.ehe WHERE e.ehefrau IS NOT NULL;
CREATE INDEX i1 ON ehe(ehemann); CREATE INDEX i2 ON ehe(ehefrau); CREATE INDEX i3 ON kind(ehe); CREATE INDEX i4 ON kind(person);
CREATE INDEX i5 ON ereignis(person); CREATE INDEX i6 ON notiz(person); CREATE INDEX i7 ON quelle(person);
";
const HINWEISE: &str = "Datumsangaben: JJJJ, JJJJ-MM oder JJJJ-MM-TT; ein ~ davor heißt ungefähr, < vor, > nach; 1700/1799 ist ein Zeitraum, ? unbekannt. \
Spalten mit _jahr enthalten nur das Jahr. Leere Angaben sind NULL: Sie fehlen in der Familiendatei, das ist kein Nachweis, dass es etwas nicht gab. \
Ein Kind kann mehrere Elternpaare haben (z. B. Adoption); kind.bevorzugt = 1 ist das übliche. „ehe“ steht für jede Verbindung, siehe status. \
Personen mit verborgen = 1 leben vermutlich noch und sind nicht freigegeben: Sie zählen mit, ihre Angaben fehlen. \
Adressen, Telefonnummern und medizinische Angaben sind nie enthalten. Mehrere Personen können gleich heißen; im Zweifel nachfragen.";

fn year(date: &str) -> Option<i32> {
    let digits: String = date.chars().skip_while(|c| !c.is_ascii_digit()).take(4).collect();
    digits.parse().ok().filter(|y| digits.len() == 4 && *y > 0)
}

/// Spätestes Jahr, in dem etwas mit dieser Angabe gewesen sein kann.
fn latest(date: &str) -> Option<i32> {
    if date.starts_with(['>', '?']) {
        return None;
    }
    let slack = if date.starts_with('~') { 5 } else { 0 };
    date.rsplit('/').next().and_then(year).or_else(|| year(date)).map(|y| y + slack)
}

struct Person {
    name: String,
    alias: String,
    title: String,
    sex: String,
    birth: String,
    birth_place: String,
    death: String,
    death_place: String,
    cause: String,
    work: String,
}

/// Bereinigte Kopie im Arbeitsspeicher.
pub struct Auszug {
    db: Connection,
    pub personen: usize,
    pub verborgen: usize,
}

impl Auszug {
    pub fn read(f: &Freigabe) -> Result<Self> {
        let year_now = store::now()[..4].parse().unwrap_or(2026);
        Self::read_in(f, year_now)
    }

    fn read_in(f: &Freigabe, year_now: i32) -> Result<Self> {
        let gone = || {
            Error::user(format!(
                "Die freigegebene Familiendatei {} lässt sich nicht lesen. Wurde sie verschoben?",
                f.datei.display()
            ))
        };
        if !store::is_family_file(&f.datei).map_err(|_| gone())? {
            return Err(gone());
        }
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let mut src = Connection::open_with_flags(&f.datei, flags)?;
        src.busy_timeout(Duration::from_secs(5))?;
        if store::version(&src)? != schema::VERSION {
            return Err(Error::user("Bitte die Familiendatei einmal im Programm Familienstammbaum öffnen, dann passt ihr Aufbau zu dieser Ausgabe."));
        }
        // Eine Transaktion: Alles stammt vom selben Stand, auch wenn im Programm gerade gespeichert wird.
        let src = src.transaction()?;

        let mut people = BTreeMap::new();
        let mut q = src.prepare("SELECT id, name, alias, title, sex, birth_date, birth_place, death_date, death_place, cause_of_death, occupation FROM person")?;
        let mut rows = q.query([])?;
        while let Some(r) = rows.next()? {
            let p = Person {
                name: r.get(1)?,
                alias: r.get(2)?,
                title: r.get(3)?,
                sex: r.get(4)?,
                birth: r.get(5)?,
                birth_place: r.get(6)?,
                death: r.get(7)?,
                death_place: r.get(8)?,
                cause: r.get(9)?,
                work: r.get(10)?,
            };
            people.insert(r.get::<_, i64>(0)?, p);
        }
        let living = living(&src, &people, year_now)?;
        let hidden: BTreeSet<i64> = if f.lebende { BTreeSet::new() } else { living.clone() };
        let shown = |p: Option<i64>| p.is_none_or(|p| !hidden.contains(&p));

        let mut db = Connection::open_in_memory()?;
        db.execute_batch(TABELLEN)?;
        let tx = db.transaction()?;
        let full = |s: &str| (!s.trim().is_empty()).then(|| s.trim().to_string());
        for (id, p) in &people {
            let lives = living.contains(id);
            if hidden.contains(id) {
                tx.execute(
                    "INSERT INTO person(id, name, lebt, verborgen) VALUES (?, ?, 1, 1)",
                    params![id, VERBORGEN],
                )?;
                continue;
            }
            let (given, family, _) = split_name(&p.name);
            tx.execute(
                "INSERT INTO person VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 0)",
                params![
                    id,
                    plain_name(&p.name),
                    full(&given),
                    full(&family),
                    full(&p.alias),
                    full(&p.title),
                    full(&p.sex),
                    full(&p.birth),
                    year(&p.birth),
                    full(&p.birth_place),
                    full(&p.death),
                    year(&p.death),
                    full(&p.death_place),
                    full(&p.cause),
                    full(&p.work),
                    lives
                ],
            )?;
        }

        let mut open_couples = BTreeSet::new();
        let mut q = src.prepare("SELECT id, partner1, partner2, start_status, start_date, start_place, end_date, end_place, end_status FROM couple")?;
        let mut rows = q.query([])?;
        while let Some(r) = rows.next()? {
            let (id, a, b): (i64, Option<i64>, Option<i64>) = (r.get(0)?, r.get(1)?, r.get(2)?);
            let open = shown(a) && shown(b);
            if open {
                open_couples.insert(id);
            }
            let text = |i: usize| -> Result<Option<String>> { Ok(full(&r.get::<_, String>(i)?).filter(|_| open)) };
            let start = text(4)?;
            tx.execute(
                "INSERT INTO ehe VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    id,
                    a,
                    b,
                    text(3)?,
                    start,
                    start.as_deref().and_then(year),
                    text(5)?,
                    text(6)?,
                    text(7)?,
                    text(8)?
                ],
            )?;
        }
        let mut q = src.prepare("SELECT couple_id, person_id, position, father_relation, mother_relation, preferred FROM child ORDER BY couple_id, position, id")?;
        let mut rows = q.query([])?;
        while let Some(r) = rows.next()? {
            let person: i64 = r.get(1)?;
            let text = |i: usize| -> Result<Option<String>> {
                Ok(full(&r.get::<_, String>(i)?).filter(|_| !hidden.contains(&person)))
            };
            tx.execute(
                "INSERT INTO kind VALUES (?, ?, ?, ?, ?, ?)",
                params![r.get::<_, i64>(0)?, person, r.get::<_, i64>(2)?, text(3)?, text(4)?, r.get::<_, i64>(5)?],
            )?;
        }
        let mut q = src.prepare("SELECT e.person_id, l.label, e.date, e.text FROM event e LEFT JOIN event_label l ON l.id = e.slot ORDER BY e.person_id, e.slot")?;
        let mut rows = q.query([])?;
        while let Some(r) = rows.next()? {
            let (person, label, date, text): (i64, Option<String>, String, String) =
                (r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?);
            if !hidden.contains(&person) {
                // Freitext kann auch Lebende nennen und zählt deshalb wie eine Notiz.
                let text = full(&text).filter(|_| f.notizen);
                tx.execute(
                    "INSERT INTO ereignis VALUES (?, ?, ?, ?, ?)",
                    params![person, label, full(&date), year(&date), text],
                )?;
            }
        }
        if f.notizen {
            for (from, to) in [
                (
                    "SELECT person_id, couple_id, text, '' FROM note",
                    "INSERT INTO notiz(person, ehe, text) SELECT ?1, ?2, ?3 WHERE ?4 IS NOT NULL",
                ),
                (
                    "SELECT person_id, couple_id, text, field FROM source",
                    "INSERT INTO quelle(person, ehe, text, feld) VALUES (?1, ?2, ?3, ?4)",
                ),
            ] {
                let mut q = src.prepare(from)?;
                let mut rows = q.query([])?;
                while let Some(r) = rows.next()? {
                    let (person, couple): (Option<i64>, Option<i64>) = (r.get(0)?, r.get(1)?);
                    if shown(person) && couple.is_none_or(|c| open_couples.contains(&c)) {
                        tx.execute(to, params![person, couple, r.get::<_, String>(2)?, r.get::<_, String>(3)?])?;
                    }
                }
            }
        }
        tx.commit()?;
        lock(&mut db)?;
        Ok(Self { db, personen: people.len(), verborgen: hidden.len() })
    }

    /// Führt eine Abfrage aus und liefert höchstens `limit` Zeilen.
    fn query(&self, sql: &str, args: impl rusqlite::Params, limit: usize) -> Result<Vec<Map<String, Value>>> {
        let bad = |e: rusqlite::Error| match e.sqlite_error_code() {
            Some(rusqlite::ErrorCode::OperationInterrupted) => {
                Error::user("Die Abfrage dauert zu lange. Bitte einfacher fragen.")
            }
            Some(rusqlite::ErrorCode::AuthorizationForStatementDenied) => {
                Error::user("Erlaubt ist nur eine einzelne SELECT-Abfrage.")
            }
            _ => Error::user(format!("Die Abfrage ist nicht möglich: {e}")),
        };
        let start = Instant::now();
        let mut q = self.db.prepare(sql).map_err(bad)?;
        let names: Vec<String> = q.column_names().map(String::from).collect();
        let mut rows = q.query(args).map_err(bad)?;
        let (mut out, mut size) = (Vec::new(), 0);
        while let Some(r) = rows.next().map_err(bad)? {
            let mut m = Map::new();
            for (i, n) in names.iter().enumerate() {
                let v = match r.get_ref(i).map_err(bad)? {
                    ValueRef::Null => continue,
                    ValueRef::Integer(n) => n.into(),
                    ValueRef::Real(x) => x.into(),
                    ValueRef::Text(t) => String::from_utf8_lossy(t).into_owned().into(),
                    ValueRef::Blob(_) => Value::Null,
                };
                size += n.len() + v.as_str().map_or(8, str::len);
                m.insert(n.clone(), v);
            }
            out.push(m);
            if out.len() >= limit || size > MAX_TEXT || start.elapsed() > MAX_TIME {
                break;
            }
        }
        Ok(out)
    }
}

const MAX_TEXT: usize = 100_000;
const MAX_TIME: Duration = Duration::from_secs(8);

/// Ab jetzt nur noch lesen: kein ATTACH, kein PRAGMA, keine Dateien, begrenzte Dauer und Größe.
fn lock(db: &mut Connection) -> Result<()> {
    db.set_limit(Limit::SQLITE_LIMIT_ATTACHED, 0)?;
    db.set_limit(Limit::SQLITE_LIMIT_LENGTH, 1_000_000)?;
    db.set_limit(Limit::SQLITE_LIMIT_SQL_LENGTH, 20_000)?;
    db.authorizer(Some(|c: AuthContext<'_>| match c.action {
        AuthAction::Select | AuthAction::Read { .. } | AuthAction::Recursive => Authorization::Allow,
        AuthAction::Function { function_name } if !matches!(function_name, "load_extension" | "fts3_tokenizer") => {
            Authorization::Allow
        }
        _ => Authorization::Deny,
    }))?;
    // Die Frist gilt für die ganze Kopie; sie lebt nur für eine Anfrage.
    let start = Instant::now();
    db.progress_handler(10_000, Some(move || start.elapsed() > MAX_TIME))?;
    Ok(())
}

/// Wer vermutlich noch lebt. Ohne Todesangabe gilt jemand erst als verstorben, wenn das Geburtsjahr, eine Heirat oder
/// Geburten von Nachkommen zeigen, dass die Person älter als 110 Jahre wäre. Im Zweifel: lebend.
fn living(src: &Connection, people: &BTreeMap<i64, Person>, year_now: i32) -> Result<BTreeSet<i64>> {
    let mut born: BTreeMap<i64, i32> = people.iter().filter_map(|(id, p)| Some((*id, latest(&p.birth)?))).collect();
    let mut lower = |id: i64, y: i32| {
        let old = born.get(&id).copied();
        let better = old.is_none_or(|o| y < o);
        if better {
            born.insert(id, y);
        }
        better
    };
    let mut q = src.prepare("SELECT partner1, partner2, start_date FROM couple")?;
    let mut rows = q.query([])?;
    while let Some(r) = rows.next()? {
        if let Some(y) = latest(&r.get::<_, String>(2)?) {
            for p in [r.get::<_, Option<i64>>(0)?, r.get(1)?].into_iter().flatten() {
                lower(p, y - 12);
            }
        }
    }
    // Nur leibliche Kinder sagen etwas über das Alter; bei anderen Beziehungen bleibt es offen.
    let mut q = src.prepare(
        "SELECT k.person_id, c.partner1, k.father_relation FROM child k JOIN couple c ON c.id = k.couple_id \
         UNION ALL SELECT k.person_id, c.partner2, k.mother_relation FROM child k JOIN couple c ON c.id = k.couple_id",
    )?;
    let links: Vec<(i64, Option<i64>, String)> =
        q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect::<rusqlite::Result<_>>()?;
    let links: Vec<(i64, i64)> = links
        .into_iter()
        .filter(|(_, _, relation)| matches!(relation.as_str(), "" | "Natürlich"))
        .filter_map(|(k, p, _)| Some((k, p?)))
        .collect();
    // Höchstens so viele Runden wie Generationen; ein Kreis in den Daten endet spätestens hier.
    for _ in 0..200 {
        let mut changed = false;
        for (kid, parent) in &links {
            if let Some(y) = born.get(kid).copied() {
                let old = born.get(parent).copied();
                if old.is_none_or(|o| y - 12 < o) {
                    born.insert(*parent, y - 12);
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    let dead = |id: &i64, p: &Person| {
        let known = |s: &str| !s.trim().is_empty() && s.trim() != "?";
        known(&p.death) || known(&p.death_place) || known(&p.cause) || born.get(id).is_some_and(|y| year_now - y > 110)
    };
    Ok(people.iter().filter(|(id, p)| !dead(id, p)).map(|(id, _)| *id).collect())
}

fn tools() -> Value {
    let hints =
        json!({ "readOnlyHint": true, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false });
    let id = json!({ "type": "integer", "description": "Nummer der Person (person.id)" });
    let tool = |name: &str, title: &str, text: &str, props: Value, required: &[&str]| {
        json!({ "name": name, "title": title, "description": text, "annotations": hints,
            "inputSchema": { "type": "object", "properties": props, "required": required, "additionalProperties": false } })
    };
    json!([
        tool("ueberblick", "Überblick", "Umfang des Familienstammbaums, Aufbau der Tabellen für „abfrage“ und Hinweise zum Lesen der Daten. Am besten zuerst aufrufen.", json!({}), &[]),
        tool("personen_suchen", "Personen suchen", "Findet Personen über Teile von Name, Spitzname, Beruf oder Ort. Mehrere Wörter müssen alle vorkommen; Groß- und Kleinschreibung und Umlaute sind egal.",
            json!({ "text": { "type": "string", "description": "Suchwörter, z. B. „Müller Anna“" }, "anzahl": { "type": "integer", "minimum": 1, "maximum": 200, "description": "Höchstzahl der Treffer, sonst 50" } }), &["text"]),
        tool("person", "Person ansehen", "Alle freigegebenen Angaben einer Person mit Eltern, Geschwistern, Ehepartnern, Kindern, Ereignissen, Notizen und Quellen.", json!({ "id": id }), &["id"]),
        tool("verwandte", "Vorfahren oder Nachkommen", "Vorfahren oder Nachkommen einer Person mit Generation (1 = Eltern oder Kinder).",
            json!({ "id": id, "richtung": { "type": "string", "enum": ["vorfahren", "nachkommen"] }, "generationen": { "type": "integer", "minimum": 1, "maximum": 30, "description": "sonst 5" } }), &["id", "richtung"]),
        tool("abfrage", "Freie Abfrage", "Eine einzelne SELECT-Abfrage in SQLite-SQL für Auswertungen aller Art, z. B. wer die meisten Söhne hatte oder welche Vornamen häufig sind. Den Aufbau der Tabellen liefert „ueberblick“. Nur lesend, höchstens 500 Zeilen.",
            json!({ "sql": { "type": "string" } }), &["sql"]),
    ])
}

const KURZ: &str = "SELECT id, name, geschlecht, geburt, geburtsort, tod, sterbeort, verborgen FROM person";

fn fold(s: &str) -> String {
    s.to_lowercase().replace('ä', "a").replace('ö', "o").replace('ü', "u").replace('ß', "ss")
}

/// Führt ein Werkzeug aus. `None`: unbekannter Name.
fn run(config: &Path, name: &str, args: &Value) -> Option<Result<Value>> {
    if !["ueberblick", "personen_suchen", "person", "verwandte", "abfrage"].contains(&name) {
        return None;
    }
    let work = || -> Result<Value> {
        let f = Freigabe::load(config);
        if !f.an {
            return Err(Error::user(AUS));
        }
        let a = Auszug::read(&f)?;
        let id = || args["id"].as_i64().ok_or_else(|| Error::user("Es fehlt die Nummer der Person („id“)."));
        match name {
            "ueberblick" => {
                let n = |sql: &str| a.query(sql, [], 1).map(|r| Value::from(r.into_iter().next().unwrap_or_default()));
                Ok(json!({
                    "personen": a.personen, "davon_verborgen": a.verborgen, "notizen_freigegeben": f.notizen,
                    "zahlen": n("SELECT (SELECT count(*) FROM ehe) AS ehen, (SELECT count(*) FROM ereignis) AS ereignisse, (SELECT count(*) FROM notiz) AS notizen, min(geburt_jahr) AS frueheste_geburt, max(geburt_jahr) AS spaeteste_geburt FROM person")?,
                    "tabellen": TABELLEN.lines().filter(|l| !l.contains("INDEX")).collect::<Vec<_>>().join("\n").trim(), "hinweise": HINWEISE,
                }))
            }
            "personen_suchen" => {
                let text = args["text"].as_str().map(fold).unwrap_or_default();
                let words: Vec<&str> = text.split_whitespace().collect();
                if words.is_empty() {
                    return Err(Error::user("Bitte mindestens ein Suchwort angeben."));
                }
                let max = args["anzahl"].as_u64().unwrap_or(50).clamp(1, 200) as usize;
                let hits: Vec<i64> = a
                    .query("SELECT id, concat_ws(' ', name, spitzname, beruf, geburtsort, sterbeort) AS t FROM person WHERE verborgen = 0 ORDER BY nachname, vornamen, id", [], usize::MAX)?
                    .iter()
                    .filter(|r| r["t"].as_str().map(fold).is_some_and(|t| words.iter().all(|w| t.contains(w))))
                    .filter_map(|r| r["id"].as_i64())
                    .collect();
                let rows = hits
                    .iter()
                    .take(max)
                    .map(|id| a.query(&format!("{KURZ} WHERE id = ?"), [id], 1))
                    .collect::<Result<Vec<_>>>()?;
                Ok(json!({ "treffer": hits.len(), "personen": rows.concat() }))
            }
            "person" => {
                let id = id()?;
                let mut p = a
                    .query("SELECT * FROM person WHERE id = ?", [id], 1)?
                    .pop()
                    .ok_or_else(|| Error::user(format!("Eine Person mit der Nummer {id} gibt es nicht.")))?;
                let list = |sql: &str| a.query(sql, [id], 500);
                for (key, sql) in [
                    ("eltern", "SELECT p.id, p.name, t.rolle, t.bevorzugt FROM elternteil t JOIN person p ON p.id = t.elter WHERE t.kind = ? ORDER BY t.bevorzugt DESC"),
                    ("geschwister", "SELECT DISTINCT p.id, p.name, p.geburt FROM kind k JOIN kind g ON g.ehe = k.ehe AND g.person <> k.person JOIN person p ON p.id = g.person WHERE k.person = ? ORDER BY g.reihenfolge"),
                    ("ehen", "SELECT e.id AS ehe, p.id AS partner, p.name, e.status, e.beginn, e.beginn_ort, e.ende, e.ende_ort, e.ende_art FROM ehe e LEFT JOIN person p ON p.id <> ?1 AND p.id IN (e.ehemann, e.ehefrau) WHERE ?1 IN (e.ehemann, e.ehefrau) ORDER BY e.beginn_jahr"),
                    ("kinder", "SELECT p.id, p.name, p.geschlecht, p.geburt, p.tod, k.ehe FROM elternteil t JOIN person p ON p.id = t.kind JOIN kind k ON k.person = p.id JOIN ehe e ON e.id = k.ehe AND t.elter IN (e.ehemann, e.ehefrau) WHERE t.elter = ? GROUP BY p.id, k.ehe ORDER BY k.ehe, k.reihenfolge"),
                    ("ereignisse", "SELECT art, datum, text FROM ereignis WHERE person = ?"),
                    ("notizen", "SELECT n.ehe, n.text FROM notiz n LEFT JOIN ehe e ON e.id = n.ehe WHERE ?1 IN (n.person, e.ehemann, e.ehefrau)"),
                    ("quellen", "SELECT ehe, feld, text FROM quelle q LEFT JOIN ehe e ON e.id = q.ehe WHERE ?1 IN (q.person, e.ehemann, e.ehefrau)"),
                ] {
                    let rows = list(sql)?;
                    if !rows.is_empty() {
                        p.insert(key.into(), rows.into());
                    }
                }
                Ok(p.into())
            }
            "verwandte" => {
                let (from, to) = match args["richtung"].as_str() {
                    Some("vorfahren") => ("kind", "elter"),
                    Some("nachkommen") => ("elter", "kind"),
                    _ => return Err(Error::user("„richtung“ ist „vorfahren“ oder „nachkommen“.")),
                };
                let depth = args["generationen"].as_i64().unwrap_or(5).clamp(1, 30);
                // UNION entfernt Doppelte, damit endet auch ein Kreis in den Daten nach `depth` Schritten.
                let sql = format!(
                    "WITH RECURSIVE w(id, g, ueber) AS (SELECT {to}, 1, ?1 FROM elternteil WHERE {from} = ?1 \
                     UNION SELECT t.{to}, w.g + 1, w.id FROM w JOIN elternteil t ON t.{from} = w.id WHERE w.g < ?2) \
                     SELECT w.g AS generation, w.ueber AS ueber_person, k.* FROM w JOIN ({KURZ}) k ON k.id = w.id ORDER BY w.g, w.ueber, k.id"
                );
                rows(a.query(&sql, params![id()?, depth], 501)?)
            }
            _ => rows(a.query(args["sql"].as_str().unwrap_or_default(), [], 501)?),
        }
    };
    Some(work())
}

fn rows(mut l: Vec<Map<String, Value>>) -> Result<Value> {
    let more = l.len() > 500;
    l.truncate(500);
    Ok(json!({ "anzahl": l.len(), "gekuerzt": more, "zeilen": l }))
}

const MODERN: &str = "2026-07-28";
/// Ältere Fassungen mit Anmeldung über `initialize`, neueste zuerst.
const LEGACY: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
const META: &str = "io.modelcontextprotocol/";

/// Beantwortet eine Zeile des Protokolls. Mitteilungen ohne Nummer brauchen keine Antwort.
pub fn answer(config: &Path, line: &str) -> Option<String> {
    let fail = |id: Value, code: i32, text: &str, data: Value| {
        let mut e = json!({ "code": code, "message": text });
        if !data.is_null() {
            e["data"] = data;
        }
        Some(json!({ "jsonrpc": "2.0", "id": id, "error": e }).to_string())
    };
    let Ok(m) = serde_json::from_str::<Value>(line) else {
        return fail(Value::Null, -32700, "Parse error", Value::Null);
    };
    let Some(method) = m["method"].as_str() else {
        return fail(m.get("id").cloned().unwrap_or_default(), -32600, "Invalid Request", Value::Null);
    };
    let id = m.get("id").filter(|i| !i.is_null()).cloned()?;
    let (p, meta) = (&m["params"], &m["params"]["_meta"]);
    let version = meta[format!("{META}protocolVersion")].as_str();
    if let Some(v) = version.filter(|v| *v != MODERN) {
        return fail(id, -32022, "Unsupported protocol version", json!({ "supported": [MODERN], "requested": v }));
    }
    let modern = version.is_some();
    if (modern && !meta[format!("{META}clientCapabilities")].is_object()) || (!modern && method == "server/discover") {
        return fail(id, -32602, "Invalid params: _meta", Value::Null);
    }
    let info =
        json!({ "name": "familienstammbaum", "title": "Familienstammbaum", "version": env!("CARGO_PKG_VERSION") });
    let help = format!("Liest einen Familienstammbaum, nur lesend. Zuerst „ueberblick“ aufrufen. {HINWEISE}");
    let mut result = match method {
        "initialize" if !modern => {
            let want = p["protocolVersion"].as_str().unwrap_or_default();
            let v = LEGACY.iter().find(|v| **v == want).unwrap_or(&LEGACY[0]);
            json!({ "protocolVersion": v, "capabilities": { "tools": {} }, "serverInfo": info, "instructions": help })
        }
        "ping" if !modern => json!({}),
        "server/discover" => {
            json!({ "supportedVersions": [MODERN], "capabilities": { "tools": {} }, "instructions": help, "ttlMs": 3_600_000, "cacheScope": "public" })
        }
        "tools/list" if modern => json!({ "tools": tools(), "ttlMs": 3_600_000, "cacheScope": "public" }),
        "tools/list" => json!({ "tools": tools() }),
        "tools/call" => {
            let name = p["name"].as_str().unwrap_or_default();
            let Some(r) = run(config, name, &p["arguments"]) else {
                return fail(id, -32602, &format!("Unknown tool: {name}"), Value::Null);
            };
            let (text, bad) = match r {
                Ok(v) => (v.to_string(), false),
                Err(e) => (e.to_string(), true),
            };
            json!({ "content": [{ "type": "text", "text": text }], "isError": bad })
        }
        _ => return fail(id, -32601, "Method not found", Value::Null),
    };
    if modern {
        result["resultType"] = "complete".into();
        result["_meta"] = json!({ format!("{META}serverInfo"): info });
    }
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string())
}

/// Bedient ein KI-Programm über Ein- und Ausgabe, bis es die Verbindung schließt.
pub fn serve(config: &Path, input: impl BufRead, mut output: impl Write) -> std::io::Result<()> {
    for line in input.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(a) = answer(config, &line) {
            writeln!(output, "{a}")?;
            output.flush()?;
        }
    }
    Ok(())
}
