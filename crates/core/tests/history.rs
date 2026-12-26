mod common;
use common::*;
use rusqlite::types::Value;
use stammbaum_core::{schema, sha256, Store};

/// Je eine Zeile in jeder Tabelle (id 1) und Ziele für andere Verweise (id 2).
const FULL: &str = "
INSERT INTO person(id, name) VALUES (1, 'Anton'), (2, 'Berta'), (3, 'Clara');
INSERT INTO couple(id, partner1) VALUES (1, 1), (2, 2);
INSERT INTO child(id, couple_id, person_id, position) VALUES (1, 1, 3, 1);
INSERT INTO event(id, person_id, slot) VALUES (1, 1, 1);
INSERT INTO event_label VALUES (1, 'Taufe');
INSERT INTO note(id, text) VALUES (1, 'Notiz');
INSERT INTO source(id, person_id, field, text) VALUES (1, 1, 'birth', 'Buch');
INSERT INTO ignored(id, person_id, code) VALUES (1, 1, 'name');
INSERT INTO setting(id, key, value) VALUES (1, 'husband', 'Mann');
INSERT INTO blob VALUES ('aa', x'01'), ('bb', x'02');
INSERT INTO media(id, mime, sha256) VALUES (1, 'image/bmp', 'aa');";

fn other_value(table: &str, col: &str) -> Value {
    match (table, col) {
        (_, "sex") => "W".to_string().into(),
        (_, "sha256") => "bb".to_string().into(),
        (_, "partner1") => 3.into(),
        (_, "partner2" | "person_id" | "couple_id" | "preferred_couple" | "slot") => 2.into(),
        (_, "position") => 7.into(),
        (_, "preferred" | "in_print" | "in_show") => 0.into(),
        (_, c) if ["no_", "hide_", "for_"].iter().any(|p| c.starts_with(p)) => 1.into(),
        _ => format!("neu {col}").into(),
    }
}

fn text(v: &Value) -> Option<String> {
    match v {
        Value::Null => None,
        Value::Integer(i) => Some(i.to_string()),
        Value::Text(s) => Some(s.clone()),
        v => panic!("{v:?}"),
    }
}

#[test]
fn table_list_covers_the_whole_schema() {
    let f = Fx::new();
    let c = f.raw();
    for (t, cols) in schema::TABLES {
        let mut q = c.prepare(&format!("SELECT name FROM pragma_table_info('{t}') WHERE name <> 'id'")).unwrap();
        let have: Vec<String> = q.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect();
        assert_eq!(have, *cols, "{t}");
    }
}

#[test]
fn every_column_is_recorded_and_revertible() {
    let mut f = Fx::new();
    f.sql(FULL).unwrap();
    for (t, cols) in schema::TABLES {
        for col in *cols {
            // Eine Quelle gehört immer genau einem: Der Besitzer wechselt nicht einzeln.
            if (*t, *col) == ("source", "couple_id") {
                continue;
            }
            let before = f.rows();
            let old: Value =
                f.raw().query_row(&format!("SELECT {col} FROM {t} WHERE id = 1"), [], |r| r.get(0)).unwrap();
            let new = other_value(t, col);
            assert_ne!(old, new, "{t}.{col}");
            f.s.edit(U, "Spalte", |tx| Ok(tx.execute(&format!("UPDATE {t} SET {col} = ? WHERE id = 1"), [&new])?))
                .unwrap();
            let set = f.last_set();
            let h: Vec<_> = f.s.history(None, 10).unwrap().into_iter().filter(|h| h.set_id == set).collect();
            assert_eq!(h.len(), 1, "{t}.{col}");
            let h = &h[0];
            assert_eq!((h.op.as_str(), h.table.as_str(), h.row_id, h.field.as_str()), ("U", *t, 1, *col));
            assert_eq!((&h.old, &h.new), (&text(&old), &text(&new)), "{t}.{col}");
            assert_eq!((h.user.as_str(), h.action.as_str()), (U, "Spalte"));
            assert_eq!(h.at.len(), 19);
            f.s.revert(U, set).unwrap();
            assert_eq!(f.rows(), before, "{t}.{col}");
        }
    }
}

