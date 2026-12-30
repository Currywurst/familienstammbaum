# Entwicklung

Aufbau, Tests, Ausgaben und Erweiterungen. Zur Übersicht für Anwender: [README](../README.md).

## Aufbau

| Teil | Aufgabe |
|---|---|
| `crates/legacy` | liest die alte Datei, schreibt nie |
| `crates/core` | Familiendatei (SQLite), Historie, Sicherung, Übernahme, Erweiterungen |
| `crates/cli` | Werkzeug `stammbaum`: `uebernehmen`, `pruefen`, `sichern`, `--mcp`, `testserver` |
| `app` | Desktop-Programm (Tauri) |
| `ui` | Oberfläche, ohne Fremdbibliotheken |

```bash
cargo run -p stammbaum-app
```

```bash
./pruefen.sh
```

Mac-Programm bauen (Ergebnis in `dist/`):

```bash
./mac-paket.sh
```

Dateien der Oberfläche, klassische Skripte in einem gemeinsamen Namensraum:

| Datei | Aufgabe |
|---|---|
| `daten.js` | Bestand im Speicher: Verwandtschaft, Namen, Daten, Fehlersuche, Dubletten |
| `druck.js`, `berichte.js` | Tafeln, Listen, Etiketten, Kalender, Album: Berechnung der Seiten, ohne Bildschirm |
| `baum.js` | der gezeichnete Stammbaum: wer an welchem Ast sitzt, Lage der Blätter und Äste |
| `app.js` | Familienseite, Dialoge, Menü, Verlauf, Sicherung |
| `dokumente.js` | Ansichten der Dokumente, Druckvorschau, Inhalt und Format, Stapeldruck |
| `dialoge.js` | Suchen, Fehler, Verbinden, Kopieren, Album, Quellen, Voreinstellungen |

Tests: `crates/*/tests` (Kern), `crates/cli/tests/absturz.rs` (Abschuss mitten im Schreiben), `crates/core/tests/haerte.rs` (zufällige Bedienfolgen, zerstörte Dateien), `tests-ui/` (Berechnung und Bedienung). `bedienung.test.js` steuert einen vorhandenen Chrome ohne Fenster (`CHROME=/pfad`, sonst wird gesucht) und wird ohne Chrome übersprungen. `mac-druck.test.js` druckt jedes Dokument mit der Webansicht des Mac in eine PDF-Datei und prüft Seitenzahl und Inhalt; Chrome druckt anders und hätte leere Blätter nicht bemerkt.

Druckoptionen gelten je Rechner, Feldnamen, Datumsformat, Maße und Titel stehen in der Familiendatei. Der Mac druckt 0,8 statt 0,75 Punkt je Pixel; `--k` in der Vorschau gleicht das aus.

Die Bilder in `ui/bild/` sind eigene Entwürfe und entstehen mit `python3 werkzeuge/symbole.py` (braucht Pillow).

## Ausgaben und Updates

1. Version in `Cargo.toml` erhöhen, `release/notizen.md` schreiben (dieser Text erscheint beim Anwender).
2. Marke `v<Version>` setzen und hochladen. `release.yml` prüft auf Mac und Windows, baut Mac (Apple und Intel) und Windows und legt einen Entwurf unter „Releases“ an.
3. Entwurf testen und veröffentlichen. Erst dann sehen ihn die Programme.

