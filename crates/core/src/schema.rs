//! Tabellen und Auslöser. Die Historie schreibt SQLite selbst:
//! Kein Codeweg, auch kein Plugin, kann eine Änderung daran vorbei speichern.

use crate::error::Result;
use rusqlite::Connection;

pub const APPLICATION_ID: i32 = 0x5354_4241; // "STBA"
pub const VERSION: i32 = 4;
/// Ältester Aufbau, aus dem sich eine Datei umstellen lässt.
pub const OLDEST: i32 = 2;

/// Verfolgte Tabellen mit allen Spalten außer `id`.
pub const TABLES: &[(&str, &[&str])] = &[
    (
        "person",
        &[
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
            "no_calendar",
            "preferred_couple",
        ],
    ),
    (
        "couple",
        &[
            "partner1",
            "partner2",
            "start_date",
            "start_place",
            "start_status",
            "end_date",
            "end_place",
            "end_status",
            "other_date",
            "other_place",
            "reference_no",
        ],
    ),
    (
        "child",
        &[
            "couple_id",
            "person_id",
            "position",
            "preferred",
            "father_relation",
            "mother_relation",
            "hide_father",
            "hide_mother",
        ],
    ),
    ("event", &["person_id", "slot", "date", "text"]),
    ("event_label", &["label"]),
    ("note", &["person_id", "text", "source", "couple_id"]),
    (
        "media",
        &[
            "person_id",
            "title",
            "mime",
            "sha256",
            "couple_id",
            "position",
            "category",
            "date",
            "kind",
            "description",
            "in_print",
            "in_show",
            "for_tree1",
            "for_tree2",
            "for_tree3",
            "for_label",
            "for_sheet",
        ],
    ),
    ("source", &["person_id", "couple_id", "field", "text"]),
    ("ignored", &["person_id", "code"]),
    ("setting", &["key", "value"]),
];

pub fn columns(table: &str) -> Option<&'static [&'static str]> {
    TABLES.iter().find(|t| t.0 == table).map(|t| t.1)
}

