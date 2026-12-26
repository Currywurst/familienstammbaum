//! Gemeinsame Hilfen. Alle Personen und Angaben sind frei erfunden.
#![allow(dead_code)]

use rusqlite::{types::Value, Connection};
use stammbaum_core::{schema, Error, Store};
use std::path::PathBuf;
use tempfile::TempDir;

pub const U: &str = "Erika Muster";

/// Alle fachlichen Zeilen, ohne Historie.
pub fn all_rows(c: &Connection) -> Vec<(String, Vec<Value>)> {
    let mut out = Vec::new();
    for (t, cols) in schema::TABLES {
        let mut q = c.prepare(&format!("SELECT id, {} FROM {t} ORDER BY id", cols.join(", "))).unwrap();
        let v = q
            .query_map([], |r| (0..=cols.len()).map(|i| r.get(i)).collect::<rusqlite::Result<Vec<Value>>>())
            .unwrap()
            .map(|r| (t.to_string(), r.unwrap()));
        out.extend(v);
    }
    out
}

pub struct Fx {
    pub dir: TempDir,
    pub s: Store,
}

impl Fx {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let s = Store::create(&dir.path().join("probe.stammbaum")).unwrap();
        Self { dir, s }
    }
    pub fn path(&self) -> PathBuf {
        self.s.path().to_path_buf()
    }
    /// Fremder Zugriff am Programm vorbei.
    pub fn raw(&self) -> Connection {
        Connection::open(self.path()).unwrap()
    }
    pub fn count(&self, table: &str) -> i64 {
        self.raw().query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0)).unwrap()
    }
    pub fn last_set(&self) -> i64 {
        self.raw().query_row("SELECT max(id) FROM change_set", [], |r| r.get(0)).unwrap()
    }
    pub fn sql(&mut self, sql: &str) -> stammbaum_core::Result<()> {
        self.s.edit(U, "Test", |tx| Ok(tx.execute_batch(sql)?))
    }
    pub fn rows(&self) -> Vec<(String, Vec<Value>)> {
        all_rows(&self.raw())
    }
    pub fn family(&mut self) -> Family {
        let anton = self.s.add_person(U, "Anton Beispiel", "M").unwrap();
        let couple = self.s.add_partner(U, anton, "Berta Probe").unwrap();
        let berta = self.s.family(couple).unwrap()["partner2"]["id"].as_i64().unwrap();
        let clara = self.s.add_child(U, couple, "Clara Beispiel", "W").unwrap();
        let dora = self.s.add_child(U, couple, "Dora Beispiel", "W").unwrap();
        Family { anton, berta, couple, clara, dora }
    }
}

pub struct Family {
    pub anton: i64,
    pub berta: i64,
    pub couple: i64,
    pub clara: i64,
    pub dora: i64,
}

/// Muss als verständliche Meldung abgelehnt werden, nicht als roher Datenbankfehler.
#[track_caller]
pub fn refused<T>(r: stammbaum_core::Result<T>) -> String {
    match r {
        Ok(_) => panic!("hätte abgelehnt werden müssen"),
        Err(Error::User(s)) => s,
        Err(e) => panic!("keine Meldung für Anwender: {e:?}"),
    }
}
