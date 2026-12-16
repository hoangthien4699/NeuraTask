#!/bin/sh
set -eu
export PATH="$HOME/.cargo/bin:$PATH"
cargo build --release --features gpu --locked --offline
app="NeuraTask.app/Contents"
mkdir -p "$app/MacOS" "$app/Resources"
cp vendor/SwiftTerm/LICENSE "$app/Resources/SwiftTerm-LICENSE.txt"
cp assets/fonts/OFL.txt "$app/Resources/BeVietnamPro-OFL.txt"
cp assets/NeuraTask.icns "$app/Resources/"
cp target/release/NeuraTask "$app/MacOS/NeuraTask.next"
mv -f "$app/MacOS/NeuraTask.next" "$app/MacOS/NeuraTask"
cat > "$app/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>local.ths.NeuraTask</string>
<key>CFBundleIconFile</key><string>NeuraTask.icns</string>
<key>CFBundleName</key><string>NeuraTask</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleExecutable</key><string>NeuraTask</string>
<key>CFBundleShortVersionString</key><string>0.13.0</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
codesign --force --sign - "NeuraTask.app"
codesign --verify "NeuraTask.app"
