//! Vorgänge an Beziehungen, Bildern, Quellen und Voreinstellungen.

use crate::error::{Error, Result};
use crate::model::{attach, check_acyclic, delete_couple, ids, new_person, partners, CHILDREN_OF};
use crate::store::{sha256, Store};
use rusqlite::{params, OptionalExtension, Transaction};
use serde::Deserialize;

/// Wozu Notiz, Bild oder Quelle gehört.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Owner {
    Person(i64),
    Couple(i64),
}
impl Owner {
    fn column(self) -> (&'static str, i64) {
        match self {
            Self::Person(id) => ("person_id", id),
            Self::Couple(id) => ("couple_id", id),
        }
    }
    fn check(self, tx: &Transaction) -> Result<()> {
        let (table, id) = match self {
            Self::Person(id) => ("person", id),
            Self::Couple(id) => ("couple", id),
        };
        match tx.prepare(&format!("SELECT 1 FROM {table} WHERE id = ?"))?.exists([id])? {
            true => Ok(()),
            false => Err(Error::user("Der Eintrag existiert nicht mehr.")),
        }
    }
}

const MAX_MEDIA: usize = 200 << 20;

fn exactly_one(n: usize, message: &str) -> Result<()> {
    if n == 1 {
        Ok(())
    } else {
        Err(Error::user(message))
    }
}

/// Dateiart nach Inhalt. Was der Browser ausführen könnte (HTML, SVG), gilt als unbekanntes Objekt.
pub(crate) fn mime(data: &[u8]) -> (&'static str, &'static str) {
    let at = |i: usize, s: &[u8]| data.get(i..).is_some_and(|d| d.starts_with(s));
    match () {
        () if at(0, b"\x89PNG\r\n") => ("image/png", "Bild"),
        () if at(0, b"\xff\xd8\xff") => ("image/jpeg", "Bild"),
        () if at(0, b"GIF8") => ("image/gif", "Bild"),
        () if at(0, b"BM") => ("image/bmp", "Bild"),
        () if at(0, b"RIFF") && at(8, b"WEBP") => ("image/webp", "Bild"),
        () if at(0, b"II*\0") || at(0, b"MM\0*") => ("image/tiff", "Bild"),
        () if at(4, b"ftyphei") || at(4, b"ftypmif1") => ("image/heic", "Bild"),
        () if at(0, b"RIFF") && at(8, b"WAVE") => ("audio/wav", "Sound-Clip"),
        () if at(0, b"ID3") || at(0, b"\xff\xfb") => ("audio/mpeg", "Sound-Clip"),
        () if at(4, b"ftypM4A") => ("audio/mp4", "Sound-Clip"),
        () if at(4, b"ftyp") => ("video/mp4", "Video-Clip"),
        () if at(0, b"%PDF") => ("application/pdf", "Dokument"),
        () => ("application/octet-stream", "Anderes Objekt"),
    }
}

/// Base64, wie es die Oberfläche beim Lesen einer Datei liefert.
fn decode(text: &str) -> Result<Vec<u8>> {
    let bad = || Error::user("Die Datei konnte nicht gelesen werden.");
    let text = text.trim_end_matches('=');
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0);
    for b in text.bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return Err(bad()),
        };
        acc = acc << 6 | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    if text.len() % 4 == 1 {
        return Err(bad());
    }
    Ok(out)
}

pub(crate) fn insert_media(tx: &Transaction, owner: Owner, title: &str, data: &[u8]) -> Result<i64> {
    let ((col, id), digest, (mime, kind)) = (owner.column(), sha256(data), mime(data));
    if !tx.prepare("SELECT 1 FROM blob WHERE sha256 = ?")?.exists([&digest])? {
        tx.execute("INSERT INTO blob VALUES (?, ?)", params![digest, data])?;
    }
    tx.execute(
        &format!(
            "INSERT INTO media({col}, title, mime, sha256, kind, position) VALUES (?1, ?2, ?3, ?4, ?5, \
             (SELECT coalesce(max(position), 0) + 1 FROM media WHERE {col} = ?1))"
        ),
        params![id, title.trim(), mime, digest, kind],
    )?;
    Ok(tx.last_insert_rowid())
}

