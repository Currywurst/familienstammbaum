//! Abfragen und fachliche Vorgänge für die Oberfläche.

use crate::error::{Error, Result};
use crate::store::{set_field, Store};
use crate::{date, schema};
use rusqlite::{params, Connection, OptionalExtension, Transaction};
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;

#[derive(Debug, Serialize)]
pub struct IndexRow {
    pub id: i64,
    pub name: String,
    pub sex: String,
    pub birth: String,
    pub death: String,
}

/// Vorname, Nachname, Zusatz. Wie im alten Programm legt `\Baur Weiss\` mehrteilige Nachnamen fest,
/// `\\` heißt „kein Nachname“, Zusätze wie `Jr.` stehen nach einem Komma, römische Ziffern ohne.
pub fn split_name(name: &str) -> (String, String, String) {
    let tidy = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let parts: Vec<&str> = name.split('\\').collect();
    if let [given, family, suffix] = parts[..] {
        return (tidy(given), tidy(family), tidy(suffix.trim_start_matches([',', ' '])));
    }
    let (main, mut suffix) = name.split_once(',').map_or((name, String::new()), |(m, s)| (m, tidy(s)));
    let mut words: Vec<&str> = main.split_whitespace().collect();
    let roman = |w: &&str| w.len() <= 8 && w.bytes().all(|b| b"IVX".contains(&b));
    if suffix.is_empty() && words.len() > 2 {
        suffix = words.pop_if(|w| roman(&*w)).unwrap_or_default().to_string();
    }
    let family = if words.len() > 1 { words.pop().unwrap_or_default() } else { "" };
    (words.join(" "), family.to_string(), suffix)
}

/// „Karl Friedrich Lindner“ → „Lindner, Karl Friedrich“.
pub fn sort_name(name: &str) -> String {
    let (given, family, suffix) = split_name(name);
    [family, given, suffix].into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(", ")
}

/// Name zum Anzeigen, ohne die Schrägstriche der Eingabe.
pub fn plain_name(name: &str) -> String {
    name.replace('\\', " ").split_whitespace().collect::<Vec<_>>().join(" ").replace(" ,", ",")
}

/// Eine Zeile als JSON; Datumsfelder zusätzlich als `<feld>_text`.
pub(crate) fn row(c: &Connection, table: &str, id: i64) -> Result<Value> {
    let cols = schema::columns(table).ok_or_else(|| Error::user("Unbekannte Tabelle"))?;
    let sql = format!("SELECT {} FROM {table} WHERE id = ?", cols.join(", "));
    c.prepare_cached(&sql)?
        .query_row([id], |r| {
            let mut m = Map::new();
            m.insert("id".into(), id.into());
            for (i, col) in cols.iter().enumerate() {
                let v = match r.get_ref(i)? {
                    rusqlite::types::ValueRef::Integer(n) => n.into(),
                    rusqlite::types::ValueRef::Text(t) => String::from_utf8_lossy(t).into_owned().into(),
                    _ => Value::Null,
                };
                if let (true, Some(s)) = (*col == "date" || col.ends_with("_date"), v.as_str()) {
                    m.insert(format!("{col}_text"), date::display(s).into());
                }
                m.insert((*col).into(), v);
            }
            Ok(Value::Object(m))
        })
        .optional()?
        .ok_or_else(|| Error::user("Der Eintrag existiert nicht mehr."))
}

/// Angaben für ein Kästchen in Ahnen- und Nachkommentafel.
fn brief(c: &Connection, id: i64) -> Result<Value> {
    let p = row(c, "person", id)?;
    Ok(json!({
        "id": id, "name": plain_name(p["name"].as_str().unwrap_or_default()), "sex": p["sex"], "birth": p["birth_date_text"], "birth_place": p["birth_place"],
        "death": p["death_date_text"], "death_place": p["death_place"], "occupation": p["occupation"]
    }))
}

pub(crate) fn ids(c: &Connection, sql: &str, id: i64) -> Result<Vec<i64>> {
    let mut q = c.prepare_cached(sql)?;
    let v = q.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    Ok(v)
}

/// Von wem aus eine neue Familienseite geöffnet wurde.
#[derive(Clone, Copy, Debug, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    Partner(i64),
    Child(i64),
}

/// Zeile, in die auf einer neuen Familienseite zuerst geschrieben wurde.
#[derive(Clone, Copy, Debug, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Partner1,
    Partner2,
    Child,
}

