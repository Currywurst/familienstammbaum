//! Erweiterungen als WebAssembly.
//!
//! Ein Plugin bekommt keinerlei Funktionen des Programms: kein Dateisystem, kein Netz,
//! keine Datenbank. Es erhält JSON mit den erlaubten Feldern und liefert JSON zurück.
//! Änderungen sind nur Vorschläge; gespeichert werden sie nach Zustimmung über die Historie.
//!
//! Ordner: `plugin.json` und `plugin.wasm`. Exporte: `memory`,
//! `alloc(len: i32) -> i32`, `run(ptr: i32, len: i32) -> i64` (Zeiger << 32 | Länge).

use crate::error::{Error, Result};
use crate::store::{set_field, Store};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;

const FUEL: u64 = 500_000_000;
const MAX_MEMORY: usize = 256 << 20;
const MAX_TABLE: usize = 100_000;
const MAX_OUTPUT: usize = 32 << 20;
const MAX_MODULE: u64 = 32 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Permission {
    /// Namen und Geschlecht
    Names,
    /// Geburts-, Sterbe- und Heiratsangaben
    Dates,
    /// Paare und Kinder
    Relations,
    /// Darf Änderungen vorschlagen
    Propose,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub name: String,
    pub version: String,
    pub description: String,
    pub permissions: Vec<Permission>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Proposal {
    pub person: i64,
    pub field: String,
    pub old: String,
    pub new: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Output {
    pub text: String,
    pub proposals: Vec<Proposal>,
}

fn failed(what: impl std::fmt::Display) -> Error {
    Error::user(format!("Die Erweiterung ist fehlgeschlagen: {what}"))
}

pub fn list(dir: &Path) -> Result<Vec<(String, Manifest)>> {
    let mut v = Vec::new();
    if dir.exists() {
        for e in std::fs::read_dir(dir)? {
            let e = e?;
            let (Ok(id), Ok(raw)) = (e.file_name().into_string(), std::fs::read(e.path().join("plugin.json"))) else {
                continue;
            };
            if let Ok(m) = serde_json::from_slice(&raw) {
                v.push((id, m));
            }
        }
    }
    v.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(v)
}

fn input(store: &Store, m: &Manifest) -> Result<Value> {
    let has = |p| m.permissions.contains(&p);
    let mut cols = vec!["id"];
    if has(Permission::Names) {
        cols.extend(["name", "sex"]);
    }
    if has(Permission::Dates) {
        cols.extend(["birth_date", "birth_place", "death_date", "death_place"]);
    }
    let rows = |cols: &[&str], table: &str| -> Result<Vec<Value>> {
        let f: Vec<_> = cols.iter().map(|c| format!("'{c}', {c}")).collect();
        let mut q = store.conn.prepare(&format!("SELECT json_object({}) FROM {table} ORDER BY id", f.join(", ")))?;
        let v = q.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
        v.iter().map(|s| serde_json::from_str(s).map_err(failed)).collect()
    };
    let mut out = json!({ "persons": rows(&cols, "person")? });
    if has(Permission::Relations) {
        let mut c = vec!["id", "partner1", "partner2"];
        if has(Permission::Dates) {
            c.extend(["start_date", "start_place", "end_date"]);
        }
        out["couples"] = rows(&c, "couple")?.into();
        out["children"] = rows(&["couple_id", "person_id", "position"], "child")?.into();
    }
    Ok(out)
}

/// Führt ein Plugin aus, ohne etwas zu speichern.
pub fn run(store: &Store, dir: &Path, id: &str) -> Result<Output> {
    let (_, manifest) = list(dir)?.into_iter().find(|p| p.0 == id).ok_or_else(|| failed("nicht gefunden"))?;
    let file = dir.join(id).join("plugin.wasm");
    if file.metadata()?.len() > MAX_MODULE {
        return Err(failed("Datei zu groß"));
    }
    let raw = execute(&std::fs::read(file)?, input(store, &manifest)?.to_string().as_bytes())?;
    let out: Output = serde_json::from_slice(&raw).map_err(failed)?;
    if !out.proposals.is_empty() && !manifest.permissions.contains(&Permission::Propose) {
        return Err(failed("Sie darf keine Änderungen vorschlagen"));
    }
    Ok(out)
}

/// Übernimmt bestätigte Vorschläge als einen Vorgang.
pub fn apply(store: &mut Store, user: &str, plugin: &str, proposals: &[Proposal]) -> Result<()> {
    store.edit(user, &format!("Erweiterung {plugin}"), |tx| {
        proposals.iter().try_for_each(|p| set_field(tx, "person", p.person, &p.field, Some(&p.old), &p.new))
    })
}

fn execute(wasm: &[u8], input: &[u8]) -> Result<Vec<u8>> {
    let mut config = wasmi::Config::default();
    config.consume_fuel(true);
    let engine = wasmi::Engine::new(&config);
    let module = wasmi::Module::new(&engine, wasm).map_err(failed)?;
    let limits = wasmi::StoreLimitsBuilder::new()
        .memory_size(MAX_MEMORY)
        .table_elements(MAX_TABLE)
        .instances(1)
        .memories(1)
        .build();
    let mut st = wasmi::Store::new(&engine, limits);
    st.limiter(|l| l);
    st.set_fuel(FUEL).map_err(failed)?;
    // Leerer Linker: Module mit Importen starten gar nicht erst.
    let inst = wasmi::Linker::new(&engine).instantiate_and_start(&mut st, &module).map_err(failed)?;
    let memory = inst.get_memory(&st, "memory").ok_or_else(|| failed("kein Speicher exportiert"))?;
    let alloc = inst.get_typed_func::<i32, i32>(&st, "alloc").map_err(failed)?;
    let run = inst.get_typed_func::<(i32, i32), i64>(&st, "run").map_err(failed)?;
    let len = i32::try_from(input.len()).map_err(failed)?;
    let ptr = alloc.call(&mut st, len).map_err(failed)?;
    memory.write(&mut st, ptr as u32 as usize, input).map_err(failed)?;
    let packed = run.call(&mut st, (ptr, len)).map_err(failed)? as u64;
    let (ptr, len) = ((packed >> 32) as usize, (packed & 0xffff_ffff) as usize);
    if len > MAX_OUTPUT {
        return Err(failed("Ausgabe zu groß"));
    }
    let mut out = vec![0; len];
    memory.read(&st, ptr, &mut out).map_err(failed)?;
    Ok(out)
}
