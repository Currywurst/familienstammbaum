mod common;
use common::*;
use rusqlite::Connection;
use stammbaum_core::{backup, Store};
use std::collections::BTreeMap;
use std::path::Path;

/// Name und Inhalt aller Dateien eines Ordners.
fn snapshot(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap())
        .filter(|e| e.path().is_file())
        .map(|e| (e.file_name().into_string().unwrap(), std::fs::read(e.path()).unwrap()))
        .collect()
}

#[test]
fn backup_is_a_complete_verified_copy() {
    let mut f = Fx::new();
    f.family();
    let b = backup::create(&f.s, "Hand").unwrap();
    let dir = backup::dir_for(&f.s);
    assert_eq!(dir, f.dir.path().join("Sicherungen").join("probe"));
    assert_eq!(b.bytes, dir.join(&b.file).metadata().unwrap().len());
    let copy = Store::open(&dir.join(&b.file)).unwrap();
    assert_eq!(copy.content_digest().unwrap(), f.s.content_digest().unwrap());
    assert_eq!(snapshot(&dir).len(), 1, "keine Reste");
    assert_eq!(backup::list(&dir).unwrap()[0].reason, "Hand");
}

#[test]
fn unknown_reason_and_unwritable_place_are_errors() {
    let f = Fx::new();
    refused(backup::create(&f.s, "../x"));
    std::fs::write(f.dir.path().join("Sicherungen"), "im Weg").unwrap();
    assert!(backup::create(&f.s, "Hand").is_err());
}

#[test]
fn damaged_source_gives_no_backup() {
    let mut f = Fx::new();
    f.family();
    f.raw().execute_batch("PRAGMA foreign_keys = OFF; DROP TRIGGER person_guard_DELETE; DROP TRIGGER person_log_d; DELETE FROM person").unwrap();
    refused(backup::create(&f.s, "Hand"));
    assert!(snapshot(&backup::dir_for(&f.s)).is_empty());
}

#[test]
fn pruning_keeps_permanent_backups_and_recent_ones() {
    let f = Fx::new();
    let dir = backup::dir_for(&f.s);
    std::fs::create_dir_all(&dir).unwrap();
    let touch = |name: String| std::fs::write(dir.join(name), "x").unwrap();
    let mut permanent = Vec::new();
    for y in 2001..=2004 {
        for m in 1..=12 {
            for d in 1..=28 {
                for (h, r) in [(8, "Öffnen"), (17, "Schließen")] {
                    touch(format!("{y}-{m:02}-{d:02}_{h:02}-00-00.000_{r}.stammbaum"));
                }
            }
            for r in ["Hand", "Übernahme", "Wiederherstellung"] {
                let n = format!("{y}-{m:02}-01_12-00-00.000_{r}.stammbaum");
                touch(n.clone());
                permanent.push(n);
            }
        }
    }
    touch("fremde Datei.txt".into());
    touch("eigene_Kopie.stammbaum".into());
    let new = backup::create(&f.s, "Öffnen").unwrap();
    let left = snapshot(&dir);
    for p in &permanent {
        assert!(left.contains_key(p), "{p}");
    }
    for p in ["fremde Datei.txt", "eigene_Kopie.stammbaum", new.file.as_str()] {
        assert!(left.contains_key(p), "{p}");
    }
    let auto: Vec<_> = backup::list(&dir)
        .unwrap()
        .into_iter()
        .filter(|b| ["Öffnen", "Schließen"].contains(&b.reason.as_str()))
        .collect();
    assert!(auto[..20].iter().skip(1).all(|b| b.at.starts_with("2004-12")), "die jüngsten bleiben");
    for y in 2001..=2004 {
        for m in 1..=12 {
            assert!(auto.iter().any(|b| b.at.starts_with(&format!("{y}-{m:02}"))), "{y}-{m} fehlt");
        }
    }
    assert!(auto.len() < 130, "{} sind zu viele", auto.len());
    backup::create(&f.s, "Hand").unwrap();
    assert_eq!(snapshot(&dir).len(), left.len() + 1, "Aufräumen ist stabil");
}

#[test]
fn restore_returns_the_exact_state_and_saves_the_current_one() {
    let mut f = Fx::new();
    let k = f.family();
    let old = f.s.content_digest().unwrap();
    let b = backup::create(&f.s, "Hand").unwrap();
    f.s.delete_person(U, k.anton).unwrap();
    let new = f.s.content_digest().unwrap();
    let before = backup::restore(&mut f.s, &b.file).unwrap();
    assert_eq!(before.reason, "Wiederherstellung");
    assert_eq!(f.s.content_digest().unwrap(), old);
    assert_eq!(Store::open(&f.path()).unwrap().content_digest().unwrap(), old);
    // Danach weiter schreibbar, mit Historie und Verweisprüfung.
    f.s.set_field(U, "person", k.anton, "city", "", "Musterstadt").unwrap();
    assert!(f.s.add_note(U, 999, "x").is_err());
    backup::restore(&mut f.s, &before.file).unwrap();
    assert_eq!(f.s.content_digest().unwrap(), new);
}

