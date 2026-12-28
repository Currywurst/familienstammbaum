//! Übernahme einer alten Familiendatei. Das Original wird nur gelesen
//! und zusätzlich Byte für Byte in der neuen Datei aufbewahrt.

use crate::date::from_legacy;
use crate::error::{Error, Result};
use crate::store::{now, sha256, Store};
use rusqlite::{params, Transaction};
use serde::Serialize;
use stammbaum_legacy::{
    DocSettings, Font, LegacyFile, Media, Owner, Sex, TreeStyle, END_STATUS, NO_COLOR, RELATIONS, START_STATUS,
};
use std::path::Path;

pub const ACTION: &str = "Übernahme der alten Datei";
const TITLES: &str = "Titel wie im alten Programm eingeordnet";
const LATER: &str = "Angaben aus der alten Datei nachgeholt";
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

/// Bis Version 0.1.1 landete das alte Feld „Titel“ unter „Beruf“. Rückt es einmalig an seinen Platz.
/// Betrifft nur Personen aus der alten Datei; ein inzwischen eingetragener Titel bleibt stehen.
pub(crate) fn move_titles(store: &mut Store) -> Result<()> {
    let done = store
        .conn
        .prepare("SELECT 1 FROM change_set WHERE action = ? OR NOT EXISTS (SELECT 1 FROM legacy_source)")?
        .exists([TITLES])?;
    if done {
        return Ok(());
    }
    store.edit("Programm", TITLES, |tx| {
        tx.execute(
            "UPDATE person SET title = occupation, occupation = '' WHERE occupation <> '' AND title = '' AND id IN \
             (SELECT c.row_id FROM change c JOIN change_set s ON s.id = c.set_id \
              WHERE c.tbl = 'person' AND c.op = 'I' AND s.action = ?)",
            [ACTION],
        )?;
        Ok(())
    })
}

/// Ältere Versionen übernahmen nicht alles: Bei zwei Ehen galt immer die zuerst gespeicherte als bevorzugt,
/// und „Nicht in Kalendern“, Referenznummern, ignorierte Fehler und die Personenauswahl fehlten. Liest das
/// einmalig aus der aufbewahrten alten Datei nach. Was inzwischen selbst geändert wurde, bleibt stehen.
pub(crate) fn catch_up(store: &mut Store) -> Result<()> {
    if store.conn.prepare("SELECT 1 FROM change_set WHERE action = ?")?.exists([LATER])? {
        return Ok(());
    }
    let sql = "SELECT b.data FROM legacy_source l JOIN blob b ON b.sha256 = l.sha256";
    let old: Vec<Vec<u8>> = store.conn.prepare(sql)?.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    let [bytes] = &old[..] else { return Ok(()) };
    let Ok(file) = stammbaum_legacy::read(bytes) else { return Ok(()) };
    store.edit("Programm", LATER, |tx| missing(tx, &file))
}

