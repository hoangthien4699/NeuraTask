#!/bin/sh
set -eu
export PATH="$HOME/.cargo/bin:$PATH"
sign_identity=${NEURATASK_CODESIGN_IDENTITY:-}
local_identity="$HOME/Library/Application Support/TaskBotTHS/macos-signing-identity"
if [ -z "$sign_identity" ] && [ -f "$local_identity" ]; then
    IFS= read -r sign_identity < "$local_identity"
    case "$sign_identity" in
        *[!0123456789ABCDEFabcdef]*|'')
            printf '%s\n' "Invalid NeuraTask signing fingerprint in $local_identity" >&2
            exit 1
            ;;
    esac
    if [ "${#sign_identity}" -ne 40 ] || ! security find-identity -p codesigning | grep -Fq "$sign_identity"; then
        printf '%s\n' "The configured NeuraTask signing identity is missing from Keychain." >&2
        exit 1
    fi
    set -- --timestamp=none
else
    set --
fi
sign_identity=${sign_identity:--}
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
codesign --force --sign "$sign_identity" "$@" "NeuraTask.app"
codesign --verify --strict "NeuraTask.app"
