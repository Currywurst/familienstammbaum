//! Datumsangaben, wie Familienforscher sie brauchen: teilweise und ungefähr.
//!
//! Gespeichert wird `[<|~|>]JJJJ[-MM[-TT]]`, etwa `1921-03-12`, `~1890`, `<1700`,
//! ein Zeitraum als `1700/1799`, „Nicht bekannt“ als `?`.
//! Unklare Werte der alten Datei stehen als `?12345678` und bleiben so erhalten.

use crate::error::{Error, Result};
use stammbaum_legacy::LegacyDate;

const MONTHS: [&str; 12] = [
    "Januar",
    "Februar",
    "März",
    "April",
    "Mai",
    "Juni",
    "Juli",
    "August",
    "September",
    "Oktober",
    "November",
    "Dezember",
];

pub fn from_legacy(d: LegacyDate) -> String {
    match d {
        LegacyDate::None => String::new(),
        LegacyDate::Known { year, month, day } => encode("", year.into(), month.into(), day.into()),
        LegacyDate::Rough { sign, year, month, day } => {
            encode(sign.encode_utf8(&mut [0; 4]), year.into(), month.into(), day.into())
        }
        LegacyDate::Unknown => "?".into(),
        LegacyDate::Span { from, to } => format!("{from:04}/{to:04}"),
        LegacyDate::Unclear(v) => format!("?{v:08x}"),
    }
}

/// Dateien früherer Fassungen enthalten Zeiträume und „Nicht bekannt“ noch als Rohwert.
pub fn modern(s: &str) -> String {
    match s.strip_prefix('?').filter(|h| h.len() == 8).and_then(|h| u32::from_str_radix(h, 16).ok()) {
        Some(v) => from_legacy(LegacyDate::decode(v)),
        None => s.into(),
    }
}

fn encode(prefix: &str, y: u32, m: u32, d: u32) -> String {
    match (m, d) {
        (0, _) => format!("{prefix}{y:04}"),
        (_, 0) => format!("{prefix}{y:04}-{m:02}"),
        _ => format!("{prefix}{y:04}-{m:02}-{d:02}"),
    }
}

