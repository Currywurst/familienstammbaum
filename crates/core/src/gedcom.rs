//! GEDCOM 5.5.1 lesen und schreiben, das Austauschformat der Ahnenforschung.
//!
//! Grundsatz beim Lesen: Was keinen Platz in der Familiendatei hat, landet lesbar in einer Notiz.
//! Eigene Kennzeichen beginnen mit `_`; andere Programme überspringen sie.

use crate::date;
use crate::edit::{insert_media, put_source, Owner};
use crate::error::{Error, Result};
use crate::model::{attach, split_name};
use crate::store::Store;
use rusqlite::{params, Transaction};
use serde::Serialize;
use serde_json::Value;
use stammbaum_legacy::{CP1252, END_STATUS, START_STATUS};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::path::{Component, Path};

const MONTHS: [&str; 12] = ["JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC"];
/// Ereignisse mit eigenem Kennzeichen und ihr deutscher Feldname.
const EVENTS: [(&str, &str); 26] = [
    ("CHR", "Taufe"),
    ("BAPM", "Taufe"),
    ("CONF", "Konfirmation"),
    ("FCOM", "Erstkommunion"),
    ("BURI", "Beerdigung"),
    ("CREM", "Einäscherung"),
    ("EDUC", "Schulbildung"),
    ("GRAD", "Schulabschluss"),
    ("EMIG", "Auswanderung"),
    ("IMMI", "Einwanderung"),
    ("NATU", "Einbürgerung"),
    ("RELI", "Religion"),
    ("RESI", "Wohnort"),
    ("CENS", "Volkszählung"),
    ("PROB", "Testament"),
    ("WILL", "Testament"),
    ("ADOP", "Adoption"),
    ("RETI", "Ruhestand"),
    ("ORDN", "Weihe"),
    ("DSCR", "Beschreibung"),
    ("NATI", "Nationalität"),
    ("PROP", "Besitz"),
    ("BLES", "Segnung"),
    ("CHRA", "Erwachsenentaufe"),
    ("BARM", "Bar-Mizwa"),
    ("BASM", "Bat-Mizwa"),
];
/// Zusätzliche Felder einer Person unter eigenem Kennzeichen.
const OWN: [(&str, &str); 3] = [("_HEIG", "height_cm"), ("_WEIG", "weight_g"), ("_MDCL", "medical")];
const ADDRESS: [(&str, &str); 6] = [
    ("ADR1", "street1"),
    ("ADR2", "street2"),
    ("CITY", "city"),
    ("STAE", "region"),
    ("POST", "postcode"),
    ("CTRY", "country"),
];
const MEDIA: [(&str, &str); 4] =
    [("_KATEGORIE", "category"), ("_DATUM", "date"), ("_ART", "kind"), ("_BESCHREIBUNG", "description")];

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or_default()
}
fn list<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v[k].as_array().map_or(&[], Vec::as_slice)
}

// ---- Schreiben ----

#[derive(Debug, Serialize)]
pub struct Exported {
    pub persons: usize,
    pub families: usize,
    pub media: usize,
    /// Zeichen, die der gewählte Zeichensatz nicht kennt.
    pub replaced: usize,
}

struct Writer(String);
impl Writer {
    /// Schreibt eine Zeile. Lange Texte und Absätze laufen als CONC und CONT weiter.
    fn line(&mut self, level: u8, tag: &str, value: &str) {
        for (i, part) in value.split('\n').enumerate() {
            let mut rest = part.trim_end_matches('\r');
            let mut first = true;
            loop {
                let (l, t) = match (i, first) {
                    (0, true) => (level, tag),
                    (_, true) => (level + 1, "CONT"),
                    _ => (level + 1, "CONC"),
                };
                let mut end = rest.len().min(200);
                // Nie mitten im Zeichen trennen und nie an einem Leerzeichen, viele Programme schneiden es ab.
                while end > 1
                    && end < rest.len()
                    && (!rest.is_char_boundary(end) || rest[..end].ends_with(' ') || rest[end..].starts_with(' '))
                {
                    end -= 1;
                }
                if end <= 1 && rest.len() > 200 {
                    end = (200..=rest.len()).find(|e| rest.is_char_boundary(*e)).unwrap_or(rest.len());
                }
                // Ein @ im Text wird verdoppelt, sonst gälte es als Verweis.
                let text = rest[..end].replace('@', "@@");
                let _ = if text.is_empty() { writeln!(self.0, "{l} {t}") } else { writeln!(self.0, "{l} {t} {text}") };
                rest = &rest[end..];
                first = false;
                if rest.is_empty() {
                    break;
                }
            }
        }
    }
    fn some(&mut self, level: u8, tag: &str, value: &str) {
        if !value.is_empty() {
            self.line(level, tag, value);
        }
    }
    /// Verweis auf einen anderen Satz.
    fn link(&mut self, level: u8, tag: &str, letter: char, id: i64) {
        let _ = writeln!(self.0, "{level} {tag} @{letter}{id}@");
    }
    fn event(&mut self, tag: &str, kind: &str, day: &str, place: &str, source: &str) {
        if [day, place, source].iter().all(|x| x.is_empty()) {
            return;
        }
        self.line(1, tag, "");
        self.some(2, "TYPE", kind);
        self.some(2, "DATE", &date_out(day));
        self.some(2, "PLAC", place);
        self.some(2, "SOUR", source);
    }
}

fn date_out(iso: &str) -> String {
    if iso.is_empty() {
        return String::new();
    }
    let iso = &date::modern(iso)[..];
    if let Some((a, b)) = iso.split_once('/') {
        return format!("BET {a} AND {b}");
    }
    if let Some(raw) = iso.strip_prefix('?') {
        return if raw.is_empty() { "(unbekannt)".into() } else { format!("(unklar {raw})") };
    }
    let (word, rest) = match &iso[..1] {
        "<" => ("BEF ", &iso[1..]),
        ">" => ("AFT ", &iso[1..]),
        "~" => ("ABT ", &iso[1..]),
        _ => ("", iso),
    };
    let mut p = rest.split('-').map(|x| x.parse::<usize>().unwrap_or(0));
    let (y, m, d) = (p.next().unwrap_or(0), p.next().unwrap_or(0), p.next().unwrap_or(0));
    let month = MONTHS.get(m.wrapping_sub(1)).copied().unwrap_or("");
    match (y, m, d) {
        (0, ..) => format!("({d} {month})"),
        (_, 0, _) => format!("{word}{y}"),
        (.., 0) => format!("{word}{month} {y}"),
        _ => format!("{word}{d} {month} {y}"),
    }
}