// AUTOINCREMENT: Nummern gelöschter Zeilen werden nie neu vergeben. Sonst träfe die
// Historie der alten Zeile auf eine andere, und das Wiederherstellen wäre versperrt.
const BASE: &str = r"
CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;
CREATE TABLE person (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL DEFAULT '', alias TEXT NOT NULL DEFAULT '', title TEXT NOT NULL DEFAULT '',
  sex TEXT NOT NULL DEFAULT '' CHECK (sex IN ('', 'M', 'W')),
  birth_date TEXT NOT NULL DEFAULT '', birth_place TEXT NOT NULL DEFAULT '',
  death_date TEXT NOT NULL DEFAULT '', death_place TEXT NOT NULL DEFAULT '',
  occupation TEXT NOT NULL DEFAULT '', reference_no TEXT NOT NULL DEFAULT '',
  cause_of_death TEXT NOT NULL DEFAULT '', medical TEXT NOT NULL DEFAULT '',
  height_cm TEXT NOT NULL DEFAULT '', weight_g TEXT NOT NULL DEFAULT '',
  street1 TEXT NOT NULL DEFAULT '', street2 TEXT NOT NULL DEFAULT '', city TEXT NOT NULL DEFAULT '',
  region TEXT NOT NULL DEFAULT '', postcode TEXT NOT NULL DEFAULT '', country TEXT NOT NULL DEFAULT '',
  phone TEXT NOT NULL DEFAULT '',
  no_calendar INTEGER NOT NULL DEFAULT 0 CHECK (no_calendar IN (0, 1)),
  preferred_couple INTEGER REFERENCES couple(id)
) STRICT;
CREATE INDEX person_preferred ON person(preferred_couple);
CREATE TABLE couple (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  partner1 INTEGER REFERENCES person(id), partner2 INTEGER REFERENCES person(id),
  start_date TEXT NOT NULL DEFAULT '', start_place TEXT NOT NULL DEFAULT '',
  start_status TEXT NOT NULL DEFAULT '',
  end_date TEXT NOT NULL DEFAULT '', end_place TEXT NOT NULL DEFAULT '',
  end_status TEXT NOT NULL DEFAULT '', other_date TEXT NOT NULL DEFAULT '',
  other_place TEXT NOT NULL DEFAULT '', reference_no TEXT NOT NULL DEFAULT '',
  CHECK (partner1 IS NOT partner2 OR partner1 IS NULL)
) STRICT;
CREATE INDEX couple_p1 ON couple(partner1);
CREATE INDEX couple_p2 ON couple(partner2);
CREATE TABLE child (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  couple_id INTEGER NOT NULL REFERENCES couple(id), person_id INTEGER NOT NULL REFERENCES person(id),
  position INTEGER NOT NULL, preferred INTEGER NOT NULL DEFAULT 1 CHECK (preferred IN (0, 1)),
  father_relation TEXT NOT NULL DEFAULT '', mother_relation TEXT NOT NULL DEFAULT '',
  hide_father INTEGER NOT NULL DEFAULT 0 CHECK (hide_father IN (0, 1)),
  hide_mother INTEGER NOT NULL DEFAULT 0 CHECK (hide_mother IN (0, 1)),
  UNIQUE (couple_id, person_id)
) STRICT;
CREATE INDEX child_person ON child(person_id);
CREATE TABLE event (
  id INTEGER PRIMARY KEY AUTOINCREMENT, person_id INTEGER NOT NULL REFERENCES person(id),
  slot INTEGER NOT NULL CHECK (slot BETWEEN 1 AND 13),
  date TEXT NOT NULL DEFAULT '', text TEXT NOT NULL DEFAULT '', UNIQUE (person_id, slot)
) STRICT;
CREATE TABLE event_label (id INTEGER PRIMARY KEY CHECK (id BETWEEN 1 AND 13), label TEXT NOT NULL) STRICT;
CREATE TABLE note (
  id INTEGER PRIMARY KEY AUTOINCREMENT, person_id INTEGER REFERENCES person(id),
  text TEXT NOT NULL DEFAULT '', source TEXT NOT NULL DEFAULT '',
  couple_id INTEGER REFERENCES couple(id), CHECK (person_id IS NULL OR couple_id IS NULL)
) STRICT;
CREATE INDEX note_person ON note(person_id);
CREATE INDEX note_couple ON note(couple_id);
CREATE TABLE blob (sha256 TEXT PRIMARY KEY, data BLOB NOT NULL) STRICT;
CREATE TABLE media (
  id INTEGER PRIMARY KEY AUTOINCREMENT, person_id INTEGER REFERENCES person(id),
  title TEXT NOT NULL DEFAULT '', mime TEXT NOT NULL, sha256 TEXT NOT NULL REFERENCES blob(sha256),
  couple_id INTEGER REFERENCES couple(id), position INTEGER NOT NULL DEFAULT 0,
  category TEXT NOT NULL DEFAULT '', date TEXT NOT NULL DEFAULT '',
  kind TEXT NOT NULL DEFAULT '', description TEXT NOT NULL DEFAULT '',
  in_print INTEGER NOT NULL DEFAULT 1 CHECK (in_print IN (0, 1)),
  in_show INTEGER NOT NULL DEFAULT 1 CHECK (in_show IN (0, 1)),
  for_tree1 INTEGER NOT NULL DEFAULT 0 CHECK (for_tree1 IN (0, 1)),
  for_tree2 INTEGER NOT NULL DEFAULT 0 CHECK (for_tree2 IN (0, 1)),
  for_tree3 INTEGER NOT NULL DEFAULT 0 CHECK (for_tree3 IN (0, 1)),
  for_label INTEGER NOT NULL DEFAULT 0 CHECK (for_label IN (0, 1)),
  for_sheet INTEGER NOT NULL DEFAULT 0 CHECK (for_sheet IN (0, 1)),
  CHECK (person_id IS NULL OR couple_id IS NULL)
) STRICT;
CREATE INDEX media_person ON media(person_id);
CREATE INDEX media_couple ON media(couple_id);
-- Woher eine Angabe stammt. `field` nennt das Feld, etwa birth, start oder event3.
CREATE TABLE source (
  id INTEGER PRIMARY KEY AUTOINCREMENT, person_id INTEGER REFERENCES person(id),
  couple_id INTEGER REFERENCES couple(id), field TEXT NOT NULL, text TEXT NOT NULL,
  CHECK ((person_id IS NULL) <> (couple_id IS NULL))
) STRICT;
CREATE UNIQUE INDEX source_person ON source(person_id, field) WHERE person_id IS NOT NULL;
CREATE UNIQUE INDEX source_couple ON source(couple_id, field) WHERE couple_id IS NOT NULL;
-- Hinweise der Fehlersuche, die der Anwender geprüft und verworfen hat.
CREATE TABLE ignored (
  id INTEGER PRIMARY KEY AUTOINCREMENT, person_id INTEGER NOT NULL REFERENCES person(id),
  code TEXT NOT NULL, UNIQUE (person_id, code)
) STRICT;
-- Voreinstellungen, die zur Familiendatei gehören, etwa Feldnamen.
CREATE TABLE setting (id INTEGER PRIMARY KEY AUTOINCREMENT, key TEXT NOT NULL UNIQUE, value TEXT NOT NULL) STRICT;
CREATE TABLE legacy_source (
  id INTEGER PRIMARY KEY, name TEXT NOT NULL, imported_at TEXT NOT NULL,
  sha256 TEXT NOT NULL REFERENCES blob(sha256), findings TEXT NOT NULL
) STRICT;

