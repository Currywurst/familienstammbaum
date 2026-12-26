//! Schießt das Programm mitten im Schreiben ab. Danach muss die Datei heil sein und alles enthalten,
//! was als gespeichert gemeldet war.
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

const BIN: &str = env!("CARGO_BIN_EXE_stammbaum");

fn call(port: u16, cmd: &str, args: Value) -> Option<Value> {
    let body = json!({ "cmd": cmd, "args": args }).to_string();
    let mut s = TcpStream::connect(("127.0.0.1", port)).ok()?;
    write!(s, "POST /call HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Length: {}\r\n\r\n{body}", body.len()).ok()?;
    let mut out = String::new();
    s.read_to_string(&mut out).ok()?;
    // Eine abgeschnittene Antwort gilt als keine Antwort.
    let v: Value = serde_json::from_str(out.split_once("\r\n\r\n")?.1).ok()?;
    v.get("ok").cloned()
}
fn start(file: &Path, port: u16) -> Child {
    let mut c = Command::new(BIN)
        .args(["testserver", &file.display().to_string(), "ui", &port.to_string()])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(c.stdout.take().unwrap()).read_line(&mut line).unwrap();
    assert!(line.starts_with("http"), "Programm startet nicht mehr mit {}", file.display());
    c
}
fn intact(file: &Path) {
    let o = Command::new(BIN).args(["pruefen", &file.display().to_string()]).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
}

fn rounds(lane: u16) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("probe.stammbaum");
    std::fs::copy("../core/tests/data/fassung2.stammbaum", &file).unwrap();
    // Unterhalb des Bereichs, aus dem das System selbst Ports vergibt.
    let port = 12000 + (std::process::id() % 5000) as u16 * 4 + lane;
    let mut known: BTreeSet<String> = BTreeSet::new();
    let picture = "iVBORw0KGgo".to_string() + &"A".repeat(200_001);
    for round in 0..12u32 {
        let mut server = start(&file, port);
        let (tx, rx) = mpsc::channel();
        let picture = picture.clone();
        let writer = std::thread::spawn(move || {
            for n in 0.. {
                let name = format!("Lauf{lane} Runde{round} Nummer{n}");
                let Some(id) = call(port, "add_person", json!({"user": "Test", "name": name, "sex": "M"})) else {
                    return;
                };
                tx.send(name).unwrap();
                let more = [
                    call(port, "add_partner", json!({"user": "Test", "person": id, "name": format!("Frau {n}")})),
                    call(
                        port,
                        "add_media",
                        json!({"user": "Test", "owner": {"person": id}, "title": "Bild", "data": picture}),
                    ),
                    call(
                        port,
                        "add_note",
                        json!({"user": "Test", "owner": {"person": id}, "text": "Notiz ".repeat(500)}),
                    ),
                    call(port, "undo", json!({"user": "Test"})),
                    call(port, "backup_now", Value::Null),
                ];
                // Nichts davon darf abgelehnt werden, solange das Programm lebt.
                if more.iter().any(Option::is_none) {
                    return;
                }
            }
        });
        // Jede zweite Runde schreibt erst einiges, sonst käme ein langsamer Rechner nie über den Anfang hinaus.
        if round % 2 == 1 {
            for _ in 0..3 {
                known.insert(rx.recv_timeout(Duration::from_secs(60)).expect("schreibt nicht"));
            }
        }
        // Immer anderer Zeitpunkt: vom ersten Schreiben bis mitten in Sicherungen.
        std::thread::sleep(Duration::from_millis(u64::from((round * 37 + u32::from(lane) * 53) % 190 + 5)));
        server.kill().unwrap();
        server.wait().unwrap();
        writer.join().unwrap();
        known.extend(rx);
        intact(&file);
        // Halbe Sicherungen dürfen nicht als Sicherung auftauchen.
        let backups = dir.path().join("Sicherungen/probe");
        for b in std::fs::read_dir(&backups).into_iter().flatten().flatten() {
            if b.path().extension().is_some_and(|e| e == "stammbaum") {
                intact(&b.path());
            }
        }
    }
    let mut server = start(&file, port);
    let all = call(port, "tables", Value::Null).unwrap();
    let people = &all["person"];
    server.kill().unwrap();
    server.wait().unwrap();
    let there: BTreeSet<&str> = people.as_array().unwrap().iter().filter_map(|p| p["name"].as_str()).collect();
    assert!(known.len() > 12, "zu wenig geschrieben: {}", known.len());
    let lost: Vec<_> = known.iter().filter(|n| !there.contains(n.as_str())).collect();
    assert!(lost.is_empty(), "verloren: {lost:?}");
}
#[test]
fn killed_while_writing_a() {
    rounds(0);
}
#[test]
fn killed_while_writing_b() {
    rounds(1);
}
#[test]
fn killed_while_writing_c() {
    rounds(2);
}
