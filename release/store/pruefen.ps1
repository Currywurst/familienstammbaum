# Installiert eine selbst signierte Kopie des Store-Pakets und bedient sie. Nur für Wegwerf-Rechner: Das Testzertifikat gilt danach als vertrauenswürdig.
param([string]$Ziel = 'store')
$ErrorActionPreference = 'Stop'
if (-not $env:GITHUB_ACTIONS) { throw 'Nur auf dem Prüfrechner von GitHub ausführen' }
$sdk = Get-ChildItem 'C:/Program Files (x86)/Windows Kits/10/bin/10.*/x64/signtool.exe' | Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1 | ForEach-Object DirectoryName
$paket = (Get-ChildItem "$Ziel/*.msix" | Select-Object -First 1).FullName
$test = "$env:RUNNER_TEMP/test.msix"
Copy-Item $paket $test -Force
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [System.IO.Compression.ZipFile]::OpenRead($paket)
$leser = New-Object System.IO.StreamReader ($zip.GetEntry('AppxManifest.xml').Open())
$manifest = [xml]$leser.ReadToEnd(); $leser.Dispose(); $zip.Dispose()
$id = $manifest.Package.Identity
$cert = New-SelfSignedCertificate -Type Custom -Subject $id.Publisher -KeyUsage DigitalSignature -CertStoreLocation Cert:/CurrentUser/My -TextExtension '2.5.29.37={text}1.3.6.1.5.5.7.3.3', '2.5.29.19={text}'
Export-Certificate -Cert $cert -FilePath "$env:RUNNER_TEMP/test.cer" | Out-Null
Import-Certificate "$env:RUNNER_TEMP/test.cer" -CertStoreLocation Cert:/LocalMachine/TrustedPeople | Out-Null
& "$sdk/signtool.exe" sign /fd SHA256 /sha1 $cert.Thumbprint $test
if ($LASTEXITCODE) { throw 'signtool' }
powershell.exe -NoProfile -Command "`$ErrorActionPreference='Stop'; Add-AppxPackage '$test'; Get-AppxPackage '$($id.Name)' | Format-List Name, Version, PackageFamilyName, InstallLocation"
if ($LASTEXITCODE) { throw 'Paket wurde nicht installiert' }

# Ein Ordner wie beim Anwender: in „Dokumente“, mit Umlaut und Leerzeichen.
$ordner = Join-Path ([Environment]::GetFolderPath('MyDocuments')) 'Familie Müller'
New-Item $ordner -ItemType Directory -Force | Out-Null
$datei = "$ordner/Muster.stammbaum"
Copy-Item crates/core/tests/data/fassung2.stammbaum $datei
$vorher = (Get-FileHash $datei).Hash
foreach ($h in 'HKCU:', 'HKLM:') {
  $k = "$h/Software/Policies/Microsoft/Edge/WebView2/AdditionalBrowserArguments"
  New-Item $k -Force | Out-Null
  Set-ItemProperty $k 'stammbaum-app.exe' '--remote-debugging-port=9333'
}
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = '--remote-debugging-port=9333'
Start-Process "$env:LOCALAPPDATA/Microsoft/WindowsApps/familienstammbaum.exe" -ArgumentList "`"$datei`""
Start-Sleep 20
$p = Get-Process stammbaum-app -ErrorAction Ignore
if (-not $p) { throw 'Programm läuft nicht' }
"Programm: $($p.Path)"
if ($p.Path -notlike '*WindowsApps*') { throw 'Es läuft nicht die Fassung aus dem Paket' }
node release/bedienen.js 9333
$fehler = $LASTEXITCODE
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$bild = New-Object System.Drawing.Bitmap $b.Width, $b.Height
[System.Drawing.Graphics]::FromImage($bild).CopyFromScreen(0, 0, 0, 0, $bild.Size)
$bild.Save("$PWD/store.png")
if ($fehler) { throw 'Bedienung fehlgeschlagen' }
$p.CloseMainWindow() | Out-Null
if (-not $p.WaitForExit(20000)) { throw 'Programm schließt nicht' }
# Datei und Sicherungen müssen wirklich in „Dokumente“ liegen, nicht in einem Schattenordner des Pakets.
if ((Get-FileHash $datei).Hash -eq $vorher) { throw 'Die Familiendatei wurde nicht geändert' }
$sicher = @(Get-ChildItem "$ordner/Sicherungen/Muster/*.stammbaum")
"Sicherungen: $($sicher.Count)"
if ($sicher.Count -lt 2) { throw 'Sicherungen fehlen' }
foreach ($f in @($datei) + $sicher.FullName) { cargo run -q --release -p stammbaum-cli -- pruefen $f; if ($LASTEXITCODE) { throw "Beschädigt: $f" } }

# Deinstallieren darf die Familiendatei nicht anrühren.
$h = (Get-FileHash $datei).Hash
powershell.exe -NoProfile -Command "Get-AppxPackage '$($id.Name)' | Remove-AppxPackage"
if ((Get-FileHash $datei).Hash -ne $h -or @(Get-ChildItem "$ordner/Sicherungen/Muster/*.stammbaum").Count -ne $sicher.Count) { throw 'Deinstallieren hat Familiendaten verändert' }
'Store-Paket: alles in Ordnung'