#[test]
fn insert_and_delete_record_the_complete_row() {
    let mut f = Fx::new();
    f.sql(FULL).unwrap();
    f.sql("DELETE FROM source; DELETE FROM ignored; DELETE FROM setting; DELETE FROM media; DELETE FROM note; DELETE FROM event_label; DELETE FROM event; DELETE FROM child; DELETE FROM couple; DELETE FROM person;").unwrap();
    let h = f.s.history(None, 100).unwrap();
    for (t, cols) in schema::TABLES {
        for op in ["I", "D"] {
            let e = h.iter().find(|h| h.table == *t && h.op == op && h.row_id == 1).unwrap();
            let json = if op == "I" { &e.new } else { &e.old };
            let v: serde_json::Value = serde_json::from_str(json.as_ref().unwrap()).unwrap();
            let mut have: Vec<_> = v.as_object().unwrap().keys().map(String::as_str).collect();
            let mut want = cols.to_vec();
            have.sort_unstable();
            want.sort_unstable();
            assert_eq!(have, want, "{t} {op}");
        }
    }
}

#[test]
fn replace_inside_an_edit_records_the_lost_row() {
    let mut f = Fx::new();
    f.sql(FULL).unwrap();
    let before = f.rows();
    f.sql("INSERT OR REPLACE INTO event(person_id, slot, text) VALUES (1, 1, 'ersetzt')").unwrap();
    let set = f.last_set();
    let ops: Vec<_> = f.s.history(None, 10).unwrap().into_iter().filter(|h| h.set_id == set).map(|h| h.op).collect();
    assert_eq!(ops, ["I", "D"]);
    f.s.revert(U, set).unwrap();
    assert_eq!(f.rows(), before);
}

#[test]
fn raw_writes_are_rejected() {
    let mut f = Fx::new();
    f.sql(FULL).unwrap();
    let digest = f.s.content_digest().unwrap();
    let c = f.raw();
    for (t, cols) in schema::TABLES {
        let col = cols[0];
        for sql in [
            format!("UPDATE {t} SET {col} = {col}"),
            format!("DELETE FROM {t}"),
            format!("INSERT INTO {t} SELECT * FROM {t} WHERE id = 1"),
            format!("INSERT OR REPLACE INTO {t} SELECT * FROM {t} WHERE id = 1"),
        ] {
            let e = c.execute(&sql, []).expect_err(&sql).to_string();
            assert!(e.contains("Änderung ohne Historie"), "{sql}: {e}");
        }
    }
    assert_eq!(f.s.content_digest().unwrap(), digest);
}

#[test]
fn history_and_originals_are_immutable() {
    let mut f = Fx::new();
    f.sql(FULL).unwrap();
    // Wie bei der Übernahme zusammen mit fachlichen Zeilen; allein bliebe der Vorgang ohne Spur.
    f.sql("INSERT INTO person(name) VALUES ('Neu'); INSERT INTO legacy_source(name, imported_at, sha256, findings) VALUES ('ALT.FTW', 'x', 'aa', '')").unwrap();
    assert_eq!(f.count("legacy_source"), 1);
    let digest = f.s.content_digest().unwrap();
    let c = f.raw();
    for sql in [
        "UPDATE change SET new = 'gefälscht'",
        "UPDATE change_set SET user = 'jemand anders'",
        "UPDATE blob SET data = x'ff'",
        "UPDATE legacy_source SET name = 'x'",
        "DELETE FROM change",
        "DELETE FROM change_set",
        "DELETE FROM blob",
        "DELETE FROM legacy_source",
        // REPLACE löscht, ohne Lösch-Auslöser zu starten.
        "INSERT OR REPLACE INTO change VALUES (1, 1, 'I', 'person', 1, '', NULL, '{}')",
        "INSERT OR REPLACE INTO change_set VALUES (1, 'x', 'jemand anders', 'x', NULL)",
        "INSERT OR REPLACE INTO blob VALUES ('aa', x'ff')",
        "INSERT OR REPLACE INTO blob(rowid, sha256, data) VALUES (1, 'cc', x'ff')",
        "INSERT OR REPLACE INTO legacy_source VALUES (1, 'x', 'x', 'aa', '')",
        // Nachträglich dazugeschriebene Einträge.
        "INSERT INTO change(set_id, op, tbl, row_id, field) VALUES (1, 'U', 'person', 1, 'name')",
        "INSERT INTO blob VALUES ('dd', x'01')",
        "INSERT INTO legacy_source(name, imported_at, sha256, findings) VALUES ('x', 'x', 'aa', '')",
        "INSERT INTO open_set VALUES (1, 1)",
    ] {
        assert!(c.execute(sql, []).is_err(), "{sql}");
    }
    assert_eq!(f.s.content_digest().unwrap(), digest);
    // Auch ein Vorgang des Programms selbst darf das nicht.
    for sql in
        ["DELETE FROM change", "INSERT OR REPLACE INTO blob VALUES ('aa', x'ff')", "UPDATE open_set SET set_id = 1"]
    {
        assert!(f.sql(sql).is_err(), "{sql}");
    }
    assert_eq!(f.s.content_digest().unwrap(), digest);
}

