mod common;
use common::*;
use serde_json::{json, Value};
use stammbaum_core::edit::Owner;
use stammbaum_core::{gedcom, Store};
use std::collections::BTreeSet;
use std::path::Path;

/// Fachlicher Inhalt ohne Nummern und Verwaltungsspalten.
fn content(s: &Store) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let clean = |v: &Value| {
        let mut v = v.clone();
        let m = v.as_object_mut().unwrap();
        for k in [
            "id",
            "person_id",
            "couple_id",
            "source",
            "position",
            "couples",
            "parents",
            "parent_links",
            "in_print",
            "in_show",
            "for_tree1",
            "for_tree2",
            "for_tree3",
            "for_label",
            "for_sheet",
            "preferred_couple",
            "no_calendar",
        ] {
            m.remove(k);
        }
        v
    };
    for r in s.index().unwrap() {
        let p = s.person(r.id).unwrap();
        let mut c = clean(&p);
        for k in ["events", "notes", "media"] {
            c[k] = p[k].as_array().unwrap().iter().map(clean).collect();
        }
        c["eltern"] = p["parent_links"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| json!([l["father"], l["mother"], l["father_relation"], l["mother_relation"], l["preferred"]]))
            .collect();
        c["ehen"] = p["couples"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| {
                let f = s.family(e.as_i64().unwrap()).unwrap();
                let mut e = clean(&f);
                for k in ["notes", "media"] {
                    e[k] = f[k].as_array().unwrap().iter().map(clean).collect();
                }
                e["preferred"] = (p["preferred_couple"] == f["id"]).into();
                for k in ["partner1", "partner2"] {
                    e[k] = f[k]["name"].clone();
                }
                e["children"] = f["children"].as_array().unwrap().iter().map(|k| k["name"].clone()).collect();
                e
            })
            .collect();
        out.push(c.to_string());
    }
    out.sort();
    out
}

fn rich() -> Fx {
    let mut f = Fx::new();
    let k = f.family();
    let mut labels: Vec<String> = ["Taufe", "Firmung", "Trauzeugen"].map(String::from).into();
    labels.resize(13, String::new());
    f.s.set_labels(U, &labels).unwrap();
    for (c, v) in [
        ("name", "Clara Müller/Schmidt"),
        ("alias", "Klärchen"),
        ("title", "Dr."),
        ("birth_date", "12.3.1921"),
        ("birth_place", "Ulm @ Donau"),
        ("death_date", "um 1990"),
        ("cause_of_death", "Alter"),
        ("occupation", "Lehrerin"),
        ("reference_no", "A-7"),
        ("medical", "keine\nzweite Zeile"),
        ("height_cm", "50"),
        ("weight_g", "3400"),
        ("street1", "Weg 1"),
        ("street2", "Hof"),
        ("city", "Ulm"),
        ("region", "BW"),
        ("postcode", "89073"),
        ("country", "D"),
        ("phone", "0731"),
    ] {
        let old = f.s.person(k.clara).unwrap()[c].as_str().unwrap().to_string();
        f.s.set_field(U, "person", k.clara, c, &old, v).unwrap();
    }
    f.s.set_field(U, "person", k.dora, "name", "Dora Beispiel", "Dora \\von der Heide\\").unwrap();
    f.s.set_field(U, "person", k.dora, "birth_date", "", "?").unwrap();
    f.s.set_field(U, "person", k.anton, "birth_date", "", "18. November").unwrap();
    // Sterbeort ohne Datum: Das Datum bleibt leer und wird nicht zu „?“.
    f.s.set_field(U, "person", k.berta, "death_place", "", "Ulm").unwrap();
    f.s.set_event(U, k.clara, 1, "date", "", "1.4.1921").unwrap();
    f.s.set_event(U, k.clara, 1, "text", "", "St. Georg").unwrap();
    f.s.set_event(U, k.clara, 3, "text", "", "Max und Moritz").unwrap();
    f.s.add_note(U, k.clara, &format!("Absatz eins\n\n{}", "langer Text mit ß und Leerzeichen ".repeat(30))).unwrap();
    f.s.set_source(U, Owner::Person(k.clara), "birth", "", "Kirchenbuch\nSeite 3").unwrap();
    f.s.set_source(U, Owner::Person(k.clara), "event1", "", "Taufbuch").unwrap();
    f.s.set_source(U, Owner::Person(k.clara), "cause", "", "Totenschein").unwrap();
    f.s.add_media(U, Owner::Person(k.clara), "Porträt", "iVBORw0KGgo=").unwrap();
    f.s.add_media(U, Owner::Couple(k.couple), "Hochzeit", "R0lGODlh").unwrap();
    for (c, v) in [
        ("start_date", "vor 1920"),
        ("start_place", "Ulm"),
        ("end_date", "1950"),
        ("end_status", "Trennung"),
        ("other_date", "1919"),
        ("other_place", "Verlobung"),
        ("reference_no", "E 12"),
    ] {
        f.s.set_field(U, "couple", k.couple, c, "", v).unwrap();
    }
    f.s.add_owned_note(U, Owner::Couple(k.couple), "Große Feier").unwrap();
    let second = f.s.add_partner(U, k.anton, "Zoe Zweite").unwrap();
    f.s.set_field(U, "couple", second, "end_status", "", "Scheidung").unwrap();
    f.s.prefer_couple(U, k.anton, second).unwrap();
    let up = f.s.add_more_parents(U, k.clara, None, true, ("Adoptiert", "Pflege")).unwrap();
    f.s.fill_partner(U, up, true, "Adam Pflege").unwrap();
    f.s.prefer_parents(U, k.clara, up).unwrap();
    f
}

