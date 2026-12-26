mod common;
use common::*;
use serde_json::Value;
use stammbaum_core::edit::Owner;

const PNG: &str = "iVBORw0KGgo="; // nur die Kennung
fn sheet(f: &Fx, c: i64) -> Value {
    f.s.family(c).unwrap()
}
fn kids(f: &Fx, c: i64) -> Vec<i64> {
    sheet(f, c)["children"].as_array().unwrap().iter().map(|k| k["id"].as_i64().unwrap()).collect()
}
/// Führt den letzten Vorgang zurück und prüft, dass alles genau wie vorher ist.
fn undoes(f: &mut Fx, run: impl FnOnce(&mut Fx)) {
    let before = f.rows();
    run(f);
    assert_ne!(f.rows(), before, "der Vorgang hat nichts geändert");
    let set = f.last_set();
    f.s.revert(U, set).unwrap();
    assert_eq!(f.rows(), before);
}

#[test]
fn children_can_be_inserted_moved_and_sorted() {
    let mut f = Fx::new();
    let k = f.family();
    let e = f.s.insert_child(U, k.couple, "Emil Beispiel", "M", 1).unwrap();
    assert_eq!(kids(&f, k.couple), [k.clara, e, k.dora]);
    undoes(&mut f, |f| f.s.move_child_to(U, k.couple, k.clara, 99).unwrap());
    f.s.move_child_to(U, k.couple, k.dora, 0).unwrap();
    assert_eq!(kids(&f, k.couple), [k.dora, k.clara, e]);
    let ohne = f.s.insert_child(U, k.couple, "Ohne Datum", "", 3).unwrap();
    let twin = f.s.insert_child(U, k.couple, "Zwilling Zwei", "", 4).unwrap();
    for (p, d) in [(k.dora, "?"), (k.clara, "nach 1920"), (e, "1920"), (twin, "nach 1920")] {
        f.s.set_field(U, "person", p, "birth_date", "", d).unwrap();
    }
    undoes(&mut f, |f| f.s.sort_children(U, k.couple).unwrap());
    f.s.sort_children(U, k.couple).unwrap();
    assert_eq!(kids(&f, k.couple), [ohne, e, k.clara, twin, k.dora]);
}

#[test]
fn partner_can_be_detached_and_attached_again() {
    let mut f = Fx::new();
    let k = f.family();
    undoes(&mut f, |f| f.s.detach_partner(U, k.couple, k.berta).unwrap());
    f.s.detach_partner(U, k.couple, k.berta).unwrap();
    assert_eq!(kids(&f, k.couple), [k.clara, k.dora], "Kinder bleiben beim anderen");
    assert!(sheet(&f, k.couple)["partner2"].is_null());
    refused(f.s.detach_partner(U, k.couple, k.berta));
    refused(f.s.attach_partner(U, k.couple, false, k.anton)); // mit sich selbst
    refused(f.s.attach_partner(U, k.couple, false, k.clara)); // eigenes Kind: Kreis
    refused(f.s.attach_partner(U, k.couple, true, k.berta)); // belegt
    f.s.attach_partner(U, k.couple, false, k.berta).unwrap();
    assert_eq!(sheet(&f, k.couple)["partner2"]["id"], k.berta);
}

#[test]
fn detaching_leaves_no_empty_marriage_but_keeps_facts() {
    let mut f = Fx::new();
    let a = f.s.add_person(U, "Anna Einzel", "W").unwrap();
    let b = f.s.add_person(U, "Bernd Einzel", "M").unwrap();
    refused(f.s.link_partners(U, a, a));
    let c = f.s.link_partners(U, a, b).unwrap();
    assert_eq!(sheet(&f, c)["partner1"]["id"], b, "Mann links");
    refused(f.s.link_partners(U, b, a));
    undoes(&mut f, |f| f.s.detach_partner(U, c, a).unwrap());
    f.s.detach_partner(U, c, a).unwrap();
    assert_eq!(f.count("couple"), 0);
    let c = f.s.link_partners(U, a, b).unwrap();
    f.s.set_field(U, "couple", c, "start_place", "", "Ulm").unwrap();
    f.s.detach_partner(U, c, a).unwrap();
    assert_eq!(f.count("couple"), 1, "der Heiratsort geht nicht verloren");
}

#[test]
fn preferred_partner_and_parents_decide_what_is_shown() {
    let mut f = Fx::new();
    let k = f.family();
    let second = f.s.add_partner(U, k.anton, "Zweite Frau").unwrap();
    assert_eq!(f.s.couple_for(k.anton).unwrap(), Some(k.couple));
    undoes(&mut f, |f| f.s.prefer_couple(U, k.anton, second).unwrap());
    f.s.prefer_couple(U, k.anton, second).unwrap();
    assert_eq!(f.s.couple_for(k.anton).unwrap(), Some(second));
    refused(f.s.prefer_couple(U, k.berta, second));

    let adoptive = f.s.add_more_parents(U, k.clara, Some(k.berta), false, ("Adoptiert", "Natürlich")).unwrap();
    assert_eq!(f.s.ancestors(k.clara, 1).unwrap()["father"]["id"], k.anton);
    f.s.prefer_parents(U, k.clara, adoptive).unwrap();
    let up = f.s.ancestors(k.clara, 1).unwrap();
    assert!(up["father"].is_null());
    assert_eq!(up["mother"]["id"], k.berta);
    refused(f.s.prefer_parents(U, k.dora, adoptive));
    refused(f.s.add_more_parents(U, k.anton, Some(k.clara), false, ("", "")));
}

