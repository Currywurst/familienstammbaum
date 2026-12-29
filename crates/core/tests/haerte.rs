//! Zufällige Bedienfolgen und zufällig zerstörte Dateien.
mod common;
use common::*;
use serde_json::{json, Value};
use stammbaum_core::{api::App, Store};

/// Kleiner Zufallsgenerator; jeder Lauf ist wiederholbar.
struct Dice(u64);
impl Dice {
    fn roll(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n.max(1) as u64) as usize
    }
    fn of<'a, T>(&mut self, v: &'a [T]) -> &'a T {
        &v[self.roll(v.len())]
    }
}

fn ids(app: &mut App, table: &str) -> Vec<i64> {
    let t = app.call("tables", Value::Null).unwrap();
    let mut v: Vec<i64> = t["tables"][table]
        .as_array()
        .or_else(|| t[table].as_array())
        .unwrap()
        .iter()
        .filter_map(|r| r["id"].as_i64())
        .collect();
    v.push(9999); // Gibt es nie: Der Kern muss das sauber ablehnen.
    v
}

/// Ein zufälliger Vorgang. Ablehnen ist erlaubt, Abstürzen oder halbes Speichern nicht.
fn step(app: &mut App, d: &mut Dice, n: usize) -> (String, Value) {
    let (p, c, m, k) = (ids(app, "person"), ids(app, "couple"), ids(app, "media"), ids(app, "child"));
    let (a, b) = (*d.of(&p), *d.of(&p));
    let couple = *d.of(&c);
    let first = d.roll(2) == 0;
    let owner = if first { json!({"person": a}) } else { json!({"couple": couple}) };
    let name = format!("Name{n} Probe{}", d.roll(5));
    let day = *d.of(&["1.2.1900", "um 1850", "?", "31.2.1900", "nach 1700", "Quatsch", "3.1951"]);
    let (cmd, args) = match d.roll(32) {
        0..=3 => ("add_person", json!({"name": name, "sex": *d.of(&["M", "W", ""])})),
        4..=6 => ("add_partner", json!({"person": a, "name": name})),
        7..=9 => ("add_child", json!({"couple": couple, "name": name, "sex": "W"})),
        10 => ("add_parents", json!({"child": a})),
        30 | 31 => (
            "start_family",
            json!({"origin": if first { json!({"partner": a}) } else { json!({"child": a}) },
                "role": *d.of(&[None, Some("partner1"), Some("partner2"), Some("child")]), "name": name}),
        ),
        11 => ("attach_child", json!({"couple": couple, "person": a})),
        12 => ("detach_child", json!({"couple": couple, "person": a})),
        13 => ("insert_child", json!({"couple": couple, "name": name, "sex": "M", "at": d.roll(6)})),
        14 => ("move_child_to", json!({"couple": couple, "person": a, "at": d.roll(6)})),
        15 => ("sort_children", json!({"couple": couple})),
        16 => ("detach_partner", json!({"couple": couple, "person": a})),
        17 => ("attach_partner", json!({"couple": couple, "first": first, "person": a})),
        18 => ("link_partners", json!({"person": a, "other": b})),
        19 => ("prefer_couple", json!({"person": a, "couple": couple})),
        20 => (
            "add_more_parents",
            json!({"child": a, "with": b, "with_is_father": first, "father_relation": "Natürlich", "mother_relation": "Adoptiert"}),
        ),
        21 => ("add_note", json!({"owner": owner, "text": name})),
        22 => ("add_media", json!({"owner": owner, "title": name, "data": "iVBORw0KGgo="})),
        23 => (
            "set_source",
            json!({"owner": owner, "field": *d.of(&["name", "start", "event3"]), "old": "", "new": name}),
        ),
        24 => ("delete_person", json!({"id": a})),
        25 => ("delete_persons", json!({"ids": [a, b]})),
        26 => (
            "merge_persons",
            json!({"keep": a, "drop": b, "take": if first { json!(["birth_date"]) } else { json!([]) }}),
        ),
        27 => ("set_field", json!({"table": "person", "id": a, "field": "birth_date", "old": "", "new": day})),
        28 => ("prefer_media", json!({"id": *d.of(&m), "purpose": "for_label", "on": first})),
        _ => ("set_field", json!({"table": "child", "id": *d.of(&k), "field": "hide_father", "old": "0", "new": "1"})),
    };
    (cmd.to_string(), args)
}

