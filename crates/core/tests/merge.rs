mod common;
use common::*;
use stammbaum_core::edit::Owner;
use stammbaum_core::Store;
use std::collections::BTreeSet;

fn take(f: &[&str]) -> Vec<String> {
    f.iter().map(|s| s.to_string()).collect()
}

#[test]
fn merging_keeps_everything_and_can_be_undone() {
    let mut f = Fx::new();
    let k = f.family();
    // Zweite Anlage derselben Eheleute mit einem weiteren Kind.
    let anton2 = f.s.add_person(U, "Anton Beispiel", "M").unwrap();
    let c2 = f.s.add_partner(U, anton2, "Berta Probe").unwrap();
    let berta2 = f.s.family(c2).unwrap()["partner2"]["id"].as_i64().unwrap();
    let emil = f.s.add_child(U, c2, "Emil Beispiel", "M").unwrap();
    let eltern = f.s.add_parents(U, anton2).unwrap();
    for (p, col, v) in [
        (k.anton, "city", "Ulm"),
        (anton2, "city", "Neu-Ulm"),
        (anton2, "occupation", "Bäcker"),
        (k.anton, "phone", "1"),
        (anton2, "phone", "2"),
    ] {
        f.s.set_field(U, "person", p, col, "", v).unwrap();
    }
    f.s.set_event(U, k.anton, 1, "date", "", "1900").unwrap();
    f.s.set_event(U, anton2, 1, "text", "", "St. Georg").unwrap();
    f.s.set_event(U, anton2, 2, "text", "", "Firmung").unwrap();
    f.s.add_note(U, k.anton, "gleich").unwrap();
    f.s.add_note(U, anton2, "gleich").unwrap();
    f.s.add_note(U, anton2, "nur hier").unwrap();
    f.s.set_source(U, Owner::Person(k.anton), "birth", "", "Buch A").unwrap();
    f.s.set_source(U, Owner::Person(anton2), "birth", "", "Buch B").unwrap();
    f.s.set_field(U, "couple", k.couple, "start_date", "", "1920").unwrap();
    f.s.set_field(U, "couple", c2, "start_date", "", "1921").unwrap();
    f.s.set_field(U, "couple", c2, "start_place", "", "Ulm").unwrap();
    f.s.prefer_couple(U, anton2, c2).unwrap();

    let before = f.rows();
    f.s.merge_persons(U, k.anton, anton2, &take(&["phone"])).unwrap();
    let first = f.last_set();
    let p = f.s.person(k.anton).unwrap();
    assert_eq!((&p["city"], &p["occupation"], &p["phone"]), (&"Ulm".into(), &"Bäcker".into(), &"2".into()));
    assert_eq!((&p["events"][0]["date"], &p["events"][0]["text"]), (&"1900".into(), &"St. Georg".into()));
    assert_eq!(p["events"][1]["text"], "Firmung");
    assert_eq!(p["notes"].as_array().unwrap().len(), 2);
    assert_eq!(p["sources"]["birth"], "Buch A\nBuch B");
    assert_eq!(p["parents"][0], eltern);
    assert_eq!(p["couples"].as_array().unwrap().len(), 2, "Berta gibt es noch doppelt");

    f.s.merge_persons(U, k.berta, berta2, &[]).unwrap();
    let fam = f.s.family(k.couple).unwrap();
    assert_eq!(f.count("couple"), 2, "Ehe und Eltern von Anton");
    assert_eq!((&fam["start_date"], &fam["start_place"]), (&"1920".into(), &"Ulm".into()));
    assert!(fam["notes"][0]["text"].as_str().unwrap().contains("Heiratsdatum: 1921"), "nichts geht still verloren");
    let kids: Vec<_> = fam["children"].as_array().unwrap().iter().map(|c| c["id"].as_i64().unwrap()).collect();
    assert_eq!(kids, [k.clara, k.dora, emil]);

    let set = f.last_set();
    f.s.revert(U, set).unwrap();
    f.s.revert(U, first).unwrap();
    assert_eq!(f.rows(), before);
}

