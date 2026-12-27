#!/bin/sh
# Butuh: rustup, zig + cargo-zigbuild, dan appimagetool (atau set APPIMAGETOOL=...).
set -eu
cd "$(dirname "$0")/.."
target=x86_64-unknown-linux-gnu
cargo zigbuild --release --target "$target.2.31"
app=target/Lentera.AppDir
rm -rf "$app"
install -Dm755 "target/$target/release/lentera" "$app/usr/bin/lentera"
install -m644 packaging/lentera.desktop packaging/lentera.png "$app/"
ln -s usr/bin/lentera "$app/AppRun"
mkdir -p dist
ARCH=x86_64 "${APPIMAGETOOL:-appimagetool}" "$app" dist/Lentera-x86_64.AppImage