fn missing(tx: &Transaction, f: &LegacyFile) -> Result<()> {
    let own = "EXISTS (SELECT 1 FROM change c JOIN change_set s ON s.id = c.set_id \
               WHERE c.tbl = 'person' AND c.row_id = ?2 AND c.op = 'I' AND s.action = ?3)";
    let set = |field: &str, also: &str| {
        tx.prepare(&format!(
            "UPDATE person SET {field} = ?1 WHERE id = ?2 AND {field} IS NOT ?1 AND {own} AND NOT EXISTS \
             (SELECT 1 FROM change c JOIN change_set s ON s.id = c.set_id WHERE c.tbl = 'person' \
              AND c.row_id = ?2 AND c.field = '{field}' AND s.action <> ?3) {also}"
        ))
    };
    let mut spouse =
        set("preferred_couple", "AND EXISTS (SELECT 1 FROM couple WHERE id = ?1 AND ?2 IN (partner1, partner2))")?;
    let (mut calendar, mut number) = (set("no_calendar", "")?, set("reference_no", "")?);
    // Gibt es dazu schon Einträge im Verlauf, war die Übernahme vollständig oder der Anwender hat entschieden.
    let known = tx.prepare("SELECT 1 FROM change WHERE tbl = 'ignored'")?.exists([])?;
    for p in &f.persons {
        if let Some(m) = p.preferred {
            spouse.execute(params![m, p.id, ACTION])?;
        }
        if p.no_calendar {
            calendar.execute(params![1, p.id, ACTION])?;
        }
        if !p.reference_no.is_empty() {
            number.execute(params![p.reference_no, p.id, ACTION])?;
        }
        for code in ignored(p).filter(|_| !known) {
            tx.execute(
                "INSERT INTO ignored(person_id, code) SELECT id, ?1 FROM person WHERE id = ?2",
                params![code, p.id],
            )?;
        }
    }
    missing_frames(tx, f)?;
    missing_tree_options(tx, f)?;
    for u in f.unions.iter().filter(|u| !u.reference_no.is_empty()) {
        tx.execute(
            "UPDATE couple SET reference_no = ?1 WHERE id = ?2 AND reference_no = '' AND EXISTS \
             (SELECT 1 FROM change c JOIN change_set s ON s.id = c.set_id \
              WHERE c.tbl = 'couple' AND c.row_id = ?2 AND c.op = 'I' AND s.action = ?3) AND NOT EXISTS \
             (SELECT 1 FROM change WHERE tbl = 'couple' AND row_id = ?2 AND field = 'reference_no')",
            params![u.reference_no, u.id, ACTION],
        )?;
    }
    let group = "SELECT 1 FROM change WHERE tbl = 'setting' AND 'gruppe' IN (old, new) \
                 OR tbl = 'setting' AND (new LIKE '%\"gruppe\"%' OR old LIKE '%\"gruppe\"%')";
    if !f.group.is_empty() && !tx.prepare(group)?.exists([])? {
        let mut here = tx.prepare("SELECT 1 FROM person WHERE id = ?")?;
        let mut group = Vec::new();
        for id in &f.group {
            if here.exists([id])? {
                group.push(*id);
            }
        }
        save_group(tx, &group)?;
    }
    Ok(())
}

fn save_group(tx: &Transaction, ids: &[u32]) -> Result<()> {
    let value = serde_json::Value::from(ids).to_string();
    tx.execute("INSERT INTO setting(key, value) VALUES ('gruppe', ?)", [value])?;
    Ok(())
}

/// Das alte Programm merkt sich „Fehler ignorieren“ je Person nur für die ganze Fehlergruppe.
fn ignored(p: &stammbaum_legacy::Person) -> impl Iterator<Item = &'static str> {
    let all = [(p.ignore_names, "names"), (p.ignore_dates, "dates"), (p.not_double, "not_double")];
    all.into_iter().filter_map(|(on, code)| on.then_some(code))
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
        save_group(tx, &f.group)?;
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
            "INSERT INTO person(id, name, alias, sex, birth_date, birth_place, death_date, death_place, title, \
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
            p.title,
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
        for code in ignored(p) {
            tx.execute("INSERT INTO ignored(person_id, code) VALUES (?, ?)", params![p.id, code])?;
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
             end_status, other_date, other_place, reference_no) VALUES (?,?,?,?,?,?,?,?,?,?,?,?)",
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
                u.other_place,
                u.reference_no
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
        let (person, couple) = belongs(n.owner);
        tx.execute(
            "INSERT INTO note(person_id, couple_id, text, source) VALUES (?, ?, ?, ?)",
            params![person, couple, n.text, n.file],
        )?;
    }
    for (i, m) in f.media.iter().enumerate() {
        let before = f.media[..i].iter().filter(|o| o.owner == m.owner).count();
        add_frame(tx, m, before as i64 + 1)?;
    }
    Ok(children)
}