#[test]
fn impossible_merges_are_refused_without_trace() {
    let mut f = Fx::new();
    let k = f.family();
    let before = f.s.content_digest().unwrap();
    refused(f.s.merge_persons(U, k.anton, k.anton, &[]));
    refused(f.s.merge_persons(U, k.anton, k.berta, &[]));
    refused(f.s.merge_persons(U, k.anton, k.clara, &[])); // Vater und Tochter
    refused(f.s.merge_persons(U, k.clara, k.anton, &[]));
    refused(f.s.merge_persons(U, k.anton, 999, &[]));
    assert_eq!(f.s.content_digest().unwrap(), before);
    // Geschwister, die in Wahrheit eine Person sind.
    f.s.merge_persons(U, k.clara, k.dora, &[]).unwrap();
    assert_eq!(f.count("child"), 1);
}

#[test]
fn appending_a_file_adds_it_completely() {
    let mut a = Fx::new();
    a.family();
    a.s.set_labels(U, &["Taufe", "", "", "", "", "", "", "", "", "", "", "", ""].map(String::from)).unwrap();
    let mut b = Fx::new();
    let k = b.family();
    b.s.set_labels(U, &["Firmung", "Taufe", "", "", "", "", "", "", "", "", "", "", ""].map(String::from)).unwrap();
    b.s.set_event(U, k.clara, 1, "text", "", "Dom").unwrap();
    b.s.set_event(U, k.clara, 2, "text", "", "St. Georg").unwrap();
    b.s.add_media(U, Owner::Couple(k.couple), "Hochzeit", "iVBORw0KGgo=").unwrap();
    b.s.set_source(U, Owner::Person(k.clara), "birth", "", "Buch").unwrap();
    b.s.prefer_couple(U, k.anton, k.couple).unwrap();
    let before = a.rows();
    let r = a.s.append(U, "Datei angehängt", &b.s, None).unwrap();
    assert_eq!((r.persons, r.couples, r.media, a.count("person"), a.count("child")), (4, 1, 1, 8, 4));
    let clara = a.s.person(r.ids[2]).unwrap();
    let labels = a.s.event_labels().unwrap();
    let named = |l: &str| {
        let slot = labels.iter().position(|x| x == l).unwrap() as i64 + 1;
        clara["events"].as_array().unwrap().iter().find(|e| e["slot"] == slot).unwrap()["text"].clone()
    };
    assert_eq!((named("Taufe"), named("Firmung")), ("St. Georg".into(), "Dom".into()));
    assert_eq!(clara["sources"]["birth"], "Buch");
    let set = a.last_set();
    a.s.revert(U, set).unwrap();
    assert_eq!(a.rows(), before);
}

#[test]
fn facts_without_a_free_field_become_notes() {
    let mut a = Fx::new();
    a.family();
    a.s.set_labels(U, &std::array::from_fn::<_, 13, _>(|i| format!("Feld {i}"))).unwrap();
    let mut b = Fx::new();
    let k = b.family();
    b.s.set_labels(U, &std::array::from_fn::<_, 13, _>(|i| format!("Anders {i}"))).unwrap();
    b.s.set_event(U, k.clara, 1, "date", "", "3.4.1930").unwrap();
    let r = a.s.append(U, "Datei angehängt", &b.s, None).unwrap();
    assert_eq!(a.s.person(r.ids[2]).unwrap()["notes"][0]["text"], "Anders 0: 3. April 1930");
}

#[test]
fn a_selection_carries_nothing_about_others() {
    let mut f = Fx::new();
    let k = f.family();
    f.s.add_note(U, k.dora, "Geheimnis von Dora").unwrap();
    let path = f.dir.path().join("teil.stammbaum");
    let mut part = Store::create(&path).unwrap();
    let r = part.append(U, "Kopie", &f.s, Some(&BTreeSet::from([k.anton, k.clara]))).unwrap();
    assert_eq!((r.persons, r.couples), (2, 1));
    drop(part);
    let raw = std::fs::read(&path).unwrap();
    for word in ["Dora", "Berta", "Geheimnis"] {
        assert!(!raw.windows(word.len()).any(|w| w == word.as_bytes()), "{word}");
    }
    assert_eq!(Store::open(&path).unwrap().index().unwrap().len(), 2);
}
