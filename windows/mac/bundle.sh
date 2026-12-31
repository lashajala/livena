#!/bin/bash
# Makes target/Livena.app and target/Livena.dmg from target/release/Livena. Runs on a Mac.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
app=target/Livena.app
rm -rf "$app" target/dmg target/Livena.dmg
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" target/dmg
cp target/release/Livena "$app/Contents/MacOS/"
sed "s/VERSION/$version/" mac/Info.plist > "$app/Contents/Info.plist"
cp icons/icon.icns licenses.txt ../LICENSE ../NOTICE "$app/Contents/Resources/"
plutil -lint "$app/Contents/Info.plist"
# "-": without a certificate. Apple chips run nothing that is not signed at all.
codesign --force --sign - --identifier ge.livena.desktop "$app"
codesign --verify --strict --verbose=2 "$app"
cp -R "$app" target/dmg/
ln -s /Applications target/dmg/Applications
hdiutil create -quiet -volname Livena -srcfolder target/dmg -format UDZO target/Livena.dmg
ls -l target/Livena.dmg
