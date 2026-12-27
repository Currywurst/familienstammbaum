//! Übernahme einer alten Familiendatei. Das Original wird nur gelesen
//! und zusätzlich Byte für Byte in der neuen Datei aufbewahrt.

use crate::date::from_legacy;
use crate::error::{Error, Result};
use crate::store::{now, sha256, Store};
use rusqlite::{params, Transaction};
use serde::Serialize;
use stammbaum_legacy::{DocSettings, Font, LegacyFile, Media, Sex, END_STATUS, RELATIONS, START_STATUS};
use std::path::Path;

pub const ACTION: &str = "Übernahme der alten Datei";
pub(crate) const GEDCOM: &str = "GEDCOM-Import";
pub(crate) const COPY: &str = "Aus anderer Familiendatei kopiert";
/// Vorgänge, die eine neue Datei füllen. Zurückgesetzt wäre die Datei leer.
pub(crate) const FILLING: [&str; 3] = [ACTION, GEDCOM, COPY];

#[derive(Debug, Serialize)]
pub struct Report {
    pub persons: usize,
    pub couples: usize,
    pub children: usize,
    pub source_sha256: String,
    pub findings: Vec<String>,
}

/// Legt `target` neu an. Schlägt etwas fehl, bleibt keine halbe Datei zurück.
pub fn import(source: &Path, target: &Path) -> Result<Report> {
    let bytes = std::fs::read(source)?;
    let file = stammbaum_legacy::read(&bytes)?;
    let mut store = Store::create(target)?;
    let result = fill(&mut store, source, &bytes, &file);
    if result.is_err() {
        drop(store);
        std::fs::remove_file(target)?;
    }
    result
}

fn fill(store: &mut Store, source: &Path, bytes: &[u8], f: &LegacyFile) -> Result<Report> {
    let digest = sha256(bytes);
    let mut findings = f.findings.clone();
    for u in &f.unions {
        if status(&START_STATUS, u.status & 15).is_none() || status(&END_STATUS, u.status >> 4).is_none() {
            findings.push(format!("Ehe {}: unbekannter Status {:#04x}", u.id, u.status));
        }
    }
    let children = store.edit("Übernahme", ACTION, |tx| {
        let n = rows(tx, f)?;
        tx.execute("INSERT INTO blob VALUES (?, ?)", params![digest, bytes])?;
        tx.execute(
            "INSERT INTO legacy_source(name, imported_at, sha256, findings) VALUES (?, ?, ?, ?)",
            params![source.file_name().unwrap_or_default().to_string_lossy(), now(), digest, findings.join("\n")],
        )?;
        Ok(n)
    })?;
    let count = |t: &str| store.conn.query_row(&format!("SELECT count(*) FROM {t}"), [], |r| r.get::<_, i64>(0));
    let (persons, couples) = (count("person")? as usize, count("couple")? as usize);
    if persons != f.persons.len() || couples != f.unions.len() {
        return Err(Error::user("Die Übernahme ist unvollständig und wurde abgebrochen."));
    }
    Ok(Report { persons, couples, children, source_sha256: digest, findings })
}

