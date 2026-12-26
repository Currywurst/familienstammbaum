use rusqlite::ErrorCode;
use std::fmt;

const FULL: &str = "Auf dem Datenträger ist kein Platz mehr. Es wurde nichts gespeichert; bitte Platz schaffen und noch einmal versuchen.";
const DENIED: &str = "Hier darf nicht geschrieben werden. Es wurde nichts gespeichert; bitte die Schreibrechte für Datei und Ordner prüfen.";

#[derive(Debug)]
pub enum Error {
    Db(rusqlite::Error),
    Io(std::io::Error),
    Legacy(stammbaum_legacy::LegacyError),
    /// Für Anwender formulierte Meldung.
    User(String),
}
pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn user(s: impl Into<String>) -> Self {
        Self::User(s.into())
    }
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Db(e) => match e.sqlite_error_code() {
                Some(ErrorCode::DiskFull) => f.write_str(FULL),
                Some(ErrorCode::ReadOnly | ErrorCode::CannotOpen) => {
                    f.write_str(DENIED)
                }
                Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => {
                    f.write_str("Die Familiendatei wird gerade von einem anderen Programm benutzt. Es wurde nichts gespeichert; bitte gleich noch einmal versuchen.")
                }
                Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase) => {
                    f.write_str("Die Datei ist beschädigt. Bitte eine Sicherung wiederherstellen.")
                }
                _ => write!(f, "Datenbankfehler: {e}"),
            },
            Self::Io(e) if e.kind() == std::io::ErrorKind::StorageFull => f.write_str(FULL),
            Self::Io(e) if e.kind() == std::io::ErrorKind::PermissionDenied => f.write_str(DENIED),
            Self::Io(e) => write!(f, "Dateifehler: {e}"),
            Self::Legacy(e) => e.fmt(f),
            Self::User(s) => f.write_str(s),
        }
    }
}
impl std::error::Error for Error {}
impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Self::Db(e)
    }
}
impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}
impl From<stammbaum_legacy::LegacyError> for Error {
    fn from(e: stammbaum_legacy::LegacyError) -> Self {
        Self::Legacy(e)
    }
}