#[test]
fn row_ids_cannot_change() {
    let mut f = Fx::new();
    f.sql(FULL).unwrap();
    for (t, _) in schema::TABLES {
        assert!(f.sql(&format!("UPDATE {t} SET id = 13 WHERE id = 1")).is_err(), "{t}");
    }
}

#[test]
fn file_without_its_triggers_is_refused() {
    let mut f = Fx::new();
    f.sql(FULL).unwrap();
    f.raw().execute_batch("DROP TRIGGER person_log_u_name").unwrap();
    refused(Store::open(&f.path()));
}

#[test]
fn failed_edit_rolls_back_entirely() {
    let mut f = Fx::new();
    let k = f.family();
    let (rows, digest) = (f.rows(), f.s.content_digest().unwrap());
    let r: stammbaum_core::Result<()> = f.s.edit(U, "Abbruch", |tx| {
        tx.execute("UPDATE person SET name = 'weg'", [])?;
        tx.execute("INSERT INTO note(person_id, text) VALUES (?, 'weg')", [k.anton])?;
        Err(stammbaum_core::Error::user("Absicht"))
    });
    assert_eq!(refused(r), "Absicht");
    // Fehler der Datenbank mitten im Vorgang.
    assert!(f.sql("UPDATE person SET name = 'weg'; INSERT INTO note(person_id) VALUES (999)").is_err());
    assert_eq!((f.rows(), f.s.content_digest().unwrap()), (rows, digest));
    assert_eq!(f.count("open_set"), 0);
    f.s.add_note(U, k.anton, "geht wieder").unwrap();
}

#[test]
fn panic_inside_an_edit_rolls_back() {
    let mut f = Fx::new();
    f.family();
    let digest = f.s.content_digest().unwrap();
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        f.s.edit(U, "x", |tx| -> stammbaum_core::Result<()> {
            tx.execute("UPDATE person SET name = 'weg'", [])?;
            panic!("Absicht")
        })
    }));
    assert!(r.is_err());
    assert_eq!(f.s.content_digest().unwrap(), digest);
}

#[test]
fn no_op_edits_leave_no_trace() {
    let mut f = Fx::new();
    let k = f.family();
    f.s.set_field(U, "person", k.anton, "birth_date", "", "um 1890").unwrap();
    f.sql("UPDATE person SET city = 'Musterstadt ' WHERE name = 'Anton Beispiel'").unwrap();
    let digest = f.s.content_digest().unwrap();
    f.s.set_field(U, "person", k.anton, "name", "Anton Beispiel", "Anton Beispiel").unwrap();
    f.s.set_field(U, "person", k.anton, "birth_date", "~1890", "um 1890").unwrap();
    // Unverändert zurückgegebene gespeicherte Werte sind keine Änderung.
    f.s.set_field(U, "person", k.anton, "birth_date", "~1890", "~1890").unwrap();
    f.s.set_field(U, "person", k.anton, "city", "Musterstadt ", "Musterstadt ").unwrap();
    f.s.set_event(U, k.anton, 1, "text", "", " ").unwrap();
    f.s.move_child(U, k.couple, k.clara, true).unwrap();
    f.s.move_child(U, k.couple, k.dora, false).unwrap();
    f.s.edit(U, "nichts", |_| Ok(())).unwrap();
    assert_eq!(f.s.content_digest().unwrap(), digest);
}