#[test]
fn restore_accepts_only_names_from_the_own_list() {
    let mut f = Fx::new();
    f.family();
    let b = backup::create(&f.s, "Hand").unwrap();
    let foreign = f.dir.path().join("2020-01-01_00-00-00.000_Hand.stammbaum");
    std::fs::copy(f.path(), &foreign).unwrap();
    let digest = f.s.content_digest().unwrap();
    let up = format!("../../{}", foreign.file_name().unwrap().to_str().unwrap());
    let dotted = format!("./{}", b.file);
    for n in [foreign.to_str().unwrap(), &up, &dotted, "", ".."] {
        refused(backup::restore(&mut f.s, n));
    }
    assert_eq!(f.s.content_digest().unwrap(), digest);
}

#[test]
fn damaged_backup_is_not_restored() {
    let mut f = Fx::new();
    f.family();
    let b = backup::create(&f.s, "Hand").unwrap();
    let p = backup::dir_for(&f.s).join(&b.file);
    damage(&p);
    let digest = f.s.content_digest().unwrap();
    assert!(backup::restore(&mut f.s, &b.file).is_err());
    assert_eq!(f.s.content_digest().unwrap(), digest);
}

/// Überschreibt alle Seiten außer der ersten.
fn damage(p: &Path) {
    let mut raw = std::fs::read(p).unwrap();
    raw[4096..].fill(0xA5);
    std::fs::write(p, raw).unwrap();
}

#[test]
fn damaged_files_are_refused_on_open() {
    let mut f = Fx::new();
    f.family();
    let good = std::fs::read(f.path()).unwrap();
    let p = f.dir.path().join("kaputt.stammbaum");
    std::fs::write(&p, &good).unwrap();
    damage(&p);
    assert!(Store::open(&p).is_err());
    std::fs::write(&p, &good[..good.len() / 2]).unwrap();
    assert!(Store::open(&p).is_err());
    std::fs::write(&p, "").unwrap();
    refused(Store::open(&p));
    std::fs::write(&p, "kein SQLite ".repeat(100)).unwrap();
    refused(Store::open(&p));
    refused(Store::open(&f.dir.path().join("fehlt.stammbaum")));
    assert!(!f.dir.path().join("fehlt.stammbaum").exists());
}

#[test]
fn broken_references_and_other_versions_are_refused() {
    let mut f = Fx::new();
    f.family();
    f.raw().execute_batch("PRAGMA user_version = 99").unwrap();
    refused(Store::open(&f.path()));
    f.raw().execute_batch(&format!("PRAGMA user_version = {}", stammbaum_core::schema::VERSION)).unwrap();
    Store::open(&f.path()).unwrap();
    f.raw()
        .execute_batch(
            "PRAGMA foreign_keys = OFF; BEGIN; INSERT INTO change_set VALUES (99, 'x', 'x', 'x', NULL); INSERT INTO open_set VALUES (1, 99); \
             INSERT INTO note(person_id) VALUES (999); DELETE FROM open_set; COMMIT;",
        )
        .unwrap();
    refused(Store::open(&f.path()));
}

#[test]
fn foreign_sqlite_files_are_not_touched() {
    let dir = tempfile::tempdir().unwrap();
    for mode in ["DELETE", "WAL"] {
        let sub = dir.path().join(mode);
        std::fs::create_dir(&sub).unwrap();
        let c = Connection::open(dir.path().join(format!("{mode}.db"))).unwrap();
        c.execute_batch(&format!("PRAGMA journal_mode = {mode}; CREATE TABLE t(a); INSERT INTO t VALUES (1);"))
            .unwrap();
        // Kopie bei offener Verbindung: im WAL-Betrieb liegt noch ein Protokoll daneben.
        for (n, data) in snapshot(dir.path()).into_iter().filter(|(n, _)| n.starts_with(mode)) {
            std::fs::write(sub.join(n), data).unwrap();
        }
        let before = snapshot(&sub);
        refused(Store::open(&sub.join(format!("{mode}.db"))));
        assert!(snapshot(&sub) == before, "{mode}: fremde Datei wurde verändert");
    }
}

#[test]
fn create_never_overwrites() {
    let f = Fx::new();
    let before = std::fs::read(f.path()).unwrap();
    refused(Store::create(&f.path()));
    assert_eq!(std::fs::read(f.path()).unwrap(), before);
}
