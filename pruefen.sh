#!/bin/sh
# Alle Prüfungen vor jeder Weitergabe. Bricht beim ersten Fehler ab.
set -eu
cd "$(dirname "$0")"
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --no-fail-fast
for f in ui/*.js; do node --check "$f"; done
node --test tests-ui/*.test.js
if command -v cargo-audit >/dev/null; then cargo audit; else echo "Hinweis: cargo-audit fehlt, Abhängigkeiten nicht auf Lücken geprüft."; fi
# Vergleich mit einer echten alten Datei, nur auf Wunsch: ALT=/pfad/FAMILIE.FTW ./pruefen.sh
if [ -n "${ALT:-}" ]; then
  vorher=$(shasum -a 256 < "$ALT")
  ordner=$(mktemp -d)
  trap 'rm -rf "$ordner"' EXIT
  cargo run -q -p stammbaum-cli -- uebernehmen "$ALT" "$ordner/probe.stammbaum" | head -2
  cargo run -q -p stammbaum-cli -- pruefen "$ordner/probe.stammbaum"
  [ "$vorher" = "$(shasum -a 256 < "$ALT")" ] || { echo "FEHLER: alte Datei wurde verändert"; exit 1; }
fi
echo "Alle Prüfungen bestanden."
