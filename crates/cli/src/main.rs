//! Werkzeug für Übernahme, Prüfung und Oberflächentests.

use serde_json::{json, Value};
use stammbaum_core::{api::App, backup, import, Store};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;

const HELP: &str = "stammbaum uebernehmen <ALT.FTW> <neu.stammbaum>\n\
stammbaum pruefen <datei.stammbaum>\n\
stammbaum sichern <datei.stammbaum>\n\
stammbaum --mcp <ki.json>   liest für KI-Programme, was im Programm freigegeben ist\n\
stammbaum testserver <datei.stammbaum> <ui-ordner> <port>   nur für Entwicklung, nur dieser Rechner";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    let r = match a[..] {
        ["uebernehmen", from, to] => take_over(from, to),
        ["pruefen", f] => {
            Store::open(Path::new(f)).and_then(|s| s.content_digest()).map(|d| println!("in Ordnung, {d}"))
        }
        ["sichern", f] => Store::open(Path::new(f))
            .and_then(|s| backup::create(&s, "Hand"))
            .map(|b| println!("gesichert und geprüft: {}", b.file)),
        ["--mcp", config] => {
            let (i, o) = (std::io::stdin().lock(), std::io::stdout().lock());
            stammbaum_core::ki::serve(Path::new(config), i, o).map_err(Into::into)
        }
        ["testserver", f, ui, port] => return serve(f, Path::new(ui), port),
        _ => {
            eprintln!("{HELP}");
            std::process::exit(2);
        }
    };
    if let Err(e) = r {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn take_over(from: &str, to: &str) -> stammbaum_core::Result<()> {
    let r = import::import(Path::new(from), Path::new(to))?;
    println!("{} Personen, {} Ehen, {} Kindverweise", r.persons, r.couples, r.children);
    println!("Original SHA-256 {}", r.source_sha256);
    println!("{} Stellen zum Nachsehen:", r.findings.len());
    r.findings.iter().for_each(|f| println!("  {f}"));
    Ok(())
}

fn serve(file: &str, ui: &Path, port: &str) {
    let mut app = App::new(Path::new(file).with_file_name("plugins"));
    app.open(Path::new(file)).expect("Datei öffnen");
    let port: u16 = port.parse().expect("Port");
    let l = TcpListener::bind(("127.0.0.1", port)).expect("Port belegt");
    println!("http://127.0.0.1:{port}/");
    for s in l.incoming().flatten() {
        let _ = answer(s, &mut app, ui, port);
    }
}

fn answer(mut s: TcpStream, app: &mut App, ui: &Path, port: u16) -> std::io::Result<()> {
    let mut r = BufReader::new(s.try_clone()?);
    let mut line = String::new();
    r.read_line(&mut line)?;
    let mut it = line.split_whitespace();
    let (method, path) = (it.next().unwrap_or("").to_string(), it.next().unwrap_or("/").to_string());
    let (mut len, mut local) = (0usize, false);
    loop {
        let mut h = String::new();
        if r.read_line(&mut h)? == 0 || h.trim().is_empty() {
            break;
        }
        let h = h.to_ascii_lowercase();
        if let Some(v) = h.strip_prefix("content-length:") {
            len = v.trim().parse().unwrap_or(0);
        }
        // Schutz gegen fremde Webseiten, die den lokalen Server ansprechen.
        if let Some(v) = h.strip_prefix("host:") {
            local = v.trim() == format!("127.0.0.1:{port}");
        }
    }
    let (code, mime, body) = if !local || len > 16 << 20 {
        (403, "text/plain".into(), Vec::new())
    } else if method == "POST" && path == "/call" {
        let mut b = vec![0; len];
        r.read_exact(&mut b)?;
        let v: Value = serde_json::from_slice(&b).unwrap_or(Value::Null);
        let out = match app.call(v["cmd"].as_str().unwrap_or(""), v["args"].clone()) {
            Ok(v) => json!({ "ok": v }),
            Err(e) => json!({ "err": e.to_string() }),
        };
        (200, "application/json".into(), out.to_string().into_bytes())
    } else if let Some(m) = path.strip_prefix("/media/").and_then(|i| i.parse().ok()).and_then(|i| app.media(i).ok()) {
        (200, m.0, m.1)
    } else {
        let (name, mime) = match path.as_str() {
            p if p.ends_with(".js") && !p[1..].contains('/') => (&p[1..], "text/javascript"),
            "/style.css" => ("style.css", "text/css"),
            p if p.starts_with("/bild/") && p.ends_with(".png") && !p.contains("..") => (&p[1..], "image/png"),
            _ => ("index.html", "text/html; charset=utf-8"),
        };
        (200, mime.into(), std::fs::read(ui.join(name))?)
    };
    write!(
        s,
        "HTTP/1.1 {code} -\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    s.write_all(&body)
}
