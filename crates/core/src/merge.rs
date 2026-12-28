//! Personen zusammenführen, Dateien anhängen, Auswahl in eine neue Datei kopieren.

use crate::edit::{put_source, Owner};
use crate::error::{Error, Result};
use crate::model::check_acyclic;
use crate::schema;
use crate::store::Store;
use rusqlite::types::Value;
use rusqlite::{params, params_from_iter, Connection, OptionalExtension, Transaction};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Default, Serialize)]
pub struct Added {
    pub persons: usize,
    pub couples: usize,
    pub media: usize,
    /// Neue Nummern der angehängten Personen.
    pub ids: Vec<i64>,
}

fn list(c: &Connection, sql: &str, id: i64) -> Result<Vec<i64>> {
    Ok(c.prepare_cached(sql)?.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)
}

fn text(c: &Connection, table: &str, field: &str, id: i64) -> Result<String> {
    c.query_row(&format!("SELECT {field} FROM {table} WHERE id = ?"), [id], |r| r.get(0))
        .optional()?
        .ok_or_else(|| Error::user("Der Eintrag existiert nicht mehr."))
}

/// Felder, die beim Zusammenführen von Personen einzeln wählbar sind.
const PERSON_FIELDS: [&str; 21] = [
    "name",
    "alias",
    "title",
    "sex",
    "birth_date",
    "birth_place",
    "death_date",
    "death_place",
    "occupation",
    "reference_no",
    "cause_of_death",
    "medical",
    "height_cm",
    "weight_g",
    "street1",
    "street2",
    "city",
    "region",
    "postcode",
    "country",
    "phone",
];
const COUPLE_FIELDS: [(&str, &str); 9] = [
    ("start_date", "Heiratsdatum"),
    ("start_place", "Heiratsort"),
    ("start_status", "Anfangsstatus"),
    ("end_date", "Datum des Endes"),
    ("end_place", "Ort des Endes"),
    ("end_status", "Endstatus"),
    ("other_date", "Weiteres Datum"),
    ("other_place", "Weiterer Ort"),
    ("reference_no", "Referenznummer der Heirat"),
];

impl Store {
    /// Verbindet `drop` mit `keep`. Leere Felder füllt `drop`; für Felder in `take`
    /// (auch `event3`) gilt dessen Angabe, sonst die von `keep`. Ein Vorgang, zurücksetzbar.
    pub fn merge_persons(&mut self, user: &str, keep: i64, drop: i64, take: &[String]) -> Result<()> {
        if keep == drop {
            return Err(Error::user("Das ist zweimal dieselbe Person."));
        }
        self.edit(user, "Personen verbunden", |tx| merge_persons(tx, keep, drop, take))
    }

    /// Hängt Personen einer anderen Datei an, wahlweise nur `only`.
    pub fn append(&mut self, user: &str, action: &str, from: &Store, only: Option<&BTreeSet<i64>>) -> Result<Added> {
        self.edit(user, action, |tx| append(tx, &from.conn, only))
    }
}

