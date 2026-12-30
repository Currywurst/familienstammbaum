//! Einziger Zugang der Oberfläche zum Kern: `call(Befehl, JSON) -> JSON`.
//! Desktop-Programm und Testserver benutzen denselben Weg.

use crate::edit::Owner;
use crate::error::{Error, Result};
use crate::model::{Origin, Role};
use crate::{backup, date, gedcom, import, ki, plugin, Store};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

pub struct App {
    store: Option<Store>,
    plugins: PathBuf,
}

#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
enum Cmd {
    Status {
        user: String,
    },
    Open {
        path: String,
    },
    Import {
        source: String,
        target: String,
    },
    New {
        path: String,
    },
    Index,
    Person {
        id: i64,
    },
    Family {
        id: i64,
    },
    CoupleFor {
        person: i64,
    },
    Ancestors {
        id: i64,
        depth: u32,
    },
    Descendants {
        id: i64,
        depth: u32,
    },
    Calendar {
        month: u32,
    },
    Unassigned,
    ImportInfo,
    History {
        person: Option<i64>,
    },
    ParseDate {
        text: String,
    },
    SetField {
        user: String,
        table: String,
        id: i64,
        field: String,
        old: String,
        new: String,
    },
    SetEvent {
        user: String,
        person: i64,
        slot: i64,
        field: String,
        old: String,
        new: String,
    },
    AddPerson {
        user: String,
        name: String,
        sex: String,
    },
    AddPartner {
        user: String,
        person: i64,
        name: String,
    },
    FillPartner {
        user: String,
        couple: i64,
        first: bool,
        name: String,
    },
    AddChild {
        user: String,
        couple: i64,
        name: String,
        sex: String,
    },
    AddParents {
        user: String,
        child: i64,
    },
    StartFamily {
        user: String,
        origin: Origin,
        role: Option<Role>,
        #[serde(default)]
        name: String,
        #[serde(default)]
        sex: String,
    },
    AttachChild {
        user: String,
        couple: i64,
        person: i64,
        #[serde(default)]
        siblings: bool,
        father_relation: Option<String>,
        mother_relation: Option<String>,
    },
    DetachChild {
        user: String,
        couple: i64,
        person: i64,
    },
    MoveChild {
        user: String,
        couple: i64,
        person: i64,
        up: bool,
    },
    InsertChild {
        user: String,
        couple: i64,
        name: String,
        sex: String,
        at: usize,
    },
    MoveChildTo {
        user: String,
        couple: i64,
        person: i64,
        at: usize,
    },
    SortChildren {
        user: String,
        couple: i64,
    },
    DetachPartner {
        user: String,
        couple: i64,
        person: i64,
    },
    AttachPartner {
        user: String,
        couple: i64,
        first: bool,
        person: i64,
    },
    LinkPartners {
        user: String,
        person: i64,
        other: i64,
    },
    PreferCouple {
        user: String,
        person: i64,
        couple: i64,
    },
    PreferParents {
        user: String,
        person: i64,
        couple: i64,
    },
    AddMoreParents {
        user: String,
        child: i64,
        with: Option<i64>,
        with_is_father: bool,
        father_relation: String,
        mother_relation: String,
    },
    AddNote {
        user: String,
        owner: Owner,
        text: String,
    },
    DeleteNote {
        user: String,
        id: i64,
    },
    AddMedia {
        user: String,
        owner: Owner,
        title: String,
        data: String,
    },
    DeleteMedia {
        user: String,
        id: i64,
    },
    OrderMedia {
        user: String,
        order: Vec<i64>,
    },
    PreferMedia {
        user: String,
        id: i64,
        purpose: String,
        on: bool,
    },
    SetSource {
        user: String,
        owner: Owner,
        field: String,
        old: String,
        new: String,
    },
    SetSetting {
        user: String,
        key: String,
        value: String,
    },
    SetLabels {
        user: String,
        labels: Vec<String>,
    },
    IgnoreError {
        user: String,
        person: i64,
        code: String,
        on: bool,
    },
    ResetIgnored {
        user: String,
    },
    DeletePersons {
        user: String,
        ids: Vec<i64>,
    },
    MergePersons {
        user: String,
        keep: i64,
        drop: i64,
        take: Vec<String>,
    },
    Tables,
    /// Hängt eine andere Datei an: `.stammbaum`, alte Familiendatei oder GEDCOM.
    Append {
        user: String,
        path: String,
    },
    ImportGedcom {
        user: String,
        source: String,
        target: String,
    },
    ExportGedcom {
        path: String,
        only: Option<BTreeSet<i64>>,
        ansi: bool,
    },
    /// Kopie der ganzen Datei samt Verlauf oder nur ausgewählte Personen ohne Verlauf.
    CopyTo {
        user: String,
        path: String,
        only: Option<BTreeSet<i64>>,
    },
    DeletePerson {
        user: String,
        id: i64,
    },
    Revert {
        user: String,
        set: i64,
    },
    Undo {
        user: String,
    },
    BackupNow,
    Backups,
    Restore {
        file: String,
    },
    /// Stand der KI-Anbindung und was die KI bei dieser Freigabe sähe.
    KiStatus,
    KiSet {
        an: bool,
        lebende: bool,
        notizen: bool,
    },
    /// Trägt die Anbindung in Claude Desktop ein.
    KiClaude,
    Plugins,
    RunPlugin {
        id: String,
    },
    ApplyPlugin {
        user: String,
        id: String,
        proposals: Vec<plugin::Proposal>,
    },
}