/// Hängt weiteren Text an, statt vorhandenen zu ersetzen.
pub(crate) fn put_source(tx: &Transaction, owner: Owner, field: &str, text: &str) -> Result<()> {
    let (col, id) = owner.column();
    let old: Option<String> = tx
        .query_row(&format!("SELECT text FROM source WHERE {col} = ? AND field = ?"), params![id, field], |r| r.get(0))
        .optional()?;
    match old {
        Some(o) if o.contains(text) => {}
        Some(o) => {
            tx.execute(
                &format!("UPDATE source SET text = ? WHERE {col} = ? AND field = ?"),
                params![format!("{o}\n{text}"), id, field],
            )?;
        }
        None => {
            tx.execute(&format!("INSERT INTO source({col}, field, text) VALUES (?, ?, ?)"), params![id, field, text])?;
        }
    }
    Ok(())
}

impl Store {
    pub fn add_owned_note(&mut self, user: &str, owner: Owner, text: &str) -> Result<i64> {
        self.edit(user, "Notiz hinzugefügt", |tx| {
            owner.check(tx)?;
            let (col, id) = owner.column();
            tx.execute(&format!("INSERT INTO note({col}, text) VALUES (?, ?)"), params![id, text.trim()])?;
            Ok(tx.last_insert_rowid())
        })
    }

    pub fn delete_note(&mut self, user: &str, id: i64) -> Result<()> {
        self.edit(user, "Notiz gelöscht", |tx| {
            exactly_one(tx.execute("DELETE FROM note WHERE id = ?", [id])?, "Die Notiz existiert nicht mehr.")
        })
    }

    /// Fügt ein Bild oder anderes Objekt ein. `data` ist Base64.
    pub fn add_media(&mut self, user: &str, owner: Owner, title: &str, data: &str) -> Result<i64> {
        let data = decode(data)?;
        if data.is_empty() || data.len() > MAX_MEDIA {
            return Err(Error::user("Die Datei ist leer oder größer als 200 MB."));
        }
        self.edit(user, "Bild/Objekt eingefügt", |tx| {
            owner.check(tx)?;
            insert_media(tx, owner, title, &data)
        })
    }

    pub fn delete_media(&mut self, user: &str, id: i64) -> Result<()> {
        self.edit(user, "Bild/Objekt gelöscht", |tx| {
            exactly_one(tx.execute("DELETE FROM media WHERE id = ?", [id])?, "Das Bild existiert nicht mehr.")
        })
    }

    /// Legt die Reihenfolge im Sammelalbum fest.
    pub fn order_media(&mut self, user: &str, order: &[i64]) -> Result<()> {
        self.edit(user, "Sammelalbum sortiert", |tx| {
            for (i, id) in order.iter().enumerate() {
                tx.execute("UPDATE media SET position = ? WHERE id = ?", params![i as i64 + 1, id])?;
            }
            Ok(())
        })
    }

    /// Höchstens ein Bild je Person oder Ehe ist für einen Zweck bevorzugt.
    pub fn prefer_media(&mut self, user: &str, id: i64, purpose: &str, on: bool) -> Result<()> {
        if !["for_tree1", "for_tree2", "for_tree3", "for_label", "for_sheet"].contains(&purpose) {
            return Err(Error::user("Unbekannter Zweck"));
        }
        self.edit(user, "Bevorzugtes Bild/Objekt", |tx| {
            if on {
                tx.execute(
                    &format!(
                        "UPDATE media SET {purpose} = 0 WHERE {purpose} = 1 AND id <> ?1 AND EXISTS (SELECT 1 FROM \
                         media m WHERE m.id = ?1 AND m.person_id IS media.person_id AND m.couple_id IS media.couple_id)"
                    ),
                    [id],
                )?;
            }
            let n = tx.execute(&format!("UPDATE media SET {purpose} = ? WHERE id = ?"), params![on, id])?;
            exactly_one(n, "Das Bild existiert nicht mehr.")
        })
    }