CREATE TABLE change_set (
  id INTEGER PRIMARY KEY, at TEXT NOT NULL, user TEXT NOT NULL CHECK (user <> ''),
  action TEXT NOT NULL, reverts INTEGER REFERENCES change_set(id)
) STRICT;
CREATE TABLE change (
  id INTEGER PRIMARY KEY, set_id INTEGER NOT NULL REFERENCES change_set(id),
  op TEXT NOT NULL CHECK (op IN ('I', 'U', 'D')), tbl TEXT NOT NULL, row_id INTEGER NOT NULL,
  field TEXT NOT NULL, old TEXT, new TEXT
) STRICT;
CREATE INDEX change_row ON change(tbl, row_id);
CREATE INDEX change_by_set ON change(set_id);
-- Höchstens eine Zeile: der Vorgang, der gerade schreibt.
CREATE TABLE open_set (one INTEGER PRIMARY KEY CHECK (one = 1), set_id INTEGER NOT NULL) STRICT;
";

pub fn create(c: &Connection) -> Result<()> {
    create_tables(c)?;
    create_triggers(c)
}

pub(crate) fn create_tables(c: &Connection) -> Result<()> {
    Ok(c.execute_batch(BASE)?)
}

/// Ab hier schreibt niemand mehr an der Historie vorbei.
pub(crate) fn create_triggers(c: &Connection) -> Result<()> {
    let mut sql = String::new();
    for t in ["change", "change_set", "blob", "legacy_source"] {
        for op in ["UPDATE", "DELETE"] {
            sql += &format!(
                "CREATE TRIGGER {t}_no_{op} BEFORE {op} ON {t} BEGIN \
                 SELECT RAISE(ABORT, 'Historie und Originale sind unveränderlich'); END;\n"
            );
        }
    }
    const SET: &str = "(SELECT set_id FROM open_set)";
    // REPLACE löscht, ohne Lösch-Auslöser zu starten; darum auch beim Einfügen prüfen.
    for (t, bad) in [
        ("change", format!("NEW.set_id IS NOT {SET} OR EXISTS (SELECT 1 FROM change WHERE id = NEW.id)")),
        ("change_set", "EXISTS (SELECT 1 FROM change_set WHERE id = NEW.id)".into()),
        ("legacy_source", format!("{SET} IS NULL OR EXISTS (SELECT 1 FROM legacy_source WHERE id = NEW.id)")),
        (
            "blob",
            format!(
                "{SET} IS NULL OR EXISTS (SELECT 1 FROM blob WHERE (rowid = NEW.rowid OR sha256 = NEW.sha256) \
                 AND (sha256 IS NOT NEW.sha256 OR data IS NOT NEW.data))"
            ),
        ),
        // Nur der eben angelegte, noch leere Vorgang darf schreiben.
        (
            "open_set",
            "NEW.set_id IS NOT (SELECT max(id) FROM change_set) \
             OR EXISTS (SELECT 1 FROM change WHERE set_id = NEW.set_id)"
                .into(),
        ),
    ] {
        sql += &format!(
            "CREATE TRIGGER {t}_new BEFORE INSERT ON {t} WHEN {bad} BEGIN \
             SELECT RAISE(ABORT, 'Historie und Originale sind unveränderlich'); END;\n"
        );
    }
    sql += "CREATE TRIGGER open_set_no_UPDATE BEFORE UPDATE ON open_set BEGIN \
            SELECT RAISE(ABORT, 'Historie und Originale sind unveränderlich'); END;\n";
    for (t, cols) in TABLES {
        let json = |r: &str| {
            let f: Vec<_> = cols.iter().map(|c| format!("'{c}', {r}.{c}")).collect();
            format!("json_object({})", f.join(", "))
        };
        for op in ["INSERT", "UPDATE", "DELETE"] {
            sql += &format!(
                "CREATE TRIGGER {t}_guard_{op} BEFORE {op} ON {t} WHEN {SET} IS NULL BEGIN \
                 SELECT RAISE(ABORT, 'Änderung ohne Historie ist nicht erlaubt'); END;\n"
            );
        }
        sql += &format!(
            "CREATE TRIGGER {t}_id BEFORE UPDATE OF id ON {t} BEGIN \
             SELECT RAISE(ABORT, 'Nummern sind unveränderlich'); END;\n\
             CREATE TRIGGER {t}_log_i AFTER INSERT ON {t} BEGIN \
             INSERT INTO change(set_id, op, tbl, row_id, field, new) VALUES ({SET}, 'I', '{t}', NEW.id, '', {}); END;\n\
             CREATE TRIGGER {t}_log_d AFTER DELETE ON {t} BEGIN \
             INSERT INTO change(set_id, op, tbl, row_id, field, old) VALUES ({SET}, 'D', '{t}', OLD.id, '', {}); END;\n",
            json("NEW"), json("OLD")
        );
        for col in *cols {
            sql += &format!(
                "CREATE TRIGGER {t}_log_u_{col} AFTER UPDATE OF {col} ON {t} WHEN OLD.{col} IS NOT NEW.{col} BEGIN \
                 INSERT INTO change(set_id, op, tbl, row_id, field, old, new) \
                 VALUES ({SET}, 'U', '{t}', NEW.id, '{col}', OLD.{col}, NEW.{col}); END;\n"
            );
        }
    }
    sql += &format!("PRAGMA application_id = {APPLICATION_ID}; PRAGMA user_version = {VERSION};");
    c.execute_batch(&sql)?;
    Ok(())
}

/// Hat die Datei genau den erwarteten Aufbau? Fehlt ein Auslöser, ginge Historie verloren.
pub fn matches(c: &Connection) -> Result<bool> {
    let read = |c: &Connection| -> rusqlite::Result<Vec<(String, String)>> {
        c.prepare("SELECT name, coalesce(sql, '') FROM sqlite_schema WHERE name NOT LIKE 'sqlite_%' ORDER BY name")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect()
    };
    let want = Connection::open_in_memory()?;
    create(&want)?;
    Ok(read(c)? == read(&want)?)
}