fn js(v: impl serde::Serialize) -> Result<Value> {
    serde_json::to_value(v).map_err(|e| Error::user(e.to_string()))
}

impl App {
    pub fn new(plugins: PathBuf) -> Self {
        Self { store: None, plugins }
    }

    pub fn open(&mut self, path: &Path) -> Result<()> {
        let mut s = Store::open(path)?;
        backup::create(&s, "Öffnen")?;
        crate::import::move_titles(&mut s)?;
        crate::import::catch_up(&mut s)?;
        self.replace(s)
    }

    /// Sichert beim Schließen. Ein Fehler dabei wird gemeldet, nicht verschluckt.
    pub fn close(&mut self) -> Result<()> {
        match self.store.take() {
            Some(s) => backup::create(&s, "Schließen").map(|_| ()),
            None => Ok(()),
        }
    }

    /// Wechselt die Datei. Die bisherige wird gesichert; misslingt das, bleibt sie offen.
    fn replace(&mut self, s: Store) -> Result<()> {
        if let Some(old) = &self.store {
            backup::create(old, "Schließen")?;
        }
        self.store = Some(s);
        Ok(())
    }

    pub fn media(&self, id: i64) -> Result<(String, Vec<u8>)> {
        self.store.as_ref().ok_or_else(|| Error::user("Keine Familiendatei geöffnet."))?.media(id)
    }