#[test]
fn stale_value_is_rejected() {
    let mut f = Fx::new();
    let k = f.family();
    f.s.set_field(U, "person", k.anton, "city", "", "Musterstadt").unwrap();
    f.s.set_event(U, k.anton, 1, "text", "", "St. Beispiel").unwrap();
    let digest = f.s.content_digest().unwrap();
    refused(f.s.set_field("Otto", "person", k.anton, "city", "", "Probedorf"));
    refused(f.s.set_event("Otto", k.anton, 1, "text", "", "anders"));
    refused(f.s.set_event("Otto", k.anton, 2, "text", "gab es nie", "anders"));
    refused(f.s.set_field("Otto", "person", 999, "city", "", "x"));
    assert_eq!(f.s.content_digest().unwrap(), digest);
}

#[test]
fn user_is_required_and_trimmed() {
    let mut f = Fx::new();
    refused(f.s.add_person("  ", "Anton Beispiel", "M"));
    assert_eq!(f.count("change_set"), 0);
    f.s.add_person("  Otto ", "Anton Beispiel", "M").unwrap();
    assert_eq!(f.s.history(None, 1).unwrap()[0].user, "Otto");
}

#[test]
fn set_field_only_touches_editable_known_fields() {
    let mut f = Fx::new();
    let k = f.family();
    let digest = f.s.content_digest().unwrap();
    for (t, id, field) in [
        ("person", k.anton, "id"),
        ("person", k.anton, "name = 'x' --"),
        ("change", 1, "new"),
        ("couple", k.couple, "partner1"),
        ("child", 1, "person_id"),
        ("media", 1, "sha256"),
    ] {
        refused(f.s.set_field(U, t, id, field, "", "1"));
    }
    refused(f.s.set_field(U, "person", k.anton, "birth_date", "", "31. Februar 1900"));
    assert_eq!(f.s.content_digest().unwrap(), digest);
}

#[test]
fn revert_update_insert_and_revert_of_revert() {
    let mut f = Fx::new();
    let k = f.family();
    let start = f.rows();
    f.s.set_field(U, "person", k.anton, "name", "Anton Beispiel", "Anton Neu").unwrap();
    let (set, changed) = (f.last_set(), f.rows());
    f.s.revert("Otto", set).unwrap();
    assert_eq!(f.rows(), start);
    f.s.revert(U, f.last_set()).unwrap();
    assert_eq!(f.rows(), changed);
    f.s.revert(U, set).unwrap();

    f.s.add_child(U, k.couple, "Emil Beispiel", "M").unwrap();
    f.s.revert(U, f.last_set()).unwrap();
    f.s.set_event(U, k.anton, 3, "date", "", "12.3.1921").unwrap();
    f.s.revert(U, f.last_set()).unwrap();
    assert_eq!(f.rows(), start);
    let n: i64 = f.raw().query_row("SELECT count(*) FROM change_set WHERE reverts = ?", [set], |r| r.get(0)).unwrap();
    assert_eq!(n, 2, "Zurücksetzen verweist auf den Vorgang");
}

#[test]
fn revert_of_delete_person_restores_exactly_the_same_rows() {
    let mut f = Fx::new();
    let k = f.family();
    let parents = f.s.add_parents(U, k.anton).unwrap();
    f.s.fill_partner(U, parents, true, "Gustav Beispiel").unwrap();
    f.s.add_partner(U, k.anton, "Hanna Zweite").unwrap();
    f.s.set_event(U, k.anton, 1, "date", "", "12. März 1921").unwrap();
    f.s.set_event(U, k.anton, 1, "text", "", "St. Beispiel").unwrap();
    f.s.set_event(U, k.anton, 13, "text", "", "zuletzt").unwrap();
    f.s.add_note(U, k.anton, "Zeile 1\r\nZeile 2\t\"Zitat\" 'x' \\ {} $.a \u{1} \u{7f} ß 😀 \u{0} Ende").unwrap();
    f.s.set_field(U, "person", k.anton, "height_cm", "", "007").unwrap();
    f.sql(&format!(
        "INSERT INTO blob VALUES ('aa', x'01'); INSERT INTO media(person_id, title, mime, sha256) VALUES ({}, 'Bild', 'image/bmp', 'aa')",
        k.anton
    ))
    .unwrap();
    let before = f.rows();
    f.s.delete_person(U, k.anton).unwrap();
    let set = f.last_set();
    refused(f.s.person(k.anton));
    assert!(f.s.family(k.couple).unwrap()["partner1"].is_null());
    // Danach Neues anzulegen darf das Wiederherstellen nicht verhindern.
    let new = f.s.add_person(U, "Zacharias Neu", "M").unwrap();
    f.s.delete_person(U, new).unwrap();
    f.s.revert(U, set).unwrap();
    assert_eq!(f.rows(), before);
}

