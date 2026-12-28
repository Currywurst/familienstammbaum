//! Liest Familiendateien des alten 16-Bit-Programms (`*.FTW`, `*.FBK`).
//! Arbeitet nur auf Bytes im Speicher und schreibt nie zurück.
//! Alles, was nicht eindeutig verstanden ist, landet in [`LegacyFile::findings`].

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::io::{Cursor, Read};

const PERSON: usize = 128;
const AUX: usize = 64;
/// Kennwert für „kein Datum“.
const NO_DATE: u32 = 2;
const UNKNOWN_DATE: u32 = 0x3c02;
/// Verweise auf die Bezeichnungen der Ereigniszeilen in `GENERAL.DB`.
const LABELS_AT: usize = 3988;
/// Stellen in GENERAL.DB, an denen die Einstellungen eines Dokuments beginnen.
const DOCS_AT: [(usize, &str); 5] = [(4504, "anc"), (4508, "desc"), (4512, "cal"), (4532, "list"), (4536, "odt")];
/// Einstellungen: Anzahl der Einträge, erster Eintrag, je Eintrag Schlüssel und Wert zu 4 Byte.
const DOC_COUNT_AT: usize = 16;
const DOC_ITEMS_AT: usize = 356;
const DOC_ITEM: usize = 16;
const OTHER_PLACE_AT: usize = 0;

mod kind {
    pub const NAME: u8 = 0x01;
    pub const SETTINGS: u8 = 0x08;
    pub const ALIAS: u8 = 0x02;
    pub const LABEL: u8 = 0x10;
    pub const BIRTH_PLACE: u8 = 0x17;
    pub const DEATH_PLACE: u8 = 0x18;
    pub const EVENT_TEXT: u8 = 0x19;
    pub const CAUSE: u8 = 0x35;
    pub const MEDICAL_TEXT: u8 = 0x37;
    pub const ADDRESS: u8 = 0x3b;
    pub const PERSON_ALBUM: u8 = 0x42;
    pub const EVENTS_A: u8 = 0x49;
    pub const EVENTS_B: u8 = 0x4a;
    pub const MEDICAL: u8 = 0x4c;
    pub const MORE: u8 = 0x4d;
    pub const UNION_PLACE: u8 = 0x59;
    pub const UNION_END_PLACE: u8 = 0x5a;
    pub const UNION_OTHER_PLACE: u8 = 0x5b;
    pub const UNION_ALBUM: u8 = 0x62;
    pub const UNION_OTHER: u8 = 0x64;
    pub const CHILDREN: u8 = 0x65;
    pub const ALBUM_TEXT: u8 = 0x68;
    pub const ALBUM: u8 = 0x72;
    pub const UNION: u8 = 0x73;
    pub const TITLE: u8 = 0xb3;
}

#[derive(Debug)]
pub enum LegacyError {
    Io(std::io::Error),
    Format(String),
}
impl fmt::Display for LegacyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "Datei nicht lesbar: {e}"),
            Self::Format(s) => write!(f, "Keine lesbare Familiendatei: {s}"),
        }
    }
}
impl std::error::Error for LegacyError {}
impl From<std::io::Error> for LegacyError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