fn status(names: &[&'static str], code: u8) -> Option<&'static str> {
    names.get(usize::from(code)).copied()
}

fn rows(tx: &Transaction, f: &LegacyFile) -> Result<usize> {
    for (i, l) in f.event_labels.iter().enumerate() {
        let l = if l.is_empty() { format!("Fakt {}", i + 1) } else { l.clone() };
        tx.execute("INSERT INTO event_label VALUES (?, ?)", params![i as i64 + 1, l])?;
    }
    for d in &f.docs {
        tx.execute(
            "INSERT INTO setting(key, value) VALUES (?, ?)",
            params![format!("druck_{}", d.doc), print_options(d).to_string()],
        )?;
    }
    if !f.group.is_empty() {
        tx.execute(
            "INSERT INTO setting(key, value) VALUES ('gruppe', ?)",
            [serde_json::Value::from(f.group.clone()).to_string()],
        )?;
    }
    let num = |v: Option<f32>| v.map(|v| v.to_string()).unwrap_or_default();
    for p in &f.persons {
        let sex = match p.sex {
            Sex::Male => "M",
            Sex::Female => "W",
            Sex::Unknown => "",
        };
        let a = &p.address;
        tx.prepare_cached(
            "INSERT INTO person(id, name, alias, sex, birth_date, birth_place, death_date, death_place, occupation, \
             cause_of_death, medical, height_cm, weight_g, street1, street2, city, region, postcode, country, phone, \
             reference_no, no_calendar) VALUES (?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
        )?
        .execute(params![
            p.id,
            p.name,
            p.alias,
            sex,
            from_legacy(p.birth),
            p.birth_place,
            from_legacy(p.death),
            p.death_place,
            p.occupation,
            p.cause_of_death,
            p.medical,
            num(p.height_cm),
            num(p.weight_g),
            a.street1,
            a.street2,
            a.city,
            a.region,
            a.postcode,
            a.country,
            a.phone,
            p.reference_no,
            p.no_calendar
        ])?;
        // Das alte Programm merkt sich „Fehler ignorieren“ je Person nur für die ganze Fehlergruppe.
        for (on, code) in [(p.ignore_names, "names"), (p.ignore_dates, "dates"), (p.not_double, "not_double")] {
            if on {
                tx.execute("INSERT INTO ignored(person_id, code) VALUES (?, ?)", params![p.id, code])?;
            }
        }
        for e in &p.events {
            tx.execute(
                "INSERT INTO event(person_id, slot, date, text) VALUES (?, ?, ?, ?)",
                params![p.id, e.slot, from_legacy(e.date), e.text],
            )?;
        }
    }
    let mut children = 0;
    let preferred: std::collections::BTreeMap<u32, u32> =
        f.persons.iter().filter_map(|p| p.parents.map(|m| (p.id, m))).collect();
    let relations: std::collections::BTreeMap<(u32, u32), (u8, u8)> =
        f.persons.iter().flat_map(|p| p.relations.iter().map(|(m, r)| ((*m, p.id), *r))).collect();
    let hidden: std::collections::BTreeMap<(u32, u32), (bool, bool)> =
        f.persons.iter().filter_map(|p| p.parents.map(|m| ((m, p.id), (p.hide_father, p.hide_mother)))).collect();
    for u in &f.unions {
        let start = status(&START_STATUS, u.status & 15).unwrap_or_default();
        let end = status(&END_STATUS, u.status >> 4).filter(|s| *s != "Keine").unwrap_or_default();
        tx.execute(
            "INSERT INTO couple(id, partner1, partner2, start_date, start_place, start_status, end_date, end_place, \
             end_status, other_date, other_place) VALUES (?,?,?,?,?,?,?,?,?,?,?)",
            params![
                u.id,
                u.partner1,
                u.partner2,
                from_legacy(u.date),
                u.place,
                start,
                from_legacy(u.end_date),
                u.end_place,
                end,
                from_legacy(u.other_date),
                u.other_place
            ],
        )?;
        for (i, c) in u.children.iter().enumerate() {
            let relation = |code: Option<u8>| code.and_then(|k| status(&RELATIONS, k)).unwrap_or_default();
            let codes = relations.get(&(u.id, *c));
            tx.execute(
                "INSERT INTO child(couple_id, person_id, position, preferred, father_relation, mother_relation, \
                 hide_father, hide_mother) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    u.id,
                    c,
                    i as i64 + 1,
                    preferred.get(c) == Some(&u.id),
                    relation(codes.map(|k| k.0)),
                    relation(codes.map(|k| k.1)),
                    hidden.get(&(u.id, *c)).is_some_and(|h| h.0),
                    hidden.get(&(u.id, *c)).is_some_and(|h| h.1)
                ],
            )?;
            children += 1;
        }
    }
    for p in &f.persons {
        if let Some(m) = p.preferred {
            // Passt der Verweis nicht, bleibt das Feld leer; `check_links` hat es gemeldet.
            tx.execute(
                "UPDATE person SET preferred_couple = ?1 WHERE id = ?2 \
                 AND EXISTS (SELECT 1 FROM couple WHERE id = ?1 AND ?2 IN (partner1, partner2))",
                [m, p.id],
            )?;
        }
    }
    for n in &f.notes {
        tx.execute("INSERT INTO note(person_id, text, source) VALUES (?, ?, ?)", params![n.owner, n.text, n.file])?;
    }
    for m in &f.media {
        let (data, mime, title) = picture(m);
        let digest = sha256(data);
        tx.execute("INSERT OR IGNORE INTO blob VALUES (?, ?)", params![digest, data])?;
        tx.execute(
            "INSERT INTO media(person_id, title, mime, sha256) VALUES (?, ?, ?, ?)",
            params![m.owner, title, mime, digest],
        )?;
    }
    Ok(children)
}

/// Einstellungen eines Dokuments in der Form der Oberfläche (`printOptions`).
fn print_options(d: &DocSettings) -> serde_json::Value {
    const BORDERS: [&str; 6] = ["kein", "einfach", "ecken", "doppelt", "zierecken", "zier"];
    const COLORS: [(u32, &str); 16] = [
        (0x000000, "Schwarz"),
        (0xff0000, "Blau"),
        (0xffff00, "Zyan"),
        (0x00ff00, "Grün"),
        (0xff00ff, "Magenta"),
        (0x0000ff, "Rot"),
        (0x00ffff, "Gelb"),
        (0xffffff, "Weiß"),
        (0x800000, "Dunkelblau"),
        (0x808000, "Dunkelzyan"),
        (0x008000, "Dunkelgrün"),
        (0x800080, "Dunkelmagenta"),
        (0x000080, "Dunkelrot"),
        (0x008080, "Dunkelgelb"),
        (0x808080, "Dunkelgrau"),
        (0xc0c0c0, "Hellgrau"),
    ];
    let mut o = serde_json::Map::new();
    if !d.title.is_empty() {
        o.insert("titleMode".into(), "own".into());
        o.insert("title".into(), d.title.as_str().into());
    }
    if !d.footnote.is_empty() {
        o.insert("foot".into(), d.footnote.as_str().into());
        o.insert("footBox".into(), true.into());
    }
    if let Some(n) = d.generations {
        o.insert("gens".into(), n.into());
    }
    if let Some(b) = d.border.and_then(|b| BORDERS.get(b as usize)) {
        o.insert("border".into(), (*b).into());
    }
    if let Some((_, name)) = d.border_color.and_then(|c| COLORS.iter().find(|x| x.0 == c)) {
        o.insert("borderColor".into(), (*name).into());
    }
    // Andere Schriften kennt die neue Ausgabe nicht; dann gilt ihre Vorgabe.
    let known = |f: &&Font| ["Arial", "Times New Roman", "Courier New"].contains(&f.face.as_str());
    let mut fonts = serde_json::Map::new();
    for (keys, font) in [
        (&["text", "foot", "page", "head"][..], &d.body),
        (&["name"][..], &d.names),
        (&["head"][..], &d.headings),
        (&["title"][..], &d.titles),
    ] {
        for (k, f) in keys.iter().flat_map(|k| font.iter().filter(known).map(move |f| (k, f))) {
            let f = serde_json::json!({ "f": f.face, "s": f.points, "b": u8::from(f.bold), "i": u8::from(f.italic) });
            fonts.insert((*k).into(), f);
        }
    }
    o.insert("fonts".into(), fonts.into());
    o.into()
}

/// Das sichtbare Bild, sonst das eingebettete, sonst das Objekt unverändert.
fn picture(m: &Media) -> (&[u8], &'static str, &'static str) {
    let embedded = m.data.get(4..).filter(|b| b.starts_with(b"BM"));
    match m.bitmap.as_deref().or(embedded) {
        Some(b) => (b, "image/bmp", "Bild aus alter Datei"),
        None => (&m.data, "application/octet-stream", "Objekt aus alter Datei"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: stammbaum_legacy::LegacyDate = stammbaum_legacy::LegacyDate::None;

    fn person(id: u32, preferred: Option<u32>) -> stammbaum_legacy::Person {
        stammbaum_legacy::Person {
            id,
            name: format!("Person {id}"),
            alias: String::new(),
            sex: Sex::Unknown,
            birth: NONE,
            birth_place: String::new(),
            death: NONE,
            death_place: String::new(),
            address: Default::default(),
            occupation: String::new(),
            cause_of_death: String::new(),
            medical: String::new(),
            height_cm: None,
            weight_g: None,
            events: Vec::new(),
            parents: None,
            preferred,
            reference_no: String::new(),
            no_calendar: false,
            hide_father: false,
            hide_mother: false,
            ignore_names: false,
            ignore_dates: false,
            not_double: false,
            relations: Default::default(),
        }
    }

    fn union(id: u32, partner2: u32) -> stammbaum_legacy::Union {
        stammbaum_legacy::Union {
            id,
            partner1: Some(1),
            partner2: Some(partner2),
            children: Vec::new(),
            date: NONE,
            place: String::new(),
            end_date: NONE,
            other_date: NONE,
            end_place: String::new(),
            other_place: String::new(),
            status: 0,
        }
    }

    #[test]
    fn preferred_spouse_is_taken_over_only_if_it_fits() {
        let f = LegacyFile {
            // Person 3 verweist auf eine fremde, Person 2 auf eine fehlende Ehe.
            persons: vec![person(1, Some(11)), person(2, Some(99)), person(3, Some(10))],
            unions: vec![union(10, 2), union(11, 3)],
            ..Default::default()
        };
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::create(&dir.path().join("t.stammbaum")).unwrap();
        fill(&mut store, Path::new("ALT.FTW"), b"alt", &f).unwrap();
        let got: Vec<Option<i64>> = store
            .conn
            .prepare("SELECT preferred_couple FROM person ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<std::result::Result<_, _>>()
            .unwrap();
        assert_eq!(got, [Some(11), None, None]);
    }

    #[test]
    fn switches_of_the_old_program_are_taken_over() {
        let mut f = LegacyFile::default();
        f.persons.extend([1, 2, 3].map(|id| person(id, None)));
        let c = &mut f.persons[2];
        (c.reference_no, c.no_calendar, c.parents) = ("A 7".into(), true, Some(11));
        (c.hide_mother, c.ignore_names, c.not_double) = (true, true, true);
        f.unions.push(union(11, 2));
        f.unions[0].children.push(3);
        f.group = vec![3, 1];
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::create(&dir.path().join("t.stammbaum")).unwrap();
        fill(&mut store, Path::new("ALT.FTW"), b"alt", &f).unwrap();
        let text = |sql: &str| store.conn.query_row(sql, [], |r| r.get::<_, String>(0)).unwrap();
        assert_eq!(text("SELECT group_concat(id || reference_no || no_calendar) FROM person"), "10,20,3A 71");
        assert_eq!(text("SELECT hide_father || '/' || hide_mother FROM child"), "0/1");
        assert_eq!(text("SELECT group_concat(person_id || code, ' ') FROM ignored"), "3names 3not_double");
        assert_eq!(text("SELECT value FROM setting WHERE key = 'gruppe'"), "[3,1]");
    }

    #[test]
    fn document_settings_reach_the_surface() {
        let font = |face: &str| Some(Font { face: face.into(), points: 14, bold: true, italic: true });
        let d = DocSettings {
            doc: "anc",
            footnote: "Erstellt von\nAnton".into(),
            generations: Some(10),
            border: Some(3),
            border_color: Some(0x8000),
            titles: font("Times New Roman"),
            names: font("Georgia"),
            ..Default::default()
        };
        let o = print_options(&d);
        assert_eq!(
            o,
            serde_json::json!({ "foot": "Erstellt von\nAnton", "footBox": true, "gens": 10, "border": "doppelt",
                "borderColor": "Dunkelgrün", "fonts": { "title": { "f": "Times New Roman", "s": 14, "b": 1, "i": 1 } } })
        );
    }
}
