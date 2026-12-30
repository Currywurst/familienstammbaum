mod common;
use common::*;
use serde_json::{json, Value};
use stammbaum_core::ki::{answer, entry, register, Freigabe};
use std::path::{Path, PathBuf};

fn setup() -> (Fx, PathBuf, [i64; 5]) {
    let mut f = Fx::new();
    // Uropa (Alter nur über Nachkommen erkennbar) → Opa (verstorben) → Sohn (lebt) → Enkel (ohne Daten).
    f.sql(
        "INSERT INTO person(id, name, sex, birth_date, death_date, medical, phone, street1, occupation) VALUES
           (1, 'Urban Muster', 'M', '', '', '', '', '', 'Müller'),
           (2, 'Otto Muster', 'M', '1901-02-03', '1980', 'GEHEIMBEFUND', '', '', 'Schmied'),
           (3, 'Karl Lebend', 'M', '1960-05-06', '', '', '0123-TELEFON', 'GEHEIMWEG 1', 'Lehrer'),
           (4, 'Enkelin Lebend', 'W', '', '', '', '', '', ''),
           (5, 'Lia Probe', 'W', '1905', '1990', '', '', '', '');
         INSERT INTO couple(id, partner1, partner2, start_date, start_status) VALUES
           (1, 1, NULL, '', 'Verheiratet'), (2, 2, 5, '1930', 'Verheiratet'), (3, 3, NULL, '1999-09-09', 'Verheiratet');
         INSERT INTO child(couple_id, person_id, position, father_relation) VALUES (1, 2, 1, 'Natürlich'), (2, 3, 1, ''), (3, 4, 1, '');
         INSERT INTO note(person_id, text) VALUES (2, 'Otto schrieb über Karl Lebend'), (3, 'LEBENDNOTIZ');
         INSERT INTO note(couple_id, text) VALUES (3, 'EHENOTIZ');
         INSERT INTO event(person_id, slot, date, text) VALUES (2, 1, '1901', 'TAUFTEXT'), (3, 1, '1960', 'LEBENDTAUFE');",
    )
    .unwrap();
    let config = f.dir.path().join("ki.json");
    (f, config, [1, 2, 3, 4, 5])
}

fn free(f: &Fx, c: &Path, lebende: bool, notizen: bool) {
    Freigabe { an: true, lebende, notizen, datei: f.path() }.save(c).unwrap();
}

/// Aufruf in der älteren Fassung; `(Text, Fehler)`.
fn tool(c: &Path, name: &str, args: Value) -> (String, bool) {
    let q = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": name, "arguments": args } });
    let v: Value = serde_json::from_str(&answer(c, &q.to_string()).unwrap()).unwrap();
    (v["result"]["content"][0]["text"].as_str().unwrap().into(), v["result"]["isError"].as_bool().unwrap())
}
fn sql(c: &Path, q: &str) -> (String, bool) {
    tool(c, "abfrage", json!({ "sql": q }))
}
/// Alles, was eine KI überhaupt lesen könnte.
fn everything(c: &Path) -> String {
    let mut all = String::new();
    for t in ["person", "ehe", "kind", "ereignis", "notiz", "quelle", "elternteil", "sqlite_master"] {
        let (text, bad) = sql(c, &format!("SELECT * FROM {t}"));
        assert!(!bad, "{t}: {text}");
        all += &text;
    }
    for i in 1..=5 {
        all += &tool(c, "person", json!({ "id": i })).0;
        all += &tool(c, "verwandte", json!({ "id": i, "richtung": "nachkommen" })).0;
    }
    all + &tool(c, "personen_suchen", json!({ "text": "e" })).0 + &tool(c, "ueberblick", json!({})).0
}

#[test]
fn nothing_is_readable_until_the_user_allows_it() {
    let (f, c, _) = setup();
    for _ in 0..2 {
        for (name, args) in
            [("ueberblick", json!({})), ("person", json!({ "id": 2 })), ("abfrage", json!({ "sql": "SELECT 1" }))]
        {
            let (text, bad) = tool(&c, name, args);
            assert!(bad && text.contains("ausgeschaltet"), "{text}");
        }
        // Auch eine kaputte Freigabe gibt nichts frei.
        std::fs::write(&c, "{\"an\": tru").unwrap();
    }
    free(&f, &c, false, false);
    assert!(!tool(&c, "ueberblick", json!({})).1);
    Freigabe { an: false, lebende: true, notizen: true, datei: f.path() }.save(&c).unwrap();
    assert!(tool(&c, "ueberblick", json!({})).1);
}