/// Datum der alten Datei.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LegacyDate {
    #[default]
    None,
    /// Monat und Tag sind 0, wenn sie nicht angegeben waren.
    Known { year: u16, month: u8, day: u8 },
    /// „vor“ (`<`), „ca.“ (`~`) oder „nach“ (`>`) einem Datum.
    Rough { sign: char, year: u16, month: u8, day: u8 },
    /// Im alten Programm ausdrücklich „Nicht bekannt“.
    Unknown,
    /// Zeitraum in Jahren, im alten Programm „1700-1799“.
    Span { from: u16, to: u16 },
    /// Sonderkodierung, deren Bedeutung nicht gesichert ist.
    Unclear(u32),
}
impl LegacyDate {
    pub fn decode(v: u32) -> Self {
        let (year, low) = ((v >> 16) as u16, v & 0xffff);
        let (day, month) = (((low >> 3) & 31) as u8, ((low >> 9) & 15) as u8);
        let (from, to) = ((v >> 20) as u16, (low >> 4) as u16);
        if v == NO_DATE || v == 0 {
            Self::None
        } else if low & 7 < 4
            && low & 0xe100 == 0
            && (1..=2200).contains(&year)
            && month <= 12
            && (month > 0 || day == 0)
        {
            // Bits 0 bis 2, im laufenden alten Programm abgelesen: 0 vor, 1 ca., 2 genau, 3 nach, 4 Zeitraum.
            match low & 7 {
                2 => Self::Known { year, month, day },
                how => Self::Rough { sign: ['<', '~', ' ', '>'][how as usize], year, month, day },
            }
        } else if v == UNKNOWN_DATE {
            Self::Unknown
        } else if v & 0x000f_000f == 4 && 0 < from && from < to && to <= 2200 {
            Self::Span { from, to }
        } else {
            Self::Unclear(v)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sex {
    Male,
    Female,
    Unknown,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Address {
    pub street1: String,
    pub street2: String,
    pub city: String,
    pub region: String,
    pub postcode: String,
    pub country: String,
    pub phone: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    /// Zeile 1 bis 13 der alten Fakten-Seite.
    pub slot: u8,
    pub date: LegacyDate,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct Person {
    pub id: u32,
    pub name: String,
    pub alias: String,
    pub sex: Sex,
    pub birth: LegacyDate,
    pub birth_place: String,
    pub death: LegacyDate,
    pub death_place: String,
    pub address: Address,
    pub title: String,
    pub cause_of_death: String,
    pub medical: String,
    pub height_cm: Option<f32>,
    pub weight_g: Option<f32>,
    pub events: Vec<Event>,
    /// Ehe der Eltern, die auf der Familienseite angezeigt wird.
    pub parents: Option<u32>,
    /// Bevorzugter Ehepartner: die zuerst gezeigte Ehe, nur bei mehreren Ehen.
    pub preferred: Option<u32>,
    pub reference_no: String,
    /// „Nicht in Kalendern angeben“.
    pub no_calendar: bool,
    /// „Diese Beziehung nicht in Tafeln und Verwandtschaftsliste angeben“, gilt für das Elternpaar `parents`.
    pub hide_father: bool,
    pub hide_mother: bool,
    /// „Fehler ignorieren“ bei Namen bzw. bei Geburts-, Todes- und Heiratsdaten.
    pub ignore_names: bool,
    pub ignore_dates: bool,
    /// Bei der Suche nach doppelten Personen nicht mit anderen so gekennzeichneten vergleichen.
    pub not_double: bool,
    /// Beziehung zu Vater und Mutter je Elternpaar, Kennzahlen siehe [`RELATIONS`].
    pub relations: BTreeMap<u32, (u8, u8)>,
}

#[derive(Debug, Clone)]
pub struct Union {
    pub id: u32,
    pub partner1: Option<u32>,
    pub partner2: Option<u32>,
    pub children: Vec<u32>,
    pub date: LegacyDate,
    pub place: String,
    pub end_date: LegacyDate,
    pub other_date: LegacyDate,
    pub end_place: String,
    pub other_place: String,
    pub reference_no: String,
    /// Unteres Halbbyte Anfangsstatus ([`START_STATUS`]), oberes Endstatus ([`END_STATUS`]).
    pub status: u8,
}

/// Bezeichnungen aus der Stringtabelle des alten Programms, Index = Kennzahl.
pub const START_STATUS: [&str; 8] =
    ["Nicht bekannt", "Keine", "Verheiratet", "Freunde", "Partner", "Alleinstehend", "Anderer", "Privat"];
pub const END_STATUS: [&str; 9] = [
    "Annullierung",
    "Tod eines Ehepartners",
    "Scheidung",
    "Keine",
    "Im Verlauf",
    "Anderer",
    "Trennung",
    "Nicht bekannt",
    "Privat",
];
pub const RELATIONS: [&str; 7] =
    ["Nicht bekannt", "Natürlich", "Adoptiert", "Pflege", "Stief", "Familienmitglied", "Privat"];

#[derive(Debug, Clone)]
pub struct Note {
    pub owner: Option<Owner>,
    pub file: String,
    pub text: String,
}

/// Notizen und Bilder gehören einer Person oder einer Ehe. Die Nummern überschneiden sich.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    Person(u32),
    Union(u32),
}

impl Owner {
    pub fn person(self) -> Option<u32> {
        if let Owner::Person(id) = self {
            Some(id)
        } else {
            None
        }
    }
    pub fn union(self) -> Option<u32> {
        if let Owner::Union(id) = self {
            Some(id)
        } else {
            None
        }
    }
}

/// Angaben zu einem Rahmen im Sammelalbum („Mehr zum Bild/Objekt“).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Frame {
    pub title: String,
    pub category: String,
    pub description: String,
    pub date: LegacyDate,
    /// Leer bei „Unbekannt“.
    pub kind: &'static str,
    pub no_print: bool,
    pub no_show: bool,
    /// Bevorzugt für Tafeln 1 bis 3, Etiketten, Familienblätter.
    pub preferred: [bool; 5],
}

/// Typen im alten Programm ab Kennzahl 2, in der Reihenfolge der Auswahlliste.
pub const MEDIA_KINDS: [&str; 8] =
    ["Foto-CD-Bild", "Bild", "Sound-Clip", "Tabelle", "Video-Clip", "TV-Dokument", "Anderes OLE-Objekt", ""];

/// Ein Rahmen im Sammelalbum. Dasselbe Bild kann in mehreren stehen.
#[derive(Debug, Clone)]
pub struct Media {
    pub file: String,
    pub owner: Option<Owner>,
    pub frame: Frame,
    /// Das im alten Programm sichtbare Bild als BMP.
    pub bitmap: Option<Vec<u8>>,
    /// Inhalt des eingebetteten Objekts, wie er in der Datei steht.
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Font {
    pub face: String,
    pub points: u32,
    pub bold: bool,
    pub italic: bool,
}

/// Was der Anwender je Dokument eingestellt hatte. Nur Einträge mit gesicherter Bedeutung.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DocSettings {
    /// `anc`, `desc`, `cal`, `list` oder `odt`.
    pub doc: &'static str,
    /// Leer: automatischer Titel.
    pub title: String,
    pub footnote: String,
    pub generations: Option<u32>,
    /// Umrandungsstil in der Reihenfolge des alten Dialogs, 0 = kein.
    pub border: Option<u32>,
    /// Umrandungsfarbe als `0x00BBGGRR`.
    pub border_color: Option<u32>,
    pub body: Option<Font>,
    pub names: Option<Font>,
    pub headings: Option<Font>,
    pub titles: Option<Font>,
    /// Nur Ahnen- und Nachkommentafel.
    pub tree: Option<TreeStyle>,
}

/// Format, Stil und Optionen einer Tafel; Zahlen in der Reihenfolge der alten Dialoge.
/// Jeder Wert im laufenden alten Programm einzeln umgeschaltet und verglichen.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TreeStyle {
    /// Ahnentafel: Perfekt, Enger, Gedrängt. Nachkommentafel: Automatisch, Horizontal, Einspaltig.
    pub layout: Option<u32>,
    /// Abgetrennt, Überlappend, Angrenzend.
    pub link: Option<u32>,
    pub center: Option<bool>,
    pub same_size: Option<bool>,
    pub box_style: Option<u32>,
    pub line_style: Option<u32>,
    /// Farben als `0x00BBGGRR`, [`NO_COLOR`] = keine.
    pub fill: Option<u32>,
    pub shadow: Option<u32>,
    pub line_color: Option<u32>,
    pub background: Option<u32>,
    pub headings: Option<bool>,
    pub repeat: Option<bool>,
    pub siblings: Option<bool>,
    pub empty: Option<bool>,
}
pub const NO_COLOR: u32 = 0xff01_0203;

#[derive(Debug, Default)]
pub struct LegacyFile {
    pub persons: Vec<Person>,
    pub unions: Vec<Union>,
    pub notes: Vec<Note>,
    pub media: Vec<Media>,
    /// Bezeichnungen der 13 Ereigniszeilen; leer, wenn nie vergeben.
    pub event_labels: Vec<String>,
    pub docs: Vec<DocSettings>,
    /// Stellen, die ein Mensch ansehen sollte.
    pub findings: Vec<String>,
    /// Gespeicherte Personenauswahl für Listen, Etiketten und Kalender.
    pub group: Vec<u32>,
}

fn u16_at(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}
fn utf16(b: &[u8]) -> String {
    let units: Vec<u16> = b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
    String::from_utf16_lossy(&units)
}
/// Die Feldnamen stehen als einzige Texte in der alten Windows-Kodierung.
/// Windows-Zeichensatz 1252, Zeichen 0x80 bis 0x9f. Der Rest gleicht Unicode.
pub const CP1252: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}', '\u{90}', '‘', '’',
    '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];
fn cp1252(b: &[u8]) -> String {
    let char = |c: &u8| if (0x80..0xa0).contains(c) { CP1252[usize::from(c - 0x80)] } else { char::from(*c) };
    b.iter().take_while(|c| **c != 0).map(char).collect()
}
fn first_part(b: &[u8]) -> String {
    utf16(b).split('\0').next().unwrap_or_default().to_string()
}

struct Reader {
    ind: Vec<u8>,
    aux: Vec<u8>,
    reached: BTreeSet<u32>,
    findings: Vec<String>,
    /// Personen mit unbekanntem Kennzeichen, zusammengeführte und solche mit geleertem Titel,
    /// gesammelt für je eine Meldung.
    unknown: Vec<u32>,
    merged: Vec<u32>,
    emptied: Vec<u32>,
}

impl Reader {
    fn aux_count(&self) -> u32 {
        (self.aux.len() / AUX) as u32
    }
    fn rec(&self, id: u32) -> &[u8] {
        let o = id as usize * AUX;
        &self.aux[o..o + AUX]
    }
    /// Prüft Typ und Eigentümer, bevor einem Verweis gefolgt wird.
    fn follow(&mut self, id: u32, kind: u8, owner: u32, what: &str) -> bool {
        if id == 0 {
            return false;
        }
        if id >= self.aux_count() {
            self.findings.push(format!("{what}: Verweis {id} zeigt hinter das Dateiende"));
            return false;
        }
        let r = self.rec(id);
        let (k, o) = (r[59], u32_at(r, 60));
        if k != kind || (owner != 0 && o != owner) {
            self.findings
                .push(format!("{what}: Satz {id} hat Typ {k:#04x}/Eigentümer {o}, erwartet {kind:#04x}/{owner}"));
            return false;
        }
        self.reached.insert(id);
        true
    }
    /// Setzt einen über mehrere Sätze verteilten Text zusammen.
    fn chain(&mut self, start: u32, kind: u8, owner: u32, what: &str) -> Vec<u8> {
        let mut out = Vec::new();
        if !self.follow(start, kind, owner, what) {
            return out;
        }
        let len = u32_at(self.rec(start), 4) as usize;
        let (mut id, mut visited) = (start, BTreeSet::new());
        loop {
            if !visited.insert(id) {
                self.findings.push(format!("{what}: Textkette läuft im Kreis (Satz {id})"));
                break;
            }
            out.extend_from_slice(&self.rec(id)[8..58]);
            let next = u32_at(self.rec(id), 0);
            if next == 0 || !self.follow(next, kind, owner, what) {
                break;
            }
            id = next;
        }
        if out.len() < len {
            self.findings.push(format!("{what}: Text unvollständig ({} von {len} Byte)", out.len()));
        }
        out.truncate(len);
        out
    }
    fn text(&mut self, start: u32, kind: u8, owner: u32, what: &str) -> String {
        first_part(&self.chain(start, kind, owner, what))
    }
    /// Notizen und Albumrahmen in der Reihenfolge des alten Programms: Nummer des Objekts, Eigentümer, Angaben.
    /// Bei Notizen fehlen die Angaben. Satz 0x42 (Person) oder 0x62 (Ehe) nennt die Notiz, die bevorzugten
    /// Bilder (Familienblatt, Etikett, Tafel 1 bis 3) und ab Byte 36 die Rahmen.
    fn objects(&mut self) -> Vec<(u64, Owner, Option<Frame>)> {
        let is_ref = |r: &[u8]| matches!(r[59], kind::PERSON_ALBUM | kind::UNION_ALBUM);
        let refs: Vec<u32> = (1..self.aux_count()).filter(|id| is_ref(self.rec(*id))).collect();
        let more: BTreeSet<u32> = refs.iter().map(|id| u32_at(self.rec(*id), 0)).collect();
        let mut out = Vec::new();
        for start in refs.into_iter().filter(|id| !more.contains(id)) {
            let (k, id) = (self.rec(start)[59], u32_at(self.rec(start), 60));
            let (owner, what) = if k == kind::PERSON_ALBUM {
                (Owner::Person(id), format!("Person {id}, Album"))
            } else {
                (Owner::Union(id), format!("Ehe {id}, Album"))
            };
            let raw = self.chain(start, k, id, &what);
            let list: Vec<u32> = raw.as_chunks::<4>().0.iter().map(|b| u32::from_le_bytes(*b)).collect();
            let at = |i: usize| list.get(i).copied().unwrap_or(0);
            if self.follow(at(0), kind::ALBUM, id, &what) {
                out.push((object_number(self.rec(at(0))), owner, None));
            }
            let frames = list.get(9..).unwrap_or_default();
            for frame in frames {
                if self.follow(*frame, kind::ALBUM, id, &what) {
                    let preferred = [3, 4, 5, 2, 1].map(|i| at(i) == *frame);
                    let details = self.frame(*frame, preferred);
                    out.push((object_number(self.rec(*frame)), owner, Some(details)));
                }
            }
            for lost in list.iter().take(9).skip(1).filter(|u| **u != 0 && !frames.contains(u)) {
                self.findings.push(format!("{what}: bevorzugtes Bild {lost} steht in keinem Rahmen"));
            }
        }
        out
    }
    fn frame(&mut self, id: u32, preferred: [bool; 5]) -> Frame {
        let r = self.rec(id).to_vec();
        let (flags, what) = (u32_at(&r, 28), format!("Albumrahmen {id}"));
        let text = utf16(&self.chain(u32_at(&r, 4), kind::ALBUM_TEXT, id, &what));
        let mut parts = text.splitn(3, '\0').map(|t| t.trim_end_matches('\0').to_string());
        let mut next = || parts.next().unwrap_or_default();
        let kind = (flags & 0xff).checked_sub(2).and_then(|k| MEDIA_KINDS.get(k as usize)).copied();
        if kind.is_none() || flags & 0xffcf_ff00 != 0 {
            self.findings.push(format!("{what}: unbekanntes Kennzeichen {flags:#010x}"));
        }
        Frame {
            title: next(),
            category: next(),
            description: next(),
            date: self.date(u32_at(&r, 8), &what),
            kind: kind.unwrap_or_default(),
            no_print: flags & 0x10_0000 == 0,
            no_show: flags & 0x20_0000 != 0,
            preferred,
        }
    }
    fn font(&self, id: u32) -> Option<Font> {
        let r = (0 < id && id < self.aux_count()).then(|| self.rec(id)).filter(|r| r[59] == kind::SETTINGS)?;
        let (points, face) = (u32_at(r, 8), cp1252(&r[26..58]));
        (matches!(points, 1..=200) && !face.is_empty()).then(|| Font {
            face,
            points,
            bold: u16_at(r, 16) >= 600,
            italic: r[18] != 0,
        })
    }
    /// Einstellungen eines Dokuments. Unlesbare gelten als nicht vorhanden: Familiendaten hängen nicht daran.
    fn doc(&mut self, doc: &'static str, start: u32) -> Option<DocSettings> {
        let raw = self.chain(start, kind::SETTINGS, 0, &format!("Einstellungen {doc}"));
        // Am Anfang stehen eine 1 und die eigene Satznummer.
        if raw.len() < DOC_ITEMS_AT || (u32_at(&raw, 0), u32_at(&raw, 4)) != (1, start) {
            return None;
        }
        let items: BTreeMap<u32, u32> = raw[DOC_ITEMS_AT..]
            .as_chunks::<DOC_ITEM>()
            .0
            .iter()
            .take(u32_at(&raw, DOC_COUNT_AT) as usize)
            .map(|c| (u32_at(c, 0) & 0x7fff_ffff, u32_at(c, 4)))
            .collect();
        let get = |k: u32| items.get(&k).copied();
        let mut text = |k: u32, what: &str| {
            let id = get(k).unwrap_or(0);
            self.text(id, kind::SETTINGS, 0, &format!("{what} {doc}")).replace("\r\n", "\n").trim_end().to_string()
        };
        let (title, footnote) = (text(0x4000, "Titel"), text(0xa800, "Fußnote"));
        let font = |k: u32| get(k).and_then(|id| self.font(id));
        let tree = doc == "anc" || doc == "desc";
        let below = |k: u32, max: u32| get(k).filter(|n| *n < max);
        let flag = |k: u32| below(k, 2).map(|n| n == 1);
        let color = |k: u32| get(k).filter(|c| *c <= 0x00ff_ffff || *c == NO_COLOR);
        Some(DocSettings {
            doc,
            title,
            footnote,
            generations: get(0x7000).filter(|n| (1..=99).contains(n)),
            border: get(0x5800).filter(|n| *n < 6),
            border_color: get(0x11000).filter(|c| *c <= 0x00ff_ffff),
            body: font(0x2800),
            names: font(0x2801),
            headings: font(0x2ffc),
            titles: font(0x2fff),
            tree: tree.then(|| TreeStyle {
                layout: below(if doc == "anc" { 0x6800 } else { 0x1e800 }, 3),
                link: below(0xe800, 3),
                center: flag(0x4b800),
                same_size: flag(0x4b000).map(|own| !own),
                box_style: below(0x10000, 6),
                line_style: below(0x6000, 3),
                fill: color(0x5000),
                shadow: color(0xb000),
                line_color: color(0x10800),
                background: color(0x11800),
                headings: flag(0x7800),
                repeat: flag(0x23000),
                siblings: flag(0x8000).filter(|_| doc == "anc"),
                empty: flag(0x8800),
            }),
        })
    }
    fn date(&mut self, v: u32, what: &str) -> LegacyDate {
        let d = LegacyDate::decode(v);
        if let LegacyDate::Unclear(raw) = d {
            self.findings.push(format!("{what}: Datum mit Sonderkennung {raw:#010x}"));
        }
        d
    }