/// Text und Bilddateien (Name, Inhalt), wahlweise nur für ausgewählte Personen.
fn render(store: &Store, only: Option<&BTreeSet<i64>>, ansi: bool, folder: &str) -> Result<(String, Files, Exported)> {
    let t = store.tables()?;
    let wanted = |v: &Value| v.as_i64().filter(|p| only.is_none_or(|o| o.contains(p)));
    let mut w = Writer(String::new());
    let mut files = Files::new();
    w.line(0, "HEAD", "");
    w.line(1, "SOUR", "FAMILIENSTAMMBAUM");
    w.line(2, "NAME", "Familienstammbaum");
    w.line(1, "DATE", &date_out(&crate::store::now()[..10]));
    w.link(1, "SUBM", 'U', 1);
    w.line(1, "GEDC", "");
    w.line(2, "VERS", "5.5.1");
    w.line(2, "FORM", "LINEAGE-LINKED");
    w.line(1, "CHAR", if ansi { "ANSI" } else { "UTF-8" });
    let labels = store.event_labels()?;
    for (i, l) in labels.iter().enumerate() {
        w.line(1, "_FAKT", &format!("{} {l}", i + 1));
    }
    w.0 += "0 @U1@ SUBM\n1 NAME Familienstammbaum\n";

    let mut by_person: HashMap<(&str, i64), Vec<&Value>> = HashMap::new();
    let mut by_couple: HashMap<(&str, i64), Vec<&Value>> = HashMap::new();
    for k in ["event", "note", "media", "source"] {
        for r in list(&t, k) {
            if let Some(p) = r["person_id"].as_i64() {
                by_person.entry((k, p)).or_default().push(r);
            } else if let Some(c) = r["couple_id"].as_i64() {
                by_couple.entry((k, c)).or_default().push(r);
            }
        }
    }
    let mut members: BTreeMap<i64, usize> = BTreeMap::new();
    for c in list(&t, "child") {
        *members.entry(c["couple_id"].as_i64().unwrap_or(0)).or_default() +=
            usize::from(wanted(&c["person_id"]).is_some());
    }
    let couples: Vec<&Value> = list(&t, "couple")
        .iter()
        .filter(|c| {
            let n = [&c["partner1"], &c["partner2"]].into_iter().filter(|p| wanted(p).is_some()).count();
            only.is_none() || n + members.get(&c["id"].as_i64().unwrap_or(0)).copied().unwrap_or(0) > 1
        })
        .collect();
    let shown: BTreeSet<i64> = couples.iter().filter_map(|c| c["id"].as_i64()).collect();
    let mut attach = |w: &mut Writer, m: &HashMap<(&str, i64), Vec<&Value>>, id: i64| {
        for n in m.get(&("note", id)).into_iter().flatten() {
            w.line(1, "NOTE", s(n, "text"));
        }
        for f in m.get(&("media", id)).into_iter().flatten() {
            let ext = match s(f, "mime") {
                "image/png" => "png",
                "image/jpeg" => "jpg",
                "image/gif" => "gif",
                "image/bmp" => "bmp",
                "image/webp" => "webp",
                "image/tiff" => "tif",
                "image/heic" => "heic",
                "audio/wav" => "wav",
                "audio/mpeg" => "mp3",
                "audio/mp4" => "m4a",
                "video/mp4" => "mp4",
                "application/pdf" => "pdf",
                _ => "bin",
            };
            let name = format!("bild{}.{ext}", f["id"]);
            w.line(1, "OBJE", "");
            w.line(2, "FILE", &format!("{folder}/{name}"));
            w.line(3, "FORM", ext);
            w.some(2, "TITL", s(f, "title"));
            for (tag, col) in MEDIA {
                w.some(2, tag, s(f, col));
            }
            files.push((name, f["id"].as_i64().unwrap_or(0)));
        }
    };
    let source = |m: &HashMap<(&str, i64), Vec<&Value>>, id: i64, field: &str| -> String {
        m.get(&("source", id))
            .into_iter()
            .flatten()
            .find(|r| s(r, "field") == field)
            .map_or("", |r| s(r, "text"))
            .into()
    };

    let persons: Vec<&Value> = list(&t, "person").iter().filter(|p| wanted(&p["id"]).is_some()).collect();
    for p in &persons {
        let id = p["id"].as_i64().unwrap_or(0);
        let src = |f: &str| source(&by_person, id, f);
        w.0 += &format!("0 @I{id}@ INDI\n");
        let (given, family, suffix) = (s(p, "given"), s(p, "family"), s(p, "suffix"));
        let safe = |t: &str| t.replace('/', "-");
        w.line(1, "NAME", format!("{} /{}/ {}", safe(given), safe(family), safe(suffix)).trim());
        // Schreibweisen, die das Format nicht kennt, stehen zusätzlich im Wortlaut.
        if s(p, "name").contains('/') || join_name(given, family, suffix) != s(p, "name") {
            w.line(2, "_NAME", s(p, "name"));
        }
        w.some(2, "NICK", s(p, "alias"));
        w.some(2, "SOUR", &src("name"));
        w.some(
            1,
            "SEX",
            match s(p, "sex") {
                "M" => "M",
                "W" => "F",
                _ => "",
            },
        );
        w.event("BIRT", "", s(p, "birth_date"), s(p, "birth_place"), &src("birth"));
        w.event("DEAT", "", s(p, "death_date"), s(p, "death_place"), &src("death"));
        if !s(p, "cause_of_death").is_empty() {
            if [s(p, "death_date"), s(p, "death_place"), &src("death")].iter().all(|x| x.is_empty()) {
                w.line(1, "DEAT", "Y");
            }
            w.line(2, "CAUS", s(p, "cause_of_death"));
            w.some(3, "SOUR", &src("cause"));
        }
        if !s(p, "occupation").is_empty() {
            w.line(1, "OCCU", s(p, "occupation"));
            w.some(2, "SOUR", &src("occupation"));
        }
        for e in by_person.get(&("event", id)).into_iter().flatten() {
            let slot = e["slot"].as_i64().unwrap_or(0);
            let label = labels.get(slot as usize - 1).cloned().unwrap_or_else(|| format!("Fakt {slot}"));
            let tag = EVENTS.iter().find(|k| k.1 == label).map_or("EVEN", |k| k.0);
            w.event(tag, &label, s(e, "date"), s(e, "text"), &src(&format!("event{slot}")));
        }
        if ADDRESS.iter().any(|a| !s(p, a.1).is_empty()) {
            w.line(1, "ADDR", "");
            for (tag, col) in ADDRESS {
                w.some(2, tag, s(p, col));
            }
            w.some(2, "SOUR", &src("address"));
        }
        w.some(1, "PHON", s(p, "phone"));
        w.some(1, "TITL", s(p, "title"));
        w.some(1, "REFN", s(p, "reference_no"));
        for (tag, col) in OWN {
            w.some(1, tag, s(p, col));
        }
        // Bevorzugte Eltern zuerst, so versteht es das Format.
        let mut up: Vec<&Value> = list(&t, "child").iter().filter(|c| c["person_id"] == id).collect();
        up.sort_by_key(|c| c["preferred"] != 1);
        for c in up.iter().filter_map(|c| c["couple_id"].as_i64()).filter(|c| shown.contains(c)) {
            w.link(1, "FAMC", 'F', c);
        }
        let mut own: Vec<i64> = couples
            .iter()
            .filter(|c| c["partner1"] == id || c["partner2"] == id)
            .filter_map(|c| c["id"].as_i64())
            .collect();
        own.sort_by_key(|c| p["preferred_couple"] != *c);
        for c in own {
            w.link(1, "FAMS", 'F', c);
        }
        attach(&mut w, &by_person, id);
    }
    for c in &couples {
        let id = c["id"].as_i64().unwrap_or(0);
        w.0 += &format!("0 @F{id}@ FAM\n");
        for (tag, col) in [("HUSB", "partner1"), ("WIFE", "partner2")] {
            if let Some(p) = wanted(&c[col]) {
                w.link(1, tag, 'I', p);
            }
        }
        let mut kids: Vec<&Value> = list(&t, "child").iter().filter(|k| k["couple_id"] == id).collect();
        kids.sort_by_key(|k| (k["position"].as_i64(), k["id"].as_i64()));
        for k in kids {
            if let Some(p) = wanted(&k["person_id"]) {
                w.link(1, "CHIL", 'I', p);
                w.some(2, "_FREL", s(k, "father_relation"));
                w.some(2, "_MREL", s(k, "mother_relation"));
            }
        }
        w.event("MARR", "", s(c, "start_date"), s(c, "start_place"), &source(&by_couple, id, "start"));
        w.some(1, "_STAT", s(c, "start_status"));
        let end = [s(c, "end_date"), s(c, "end_place"), &source(&by_couple, id, "end")].concat();
        let tag = match s(c, "end_status") {
            "Scheidung" => "DIV",
            "Annullierung" => "ANUL",
            _ => "EVEN",
        };
        if tag != "EVEN" && end.is_empty() {
            w.line(1, tag, "Y");
        } else if !end.is_empty() || !s(c, "end_status").is_empty() {
            if end.is_empty() {
                w.line(1, "EVEN", "");
                w.line(2, "TYPE", "Ende");
            } else {
                let kind = if tag == "EVEN" { "Ende" } else { "" };
                w.event(tag, kind, s(c, "end_date"), s(c, "end_place"), &source(&by_couple, id, "end"));
            }
            w.some(2, "_STAT", s(c, "end_status"));
        }
        let other = &source(&by_couple, id, "other");
        w.event("EVEN", "Fakt zur Heirat", s(c, "other_date"), s(c, "other_place"), other);
        w.some(1, "REFN", s(c, "reference_no"));
        attach(&mut w, &by_couple, id);
    }
    w.line(0, "TRLR", "");
    let report = Exported { persons: persons.len(), families: couples.len(), media: files.len(), replaced: 0 };
    Ok((w.0, files, report))
}
type Files = Vec<(String, i64)>;

