//! Sicherungen: nach dem Schreiben immer wieder geöffnet und mit dem Original verglichen.

use crate::error::{Error, Result};
use crate::schema;
use crate::store::{content_digest, verify, version, Store};
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

const EXT: &str = "stammbaum";
/// So viele jüngste Sicherungen bleiben immer; ältere nur eine je Tag bzw. Monat.
const KEEP_RECENT: usize = 20;
const KEEP_DAILY: usize = 60;

#[derive(Debug, Serialize, Clone)]
pub struct Backup {
    pub file: String,
    /// `JJJJ-MM-TT HH:MM:SS`
    pub at: String,
    pub reason: String,
    pub bytes: u64,
}

pub fn dir_for(store: &Store) -> PathBuf {
    dir_of(store.path())
}

pub(crate) fn dir_of(p: &Path) -> PathBuf {
    p.parent().unwrap_or(Path::new(".")).join("Sicherungen").join(p.file_stem().unwrap_or_default())
}

pub(crate) fn stamp() -> String {
    chrono::Local::now().format("%Y-%m-%d_%H-%M-%S%.3f").to_string()
}

fn read_only(p: &Path) -> Result<Connection> {
    Ok(Connection::open_with_flags(p, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?)
}

pub fn create(store: &Store, reason: &str) -> Result<Backup> {
    if !matches!(reason, "Öffnen" | "Schließen" | "Hand" | "Wiederherstellung" | "Übernahme" | "Verbinden") {
        return Err(Error::user("Unbekannter Sicherungsgrund"));
    }
    let dir = dir_for(store);
    std::fs::create_dir_all(&dir)?;
    let stamp = stamp();
    let target = dir.join(format!("{stamp}_{reason}.{EXT}"));
    let part = dir.join(format!("{stamp}.teil"));
    write_copy(store, &part)?;
    // Etwa bei zurückgestellter Uhr: nie eine vorhandene Sicherung überschreiben.
    if target.exists() {
        let _ = std::fs::remove_file(&part);
        return Err(Error::user("Eine Sicherung mit diesem Namen gibt es schon. Bitte noch einmal versuchen."));
    }
    // Erst nach bestandener Prüfung bekommt die Sicherung ihren Namen.
    std::fs::rename(&part, &target)?;
    prune(&dir)?;
    describe(&target).ok_or_else(|| Error::user("Sicherung nicht auffindbar"))
}

/// Vollständige Kopie, erst nach Prüfung und Vergleich gültig. Misslingt sie, bleibt nichts zurück.
fn write_copy(store: &Store, part: &Path) -> Result<()> {
    let written = (|| {
        let mut dst = Connection::open(part)?;
        rusqlite::backup::Backup::new(&store.conn, &mut dst)?.run_to_completion(512, Duration::ZERO, None)?;
        dst.close().map_err(|e| e.1)?;
        std::fs::OpenOptions::new().write(true).open(part)?.sync_all()?;
        let copy = read_only(part)?;
        verify(&copy)?;
        if content_digest(&copy)? != store.content_digest()? {
            return Err(Error::user("Die Sicherung stimmt nicht mit der Familiendatei überein."));
        }
        Ok(())
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(part);
        let _ = std::fs::remove_file(format!("{}-journal", part.display()));
    }
    written
}

/// Kopie der Familiendatei samt Verlauf an einen anderen Ort. Überschreibt nie etwas.
pub fn copy_to(store: &Store, target: &Path) -> Result<()> {
    if target.exists() {
        return Err(Error::user("Eine Datei mit diesem Namen gibt es dort schon. Bitte einen anderen Namen wählen."));
    }
    let part = target.with_extension("stammbaum-teil");
    write_copy(store, &part)?;
    Ok(std::fs::rename(&part, target)?)
}

fn describe(p: &Path) -> Option<Backup> {
    if p.extension()? != EXT {
        return None;
    }
    let file = p.file_name()?.to_str()?.to_string();
    let mut it = p.file_stem()?.to_str()?.splitn(3, '_');
    let (day, time, reason) = (it.next()?, it.next()?, it.next()?);
    if day.len() != 10 || time.len() < 8 {
        return None;
    }
    Some(Backup {
        at: format!("{day} {}", time.get(..8)?.replace('-', ":")),
        reason: reason.to_string(),
        bytes: p.metadata().ok()?.len(),
        file,
    })
}

/// Neueste zuerst.
pub fn list(dir: &Path) -> Result<Vec<Backup>> {
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut v = Vec::new();
    for e in std::fs::read_dir(dir)? {
        v.extend(describe(&e?.path()));
    }
    v.sort_by(|a, b| b.file.cmp(&a.file));
    Ok(v)
}

/// Räumt nur automatische Sicherungen auf. Von Hand, vor Wiederherstellung
/// und bei der Übernahme angelegte bleiben für immer.
fn prune(dir: &Path) -> Result<()> {
    let (mut days, mut months) = (BTreeSet::new(), BTreeSet::new());
    let auto = list(dir)?.into_iter().filter(|b| matches!(b.reason.as_str(), "Öffnen" | "Schließen"));
    for (i, b) in auto.enumerate() {
        let new_day = days.insert(b.at[..10].to_string());
        let new_month = months.insert(b.at[..7].to_string());
        if i >= KEEP_RECENT && !(new_day && days.len() <= KEEP_DAILY) && !new_month {
            std::fs::remove_file(dir.join(&b.file))?;
        }
    }
    Ok(())
}

struct TempFile(PathBuf);
impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Spielt eine Sicherung zurück. Der jetzige Stand wird vorher selbst gesichert.
pub fn restore(store: &mut Store, file: &str) -> Result<Backup> {
    let dir = dir_for(store);
    // Nur Namen aus der eigenen Liste, keine fremden Pfade.
    if !list(&dir)?.iter().any(|b| b.file == file) {
        return Err(Error::user("Diese Sicherung gibt es nicht."));
    }
    // Sicherungen aus der Zeit vor einer Umstellung werden in einer Zwischendatei umgestellt.
    let part = dir.join(format!("{}.teil", stamp()));
    // Steht vor `src`, damit die Datei beim Löschen schon geschlossen ist; Windows verlangt das.
    let _cleanup = TempFile(part.clone());
    let mut src = read_only(&dir.join(file))?;
    if version(&src)? < schema::VERSION {
        drop(src);
        crate::migrate::convert(&dir.join(file), &part)?;
        src = read_only(&part)?;
    }
    verify(&src)?;
    let before = create(store, "Wiederherstellung")?;
    rusqlite::backup::Backup::new(&src, &mut store.conn)?.run_to_completion(512, Duration::ZERO, None)?;
    verify(&store.conn)?;
    if content_digest(&src)? != store.content_digest()? {
        return Err(Error::user(format!(
            "Wiederherstellung fehlerhaft. Der vorherige Stand liegt in {}.",
            before.file
        )));
    }
    Ok(before)
}
