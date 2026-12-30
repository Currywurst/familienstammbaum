mod common;
use common::*;
use serde_json::{json, Value};
use stammbaum_core::api::App;

#[test]
fn family_page_shows_partners_and_children_in_order() {
    let mut f = Fx::new();
    let k = f.family();
    f.s.move_child(U, k.couple, k.dora, true).unwrap();
    let v = f.s.family(k.couple).unwrap();
    assert_eq!((v["partner1"]["id"].as_i64(), v["partner2"]["id"].as_i64()), (Some(k.anton), Some(k.berta)));
    let kids: Vec<_> = v["children"].as_array().unwrap().iter().map(|c| c["id"].as_i64().unwrap()).collect();
    assert_eq!(kids, [k.dora, k.clara]);
    assert_eq!(f.s.couple_for(k.clara).unwrap(), Some(k.couple));
}

#[test]
fn nobody_becomes_their_own_ancestor() {
    let mut f = Fx::new();
    let k = f.family();
    let c2 = f.s.add_partner(U, k.clara, "Emil Schwieger").unwrap();
    let enkel = f.s.add_child(U, c2, "Frieda Schwieger", "W").unwrap();
    let c3 = f.s.add_partner(U, enkel, "Georg Letzter").unwrap();
    let digest = f.s.content_digest().unwrap();
    for (couple, person) in [(k.couple, k.anton), (k.couple, k.berta), (c2, k.anton), (c3, k.berta), (c3, enkel)] {
        refused(f.s.attach_child(U, couple, person));
    }
    refused(f.s.attach_child(U, k.couple, k.clara)); // schon Kind
    refused(f.s.attach_child(U, 999, k.clara));
    assert_eq!(f.s.content_digest().unwrap(), digest);
    // Verwandtenehe ist kein Kreis.
    f.s.attach_child(U, c3, k.dora).unwrap();
}

#[test]
fn siblings_are_attached_together_or_not_at_all() {
    let mut f = Fx::new();
    let k = f.family();
    let step = f.s.add_partner(U, k.anton, "Neue Frau").unwrap();
    f.s.attach_child_as(U, step, k.clara, true, Some(("Natürlich", "Stief"))).unwrap();
    let of = |f: &Fx, c| f.s.family(c).unwrap()["children"].as_array().unwrap().len();
    let all = of(&f, k.couple);
    assert!(all > 1 && of(&f, step) == all);
    // Ein Kind von Clara kann nicht Elternteil ihrer Geschwister und zugleich ihr eigenes werden.
    let c2 = f.s.add_partner(U, k.dora, "Emil Schwieger").unwrap();
    let digest = f.s.content_digest().unwrap();
    refused(f.s.attach_child_as(U, c2, k.clara, true, None)); // Dora wäre ihr eigenes Kind
    assert_eq!(f.s.content_digest().unwrap(), digest);
}

#[test]
fn cycle_through_second_parents_is_refused() {
    let mut f = Fx::new();
    let k = f.family();
    let adoptive = f.s.add_parents(U, k.clara).unwrap();
    let ada = f.s.fill_partner(U, adoptive, false, "Ada Pflege").unwrap();
    let c2 = f.s.add_partner(U, k.clara, "Emil Schwieger").unwrap();
    refused(f.s.attach_child(U, c2, ada));
}

#[test]
fn deleting_a_person_leaves_unrelated_families_alone() {
    let mut f = Fx::new();
    let k = f.family();
    let empty = f.s.add_parents(U, k.anton).unwrap();
    f.s.detach_child(U, empty, k.anton).unwrap();
    let p = f.s.add_person(U, "Paul Einzel", "M").unwrap();
    let own = f.s.add_parents(U, p).unwrap();
    f.s.delete_person(U, p).unwrap();
    assert!(f.s.family(empty).is_ok(), "fremdes leeres Paar bleibt");
    refused(f.s.family(own));
    refused(f.s.delete_person(U, p));
}

#[test]
fn placeholder_parents_do_not_become_the_first_page() {
    let mut f = Fx::new();
    let k = f.family();
    f.s.add_parents(U, k.anton).unwrap();
    assert_eq!(f.s.first_couple().unwrap(), Some(k.couple));
}

#[test]
fn filled_place_cannot_be_filled_twice() {
    let mut f = Fx::new();
    let k = f.family();
    let n = f.count("person");
    refused(f.s.fill_partner(U, k.couple, true, "Zu Viel"));
    refused(f.s.add_person(U, "  ", "M"));
    assert!(f.s.add_person(U, "Falsch", "X").is_err());
    assert!(f.s.set_event(U, k.anton, 14, "text", "", "x").is_err());
    assert_eq!(f.count("person"), n);
}