fn to_ansi(text: &str) -> (Vec<u8>, usize) {
    let mut lost = 0;
    let bytes = text
        .chars()
        .map(|c| match c {
            '\0'..='\x7f' | '\u{a0}'..='\u{ff}' => c as u8,
            _ => CP1252.iter().position(|h| *h == c).map_or_else(
                || {
                    lost += 1;
                    b'?'
                },
                |i| 0x80 + i as u8,
            ),
        })
        .collect();
    (bytes, lost)
}

/// Schreibt eine GEDCOM-Datei; Bilder kommen in einen Ordner daneben.
pub fn export(store: &Store, target: &Path, only: Option<&BTreeSet<i64>>, ansi: bool) -> Result<Exported> {
    if crate::store::is_family_file(target).unwrap_or(false) {
        return Err(Error::user("Das ist eine Familiendatei. Bitte einen anderen Namen wählen."));
    }
    let folder = format!("{}-Bilder", target.file_stem().unwrap_or_default().to_string_lossy());
    let (text, files, mut report) = render(store, only, ansi, &folder)?;
    let text = text.replace('\n', "\r\n");
    let bytes = if ansi {
        let (b, lost) = to_ansi(&text);
        report.replaced = lost;
        b
    } else {
        [b"\xef\xbb\xbf", text.as_bytes()].concat()
    };
    if !files.is_empty() {
        let dir = target.with_file_name(&folder);
        std::fs::create_dir_all(&dir)?;
        for (name, id) in files {
            std::fs::write(dir.join(name), store.media(id)?.1)?;
        }
    }
    let part = target.with_extension("ged-teil");
    std::fs::write(&part, bytes)?;
    std::fs::rename(&part, target)?;
    Ok(report)
}

// ---- Lesen ----

#[derive(Debug, Default)]
struct Node {
    tag: String,
    xref: String,
    value: String,
    kids: Vec<Node>,
}
impl Node {
    fn kid(&self, tag: &str) -> Option<&Node> {
        self.kids.iter().find(|k| k.tag == tag)
    }
    fn get(&self, tag: &str) -> &str {
        self.kid(tag).map_or("", |k| k.value.as_str())
    }
    /// Verweisziel ohne die @, wenn der Wert ein Verweis ist.
    fn link(&self) -> Option<&str> {
        self.value.strip_prefix('@')?.strip_suffix('@').filter(|x| !x.is_empty() && !x.contains('@'))
    }
    fn plain(&self, out: &mut String, indent: usize) {
        let _ = writeln!(out, "{}{} {}", "  ".repeat(indent), self.tag, self.value.replace('\n', " "));
        self.kids.iter().for_each(|k| k.plain(out, indent + 1));
    }
}

#[derive(Debug, Serialize)]
pub struct Imported {
    pub persons: usize,
    pub couples: usize,
    pub media: usize,
    pub findings: Vec<String>,
}

fn decode(bytes: &[u8]) -> String {
    if let Some(b) = bytes.strip_prefix(b"\xef\xbb\xbf") {
        return String::from_utf8_lossy(b).into_owned();
    }
    let wide = |f: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|c| f(*c)).collect();
        String::from_utf16_lossy(&units).trim_start_matches('\u{feff}').to_string()
    };
    if bytes.starts_with(b"\xff\xfe") || bytes.starts_with(b"0\0") {
        return wide(u16::from_le_bytes);
    }
    if bytes.starts_with(b"\xfe\xff") || bytes.starts_with(b"\x000") {
        return wide(u16::from_be_bytes);
    }
    if let Ok(t) = std::str::from_utf8(bytes) {
        return t.to_string();
    }
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(2000)]).to_uppercase();
    let charset = head.lines().find_map(|l| l.trim().strip_prefix("1 CHAR ").map(str::to_string)).unwrap_or_default();
    if charset.starts_with("ANSEL") {
        return ansel(bytes);
    }
    if charset.starts_with("IBM") {
        return bytes.iter().map(|b| dos(*b)).collect();
    }
    bytes
        .iter()
        .map(|b| if (0x80..0xa0).contains(b) { CP1252[usize::from(b - 0x80)] } else { char::from(*b) })
        .collect()
}

