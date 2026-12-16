#!/bin/sh
set -eu
export PATH="$HOME/.cargo/bin:$PATH"
cargo build --release --features gpu --locked --offline
app="TaskBot THS.app/Contents"
mkdir -p "$app/MacOS" "$app/Resources"
cp vendor/SwiftTerm/LICENSE "$app/Resources/SwiftTerm-LICENSE.txt"
cp assets/fonts/OFL.txt "$app/Resources/BeVietnamPro-OFL.txt"
cp assets/TaskBot.icns "$app/Resources/"
cp target/release/taskbot-ths "$app/MacOS/taskbot-ths.next"
mv -f "$app/MacOS/taskbot-ths.next" "$app/MacOS/taskbot-ths"
cat > "$app/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>local.ths.taskbot</string>
<key>CFBundleIconFile</key><string>TaskBot.icns</string>
<key>CFBundleName</key><string>TaskBot THS</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleExecutable</key><string>taskbot-ths</string>
<key>CFBundleShortVersionString</key><string>0.13.0</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
codesign --force --sign - "TaskBot THS.app"
codesign --verify "TaskBot THS.app"