    pub fn call(&mut self, cmd: &str, args: Value) -> Result<Value> {
        let mut v = if args.is_object() { args } else { json!({}) };
        v["cmd"] = cmd.into();
        let cmd: Cmd = serde_json::from_value(v).map_err(|e| Error::user(format!("Ungültiger Aufruf: {e}")))?;
        match cmd {
            Cmd::ParseDate { text } => {
                let d = date::parse(&text)?;
                return Ok(json!({ "value": d, "text": date::display(&d) }));
            }
            Cmd::Open { path } => {
                self.open(Path::new(&path))?;
                return Ok(Value::Null);
            }
            Cmd::New { path } => {
                let s = Store::create(Path::new(&path))?;
                self.replace(s)?;
                return Ok(Value::Null);
            }
            Cmd::Import { source, target } => {
                let report = import::import(Path::new(&source), Path::new(&target))?;
                let s = Store::open(Path::new(&target))?;
                backup::create(&s, "Übernahme")?;
                self.replace(s)?;
                return js(report);
            }
            Cmd::ImportGedcom { user, source, target } => {
                let report = gedcom::import(Path::new(&source), Path::new(&target), &user)?;
                let s = Store::open(Path::new(&target))?;
                backup::create(&s, "Übernahme")?;
                self.replace(s)?;
                return js(report);
            }
            Cmd::Status { .. } if self.store.is_none() => return Ok(json!({ "open": false })),
            _ => {}
        }
        let plugins = &self.plugins;
        let s = self.store.as_mut().ok_or_else(|| Error::user("Keine Familiendatei geöffnet."))?;
        match cmd {
            Cmd::Status { user } => Ok(json!({
                "open": true, "path": s.path().display().to_string(),
                "file": s.path().file_stem().unwrap_or_default().to_string_lossy(),
                "labels": s.event_labels()?, "settings": s.settings()?, "persons": s.count("person")?,
                "notes": s.count("note")?, "media": s.count("media")?, "bytes": s.path().metadata()?.len(),
                "statuses": stammbaum_legacy::START_STATUS,
                "end_statuses": stammbaum_legacy::END_STATUS.iter().filter(|s| **s != "Keine").collect::<Vec<_>>(),
                "relations": stammbaum_legacy::RELATIONS,
                "first": s.first_couple()?, "undo": s.undo_candidate(&user)?.is_some(),
                "backup": backup::list(&backup::dir_for(s))?.first(),
            })),
            Cmd::Index => js(s.index()?),
            Cmd::Person { id } => s.person(id),
            Cmd::Family { id } => s.family(id),
            Cmd::CoupleFor { person } => js(s.couple_for(person)?),
            Cmd::Ancestors { id, depth } => s.ancestors(id, depth.min(20)),
            Cmd::Descendants { id, depth } => s.descendants(id, depth.min(20)),
            Cmd::Calendar { month } => js(s.calendar(month)?),
            Cmd::Unassigned => s.unassigned(),
            Cmd::ImportInfo => s.import_info(),
            Cmd::History { person } => js(s.history(person, 500)?),
            Cmd::SetField { user, table, id, field, old, new } => {
                js(s.set_field(&user, &table, id, &field, &old, &new)?)
            }
            Cmd::SetEvent { user, person, slot, field, old, new } => {
                js(s.set_event(&user, person, slot, &field, &old, &new)?)
            }
            Cmd::AddPerson { user, name, sex } => js(s.add_person(&user, &name, &sex)?),
            Cmd::AddPartner { user, person, name } => js(s.add_partner(&user, person, &name)?),
            Cmd::FillPartner { user, couple, first, name } => js(s.fill_partner(&user, couple, first, &name)?),
            Cmd::AddChild { user, couple, name, sex } => js(s.add_child(&user, couple, &name, &sex)?),
            Cmd::AddParents { user, child } => js(s.add_parents(&user, child)?),
            Cmd::StartFamily { user, origin, role, name, sex } => {
                js(s.start_family(&user, origin, role.map(|r| (r, name.as_str(), sex.as_str())))?)
            }
            Cmd::AttachChild { user, couple, person, siblings, father_relation, mother_relation } => {
                let relations = father_relation.as_deref().zip(mother_relation.as_deref());
                js(s.attach_child_as(&user, couple, person, siblings, relations)?)
            }
            Cmd::DetachChild { user, couple, person } => js(s.detach_child(&user, couple, person)?),
            Cmd::MoveChild { user, couple, person, up } => js(s.move_child(&user, couple, person, up)?),
            Cmd::InsertChild { user, couple, name, sex, at } => js(s.insert_child(&user, couple, &name, &sex, at)?),
            Cmd::MoveChildTo { user, couple, person, at } => js(s.move_child_to(&user, couple, person, at)?),
            Cmd::SortChildren { user, couple } => js(s.sort_children(&user, couple)?),
            Cmd::DetachPartner { user, couple, person } => js(s.detach_partner(&user, couple, person)?),
            Cmd::AttachPartner { user, couple, first, person } => js(s.attach_partner(&user, couple, first, person)?),
            Cmd::LinkPartners { user, person, other } => js(s.link_partners(&user, person, other)?),
            Cmd::PreferCouple { user, person, couple } => js(s.prefer_couple(&user, person, couple)?),
            Cmd::PreferParents { user, person, couple } => js(s.prefer_parents(&user, person, couple)?),
            Cmd::AddMoreParents { user, child, with, with_is_father, father_relation, mother_relation } => {
                js(s.add_more_parents(&user, child, with, with_is_father, (&father_relation, &mother_relation))?)
            }
            Cmd::AddNote { user, owner, text } => js(s.add_owned_note(&user, owner, &text)?),
            Cmd::DeleteNote { user, id } => js(s.delete_note(&user, id)?),
            Cmd::AddMedia { user, owner, title, data } => js(s.add_media(&user, owner, &title, &data)?),
            Cmd::DeleteMedia { user, id } => js(s.delete_media(&user, id)?),
            Cmd::OrderMedia { user, order } => js(s.order_media(&user, &order)?),
            Cmd::PreferMedia { user, id, purpose, on } => js(s.prefer_media(&user, id, &purpose, on)?),
            Cmd::SetSource { user, owner, field, old, new } => js(s.set_source(&user, owner, &field, &old, &new)?),
            Cmd::SetSetting { user, key, value } => js(s.set_setting(&user, &key, &value)?),
            Cmd::SetLabels { user, labels } => js(s.set_labels(&user, &labels)?),
            Cmd::IgnoreError { user, person, code, on } => js(s.ignore_error(&user, person, &code, on)?),
            Cmd::ResetIgnored { user } => js(s.reset_ignored(&user)?),
            Cmd::DeletePersons { user, ids } => js(s.delete_persons(&user, &ids)?),
            Cmd::MergePersons { user, keep, drop, take } => js(s.merge_persons(&user, keep, drop, &take)?),
            Cmd::Tables => s.tables(),
            Cmd::Append { user, path } => append(s, &user, Path::new(&path)),
            Cmd::ExportGedcom { path, only, ansi } => js(gedcom::export(s, Path::new(&path), only.as_ref(), ansi)?),
            Cmd::CopyTo { user, path, only } => copy_to(s, &user, Path::new(&path), only.as_ref()),
            Cmd::DeletePerson { user, id } => js(s.delete_person(&user, id)?),
            Cmd::Revert { user, set } => js(s.revert(&user, set)?),
            Cmd::Undo { user } => {
                let set =
                    s.undo_candidate(&user)?.ok_or_else(|| Error::user("Es gibt nichts rückgängig zu machen."))?;
                js(s.revert(&user, set)?)
            }
            Cmd::BackupNow => js(backup::create(s, "Hand")?),
            Cmd::Backups => js(backup::list(&backup::dir_for(s))?),
            Cmd::Restore { file } => js(backup::restore(s, &file)?),
            Cmd::KiStatus => ki_status(s, plugins),
            Cmd::KiSet { an, lebende, notizen } => {
                let datei = std::path::absolute(s.path())?;
                ki::Freigabe { an, lebende, notizen, datei }.save(&ki_config(plugins)?)?;
                ki_status(s, plugins)
            }
            Cmd::KiClaude => {
                let settings = ki::claude_config()
                    .ok_or_else(|| Error::user("Claude Desktop wurde auf diesem Rechner nicht gefunden."))?;
                js(ki::register(&settings, &ki::entry(&std::env::current_exe()?, &ki_config(plugins)?))?)
            }
            Cmd::Plugins => js(plugin::list(plugins)?),
            Cmd::RunPlugin { id } => js(plugin::run(s, plugins, &id)?),
            Cmd::ApplyPlugin { user, id, proposals } => js(plugin::apply(s, &user, &id, &proposals)?),
            Cmd::Open { .. }
            | Cmd::New { .. }
            | Cmd::Import { .. }
            | Cmd::ImportGedcom { .. }
            | Cmd::ParseDate { .. } => Ok(Value::Null),
        }
    }
}