/// Der Bibliothekszeichensatz: Akzente stehen vor dem Buchstaben.
fn ansel(bytes: &[u8]) -> String {
    let mut out = String::new();
    let mut marks: Vec<char> = Vec::new();
    for b in bytes {
        let c = match b {
            0..=0x7f => char::from(*b),
            0xe0..=0xfe => {
                marks.push(match b {
                    0xe1 => '\u{300}',
                    0xe2 => '\u{301}',
                    0xe3 => '\u{302}',
                    0xe4 => '\u{303}',
                    0xe5 => '\u{304}',
                    0xe6 => '\u{306}',
                    0xe7 => '\u{307}',
                    0xe8 | 0xfe => '\u{308}',
                    0xe9 => '\u{30c}',
                    0xea => '\u{30a}',
                    0xee => '\u{30b}',
                    0xf0 => '\u{327}',
                    0xf1 => '\u{328}',
                    _ => continue,
                });
                continue;
            }
            0xa1 => 'Ł',
            0xa2 => 'Ø',
            0xa3 => 'Đ',
            0xa4 => 'Þ',
            0xa5 => 'Æ',
            0xa6 => 'Œ',
            0xb1 => 'ł',
            0xb2 => 'ø',
            0xb3 => 'đ',
            0xb4 => 'þ',
            0xb5 => 'æ',
            0xb6 => 'œ',
            0xb8 => 'ı',
            0xc0 => '°',
            0xc7 | 0xcf => 'ß',
            _ => '\u{fffd}',
        };
        match marks.pop().and_then(|m| compose(c, m)) {
            Some(k) => out.push(k),
            None => out.push(c),
        }
        marks.clear();
    }
    out
}
fn compose(c: char, mark: char) -> Option<char> {
    const SETS: [(char, &str, &str); 11] = [
        ('\u{308}', "aouAOUeiyEI", "äöüÄÖÜëïÿËÏ"),
        ('\u{301}', "aeiouyAEIOUYcnszCNSZ", "áéíóúýÁÉÍÓÚÝćńśźĆŃŚŹ"),
        ('\u{300}', "aeiouAEIOU", "àèìòùÀÈÌÒÙ"),
        ('\u{302}', "aeiouAEIOU", "âêîôûÂÊÎÔÛ"),
        ('\u{303}', "anoANO", "ãñõÃÑÕ"),
        ('\u{30c}', "cdenrstzCDENRSTZ", "čďěňřšťžČĎĚŇŘŠŤŽ"),
        ('\u{30a}', "auAU", "åůÅŮ"),
        ('\u{327}', "csCS", "çşÇŞ"),
        ('\u{328}', "aeAE", "ąęĄĘ"),
        ('\u{30b}', "ouOU", "őűŐŰ"),
        ('\u{307}', "zZ", "żŻ"),
    ];
    let (_, from, to) = SETS.iter().find(|x| x.0 == mark)?;
    to.chars().nth(from.chars().position(|f| f == c)?)
}
/// Deutsche und französische Zeichen des DOS-Zeichensatzes.
fn dos(b: u8) -> char {
    const FROM: &str = "ÇüéâäàåçêëèïîìÄÅÉæÆôöòûùÿÖÜ";
    match b {
        0..=0x7f => char::from(b),
        0x80..=0x9a => FROM.chars().nth(usize::from(b - 0x80)).unwrap_or('\u{fffd}'),
        0xa0 => 'á',
        0xa1 => 'í',
        0xa2 => 'ó',
        0xa3 => 'ú',
        0xa4 => 'ñ',
        0xa5 => 'Ñ',
        0xe1 => 'ß',
        _ => '\u{fffd}',
    }
}

fn parse(text: &str, findings: &mut Vec<String>) -> Result<Vec<Node>> {
    let mut stack: Vec<Node> = Vec::new();
    let mut roots = Vec::new();
    let fold = |stack: &mut Vec<Node>, roots: &mut Vec<Node>, to: usize| {
        while stack.len() > to {
            let Some(n) = stack.pop() else { break };
            match stack.last_mut() {
                Some(p) => p.kids.push(n),
                None => roots.push(n),
            }
        }
    };
    for (no, raw) in text.lines().enumerate() {
        let line = raw.trim_start();
        if line.trim().is_empty() {
            continue;
        }
        let (level, rest) = line.split_once(' ').unwrap_or((line, ""));
        let level: Option<usize> = level.parse().ok().filter(|l| *l <= stack.len() && *l < 50);
        let Some(level) = level else {
            if stack.is_empty() {
                return Err(Error::user("Das ist keine GEDCOM-Datei."));
            }
            // Manche Programme brechen Notizen falsch um: Der Text gehört zur Zeile davor.
            findings.push(format!("Zeile {}: ohne gültige Ebene, an die vorige Angabe gehängt", no + 1));
            if let Some(n) = stack.last_mut() {
                n.value += "\n";
                n.value += raw.trim();
            }
            continue;
        };
        if roots.is_empty() && stack.is_empty() && !rest.trim().eq_ignore_ascii_case("HEAD") {
            return Err(Error::user("Das ist keine GEDCOM-Datei."));
        }
        fold(&mut stack, &mut roots, level);
        let (xref, rest) = match rest.strip_prefix('@').and_then(|r| r.split_once('@')) {
            Some((x, r)) => (x.to_string(), r.trim_start()),
            None => (String::new(), rest),
        };
        let (tag, value) = rest.split_once(' ').unwrap_or((rest, ""));
        let mut n = Node { tag: tag.trim().to_uppercase(), xref, ..Node::default() };
        n.value = if value.starts_with('@') && !value.starts_with("@@") {
            value.trim_end().into()
        } else {
            value.replace("@@", "@")
        };
        match (n.tag.as_str(), stack.last_mut()) {
            ("CONC", Some(p)) => p.value += &n.value,
            ("CONT", Some(p)) => {
                p.value.push('\n');
                p.value += &n.value;
            }
            _ => stack.push(n),
        }
    }
    fold(&mut stack, &mut roots, 0);
    if roots.is_empty() {
        return Err(Error::user("Das ist keine GEDCOM-Datei."));
    }
    Ok(roots)
}