/// Spalten `person_id` und `couple_id`.
fn belongs(owner: Option<Owner>) -> (Option<u32>, Option<u32>) {
    (owner.and_then(Owner::person), owner.and_then(Owner::union))
}

/// Trägt einen Rahmen des alten Sammelalbums ein.
fn add_frame(tx: &Transaction, m: &Media, position: i64) -> Result<()> {
    let (data, mime, _) = picture(m);
    let digest = sha256(data);
    tx.execute("INSERT OR IGNORE INTO blob VALUES (?, ?)", params![digest, data])?;
    tx.execute(
        "INSERT INTO media(person_id, couple_id, title, mime, sha256, position) VALUES (?, ?, '', ?, ?, ?)",
        params![belongs(m.owner).0, belongs(m.owner).1, mime, digest, position],
    )?;
    describe_frame(tx, m, tx.last_insert_rowid())
}

fn describe_frame(tx: &Transaction, m: &Media, id: i64) -> Result<()> {
    let f = &m.frame;
    let title = if f.title.is_empty() { picture(m).2 } else { &f.title };
    tx.execute(
        "UPDATE media SET title = ?, category = ?, description = ?, date = ?, kind = ?, in_print = ?, in_show = ? \
         WHERE id = ?",
        params![title, f.category, f.description, from_legacy(f.date), f.kind, !f.no_print, !f.no_show, id],
    )?;
    let purposes = ["for_tree1", "for_tree2", "for_tree3", "for_label", "for_sheet"];
    for (purpose, _) in purposes.iter().zip(f.preferred).filter(|(_, on)| *on) {
        // Eine inzwischen selbst getroffene Wahl geht vor.
        tx.execute(
            &format!(
                "UPDATE media SET {purpose} = 1 WHERE id = ?1 AND NOT EXISTS (SELECT 1 FROM media o \
                 WHERE o.{purpose} = 1 AND o.person_id IS media.person_id AND o.couple_id IS media.couple_id AND o.id <> ?1)"
            ),
            [id],
        )?;
    }
    Ok(())
}