#[test]
fn hidden_relation_and_calendar_mark_are_respected() {
    let mut f = Fx::new();
    let k = f.family();
    let link = f.s.person(k.clara).unwrap()["parent_links"][0]["id"].as_i64().unwrap();
    f.s.set_field(U, "child", link, "hide_father", "0", "1").unwrap();
    let up = f.s.ancestors(k.clara, 1).unwrap();
    assert!(up["father"].is_null() && up["mother"]["id"] == k.berta);
    let kids = |p| f.s.descendants(p, 1).unwrap()["couples"][0]["children"].as_array().unwrap().len();
    assert_eq!((kids(k.anton), kids(k.berta)), (1, 2));
    refused(f.s.set_field(U, "child", link, "hide_father", "1", "vielleicht"));
    f.s.set_field(U, "person", k.clara, "birth_date", "", "1.5.1920").unwrap();
    assert_eq!(f.s.calendar(5).unwrap().len(), 1);
    f.s.set_field(U, "person", k.clara, "no_calendar", "0", "1").unwrap();
    assert!(f.s.calendar(5).unwrap().is_empty());
    refused(f.s.set_field(U, "person", k.clara, "preferred_couple", "", "1"));
}

#[test]
fn pictures_notes_and_sources_of_persons_and_couples() {
    let mut f = Fx::new();
    let k = f.family();
    let one = f.s.add_media(U, Owner::Couple(k.couple), "Hochzeit", PNG).unwrap();
    let two = f.s.add_media(U, Owner::Couple(k.couple), "Kirche", PNG).unwrap();
    assert_eq!(f.count("blob"), 1, "gleicher Inhalt nur einmal");
    f.s.add_media(U, Owner::Person(k.anton), "Anton", PNG).unwrap();
    for bad in ["", "kein base64!"] {
        refused(f.s.add_media(U, Owner::Person(k.anton), "x", bad));
    }
    refused(f.s.add_media(U, Owner::Person(999), "x", PNG));
    f.s.prefer_media(U, one, "for_tree1", true).unwrap();
    f.s.prefer_media(U, two, "for_tree1", true).unwrap();
    refused(f.s.prefer_media(U, two, "title", true));
    f.s.order_media(U, &[two, one]).unwrap();
    let m = sheet(&f, k.couple)["media"].clone();
    assert_eq!((&m[0]["title"], &m[1]["title"]), (&"Kirche".into(), &"Hochzeit".into()));
    assert_eq!((m[0]["for_tree1"].as_i64(), m[1]["for_tree1"].as_i64()), (Some(1), Some(0)));
    undoes(&mut f, |f| f.s.delete_media(U, one).unwrap());

    let n = f.s.add_owned_note(U, Owner::Couple(k.couple), "Trauzeugen unbekannt").unwrap();
    undoes(&mut f, |f| f.s.delete_note(U, n).unwrap());

    let o = Owner::Couple(k.couple);
    f.s.set_source(U, o, "start", "", "Kirchenbuch Ulm").unwrap();
    refused(f.s.set_source(U, o, "start", "", "anderes")); // veraltet
    refused(f.s.set_source(U, o, "event14", "", "x"));
    refused(f.s.set_source(U, o, "unsinn", "", "x"));
    f.s.set_source(U, o, "start", "Kirchenbuch Ulm", "Standesamt Ulm").unwrap();
    assert_eq!(sheet(&f, k.couple)["sources"]["start"], "Standesamt Ulm");
    f.s.set_source(U, o, "start", "Standesamt Ulm", " ").unwrap();
    assert_eq!(f.count("source"), 0);

    // Der Verlauf eines Ehepartners zeigt auch, was an der Ehe hängt.
    let h = f.s.history(Some(k.berta), 500).unwrap();
    for t in ["media", "note", "source"] {
        assert!(h.iter().any(|r| r.table == t && r.subject == "Anton Beispiel und Berta Probe"), "{t}");
    }
    assert!(f.s.history(Some(k.clara), 500).unwrap().iter().all(|r| r.table != "source"));
}

#[test]
fn deleting_everyone_takes_the_marriage_and_its_attachments() {
    let mut f = Fx::new();
    let k = f.family();
    f.s.add_media(U, Owner::Couple(k.couple), "Hochzeit", PNG).unwrap();
    f.s.set_source(U, Owner::Couple(k.couple), "start", "", "Buch").unwrap();
    f.s.set_source(U, Owner::Person(k.anton), "birth", "", "Buch").unwrap();
    f.s.prefer_couple(U, k.anton, k.couple).unwrap();
    f.s.ignore_error(U, k.anton, "name", true).unwrap();
    undoes(&mut f, |f| f.s.delete_persons(U, &[k.anton, k.berta, k.clara, k.dora]).unwrap());
    f.s.delete_persons(U, &[k.anton, k.berta, k.clara, k.dora]).unwrap();
    assert!(f.rows().is_empty());
}

#[test]
fn settings_labels_and_ignored_errors() {
    let mut f = Fx::new();
    let k = f.family();
    f.s.set_setting(U, "husband", "Mann").unwrap();
    f.s.set_setting(U, "husband", "Gatte").unwrap();
    assert_eq!(f.s.setting("husband").unwrap().as_deref(), Some("Gatte"));
    f.s.set_setting(U, "husband", "").unwrap();
    assert!(f.s.settings().unwrap().is_empty());
    refused(f.s.set_labels(U, &["zu wenig".into()]));
    let mut l = vec![String::new(); 13];
    l[0] = "Taufe".into();
    f.s.set_labels(U, &l).unwrap();
    assert_eq!(f.s.event_labels().unwrap()[..2], ["Taufe", "Fakt 2"]);
    f.s.ignore_error(U, k.anton, "titel", true).unwrap();
    f.s.ignore_error(U, k.anton, "titel", true).unwrap();
    assert_eq!(f.count("ignored"), 1);
    undoes(&mut f, |f| f.s.reset_ignored(U).unwrap());
}