#[test]
fn trees_and_calendar() {
    let mut f = Fx::new();
    let k = f.family();
    f.s.set_field(U, "person", k.clara, "birth_date", "", "12. März 1921").unwrap();
    f.s.set_field(U, "person", k.dora, "birth_date", "", "März 1923").unwrap();
    f.s.set_field(U, "couple", k.couple, "start_date", "", "1.3.1919").unwrap();
    let a = f.s.ancestors(k.clara, 3).unwrap();
    assert_eq!((a["father"]["id"].as_i64(), a["mother"]["id"].as_i64()), (Some(k.anton), Some(k.berta)));
    assert_eq!(f.s.ancestors(k.clara, 0).unwrap()["more"], true);
    let d = f.s.descendants(k.anton, 1).unwrap();
    assert_eq!(d["couples"][0]["children"].as_array().unwrap().len(), 2);
    let c = f.s.calendar(3).unwrap();
    assert_eq!(c.len(), 2, "nur vollständige Daten");
    assert_eq!((&c[0]["day"], &c[1]["day"]), (&json!(1), &json!(12)));
}

fn reasons(app: &mut App) -> Vec<String> {
    let v = app.call("backups", Value::Null).unwrap();
    let mut r: Vec<_> = v.as_array().unwrap().iter().map(|b| b["reason"].as_str().unwrap().to_string()).collect();
    r.sort();
    r
}

#[test]
fn api_edits_undo_and_backups() {
    let dir = tempfile::tempdir().unwrap();
    let path = |n: &str| dir.path().join(n).display().to_string();
    let mut app = App::new(dir.path().join("plugins"));
    assert_eq!(app.call("status", json!({"user": U})).unwrap(), json!({"open": false}));
    refused(app.call("index", Value::Null));
    refused(app.call("gibt_es_nicht", Value::Null));
    app.call("new", json!({"path": path("a.stammbaum")})).unwrap();
    refused(app.call("new", json!({"path": path("a.stammbaum")})));
    let id = app.call("add_person", json!({"user": U, "name": "Anton Beispiel", "sex": "M"})).unwrap();
    app.call(
        "set_field",
        json!({"user": U, "table": "person", "id": id, "field": "city", "old": "", "new": "Musterstadt"}),
    )
    .unwrap();
    assert_eq!(app.call("status", json!({"user": U})).unwrap()["undo"], true);
    app.call("undo", json!({"user": U})).unwrap();
    assert_eq!(app.call("person", json!({"id": id})).unwrap()["city"], "");
    app.call("undo", json!({"user": U})).unwrap();
    refused(app.call("undo", json!({"user": U})));
    app.call("backup_now", Value::Null).unwrap();
    assert_eq!(reasons(&mut app), ["Hand"]);
    // Wechsel zu einer anderen Datei schließt die bisherige, also mit Sicherung.
    app.call("new", json!({"path": path("b.stammbaum")})).unwrap();
    app.call("open", json!({"path": path("a.stammbaum")})).unwrap();
    assert_eq!(reasons(&mut app), ["Hand", "Schließen", "Öffnen"]);
    app.close().unwrap();
    app.close().unwrap();
}

#[test]
fn failed_open_keeps_the_current_file() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(dir.path().join("plugins"));
    app.call("new", json!({"path": dir.path().join("a.stammbaum")})).unwrap();
    assert!(app.call("open", json!({"path": dir.path().join("fehlt.stammbaum")})).is_err());
    assert_eq!(app.call("status", json!({"user": U})).unwrap()["file"], "a");
}

/// Neue Familienseite: Vor der ersten Eingabe steht nichts in der Datei, danach alles in einem Schritt.
#[test]
fn start_family_creates_couple_and_person_at_once() {
    use stammbaum_core::model::{Origin, Role};
    let mut f = Fx::new();
    let k = f.family();
    let before = (f.count("couple"), f.count("person"));
    // Clara ist eine Frau, ihr Platz ist belegt; dabei entsteht nichts.
    refused(f.s.start_family(U, Origin::Partner(k.clara), Some((Role::Partner2, "Zu Viel", "W"))));
    refused(f.s.start_family(U, Origin::Partner(k.clara), Some((Role::Partner1, " ", "W"))));
    refused(f.s.start_family(U, Origin::Partner(9999), None));
    refused(f.s.start_family(U, Origin::Child(9999), Some((Role::Partner1, "Niemand", "W"))));
    assert_eq!((f.count("couple"), f.count("person")), before);
    let c = f.s.start_family(U, Origin::Partner(k.clara), Some((Role::Partner1, "Emil Neu", "W"))).unwrap();
    let page = f.s.family(c).unwrap();
    assert_eq!((page["partner1"]["name"].as_str(), page["partner1"]["sex"].as_str()), (Some("Emil Neu"), Some("M")));
    assert_eq!(page["partner2"]["id"], k.clara);
    let last = f.s.undo_candidate(U).unwrap().unwrap();
    f.s.revert(U, last).unwrap();
    assert_eq!((f.count("couple"), f.count("person")), before);
    let up = f.s.start_family(U, Origin::Child(k.anton), Some((Role::Child, "Bruder Beispiel", "M"))).unwrap();
    let kids = f.s.family(up).unwrap()["children"].clone();
    assert_eq!((kids.as_array().unwrap().len(), kids[1]["sex"].as_str()), (2, Some("M")));
    assert_eq!(f.s.couple_for(k.anton).unwrap(), Some(k.couple));
}
