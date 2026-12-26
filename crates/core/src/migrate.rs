//! Stellt Dateien mit älterem Aufbau um.
//!
//! Die alte Datei wird nie umgebaut: Erst entsteht eine geprüfte Sicherung, dann daneben eine
//! neue Datei. Nur wenn darin jede Zeile samt Historie wiederzufinden ist, ersetzt sie die alte.

use crate::backup;
use crate::error::{Error, Result};
use crate::schema;
use crate::store::{configure, verify, verify_content};
use rusqlite::{Connection, OpenFlags};
use std::path::Path;
use std::time::Duration;

/// Tabellen, die nicht über `schema::TABLES` laufen. `open_set` ist außerhalb eines Vorgangs leer.
const REST: [&str; 5] = ["meta", "blob", "legacy_source", "change_set", "change"];

fn sync(p: &Path) -> Result<()> {
    Ok(std::fs::OpenOptions::new().write(true).open(p)?.sync_all()?)
}

/// Stellt die Datei an Ort und Stelle um. `old` ist die geöffnete alte Datei.
pub(crate) fn upgrade(old: Connection, path: &Path) -> Result<()> {
    old.busy_timeout(Duration::from_secs(5))?;
    // Kein anderes Programm darf währenddessen schreiben.
    old.execute_batch("BEGIN IMMEDIATE").map_err(|_| Error::user("Die Datei ist gerade woanders geöffnet."))?;
    verify_content(&old)?;
    let dir = backup::dir_of(path);
    std::fs::create_dir_all(&dir)?;
    let stamp = backup::stamp();
    let (saved, part) = (dir.join(format!("{stamp}_Umstellung.stammbaum")), dir.join(format!("{stamp}.teil")));
    let new = path.with_extension("umstellung");
    let result = (|| {
        std::fs::copy(path, &part)?;
        sync(&part)?;
        same_rows(&part, path)?;
        std::fs::rename(&part, &saved)?;
        // Rest eines früher abgebrochenen Versuchs; die eigentliche Datei ist davon nie betroffen.
        if new.exists() {
            std::fs::remove_file(&new)?;
        }
        convert(&saved, &new)?;
        sync(&new)
    })();
    if let Err(e) = result {
        let _ = std::fs::remove_file(&part);
        let _ = std::fs::remove_file(&new);
        return Err(e);
    }
    old.execute_batch("ROLLBACK")?;
    old.close().map_err(|e| e.1)?;
    std::fs::rename(&new, path)?;
    Ok(())
}

/// Schreibt den Inhalt von `from` mit heutigem Aufbau nach `to` (darf noch nicht bestehen).
pub(crate) fn convert(from: &Path, to: &Path) -> Result<()> {
    std::fs::OpenOptions::new().write(true).create_new(true).open(to)?;
    let mut c = Connection::open(to)?;
    c.execute("ATTACH ? AS alt", [from.to_string_lossy()])?;
    let tx = c.transaction()?;
    schema::create_tables(&tx)?;
    tx.execute_batch("PRAGMA defer_foreign_keys = ON")?;
    for t in tables() {
        if let Some(cols) = columns(&tx, "alt", t)? {
            tx.execute_batch(&format!("INSERT INTO main.{t}({cols}) SELECT {cols} FROM alt.{t} ORDER BY 1"))?;
            compare(&tx, "main", "alt", t, &cols)?;
        }
    }
    // Auch die Nummern gelöschter Zeilen bleiben vergeben.
    tx.execute_batch(
        "DELETE FROM main.sqlite_sequence; INSERT INTO main.sqlite_sequence SELECT * FROM alt.sqlite_sequence",
    )?;
    schema::create_triggers(&tx)?;
    tx.commit()?;
    c.execute_batch("DETACH alt")?;
    configure(&c)?;
    verify(&c)?;
    c.close().map_err(|e| e.1)?;
    Ok(())
}

fn tables() -> impl Iterator<Item = &'static str> {
    schema::TABLES.iter().map(|t| t.0).chain(REST)
}

/// Spalten der alten Tabelle, `None` wenn es sie dort nicht gibt.
fn columns(c: &Connection, db: &str, table: &str) -> Result<Option<String>> {
    let v = c
        .prepare("SELECT name FROM pragma_table_info(?, ?) ORDER BY cid")?
        .query_map([table, db], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok((!v.is_empty()).then(|| v.join(", ")))
}

fn compare(c: &Connection, a: &str, b: &str, table: &str, cols: &str) -> Result<()> {
    let count = |db: &str| c.query_row(&format!("SELECT count(*) FROM {db}.{table}"), [], |r| r.get::<_, i64>(0));
    let missing = |x: &str, y: &str| {
        c.prepare(&format!("SELECT {cols} FROM {x}.{table} EXCEPT SELECT {cols} FROM {y}.{table}"))?.exists([])
    };
    if count(a)? != count(b)? || missing(a, b)? || missing(b, a)? {
        return Err(Error::user(
            "Die Umstellung wurde abgebrochen, die Datei ist unverändert. Eine Tabelle stimmte nicht überein.",
        ));
    }
    Ok(())
}

/// Vergleicht zwei Dateien gleichen Aufbaus Zeile für Zeile.
fn same_rows(a: &Path, b: &Path) -> Result<()> {
    let c = Connection::open_with_flags(a, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    verify_content(&c)?;
    c.execute("ATTACH ? AS andere", [b.to_string_lossy()])?;
    for t in tables() {
        if let Some(cols) = columns(&c, "main", t)? {
            compare(&c, "main", "andere", t, &cols)?;
        }
    }
    Ok(())
}
