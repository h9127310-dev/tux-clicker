#!/bin/sh
# Needs: cargo-zigbuild, ziglang, and appimagetool (APPIMAGETOOL=/path/to/it).
# Builds against glibc 2.28 so the result also runs on older distros.
set -eu
cd "$(dirname "$0")/.."
cargo zigbuild --release --locked --target x86_64-unknown-linux-gnu.2.28
rm -rf target/AppDir
mkdir -p target/AppDir/usr/bin target/AppDir/usr/share/doc/tux-clicker
cp target/x86_64-unknown-linux-gnu/release/tux-clicker target/AppDir/usr/bin/
cp packaging/tux-clicker.desktop packaging/tux-clicker.png target/AppDir/
cp LICENSE THIRD_PARTY_NOTICES.txt target/AppDir/usr/share/doc/tux-clicker/
ln -s usr/bin/tux-clicker target/AppDir/AppRun
ARCH=x86_64 "${APPIMAGETOOL:-appimagetool}" --appimage-extract-and-run target/AppDir target/TuxClicker-x86_64.AppImage