`release.yml` von Hand gestartet liefert nur Testpakete. Nötig im Projekt: Variable `UPDATE_PUBKEY`, Geheimnisse `TAURI_SIGNING_PRIVATE_KEY` und `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. Geht der private Schlüssel verloren, nehmen vorhandene Installationen keine Updates mehr an. Updates brauchen öffentlich abrufbare Releases.

Das Programm fragt beim Start `latest.json` ab (abschaltbar unter Voreinst., Start), prüft die Signatur, sichert die Familiendatei und tauscht erst dann das Programm. Ohne eingetragene Adresse, etwa bei `mac-paket.sh`, ist die Suche aus.

## Microsoft Store

Der Weg über den Store ruht derzeit. `store.yml` baut von Hand gestartet oder bei jedem Hochladen auf den Zweig `store-test` das MSIX-Paket, installiert es auf einem Windows-Rechner von GitHub, bedient es und prüft Familiendatei und Sicherungen. Das Paket ist unsigniert, der Store signiert es selbst. Hochgeladen wird es von Hand im Partner Center.

Die Kennungen von dort („Produktidentität“) stehen als Projektvariablen `STORE_NAME`, `STORE_HERAUSGEBER`, `STORE_ANZEIGE` und `STORE_HERAUSGEBERNAME`. Sie sind nicht geheim. Fehlen sie, entsteht ein Testpaket. Der Store verlangt vorn mindestens eine 1, deshalb wird aus 0.1.3 dort 1.1.3.0.

`release/lizenzen.js` sammelt die Lizenztexte aller Bausteine, sie liegen jedem Paket als `LIZENZEN.txt` bei.

## KI-Anbindung

`crates/core/src/ki.rs` spricht MCP über Ein- und Ausgabe, in der Fassung 2026-07-28 und in den älteren mit `initialize`. Das KI-Programm startet dafür das Programm mit `--mcp <ki.json>`, ohne Fenster. `ki.json` liegt im Datenordner des Programms und hält fest, welche Datei mit welchen Teilen freigegeben ist. Jede Anfrage liest sie neu und baut im Arbeitsspeicher eine bereinigte Kopie; nur darauf laufen die Abfragen.

Neue Felder gehören erst nach Überlegung in `TABELLEN`. Wer noch lebt, schätzt `living`: im Zweifel gilt jemand als lebend.

## Regeln

- Jede Änderung läuft über `Store::edit`. Datenbank-Trigger tragen sie in die Historie ein und lehnen Schreibzugriffe daran vorbei ab.
- Historie, übernommenes Original und Bilddaten sind in der Datei unveränderlich. „Zurücksetzen“ ist ein neuer Eintrag.
- Eine Sicherung zählt erst, wenn sie geöffnet, geprüft und mit der Familiendatei verglichen wurde. Sicherungen liegen neben der Familiendatei im Ordner `Sicherungen`. Für Schutz gegen Plattenausfall muss dieser Ordner zusätzlich auf ein anderes Gerät.
- Die Trigger schützen vor Programmfehlern, nicht vor jemandem, der die Datei absichtlich mit fremden Werkzeugen umbaut. Der Name im Verlauf ist eine Angabe, keine Anmeldung.
- Familiendateien gehören nicht in die Versionsverwaltung (`.gitignore`).

- Rückgängig nimmt jeden eigenen Vorgang zurück, außer der Übernahme, die eine neue Datei füllt.
- Nicht erkannt wird ein gekipptes Bit im Text eines Feldes, solange der Aufbau der Datei stimmt. Bilder und das Original haben Prüfsummen, Sicherungen werden beim Schreiben verglichen.

## Bewusst nicht enthalten

World Family Tree, FamilyFinder, Family Archive, Foto-CD und Internetseiten des Herstellers: Die Dienste gibt es nicht mehr. OLE-Objekte lassen sich aufbewahren, aber nicht in ihrem alten Programm öffnen.

## Erweiterungen

Ordner je Erweiterung mit `plugin.json` und `plugin.wasm`, abgelegt im Datenordner des Programms unter `Erweiterungen/`.

```json
{ "name": "Beispiel", "version": "1.0", "description": "Was sie tut", "permissions": ["names", "dates", "relations", "propose"] }
```

Das Modul darf nichts importieren und exportiert `memory`, `alloc(len: i32) -> i32` und `run(ptr: i32, len: i32) -> i64` (Zeiger in den oberen, Länge in den unteren 32 Bit). Eingabe ist JSON mit den freigegebenen Feldern, Ausgabe:

```json
{ "text": "Bericht", "proposals": [{ "person": 1, "field": "birth_place", "old": "Ulm", "new": "Ulm, Donau" }] }
```

Vorschläge werden erst nach Bestätigung gespeichert und erscheinen im Verlauf unter dem Namen der Erweiterung.