#[test]
fn living_people_stay_hidden_unless_released() {
    let (f, c, _) = setup();
    free(&f, &c, false, false);
    let all = everything(&c);
    for secret in ["Karl", "Enkelin", "1960", "1999", "Lehrer", "GEHEIM", "TELEFON", "NOTIZ", "TAUF", "schrieb"] {
        assert!(!all.contains(secret), "{secret} ist sichtbar");
    }
    // Der Urgroßvater ohne jedes Datum gilt über seine Nachkommen als verstorben.
    for open in ["Urban Muster", "Otto Muster", "Lia Probe", "Schmied", "1901-02-03"] {
        assert!(all.contains(open), "{open} fehlt");
    }
    free(&f, &c, true, false);
    let all = everything(&c);
    assert!(all.contains("Karl Lebend") && all.contains("Lehrer") && all.contains("1999-09-09"));
    for secret in ["GEHEIM", "TELEFON", "NOTIZ", "TAUF", "schrieb"] {
        assert!(!all.contains(secret), "{secret} ist sichtbar");
    }
    // Notizen ohne Lebende: nur die zu Verstorbenen.
    free(&f, &c, false, true);
    let all = everything(&c);
    assert!(all.contains("schrieb") && all.contains("TAUFTEXT"));
    assert!(!all.contains("LEBENDNOTIZ") && !all.contains("EHENOTIZ") && !all.contains("LEBENDTAUFE"));
    free(&f, &c, true, true);
    let all = everything(&c);
    assert!(
        all.contains("LEBENDNOTIZ") && all.contains("EHENOTIZ") && !all.contains("GEHEIM") && !all.contains("TELEFON")
    );
}

#[test]
fn queries_cannot_write_or_reach_files() {
    let (f, c, _) = setup();
    free(&f, &c, true, true);
    let before = std::fs::read(f.path()).unwrap();
    let out = f.dir.path().join("raus.db");
    for q in [
        "DELETE FROM person".to_string(),
        "UPDATE person SET name = 'x'".into(),
        "INSERT INTO notiz VALUES (1, 1, 'x')".into(),
        "CREATE TABLE x(a)".into(),
        "DROP TABLE person".into(),
        format!("ATTACH '{}' AS y", f.path().display()),
        format!("VACUUM INTO '{}'", out.display()),
        "PRAGMA table_info(person)".into(),
        "SELECT * FROM pragma_database_list".into(),
        "SELECT load_extension('x')".into(),
        "SELECT 1; DELETE FROM person".into(),
        "SELECT * FROM phone".into(),
        String::new(),
    ] {
        let (text, bad) = sql(&c, &q);
        assert!(bad, "{q} lief durch: {text}");
    }
    assert!(!out.exists());
    assert_eq!(std::fs::read(f.path()).unwrap(), before);
    let t = std::time::Instant::now();
    let (text, bad) = sql(&c, "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n) SELECT count(*) FROM n");
    assert!(bad && text.contains("zu lange"), "{text}");
    assert!(t.elapsed().as_secs() < 20);
    let v: Value = serde_json::from_str(
        &sql(&c, "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n) SELECT i FROM n").0,
    )
    .unwrap();
    assert_eq!((v["anzahl"].as_i64(), v["gekuerzt"].as_bool()), (Some(500), Some(true)));
}

#[test]
fn answers_family_questions() {
    let (mut f, c, _) = setup();
    free(&f, &c, true, true);
    let get = |r: (String, bool)| -> Value {
        assert!(!r.1, "{}", r.0);
        serde_json::from_str(&r.0).unwrap()
    };
    let v = get(sql(&c, "SELECT p.name, count(*) AS n FROM elternteil t JOIN person k ON k.id = t.kind JOIN person p ON p.id = t.elter WHERE k.geschlecht = 'M' GROUP BY p.id ORDER BY p.id"));
    assert_eq!(
        v["zeilen"],
        json!([{ "name": "Urban Muster", "n": 1 }, { "name": "Otto Muster", "n": 1 }, { "name": "Lia Probe", "n": 1 }])
    );
    let v = get(tool(&c, "person", json!({ "id": 3 })));
    assert_eq!(v["eltern"].as_array().unwrap().len(), 2);
    assert_eq!(
        (v["kinder"][0]["name"].as_str(), v["ehen"][0]["beginn"].as_str()),
        (Some("Enkelin Lebend"), Some("1999-09-09"))
    );
    let v = get(tool(&c, "verwandte", json!({ "id": 4, "richtung": "vorfahren" })));
    let l: Vec<_> = v["zeilen"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["generation"].as_i64().unwrap(), r["id"].as_i64().unwrap()))
        .collect();
    assert_eq!(l, [(1, 3), (2, 2), (2, 5), (3, 1)]);
    assert_eq!(get(tool(&c, "personen_suchen", json!({ "text": "MULLER urban" })))["treffer"], 1);
    // Änderungen im Programm sind sofort zu sehen, auch während es die Datei offen hat.
    f.s.add_person(U, "Neu Dazu", "").unwrap();
    assert_eq!(get(tool(&c, "personen_suchen", json!({ "text": "dazu" })))["treffer"], 1);
}