    fn person(&mut self, id: u32) -> Option<Person> {
        let o = id as usize * PERSON;
        let r = self.ind[o..o + PERSON].to_vec();
        // Bit 4 kennzeichnet gelöschte, zur Wiederverwendung freie Sätze.
        if r[76] & 0x10 != 0 || u32_at(&r, 0) == 0 {
            return None;
        }
        let w = |k: usize| u32_at(&r, k);
        let flags = u16_at(&r, 76);
        let tag = format!("Person {id}");
        let mut name = first_part(&r[86..124]);
        if w(24) != 0 {
            name += &self.text(w(24), kind::NAME, id, &format!("{tag}, Name"));
        }
        let sex = match r[76] & 0x60 {
            0x20 => Sex::Male,
            0x40 => Sex::Female,
            _ => {
                self.findings.push(format!("{tag}: Geschlecht nicht angegeben"));
                Sex::Unknown
            }
        };
        // 56 und 60 zeigen auf zwei Ehen; 72 nennt die Nummer der bevorzugten, 1 oder 2.
        let preferred = match (w(56), w(60), w(72)) {
            (_, 0, _) | (0, ..) => None,
            (first, _, 1) => Some(first),
            (_, second, 2) => Some(second),
            (.., n) => {
                self.findings.push(format!("{tag}: bevorzugte Ehe Nr. {n} nicht zuzuordnen"));
                None
            }
        };
        let mut p = Person {
            id,
            name: name.trim().to_string(),
            alias: String::new(),
            sex,
            birth: self.date(w(0), &format!("{tag}, Geburt")),
            birth_place: self.text(w(8), kind::BIRTH_PLACE, id, &format!("{tag}, Geburtsort")),
            death: self.date(w(4), &format!("{tag}, Tod")),
            death_place: self.text(w(12), kind::DEATH_PLACE, id, &format!("{tag}, Sterbeort")),
            address: Address::default(),
            title: String::new(),
            cause_of_death: String::new(),
            medical: String::new(),
            height_cm: None,
            weight_g: None,
            events: Vec::new(),
            parents: (w(52) != 0).then_some(w(52)),
            preferred,
            reference_no: String::new(),
            // Bit 1 steht für „in Kalendern angeben“.
            no_calendar: flags & 2 == 0,
            hide_father: flags & 1 != 0,
            hide_mother: flags & 0x4000 != 0,
            ignore_names: false,
            ignore_dates: false,
            not_double: flags & 8 != 0,
            relations: BTreeMap::new(),
        };
        if let Some(couple) = p.parents {
            p.relations.insert(couple, ((flags >> 7 & 7) as u8, (flags >> 10 & 7) as u8));
        }
        if w(16) != 0 {
            let raw = self.chain(w(16), kind::ADDRESS, id, &format!("{tag}, Adresse"));
            let text = utf16(&raw);
            let mut parts = text.split('\0').map(|s| s.trim().to_string());
            let mut next = || parts.next().unwrap_or_default();
            p.address = Address {
                street1: next(),
                street2: next(),
                city: next(),
                region: next(),
                postcode: next(),
                country: next(),
                phone: next(),
            };
        }
        self.events(&mut p, w(28), kind::EVENTS_A, &tag);
        self.events(&mut p, w(32), kind::EVENTS_B, &tag);
        if self.follow(w(40), kind::MEDICAL, id, &format!("{tag}, Medizinisches")) {
            let m = self.rec(w(40)).to_vec();
            // Bits 0–1 Import-Status (1 neu, 2 kombiniert), 2 und 3 „Fehler ignorieren“.
            p.ignore_names = m[56] & 4 != 0;
            p.ignore_dates = m[56] & 8 != 0;
            if m[56] & 3 == 2 {
                self.merged.push(id);
            }
            if m[56] & 0xf0 != 0 || m[56] & 3 == 3 {
                self.unknown.push(id);
            }
            p.reference_no = first_part(&m[32..56]).trim().to_string();
            p.cause_of_death = self.text(u32_at(&m, 8), kind::CAUSE, id, &format!("{tag}, Todesursache"));
            p.medical = self.text(u32_at(&m, 16), kind::MEDICAL_TEXT, id, &format!("{tag}, Mediz. Info"));
            let mut measure = |o: usize, max: f32, what: &str| {
                let v = f32::from_bits(u32_at(&m, o));
                if v == 0.0 {
                    None
                } else if v.is_finite() && v > 0.0 && v <= max {
                    Some(v)
                } else {
                    self.findings.push(format!("{tag}: {what} unlesbar (Rohwert {v})"));
                    None
                }
            };
            p.height_cm = measure(24, 100_000.0, "Größe");
            p.weight_g = measure(28, 10_000_000.0, "Gewicht");
        }
        if self.follow(w(44), kind::MORE, id, &format!("{tag}, Mehr")) {
            let m = self.rec(w(44)).to_vec();
            // Der Spitzname ist nur gültig, wenn sein Merker gesetzt ist; sonst steht dort Altspeicher.
            let inline = first_part(&m[12..50]);
            if u16_at(&m, 4) != 0 && !inline.is_empty() {
                let rest = self.text(u32_at(&m, 0), kind::ALIAS, id, &format!("{tag}, Spitzname"));
                p.alias = (inline + &rest).trim().to_string();
            }
            let title = self.chain(u32_at(&m, 50), kind::TITLE, id, &format!("{tag}, Titel"));
            if title.len() > 10 && title[8] == 1 {
                p.title = first_part(&title[10..]).trim().to_string();
            } else if !title.is_empty() {
                self.emptied.push(id);
            }
            // Weitere Elternpaare tragen ihre eigene Beziehungsangabe.
            let (mut other, mut visited) = (u32_at(&m, 54), BTreeSet::new());
            while visited.insert(other) && self.follow(other, kind::MORE, id, &format!("{tag}, andere Eltern")) {
                let o = self.rec(other);
                let (next, couple, codes) = (u32_at(o, 0), u32_at(o, 8), o[12]);
                p.relations.insert(couple, (codes >> 1 & 7, codes >> 5 & 7));
                other = next;
            }
        }
        Some(p)
    }

