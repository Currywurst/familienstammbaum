#!/bin/sh
# Baut dist/Familienstammbaum.app (unsigniert, nur für diesen Rechner).
set -eu
cd "$(dirname "$0")"
cargo build --release -p stammbaum-app --features tauri/custom-protocol
ZIEL=dist/Familienstammbaum.app
# Außerhalb von „Dokumente“ bauen: iCloud hängt dort Merkmale an, die das Signieren verhindern.
BAU=$(mktemp -d)
trap 'rm -rf "$BAU"' EXIT
A="$BAU/Familienstammbaum.app"
mkdir -p "$A/Contents/MacOS" "$A/Contents/Resources"
cp target/release/stammbaum-app "$A/Contents/MacOS/"
cp app/icons/icon.icns "$A/Contents/Resources/"
cat > "$A/Contents/Info.plist" <<'P'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Familienstammbaum</string>
<key>CFBundleIdentifier</key><string>de.familienstammbaum.neu</string>
<key>CFBundleExecutable</key><string>stammbaum-app</string>
<key>CFBundleIconFile</key><string>icon</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>VERSION</string>
<key>CFBundleDevelopmentRegion</key><string>de</string>
<key>CFBundleLocalizations</key><array><string>de</string></array>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
P
sed -i '' "s/VERSION/$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)/" "$A/Contents/Info.plist"
xattr -cr "$A"
codesign --force --sign - "$A"
codesign --verify --strict "$A"
mkdir -p dist
rm -rf "$ZIEL"
ditto "$A" "$ZIEL"
echo "$ZIEL"
