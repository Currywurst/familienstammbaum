//! Umstellung älterer Dateien. Die Vorlage hat das Programm vor der Umstellung selbst geschrieben.
mod common;
use common::*;
use rusqlite::{types::Value, Connection};
use stammbaum_core::{backup, Store};
use std::path::{Path, PathBuf};

const TABLES: [&str; 12] = [
    "meta",
    "person",
    "couple",
    "child",
    "event",
    "event_label",
    "note",
    "media",
    "blob",
    "legacy_source",
    "change_set",
    "change",
];

fn old_file(dir: &Path) -> PathBuf {
    let p = dir.join("alt.stammbaum");
    std::fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/fassung2.stammbaum"), &p).unwrap();
    p
}
fn old_columns(c: &Connection, t: &str) -> Vec<String> {
    let mut q = c.prepare("SELECT name FROM pragma_table_info(?)").unwrap();
    q.query_map([t], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
}
fn dump(p: &Path, cols: &[(String, Vec<String>)]) -> Vec<Vec<Value>> {
    let c = Connection::open(p).unwrap();
    let mut out = Vec::new();
    for (t, cols) in cols {
        let mut q = c.prepare(&format!("SELECT {} FROM {t} ORDER BY 1", cols.join(", "))).unwrap();
        let rows = q.query_map([], |r| (0..cols.len()).map(|i| r.get(i)).collect()).unwrap();
        out.extend(rows.map(Result::unwrap));
    }
    out
}

#[test]
fn every_row_and_the_whole_history_survive() {
    let dir = tempfile::tempdir().unwrap();
    let p = old_file(dir.path());
    let before = std::fs::read(&p).unwrap();
    let c = Connection::open(&p).unwrap();
    let cols: Vec<_> = TABLES.iter().map(|t| (t.to_string(), old_columns(&c, t))).collect();
    drop(c);
    let old = dump(&p, &cols);
    assert!(old.len() >= 40);

    let mut s = Store::open(&p).unwrap();
    assert_eq!(dump(&p, &cols), old);
    // Die alte Fassung liegt unverändert bei den Sicherungen.
    let saved = backup::list(&backup::dir_for(&s)).unwrap();
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].reason, "Umstellung");
    assert_eq!(std::fs::read(backup::dir_for(&s).join(&saved[0].file)).unwrap(), before);
    // Nur Datei und Sicherungsordner, keine Reste.
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);

    // Alte Vorgänge lassen sich weiterhin zurücknehmen, obwohl sie die neuen Felder nicht kennen.
    let n = s.index().unwrap().len();
    let mut undone = 0;
    while let Some(set) = s.undo_candidate(U).unwrap() {
        s.revert(U, set).unwrap();
        undone += 1;
    }
    assert!(undone >= 10, "{undone}");
    assert!(n > 0 && s.index().unwrap().is_empty());
    // Zweites Öffnen stellt nichts mehr um.
    drop(s);
    let s = Store::open(&p).unwrap();
    assert_eq!(backup::list(&backup::dir_for(&s)).unwrap().len(), 1);
}

#[test]
fn numbers_of_deleted_rows_stay_reserved() {
    let dir = tempfile::tempdir().unwrap();
    let p = old_file(dir.path());
    let last: i64 = Connection::open(&p)
        .unwrap()
        .query_row("SELECT seq FROM sqlite_sequence WHERE name = 'person'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(Store::open(&p).unwrap().add_person(U, "Neu Hinzu", "").unwrap(), last + 1);
}

#[test]
fn old_backup_can_be_restored_into_the_new_format() {
    let dir = tempfile::tempdir().unwrap();
    let p = old_file(dir.path());
    let mut s = Store::open(&p).unwrap();
    let digest = s.content_digest().unwrap();
    s.add_person(U, "Später Dazu", "M").unwrap();
    let old = backup::list(&backup::dir_for(&s)).unwrap().pop().unwrap();
    backup::restore(&mut s, &old.file).unwrap();
    assert_eq!(s.content_digest().unwrap(), digest);
    let rest = std::fs::read_dir(backup::dir_for(&s)).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap());
    assert!(rest.into_iter().all(|n| n.ends_with(".stammbaum")));
}

#[test]
fn damaged_or_unwritable_old_file_is_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let p = old_file(dir.path());
    let mut bytes = std::fs::read(&p).unwrap();
    let n = bytes.len();
    bytes[n / 2..n / 2 + 4096].fill(0xaa);
    std::fs::write(&p, &bytes).unwrap();
    assert!(Store::open(&p).is_err());
    assert_eq!(std::fs::read(&p).unwrap(), bytes);

    // Sicherungsordner lässt sich nicht anlegen: dann keine Umstellung.
    let p = old_file(dir.path());
    let bytes = std::fs::read(&p).unwrap();
    std::fs::remove_dir_all(dir.path().join("Sicherungen")).ok();
    std::fs::write(dir.path().join("Sicherungen"), "im Weg").unwrap();
    assert!(Store::open(&p).is_err());
    assert_eq!(std::fs::read(&p).unwrap(), bytes);
}

#[test]
fn leftovers_of_an_interrupted_attempt_do_no_harm() {
    let dir = tempfile::tempdir().unwrap();
    let p = old_file(dir.path());
    std::fs::write(p.with_extension("umstellung"), "halb geschrieben").unwrap();
    assert!(Store::open(&p).unwrap().index().unwrap().len() > 1);
    assert!(!p.with_extension("umstellung").exists());
}

#[test]
fn a_file_in_use_is_not_converted() {
    let dir = tempfile::tempdir().unwrap();
    let p = old_file(dir.path());
    let other = Connection::open(&p).unwrap();
    other.execute_batch("BEGIN IMMEDIATE").unwrap();
    refused(Store::open(&p));
    drop(other);
    Store::open(&p).unwrap();
}