    fn events(&mut self, p: &mut Person, id: u32, k: u8, tag: &str) {
        if !self.follow(id, k, p.id, &format!("{tag}, Ereignisse")) {
            return;
        }
        let r = self.rec(id).to_vec();
        let (rows, first_slot, first_kind) =
            if k == kind::EVENTS_A { (7, 1, kind::EVENT_TEXT) } else { (6, 8, kind::EVENT_TEXT + 7) };
        for i in 0..rows {
            let slot = first_slot + i as u8;
            let date = self.date(u32_at(&r, i * 4), &format!("{tag}, Ereignis {slot}"));
            let text =
                self.text(u32_at(&r, (rows + i) * 4), first_kind + i as u8, p.id, &format!("{tag}, Ereignis {slot}"));
            if date != LegacyDate::None || !text.is_empty() {
                p.events.push(Event { slot, date, text });
            }
        }
    }

    fn union(&mut self, id: u32) -> Union {
        let r = self.rec(id).to_vec();
        self.reached.insert(id);
        let w = |k: usize| u32_at(&r, k);
        let opt = |v: u32| (v != 0).then_some(v);
        let tag = format!("Ehe {id}");
        let mut children: Vec<u32> = (2..6).filter_map(|k| opt(w(k * 4))).collect();
        let more = self.chain(w(52), kind::CHILDREN, id, &format!("{tag}, weitere Kinder"));
        children.extend(more.as_chunks::<4>().0.iter().filter_map(|c| opt(u32::from_le_bytes(*c))));
        let (mut other_place, mut reference_no) = (String::new(), String::new());
        let what = format!("{tag}, weiterer Ort");
        if self.follow(w(48), kind::UNION_OTHER, id, &what) {
            let place = self.rec(w(48)).to_vec();
            reference_no = first_part(&place[16..58]);
            other_place = self.text(u32_at(&place, OTHER_PLACE_AT), kind::UNION_OTHER_PLACE, id, &what);
        }
        Union {
            id,
            partner1: opt(w(0)),
            partner2: opt(w(4)),
            children,
            date: self.date(w(24), &format!("{tag}, Beginn")),
            place: self.text(w(36), kind::UNION_PLACE, id, &format!("{tag}, Ort")),
            end_date: self.date(w(28), &format!("{tag}, Ende")),
            other_date: self.date(w(32), &format!("{tag}, weiteres Datum")),
            end_place: self.text(w(40), kind::UNION_END_PLACE, id, &format!("{tag}, Ort des Endes")),
            other_place,
            reference_no,
            status: r[56],
        }
    }
}

pub fn read(bytes: &[u8]) -> Result<LegacyFile, LegacyError> {
    let mut file = cfb::CompoundFile::open(Cursor::new(bytes)).map_err(|e| LegacyError::Format(e.to_string()))?;
    let mut stream = |path: &str| -> Result<Vec<u8>, LegacyError> {
        let mut v = Vec::new();
        file.open_stream(path).map_err(|e| LegacyError::Format(format!("{path}: {e}")))?.read_to_end(&mut v)?;
        Ok(v)
    };
    let (ind, aux, general) = (stream("/IND.DB")?, stream("/AUX.DB")?, stream("/GENERAL.DB")?);
    if ind.is_empty() || ind.len() % PERSON != 0 || aux.is_empty() || aux.len() % AUX != 0 {
        return Err(LegacyError::Format("unerwartete Satzlänge".into()));
    }
    let mut rd = Reader {
        ind,
        aux,
        reached: BTreeSet::new(),
        findings: Vec::new(),
        unknown: Vec::new(),
        merged: Vec::new(),
        emptied: Vec::new(),
    };
    let mut out = LegacyFile::default();
    for row in 0..13 {
        let at = LABELS_AT + 4 * row;
        let id = general.get(at..at + 4).map_or(0, |b| u32_at(b, 0));
        let raw = rd.chain(id, kind::LABEL, 0, &format!("Bezeichnung der Ereigniszeile {}", row + 1));
        out.event_labels.push(cp1252(&raw));
    }
    for (at, doc) in DOCS_AT {
        let id = general.get(at..at + 4).map_or(0, |b| u32_at(b, 0));
        out.docs.extend(rd.doc(doc, id));
    }
    for id in 1..(rd.ind.len() / PERSON) as u32 {
        out.persons.extend(rd.person(id));
    }
    for id in 1..rd.aux_count() {
        let r = rd.rec(id);
        if r[59] == kind::UNION && r[..24].iter().any(|b| *b != 0) {
            out.unions.push(rd.union(id));
        }
    }
    check_links(&out, &mut rd.findings);

    let objects = rd.objects();
    for id in 1..rd.aux_count() {
        // Auch Sätze der Zwischenablage, die in keinem Album stehen.
        if matches!(rd.rec(id)[59], kind::ALBUM | kind::PERSON_ALBUM | kind::UNION_ALBUM) {
            rd.reached.insert(id);
        }
    }
    let paths: Vec<String> =
        file.walk().filter(|e| e.is_stream() && !e.is_empty()).map(|e| stream_path(e.path())).collect();
    if let Some(path) = paths.iter().find(|p| p.ends_with("COMMON.IGP")) {
        let mut raw = Vec::new();
        file.open_stream(path)?.read_to_end(&mut raw)?;
        out.group = raw.as_chunks::<4>().0.iter().map(|b| u32::from_le_bytes(*b)).collect();
        // Dieselbe Auswahl steht als Bit 13 in jedem Personensatz; gelöschte Personen fallen weg.
        out.group.retain(|id| out.persons.iter().any(|p| p.id == *id));
        let marked = |id: u32| u16_at(&rd.ind, id as usize * PERSON + 76) & 0x2000 != 0;
        let differ = out.persons.iter().filter(|p| marked(p.id) != out.group.contains(&p.id)).count();
        if differ > 0 {
            rd.findings
                .push(format!("Personenauswahl für Ausdrucke: bei {differ} Personen widersprüchlich, bitte prüfen"));
        }
    }
    let (mut stored, mut media) = (BTreeSet::new(), Vec::new());
    for path in paths.iter().filter(|p| p.contains(".FIN")) {
        let base = path.trim_start_matches('/').split('/').next().unwrap_or_default().to_string();
        let number = stream_number(&base);
        let note = path.matches('/').count() == 1;
        if !note && !path.ends_with("Ole10Native") {
            continue;
        }
        stored.extend(number);
        let mut owners: Vec<_> = objects
            .iter()
            .enumerate()
            .filter(|(_, (n, _, frame))| Some(*n) == number && frame.is_none() == note)
            // Sätze gelöschter Personen können stehen geblieben sein.
            .filter(|(_, (_, owner, _))| match owner {
                Owner::Person(id) => out.persons.iter().any(|p| p.id == *id),
                Owner::Union(id) => out.unions.iter().any(|u| u.id == *id),
            })
            .map(|(at, (_, owner, frame))| (at, Some(*owner), frame.clone().unwrap_or_default()))
            .collect();
        if owners.is_empty() {
            rd.findings.push(format!("{base}: gehört zu unbekannter Person, bitte zuordnen"));
            owners.push((usize::MAX, None, Frame::default()));
        }
        let mut data = Vec::new();
        file.open_stream(path)?.read_to_end(&mut data)?;
        if note {
            let text = utf16(&data).trim_matches('\0').to_string();
            let notes = owners.iter().map(|o| Note { owner: o.1, file: base.clone(), text: text.clone() });
            out.notes.extend(notes);
            continue;
        }
        let mut shown = Vec::new();
        let presentation = format!("/{base}/\u{2}OlePres000");
        if paths.contains(&presentation) {
            file.open_stream(&presentation)?.read_to_end(&mut shown)?;
        }
        let bitmap = metafile_bitmap(&shown);
        for (at, owner, frame) in owners {
            media.push((at, Media { file: base.clone(), owner, frame, bitmap: bitmap.clone(), data: data.clone() }));
        }
    }
    media.sort_by_key(|m| m.0);
    out.media = media.into_iter().map(|m| m.1).collect();
    for (n, owner, _) in &objects {
        if !stored.contains(n) {
            let who = match owner {
                Owner::Person(id) => format!("Person {id}"),
                Owner::Union(id) => format!("Ehe {id}"),
            };
            rd.findings.push(format!("{who}: Albumeintrag {n} hat in der Datei keinen Inhalt mehr"));
        }
    }
    for (ids, what) in [
        (&rd.merged, "Im alten Programm aus zwei Einträgen verbunden („Kombinierte Personen“), nur zur Kenntnis"),
        (&rd.unknown, "Unbekanntes Kennzeichen im Satz „Medizinisches“"),
        (&rd.emptied, "Titel im alten Programm geleert, bitte prüfen"),
    ] {
        if !ids.is_empty() {
            let list: Vec<_> = ids.iter().map(u32::to_string).collect();
            rd.findings.push(format!("{what}: Personen {}", list.join(", ")));
        }
    }
    let lost = (1..rd.aux_count())
        .filter(|id| {
            let r = rd.rec(*id);
            // 0x62 leere Albumverweise ohne Inhalt, 0x08 Einstellungen (siehe `doc`), 0x10 Feldnamen, 0x71 frei, 0xb4 Belegungstabelle
            !matches!(r[59], 0x08 | 0x10 | 0x62 | 0x71 | 0xb4) && r.iter().any(|b| *b != 0) && !rd.reached.contains(id)
        })
        .collect::<Vec<_>>();
    for id in lost {
        let r = rd.rec(id);
        let f = format!("Satz {id} (Typ {:#04x}, Eigentümer {}) nicht zugeordnet", r[59], u32_at(r, 60));
        rd.findings.push(f);
    }
    for id in 0..rd.aux_count() {
        if let Some(f) = unread(id, rd.rec(id)) {
            rd.findings.push(f);
        }
    }
    out.findings = rd.findings;
    Ok(out)
}

/// Meldet belegte Stellen eines bekannten Satzes, die der Einleser nicht auswertet. So geht keine Angabe
/// still verloren, auch wenn ihre Bedeutung noch niemand kennt.
fn unread(id: u32, r: &[u8]) -> Option<String> {
    let unused: &[(usize, usize)] = match r[59] {
        kind::UNION_OTHER => &[(4, 16), (58, 59)],
        kind::MEDICAL => &[(0, 8), (12, 16), (20, 24), (57, 59)],
        kind::UNION => &[(57, 59)],
        kind::EVENTS_A => &[(56, 59)],
        kind::EVENTS_B => &[(48, 59)],
        _ => &[],
    };
    let at = unused.iter().flat_map(|(a, b)| *a..*b).find(|k| r[*k] != 0)?;
    Some(format!("Satz {id} (Typ {:#04x}, Eigentümer {}): unbekannte Angabe an Stelle {at}", r[59], u32_at(r, 60)))
}

/// Pfad in der alten Datei, auf jedem System mit `/` getrennt. Windows trennt mit `\`; ohne Umsetzung
/// gälten dort die Teile eines eingebetteten Bildes als Notizen.
fn stream_path(path: &std::path::Path) -> String {
    let names = path.components().filter_map(|c| match c {
        std::path::Component::Normal(n) => Some(n.to_string_lossy()),
        _ => None,
    });
    names.fold(String::new(), |all, n| all + "/" + &n)
}

/// Nummer des Objektstroms in einem Satz 0x72.
fn object_number(r: &[u8]) -> u64 {
    u64::from(u16_at(r, 22)) << 32 | u64::from(u32_at(r, 24))
}

/// `FB00000000000.FIN` → 13: Die Nummer steht ohne ihre führende 1 linksbündig
/// in 48 Bit, eine angehängte 1 markiert das Ende.
fn stream_number(name: &str) -> Option<u64> {
    let v = u64::from_str_radix(name.strip_prefix('F')?.get(..12)?, 16).ok()?;
    let digits = 47u32.checked_sub(v.trailing_zeros())?;
    Some(1 << digits | (v & !(1 << (47 - digits))) >> (48 - digits))
}

/// Holt das Bild aus einem OLE-Anzeigestrom mit Windows-Metafile (Satz `StretchDIBits`).
fn metafile_bitmap(pres: &[u8]) -> Option<Vec<u8>> {
    const HEADER: usize = 40 + 18;
    const STRETCH_DIB: u16 = 0x0f43;
    let mut at = HEADER;
    while let Some(head) = pres.get(at..at + 6) {
        let len = (u32_at(head, 0) as usize).checked_mul(2)?;
        if len < 6 {
            return None;
        }
        if u16_at(head, 4) == STRETCH_DIB {
            let dib = pres.get(at.checked_add(28)?..at.checked_add(len)?)?;
            if dib.len() < 40 || u32_at(dib, 0) != 40 {
                return None;
            }
            let colors = match (u32_at(dib, 32), u16_at(dib, 14)) {
                (0, bits @ 1..=8) => 1 << bits,
                (n, _) => n,
            };
            let pixels = colors.checked_mul(4)?.checked_add(54)?;
            let mut bmp = b"BM".to_vec();
            bmp.extend(u32::try_from(dib.len() + 14).ok()?.to_le_bytes());
            bmp.extend([0; 4]);
            bmp.extend(pixels.to_le_bytes());
            bmp.extend(dib);
            return Some(bmp);
        }
        at = at.checked_add(len)?;
    }
    None
}

fn check_links(f: &LegacyFile, findings: &mut Vec<String>) {
    let persons: BTreeSet<u32> = f.persons.iter().map(|p| p.id).collect();
    let unions: BTreeMap<u32, &Union> = f.unions.iter().map(|u| (u.id, u)).collect();
    let mut parent_sets: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for u in &f.unions {
        for p in u.partner1.iter().chain(&u.partner2).chain(&u.children) {
            if !persons.contains(p) {
                findings.push(format!("Ehe {}: Person {p} fehlt", u.id));
            }
        }
        for c in &u.children {
            parent_sets.entry(*c).or_default().push(u.id);
        }
    }
    for p in &f.persons {
        let sets = parent_sets.get(&p.id).map(Vec::as_slice).unwrap_or_default();
        if let Some(m) = p.parents {
            if !unions.get(&m).is_some_and(|u| u.children.contains(&p.id)) {
                findings.push(format!("Person {}: Eltern {m} führen sie nicht als Kind", p.id));
            }
        }
        if let Some(m) = p.preferred {
            if !unions.get(&m).is_some_and(|u| [u.partner1, u.partner2].contains(&Some(p.id))) {
                findings.push(format!("Person {}: bevorzugte Ehe {m} gehört nicht zu ihr", p.id));
            }
        }
        if sets.len() > 1 {
            findings.push(format!("Person {}: mehrere Elternpaare {sets:?}", p.id));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_dates() {
        let d = |year, month, day| LegacyDate::Known { year, month, day };
        assert_eq!(LegacyDate::decode(0x07a4_1242), d(1956, 9, 8));
        assert_eq!(LegacyDate::decode(0x0786_087a), d(1926, 4, 15));
        assert_eq!(LegacyDate::decode((1921 << 16) | 2), d(1921, 0, 0));
        assert_eq!(LegacyDate::decode(2), LegacyDate::None);
        assert_eq!(LegacyDate::decode(0x3c02), LegacyDate::Unknown);
        // Im laufenden alten Programm als „1700-1799“ abgelesen.
        assert_eq!(LegacyDate::decode(0x6a40_7074), LegacyDate::Span { from: 1700, to: 1799 });
        assert_eq!(LegacyDate::decode(0x74d0_76e4), LegacyDate::Span { from: 1869, to: 1902 });
        let rough = |sign, year, month, day| LegacyDate::Rough { sign, year, month, day };
        for (v, date) in [
            (0x073a_0628, rough('<', 1850, 3, 5)),
            (0x073b_0863, rough('>', 1851, 4, 12)),
            (0x073c_0a31, rough('~', 1852, 5, 6)),
            (0x073d_0001, rough('~', 1853, 0, 0)),
            (0x073e_0000, rough('<', 1854, 0, 0)),
            (0x073f_0003, rough('>', 1855, 0, 0)),
            (0x0745_0e01, rough('~', 1861, 7, 0)),
            (0x0747_1000, rough('<', 1863, 8, 0)),
        ] {
            assert_eq!(LegacyDate::decode(v), date);
        }
        // Verkehrte Reihenfolge oder zusätzliche Bits: nicht raten.
        for v in [0x7070_6a44, 0x6a41_7074, 0x6a40_7075, 0x0000_7074] {
            assert_eq!(LegacyDate::decode(v), LegacyDate::Unclear(v));
        }
    }

    #[test]
    fn decodes_field_names() {
        assert_eq!(cp1252(b"F\xfchrerschein\0x"), "Führerschein");
        assert_eq!(cp1252(b"\x80\x9f"), "€Ÿ");
    }

    #[test]
    fn decodes_stream_numbers() {
        let n = |s| stream_number(s);
        assert_eq!(n("F800000000000.FIN"), Some(1));
        assert_eq!(n("F700000000000.FIN"), Some(11));
        assert_eq!(n("F900000000000.FIN"), Some(12));
        assert_eq!(n("FB00000000000.FIN"), Some(13));
        assert_eq!(n("F008000000000.FIN"), Some(256));
        assert_eq!(n("F000000000000.FIN"), None);
        assert_eq!(n("Fxy"), None);
    }

    #[test]
    fn finds_the_visible_picture() {
        let mut dib = vec![0; 40 + 4 * 256 + 4];
        dib[0] = 40;
        dib[14] = 8;
        let mut pres = vec![0; 58];
        pres.extend(((28 + dib.len()) as u32 / 2).to_le_bytes());
        pres.extend(0x0f43u16.to_le_bytes());
        pres.extend([0; 22]);
        pres.extend(&dib);
        let bmp = metafile_bitmap(&pres).unwrap();
        assert_eq!((&bmp[..2], u32_at(&bmp, 10), bmp.len()), (&b"BM"[..], 1078, dib.len() + 14));
        pres.truncate(500);
        assert_eq!(metafile_bitmap(&pres), None);
        assert_eq!(metafile_bitmap(&[]), None);
    }

    #[test]
    fn unknown_bytes_are_reported() {
        let mut r = [0u8; AUX];
        r[59] = kind::UNION_OTHER;
        r[0] = 9;
        assert_eq!(unread(7, &r), None);
        r[16] = 9;
        assert_eq!(unread(7, &r), None, "Referenznummer");
        r[12] = 1;
        assert!(unread(7, &r).unwrap().contains("Stelle 12"));
    }

    #[test]
    fn parts_of_a_picture_are_not_notes() {
        let mut file = cfb::CompoundFile::create(Cursor::new(Vec::new())).unwrap();
        let mut put = |path: &str, data: &[u8]| {
            std::io::Write::write_all(&mut file.create_stream(path).unwrap(), data).unwrap();
        };
        put("/IND.DB", &[0; PERSON]);
        put("/AUX.DB", &[0; AUX]);
        put("/GENERAL.DB", &[0; 4096]);
        put("/F700000000000.FIN", &"Gruß".encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>());
        file.create_storage_all("/FB00000000000.FIN/Embedding 1").unwrap();
        let mut put = |path: &str, data: &[u8]| {
            std::io::Write::write_all(&mut file.create_stream(path).unwrap(), data).unwrap();
        };
        put("/FB00000000000.FIN/Contents", &[1, 2, 3, 4]);
        put("/FB00000000000.FIN/Embedding 1/\u{1}CompObj", &[5, 6]);
        put("/FB00000000000.FIN/Embedding 1/\u{1}Ole10Native", &[7, 8, 9]);
        let old = read(&file.into_inner().into_inner()).unwrap();
        assert_eq!(old.notes.iter().map(|n| (&*n.file, &*n.text)).collect::<Vec<_>>(), [("F700000000000.FIN", "Gruß")]);
        assert_eq!(
            old.media.iter().map(|m| (&*m.file, &*m.data)).collect::<Vec<_>>(),
            [("FB00000000000.FIN", &[7, 8, 9][..])]
        );
    }

    #[test]
    fn reads_album_frames() {
        let rec = |words: [u32; 13], k: u8, owner: u32| {
            let mut r: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
            r.resize(AUX, 0);
            r[59] = k;
            r[60..].copy_from_slice(&owner.to_le_bytes());
            r
        };
        let text: Vec<u8> = "Hof\0Reise\0Am Tor".encode_utf16().flat_map(u16::to_le_bytes).collect();
        let mut words = aux(0, text.len() as u32, &text);
        (words[59], words[60]) = (kind::ALBUM_TEXT, 3);
        // Familienblatt und Etikett zeigen auf Satz 2, Tafel 1 auf Satz 3; Satz 3 steht vorn.
        let aux = [
            vec![0; AUX],
            rec([0, 44, 5, 2, 2, 3, 0, 0, 0, 0, 0, 3, 2], kind::PERSON_ALBUM, 7),
            rec([3, 0, 2, 0, 0, 1, 13, 0x10_0009, 0, 0, 0, 0, 0], kind::ALBUM, 7),
            rec([2, 4, (1921 << 16) | 2, 0, 0, 1, 13, 0x20_0003, 0, 0, 0, 0, 0], kind::ALBUM, 7),
            words,
            rec([5, 0, 2, 0, 0, 2, 11, 0x10_0000, 0, 0, 0, 0, 0], kind::ALBUM, 7),
            rec([0, 4, 7, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], kind::UNION_ALBUM, 7),
            rec([7, 0, 2, 0, 0, 2, 12, 0x11_0000, 0, 0, 0, 0, 0], kind::ALBUM, 7),
        ]
        .concat();
        let mut rd = Reader {
            ind: Vec::new(),
            aux,
            reached: BTreeSet::new(),
            findings: Vec::new(),
            unknown: Vec::new(),
            merged: Vec::new(),
            emptied: Vec::new(),
        };
        let first = Frame {
            title: "Hof".into(),
            category: "Reise".into(),
            description: "Am Tor".into(),
            date: LegacyDate::Known { year: 1921, month: 0, day: 0 },
            kind: "Bild",
            no_print: true,
            no_show: true,
            preferred: [true, false, false, false, false],
        };
        let second = Frame { preferred: [false, false, false, true, true], ..Default::default() };
        let (him, both) = (Owner::Person(7), Owner::Union(7));
        assert_eq!(rd.objects(), [(11, him, None), (13, him, Some(first)), (13, him, Some(second)), (12, both, None)]);
        assert!(rd.findings.is_empty(), "{:?}", rd.findings);
    }

    #[test]
    fn rejects_garbage_without_panicking() {
        assert!(read(b"").is_err());
        assert!(read(&[0xd0, 0xcf, 0x11, 0xe0, 1, 2, 3]).is_err());
    }

    /// Ein Satz: nächster Satz, Länge, Inhalt, Typ.
    fn aux(next: u32, len: u32, body: &[u8]) -> Vec<u8> {
        let mut r = vec![0; AUX];
        r[..4].copy_from_slice(&next.to_le_bytes());
        r[4..8].copy_from_slice(&len.to_le_bytes());
        r[8..8 + body.len()].copy_from_slice(body);
        r[59] = kind::SETTINGS;
        r
    }

    #[test]
    fn reads_document_settings_and_survives_broken_ones() {
        let entries: [(u32, u32); 11] = [
            (0x6800, 2),
            (0x4b000, 1),
            (0x4b800, 0),
            (0x5000, NO_COLOR),
            (0x10000, 6),
            (0xa800, 1),
            (0x7000, 10),
            (0x5800, 3),
            (0x11000, 0x8000),
            (0x2801, 2),
            (0x8000_2fff, 999),
        ];
        let mut body = vec![0; DOC_ITEMS_AT];
        (body[0], body[4]) = (1, 3);
        body[DOC_COUNT_AT] = entries.len() as u8;
        for (k, v) in entries {
            body.extend([k.to_le_bytes(), v.to_le_bytes(), [0; 4], [0; 4]].concat());
        }
        let foot: Vec<u8> = "Zeile 1\r\nZeile 2\0".encode_utf16().flat_map(u16::to_le_bytes).collect();
        let mut font = [0; 50];
        font[0] = 10;
        font[8..10].copy_from_slice(&700u16.to_le_bytes());
        font[18..23].copy_from_slice(b"Arial");
        let mut file = [vec![0; AUX], aux(0, foot.len() as u32, &foot), aux(0, 0, &font)].concat();
        let parts: Vec<&[u8]> = body.chunks(50).collect();
        for (i, p) in parts.iter().enumerate() {
            let next = if i + 1 < parts.len() { 4 + i as u32 } else { 0 };
            file.extend(aux(next, body.len() as u32, p));
        }
        let mut rd = Reader {
            ind: Vec::new(),
            aux: file,
            reached: BTreeSet::new(),
            findings: Vec::new(),
            unknown: Vec::new(),
            merged: Vec::new(),
            emptied: Vec::new(),
        };
        let d = rd.doc("anc", 3).unwrap();
        assert_eq!((&d.title[..], &d.footnote[..]), ("", "Zeile 1\nZeile 2"));
        assert_eq!((d.generations, d.border, d.border_color), (Some(10), Some(3), Some(0x8000)));
        assert_eq!(d.names, Some(Font { face: "Arial".into(), points: 10, bold: true, italic: false }));
        assert_eq!((d.titles, d.body), (None, None));
        let tree = TreeStyle {
            layout: Some(2),
            same_size: Some(false),
            center: Some(false),
            fill: Some(NO_COLOR),
            ..Default::default()
        };
        assert_eq!(d.tree, Some(tree));
        assert!(rd.findings.is_empty(), "{:?}", rd.findings);
        for start in [0, 1, 2, 5, 4000] {
            assert!(rd.doc("anc", start).is_none(), "{start}");
        }
    }
}
