mod common;
use common::*;
use stammbaum_core::plugin::{self, Output, Proposal};

const RELATIVES: &str = r#"["names","dates","relations","propose"]"#;

fn install(f: &Fx, permissions: &str, wat: &str) {
    let d = f.dir.path().join("plugins").join("probe");
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(
        d.join("plugin.json"),
        format!(r#"{{"name":"Probe","version":"1","description":"Test","permissions":{permissions}}}"#),
    )
    .unwrap();
    std::fs::write(d.join("plugin.wasm"), wat::parse_str(wat).unwrap()).unwrap();
}

fn run(f: &Fx) -> stammbaum_core::Result<Output> {
    plugin::run(&f.s, &f.dir.path().join("plugins"), "probe")
}

/// Modul, dessen `run` den Rumpf `body` ausführt; Eingaben landen ab Adresse 65536.
fn module(extra: &str, body: &str) -> String {
    format!(
        r#"(module (memory (export "memory") 32) {extra}
        (func (export "alloc") (param i32) (result i32) (i32.const 65536))
        (func (export "run") (param $p i32) (param $n i32) (result i64) {body}))"#
    )
}

fn answer(json: &str) -> String {
    let data = format!("(data (i32.const 16) \"{}\")", json.replace('\\', "\\\\").replace('"', "\\\""));
    module(&data, &format!("(i64.const {})", (16u64 << 32) | json.len() as u64))
}

/// Gibt die Eingabe als Text zurück, `"` wird zu `'`.
fn echo() -> String {
    module(
        r#"(data (i32.const 16) "{\"text\":\"") (data (i32.const 32) "\"}")"#,
        "(local $i i32) (local $c i32)
        (memory.copy (i32.const 1048576) (i32.const 16) (i32.const 9))
        (block $done (loop $next
          (br_if $done (i32.ge_u (local.get $i) (local.get $n)))
          (local.set $c (i32.load8_u (i32.add (local.get $p) (local.get $i))))
          (if (i32.eq (local.get $c) (i32.const 34)) (then (local.set $c (i32.const 39))))
          (i32.store8 (i32.add (i32.const 1048585) (local.get $i)) (local.get $c))
          (local.set $i (i32.add (local.get $i) (i32.const 1)))
          (br $next)))
        (memory.copy (i32.add (i32.const 1048585) (local.get $n)) (i32.const 32) (i32.const 2))
        (i64.or (i64.shl (i64.const 1048576) (i64.const 32)) (i64.extend_i32_u (i32.add (local.get $n) (i32.const 11))))",
    )
}

#[test]
fn proposals_are_shown_first_and_applied_through_history() {
    let mut f = Fx::new();
    let k = f.family();
    f.s.set_field(U, "person", k.anton, "birth_date", "", "12.3.1890").unwrap();
    let start = f.rows();
    install(
        &f,
        RELATIVES,
        &answer(&format!(
            r#"{{"text":"zwei Vorschläge","proposals":[{{"person":{a},"field":"birth_place","old":"","new":"Musterstadt"}},{{"person":{a},"field":"birth_date","old":"1890-03-12","new":"1890-03-13"}}]}}"#,
            a = k.anton
        )),
    );
    let digest = f.s.content_digest().unwrap();
    let out = run(&f).unwrap();
    assert_eq!((out.text.as_str(), out.proposals.len()), ("zwei Vorschläge", 2));
    assert_eq!(f.s.content_digest().unwrap(), digest, "Ausführen speichert nichts");
    plugin::apply(&mut f.s, U, "probe", &out.proposals).unwrap();
    let p = f.s.person(k.anton).unwrap();
    assert_eq!((&p["birth_place"], &p["birth_date"]), (&"Musterstadt".into(), &"1890-03-13".into()));
    let h = f.s.history(Some(k.anton), 2).unwrap();
    assert!(h.iter().all(|h| h.action == "Erweiterung probe" && h.user == U && h.set_id == f.last_set()));
    f.s.revert(U, f.last_set()).unwrap();
    assert_eq!(f.rows(), start);
}