#[test]
fn speaks_both_protocol_generations() {
    let (f, c, _) = setup();
    free(&f, &c, false, false);
    let ask = |v: Value| -> Value { serde_json::from_str(&answer(&c, &v.to_string()).unwrap()).unwrap() };
    let old = ask(
        json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {} } }),
    );
    assert_eq!((old["id"].as_i64(), old["result"]["protocolVersion"].as_str()), (Some(0), Some("2025-06-18")));
    let old = ask(
        json!({ "jsonrpc": "2.0", "id": "a", "method": "initialize", "params": { "protocolVersion": "1999-01-01" } }),
    );
    assert_eq!(old["result"]["protocolVersion"], "2025-11-25");
    assert!(answer(&c, r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).is_none());
    assert_eq!(ask(json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" }))["result"], json!({}));
    let list = ask(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }));
    assert!(list["result"]["tools"].as_array().unwrap().iter().all(|t| t["annotations"]["readOnlyHint"] == true));

    let meta = |v: &str| json!({ "io.modelcontextprotocol/protocolVersion": v, "io.modelcontextprotocol/clientCapabilities": {} });
    let new = ask(
        json!({ "jsonrpc": "2.0", "id": 1, "method": "server/discover", "params": { "_meta": meta("2026-07-28") } }),
    );
    assert_eq!(
        (new["result"]["resultType"].as_str(), &new["result"]["supportedVersions"]),
        (Some("complete"), &json!(["2026-07-28"]))
    );
    let new = ask(
        json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "_meta": meta("2026-07-28"), "name": "ueberblick", "arguments": {} } }),
    );
    assert_eq!(
        (new["result"]["resultType"].as_str(), new["result"]["isError"].as_bool()),
        (Some("complete"), Some(false))
    );
    let code = |v: Value| ask(v)["error"]["code"].as_i64().unwrap();
    assert_eq!(
        code(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": { "_meta": meta("2099-01-01") } })),
        -32022
    );
    assert_eq!(code(json!({ "jsonrpc": "2.0", "id": 1, "method": "server/discover" })), -32602);
    assert_eq!(code(json!({ "jsonrpc": "2.0", "id": 1, "method": "resources/list" })), -32601);
    assert_eq!(
        code(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "loeschen" } })),
        -32602
    );
    let v: Value = serde_json::from_str(&answer(&c, "{kaputt").unwrap()).unwrap();
    assert_eq!(v["error"]["code"], -32700);
}

#[test]
fn claude_settings_keep_everything_else() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("claude_desktop_config.json");
    let e = entry("/Programme/Stammbaum".as_ref(), "/Daten/ki.json".as_ref());
    register(&p, &e).unwrap();
    let old = r#"{"theme":"dark","mcpServers":{"anderer":{"command":"x"},"familienstammbaum":{"command":"alt"}}}"#;
    std::fs::write(&p, old).unwrap();
    register(&p, &e).unwrap();
    let v: Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
    assert_eq!(
        v,
        json!({ "theme": "dark", "mcpServers": { "anderer": { "command": "x" }, "familienstammbaum": { "command": "/Programme/Stammbaum", "args": ["--mcp", "/Daten/ki.json"] } } })
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("claude_desktop_config.json.vor-familienstammbaum")).unwrap(),
        old
    );
    for bad in ["{kaputt", "[]", r#"{"mcpServers": 3}"#] {
        std::fs::write(&p, bad).unwrap();
        refused(register(&p, &e));
        assert_eq!(std::fs::read_to_string(&p).unwrap(), bad);
    }
}