/// Versteht `12. März 1921`, `12.3.1921`, `März 1921`, `1921`, `ca. 1890`, `vor`, `nach`,
/// `1700-1799` und die gespeicherte Form.
pub fn parse(input: &str) -> Result<String> {
    let s = input.trim();
    if s.is_empty() {
        return Ok(String::new());
    }
    // „?“ heißt wie im alten Programm: Datum unbekannt.
    if s == "?" || ["unbekannt", "nicht bekannt"].contains(&s.to_lowercase().as_str()) {
        return Ok("?".into());
    }
    if s.starts_with('?') && s.len() == 9 && s[1..].bytes().all(|b| b.is_ascii_hexdigit()) {
        return Ok(modern(&s.to_lowercase()));
    }
    let bad = || Error::user(format!("Das Datum „{s}“ ist nicht verständlich. Beispiel: 12. März 1921"));
    let lower = s.to_lowercase();
    if let Some((a, b)) = span(&lower) {
        return if a < b && (100..=2200).contains(&a) && b <= 2200 { Ok(format!("{a:04}/{b:04}")) } else { Err(bad()) };
    }
    let (prefix, rest) = [
        ("vor ", "<"),
        ("nach ", ">"),
        ("um ", "~"),
        ("ca. ", "~"),
        ("ca ", "~"),
        ("circa ", "~"),
        ("etwa ", "~"),
        ("<", "<"),
        (">", ">"),
        ("~", "~"),
    ]
    .iter()
    .find_map(|(w, p)| lower.strip_prefix(w).map(|r| (*p, r)))
    .unwrap_or(("", lower.as_str()));
    let mut parts: Vec<&str> =
        rest.split(|c: char| matches!(c, '.' | '/' | ',') || c.is_whitespace()).filter(|p| !p.is_empty()).collect();
    // Gespeicherte Form, wie Erweiterungen sie sehen: Jahr zuerst.
    if let ([one], true) = (&parts[..], rest.contains('-')) {
        parts = one.split('-').rev().collect();
    }
    // Doppeldatum alter englischer Quellen: „1731/32“ heißt nach heutiger Zählung 1732.
    let twin: String;
    if let [_, .., a, b] = parts[..] {
        if let (4, 2, Ok(x), Ok(y)) = (a.len(), b.len(), a.parse::<u32>(), b.parse::<u32>()) {
            if (x + 1) % 100 == y && rest.contains('/') {
                twin = (x + 1).to_string();
                parts.truncate(parts.len() - 2);
                parts.push(&twin);
            }
        }
    }
    // „März 12, 1921“: Reihenfolge Monat, Tag, Jahr, nur mit Monatsnamen.
    if parts.len() == 3 && parts[0].chars().any(char::is_alphabetic) {
        parts.swap(0, 1);
    }
    let number = |p: &str| p.parse::<u32>().ok();
    let month = |p: &str| {
        number(p).filter(|m| (1..=12).contains(m)).or_else(|| {
            let p = p.replace("ae", "ä");
            if p.chars().count() < 3 {
                return None;
            }
            MONTHS.iter().position(|m| m.to_lowercase().starts_with(&p)).map(|i| i as u32 + 1)
        })
    };
    // Zweistellige Jahre wären mehrdeutig und werden abgelehnt.
    let year = |p: &str| (p.len() >= 3).then(|| number(p)).flatten().filter(|y| (100..=2200).contains(y));
    let (y, m, d) = match parts[..] {
        [y] => (year(y), Some(0), Some(0)),
        [m, y] => (year(y), month(m), Some(0)),
        [d, m, y] => (year(y), month(m), number(d).filter(|d| *d > 0)),
        _ => return Err(bad()),
    };
    // Nur Tag und Monat, etwa „18. November“. Das Jahr bleibt offen.
    let (y, m, d) = match parts[..] {
        [a, b] if y.is_none() && b.chars().any(char::is_alphabetic) => {
            (Some(0), month(b), number(a).filter(|d| *d > 0))
        }
        [_, _, "0000"] => (Some(0), m, d),
        _ => (y, m, d),
    };
    let (Some(y), Some(m), Some(d)) = (y, m, d) else { return Err(bad()) };
    let leap = if y == 0 { 2000 } else { y as i32 };
    if d > 0 && chrono::NaiveDate::from_ymd_opt(leap, m, d).is_none() {
        return Err(Error::user(format!("Den {d}. {} {y} gibt es nicht.", MONTHS[m as usize - 1])));
    }
    Ok(encode(prefix, y, m, d))
}

/// `1700-1799`, `1700/1799` oder `zwischen 1700 und 1799`.
fn span(s: &str) -> Option<(u32, u32)> {
    let (a, b) = match s.strip_prefix("zwischen ") {
        Some(r) => r.split_once(" und ")?,
        None => s.split_once(['-', '–', '/'])?,
    };
    let year = |p: &str| Some(p.trim()).filter(|p| matches!(p.len(), 3 | 4))?.parse().ok();
    Some((year(a)?, year(b)?))
}

/// Zum Sortieren: leer zuerst, unklar zuletzt; „vor“ kurz vor, „nach“ kurz nach dem Datum.
pub fn sort_key(s: &str) -> (u8, String, u8) {
    let s = modern(s);
    if let Some((from, _)) = s.split_once('/') {
        return (1, from.into(), 1);
    }
    match s.chars().next() {
        None => (0, String::new(), 0),
        Some('?') => (2, String::new(), 0),
        Some('<') => (1, s[1..].into(), 0),
        Some('>') => (1, s[1..].into(), 2),
        Some('~') => (1, s[1..].into(), 1),
        _ => (1, s, 1),
    }
}

