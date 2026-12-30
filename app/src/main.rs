#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Desktop-Hülle: ein Fenster, das alles an den Kern weiterreicht.

use serde_json::Value;
use stammbaum_core::api::App;
use std::sync::{Mutex, MutexGuard, PoisonError};
use tauri::{ipc::Response, AppHandle, Manager, State, WindowEvent};

struct Core(Mutex<App>);
impl Core {
    fn lock(&self) -> MutexGuard<'_, App> {
        // Jeder Vorgang ist eine Transaktion; nach einem Absturz im Aufruf ist die Datei unversehrt.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[tauri::command(async)]
fn call(core: State<'_, Core>, cmd: String, args: Value) -> Result<Value, String> {
    core.lock().call(&cmd, args).map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn media(core: State<'_, Core>, id: i64) -> Result<Response, String> {
    core.lock().media(id).map(|m| Response::new(m.1)).map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn quit(app: AppHandle) {
    close(&app);
}

/// Stellt Papier und Ausrichtung (Maße in Millimeter) für den nächsten Druckdialog ein.
/// Nur auf dem Mac nötig; die anderen Systeme lesen sie aus der Seite.
#[tauri::command]
fn paper(width: f64, height: f64) {
    #[cfg(target_os = "macos")]
    {
        use objc2_app_kit::{NSPaperOrientation, NSPrintInfo};
        let points = |mm: f64| mm.clamp(50.0, 2000.0) * 72.0 / 25.4;
        let info = NSPrintInfo::sharedPrintInfo();
        let landscape = width > height;
        info.setOrientation(if landscape { NSPaperOrientation::Landscape } else { NSPaperOrientation::Portrait });
        info.setPaperSize(objc2_foundation::NSSize::new(points(width), points(height)));
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (width, height);
}

/// Sichert vor dem Beenden. Scheitert das, erfährt es der Anwender.
fn close(app: &AppHandle) {
    use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
    let result = app.state::<Core>().lock().close();
    match result {
        Ok(()) => app.exit(0),
        Err(e) => {
            let handle = app.clone();
            app.dialog()
                .message(format!("Die Sicherung beim Schließen ist fehlgeschlagen:\n{e}\n\nDeine Eingaben sind in der Familiendatei gespeichert."))
                .title("Sicherung fehlgeschlagen")
                .kind(MessageDialogKind::Warning)
                .show(move |_| handle.exit(1));
        }
    }
}

/// Leer, solange in der Konfiguration keine Adresse für Aktualisierungen steht.
async fn newest(app: &AppHandle) -> Result<Option<tauri_plugin_updater::Update>, String> {
    use tauri_plugin_updater::UpdaterExt;
    let set =
        app.config().plugins.0.get("updater").and_then(|u| u["endpoints"].as_array()).is_some_and(|e| !e.is_empty());
    if !set {
        return Err(
            "Diese Ausgabe sucht nicht selbst nach Updates. Aus dem Microsoft Store kommen sie von allein.".into()
        );
    }
    let check = async { app.updater_builder().timeout(std::time::Duration::from_secs(20)).build()?.check().await };
    check.await.map_err(|e| format!("Die Suche nach Updates ist fehlgeschlagen: {e}"))
}

#[tauri::command]
async fn update_check(app: AppHandle) -> Result<Value, String> {
    Ok(match newest(&app).await? {
        Some(u) => serde_json::json!({ "version": u.version, "current": u.current_version, "notes": u.body }),
        None => Value::Null,
    })
}

/// Lädt das Update, prüft seine Signatur, sichert und schließt die Familiendatei und tauscht erst dann das Programm.
#[tauri::command]
async fn update_install(app: AppHandle, version: String, progress: tauri::ipc::Channel<u64>) -> Result<(), String> {
    let mut update = newest(&app)
        .await?
        .filter(|u| u.version == version)
        .ok_or("Dieses Update gibt es nicht mehr. Bitte neu suchen.")?;
    // Die kurze Frist gilt nur für die Suche, nicht für das Herunterladen.
    update.timeout = None;
    let (mut done, mut shown) = (0u64, 0u64);
    let bytes = update
        .download(
            |n, total| {
                done += n as u64;
                let percent = total.filter(|t| *t > 0).map_or(0, |t| (done * 100 / t).min(100));
                if percent > shown {
                    shown = percent;
                    let _ = progress.send(percent);
                }
            },
            || (),
        )
        .await
        .map_err(|e| match e {
            tauri_plugin_updater::Error::Minisign(_) => {
                "Das Update wurde nicht installiert: Seine Signatur stimmt nicht.".into()
            }
            e => format!("Das Update wurde nicht installiert: {e}"),
        })?;
    app.state::<Core>()
        .lock()
        .close()
        .map_err(|e| format!("Die Sicherung vor dem Update ist fehlgeschlagen, es wurde nichts installiert: {e}"))?;
    // Unter Windows beendet sich das Programm hier, und das Installationsprogramm startet es neu.
    update.install(bytes).map_err(|e| format!("Das Update wurde nicht installiert: {e}"))?;
    app.restart()
}

fn main() {
    // Von einem KI-Programm gestartet: kein Fenster, nur lesen. Siehe `stammbaum_core::ki`.
    let mut args = std::env::args_os().skip(1);
    if args.next().is_some_and(|a| a == "--mcp") {
        let config = args.next().unwrap_or_default();
        let (i, o) = (std::io::stdin().lock(), std::io::stdout().lock());
        if let Err(e) = stammbaum_core::ki::serve(config.as_ref(), i, o) {
            eprintln!("{e}");
        }
        return;
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let plugins = app.path().app_data_dir()?.join("Erweiterungen");
            let mut core = App::new(plugins);
            // Start mit einer Datei, etwa über „Öffnen mit“. Fehler zeigt danach der Startbildschirm.
            if let Some(file) = std::env::args_os().nth(1).map(std::path::PathBuf::from).filter(|f| f.is_file()) {
                if let Err(e) = core.open(&file) {
                    eprintln!("{e}");
                }
            }
            app.manage(Core(Mutex::new(core)));
            Ok(())
        })
        .on_window_event(|w, e| {
            if let WindowEvent::CloseRequested { api, .. } = e {
                api.prevent_close();
                let app = w.app_handle().clone();
                std::thread::spawn(move || close(&app));
            }
        })
        .invoke_handler(tauri::generate_handler![call, media, quit, paper, update_check, update_install])
        .build(tauri::generate_context!())
        .expect("Das Programm konnte nicht gestartet werden")
        .run(|app, event| {
            // Beenden über das Systemmenü (Cmd+Q) schließt kein Fenster; auch dann wird gesichert.
            if let tauri::RunEvent::Exit = event {
                if let Err(e) = app.state::<Core>().lock().close() {
                    eprintln!("Sicherung beim Beenden fehlgeschlagen: {e}");
                }
            }
        });
}