fn random_work(seed: u64) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("probe.stammbaum");
    let mut app = App::new(dir.path().join("plugins"));
    app.call("new", json!({"path": file.display().to_string()})).unwrap();
    let rows = |f: &std::path::Path| {
        let c = rusqlite::Connection::open(f).unwrap();
        let sets: i64 = c.query_row("SELECT count(*) FROM change_set", [], |r| r.get(0)).unwrap();
        (sets, all_rows(&c))
    };
    let mut d = Dice(seed);
    let mut states = vec![rows(&file)];
    let (mut done, mut refused) = (Vec::new(), 0);
    for n in 0..140 {
        let (cmd, mut args) = step(&mut app, &mut d, n);
        args["user"] = json!(U);
        let r = app.call(&cmd, args.clone());
        let now = rows(&file);
        let last = states.last().unwrap();
        match r {
            Ok(_) if now.0 > last.0 => {
                assert_eq!(now.0, last.0 + 1, "{cmd} {args}: ein Vorgang, ein Eintrag im Verlauf");
                done.push(format!("{cmd} {args}"));
                states.push(now);
            }
            // Abgelehnt oder nichts zu tun: Die Datei ist unverändert.
            r => {
                refused += usize::from(r.is_err());
                assert_eq!(&now, last, "{cmd} {args}: {r:?}");
            }
        }
    }
    assert!(done.len() > 40 && refused > 5, "{} gelungen, {refused} abgelehnt", done.len());
    app.close().unwrap();
    Store::open(&file).unwrap();
    app.open(&file).unwrap();
    // Rückgängig führt durch jeden einzelnen Zustand zurück bis zur leeren Datei.
    while states.len() > 1 {
        states.pop();
        let what = done.pop().unwrap();
        app.call("undo", json!({"user": U})).unwrap_or_else(|e| panic!("Rückgängig für {what}: {e}"));
        assert_eq!(rows(&file).1, states.last().unwrap().1, "nach Rückgängig für {what}");
    }
    app.close().unwrap();
    Store::open(&file).unwrap();
}
#[test]
fn random_work_can_be_undone_completely_1() {
    (1..6).for_each(|s| random_work(s * 7919));
}
#[test]
fn random_work_can_be_undone_completely_2() {
    (6..11).for_each(|s| random_work(s * 7919));
}
#[test]
fn random_work_can_be_undone_completely_3() {
    (11..16).for_each(|s| random_work(s * 7919));
}

/// Beliebig zerstörte Dateien führen nie zum Absturz, und das Öffnen macht sie nicht schlimmer.
#[test]
fn destroyed_files_never_crash() {
    let mut f = Fx::new();
    let k = f.family();
    for i in 0..60 {
        f.s.add_child(U, k.couple, &format!("Kind{i} Beispiel"), "W").unwrap();
    }
    let good = std::fs::read(f.path()).unwrap();
    let file = f.dir.path().join("kaputt.stammbaum");
    let mut d = Dice(4711);
    let mut refused = 0;
    for n in 0..300 {
        let mut bad = good.clone();
        match n % 3 {
            0 => bad.truncate(d.roll(good.len())),
            1 => (0..1 + d.roll(20)).for_each(|_| {
                let i = d.roll(good.len());
                bad[i] ^= 1 << d.roll(8);
            }),
            _ => {
                let (i, len) = (d.roll(good.len()), 1 + d.roll(5000));
                bad.iter_mut().skip(i).take(len).for_each(|b| *b = 0);
            }
        }
        std::fs::write(&file, &bad).unwrap();
        match Store::open(&file) {
            Err(_) => refused += 1,
            Ok(mut s) => {
                // Unbemerkt bleibt höchstens Schaden in freiem Platz oder im Text. Weiterarbeiten darf nicht abstürzen.
                let _ = s.content_digest();
                let _ = s.add_person(U, "Neue Person", "M");
                let _ = s.family(k.couple);
            }
        }
    }
    assert!(refused > 200, "nur {refused} von 300 erkannt");
}