pub(crate) const COUPLES_OF: &str = "SELECT id FROM couple WHERE ?1 IN (partner1, partner2) ORDER BY ltrim(start_date, '<>~?') = '', ltrim(start_date, '<>~?'), id";
pub(crate) const CHILDREN_OF: &str = "SELECT person_id FROM child WHERE couple_id = ? ORDER BY position, id";
pub(crate) const PARENTS_OF: &str = "SELECT couple_id FROM child WHERE person_id = ? ORDER BY preferred DESC, id";

impl Store {
    pub fn index(&self) -> Result<Vec<IndexRow>> {
        let mut q = self.conn.prepare("SELECT id, name, sex, birth_date, death_date FROM person")?;
        let mut v = q
            .query_map([], |r| {
                Ok(IndexRow {
                    id: r.get(0)?,
                    name: sort_name(&r.get::<_, String>(1)?),
                    sex: r.get(2)?,
                    birth: date::display(&r.get::<_, String>(3)?),
                    death: date::display(&r.get::<_, String>(4)?),
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let key = |s: &str| s.to_lowercase().replace('ä', "a").replace('ö', "o").replace('ü', "u").replace('ß', "ss");
        v.sort_by_cached_key(|r| (key(&r.name), r.id));
        Ok(v)
    }

    /// Alles, was „Mehr zu“ über eine Person zeigt.
    pub fn person(&self, id: i64) -> Result<Value> {
        let c = &self.conn;
        let mut p = row(c, "person", id)?;
        p["events"] = belonging(c, "event", "person_id", id)?;
        attachments(c, &mut p, "person_id", id)?;
        p["couples"] = ids(c, COUPLES_OF, id)?.into();
        p["parents"] = ids(c, PARENTS_OF, id)?.into();
        let mut q = c.prepare_cached(
            "SELECT json_object('id', k.id, 'couple', k.couple_id, 'father', a.name, 'mother', b.name, \
             'father_id', a.id, 'mother_id', b.id, 'father_relation', k.father_relation, \
             'mother_relation', k.mother_relation, 'hide_father', k.hide_father, 'hide_mother', k.hide_mother, \
             'preferred', k.preferred) FROM child k JOIN couple e ON e.id = k.couple_id \
             LEFT JOIN person a ON a.id = e.partner1 LEFT JOIN person b ON b.id = e.partner2 \
             WHERE k.person_id = ? ORDER BY k.preferred DESC, k.id",
        )?;
        let links = q.query_map([id], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
        p["parent_links"] = links.iter().filter_map(|s| serde_json::from_str::<Value>(s).ok()).collect();
        Ok(p)
    }

    /// Familienseite eines Paares.
    pub fn family(&self, couple: i64) -> Result<Value> {
        let c = &self.conn;
        let mut f = row(c, "couple", couple)?;
        for k in ["partner1", "partner2"] {
            if let Some(id) = f[k].as_i64() {
                f[k] = self.person(id)?;
            }
        }
        let kids: Result<Vec<_>> = ids(c, CHILDREN_OF, couple)?.into_iter().map(|i| self.person(i)).collect();
        f["children"] = kids?.into();
        attachments(c, &mut f, "couple_id", couple)?;
        Ok(f)
    }

    /// Paar, dessen Familienseite zu einer Person gehört: eigene Ehe, sonst die der Eltern.
    pub fn couple_for(&self, person: i64) -> Result<Option<i64>> {
        let preferred: Option<i64> = self
            .conn
            .query_row("SELECT preferred_couple FROM person WHERE id = ?", [person], |r| r.get(0))
            .optional()?
            .flatten();
        let mut own = ids(&self.conn, COUPLES_OF, person)?;
        own.sort_by_key(|c| Some(*c) != preferred);
        Ok(own.first().copied().or(ids(&self.conn, PARENTS_OF, person)?.first().copied()))
    }

    pub fn first_couple(&self) -> Result<Option<i64>> {
        Ok(self.conn.query_row(
            "SELECT couple_id FROM (SELECT id AS couple_id, coalesce(min(partner1, partner2), partner1, partner2) p FROM couple) \
             ORDER BY p NULLS LAST LIMIT 1", [], |r| r.get(0)).optional()?)
    }

    /// Vorfahren bis `depth` Generationen. `siblings` stehen nur bei der Ausgangsperson.
    pub fn ancestors(&self, id: i64, depth: u32) -> Result<Value> {
        let mut out = self.ancestor(id, depth)?;
        let mut siblings = BTreeSet::new();
        for couple in ids(&self.conn, PARENTS_OF, id)?.into_iter().take(1) {
            siblings.extend(ids(&self.conn, CHILDREN_OF, couple)?);
        }
        siblings.remove(&id);
        out["siblings"] = siblings.into_iter().map(|s| brief(&self.conn, s)).collect::<Result<Vec<_>>>()?.into();
        Ok(out)
    }

    fn ancestor(&self, id: i64, depth: u32) -> Result<Value> {
        let mut out = brief(&self.conn, id)?;
        let Some(couple) = ids(&self.conn, PARENTS_OF, id)?.first().copied() else { return Ok(out) };
        if depth == 0 {
            out["more"] = true.into();
            return Ok(out);
        }
        let c = row(&self.conn, "couple", couple)?;
        let hidden: (bool, bool) = self.conn.query_row(
            "SELECT hide_father, hide_mother FROM child WHERE couple_id = ? AND person_id = ?",
            [couple, id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        for (k, col, hide) in [("father", "partner1", hidden.0), ("mother", "partner2", hidden.1)] {
            if let Some(p) = c[col].as_i64().filter(|_| !hide) {
                out[k] = self.ancestor(p, depth - 1)?;
                out[k]["wedding"] = c["start_date_text"].clone();
                out[k]["wedding_place"] = c["start_place"].clone();
            }
        }
        Ok(out)
    }

    pub fn descendants(&self, id: i64, depth: u32) -> Result<Value> {
        let mut out = brief(&self.conn, id)?;
        let mut couples = Vec::new();
        for c in ids(&self.conn, COUPLES_OF, id)? {
            let f = row(&self.conn, "couple", c)?;
            let other = [&f["partner1"], &f["partner2"]].into_iter().filter_map(Value::as_i64).find(|o| *o != id);
            let partner = other.map(|o| brief(&self.conn, o)).transpose()?;
            // „Diese Beziehung nicht in Tafeln angeben“ gilt je Elternteil.
            let hide = if f["partner1"].as_i64() == Some(id) { "hide_father" } else { "hide_mother" };
            let kids = ids(
                &self.conn,
                &format!("SELECT person_id FROM child WHERE couple_id = ? AND {hide} = 0 ORDER BY position, id"),
                c,
            )?;
            let children: Vec<Value> = if depth == 0 {
                Vec::new()
            } else {
                kids.iter().map(|k| self.descendants(*k, depth - 1)).collect::<Result<_>>()?
            };
            couples.push(json!({
                "id": c, "partner": partner, "children": children, "more": depth == 0 && !kids.is_empty(),
                "wedding": f["start_date_text"], "wedding_place": f["start_place"]
            }));
        }
        out["couples"] = couples.into();
        Ok(out)
    }

    /// Tage mit vollständigem Geburts- oder Heiratsdatum in einem Monat; Verstorbene sind gekennzeichnet.
    pub fn calendar(&self, month: u32) -> Result<Vec<Value>> {
        let mut q = self.conn.prepare(
            "SELECT id, name, birth_date, 'Geburtstag', death_date <> '' FROM person \
             WHERE no_calendar = 0 AND birth_date GLOB ?1 \
             UNION ALL SELECT k.id, coalesce(a.name, '?') || ' und ' || coalesce(b.name, '?'), k.start_date, 'Hochzeitstag', \
             coalesce(a.death_date, '') <> '' OR coalesce(b.death_date, '') <> '' OR k.end_date <> '' FROM couple k \
             LEFT JOIN person a ON a.id = k.partner1 LEFT JOIN person b ON b.id = k.partner2 WHERE k.start_date GLOB ?1 \
             AND coalesce(a.no_calendar, 0) = 0 AND coalesce(b.no_calendar, 0) = 0 \
             ORDER BY 3",
        )?;
        let v = q
            .query_map([format!("[0-9][0-9][0-9][0-9]-{month:02}-[0-9][0-9]")], |r| {
                let d: String = r.get(2)?;
                Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "year": d[..4], "day": d[8..].parse::<u32>().unwrap_or(0),
                    "kind": r.get::<_, String>(3)?, "past": r.get::<_, bool>(4)? }))
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(v)
    }

    pub fn count(&self, table: &str) -> Result<i64> {
        schema::columns(table).ok_or_else(|| Error::user("Unbekannte Tabelle"))?;
        Ok(self.conn.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))?)
    }

    pub fn event_labels(&self) -> Result<Vec<String>> {
        let mut q = self.conn.prepare("SELECT label FROM event_label ORDER BY id")?;
        let v = q.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        Ok(v)
    }

    pub fn unassigned(&self) -> Result<Value> {
        let q = |t: &str| -> Result<Vec<Value>> {
            let mut s = self
                .conn
                .prepare(&format!("SELECT id FROM {t} WHERE person_id IS NULL AND couple_id IS NULL ORDER BY id"))?;
            let v: Vec<i64> = s.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            v.into_iter().map(|i| row(&self.conn, t, i)).collect()
        };
        Ok(json!({ "notes": q("note")?, "media": q("media")? }))
    }

    pub fn import_info(&self) -> Result<Value> {
        Ok(self
            .conn
            .query_row("SELECT name, imported_at, sha256, findings FROM legacy_source ORDER BY id LIMIT 1", [], |r| {
                Ok(json!({ "name": r.get::<_, String>(0)?, "at": r.get::<_, String>(1)?, "sha256": r.get::<_, String>(2)?,
                    "findings": r.get::<_, String>(3)?.lines().collect::<Vec<_>>() }))
            })
            .optional()?
            .unwrap_or(Value::Null))
    }

    pub fn media(&self, id: i64) -> Result<(String, Vec<u8>)> {
        self.conn
            .query_row("SELECT m.mime, b.data FROM media m JOIN blob b USING (sha256) WHERE m.id = ?", [id], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?
            .ok_or_else(|| Error::user("Das Bild existiert nicht mehr."))
    }

    pub fn add_person(&mut self, user: &str, name: &str, sex: &str) -> Result<i64> {
        self.edit(user, "Person hinzugefügt", |tx| new_person(tx, name, sex))
    }

    /// Neues Paar für eine Person ohne Partner oder mit einem weiteren Partner.
    pub fn add_partner(&mut self, user: &str, person: i64, name: &str) -> Result<i64> {
        self.edit(user, "Ehepartner hinzugefügt", |tx| {
            let sex: String = tx
                .query_row("SELECT sex FROM person WHERE id = ?", [person], |r| r.get(0))
                .optional()?
                .ok_or_else(|| Error::user("Die Person existiert nicht mehr."))?;
            let other = new_person(
                tx,
                name,
                match sex.as_str() {
                    "M" => "W",
                    "W" => "M",
                    _ => "",
                },
            )?;
            let (a, b) = if sex == "W" { (other, person) } else { (person, other) };
            tx.execute("INSERT INTO couple(partner1, partner2, start_status) VALUES (?, ?, 'Verheiratet')", [a, b])?;
            Ok(tx.last_insert_rowid())
        })
    }

    /// Füllt den leeren Platz auf einer Familienseite.
    pub fn fill_partner(&mut self, user: &str, couple: i64, first: bool, name: &str) -> Result<i64> {
        self.edit(user, "Ehepartner hinzugefügt", |tx| {
            let p = new_person(tx, name, if first { "M" } else { "W" })?;
            let col = if first { "partner1" } else { "partner2" };
            let n = tx.execute(&format!("UPDATE couple SET {col} = ? WHERE id = ? AND {col} IS NULL"), [p, couple])?;
            if n == 1 {
                Ok(p)
            } else {
                Err(Error::user("Der Platz ist inzwischen belegt."))
            }
        })
    }

    pub fn add_child(&mut self, user: &str, couple: i64, name: &str, sex: &str) -> Result<i64> {
        self.edit(user, "Kind hinzugefügt", |tx| {
            let p = new_person(tx, name, sex)?;
            attach(tx, couple, p)?;
            Ok(p)
        })
    }

    pub fn add_parents(&mut self, user: &str, child: i64) -> Result<i64> {
        self.edit(user, "Eltern angelegt", |tx| {
            tx.execute("INSERT INTO couple(start_status) VALUES ('Verheiratet')", [])?;
            let couple = tx.last_insert_rowid();
            attach(tx, couple, child)?;
            Ok(couple)
        })
    }

    /// Erste Eingabe auf einer neuen Familienseite. Vorgegeben ist die Person, von der aus die Seite geöffnet
    /// wurde, entweder als Partner oder als Kind. Paar und eingetragene Person entstehen in einem Schritt,
    /// bis dahin steht nichts in der Datei. Das Geschlecht zählt nur beim Kind. Liefert das Paar.
    pub fn start_family(&mut self, user: &str, origin: Origin, entry: Option<(Role, &str, &str)>) -> Result<i64> {
        let action = match (&origin, &entry) {
            (Origin::Child(_), _) => "Eltern angelegt",
            (_, Some((Role::Child, ..))) => "Kind hinzugefügt",
            _ => "Ehepartner hinzugefügt",
        };
        self.edit(user, action, |tx| {
            let (Origin::Partner(person) | Origin::Child(person)) = origin;
            let sex: String = tx
                .query_row("SELECT sex FROM person WHERE id = ?", [person], |r| r.get(0))
                .optional()?
                .ok_or_else(|| Error::user("Die Person existiert nicht mehr."))?;
            let (mut slots, mut children) = ([None, None], Vec::new());
            match origin {
                Origin::Child(p) => children.push(p),
                Origin::Partner(p) => slots[usize::from(sex == "W")] = Some(p),
            }
            if let Some((role, name, sex)) = entry {
                let slot = match role {
                    Role::Partner1 => 0,
                    Role::Partner2 => 1,
                    Role::Child => 2,
                };
                if slots.get(slot).is_some_and(Option::is_some) {
                    return Err(Error::user("Der Platz ist inzwischen belegt."));
                }
                let new = new_person(tx, name, ["M", "W", sex][slot])?;
                match slots.get_mut(slot) {
                    Some(s) => *s = Some(new),
                    None => children.push(new),
                }
            }
            tx.execute("INSERT INTO couple(partner1, partner2, start_status) VALUES (?, ?, 'Verheiratet')", slots)?;
            let couple = tx.last_insert_rowid();
            for c in children {
                attach(tx, couple, c)?;
            }
            Ok(couple)
        })
    }

    pub fn attach_child(&mut self, user: &str, couple: i64, person: i64) -> Result<()> {
        self.attach_child_as(user, couple, person, false, None)
    }

    /// Wie im alten Programm: auf Wunsch samt Geschwistern (Kinder der bevorzugten Eltern) und mit
    /// Angabe der Beziehung zu Vater und Mutter.
    pub fn attach_child_as(
        &mut self,
        user: &str,
        couple: i64,
        person: i64,
        siblings: bool,
        relations: Option<(&str, &str)>,
    ) -> Result<()> {
        self.edit(user, "Kind angefügt", |tx| {
            let mut all = vec![person];
            if siblings {
                all.extend(ids(
                    tx,
                    "SELECT o.person_id FROM child me JOIN child o ON o.couple_id = me.couple_id \
                     WHERE me.person_id = ?1 AND me.preferred = 1 AND o.person_id <> ?1 ORDER BY o.position, o.id",
                    person,
                )?);
            }
            let there = ids(tx, CHILDREN_OF, couple)?;
            for p in all {
                if p != person && there.contains(&p) {
                    continue;
                }
                attach(tx, couple, p)?;
                if let Some((father, mother)) = relations {
                    tx.execute(
                        "UPDATE child SET father_relation = ?, mother_relation = ? \
                         WHERE couple_id = ? AND person_id = ?",
                        params![father, mother, couple, p],
                    )?;
                }
            }
            Ok(())
        })
    }

    pub fn detach_child(&mut self, user: &str, couple: i64, person: i64) -> Result<()> {
        self.edit(user, "Kind abgetrennt", |tx| {
            match tx.execute("DELETE FROM child WHERE couple_id = ? AND person_id = ?", [couple, person])? {
                1 => Ok(()),
                _ => Err(Error::user("Das Kind gehört nicht zu dieser Familie.")),
            }
        })
    }

    /// Tauscht ein Kind mit seinem Nachbarn (`up`: nach oben).
    pub fn move_child(&mut self, user: &str, couple: i64, person: i64, up: bool) -> Result<()> {
        self.edit(user, "Kind verschoben", |tx| {
            let mut order = ids(tx, CHILDREN_OF, couple)?;
            let i = order.iter().position(|p| *p == person).ok_or_else(|| Error::user("Kind nicht gefunden"))?;
            let j = if up { i.checked_sub(1) } else { Some(i + 1).filter(|j| *j < order.len()) };
            let Some(j) = j else { return Ok(()) };
            order.swap(i, j);
            crate::edit::set_order(tx, couple, &order)
        })
    }

    pub fn set_event(
        &mut self,
        user: &str,
        person: i64,
        slot: i64,
        field: &str,
        expected: &str,
        value: &str,
    ) -> Result<()> {
        self.edit(user, "Geändert", |tx| {
            let id: Option<i64> = tx
                .query_row("SELECT id FROM event WHERE person_id = ? AND slot = ?", [person, slot], |r| r.get(0))
                .optional()?;
            let id = match id {
                Some(i) => i,
                None if value.trim().is_empty() => return Ok(()),
                None => {
                    tx.execute("INSERT INTO event(person_id, slot) VALUES (?, ?)", [person, slot])?;
                    tx.last_insert_rowid()
                }
            };
            set_field(tx, "event", id, field, Some(expected), value)
        })
    }

    /// Alle Zeilen aller Tabellen, für Listen, Tafeln, Etiketten und Fehlersuche.
    pub fn tables(&self) -> Result<Value> {
        let mut out = Map::new();
        for t in ["person", "couple", "child", "event", "note", "media", "source", "ignored"] {
            let all = ids(&self.conn, &format!("SELECT id FROM {t} WHERE ? = 0 ORDER BY id"), 0)?;
            let mut rows = all.into_iter().map(|i| row(&self.conn, t, i)).collect::<Result<Vec<_>>>()?;
            if t == "person" {
                for p in &mut rows {
                    let (given, family, suffix) = split_name(p["name"].as_str().unwrap_or_default());
                    p["given"] = given.into();
                    p["family"] = family.into();
                    p["suffix"] = suffix.into();
                }
            }
            out.insert(t.into(), rows.into());
        }
        Ok(out.into())
    }

    pub fn add_note(&mut self, user: &str, person: i64, text: &str) -> Result<i64> {
        self.edit(user, "Notiz hinzugefügt", |tx| {
            tx.execute("INSERT INTO note(person_id, text) VALUES (?, ?)", params![person, text])?;
            Ok(tx.last_insert_rowid())
        })
    }

    /// Entfernt Personen samt Verknüpfungen. Alles bleibt über die Historie wiederherstellbar.
    pub fn delete_persons(&mut self, user: &str, persons: &[i64]) -> Result<()> {
        let action = if persons.len() == 1 { "Person gelöscht" } else { "Personen gelöscht" };
        self.edit(user, action, |tx| persons.iter().try_for_each(|p| delete_person(tx, *p)))
    }

    pub fn delete_person(&mut self, user: &str, id: i64) -> Result<()> {
        self.delete_persons(user, &[id])
    }
}

fn delete_person(tx: &Transaction, id: i64) -> Result<()> {
    let mut couples = ids(tx, COUPLES_OF, id)?;
    couples.extend(ids(tx, PARENTS_OF, id)?);
    for t in ["child", "event", "note", "media", "source", "ignored"] {
        tx.execute(&format!("DELETE FROM {t} WHERE person_id = ?"), [id])?;
    }
    tx.execute("UPDATE person SET preferred_couple = NULL WHERE id = ? AND preferred_couple IS NOT NULL", [id])?;
    tx.execute("UPDATE couple SET partner1 = NULL WHERE partner1 = ?", [id])?;
    tx.execute("UPDATE couple SET partner2 = NULL WHERE partner2 = ?", [id])?;
    for c in couples {
        let empty = tx
            .prepare(
                "SELECT 1 FROM couple WHERE id = ? AND partner1 IS NULL AND partner2 IS NULL \
                 AND NOT EXISTS (SELECT 1 FROM child WHERE couple_id = couple.id)",
            )?
            .exists([c])?;
        if empty {
            delete_couple(tx, c)?;
        }
    }
    match tx.execute("DELETE FROM person WHERE id = ?", [id])? {
        1 => Ok(()),
        _ => Err(Error::user("Die Person existiert nicht mehr.")),
    }
}

/// Entfernt ein Paar ohne Kinder samt allem, was daran hängt.
pub(crate) fn delete_couple(tx: &Transaction, id: i64) -> Result<()> {
    for t in ["note", "media", "source"] {
        tx.execute(&format!("DELETE FROM {t} WHERE couple_id = ?"), [id])?;
    }
    tx.execute("UPDATE person SET preferred_couple = NULL WHERE preferred_couple = ?", [id])?;
    tx.execute("DELETE FROM couple WHERE id = ?", [id])?;
    Ok(())
}

/// Zeilen einer Tabelle, die zu einer Person oder Ehe gehören.
fn belonging(c: &Connection, table: &str, owner: &str, id: i64) -> Result<Value> {
    let order = if table == "media" { "position, id" } else { "id" };
    let list: Result<Vec<_>> = ids(c, &format!("SELECT id FROM {table} WHERE {owner} = ? ORDER BY {order}"), id)?
        .into_iter()
        .map(|i| row(c, table, i))
        .collect();
    Ok(list?.into())
}

fn attachments(c: &Connection, v: &mut Value, owner: &str, id: i64) -> Result<()> {
    v["notes"] = belonging(c, "note", owner, id)?;
    v["media"] = belonging(c, "media", owner, id)?;
    let mut sources = Map::new();
    let mut q = c.prepare_cached(&format!("SELECT field, text FROM source WHERE {owner} = ?"))?;
    for s in q.query_map([id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
        let (field, text) = s?;
        sources.insert(field, text.into());
    }
    v["sources"] = sources.into();
    Ok(())
}

pub(crate) fn new_person(tx: &Transaction, name: &str, sex: &str) -> Result<i64> {
    if name.trim().is_empty() {
        return Err(Error::user("Bitte einen Namen eingeben."));
    }
    tx.execute("INSERT INTO person(name, sex) VALUES (?, ?)", params![name.trim(), sex])?;
    Ok(tx.last_insert_rowid())
}

/// Niemand darf sein eigener Vorfahre werden.
pub(crate) fn attach(tx: &Transaction, couple: i64, person: i64) -> Result<()> {
    let mut todo: Vec<i64> = partners(tx, couple)?;
    let mut seen = BTreeSet::new();
    while let Some(p) = todo.pop() {
        if p == person {
            return Err(Error::user("Das geht nicht: Die Person wäre ihr eigener Vorfahre."));
        }
        if seen.insert(p) {
            for c in ids(tx, PARENTS_OF, p)? {
                todo.extend(partners(tx, c)?);
            }
        }
    }
    let known = tx.prepare("SELECT 1 FROM child WHERE couple_id = ? AND person_id = ?")?.exists([couple, person])?;
    if known {
        return Err(Error::user("Das Kind gehört bereits zu dieser Familie."));
    }
    tx.execute(
        "INSERT INTO child(couple_id, person_id, position, preferred) VALUES (?1, ?2, \
         (SELECT coalesce(max(position), 0) + 1 FROM child WHERE couple_id = ?1), \
         NOT EXISTS (SELECT 1 FROM child WHERE person_id = ?2 AND preferred = 1))",
        [couple, person],
    )?;
    Ok(())
}

/// Prüft den ganzen Bestand auf Kreise, etwa wenn ein Zurücksetzen alte Verweise wieder einfügt.
pub(crate) fn check_acyclic(c: &Connection) -> Result<()> {
    let mut q = c.prepare(
        "SELECT person_id, partner1 FROM child JOIN couple ON couple.id = couple_id WHERE partner1 IS NOT NULL \
         UNION SELECT person_id, partner2 FROM child JOIN couple ON couple.id = couple_id WHERE partner2 IS NOT NULL",
    )?;
    let mut edges: Vec<(i64, i64)> =
        q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    // Wer keine Eltern mehr offen hat, kann in keinem Kreis liegen und fällt heraus.
    loop {
        let children: BTreeSet<i64> = edges.iter().map(|e| e.0).collect();
        let before = edges.len();
        edges.retain(|e| children.contains(&e.1));
        if edges.is_empty() {
            return Ok(());
        }
        if edges.len() == before {
            return Err(Error::user("Das geht nicht: Eine Person wäre ihr eigener Vorfahre."));
        }
    }
}

pub(crate) fn partners(c: &Connection, couple: i64) -> Result<Vec<i64>> {
    let (a, b): (Option<i64>, Option<i64>) = c
        .query_row("SELECT partner1, partner2 FROM couple WHERE id = ?", [couple], |r| Ok((r.get(0)?, r.get(1)?)))
        .optional()?
        .ok_or_else(|| Error::user("Die Familie existiert nicht mehr."))?;
    Ok(a.into_iter().chain(b).collect())
}
