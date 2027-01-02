#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
identity=${HELMR_MACOS_SIGN_IDENTITY:--}
case ${1:-} in
    --dev)
        profile=debug
        cargo build --locked
        (cd ../helmr-core && cargo build --locked)
        ;;
    "")
        profile=release
        cargo build --release --locked
        (cd ../helmr-core && cargo build --release --locked)
        ;;
    *) echo "Usage: $0 [--dev]" >&2; exit 2 ;;
esac
version=$(cargo metadata --locked --no-deps --format-version 1 | plutil -extract packages.0.version raw -)
out="$PWD/target/$profile"
app="$out/Helmr.app"
mkdir -p "$app/Contents/Resources"
cp assets/agents/NOTICE.txt "$app/Contents/Resources/Agent-Icons-NOTICE.txt"
cp assets/Link-Icons-NOTICE.txt "$app/Contents/Resources/"
if [ "$profile" = release ]; then
    ./scripts/remote-cores.sh "$app/Contents/Resources/cores"
fi
tmp=$(mktemp -d "$out/.package.XXXXXXXX")
trap 'rm -rf "$tmp"' EXIT
icon="$app/Contents/Resources/Helmr.icns"
if [ "$profile" = release ] || [ ! -f "$icon" ] || [ assets/mark.txt -nt "$icon" ] || [ scripts/icon.swift -nt "$icon" ]; then
    mkdir "$tmp/Helmr.iconset"
    swift scripts/icon.swift "$tmp/Helmr.iconset"
    cp "$tmp/Helmr.iconset/icon_512x512@2x.png" "$out/Helmr-icon.png"
    cp "$tmp/Helmr.iconset/icon_128x128.png" "$out/Helmr-Dock-preview.png"
    iconutil -c icns "$tmp/Helmr.iconset" -o "$icon"
fi
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Helmr</string>
<key>CFBundleDisplayName</key><string>Helmr</string>
<key>CFBundleIdentifier</key><string>com.numscope.helmr</string>
<key>CFBundleExecutable</key><string>helmr-desktop</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleVersion</key><string>$version</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleIconFile</key><string>Helmr</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
if [ "$profile" = debug ]; then
    plutil -replace CFBundleIdentifier -string com.numscope.helmr.dev "$app/Contents/Info.plist"
fi
mkdir "$tmp/MacOS"
cp "$out/helmr-desktop" "../helmr-core/target/$profile/helmr" "../helmr-core/target/$profile/helmr-core" "$tmp/MacOS/"
sh scripts/macos/sign-helpers.sh "$app" "$tmp/MacOS"
if [ -d "$app/Contents/MacOS" ]; then
    mv "$app/Contents/MacOS" "$tmp/previous"
fi
mv "$tmp/MacOS" "$app/Contents/MacOS"
set -- --force --sign "$identity"
if [ "$profile" = release ]; then
    set -- "$@" --options runtime
fi
codesign "$@" "$app"
codesign --verify --deep --strict "$app"
touch "$app"
echo "$app"
