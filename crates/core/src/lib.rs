//! Kern des Familienstammbaums: Datei, Historie, Sicherung, Übernahme, Erweiterungen.

pub mod api;
pub mod backup;
pub mod date;
pub mod edit;
mod error;
pub mod gedcom;
pub mod import;
pub mod ki;
pub mod merge;
mod migrate;
pub mod model;
pub mod plugin;
pub mod schema;
mod store;

pub use error::{Error, Result};
pub use store::{sha256, ChangeRow, Store};