#[test]
fn stale_or_forbidden_proposal_applies_nothing() {
    let mut f = Fx::new();
    let k = f.family();
    let digest = f.s.content_digest().unwrap();
    let p =
        |field: &str, old: &str| Proposal { person: k.anton, field: field.into(), old: old.into(), new: "neu".into() };
    for bad in [p("city", "veraltet"), p("id", "1"), p("gibt_es_nicht", "")] {
        refused(plugin::apply(&mut f.s, U, "probe", &[p("alias", ""), bad]));
        assert_eq!(f.s.content_digest().unwrap(), digest);
    }
}

#[test]
fn plugin_sees_only_what_it_may() {
    let mut f = Fx::new();
    let k = f.family();
    f.s.set_field(U, "person", k.anton, "birth_place", "", "Musterstadt").unwrap();
    f.s.set_field(U, "person", k.anton, "medical", "", "vertraulich").unwrap();
    install(&f, "[]", &echo());
    let t = run(&f).unwrap().text;
    assert!(t.contains("'persons':[{'id':") && !t.contains("Anton") && !t.contains("couples"), "{t}");
    install(&f, r#"["names"]"#, &echo());
    let t = run(&f).unwrap().text;
    assert!(t.contains("Anton Beispiel") && !t.contains("Musterstadt") && !t.contains("couples"), "{t}");
    install(&f, r#"["relations"]"#, &echo());
    let t = run(&f).unwrap().text;
    assert!(t.contains("'children'") && !t.contains("Anton") && !t.contains("start_date"), "{t}");
    install(&f, RELATIVES, &echo());
    let t = run(&f).unwrap().text;
    assert!(t.contains("Musterstadt") && t.contains("start_date") && !t.contains("vertraulich"), "{t}");
}

#[test]
fn proposals_need_permission() {
    let f = Fx::new();
    install(&f, r#"["names"]"#, &answer(r#"{"proposals":[{"person":1,"field":"name","old":"","new":"x"}]}"#));
    assert!(refused(run(&f)).contains("keine Änderungen vorschlagen"));
}

#[test]
fn endless_loops_are_stopped() {
    let f = Fx::new();
    install(&f, "[]", &module("", "(loop $x (br $x)) (i64.const 0)"));
    refused(run(&f));
    install(&f, "[]", &module("(func $s (loop $x (br $x))) (start $s)", "(i64.const 0)"));
    refused(run(&f));
}

#[test]
fn modules_with_imports_are_refused() {
    let f = Fx::new();
    let m = answer("{}").replacen(
        "(module",
        r#"(module (import "wasi_snapshot_preview1" "fd_write" (func (param i32 i32 i32 i32) (result i32)))"#,
        1,
    );
    install(&f, "[]", &m);
    refused(run(&f));
}

#[test]
fn bad_output_is_refused() {
    let f = Fx::new();
    let ret = |ptr: u64, len: u64| module("", &format!("(i64.const {})", ((ptr << 32) | len) as i64));
    for m in [
        ret(0, 33 << 20), // größer als erlaubt
        ret(0, 0xffff_ffff),
        ret(32 << 16, 1), // hinter dem Speicher
        ret(0xffff_fff0, 100),
        ret(0, 0), // kein JSON
        answer("kein JSON"),
        answer(r#"{"text":"x","sql":"DROP TABLE person"}"#),
        module("", "unreachable"),
    ] {
        install(&f, "[]", &m);
        refused(run(&f));
    }
}

#[test]
fn memory_and_tables_are_limited() {
    let f = Fx::new();
    install(&f, "[]", &answer("{}").replace("\"memory\") 32", "\"memory\") 5000"));
    refused(run(&f));
    install(&f, "[]", &answer("{}").replacen("(module", "(module (table 20000000 funcref)", 1));
    refused(run(&f));
}

#[test]
fn incomplete_or_unknown_plugins() {
    let f = Fx::new();
    let dir = f.dir.path().join("plugins");
    assert!(plugin::list(&dir).unwrap().is_empty());
    install(&f, "[]", "(module)");
    refused(run(&f));
    refused(plugin::run(&f.s, &dir, "../plugins/probe"));
    install(&f, r#"["alles"]"#, &answer("{}"));
    assert!(plugin::list(&dir).unwrap().is_empty(), "unbekannte Berechtigung");
    std::fs::write(dir.join("Notiz.txt"), "x").unwrap();
    install(&f, "[]", &answer("{}"));
    assert_eq!(plugin::list(&dir).unwrap().len(), 1);
    run(&f).unwrap();
}