    /// Quelle zu einem Feld; leerer Text entfernt sie.
    pub fn set_source(&mut self, user: &str, owner: Owner, field: &str, old: &str, new: &str) -> Result<()> {
        let known =
            ["name", "birth", "death", "start", "end", "other", "occupation", "cause", "address", "medical", "note"];
        let event =
            field.strip_prefix("event").and_then(|n| n.parse::<u8>().ok()).is_some_and(|n| (1..=13).contains(&n));
        if !known.contains(&field) && !event {
            return Err(Error::user("Zu diesem Feld gibt es keine Quellenangabe."));
        }
        self.edit(user, "Quelle", |tx| {
            owner.check(tx)?;
            let (col, id) = owner.column();
            let current: Option<String> = tx
                .query_row(&format!("SELECT text FROM source WHERE {col} = ? AND field = ?"), params![id, field], |r| {
                    r.get(0)
                })
                .optional()?;
            if current.as_deref().unwrap_or_default() != old {
                return Err(Error::user("Die Quelle wurde inzwischen geändert. Bitte noch einmal öffnen."));
            }
            let new = new.trim();
            match (current.is_some(), new.is_empty()) {
                (_, true) => {
                    tx.execute(&format!("DELETE FROM source WHERE {col} = ? AND field = ?"), params![id, field])?
                }
                (true, _) => tx.execute(
                    &format!("UPDATE source SET text = ? WHERE {col} = ? AND field = ?"),
                    params![new, id, field],
                )?,
                (false, _) => tx.execute(
                    &format!("INSERT INTO source({col}, field, text) VALUES (?, ?, ?)"),
                    params![id, field, new],
                )?,
            };
            Ok(())
        })
    }

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self.conn.query_row("SELECT value FROM setting WHERE key = ?", [key], |r| r.get(0)).optional()?)
    }

    pub fn settings(&self) -> Result<std::collections::BTreeMap<String, String>> {
        let mut q = self.conn.prepare("SELECT key, value FROM setting")?;
        let v = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
        Ok(v)
    }

    /// Leerer Wert stellt die Vorgabe wieder her.
    pub fn set_setting(&mut self, user: &str, key: &str, value: &str) -> Result<()> {
        self.edit(user, "Voreinstellung", |tx| {
            if value.is_empty() {
                tx.execute("DELETE FROM setting WHERE key = ?", [key])?;
            } else if tx.execute("UPDATE setting SET value = ? WHERE key = ?", [value, key])? == 0 {
                tx.execute("INSERT INTO setting(key, value) VALUES (?, ?)", [key, value])?;
            }
            Ok(())
        })
    }

    pub fn set_labels(&mut self, user: &str, labels: &[String]) -> Result<()> {
        if labels.len() != 13 {
            return Err(Error::user("Es müssen 13 Feldnamen sein."));
        }
        self.edit(user, "Feldnamen", |tx| {
            for (i, l) in labels.iter().enumerate() {
                let l = if l.trim().is_empty() { format!("Fakt {}", i + 1) } else { l.trim().to_string() };
                if tx.execute("UPDATE event_label SET label = ? WHERE id = ?", params![l, i as i64 + 1])? == 0 {
                    tx.execute("INSERT INTO event_label VALUES (?, ?)", params![i as i64 + 1, l])?;
                }
            }
            Ok(())
        })
    }

    pub fn ignore_error(&mut self, user: &str, person: i64, code: &str, on: bool) -> Result<()> {
        self.edit(user, if on { "Fehler ignoriert" } else { "Fehler wieder beachtet" }, |tx| {
            if !on {
                tx.execute("DELETE FROM ignored WHERE person_id = ? AND code = ?", params![person, code])?;
            } else if !tx
                .prepare("SELECT 1 FROM ignored WHERE person_id = ? AND code = ?")?
                .exists(params![person, code])?
            {
                tx.execute("INSERT INTO ignored(person_id, code) VALUES (?, ?)", params![person, code])?;
            }
            Ok(())
        })
    }

    pub fn reset_ignored(&mut self, user: &str) -> Result<()> {
        self.edit(user, "Ignorierte Fehler zurückgesetzt", |tx| {
            tx.execute("DELETE FROM ignored", [])?;
            Ok(())
        })
    }

    /// Trennt einen Ehepartner ab. Kinder und Angaben bleiben beim anderen.
    pub fn detach_partner(&mut self, user: &str, couple: i64, person: i64) -> Result<()> {
        self.edit(user, "Ehepartner abgetrennt", |tx| {
            let mut n = 0;
            for col in ["partner1", "partner2"] {
                n += tx
                    .execute(&format!("UPDATE couple SET {col} = NULL WHERE id = ? AND {col} = ?"), [couple, person])?;
            }
            exactly_one(n, "Die Person gehört nicht zu dieser Ehe.")?;
            tx.execute(
                "UPDATE person SET preferred_couple = NULL WHERE id = ? AND preferred_couple = ?",
                [person, couple],
            )?;
            // Bleibt nichts übrig als ein Rest ohne jede Angabe, verschwindet auch die leere Ehe.
            let empty = tx
                .prepare(
                    "SELECT 1 FROM couple c WHERE id = ? AND start_date || start_place || end_date || end_place || \
                     end_status || other_date || other_place || reference_no = '' \
                     AND NOT EXISTS (SELECT 1 FROM child WHERE couple_id = c.id) \
                     AND NOT EXISTS (SELECT 1 FROM note WHERE couple_id = c.id) \
                     AND NOT EXISTS (SELECT 1 FROM media WHERE couple_id = c.id) \
                     AND NOT EXISTS (SELECT 1 FROM source WHERE couple_id = c.id)",
                )?
                .exists([couple])?;
            if empty {
                delete_couple(tx, couple)?;
            }
            Ok(())
        })
    }

    /// Setzt eine vorhandene Person auf den freien Platz einer Ehe.
    pub fn attach_partner(&mut self, user: &str, couple: i64, first: bool, person: i64) -> Result<()> {
        self.edit(user, "Ehepartner angefügt", |tx| {
            let col = if first { "partner1" } else { "partner2" };
            Owner::Person(person).check(tx)?;
            if partners(tx, couple)?.contains(&person) {
                return Err(Error::user("Niemand kann mit sich selbst verheiratet sein."));
            }
            let n =
                tx.execute(&format!("UPDATE couple SET {col} = ? WHERE id = ? AND {col} IS NULL"), [person, couple])?;
            exactly_one(n, "Der Platz ist belegt. Bitte erst über „Ehepartner“ eine neue Ehe anlegen.")?;
            check_acyclic(tx)
        })
    }

    /// Verbindet zwei vorhandene Personen als neues Paar.
    pub fn link_partners(&mut self, user: &str, person: i64, other: i64) -> Result<i64> {
        self.edit(user, "Ehepartner angefügt", |tx| {
            Owner::Person(person).check(tx)?;
            Owner::Person(other).check(tx)?;
            if person == other {
                return Err(Error::user("Niemand kann mit sich selbst verheiratet sein."));
            }
            let known = tx
                .prepare("SELECT 1 FROM couple WHERE (partner1, partner2) IN (VALUES (?1, ?2), (?2, ?1))")?
                .exists([person, other])?;
            if known {
                return Err(Error::user("Die beiden sind schon als Paar eingetragen."));
            }
            let sex = |p| tx.query_row("SELECT sex FROM person WHERE id = ?", [p], |r| r.get::<_, String>(0));
            let swap = sex(person)? == "W" || (sex(person)?.is_empty() && sex(other)? == "M");
            let (a, b) = if swap { (other, person) } else { (person, other) };
            tx.execute("INSERT INTO couple(partner1, partner2, start_status) VALUES (?, ?, 'Verheiratet')", [a, b])?;
            Ok(tx.last_insert_rowid())
        })
    }

    pub fn prefer_couple(&mut self, user: &str, person: i64, couple: i64) -> Result<()> {
        self.edit(user, "Bevorzugter Ehepartner", |tx| {
            if !partners(tx, couple)?.contains(&person) {
                return Err(Error::user("Die Person gehört nicht zu dieser Ehe."));
            }
            tx.execute("UPDATE person SET preferred_couple = ? WHERE id = ?", [couple, person])?;
            Ok(())
        })
    }

    pub fn prefer_parents(&mut self, user: &str, person: i64, couple: i64) -> Result<()> {
        self.edit(user, "Bevorzugte Eltern", |tx| {
            let known =
                tx.prepare("SELECT 1 FROM child WHERE person_id = ? AND couple_id = ?")?.exists([person, couple])?;
            exactly_one(usize::from(known), "Das Kind gehört nicht zu dieser Familie.")?;
            tx.execute("UPDATE child SET preferred = (couple_id = ?) WHERE person_id = ?", [couple, person])?;
            Ok(())
        })
    }

    /// Weitere Eltern: ganz neu (`with` leer) oder mit einem vorhandenen Elternteil.
    pub fn add_more_parents(
        &mut self,
        user: &str,
        child: i64,
        with: Option<i64>,
        with_is_father: bool,
        relations: (&str, &str),
    ) -> Result<i64> {
        self.edit(user, "Eltern angelegt", |tx| {
            let (a, b) = if with_is_father { (with, None) } else { (None, with) };
            tx.execute("INSERT INTO couple(partner1, partner2, start_status) VALUES (?, ?, 'Verheiratet')", [a, b])?;
            let couple = tx.last_insert_rowid();
            attach(tx, couple, child)?;
            tx.execute(
                "UPDATE child SET father_relation = ?, mother_relation = ? WHERE couple_id = ? AND person_id = ?",
                params![relations.0, relations.1, couple, child],
            )?;
            Ok(couple)
        })
    }

    /// Neues Kind an einer bestimmten Stelle (0 = ganz oben).
    pub fn insert_child(&mut self, user: &str, couple: i64, name: &str, sex: &str, at: usize) -> Result<i64> {
        self.edit(user, "Kind eingefügt", |tx| {
            let p = new_person(tx, name, sex)?;
            attach(tx, couple, p)?;
            let mut order = ids(tx, CHILDREN_OF, couple)?;
            order.pop();
            order.insert(at.min(order.len()), p);
            set_order(tx, couple, &order)?;
            Ok(p)
        })
    }

    pub fn move_child_to(&mut self, user: &str, couple: i64, person: i64, at: usize) -> Result<()> {
        self.edit(user, "Kind verschoben", |tx| {
            let mut order = ids(tx, CHILDREN_OF, couple)?;
            let from = order.iter().position(|p| *p == person).ok_or_else(|| Error::user("Kind nicht gefunden"))?;
            order.remove(from);
            order.insert(at.min(order.len()), person);
            set_order(tx, couple, &order)
        })
    }

    /// Nach Geburt, wie im alten Programm: ohne Angabe zuerst, mit unklarer Angabe zuletzt,
    /// Gleichstand (Zwillinge) in der bisherigen Reihenfolge.
    pub fn sort_children(&mut self, user: &str, couple: i64) -> Result<()> {
        self.edit(user, "Kinder sortiert", |tx| {
            let mut order = Vec::new();
            for p in ids(tx, CHILDREN_OF, couple)? {
                let d: String = tx.query_row("SELECT birth_date FROM person WHERE id = ?", [p], |r| r.get(0))?;
                order.push((crate::date::sort_key(&d), p));
            }
            order.sort_by(|a, b| a.0.cmp(&b.0));
            let order: Vec<i64> = order.into_iter().map(|o| o.1).collect();
            set_order(tx, couple, &order)
        })
    }
}

pub(crate) fn set_order(tx: &Transaction, couple: i64, order: &[i64]) -> Result<()> {
    for (n, p) in order.iter().enumerate() {
        tx.execute(
            "UPDATE child SET position = ? WHERE couple_id = ? AND person_id = ?",
            params![n as i64 + 1, couple, p],
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64() {
        for (i, o) in [("", ""), ("Zg==", "f"), ("Zm8=", "fo"), ("Zm9v", "foo"), ("Zm9vYmE=", "fooba")] {
            assert_eq!(decode(i).unwrap(), o.as_bytes());
        }
        assert_eq!(decode("+/8=").unwrap(), [0xfb, 0xff]);
        for i in ["A", "Zg=x", "Z g=", "ä"] {
            assert!(decode(i).is_err(), "{i}");
        }
    }

    #[test]
    fn active_content_is_never_an_image() {
        assert_eq!(mime(b"<svg onload=x>").0, "application/octet-stream");
        assert_eq!(mime(b"<html>").0, "application/octet-stream");
        assert_eq!(mime(b"\x89PNG\r\n\x1a\n").0, "image/png");
        assert_eq!(mime(b"").0, "application/octet-stream");
    }
}
