//! Öffnen, ändern, zurücksetzen.

use crate::error::{Error, Result};
use crate::{date, schema};
use rusqlite::types::Value;
use rusqlite::{params, params_from_iter, Connection, ErrorCode, OpenFlags, OptionalExtension, Transaction};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};

pub struct Store {
    pub(crate) conn: Connection,
    path: PathBuf,
}

pub fn sha256(data: &[u8]) -> String {
    Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn now() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

const NOT_OURS: &str = "Das ist keine Familiendatei dieses Programms.";

pub(crate) fn configure(c: &Connection) -> Result<()> {
    // recursive_triggers: Auch was REPLACE verdrängt, kommt in die Historie.
    // Eine einzige Datei ohne WAL: gefahrlos kopierbar, auch auf Netzlaufwerken.
    c.execute_batch(
        "PRAGMA foreign_keys = ON; PRAGMA journal_mode = DELETE; PRAGMA synchronous = EXTRA; \
         PRAGMA trusted_schema = OFF; PRAGMA busy_timeout = 5000; PRAGMA recursive_triggers = ON;",
    )?;
    Ok(())
}

/// Liest die Kennung ohne SQLite, das eine fremde Datei schon beim Lesen verändern kann
/// (WAL übernehmen, Journal zurückspielen).
pub(crate) fn is_family_file(path: &Path) -> std::io::Result<bool> {
    let mut head = Vec::new();
    std::fs::File::open(path)?.take(72).read_to_end(&mut head)?;
    Ok(head.starts_with(b"SQLite format 3\0") && head.get(68..72) == Some(&schema::APPLICATION_ID.to_be_bytes()[..]))
}

/// Prüft Aufbau, Verweise und Version einer geöffneten Datei.
pub(crate) fn verify(c: &Connection) -> Result<()> {
    let v = version(c)?;
    if v != schema::VERSION {
        return Err(Error::user(format!("Die Datei hat Version {v}, erwartet wird {}.", schema::VERSION)));
    }
    verify_content(c)?;
    if !schema::matches(c)? {
        return Err(Error::user("Der Aufbau der Datei wurde verändert. Bitte eine Sicherung wiederherstellen."));
    }
    Ok(())
}

/// Version des Aufbaus; Dateien, die sich weder öffnen noch umstellen lassen, werden abgelehnt.
pub(crate) fn version(c: &Connection) -> Result<i32> {
    let pragma = |p: &str| c.query_row(&format!("PRAGMA {p}"), [], |r| r.get::<_, i32>(0));
    if pragma("application_id")? != schema::APPLICATION_ID {
        return Err(Error::user(NOT_OURS));
    }
    let v = pragma("user_version")?;
    if v < schema::OLDEST {
        return Err(Error::user(
            "Die Datei stammt aus einem früheren Probestand. Bitte die alte Familiendatei neu übernehmen.",
        ));
    }
    if v > schema::VERSION {
        return Err(Error::user("Die Datei wurde mit einer neueren Ausgabe des Programms gespeichert."));
    }
    Ok(v)
}

/// Prüft alles, was nicht von der Version abhängt.
pub(crate) fn verify_content(c: &Connection) -> Result<()> {
    let ok: String = c.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    if ok != "ok" {
        return Err(Error::user(format!("Die Datei ist beschädigt ({ok}). Bitte eine Sicherung wiederherstellen.")));
    }
    if c.prepare("PRAGMA foreign_key_check")?.exists([])? {
        return Err(Error::user("Die Datei enthält ungültige Verweise. Bitte eine Sicherung wiederherstellen."));
    }
    let mut blobs = c.prepare("SELECT sha256, data FROM blob")?;
    let mut rows = blobs.query([])?;
    while let Some(r) = rows.next()? {
        if r.get_ref(0)?.as_str().ok() != Some(&sha256(r.get_ref(1)?.as_blob().unwrap_or_default())) {
            return Err(Error::user(
                "Ein Bild oder das übernommene Original ist beschädigt. Bitte eine Sicherung wiederherstellen.",
            ));
        }
    }
    Ok(())
}

#[derive(Debug, Serialize)]
pub struct ChangeRow {
    pub id: i64,
    pub set_id: i64,
    pub at: String,
    pub user: String,
    pub action: String,
    pub op: String,
    pub table: String,
    pub row_id: i64,
    pub field: String,
    pub old: Option<String>,
    pub new: Option<String>,
    pub subject: String,
}

impl Store {
    pub fn create(path: &Path) -> Result<Self> {
        // create_new verhindert, dass je eine vorhandene Datei überschrieben wird.
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|e| Error::user(format!("{} kann nicht angelegt werden: {e}", path.display())))?;
        let mut conn = Connection::open(path)?;
        configure(&conn)?;
        let tx = conn.transaction()?;
        schema::create(&tx)?;
        tx.commit()?;
        Ok(Self { conn, path: path.into() })
    }

    pub fn open(path: &Path) -> Result<Self> {
        let fail = |e: String| Error::user(format!("{} kann nicht geöffnet werden: {e}", path.display()));
        if !is_family_file(path).map_err(|e| fail(e.to_string()))? {
            return Err(Error::user(NOT_OURS));
        }
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let mut conn = Connection::open_with_flags(path, flags).map_err(|e| fail(e.to_string()))?;
        if version(&conn)? < schema::VERSION {
            crate::migrate::upgrade(conn, path)?;
            conn = Connection::open_with_flags(path, flags).map_err(|e| fail(e.to_string()))?;
        }
        // Erst prüfen, dann einstellen: Fremde Dateien bleiben unberührt.
        verify(&conn)?;
        configure(&conn)?;
        Ok(Self { conn, path: path.into() })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Führt einen Vorgang ganz oder gar nicht aus. Ohne tatsächliche Änderung bleibt keine Spur.
    pub fn edit<T>(&mut self, user: &str, action: &str, f: impl FnOnce(&Transaction) -> Result<T>) -> Result<T> {
        self.edit_reverting(user, action, None, f)
    }

    fn edit_reverting<T>(
        &mut self,
        user: &str,
        action: &str,
        reverts: Option<i64>,
        f: impl FnOnce(&Transaction) -> Result<T>,
    ) -> Result<T> {
        if user.trim().is_empty() {
            return Err(Error::user("Bitte zuerst angeben, wer die Änderung macht."));
        }
        let tx = self.conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT INTO change_set(at, user, action, reverts) VALUES (?, ?, ?, ?)",
            params![now(), user.trim(), action, reverts],
        )?;
        let set = tx.last_insert_rowid();
        tx.execute("INSERT INTO open_set VALUES (1, ?)", [set])?;
        let out = f(&tx)?;
        tx.execute("DELETE FROM open_set", [])?;
        if tx.prepare("SELECT 1 FROM change WHERE set_id = ?")?.exists([set])? {
            tx.commit()?;
        } else {
            tx.rollback()?;
        }
        Ok(out)
    }

    /// Setzt ein Feld, aber nur wenn dort noch der Wert steht, den der Anwender gesehen hat.
    pub fn set_field(
        &mut self,
        user: &str,
        table: &str,
        id: i64,
        field: &str,
        expected: &str,
        value: &str,
    ) -> Result<()> {
        self.edit(user, "Geändert", |tx| set_field(tx, table, id, field, Some(expected), value))
    }

    pub fn history(&self, person: Option<i64>, limit: u32) -> Result<Vec<ChangeRow>> {
        // Zu einer Person gehören auch ihre Ereignisse, Notizen, Bilder, Ehen und Kinder.
        // Die Zugehörigkeit steht in der Historie selbst, auch wenn die Zeilen gelöscht sind.
        let with = "WITH full AS (SELECT tbl, row_id, coalesce(new, old) j FROM change WHERE op <> 'U'), \
             moved AS (SELECT tbl, row_id FROM change WHERE op = 'U' \
               AND field IN ('partner1', 'partner2', 'person_id') AND CAST(?1 AS TEXT) IN (old, new)), \
             own AS (SELECT 'person' tbl, ?1 row_id UNION SELECT tbl, row_id FROM moved UNION \
               SELECT tbl, row_id FROM full WHERE tbl <> 'person' AND (json_extract(j, '$.person_id') = ?1 \
                 OR json_extract(j, '$.partner1') = ?1 OR json_extract(j, '$.partner2') = ?1)), \
             mine AS (SELECT * FROM own UNION SELECT tbl, row_id FROM full WHERE tbl IN ('child', 'note', 'media', 'source') \
               AND json_extract(j, '$.couple_id') IN (SELECT row_id FROM own WHERE tbl = 'couple'))";
        // Namen gelöschter Personen stehen noch in der Historie.
        let name = |id: &str| {
            format!(
                "coalesce((SELECT name FROM person WHERE id = {id}), (SELECT json_extract(old, '$.name') FROM change \
                 WHERE tbl = 'person' AND row_id = {id} AND op = 'D' ORDER BY id DESC LIMIT 1))"
            )
        };
        let owner =
            "(SELECT CASE x.op WHEN 'U' THEN x.new ELSE json_extract(coalesce(x.new, x.old), '$.person_id') END \
             FROM change x WHERE x.tbl = c.tbl AND x.row_id = c.row_id AND x.id <= c.id \
             AND (x.op <> 'U' OR x.field = 'person_id') ORDER BY x.id DESC LIMIT 1)";
        let (person_name, owner_name) = (name("c.row_id"), name("o.id"));
        let filter = "WHERE ?1 IS NULL OR (c.tbl, c.row_id) IN (SELECT tbl, row_id FROM mine)";
        let sql = format!(
            "{with} SELECT c.id, c.set_id, s.at, s.user, s.action, c.op, c.tbl, c.row_id, c.field, c.old, c.new, \
             coalesce(CASE c.tbl WHEN 'person' THEN {person_name} \
               WHEN 'couple' THEN (SELECT coalesce(a.name, '?') || ' und ' || coalesce(b.name, '?') FROM couple k \
                 LEFT JOIN person a ON a.id = k.partner1 LEFT JOIN person b ON b.id = k.partner2 WHERE k.id = c.row_id) \
               WHEN 'event_label' THEN '' WHEN 'setting' THEN '' \
               ELSE coalesce((SELECT {owner_name} FROM (SELECT CAST({owner} AS INTEGER) id) o), \
                 (SELECT coalesce(a.name, '?') || ' und ' || coalesce(b.name, '?') FROM couple k \
                  LEFT JOIN person a ON a.id = k.partner1 LEFT JOIN person b ON b.id = k.partner2 \
                  WHERE k.id = (SELECT json_extract(coalesce(new, old), '$.couple_id') FROM change \
                    WHERE tbl = c.tbl AND row_id = c.row_id AND op <> 'U' ORDER BY id LIMIT 1))) END, '') \
             FROM change c JOIN change_set s ON s.id = c.set_id {filter} ORDER BY c.id DESC LIMIT ?2"
        );
        let mut q = self.conn.prepare(&sql)?;
        let rows = q.query_map(params![person, limit], |r| {
            Ok(ChangeRow {
                id: r.get(0)?,
                set_id: r.get(1)?,
                at: r.get(2)?,
                user: r.get(3)?,
                action: r.get(4)?,
                op: r.get(5)?,
                table: r.get(6)?,
                row_id: r.get(7)?,
                field: r.get(8)?,
                old: r.get(9)?,
                new: r.get(10)?,
                subject: r.get(11)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Nimmt einen ganzen Vorgang zurück, als neuer Vorgang.
    pub fn revert(&mut self, user: &str, set: i64) -> Result<()> {
        let action = self
            .conn
            .query_row("SELECT action FROM change_set WHERE id = ?", [set], |r| r.get::<_, String>(0))
            .optional()?
            .ok_or_else(|| Error::user("Diesen Vorgang gibt es nicht."))?;
        if crate::import::FILLING.contains(&action.as_str()) {
            return Err(Error::user("Die Übernahme einer Datei kann nicht zurückgesetzt werden."));
        }
        self.edit_reverting(user, "Zurückgesetzt", Some(set), |tx| {
            // Verweise dürfen zwischendurch offen sein, am Ende nicht mehr.
            tx.execute_batch("PRAGMA defer_foreign_keys = ON")?;
            let mut q =
                tx.prepare("SELECT op, tbl, row_id, field, old, new FROM change WHERE set_id = ? ORDER BY id DESC")?;
            type Row = (String, String, i64, String, Option<Value>, Option<Value>);
            let rows: Vec<Row> = q
                .query_map([set], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)))?
                .collect::<rusqlite::Result<_>>()?;
            for (op, tbl, id, field, old, new) in rows {
                revert_one(tx, &op, &tbl, id, &field, old, new).map_err(|e| match e {
                    Error::Db(rusqlite::Error::SqliteFailure(f, _)) if f.code == ErrorCode::ConstraintViolation => {
                        Error::user(CHANGED_SINCE)
                    }
                    e => e,
                })?;
            }
            if tx.prepare("PRAGMA foreign_key_check")?.exists([])? {
                return Err(Error::user("Das geht nicht: Spätere Einträge hängen von diesem Vorgang ab."));
            }
            crate::model::check_acyclic(tx)
        })
    }

    /// Letzter eigener Vorgang, den „Rückgängig“ zurücknehmen würde.
    pub fn undo_candidate(&self, user: &str) -> Result<Option<i64>> {
        Ok(self
            .conn
            .query_row(
                "SELECT max(id) FROM change_set s WHERE user = ?1 AND action NOT IN (?2, ?3, ?4) AND reverts IS NULL \
                 AND NOT EXISTS (SELECT 1 FROM change_set r WHERE r.reverts = s.id)",
                params![user.trim(), crate::import::ACTION, crate::import::GEDCOM, crate::import::COPY],
                |r| r.get(0),
            )
            .optional()?
            .flatten())
    }

    /// Prüfsumme über den gesamten fachlichen Inhalt samt Historie.
    pub fn content_digest(&self) -> Result<String> {
        content_digest(&self.conn)
    }
}

const CHANGED_SINCE: &str = "Der Wert wurde inzwischen geändert. Bitte die Seite neu laden und noch einmal prüfen.";

pub(crate) fn set_field(
    tx: &Transaction,
    table: &str,
    id: i64,
    field: &str,
    expected: Option<&str>,
    value: &str,
) -> Result<()> {
    if !schema::columns(table).is_some_and(|c| c.contains(&field)) {
        return Err(Error::user(format!("Unbekanntes Feld {table}.{field}")));
    }
    let editable = match table {
        "person" => field != "preferred_couple",
        "event_label" => true,
        "couple" => !field.starts_with("partner"),
        "event" => matches!(field, "date" | "text"),
        "note" => matches!(field, "person_id" | "text"),
        "media" => {
            matches!(field, "person_id" | "title" | "category" | "date" | "kind" | "description") || is_flag(field)
        }
        "child" => field.ends_with("_relation") || is_flag(field),
        _ => false,
    };
    if !editable {
        return Err(Error::user(format!("{table}.{field} lässt sich nicht direkt ändern.")));
    }
    let current: Option<Option<String>> = tx
        .query_row(&format!("SELECT CAST({field} AS TEXT) FROM {table} WHERE id = ?"), [id], |r| r.get(0))
        .optional()?;
    let current = current.ok_or_else(|| Error::user("Der Eintrag existiert nicht mehr."))?.unwrap_or_default();
    if expected.is_some_and(|e| e != current) {
        return Err(Error::user(CHANGED_SINCE));
    }
    if value == current {
        return Ok(());
    }
    let value = value.trim();
    let new: Value = if field == "date" || field.ends_with("_date") {
        date::parse(value)?.into()
    } else if is_flag(field) {
        match value {
            "0" => 0.into(),
            "1" => 1.into(),
            _ => return Err(Error::user("Hier ist nur Ja oder Nein möglich.")),
        }
    } else if field == "person_id" {
        if value.is_empty() {
            Value::Null
        } else {
            value.parse::<i64>().map_err(|_| Error::user("Ungültige Personennummer"))?.into()
        }
    } else {
        value.to_string().into()
    };
    tx.execute(&format!("UPDATE {table} SET {field} = ? WHERE id = ?"), params![new, id])?;
    Ok(())
}

/// Ja/Nein-Felder, gespeichert als 1 und 0.
fn is_flag(field: &str) -> bool {
    ["no_", "hide_", "in_", "for_"].iter().any(|p| field.starts_with(p))
}

/// Ausdrücke für alle Spalten aus einer Historienzeile (`?2`). Ältere Zeilen kennen
/// später hinzugekommene Spalten nicht; dort gilt deren Vorgabe.
fn from_json(tx: &Transaction, tbl: &str, cols: &[&str], json: &str) -> Result<Vec<String>> {
    let known: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(json).map_err(|_| Error::user("Historieneintrag unlesbar"))?;
    cols.iter()
        .map(|c| {
            if known.contains_key(*c) {
                return Ok(format!("json_extract(?2, '$.{c}')"));
            }
            let default: Option<String> =
                tx.query_row("SELECT dflt_value FROM pragma_table_info(?) WHERE name = ?", [tbl, c], |r| r.get(0))?;
            Ok(default.unwrap_or_else(|| "NULL".into()))
        })
        .collect()
}

fn revert_one(
    tx: &Transaction,
    op: &str,
    tbl: &str,
    id: i64,
    field: &str,
    old: Option<Value>,
    new: Option<Value>,
) -> Result<()> {
    let cols = schema::columns(tbl).ok_or_else(|| Error::user("Unbekannte Tabelle in der Historie"))?;
    let hit = match op {
        "U" if cols.contains(&field) => tx.execute(
            &format!("UPDATE {tbl} SET {field} = ?1 WHERE id = ?2 AND CAST({field} AS TEXT) IS CAST(?3 AS TEXT)"),
            params![old, id, new],
        )?,
        "I" => {
            // Nur löschen, was seit dem Anlegen unverändert ist.
            let Some(Value::Text(json)) = new else { return Err(Error::user("Historieneintrag unvollständig")) };
            let get = from_json(tx, tbl, cols, &json)?;
            let same: Vec<_> = cols.iter().zip(&get).map(|(c, g)| format!("{c} IS {g}")).collect();
            tx.execute(&format!("DELETE FROM {tbl} WHERE id = ?1 AND {}", same.join(" AND ")), params![id, json])?
        }
        "D" => {
            let Some(Value::Text(json)) = old else { return Err(Error::user("Historieneintrag unvollständig")) };
            let get = from_json(tx, tbl, cols, &json)?;
            tx.execute(
                &format!("INSERT INTO {tbl}(id, {}) VALUES (?1, {})", cols.join(", "), get.join(", ")),
                params![id, json],
            )?
        }
        _ => 0,
    };
    if hit == 1 {
        Ok(())
    } else {
        Err(Error::user(CHANGED_SINCE))
    }
}

pub(crate) fn content_digest(c: &Connection) -> Result<String> {
    let mut h = Sha256::new();
    let mut names: Vec<&str> = schema::TABLES.iter().map(|t| t.0).collect();
    names.extend(["meta", "blob", "legacy_source", "change_set", "change"]);
    for t in names {
        h.update(t.as_bytes());
        let mut q = c.prepare(&format!("SELECT * FROM {t} ORDER BY 1"))?;
        let n = q.column_count();
        let mut rows = q.query(params_from_iter([] as [i64; 0]))?;
        while let Some(r) = rows.next()? {
            for i in 0..n {
                let v = r.get_ref(i)?;
                h.update([v.data_type() as u8]);
                match v {
                    rusqlite::types::ValueRef::Null => {}
                    rusqlite::types::ValueRef::Integer(x) => h.update(x.to_le_bytes()),
                    rusqlite::types::ValueRef::Real(x) => h.update(x.to_le_bytes()),
                    rusqlite::types::ValueRef::Text(b) | rusqlite::types::ValueRef::Blob(b) => {
                        h.update((b.len() as u64).to_le_bytes());
                        h.update(b);
                    }
                }
            }
        }
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}