fn ki_config(plugins: &Path) -> Result<PathBuf> {
    Ok(std::path::absolute(plugins)?.with_file_name("ki.json"))
}

fn ki_status(s: &Store, plugins: &Path) -> Result<Value> {
    let config = ki_config(plugins)?;
    let f = ki::Freigabe::load(&config);
    let datei = std::path::absolute(s.path())?;
    let hier = f.datei == datei;
    let seen = ki::Auszug::read(&ki::Freigabe { an: true, lebende: false, notizen: false, datei })?;
    let entry = ki::entry(&std::env::current_exe()?, &config);
    let known = ki::claude_config().map(|p| {
        let v: Value = std::fs::read(p).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        v["mcpServers"]["familienstammbaum"] == entry
    });
    Ok(
        json!({ "freigabe": f, "hier": hier, "personen": seen.personen, "lebende": seen.verborgen, "eintrag": entry, "claude": known }),
    )
}

/// Zwischenordner neben den Sicherungen; Familiendaten landen so nie in einem öffentlichen Ordner.
struct Scratch(PathBuf);
impl Scratch {
    fn new(s: &Store) -> Result<Self> {
        let dir = backup::dir_for(s).join(format!("{}.teil-ordner", backup::stamp()));
        std::fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn append(s: &mut Store, user: &str, path: &Path) -> Result<Value> {
    if user.trim().is_empty() {
        return Err(Error::user("Bitte zuerst angeben, wer die Änderung macht."));
    }
    let scratch = Scratch::new(s)?;
    let copy = scratch.0.join("quelle.stammbaum");
    let ext = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    // Die andere Datei wird nur gelesen; gearbeitet wird mit einer Kopie.
    let findings = match ext.as_str() {
        "ged" => gedcom::import(path, &copy, user)?.findings,
        "stammbaum" => {
            std::fs::copy(path, &copy)?;
            Vec::new()
        }
        _ => import::import(path, &copy)?.findings,
    };
    let from = Store::open(&copy)?;
    // Bleibt für immer: der Stand vor dem Verbinden.
    backup::create(s, "Verbinden")?;
    let added = s.append(user, "Datei angehängt", &from, None)?;
    Ok(
        json!({ "persons": added.persons, "couples": added.couples, "media": added.media, "ids": added.ids, "findings": findings }),
    )
}

fn copy_to(s: &Store, user: &str, path: &Path, only: Option<&BTreeSet<i64>>) -> Result<Value> {
    let Some(only) = only else {
        backup::copy_to(s, path)?;
        return Ok(json!({ "persons": s.count("person")? }));
    };
    let mut new = Store::create(path)?;
    let done = new.append(user, crate::import::COPY, s, Some(only));
    if done.is_err() {
        drop(new);
        std::fs::remove_file(path)?;
    }
    js(done?)
}