/// `Err` enthält den Text, wenn das Datum nicht darstellbar ist.
fn date_in(raw: &str) -> std::result::Result<String, String> {
    let t = raw.trim();
    if t.is_empty() {
        return Ok(String::new());
    }
    let up = t.trim_start_matches("@#DGREGORIAN@").trim().to_uppercase();
    let inner = up.trim_start_matches('(').trim_end_matches(')');
    if inner == "UNBEKANNT" {
        return Ok("?".into());
    }
    if let Some(hex) = inner.strip_prefix("UNKLAR ") {
        return date::parse(&format!("?{}", hex.to_lowercase())).map_err(|_| t.into());
    }
    let span = inner.strip_prefix("BET ").and_then(|r| r.split_once(" AND "));
    if let Some((a, b)) = span.or_else(|| inner.strip_prefix("FROM ").and_then(|r| r.split_once(" TO "))) {
        return date::parse(&format!("{a}/{b}")).ok().filter(|d| d.contains('/')).ok_or_else(|| t.to_string());
    }
    let words = [("ABT", "~"), ("EST", "~"), ("CAL", "~"), ("CA", "~"), ("BEF", "<"), ("AFT", ">")];
    let (prefix, rest) = words
        .iter()
        .find_map(|(w, p)| inner.strip_prefix(w).filter(|r| r.starts_with([' ', '.'])).map(|r| (*p, r)))
        .unwrap_or(("", inner));
    let parts: Vec<&str> = rest.trim_start_matches('.').split_whitespace().collect();
    let month = |m: &str| MONTHS.iter().position(|x| *x == m).map(|i| i + 1);
    let year = |y: &str| y.parse::<u32>().ok().filter(|y| (100..=2200).contains(y));
    let day = |d: &str| d.parse::<u32>().ok().filter(|d| (1..=31).contains(d));
    let iso = match parts[..] {
        [y] => year(y).map(|y| format!("{prefix}{y:04}")),
        [m, y] if month(m).is_some() => year(y).zip(month(m)).map(|(y, m)| format!("{prefix}{y:04}-{m:02}")),
        [d, m] => day(d).zip(month(m)).map(|(d, m)| format!("0000-{m:02}-{d:02}")),
        [d, m, y] => day(d).zip(month(m)).zip(year(y)).map(|((d, m), y)| format!("{prefix}{y:04}-{m:02}-{d:02}")),
        _ => None,
    };
    iso.and_then(|i| date::parse(&i).ok()).ok_or_else(|| t.to_string())
}

fn join_name(given: &str, family: &str, suffix: &str) -> String {
    let tidy = |s: &str| s.replace(['\\', '\n'], " ").split_whitespace().collect::<Vec<_>>().join(" ");
    let (g, f, x) = (tidy(given), tidy(family), tidy(suffix));
    let parts = (g.clone(), f.clone(), x.clone());
    let base = format!("{g} {f}").trim().to_string();
    for candidate in [base.clone(), format!("{base} {x}"), format!("{base}, {x}")] {
        if split_name(candidate.trim()) == parts {
            return candidate.trim().to_string();
        }
    }
    format!("{g} \\{f}\\ {x}").trim().to_string()
}

struct Reader<'a> {
    tx: &'a Transaction<'a>,
    records: HashMap<&'a str, &'a Node>,
    base: Option<&'a Path>,
    findings: Vec<String>,
    /// Ereignisse in Reihenfolge: Person, Feldname, Datum, Text, Quelle.
    events: Vec<(i64, String, String, String, String)>,
    media: usize,
}

