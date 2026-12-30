# Familienstammbaum

**Der Klassiker von Brøderbund, neu gebaut für heutige Macs und Windows-Rechner.**

[![Neueste Ausgabe](https://img.shields.io/github/v/release/Currywurst/familienstammbaum?label=Ausgabe)](https://github.com/Currywurst/familienstammbaum/releases/latest)
[![Tests](https://github.com/Currywurst/familienstammbaum/actions/workflows/pruefen.yml/badge.svg)](https://github.com/Currywurst/familienstammbaum/actions/workflows/pruefen.yml)

![Familienseite mit Eltern, Heirat und Kindern, rechts die Reiter zu den Nachbarfamilien](docs/bilder/familie.png)

1996 brachte Brøderbund den amerikanischen *Family Tree Maker* als „Familienstammbaum“ auf Deutsch heraus. Es ist ein 16-Bit-Programm aus der Zeit von Windows 3.1 und startet auf einem heutigen 64-Bit-Windows nicht mehr. Wer seine Familie damals darin erfasst hat, kommt an die Daten kaum noch heran.

Dieses Projekt baut es nach: dieselbe Familienseite mit den Reitern am Rand, dieselbe Symbolleiste, dieselben Tafeln. Deine alte `.FTW`-Datei liest es direkt ein.

## Herunterladen

**[Neueste Ausgabe für Mac und Windows](https://github.com/Currywurst/familienstammbaum/releases/latest)**

| System | Datei | Erster Start |
|---|---|---|
| Windows 10 und 11 | `…_x64-setup.exe` | Bei „Der Computer wurde durch Windows geschützt“ auf „Weitere Informationen“, dann „Trotzdem ausführen“ |
| Mac ab macOS 11, Apple und Intel | `…_universal.dmg` | Programm in den Ordner „Programme“ ziehen und öffnen. Danach unter Systemeinstellungen, „Datenschutz & Sicherheit“ auf „Dennoch öffnen“ |

Die Warnungen erscheinen, weil das Programm kein gekauftes Zertifikat hat. Neue Ausgaben meldet es beim Start selbst und installiert sie auf Wunsch.

### Windows: Installation mit einem Befehl

Blockiert die „Intelligente App-Steuerung“ von Windows 11 das Programm, hilft dieser Befehl. Startmenü öffnen, „PowerShell“ eintippen, öffnen, Zeile einfügen und Eingabetaste drücken:

```powershell
irm https://raw.githubusercontent.com/Currywurst/familienstammbaum/main/windows/installieren.ps1 | iex
```

Oder ohne PowerShell vorher zu öffnen: Windows-Taste + R drücken, diese Zeile einfügen und Eingabetaste drücken:

```text
powershell -NoExit -Command "irm https://raw.githubusercontent.com/Currywurst/familienstammbaum/main/windows/installieren.ps1 | iex"
```

Beide Zeilen führen das Skript direkt von GitHub aus und holen immer die neueste Ausgabe, auch für spätere Updates.

Ist die App-Steuerung an, öffnet das [Skript](windows/installieren.ps1) die passende Einstellung. Ausschalten musst du sie selbst. Danach lädt es die neueste Ausgabe, prüft sie und startet die Installation. Administratorrechte braucht es nicht.

Ohne App-Steuerung sperrt Windows auch andere unbekannte Programme nicht mehr von vornherein. Der Virenschutz läuft weiter. Ausnahmen für einzelne Programme [bietet Windows nicht](https://support.microsoft.com/de-de/windows/smart-app-control-frequently-asked-questions-285ea03d-fa88-4d56-882e-6698afdb7003).

## Alte Daten übernehmen

1. Programm starten und „Alte Familiendatei übernehmen...“ wählen.
2. Die alte Datei (`.FTW`) oder ihre Sicherung (`.FBK`) auswählen.
3. Speicherort für die neue Familiendatei festlegen.

Die alte Datei wird nur gelesen und nie verändert. Nach der Übernahme zeigt das Programm Stellen, die du dir ansehen solltest. Geprüft ist das bisher mit einer großen Familiendatei der deutschen Version 1.0 von 1996. Aus anderen Stammbaumprogrammen kommen die Daten als GEDCOM.

## Was es kann

### Der gezeichnete Stammbaum

Der Knopf „Baum“ zeichnet deine ganze Familie als Baum mit Stamm, Ästen und Blättern. Ein Klick auf einen Namen öffnet die Familienseite. Drucken geht auf einem Blatt, als Poster oder auf mehreren Blättern zum Zusammenkleben. Personen, deren Notiz mit „Kirchenbuch: neu“ beginnt, erscheinen in Blau.

### Tafeln, Listen und Kalender

Ahnen- und Nachkommentafeln, Verwandtschaft, Familienblätter, Listen, Etiketten, Kalender und Sammelalbum.

![Nachkommentafel über fünf Generationen](docs/bilder/nachkommen.png)

### Drucken wie früher

In der Vorschau stellst du Inhalt, Aufbau, Rahmen und Größe ein und siehst sofort, wie sich die Tafel auf die Seiten verteilt.

![Druckvorschau einer Ahnentafel mit den Einstellungen links](docs/bilder/vorschau.png)

<details>
<summary>Kalender mit Geburts- und Hochzeitstagen ansehen</summary>

![Kalenderblatt mit Geburts- und Hochzeitstagen](docs/bilder/kalender.png)

</details>

### Neu: Fragen an die KI

„Wer hatte die meisten Söhne?“, „Welche Vornamen kommen am häufigsten vor?“, „Bei wem fehlen die Eltern?“ Auf Wunsch beantwortet ein KI-Programm wie Claude solche Fragen zu deiner Familiendatei. Einschalten unter „Voreinst.“, „KI-Anbindung...“, dort auf „Verbinden...“.

Die KI kann nur lesen. Lebende Personen und Notizen bleiben verborgen, bis du sie eigens freigibst. Was die KI liest, geht an ihren Anbieter. Mehr dazu unter [Datenschutz](docs/DATENSCHUTZ.md).

### Neu: Verlauf und geprüfte Sicherungen

Das Programm hält fest, wer wann was geändert hat, und Änderungen lassen sich einzeln zurücksetzen. Sicherungen entstehen von selbst. Jede wird nach dem Schreiben geöffnet und mit der Familiendatei verglichen.

![Verlauf einer Person mit altem und neuem Wert](docs/bilder/verlauf.png)

### Deine Daten bleiben bei dir

Kein Konto, keine Cloud. Die Familiendatei liegt auf deinem Rechner. Ins Internet geht das Programm nur für die Suche nach neuen Ausgaben, und die lässt sich abschalten. Einzelheiten stehen unter [Datenschutz](docs/DATENSCHUTZ.md).

*Alle Personen auf den Bildern sind erfunden.*

## Was fehlt

World Family Tree, FamilyFinder, Family Archive und die Internetseiten des Herstellers. Diese Dienste gibt es nicht mehr.

## Das Original

*Family Tree Maker* erschien 1989 für DOS, entwickelt von Kenneth Hess und seiner Firma Banner Blue Software. 1995 kaufte Brøderbund das Unternehmen ([Wikipedia](https://en.wikipedia.org/wiki/Family_Tree_Maker)). Die deutsche Fassung „Familienstammbaum“, Version 1.0, trägt im Programm das Datum 27. Juni 1996.

Dieses Projekt ist neu geschrieben, in Rust und JavaScript. Es enthält keinen Programmcode und keine Bilder des Originals. Es ist kein Produkt von Brøderbund oder den heutigen Inhabern von Family Tree Maker und nicht mit ihnen verbunden. Die Namen gehören ihren jeweiligen Inhabern.

## Mitentwickeln

Aufbau, Tests, Ausgaben und Erweiterungen stehen in [docs/ENTWICKLUNG.md](docs/ENTWICKLUNG.md). Fehler und Wünsche gern unter [Issues](https://github.com/Currywurst/familienstammbaum/issues).

## Lizenz

[MIT](LICENSE): Du darfst das Programm kostenlos nutzen, ändern und weitergeben. Die Lizenz gilt für den Code dieses Projekts, nicht für das Original und seine Namen.