fn merge_persons(tx: &Transaction, keep: i64, drop: i64, take: &[String]) -> Result<()> {
    let takes = |f: &str| take.iter().any(|t| t == f);
    for f in PERSON_FIELDS {
        let (a, b) = (text(tx, "person", f, keep)?, text(tx, "person", f, drop)?);
        if a != b && !b.is_empty() && (a.is_empty() || takes(f)) {
            tx.execute(&format!("UPDATE person SET {f} = ? WHERE id = ?"), params![b, keep])?;
        }
    }
    tx.execute(
        "UPDATE person SET no_calendar = 1 WHERE id = ? AND (SELECT no_calendar FROM person WHERE id = ?) = 1",
        [keep, drop],
    )?;
    for slot in list(tx, "SELECT slot FROM event WHERE person_id = ?", drop)? {
        let mine: Option<i64> = tx
            .query_row("SELECT id FROM event WHERE person_id = ? AND slot = ?", [keep, slot], |r| r.get(0))
            .optional()?;
        match mine {
            None => {
                tx.execute("UPDATE event SET person_id = ? WHERE person_id = ? AND slot = ?", [keep, drop, slot])?;
            }
            Some(id) => {
                for f in ["date", "text"] {
                    let other: String = tx.query_row(
                        &format!("SELECT {f} FROM event WHERE person_id = ? AND slot = ?"),
                        [drop, slot],
                        |r| r.get(0),
                    )?;
                    let own = text(tx, "event", f, id)?;
                    if own != other && !other.is_empty() && (own.is_empty() || takes(&format!("event{slot}"))) {
                        tx.execute(&format!("UPDATE event SET {f} = ? WHERE id = ?"), params![other, id])?;
                    }
                }
                tx.execute("DELETE FROM event WHERE person_id = ? AND slot = ?", [drop, slot])?;
            }
        }
    }
    move_attachments(tx, "person_id", drop, keep)?;

    // Ehen: erst umhängen, dann gleiche Paare zusammenlegen.
    let couples = list(tx, "SELECT id FROM couple WHERE ?1 IN (partner1, partner2)", drop)?;
    for c in &couples {
        let both =
            tx.prepare("SELECT 1 FROM couple WHERE id = ?1 AND ?2 IN (partner1, partner2)")?.exists([*c, keep])?;
        if both {
            return Err(Error::user("Die beiden sind miteinander verheiratet und können nicht dieselbe Person sein."));
        }
        for col in ["partner1", "partner2"] {
            tx.execute(&format!("UPDATE couple SET {col} = ? WHERE id = ? AND {col} = ?"), [keep, *c, drop])?;
        }
    }
    for c in list(tx, "SELECT id FROM child WHERE person_id = ? ORDER BY preferred DESC, id", drop)? {
        let couple: i64 = tx.query_row("SELECT couple_id FROM child WHERE id = ?", [c], |r| r.get(0))?;
        hand_over_child(tx, c, couple, keep)?;
    }
    tx.execute(
        "UPDATE person SET preferred_couple = (SELECT preferred_couple FROM person WHERE id = ?2) \
         WHERE id = ?1 AND preferred_couple IS NULL",
        [keep, drop],
    )?;
    tx.execute("UPDATE person SET preferred_couple = NULL WHERE id = ? AND preferred_couple IS NOT NULL", [drop])?;
    for c in couples {
        let twin: Option<i64> = tx
            .query_row(
                "SELECT o.id FROM couple o JOIN couple c ON c.id = ?1 WHERE o.id <> c.id \
                 AND (o.partner1, o.partner2) IN (VALUES (c.partner1, c.partner2), (c.partner2, c.partner1)) \
                 ORDER BY o.id LIMIT 1",
                [c],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(twin) = twin {
            merge_couples(tx, twin, c)?;
        }
    }
    tx.execute("DELETE FROM ignored WHERE person_id = ?", [drop])?;
    tx.execute("DELETE FROM person WHERE id = ?", [drop])?;
    check_acyclic(tx)
}

/// Hängt eine Kindzeile an eine andere Person oder ein anderes Paar. Gibt es die Verbindung
/// dort schon, übernimmt sie nur noch fehlende Angaben zur Beziehung.
fn hand_over_child(tx: &Transaction, row: i64, couple: i64, person: i64) -> Result<()> {
    let known: Option<i64> = tx
        .query_row(
            "SELECT id FROM child WHERE couple_id = ? AND person_id = ? AND id <> ?",
            [couple, person, row],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(k) = known {
        for f in ["father_relation", "mother_relation"] {
            tx.execute(
                &format!("UPDATE child SET {f} = (SELECT {f} FROM child WHERE id = ?2) WHERE id = ?1 AND {f} = ''"),
                [k, row],
            )?;
        }
        tx.execute(
            "UPDATE child SET preferred = 1 WHERE id = ?1 AND (SELECT preferred FROM child WHERE id = ?2) = 1 \
             AND NOT EXISTS (SELECT 1 FROM child WHERE person_id = ?3 AND preferred = 1 AND id <> ?2)",
            [k, row, person],
        )?;
        tx.execute("DELETE FROM child WHERE id = ?", [row])?;
        return Ok(());
    }
    let taken =
        tx.prepare("SELECT 1 FROM child WHERE person_id = ? AND preferred = 1 AND id <> ?")?.exists([person, row])?;
    if taken {
        tx.execute("UPDATE child SET preferred = 0 WHERE id = ?", [row])?;
    }
    tx.execute(
        "UPDATE child SET position = (SELECT coalesce(max(position), 0) + 1 FROM child WHERE couple_id = ?1) \
         WHERE id = ?2 AND couple_id <> ?1",
        [couple, row],
    )?;
    tx.execute("UPDATE child SET couple_id = ?, person_id = ? WHERE id = ?", [couple, person, row])?;
    Ok(())
}

fn merge_couples(tx: &Transaction, keep: i64, drop: i64) -> Result<()> {
    let mut lost = Vec::new();
    for (f, label) in COUPLE_FIELDS {
        let (a, b) = (text(tx, "couple", f, keep)?, text(tx, "couple", f, drop)?);
        if a.is_empty() && !b.is_empty() {
            tx.execute(&format!("UPDATE couple SET {f} = ? WHERE id = ?"), params![b, keep])?;
        } else if a != b && !b.is_empty() {
            lost.push(format!("{label}: {}", if f.ends_with("_date") { crate::date::display(&b) } else { b }));
        }
    }
    // Danach wurde niemand gefragt, also steht es sichtbar bei der Ehe.
    if !lost.is_empty() {
        let note = format!("Abweichende Angaben beim Verbinden:\n{}", lost.join("\n"));
        tx.execute("INSERT INTO note(couple_id, text) VALUES (?, ?)", params![keep, note])?;
    }
    move_attachments(tx, "couple_id", drop, keep)?;
    for c in list(tx, "SELECT id FROM child WHERE couple_id = ? ORDER BY position, id", drop)? {
        let person: i64 = tx.query_row("SELECT person_id FROM child WHERE id = ?", [c], |r| r.get(0))?;
        hand_over_child(tx, c, keep, person)?;
    }
    tx.execute("UPDATE person SET preferred_couple = ? WHERE preferred_couple = ?", [keep, drop])?;
    tx.execute("DELETE FROM couple WHERE id = ?", [drop])?;
    Ok(())
}

/// Notizen, Bilder und Quellen wandern mit; was es schon genauso gibt, wird nicht verdoppelt.
fn move_attachments(tx: &Transaction, col: &str, from: i64, to: i64) -> Result<()> {
    tx.execute(
        &format!("DELETE FROM note WHERE {col} = ?1 AND text IN (SELECT text FROM note WHERE {col} = ?2)"),
        [from, to],
    )?;
    tx.execute(&format!("UPDATE note SET {col} = ? WHERE {col} = ?"), [to, from])?;
    tx.execute(
        &format!(
            "DELETE FROM media WHERE {col} = ?1 AND (sha256, title) IN (SELECT sha256, title FROM media WHERE {col} = ?2)"
        ),
        [from, to],
    )?;
    for f in ["for_tree1", "for_tree2", "for_tree3", "for_label", "for_sheet"] {
        tx.execute(
            &format!(
                "UPDATE media SET {f} = 0 WHERE {col} = ?1 AND {f} = 1 AND EXISTS (SELECT 1 FROM media WHERE {col} = ?2 AND {f} = 1)"
            ),
            [from, to],
        )?;
    }
    tx.execute(
        &format!(
            "UPDATE media SET position = position + (SELECT coalesce(max(position), 0) FROM media WHERE {col} = ?2) \
             WHERE {col} = ?1"
        ),
        [from, to],
    )?;
    tx.execute(&format!("UPDATE media SET {col} = ? WHERE {col} = ?"), [to, from])?;
    let owner = if col == "person_id" { Owner::Person(to) } else { Owner::Couple(to) };
    let sources: Vec<(String, String)> = tx
        .prepare(&format!("SELECT field, text FROM source WHERE {col} = ?"))?
        .query_map([from], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (field, text) in sources {
        put_source(tx, owner, &field, &text)?;
    }
    tx.execute(&format!("DELETE FROM source WHERE {col} = ?"), [from])?;
    Ok(())
}

type Row = Vec<(&'static str, Value)>;

fn rows(c: &Connection, table: &'static str) -> Result<Vec<(i64, Row)>> {
    let cols = schema::columns(table).ok_or_else(|| Error::user("Unbekannte Tabelle"))?;
    let mut q = c.prepare(&format!("SELECT id, {} FROM {table} ORDER BY id", cols.join(", ")))?;
    let v = q
        .query_map([], |r| {
            let row = cols.iter().enumerate().map(|(i, c)| Ok((*c, r.get(i + 1)?))).collect::<rusqlite::Result<_>>()?;
            Ok((r.get(0)?, row))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(v)
}
fn insert(tx: &Transaction, table: &str, row: &Row) -> Result<i64> {
    let cols: Vec<_> = row.iter().map(|c| c.0).collect();
    let marks = vec!["?"; cols.len()].join(", ");
    tx.prepare_cached(&format!("INSERT INTO {table}({}) VALUES ({marks})", cols.join(", ")))?
        .execute(params_from_iter(row.iter().map(|c| &c.1)))?;
    Ok(tx.last_insert_rowid())
}
fn number(row: &Row, col: &str) -> Option<i64> {
    row.iter().find(|c| c.0 == col).and_then(|c| if let Value::Integer(i) = c.1 { Some(i) } else { None })
}
fn string<'a>(row: &'a Row, col: &str) -> &'a str {
    row.iter().find(|c| c.0 == col).map_or("", |c| if let Value::Text(t) = &c.1 { t } else { "" })
}
fn set(row: &mut Row, col: &str, v: Option<i64>) {
    if let Some(c) = row.iter_mut().find(|c| c.0 == col) {
        c.1 = v.map_or(Value::Null, Value::Integer);
    }
}

fn append(tx: &Transaction, from: &Connection, only: Option<&BTreeSet<i64>>) -> Result<Added> {
    let wanted = |id: i64| only.is_none_or(|o| o.contains(&id));
    let mut out = Added::default();
    let mut persons = BTreeMap::new();
    let mut preferred = Vec::new();
    let fresh = !tx.prepare("SELECT 1 FROM person")?.exists([])?;
    if fresh {
        for t in ["setting", "event_label"] {
            for (id, mut row) in rows(from, t)? {
                if t == "event_label" {
                    row.insert(0, ("id", id.into()));
                    tx.execute("DELETE FROM event_label WHERE id = ?", [id])?;
                }
                let key = string(&row, "key").to_string();
                if t == "event_label" || !tx.prepare("SELECT 1 FROM setting WHERE key = ?")?.exists([key])? {
                    insert(tx, t, &row)?;
                }
            }
        }
    }
    for (id, mut row) in rows(from, "person")?.into_iter().filter(|r| wanted(r.0)) {
        if let Some(c) = number(&row, "preferred_couple") {
            preferred.push((id, c));
        }
        set(&mut row, "preferred_couple", None);
        let new = insert(tx, "person", &row)?;
        persons.insert(id, new);
        out.ids.push(new);
    }
    out.persons = persons.len();

    // Ein Paar kommt mit, wenn mindestens zwei seiner Mitglieder dabei sind.
    let children: Vec<_> = rows(from, "child")?.into_iter().map(|r| r.1).collect();
    let mut members: BTreeMap<i64, usize> = BTreeMap::new();
    for c in &children {
        if let (Some(k), Some(p)) = (number(c, "couple_id"), number(c, "person_id")) {
            *members.entry(k).or_default() += usize::from(persons.contains_key(&p));
        }
    }
    let mut couples = BTreeMap::new();
    for (id, mut row) in rows(from, "couple")? {
        let mut n = members.get(&id).copied().unwrap_or(0);
        for col in ["partner1", "partner2"] {
            let p = number(&row, col).and_then(|p| persons.get(&p).copied());
            n += usize::from(p.is_some());
            set(&mut row, col, p);
        }
        if only.is_none() || n > 1 {
            couples.insert(id, insert(tx, "couple", &row)?);
        }
    }
    out.couples = couples.len();
    for mut row in children {
        let find = |m: &BTreeMap<i64, i64>, col| number(&row, col).and_then(|i| m.get(&i).copied());
        if let (Some(k), Some(p)) = (find(&couples, "couple_id"), find(&persons, "person_id")) {
            set(&mut row, "couple_id", Some(k));
            set(&mut row, "person_id", Some(p));
            insert(tx, "child", &row)?;
        }
    }
    for (p, c) in preferred {
        if let Some(c) = couples.get(&c) {
            tx.execute("UPDATE person SET preferred_couple = ? WHERE id = ?", [*c, persons[&p]])?;
        }
    }

    let slots = slots(tx, from, &persons)?;
    let labels: BTreeMap<i64, String> =
        rows(from, "event_label")?.into_iter().map(|(i, r)| (i, string(&r, "label").to_string())).collect();
    for (_, mut row) in rows(from, "event")? {
        let Some(p) = number(&row, "person_id").and_then(|p| persons.get(&p).copied()) else { continue };
        let slot = number(&row, "slot").unwrap_or_default();
        set(&mut row, "person_id", Some(p));
        if let Some(s) = slots.get(&slot) {
            set(&mut row, "slot", Some(*s));
            insert(tx, "event", &row)?;
        } else {
            // Kein freier Feldname mehr: als Notiz bleibt die Angabe erhalten.
            let label = labels.get(&slot).cloned().unwrap_or_else(|| format!("Fakt {slot}"));
            let parts = [crate::date::display(string(&row, "date")), string(&row, "text").to_string()];
            let line = parts.into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(", ");
            tx.execute("INSERT INTO note(person_id, text) VALUES (?, ?)", params![p, format!("{label}: {line}")])?;
        }
    }
    for t in ["note", "media", "source"] {
        for (_, mut row) in rows(from, t)? {
            let (p, c) = (number(&row, "person_id"), number(&row, "couple_id"));
            let new = (p.and_then(|p| persons.get(&p).copied()), c.and_then(|c| couples.get(&c).copied()));
            let loose = p.is_none() && c.is_none() && only.is_none();
            if new == (None, None) && !loose {
                continue;
            }
            if t == "media" {
                let digest = string(&row, "sha256").to_string();
                if !tx.prepare("SELECT 1 FROM blob WHERE sha256 = ?")?.exists([&digest])? {
                    let data: Vec<u8> =
                        from.query_row("SELECT data FROM blob WHERE sha256 = ?", [&digest], |r| r.get(0))?;
                    tx.execute("INSERT INTO blob VALUES (?, ?)", params![digest, data])?;
                }
                out.media += 1;
            }
            set(&mut row, "person_id", new.0);
            set(&mut row, "couple_id", new.1);
            insert(tx, t, &row)?;
        }
    }
    check_acyclic(tx)?;
    Ok(out)
}

/// Ordnet die Faktenfelder der Quelle denen des Ziels zu: gleicher Name, sonst ein unbenutztes Feld.
fn slots(tx: &Transaction, from: &Connection, persons: &BTreeMap<i64, i64>) -> Result<BTreeMap<i64, i64>> {
    let label = |c: &Connection, slot: i64| -> Result<String> {
        let l: Option<String> =
            c.query_row("SELECT label FROM event_label WHERE id = ?", [slot], |r| r.get(0)).optional()?;
        Ok(l.unwrap_or_default())
    };
    let is_default =
        |l: &str, slot: i64| l.is_empty() || l == format!("Fakt {slot}") || l == format!("Ereignis {slot}");
    let used: BTreeSet<i64> = rows(from, "event")?
        .iter()
        .filter(|(_, r)| number(r, "person_id").is_some_and(|p| persons.contains_key(&p)))
        .filter_map(|(_, r)| number(r, "slot"))
        .collect();
    let mut map = BTreeMap::new();
    for s in &used {
        let name = label(from, *s)?.trim().to_lowercase();
        for t in 1..=13 {
            let same = label(tx, t)?.trim().to_lowercase() == name && !is_default(&label(tx, t)?, t);
            if same && !map.values().any(|v| *v == t) {
                map.insert(*s, t);
                break;
            }
        }
    }
    for s in used {
        if map.contains_key(&s) {
            continue;
        }
        let name = label(from, s)?;
        for t in std::iter::once(s).chain(1..=13) {
            let free = is_default(&label(tx, t)?, t)
                && !map.values().any(|v| *v == t)
                && !tx.prepare("SELECT 1 FROM event WHERE slot = ?")?.exists([t])?;
            if free {
                let name = if is_default(&name, s) { format!("Fakt {t}") } else { name };
                tx.execute(
                    "INSERT INTO event_label VALUES (?1, ?2) ON CONFLICT (id) DO UPDATE SET label = ?2",
                    params![t, name],
                )?;
                map.insert(s, t);
                break;
            }
        }
    }
    Ok(map)
}