/// Bis Version 0.1.1 fehlten die Angaben zu den Bildern, und ein Bild in zwei Rahmen kam nur einmal an.
fn missing_frames(tx: &Transaction, f: &LegacyFile) -> Result<()> {
    let mut known = tx.prepare(
        "SELECT c.row_id, EXISTS (SELECT 1 FROM media WHERE id = c.row_id), \
                EXISTS (SELECT 1 FROM change u JOIN change_set t ON t.id = u.set_id WHERE u.tbl = 'media' \
                        AND u.row_id = c.row_id AND u.op = 'U' AND t.action NOT IN (?1, ?4)) \
         FROM change c JOIN change_set s ON s.id = c.set_id \
         WHERE c.tbl = 'media' AND c.op = 'I' AND s.action IN (?1, ?4) AND c.new ->> 'person_id' = ?2 \
           AND c.new ->> 'sha256' = ?3 ORDER BY c.row_id",
    )?;
    // Bilder zu Ehen ließen sich früher gar nicht übernehmen.
    for (i, m) in f.media.iter().enumerate().filter(|(_, m)| belongs(m.owner).0.is_some()) {
        let nth = f.media[..i].iter().filter(|o| (o.owner, &o.file) == (m.owner, &m.file)).count();
        let rows: Vec<(i64, bool, bool)> = known
            .query_map(params![ACTION, belongs(m.owner).0, sha256(picture(m).0), LATER], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        match rows.get(nth) {
            Some((id, true, false)) => describe_frame(tx, m, *id)?,
            // Selbst geändert oder gelöscht: so lassen.
            Some(_) => {}
            None => {
                // Neben das erste Bild, falls das noch da ist.
                if let Some((first, true, _)) = rows.first() {
                    let at = tx.query_row("SELECT position FROM media WHERE id = ?", [first], |r| r.get(0))?;
                    add_frame(tx, m, at)?;
                }
            }
        }
    }
    Ok(())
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
    if let Some(t) = &d.tree {
        tree_options(d.doc, t, &COLORS, &mut o);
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

fn tree_options(doc: &str, t: &TreeStyle, colors: &[(u32, &str)], o: &mut serde_json::Map<String, serde_json::Value>) {
    let layouts =
        if doc == "anc" { ["perfekt", "enger", "gedrängt"] } else { ["automatisch", "horizontal", "einspaltig"] };
    let boxes = ["kein", "rechteck", "karte", "doppelt", "ecken", "schatten"];
    for (key, names, n) in [
        ("layout", &layouts[..], t.layout),
        ("link", &["abgetrennt", "überlappend", "angrenzend"], t.link),
        ("box", &boxes, t.box_style),
        ("line", &["dünn", "mittel", "dick"], t.line_style),
    ] {
        if let Some(name) = n.and_then(|n| names.get(n as usize)) {
            o.insert(key.into(), (*name).into());
        }
    }
    for (key, c) in [("fill", t.fill), ("shadow", t.shadow), ("lineColor", t.line_color), ("back", t.background)] {
        let name = match c {
            // Schatten und Linien haben immer eine Farbe.
            Some(NO_COLOR) => (key == "fill" || key == "back").then_some("Keine"),
            c => c.and_then(|c| colors.iter().find(|x| x.0 == c)).map(|x| x.1),
        };
        if let Some(name) = name {
            o.insert(key.into(), name.into());
        }
    }
    for (key, on) in [
        ("center", t.center),
        ("same", t.same_size),
        ("headings", t.headings),
        ("repeat", t.repeat),
        ("siblings", t.siblings),
        ("empty", t.empty),
    ] {
        if let Some(on) = on {
            o.insert(key.into(), on.into());
        }
    }
}

/// Ergänzt Format, Stil und Optionen der Tafeln. Selbst eingestellte Drucke bleiben, wie sie sind.
fn missing_tree_options(tx: &Transaction, f: &LegacyFile) -> Result<()> {
    for d in f.docs.iter().filter(|d| d.tree.is_some()) {
        let before = print_options(&DocSettings { tree: None, ..d.clone() }).to_string();
        tx.execute(
            "UPDATE setting SET value = ? WHERE key = ? AND value = ?",
            params![print_options(d).to_string(), format!("druck_{}", d.doc), before],
        )?;
    }
    Ok(())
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
            title: String::new(),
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
            reference_no: String::new(),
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
    fn wrong_preferred_spouses_are_corrected_once() {
        let mut f = LegacyFile {
            persons: vec![person(1, Some(10)), person(2, None), person(3, None)],
            unions: vec![union(10, 2), union(11, 3)],
            ..Default::default()
        };
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::create(&dir.path().join("t.stammbaum")).unwrap();
        fill(&mut store, Path::new("ALT.FTW"), b"alt", &f).unwrap();
        let now = |s: &Store| -> i64 {
            s.conn.query_row("SELECT preferred_couple FROM person WHERE id = 1", [], |r| r.get(0)).unwrap()
        };
        f.persons[0].preferred = Some(11);
        store.edit("Programm", LATER, |tx| missing(tx, &f)).unwrap();
        assert_eq!(now(&store), 11);
        // Eine eigene Wahl geht vor.
        store.prefer_couple("Anna", 1, 10).unwrap();
        store.edit("Programm", LATER, |tx| missing(tx, &f)).unwrap();
        assert_eq!(now(&store), 10);
        // Ohne lesbare alte Datei passiert nichts.
        catch_up(&mut store).unwrap();
        assert_eq!(now(&store), 10);
        crate::store::verify(&store.conn).unwrap();
    }

    #[test]
    fn details_missed_by_older_versions_are_added() {
        let mut f = LegacyFile { persons: [1, 2, 3].map(|id| person(id, None)).into(), ..Default::default() };
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::create(&dir.path().join("t.stammbaum")).unwrap();
        fill(&mut store, Path::new("ALT.FTW"), b"alt", &f).unwrap();
        store.edit("Anna", "Gelöscht", |tx| Ok(tx.execute_batch("DELETE FROM person WHERE id = 3")?)).unwrap();
        store.set_field("Anna", "person", 2, "reference_no", "", "B 1").unwrap();
        for p in &mut f.persons {
            (p.no_calendar, p.ignore_names, p.reference_no) = (true, true, "A 7".into());
        }
        f.group = vec![3, 2];
        for _ in 0..2 {
            store.edit("Programm", LATER, |tx| missing(tx, &f)).unwrap();
            let text = |sql: &str| store.conn.query_row(sql, [], |r| r.get::<_, String>(0)).unwrap();
            assert_eq!(text("SELECT group_concat(id || reference_no || no_calendar) FROM person"), "1A 71,2B 11");
            assert_eq!(text("SELECT group_concat(person_id || code) FROM ignored"), "1names,2names");
            assert_eq!(text("SELECT value FROM setting WHERE key = 'gruppe'"), "[2]");
        }
        crate::store::verify(&store.conn).unwrap();
    }

    #[test]
    fn album_frames_keep_order_and_preferences() {
        let frame = |title: &str, preferred| stammbaum_legacy::Frame {
            title: title.into(),
            kind: "Bild",
            no_show: true,
            preferred,
            ..Default::default()
        };
        let media = |frame| Media {
            file: "FB".into(),
            owner: Some(Owner::Person(1)),
            frame,
            bitmap: None,
            data: b"0000BM".into(),
        };
        let (tree, label) = ([true, false, false, false, false], [false, false, false, true, true]);
        let new = LegacyFile {
            persons: vec![person(1, None)],
            media: vec![media(frame("Hof", tree)), media(frame("", label))],
            ..Default::default()
        };
        // So kam dieselbe Datei bis 0.1.1 an: ein Rahmen ohne Angaben.
        let old =
            LegacyFile { persons: vec![person(1, None)], media: vec![media(Default::default())], ..Default::default() };
        let show = |s: &Store| -> String {
            let sql = "SELECT group_concat(title || for_tree1 || for_label || for_sheet || in_print || in_show || kind, '|') \
                       FROM (SELECT * FROM media ORDER BY position, id)";
            s.conn.query_row(sql, [], |r| r.get::<_, Option<String>>(0)).unwrap().unwrap_or_default()
        };
        let full = "Hof10010Bild|Bild aus alter Datei01110Bild";
        let dir = tempfile::tempdir().unwrap();
        let start = |name: &str, f: &LegacyFile| {
            let mut store = Store::create(&dir.path().join(name)).unwrap();
            fill(&mut store, Path::new("ALT.FTW"), b"alt", f).unwrap();
            store
        };
        let later = |s: &mut Store| s.edit("Programm", LATER, |tx| missing(tx, &new)).unwrap();
        for (name, f) in [("neu", &new), ("alt", &old)] {
            let mut store = start(name, f);
            later(&mut store);
            assert_eq!(show(&store), full, "{name}");
            later(&mut store);
            assert_eq!(show(&store), full, "{name}");
            crate::store::verify(&store.conn).unwrap();
        }
        // Selbst Geändertes und Gelöschtes bleibt, wie es ist.
        let mut store = start("eigen", &old);
        store.set_field("Anna", "media", 1, "title", "Bild aus alter Datei", "Mein Titel").unwrap();
        later(&mut store);
        assert_eq!(show(&store), "Mein Titel00011|Bild aus alter Datei01110Bild");
        let mut store = start("weg", &old);
        store.delete_media("Anna", 1).unwrap();
        later(&mut store);
        assert_eq!(show(&store), "");
    }

    #[test]
    fn titles_of_the_old_file_stay_titles() {
        let mut f = LegacyFile::default();
        f.persons.extend([1, 2, 3, 4].map(|id| person(id, None)));
        f.persons[0].title = "Schmied".into();
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::create(&dir.path().join("t.stammbaum")).unwrap();
        fill(&mut store, Path::new("ALT.FTW"), b"alt", &f).unwrap();
        let all = |s: &Store| -> String {
            let sql = "SELECT group_concat(title || '/' || occupation, ' ') FROM (SELECT * FROM person ORDER BY id)";
            s.conn.query_row(sql, [], |r| r.get(0)).unwrap()
        };
        assert_eq!(all(&store), "Schmied/ / / /");
        // So sah eine Datei bis 0.1.1 aus; Person 3 hat schon einen Titel, Person 5 kam erst später dazu.
        store
            .edit("Anna", "Geändert", |tx| {
                Ok(tx.execute_batch(
                    "UPDATE person SET title = '', occupation = 'Schmied' WHERE id = 1;
                     UPDATE person SET title = 'Dr.', occupation = 'Arzt' WHERE id = 3;
                     INSERT INTO person(id, name, occupation) VALUES (5, 'Neu', 'Weber');",
                )?)
            })
            .unwrap();
        move_titles(&mut store).unwrap();
        let moved = "Schmied/ / Dr./Arzt / /Weber";
        assert_eq!(all(&store), moved);
        let last = store.history(None, 1).unwrap().remove(0);
        assert_eq!((&last.user[..], &last.action[..], last.row_id), ("Programm", TITLES, 1));
        // Nur einmal: Ein später eingetragener Beruf bleibt ein Beruf.
        store
            .edit("Anna", "Geändert", |tx| Ok(tx.execute_batch("UPDATE person SET occupation = 'Koch' WHERE id = 2")?))
            .unwrap();
        move_titles(&mut store).unwrap();
        assert_eq!(all(&store), "Schmied/ /Koch Dr./Arzt / /Weber");
        crate::store::verify(&store.conn).unwrap();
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

    #[test]
    fn tree_settings_arrive_and_are_added_later() {
        let tree = TreeStyle {
            layout: Some(1),
            center: Some(false),
            box_style: Some(5),
            fill: Some(NO_COLOR),
            shadow: Some(0),
            ..Default::default()
        };
        let doc = |doc| DocSettings { doc, generations: Some(6), tree: Some(tree.clone()), ..Default::default() };
        let f = LegacyFile { docs: vec![doc("anc"), doc("desc")], ..Default::default() };
        let dir = tempfile::tempdir().unwrap();
        let mut store = Store::create(&dir.path().join("t.stammbaum")).unwrap();
        store.edit("Programm", ACTION, |tx| rows(tx, &f)).unwrap();
        let read = |s: &Store, k: &str| -> serde_json::Value {
            let v: String = s.conn.query_row("SELECT value FROM setting WHERE key = ?", [k], |r| r.get(0)).unwrap();
            serde_json::from_str(&v).unwrap()
        };
        let full = read(&store, "druck_desc");
        let wanted = serde_json::json!({ "gens": 6, "layout": "horizontal", "center": false, "box": "schatten",
            "fill": "Keine", "shadow": "Schwarz", "fonts": {} });
        assert_eq!(full, wanted);
        assert_eq!(read(&store, "druck_anc")["layout"], "enger");
        // Stand aus Version 0.1.1; die Ahnentafel hat der Anwender selbst eingestellt.
        store
            .edit("Test", "Drucken", |tx| {
                tx.execute(r#"UPDATE setting SET value = '{"fonts":{},"gens":6}' WHERE key = 'druck_desc'"#, [])?;
                tx.execute(r#"UPDATE setting SET value = '{"gens":3}' WHERE key = 'druck_anc'"#, [])?;
                Ok(())
            })
            .unwrap();
        store.edit("Programm", LATER, |tx| missing(tx, &f)).unwrap();
        assert_eq!(read(&store, "druck_desc"), wanted);
        assert_eq!(read(&store, "druck_anc"), serde_json::json!({ "gens": 3 }));
    }
}