pub fn display(s: &str) -> String {
    let s = modern(s);
    if s == "?" {
        return "Nicht bekannt".into();
    }
    if s.contains('/') {
        return s.replace('/', "-");
    }
    if s.starts_with('?') {
        return format!("unklar ({s})");
    }
    let (word, rest) = match s.chars().next() {
        Some('<') => ("vor ", &s[1..]),
        Some('>') => ("nach ", &s[1..]),
        Some('~') => ("ca. ", &s[1..]),
        _ => ("", &s[..]),
    };
    let mut it = rest.split('-').map(|p| p.parse::<usize>().unwrap_or(0));
    let (y, m, d) = (it.next().unwrap_or(0), it.next().unwrap_or(0), it.next().unwrap_or(0));
    let name = MONTHS.get(m.wrapping_sub(1)).copied().unwrap_or("");
    match (y, m, d) {
        (0, 1.., 1..) => format!("{word}{d}. {name}"),
        (0, ..) => String::new(),
        (_, 0, _) => format!("{word}{y}"),
        (.., 0) => format!("{word}{name} {y}"),
        _ => format!("{word}{d}. {name} {y}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn understands_german_input() {
        for (i, o) in [
            ("12. März 1921", "1921-03-12"),
            ("12.3.1921", "1921-03-12"),
            ("12.03.1921", "1921-03-12"),
            ("mär 1921", "1921-03"),
            ("Maerz 1921", "1921-03"),
            ("1921", "1921"),
            ("um 1890", "~1890"),
            ("vor 1. Mai 1700", "<1700-05-01"),
            ("nach 1700", ">1700"),
            ("", ""),
            ("ca. 1890", "~1890"),
            ("?12345678", "?12345678"),
            ("?6A407074", "1700/1799"),
            ("?00003c02", "?"),
            ("1700-1799", "1700/1799"),
            ("1700 – 1799", "1700/1799"),
            ("zwischen 1700 und 1799", "1700/1799"),
            ("Nicht bekannt", "?"),
            ("?", "?"),
            ("unbekannt", "?"),
            ("18. November", "0000-11-18"),
            ("29. Feb", "0000-02-29"),
        ] {
            assert_eq!(parse(i).unwrap(), o, "{i}");
        }
    }

    #[test]
    fn rejects_impossible_or_ambiguous() {
        for i in [
            "31. Februar 1900",
            "12.13.1921",
            "gestern",
            "21",
            "1.1.21",
            "0.1.1900",
            "1 2 3 4",
            "?zz",
            "12-03-1921",
            "1921-13",
            "1921-",
            "1799-1700",
            "1700-1700",
            "1700-1799-1800",
            "um 1700-1799",
            "-1921",
            "1921-02-31",
            "31. November",
            "18 xyz",
            "~",
        ] {
            assert!(parse(i).is_err(), "{i}");
        }
    }

    #[test]
    fn every_display_style_is_understood() {
        for t in ["12. März 1921", "12. Mär 1921", "12.03.1921", "März 12, 1921", "Mär 12, 1921", "1921-03-12"] {
            assert_eq!(parse(t).unwrap(), "1921-03-12", "{t}");
        }
        assert_eq!(parse("um Mai 3, 1900").unwrap(), "~1900-05-03");
        assert_eq!(parse("22. Februar 1731/32").unwrap(), "1732-02-22");
        assert_eq!(parse("Januar 5, 1699/00").unwrap(), "1700-01-05");
        assert!(parse("22. Februar 1731/35").is_err() && parse("1731/32").is_err());
        assert!(parse("1921-13-12").is_err() && parse("31-02-1921").is_err());
    }

    #[test]
    fn display_round_trips() {
        for s in ["1921-03-12", "1921-03", "1921", "~1890", "<1700-05-01", ">1700", "", "?", "0000-11-18", "1700/1799"]
        {
            assert_eq!(parse(&display(s)).unwrap(), s);
            assert_eq!(parse(s).unwrap(), s);
        }
    }

    #[test]
    fn raw_values_of_earlier_versions_are_read() {
        assert_eq!(display("?6a407074"), "1700-1799");
        assert_eq!(display("?00003c02"), "Nicht bekannt");
        assert_eq!(display("?12345678"), "unklar (?12345678)");
        assert_eq!(display("?é123456"), "unklar (?é123456)");
        let mut v = ["?", "1750", "?6a407074", "", "1699-12-31", "~1700"];
        v.sort_by_key(|s| sort_key(s));
        assert_eq!(v, ["", "1699-12-31", "?6a407074", "~1700", "1750", "?"]);
    }
}