#[test]
fn numbers_of_deleted_rows_are_never_reused() {
    let mut f = Fx::new();
    let a = f.s.add_person(U, "Anton Beispiel", "M").unwrap();
    f.s.add_note(U, a, "Notiz").unwrap();
    let before = f.rows();
    f.s.delete_person(U, a).unwrap();
    let set = f.last_set();
    let b = f.s.add_person(U, "Berta Probe", "W").unwrap();
    f.s.add_note(U, b, "andere Notiz").unwrap();
    assert_ne!(a, b);
    f.s.revert(U, set).unwrap();
    assert!(before.iter().all(|r| f.rows().contains(r)));
    assert_eq!(f.s.person(b).unwrap()["name"], "Berta Probe");
    assert!(f.s.history(Some(b), 100).unwrap().iter().all(|h| h.subject != "Anton Beispiel"));
}

#[test]
fn conflicting_reverts_are_refused() {
    let mut f = Fx::new();
    let k = f.family();
    // Feld wurde später erneut geändert.
    f.s.set_field(U, "person", k.anton, "city", "", "Musterstadt").unwrap();
    let field = f.last_set();
    f.s.set_field(U, "person", k.anton, "city", "Musterstadt", "Probedorf").unwrap();
    // Angelegte Person wurde später bearbeitet.
    let p = f.s.add_person(U, "Paul Einzel", "M").unwrap();
    let edited = f.last_set();
    f.s.set_field(U, "person", p, "city", "", "Musterstadt").unwrap();
    // Angelegte Person bekam später eine Notiz.
    let q = f.s.add_person(U, "Quirin Einzel", "M").unwrap();
    let referenced = f.last_set();
    f.s.add_note(U, q, "Notiz").unwrap();
    // Gelöschtes Ereignis, dessen Zeile inzwischen neu belegt ist.
    f.s.set_event(U, k.anton, 1, "text", "", "alt").unwrap();
    f.sql("DELETE FROM event").unwrap();
    let deleted = f.last_set();
    f.s.set_event(U, k.anton, 1, "text", "", "neu").unwrap();
    let digest = f.s.content_digest().unwrap();
    for set in [field, edited, referenced, deleted, 9999] {
        refused(f.s.revert(U, set));
        assert_eq!(f.s.content_digest().unwrap(), digest);
    }
    f.s.add_note(U, q, "Datei bleibt benutzbar").unwrap();
}

#[test]
fn revert_cannot_create_an_ancestor_cycle() {
    let mut f = Fx::new();
    let k = f.family();
    let couple = f.s.add_partner(U, k.clara, "Emil Schwieger").unwrap();
    f.s.detach_child(U, k.couple, k.clara).unwrap();
    let set = f.last_set();
    f.s.attach_child(U, couple, k.anton).unwrap();
    let digest = f.s.content_digest().unwrap();
    refused(f.s.revert(U, set));
    assert_eq!(f.s.content_digest().unwrap(), digest);
}

#[test]
fn import_cannot_be_reverted_or_undone() {
    for action in [stammbaum_core::import::ACTION, "GEDCOM-Import", "Aus anderer Familiendatei kopiert"] {
        let mut f = Fx::new();
        f.s.edit(U, action, |tx| Ok(tx.execute_batch(FULL)?)).unwrap();
        refused(f.s.revert(U, f.last_set()));
        assert_eq!(f.s.undo_candidate(U).unwrap(), None);
    }
}

