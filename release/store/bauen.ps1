# Baut das Paket für den Microsoft Store (MSIX). Aufruf nach „cargo build --release -p stammbaum-app --features tauri/custom-protocol“.
# Die Kennungen stehen im Partner Center unter „Produktidentität“. Ohne sie entsteht ein Testpaket.
# Der Store signiert selbst, deshalb bleibt das Paket hier unsigniert.
param([string]$Name, [string]$Herausgeber, [string]$Anzeige, [string]$Herausgebername, [string]$Ziel = 'store')
$ErrorActionPreference = 'Stop'
if (-not $Name) { $Name = 'Test.Familienstammbaum' }
if (-not $Herausgeber) { $Herausgeber = 'CN=Familienstammbaum Test' }
if (-not $Anzeige) { $Anzeige = 'Familienstammbaum' }
if (-not $Herausgebername) { $Herausgebername = 'Test' }
$wurzel = Resolve-Path "$PSScriptRoot/../.."
$v = [regex]::Match((Get-Content "$wurzel/Cargo.toml" -Raw), '(?m)^version = "(\d+)\.(\d+)\.(\d+)"').Groups
if (-not $v[1].Success) { throw 'Version nicht gefunden' }
# Der Store verlangt vorn mindestens 1 und hinten 0: 0.1.3 wird zu 1.1.3.0, 1.0.0 zu 1.100.0.0.
$version = '1.{0}.{1}.0' -f ([int]$v[1].Value * 100 + [int]$v[2].Value), $v[3].Value
$sdk = Get-ChildItem 'C:/Program Files (x86)/Windows Kits/10/bin/10.*/x64/makeappx.exe' | Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1 | ForEach-Object DirectoryName
if (-not $sdk) { throw 'Windows SDK fehlt' }
Remove-Item $Ziel -Recurse -Force -ErrorAction Ignore
$inhalt = "$Ziel/inhalt"
New-Item "$inhalt/Assets" -ItemType Directory -Force | Out-Null
Copy-Item "$wurzel/target/release/stammbaum-app.exe" $inhalt
Copy-Item "$wurzel/LICENSE" "$inhalt/LICENSE.txt"
Copy-Item "$wurzel/release/LIZENZEN.txt" $inhalt

Add-Type -AssemblyName System.Drawing
$quelle = [System.Drawing.Image]::FromFile("$wurzel/app/icons/icon.png")
function Bild($datei, $breite, $anteil = 1.0) {
  $b = New-Object System.Drawing.Bitmap $breite, $breite
  $g = [System.Drawing.Graphics]::FromImage($b)
  $g.InterpolationMode = 'HighQualityBicubic'; $g.PixelOffsetMode = 'HighQuality'
  $k = $breite * $anteil; $r = ($breite - $k) / 2
  $g.DrawImage($quelle, [float]$r, [float]$r, [float]$k, [float]$k)
  $g.Dispose(); $b.Save("$((Resolve-Path "$inhalt/Assets").Path)/$datei.png", 'Png'); $b.Dispose()
}
foreach ($s in 100, 200, 400) {
  Bild "StoreLogo.scale-$s" (50 * $s / 100)
  Bild "Square44x44Logo.scale-$s" (44 * $s / 100)
  Bild "Square150x150Logo.scale-$s" (150 * $s / 100) 0.6
}
foreach ($s in 16, 24, 32, 48, 256) { Bild "Square44x44Logo.targetsize-$s" $s; Bild "Square44x44Logo.targetsize-${s}_altform-unplated" $s }
$quelle.Dispose()

$xml = Get-Content "$PSScriptRoot/AppxManifest.xml" -Raw -Encoding utf8
$werte = @{ NAME = $Name; HERAUSGEBER = $Herausgeber; ANZEIGE = $Anzeige; HERAUSGEBERNAME = $Herausgebername; VERSION = $version }
$xml = $xml -replace '(?s)<!--.*?-->\r?\n?', ''
foreach ($k in $werte.Keys) { $xml = $xml.Replace("@$k@", [System.Security.SecurityElement]::Escape($werte[$k])) }
Set-Content "$inhalt/AppxManifest.xml" $xml -Encoding utf8
& "$sdk/makepri.exe" createconfig /cf "$Ziel/priconfig.xml" /dq de-DE /o | Out-Null
if ($LASTEXITCODE) { throw 'makepri createconfig' }
# Ohne diesen Abschnitt legt makepri je Auflösung eigene Dateien an, die nur in Bündeln gelesen werden.
$pri = [xml](Get-Content "$Ziel/priconfig.xml" -Raw)
$pri.resources.RemoveChild($pri.resources.packaging) | Out-Null
$pri.Save("$((Resolve-Path $Ziel).Path)/priconfig.xml")
& "$sdk/makepri.exe" new /pr $inhalt /cf "$Ziel/priconfig.xml" /mn "$inhalt/AppxManifest.xml" /of "$inhalt/resources.pri" /o | Out-Null
if ($LASTEXITCODE) { throw 'makepri new' }
$paket = "$Ziel/Familienstammbaum_$version.msix"
& "$sdk/makeappx.exe" pack /d $inhalt /p $paket /o
if ($LASTEXITCODE) { throw 'makeappx' }
Remove-Item $inhalt, "$Ziel/priconfig.xml" -Recurse -Force
"Paket: $paket ($Name, $Herausgeber)"
