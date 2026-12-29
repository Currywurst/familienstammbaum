# Installiert die neueste Ausgabe von Familienstammbaum unter Windows 10 und 11.
#
# Aufruf in PowerShell, ohne Administratorrechte:
#   irm https://raw.githubusercontent.com/Currywurst/familienstammbaum/main/windows/installieren.ps1 | iex
#
# Ablauf:
#   1. Ist die "Intelligente App-Steuerung" an, zeigt das Skript, wo man sie ausschaltet.
#      Es schaltet sie nicht selbst aus und ändert keine Einstellungen von Windows.
#   2. Es lädt das Installationsprogramm von der Ausgabenseite dieses Projekts.
#   3. Es vergleicht die Prüfsumme mit der Angabe von GitHub und startet die Installation.
#
# Nur einfache Befehle verwenden: Bei eingeschalteter App-Steuerung läuft PowerShell eingeschränkt.
# FAMILIENSTAMMBAUM_STILL=1 installiert ohne Fenster (für die Tests).

function Get-AppSteuerung {
    # 0 = aus, 1 = an, 2 = Auswertung (sperrt noch nichts)
    $p = Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\CI\Policy' -ErrorAction SilentlyContinue
    if ($p -and $null -ne $p.VerifiedAndReputablePolicyState) { [int]$p.VerifiedAndReputablePolicyState } else { 0 }
}

function Install-Familienstammbaum {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    Write-Host ''
    Write-Host 'Familienstammbaum installieren' -ForegroundColor Cyan

    if ((Get-AppSteuerung) -eq 1) {
        Write-Host ''
        Write-Host 'Die "Intelligente App-Steuerung" ist an. Sie sperrt Programme ohne gekaufte Signatur,' -ForegroundColor Yellow
        Write-Host 'auch dieses. Ausnahmen für einzelne Programme gibt es nicht.' -ForegroundColor Yellow
        Write-Host ''
        Write-Host 'Ausschalten kannst nur du selbst. Danach sperrt Windows auch andere unbekannte'
        Write-Host 'Programme nicht mehr von vornherein. Der Virenschutz läuft weiter.'
        Write-Host ''
        Write-Host '  1. Gleich öffnet sich "Windows-Sicherheit" mit "App- und Browsersteuerung".'
        Write-Host '  2. "Einstellungen für die intelligente App-Steuerung" anklicken.'
        Write-Host '  3. "Aus" wählen und bestätigen.'
        Write-Host ''
        Write-Host 'Wenn du das nicht möchtest, schließe dieses Fenster einfach.'
        if ($env:FAMILIENSTAMMBAUM_STILL -ne '1') { Start-Process 'windowsdefender://appbrowser' -ErrorAction SilentlyContinue }
        $null = Read-Host 'Erledigt? Dann Eingabetaste drücken'
        if ((Get-AppSteuerung) -eq 1) {
            Write-Host 'Die App-Steuerung ist noch an. Es wurde nichts installiert.' -ForegroundColor Red
            Write-Host 'Hast du sie eben ausgeschaltet, starte den Rechner neu und führe den Befehl noch einmal aus.'
            return
        }
    }

    $ausgabe = Invoke-RestMethod 'https://api.github.com/repos/Currywurst/familienstammbaum/releases/latest' -UseBasicParsing
    $datei = $ausgabe.assets | Where-Object { $_.name -like '*_x64-setup.exe' } | Select-Object -First 1
    if (-not $datei) { throw 'In der neuesten Ausgabe fehlt das Installationsprogramm für Windows.' }
    if ($datei.digest -notlike 'sha256:*') { throw 'GitHub nennt keine Prüfsumme. Es wurde nichts installiert.' }

    $ziel = Join-Path $env:TEMP $datei.name
    Write-Host "Lade $($datei.name) ..."
    Invoke-WebRequest $datei.browser_download_url -OutFile $ziel -UseBasicParsing
    try {
        # Get-FileHash versagt in der eingeschränkten PowerShell, certutil nicht.
        $summe = (certutil.exe -hashfile $ziel SHA256) -replace '\s', '' | Where-Object { $_ -match '^[0-9a-f]{64}$' }
        if ($summe -ne ($datei.digest -replace '^sha256:', '')) {
            throw 'Die Prüfsumme stimmt nicht. Die Datei ist beschädigt oder verändert, es wurde nichts installiert.'
        }
        Write-Host 'Prüfsumme stimmt. Die Installation startet.'
        if ($env:FAMILIENSTAMMBAUM_STILL -eq '1') { $p = Start-Process $ziel -ArgumentList '/S' -Wait -PassThru }
        else { $p = Start-Process $ziel -Wait -PassThru }
        if ($p.ExitCode -ne 0) { throw "Die Installation wurde abgebrochen (Code $($p.ExitCode))." }
        Write-Host 'Fertig. Familienstammbaum steht im Startmenü.' -ForegroundColor Green
    }
    finally { Remove-Item $ziel -Force -ErrorAction SilentlyContinue }
}

try { Install-Familienstammbaum }
catch {
    Write-Host "Nicht installiert: $_" -ForegroundColor Red
    Write-Host 'Von Hand geht es hier: https://github.com/Currywurst/familienstammbaum/releases/latest'
}