impl Reader<'_> {
    /// Text einer Notiz oder Quelle, auch wenn sie in einem eigenen Satz steht.
    fn resolve(&self, n: &Node) -> String {
        let Some(r) = n.link().and_then(|x| self.records.get(x)) else {
            let own: Vec<_> = n
                .kids
                .iter()
                .filter(|k| ["TEXT", "PAGE"].contains(&k.tag.as_str()))
                .map(|k| k.value.as_str())
                .collect();
            return std::iter::once(n.value.as_str())
                .chain(own)
                .filter(|t| !t.is_empty())
                .collect::<Vec<_>>()
                .join("\n");
        };
        let mut parts: Vec<String> = vec![r.value.clone()];
        for t in ["TITL", "AUTH", "PUBL", "ABBR", "TEXT"] {
            parts.push(r.get(t).to_string());
        }
        parts.push(n.get("PAGE").to_string());
        parts.extend(n.kid("DATA").map(|d| d.get("TEXT").to_string()));
        parts.retain(|p| !p.trim().is_empty());
        parts.dedup();
        parts.join("\n")
    }
    fn sources(&self, n: &Node) -> String {
        n.kids
            .iter()
            .filter(|k| k.tag == "SOUR")
            .map(|k| self.resolve(k))
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    }
    fn note(&self, owner: Owner, text: &str) -> Result<()> {
        let (col, id) = match owner {
            Owner::Person(i) => ("person_id", i),
            Owner::Couple(i) => ("couple_id", i),
        };
        if !text.trim().is_empty() {
            self.tx.execute(&format!("INSERT INTO note({col}, text) VALUES (?, ?)"), params![id, text])?;
        }
        Ok(())
    }
    /// Datum eines Ereignisses; Unverständliches kommt in `rest`.
    fn date(&self, n: &Node, label: &str, rest: &mut String) -> String {
        date_in(n.get("DATE")).unwrap_or_else(|raw| {
            let _ = writeln!(rest, "{label}, Datum: {raw}");
            String::new()
        })
    }
    /// Unterpunkte, für die es kein Feld gibt.
    fn leftovers(&self, n: &Node, label: &str, known: &[&str], rest: &mut String) {
        for k in &n.kids {
            if k.tag == "NOTE" {
                let _ = writeln!(rest, "{label}: {}", self.resolve(k));
            } else if !known.contains(&k.tag.as_str()) && !["SOUR", "CHAN", "_UID", "RIN"].contains(&k.tag.as_str()) {
                let mut t = String::new();
                k.plain(&mut t, 0);
                let _ = write!(rest, "{label}: {t}");
            }
        }
    }
    fn set(&self, table: &str, id: i64, col: &str, value: &str) -> Result<()> {
        self.tx.execute(&format!("UPDATE {table} SET {col} = ? WHERE id = ?"), params![value.trim(), id])?;
        Ok(())
    }
    fn source(&self, owner: Owner, field: &str, n: &Node) -> Result<()> {
        let t = self.sources(n);
        if t.is_empty() {
            return Ok(());
        }
        put_source(self.tx, owner, field, &t)
    }

    fn object(&mut self, owner: Owner, n: &Node, rest: &mut String) -> Result<()> {
        let o = n.link().and_then(|x| self.records.get(x).copied()).unwrap_or(n);
        let file = o.kid("FILE");
        let title =
            [o.get("TITL"), file.map_or("", |f| f.get("TITL"))].into_iter().find(|t| !t.is_empty()).unwrap_or("");
        let name = file.map_or("", |f| f.value.trim());
        let relative = name.replace('\\', "/");
        // Nur Dateien unterhalb des Ordners der GEDCOM-Datei; eine fremde Datei darf nichts anderes einsammeln.
        let inside = Path::new(&relative).components().all(|c| matches!(c, Component::Normal(_)));
        let data = self.base.filter(|_| inside && !relative.is_empty()).and_then(|b| {
            let path = b.join(&relative).canonicalize().ok()?;
            path.starts_with(b.canonicalize().ok()?).then(|| std::fs::read(path).ok())?
        });
        match data {
            Some(d) if !d.is_empty() => {
                let id = insert_media(self.tx, owner, title, &d)?;
                self.media += 1;
                for (tag, col) in MEDIA {
                    let v = o.get(tag);
                    if !v.is_empty() && (col != "date" || date::parse(v).is_ok()) {
                        self.set("media", id, col, v)?;
                    }
                }
            }
            _ => {
                self.findings.push(format!("Bild nicht gefunden: {name}"));
                let _ = writeln!(rest, "Bild: {title} {name}");
            }
        }
        Ok(())
    }

    fn person(&mut self, id: i64, n: &Node) -> Result<()> {
        let owner = Owner::Person(id);
        let mut rest = String::new();
        let mut seen = BTreeSet::new();
        for k in &n.kids {
            let again = !seen.insert(k.tag.as_str());
            let label = EVENTS.iter().find(|e| e.0 == k.tag).map(|e| e.1);
            match k.tag.as_str() {
                "NAME" if !again => {
                    let mut p = k.value.splitn(3, '/');
                    let (g, f, x) = (p.next().unwrap_or(""), p.next().unwrap_or(""), p.next().unwrap_or(""));
                    let (g, f) = if k.value.trim().is_empty() { (k.get("GIVN"), k.get("SURN")) } else { (g, f) };
                    let x = if x.trim().is_empty() { k.get("NSFX") } else { x };
                    let name = match k.get("_NAME") {
                        "" => join_name(g, f, x),
                        n => n.to_string(),
                    };
                    self.set("person", id, "name", &name)?;
                    self.set("person", id, "alias", k.get("NICK"))?;
                    self.set("person", id, "title", k.get("NPFX"))?;
                    self.source(owner, "name", k)?;
                    self.leftovers(k, "Name", &["GIVN", "SURN", "NSFX", "NICK", "NPFX", "_NAME"], &mut rest);
                }
                "NAME" => {
                    let _ = writeln!(rest, "Weiterer Name: {}", k.value.replace('/', ""));
                }
                "SEX" if !again => {
                    let sex = match k.value.trim().chars().next() {
                        Some('M' | 'm') => "M",
                        Some('F' | 'f' | 'W' | 'w') => "W",
                        _ => "",
                    };
                    self.set("person", id, "sex", sex)?;
                }
                "BIRT" | "DEAT" if !again => {
                    let (field, label) = if k.tag == "BIRT" { ("birth", "Geburt") } else { ("death", "Tod") };
                    let d = self.date(k, label, &mut rest);
                    self.set("person", id, &format!("{field}_date"), &d)?;
                    self.set("person", id, &format!("{field}_place"), k.get("PLAC"))?;
                    if field == "death" {
                        self.set("person", id, "cause_of_death", k.get("CAUS"))?;
                        if let Some(cause) = k.kids.iter().find(|x| x.tag == "CAUS") {
                            self.source(owner, "cause", cause)?;
                        }
                        // „DEAT Y“ ohne Datum heißt: verstorben, Datum unbekannt.
                        if d.is_empty() && ["DATE", "PLAC", "CAUS", "SOUR"].iter().all(|t| k.get(t).is_empty()) {
                            self.set("person", id, "death_date", "?")?;
                        }
                    }
                    self.source(owner, field, k)?;
                    self.leftovers(k, label, &["DATE", "PLAC", "CAUS", "TYPE"], &mut rest);
                }
                "OCCU" if !again && k.get("DATE").is_empty() => {
                    self.set("person", id, "occupation", &k.value)?;
                    self.source(owner, "occupation", k)?;
                    self.leftovers(k, "Beruf", &[], &mut rest);
                }
                "REFN" if !again => self.set("person", id, "reference_no", &k.value)?,
                "TITL" if !again => self.set("person", id, "title", &k.value)?,
                "PHON" if !again => self.set("person", id, "phone", &k.value)?,
                "ADDR" if !again => {
                    let mut lines = k.value.lines().map(str::trim).filter(|l| !l.is_empty());
                    for (tag, col) in ADDRESS {
                        let v = match k.get(tag) {
                            "" if col.starts_with("street") => lines.next().unwrap_or(""),
                            v => v,
                        };
                        self.set("person", id, col, v)?;
                    }
                    for l in lines {
                        let _ = writeln!(rest, "Adresse: {l}");
                    }
                    self.source(owner, "address", k)?;
                }
                "NOTE" => self.note(owner, &self.resolve(k))?,
                "OBJE" => self.object(owner, k, &mut rest)?,
                "SOUR" => put_source(self.tx, owner, "name", &self.resolve(k)).map(|_| ())?,
                "FAMC" | "FAMS" | "CHAN" | "RIN" | "_UID" | "SUBM" | "RESN" | "RFN" | "AFN" => {}
                "EVEN" | "FACT" | "OCCU" => {
                    self.event(id, k, if k.tag == "OCCU" { "Beruf" } else { "Ereignis" }, &mut rest)?
                }
                t if OWN.iter().any(|o| o.0 == t) && !again => {
                    let col = OWN.iter().find(|o| o.0 == t).map_or("medical", |o| o.1);
                    self.set("person", id, col, &k.value)?;
                }
                _ if label.is_some() => self.event(id, k, label.unwrap_or_default(), &mut rest)?,
                _ => k.plain(&mut rest, 0),
            }
        }
        if !rest.is_empty() {
            self.note(owner, &format!("Weitere Angaben aus GEDCOM:\n{rest}"))?;
        }
        Ok(())
    }

    fn event(&mut self, id: i64, k: &Node, label: &str, rest: &mut String) -> Result<()> {
        let label = if k.get("TYPE").is_empty() { label } else { k.get("TYPE").trim() }.to_string();
        let value = if k.value.trim() == "Y" { "" } else { k.value.trim() };
        let text = [value, k.get("PLAC").trim()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(", ");
        let d = self.date(k, &label, rest);
        self.leftovers(k, &label, &["DATE", "PLAC", "TYPE"], rest);
        self.events.push((id, label, d, text, self.sources(k)));
        Ok(())
    }

    fn couple(&mut self, id: i64, n: &Node, people: &HashMap<&str, i64>) -> Result<()> {
        let owner = Owner::Couple(id);
        let mut rest = String::new();
        let mut status = "";
        let mut partners = [("HUSB", "partner1"), ("WIFE", "partner2")].map(|(t, c)| {
            (c, n.kids.iter().filter(|k| k.tag == t).filter_map(|k| people.get(k.link()?).copied()).collect::<Vec<_>>())
        });
        // Zwei gleiche Rollen kommen vor; der zweite Partner bekommt den freien Platz.
        for (a, b) in [(0, 1), (1, 0)] {
            if partners[a].1.len() > 1 && partners[b].1.is_empty() {
                let moved = partners[a].1.remove(1);
                partners[b].1.push(moved);
            }
        }
        for (col, p) in &partners {
            if let Some(p) = p.first() {
                self.tx.execute(&format!("UPDATE couple SET {col} = ? WHERE id = ?"), [*p, id])?;
            }
            if p.len() > 1 {
                self.findings.push(format!("Familie {}: mehr als zwei Partner", n.xref));
            }
        }
        for k in &n.kids {
            let kind = k.get("TYPE").trim();
            let field = match k.tag.as_str() {
                "HUSB" | "WIFE" | "CHAN" | "RIN" | "_UID" | "SUBM" | "NCHI" => continue,
                "REFN" => {
                    self.set("couple", id, "reference_no", &k.value)?;
                    continue;
                }
                "_STAT" => {
                    status = START_STATUS.into_iter().find(|x| *x == k.value.trim()).unwrap_or("");
                    continue;
                }
                "CHIL" => {
                    let Some(p) = k.link().and_then(|x| people.get(x)) else {
                        self.findings.push(format!("Familie {}: Kind {} fehlt in der Datei", n.xref, k.value));
                        continue;
                    };
                    match attach(self.tx, id, *p) {
                        Ok(()) => {
                            self.tx.execute(
                                "UPDATE child SET father_relation = ?, mother_relation = ? WHERE couple_id = ? AND person_id = ?",
                                params![k.get("_FREL"), k.get("_MREL"), id, p],
                            )?;
                        }
                        Err(Error::User(m)) => self.findings.push(format!("Familie {}, Kind {}: {m}", n.xref, k.value)),
                        Err(e) => return Err(e),
                    }
                    continue;
                }
                "NOTE" => {
                    self.note(owner, &self.resolve(k))?;
                    continue;
                }
                "OBJE" => {
                    self.object(owner, k, &mut rest)?;
                    continue;
                }
                "SOUR" => {
                    put_source(self.tx, owner, "start", &self.resolve(k))?;
                    continue;
                }
                "MARR" => "start",
                "DIV" | "ANUL" => "end",
                "EVEN" if kind == "Ende" => "end",
                _ => "other",
            };
            let label = match field {
                "start" => "Heirat",
                "end" => "Ende der Ehe",
                _ if !kind.is_empty() => kind,
                _ => k.tag.as_str(),
            };
            let used: bool = self.tx.query_row(
                &format!("SELECT {field}_date || {field}_place <> '' FROM couple WHERE id = ?"),
                [id],
                |r| r.get(0),
            )?;
            if used || (field == "other" && !["ENGA", "EVEN", "MARB"].contains(&k.tag.as_str())) {
                k.plain(&mut rest, 0);
                continue;
            }
            let d = self.date(k, label, &mut rest);
            self.set("couple", id, &format!("{field}_date"), &d)?;
            self.set("couple", id, &format!("{field}_place"), k.get("PLAC"))?;
            match (field, k.tag.as_str()) {
                ("start", _) if status.is_empty() => status = "Verheiratet",
                ("end", tag) => {
                    let given = END_STATUS.into_iter().find(|x| *x == k.get("_STAT").trim());
                    let end = given.unwrap_or(match tag {
                        "DIV" => "Scheidung",
                        "ANUL" => "Annullierung",
                        _ => "",
                    });
                    self.set("couple", id, "end_status", end)?;
                }
                ("other", _) if label != "Fakt zur Heirat" => {
                    let _ = writeln!(rest, "Weiteres Datum: {label}");
                }
                _ => {}
            }
            self.source(owner, field, k)?;
            self.leftovers(k, label, &["DATE", "PLAC", "TYPE", "_STAT"], &mut rest);
        }
        self.set("couple", id, "start_status", status)?;
        if !rest.is_empty() {
            self.note(owner, &format!("Weitere Angaben aus GEDCOM:\n{rest}"))?;
        }
        Ok(())
    }

    /// Verteilt die Ereignisse auf die 13 Faktenfelder; häufige zuerst, der Rest wird Notiz.
    fn place_events(&mut self, fixed: &BTreeMap<i64, String>) -> Result<()> {
        let mut count: BTreeMap<&str, usize> = BTreeMap::new();
        for e in &self.events {
            *count.entry(e.1.as_str()).or_default() += 1;
        }
        let mut labels = fixed.clone();
        let mut order: Vec<_> = count.into_iter().filter(|(l, _)| !fixed.values().any(|f| f == l)).collect();
        order.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        for (l, _) in order {
            if let Some(slot) = (1..=13).find(|i| !labels.contains_key(i)) {
                labels.insert(slot, l.to_string());
            }
        }
        for i in 1..=13 {
            let l = labels.get(&i).cloned().unwrap_or_else(|| format!("Fakt {i}"));
            self.tx.execute("INSERT INTO event_label VALUES (?, ?)", params![i, l])?;
        }
        for (person, label, d, text, source) in &self.events {
            let slot = labels.iter().find(|(_, l)| *l == label).map(|(i, _)| *i);
            let free = match slot {
                Some(s) => {
                    !self.tx.prepare("SELECT 1 FROM event WHERE person_id = ? AND slot = ?")?.exists([*person, s])?
                }
                None => false,
            };
            if let (Some(slot), true) = (slot, free) {
                self.tx.execute(
                    "INSERT INTO event(person_id, slot, date, text) VALUES (?, ?, ?, ?)",
                    params![person, slot, d, text],
                )?;
                if !source.is_empty() {
                    put_source(self.tx, Owner::Person(*person), &format!("event{slot}"), source)?;
                }
            } else {
                let line = [date::display(d), text.clone(), source.clone()];
                let line = line.into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(", ");
                self.note(Owner::Person(*person), &format!("{label}: {line}"))?;
            }
        }
        Ok(())
    }
}