#[test]
fn undo_walks_back_through_own_edits() {
    let mut f = Fx::new();
    let mut states = vec![f.rows()];
    let a = f.s.add_person(U, "Anton Beispiel", "M").unwrap();
    states.push(f.rows());
    f.s.set_field(U, "person", a, "city", "", "Musterstadt").unwrap();
    states.push(f.rows());
    f.s.set_field(U, "person", a, "city", "Musterstadt", "Probedorf").unwrap();
    f.s.add_person("Otto", "Fremde Änderung", "").unwrap();
    f.s.revert("Otto", f.last_set()).unwrap();
    while let Some(want) = states.pop() {
        let set = f.s.undo_candidate(U).unwrap().unwrap();
        f.s.revert(U, set).unwrap();
        assert_eq!(f.rows(), want);
    }
    assert_eq!(f.s.undo_candidate(U).unwrap(), None);
    assert_eq!(f.s.undo_candidate("Otto").unwrap(), None);
}

#[test]
fn history_of_a_person_covers_everything_around_them() {
    let mut f = Fx::new();
    let k = f.family();
    let stranger = f.s.add_person(U, "Fremde Person", "").unwrap();
    f.s.add_note(U, stranger, "gehört nicht dazu").unwrap();
    f.s.set_event(U, stranger, 1, "text", "", "auch nicht").unwrap();
    f.s.set_event(U, k.anton, 1, "text", "", "erst").unwrap();
    f.s.set_event(U, k.anton, 1, "text", "erst", "dann").unwrap();
    let note = f.s.add_note(U, k.anton, "Notiz").unwrap();
    f.s.set_field(U, "note", note, "text", "Notiz", "Notiz neu").unwrap();
    f.s.set_field(U, "couple", k.couple, "start_place", "", "Musterstadt").unwrap();
    f.s.move_child(U, k.couple, k.dora, true).unwrap();
    f.sql(&format!(
        "INSERT INTO blob VALUES ('aa', x'01'); INSERT INTO media(id, person_id, title, mime, sha256) VALUES (5, {}, '', 'image/bmp', 'aa')",
        k.anton
    ))
    .unwrap();
    f.s.set_field(U, "media", 5, "title", "", "Porträt").unwrap();

    let check = |f: &Fx| {
        let h = f.s.history(Some(k.anton), 1000).unwrap();
        let has = |op: &str, t: &str, field: &str, new: &str| {
            assert!(
                h.iter().any(|h| h.op == op
                    && h.table == t
                    && h.field == field
                    && h.new.as_deref().unwrap_or("").contains(new)),
                "{op} {t} {field} {new}"
            )
        };
        has("I", "person", "", "Anton");
        has("U", "event", "text", "dann");
        has("U", "note", "text", "Notiz neu");
        has("U", "media", "title", "Porträt");
        has("I", "couple", "", "");
        has("U", "couple", "start_place", "Musterstadt");
        has("I", "child", "", &format!("\"person_id\":{}", k.clara));
        has("U", "child", "position", "1");
        assert!(!h.iter().any(|h| h.table == "person" && h.row_id != k.anton));
        assert!(!h.iter().any(|h| h.new.as_deref().is_some_and(|n| n.contains("nicht"))));
        h.len()
    };
    let before = check(&f);
    f.s.delete_person(U, k.anton).unwrap();
    let after = check(&f);
    // Person, Ereignis, Notiz, Bild gelöscht und Platz im Paar geleert.
    assert_eq!(after, before + 5);
    let h = f.s.history(Some(k.anton), 5).unwrap();
    assert!(h.iter().all(|h| h.action == "Person gelöscht"));
    assert!(h.iter().any(|h| h.table == "couple" && h.field == "partner1" && h.new.is_none()));
}

#[test]
fn history_survives_reopening() {
    let mut f = Fx::new();
    f.family();
    let digest = f.s.content_digest().unwrap();
    let s = Store::open(&f.path()).unwrap();
    assert_eq!(s.content_digest().unwrap(), digest);
    assert_eq!(s.history(None, 1000).unwrap().len() as i64, f.count("change"));
    assert_eq!(sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
}

#[test]
fn identical_original_is_stored_once() {
    let mut f = Fx::new();
    f.sql(FULL).unwrap();
    // So legt die Übernahme mehrfach verwendete Bilder ab.
    f.sql(
        "INSERT OR IGNORE INTO blob VALUES ('aa', x'01'); INSERT INTO media(mime, sha256) VALUES ('image/bmp', 'aa')",
    )
    .unwrap();
    assert_eq!((f.count("blob"), f.count("media")), (2, 2));
}