#[test]
fn own_files_come_back_unchanged() {
    let f = rich();
    for ansi in [false, true] {
        let ged = f.dir.path().join(format!("probe{ansi}.ged"));
        let r = gedcom::export(&f.s, &ged, None, ansi).unwrap();
        assert_eq!((r.persons, r.families, r.media, r.replaced), (6, 3, 2, 0));
        let new = f.dir.path().join(format!("neu{ansi}.stammbaum"));
        let i = gedcom::import(&ged, &new, U).unwrap();
        assert_eq!((i.persons, i.couples, i.media, i.findings.len()), (6, 3, 2, 0), "{:?}", i.findings);
        let back = Store::open(&new).unwrap();
        for (a, b) in content(&f.s).iter().zip(content(&back)) {
            assert_eq!(*a, b);
        }
        assert_eq!(back.event_labels().unwrap(), f.s.event_labels().unwrap());
    }
}

#[test]
fn selection_and_guards() {
    let f = rich();
    let ids: BTreeSet<i64> =
        f.s.index()
            .unwrap()
            .iter()
            .filter(|r| r.name.starts_with("Beispiel") || r.name.starts_with("Probe"))
            .map(|r| r.id)
            .collect();
    let ged = f.dir.path().join("teil.ged");
    let r = gedcom::export(&f.s, &ged, Some(&ids), false).unwrap();
    assert_eq!((r.persons, r.families), (2, 1));
    let text = std::fs::read_to_string(&ged).unwrap();
    assert!(!text.contains("Clara") && !text.contains("Zoe"));
    refused(gedcom::export(&f.s, &f.path(), None, false)); // nie über eine Familiendatei
    assert!(Store::open(&f.path()).is_ok());
}

fn read(dir: &Path, name: &str, body: &str) -> (Store, Vec<String>) {
    let ged = dir.join(format!("{name}.ged"));
    std::fs::write(&ged, body).unwrap();
    let to = dir.join(format!("{name}.stammbaum"));
    let r = gedcom::import(&ged, &to, U).unwrap();
    (Store::open(&to).unwrap(), r.findings)
}