/// Liest eine GEDCOM-Datei in eine neue Familiendatei. Schlägt etwas fehl, bleibt nichts zurück.
pub fn import(source: &Path, target: &Path, user: &str) -> Result<Imported> {
    let bytes = std::fs::read(source)?;
    let mut findings = Vec::new();
    let roots = parse(&decode(&bytes), &mut findings)?;
    let mut store = Store::create(target)?;
    let result = store.edit(user, crate::import::GEDCOM, |tx| fill(tx, &roots, source.parent(), findings));
    if result.is_err() {
        drop(store);
        std::fs::remove_file(target)?;
    }
    result
}

fn fill(tx: &Transaction, roots: &[Node], base: Option<&Path>, findings: Vec<String>) -> Result<Imported> {
    let records = roots.iter().filter(|r| !r.xref.is_empty()).map(|r| (r.xref.as_str(), r)).collect();
    let mut r = Reader { tx, records, base, findings, events: Vec::new(), media: 0 };
    let mut people = HashMap::new();
    let of = |tag: &'static str| roots.iter().filter(move |r| r.tag == tag);
    for n in of("INDI") {
        tx.execute("INSERT INTO person DEFAULT VALUES", [])?;
        if people.insert(n.xref.as_str(), tx.last_insert_rowid()).is_some() {
            r.findings.push(format!("Kennung {} kommt mehrfach vor", n.xref));
        }
        r.person(tx.last_insert_rowid(), n)?;
    }
    let mut families = HashMap::new();
    for n in of("FAM") {
        tx.execute("INSERT INTO couple DEFAULT VALUES", [])?;
        let id = tx.last_insert_rowid();
        families.insert(n.xref.as_str(), id);
        r.couple(id, n, &people)?;
    }
    // Der erste Verweis nennt die bevorzugten Eltern und den bevorzugten Ehepartner.
    for n in of("INDI") {
        let Some(p) = people.get(n.xref.as_str()) else { continue };
        // Manche Programme nennen die Verbindung nur bei der Person, nicht in der Familie.
        for k in n.kids.iter().filter(|k| k.tag == "FAMC" || k.tag == "FAMS") {
            let Some(c) = k.link().and_then(|x| families.get(x)) else {
                r.findings.push(format!("Person {}: Familie {} fehlt in der Datei", n.xref, k.value));
                continue;
            };
            let sql = if k.tag == "FAMC" {
                "SELECT 1 FROM child WHERE person_id = ? AND couple_id = ?"
            } else {
                "SELECT 1 FROM couple WHERE ? IN (partner1, partner2) AND id = ?"
            };
            if tx.prepare(sql)?.exists([p, c])? {
                continue;
            }
            let done = if k.tag == "FAMC" {
                attach(tx, *c, *p).is_ok()
            } else {
                let sex: String = tx.query_row("SELECT sex FROM person WHERE id = ?", [p], |r| r.get(0))?;
                let cols = if sex == "W" { ["partner2", "partner1"] } else { ["partner1", "partner2"] };
                let mut n = 0;
                for col in cols {
                    if n == 0 {
                        n =
                            tx.execute(&format!("UPDATE couple SET {col} = ? WHERE id = ? AND {col} IS NULL"), [p, c])?;
                    }
                }
                n == 1
            };
            let end = if done { "ergänzt" } else { "nicht möglich" };
            r.findings.push(format!("Person {}: Verbindung zu {} stand nur dort, {end}", n.xref, k.value));
        }
        let links = |tag: &str| {
            n.kids.iter().filter(|k| k.tag == tag).filter_map(|k| families.get(k.link()?)).collect::<Vec<_>>()
        };
        if let [first, _, ..] = links("FAMC")[..] {
            let known = tx.prepare("SELECT 1 FROM child WHERE person_id = ? AND couple_id = ?")?.exists([p, first])?;
            if known {
                tx.execute("UPDATE child SET preferred = (couple_id = ?) WHERE person_id = ?", [first, p])?;
            }
        }
        if let [first, _, ..] = links("FAMS")[..] {
            tx.execute(
                "UPDATE person SET preferred_couple = ?1 WHERE id = ?2 \
                 AND EXISTS (SELECT 1 FROM couple WHERE id = ?1 AND ?2 IN (partner1, partner2))",
                [first, p],
            )?;
        }
    }
    let fixed = roots[0]
        .kids
        .iter()
        .filter(|k| k.tag == "_FAKT")
        .filter_map(|k| k.value.split_once(' '))
        .filter_map(|(i, l)| Some((i.parse().ok().filter(|i| (1..=13).contains(i))?, l.trim().to_string())))
        .collect();
    r.place_events(&fixed)?;
    crate::model::check_acyclic(tx)?;
    for n in roots {
        if !["HEAD", "TRLR", "SUBM", "SUBN", "INDI", "FAM", "SOUR", "NOTE", "OBJE", "REPO"].contains(&n.tag.as_str()) {
            r.findings.push(format!("Satz {} {} hat keine Entsprechung", n.tag, n.xref));
        }
    }
    let count = |t: &str| tx.query_row(&format!("SELECT count(*) FROM {t}"), [], |r| r.get::<_, i64>(0));
    Ok(Imported {
        persons: count("person")? as usize,
        couples: count("couple")? as usize,
        media: r.media,
        findings: r.findings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_both_ways() {
        for (g, i) in [
            ("12 MAR 1921", "1921-03-12"),
            ("MAR 1921", "1921-03"),
            ("1921", "1921"),
            ("ABT 1890", "~1890"),
            ("BEF 1 MAY 1700", "<1700-05-01"),
            ("AFT 1700", ">1700"),
            ("(18 NOV)", "0000-11-18"),
            ("(unbekannt)", "?"),
            ("(unklar 12345678)", "?12345678"),
            ("BET 1700 AND 1799", "1700/1799"),
            ("", ""),
        ] {
            assert_eq!(date_in(g).unwrap(), i, "{g}");
            assert_eq!(date_out(i), g);
        }
        assert_eq!(date_in("EST 1890").unwrap(), "~1890");
        assert_eq!(date_out("?6a407074"), "BET 1700 AND 1799");
        for g in [
            "BET 1 MAY 1900 AND 1910",
            "BET 1910 AND 1900",
            "31 FEB 1900",
            "@#DJULIAN@ 1 JAN 1700",
            "um Ostern",
            "FROM 1900",
            "CAL",
        ] {
            assert_eq!(date_in(g).unwrap_err(), g);
        }
    }

    #[test]
    fn names_survive() {
        for n in [
            "Anton Beispiel",
            "Cornelia \\Baur Weiss\\",
            "Hans Wilhelm \\\\",
            "Johann Schmid, Jr.",
            "Karl Muster III",
            "Anna",
            "Eva \\van der Berg\\ II",
        ] {
            let (g, f, s) = split_name(n);
            assert_eq!(split_name(&join_name(&g, &f, &s)), (g, f, s), "{n}");
        }
        assert_eq!(join_name("Anton", "Beispiel", ""), "Anton Beispiel");
        assert_eq!(join_name("Eva", "van der Berg", ""), "Eva \\van der Berg\\");
    }

    #[test]
    fn long_and_multiline_text_survives() {
        let long = format!("Zeile eins mit @ und Ä\n\n{}\n  eingerückt", "Wörter mit Leerzeichen ".repeat(60).trim());
        for text in [long, "x".repeat(900), "ü".repeat(900), " ".repeat(900) + "x"] {
            let mut w = Writer("0 HEAD\n".into());
            w.line(1, "NOTE", &text);
            assert!(w.0.lines().all(|l| l.len() <= 255 || text.starts_with(' ')));
            assert_eq!(parse(&w.0, &mut Vec::new()).unwrap()[0].get("NOTE"), text);
        }
    }

    #[test]
    fn character_sets() {
        let ged = |c: &str, b: &[u8]| [format!("0 HEAD\n1 CHAR {c}\n1 NOTE ").as_bytes(), b].concat();
        assert!(decode(&ged("ANSEL", b"M\xe8uller \xcf \xe2e")).ends_with("Müller ß é"));
        assert!(decode(&ged("ANSI", b"M\xfcller \x80")).ends_with("Müller €"));
        assert!(decode(&ged("IBMPC", b"M\x81ller \xe1")).ends_with("Müller ß"));
        assert!(decode(&ged("ANSEL", "Müller".as_bytes())).ends_with("Müller"));
        let utf16: Vec<u8> = "\u{feff}0 HEAD ü".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(decode(&utf16), "0 HEAD ü");
        assert_eq!(to_ansi("ü€ł"), (vec![0xfc, 0x80, b'?'], 1));
    }

    #[test]
    fn other_files_are_refused() {
        for t in ["", "Hallo", "0 INDI\n", "%PDF-1.4", "1 HEAD", "<html>"] {
            assert!(parse(t, &mut Vec::new()).is_err(), "{t}");
        }
    }
}