#[test]
fn foreign_files_lose_nothing() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("geheim.txt"), "x").unwrap();
    let (s, findings) = read(dir.path(), "fremd", "0 HEAD\n1 SOUR Anderes\n1 CHAR UTF-8\n0 @I1@ INDI\n1 NAME Eva /van der Berg/\n2 GIVN Eva\n1 NAME Evi /Berg/\n\
1 SEX F\n1 BIRT\n2 DATE BET 1 MAY 1900 AND 1910\n2 PLAC Köln\n2 SOUR @S1@\n3 PAGE 12\n1 DEAT Y\n1 BURI\n2 DATE 3 MAY 1980\n2 PLAC Bonn\n1 HOBI Segeln\n2 DATE 1930\n\
1 NOTE @N1@\n1 FAMS @F1@\n1 OBJE\n2 FILE ../../etc/passwd\n1 OBJE\n2 FILE /etc/passwd\n0 @I2@ INDI\n1 NAME Otto //\n1 SEX M\n1 FAMS @F1@\n0 @I3@ INDI\n1 NAME Kind /Berg/\n1 FAMC @F1@\n\
0 @F1@ FAM\n1 WIFE @I1@\n1 MARR\n2 DATE 1 JUN 1925\n1 CENS\n2 DATE 1930\n1 CHIL @I9@\n0 @S1@ SOUR\n1 TITL Kirchenbuch\n1 AUTH Pfarrer\n0 @N1@ NOTE Erste Zeile\n1 CONT zweite\n0 @X1@ QUATSCH\n0 TRLR\n");
    let all = s.index().unwrap();
    let eva = s.person(all.iter().find(|r| r.name == "van der Berg, Eva").unwrap().id).unwrap();
    assert_eq!(
        (&eva["birth_place"], &eva["birth_date"], &eva["death_date"]),
        (&"Köln".into(), &"".into(), &"?".into())
    );
    assert_eq!(eva["sources"]["birth"], "Kirchenbuch\nPfarrer\n12");
    let notes = eva["notes"].to_string();
    for t in ["BET 1 MAY 1900 AND 1910", "Segeln", "Evi Berg", "Erste Zeile\\nzweite", "/etc/passwd"] {
        assert!(notes.contains(t), "{t}: {notes}");
    }
    assert!(eva["media"].as_array().unwrap().is_empty(), "nichts von außerhalb des Ordners");
    assert_eq!(s.event_labels().unwrap()[0], "Beerdigung");
    let f = s.family(eva["couples"][0].as_i64().unwrap()).unwrap();
    assert_eq!((&f["partner1"]["name"], &f["children"][0]["name"]), (&"Otto".into(), &"Kind Berg".into()));
    assert!(f["notes"].to_string().contains("CENS"));
    assert!(findings.iter().any(|x| x.contains("@I9@")) && findings.iter().any(|x| x.contains("QUATSCH")));
}

#[test]
fn circles_and_nonsense_do_not_get_in() {
    let dir = tempfile::tempdir().unwrap();
    let (s, findings) = read(dir.path(), "kreis", "0 HEAD\n0 @I1@ INDI\n1 NAME A /A/\n0 @I2@ INDI\n1 NAME B /B/\n0 @F1@ FAM\n1 HUSB @I1@\n1 CHIL @I2@\n0 @F2@ FAM\n1 HUSB @I2@\n1 CHIL @I1@\n0 @F3@ FAM\n1 HUSB @I1@\n1 WIFE @I2@\n1 CHIL @I1@\n0 TRLR\n");
    assert_eq!(s.index().unwrap().len(), 2);
    assert_eq!(findings.len(), 2, "{findings:?}");
    let to = dir.path().join("nichts.stammbaum");
    for body in ["", "Kein GEDCOM", "0 INDI"] {
        let ged = dir.path().join("schlecht.ged");
        std::fs::write(&ged, body).unwrap();
        refused(gedcom::import(&ged, &to, U));
        assert!(!to.exists());
    }
}
