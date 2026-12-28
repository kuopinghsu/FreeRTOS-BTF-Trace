#!/usr/bin/env bash
# Builds btf-viewer for this computer and packs it with the files it needs:
#   target/package/btf-viewer-VERSION-SYSTEM-PROCESSOR.{zip,tar.gz,AppImage}
#
# .github/workflows/rust-packages.yml runs this on every system. The AppImage is
# made where APPIMAGETOOL is set, which is in the container of linux.Dockerfile.
set -euo pipefail
cd "$(dirname "$0")/.."

host=$(rustc -vV | sed -n 's/^host: //p')
case $host in
  x86_64-*) processor=x86_64 ;;
  aarch64-*) processor=arm64 ;;
  *) echo "error: no package for $host" >&2; exit 1 ;;
esac
case $host in
  *-apple-darwin) system=macos ;;
  *-linux-gnu) system=linux ;;
  *-windows-msvc)
    system=windows
    # The C runtime goes into the program: not every Windows has it.
    export RUSTFLAGS="-C target-feature=+crt-static"
    ;;
  *) echo "error: no package for $host" >&2; exit 1 ;;
esac

cargo build --release --locked -p btf-viewer
program=${CARGO_TARGET_DIR:-target}/release/btf-viewer
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml)
name=btf-viewer-$version-$system-$processor
icon=crates/btf-core/src/compare/assets/app_icon_48.svg
out=target/package
files=$out/files
# Nothing of an earlier package may get into this one.
rm -rf target/package/files
mkdir -p "$files"

# What the app looks for beside the program: the Statistics Reference, the trace
# of "Load bundled demo" and the guided demo.
add_files() {
  mkdir -p "$1/tracedata" "$1/builds"
  cp ../LICENSE ../BTFViewer/builds/btf_viewer.hlp "$1"
  cp ../tracedata/example-8cores.btf.gz "$1/tracedata"
  cp ../BTFViewer/builds/demo_8cores.btfw "$1/builds"
}

mac_package() {
  local app=$files/BTFViewer.app
  mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
  cp "$program" "$app/Contents/MacOS"
  sed "s/@VERSION@/$version/" packaging/Info.plist > "$app/Contents/Info.plist"
  # A signature allows only programs in MacOS/, so there are links to the files.
  add_files "$app/Contents/Resources"
  local f
  for f in btf_viewer.hlp tracedata builds; do
    ln -s "../Resources/$f" "$app/Contents/MacOS/$f"
  done

  local set=$files/BTFViewer.iconset size
  mkdir "$set"
  cargo run --release --locked -p btf-viewer --example svg2png -- "$icon" "$files/icon.png" 16 clear
  for size in 16 32 128 256 512; do
    sips -z $size $size "$files/icon.png" --out "$set/icon_${size}x$size.png" > /dev/null
    sips -z $((size * 2)) $((size * 2)) "$files/icon.png" --out "$set/icon_${size}x$size@2x.png" > /dev/null
  done
  iconutil -c icns -o "$app/Contents/Resources/BTFViewer.icns" "$set"

  # Signed by nobody in particular: macOS calls a downloaded app without any
  # signature damaged, and one like this only unverified.
  codesign --force --sign - "$app"
  codesign --verify --deep --strict "$app"
  # Without --norsrc the ZIP gets "._" files, which break the signature when
  # something other than the Finder unpacks it.
  ditto -c -k --norsrc --keepParent "$app" "$out/$name.zip"
}

linux_package() {
  mkdir "$files/$name"
  cp "$program" "$files/$name"
  add_files "$files/$name"
  tar --owner=0 --group=0 --numeric-owner -C "$files" -czf "$out/$name.tar.gz" "$name"
}

appimage() {
  local app=$files/AppDir
  mkdir -p "$app/usr/bin" "$app/usr/lib/x11"
  cp packaging/AppRun packaging/btf-viewer.desktop "$app"
  cp "$icon" "$app/btf-viewer.svg"
  cp "$program" "$app/usr/bin"
  add_files "$app/usr/bin"
  # See AppRun.
  cp -L /usr/lib64/lib{xkbcommon.so.0,xkbcommon-x11.so.0,xcb-xkb.so.1} "$app/usr/lib/x11"
  ARCH=$(uname -m) "$APPIMAGETOOL" --no-appstream --runtime-file "$APPIMAGE_RUNTIME" \
    "$app" "$out/$name.AppImage"
}

windows_package() {
  mkdir "$files/$name"
  cp "$program.exe" "$files/$name"
  add_files "$files/$name"
  # Windows' own tar writes ZIP files, the one of Git Bash does not.
  (cd "$files" && "$SYSTEMROOT/System32/tar.exe" -a -cf "../$name.zip" "$name")
}

case $system in
  macos) mac_package ;;
  windows) windows_package ;;
  linux)
    linux_package
    if [ -n "${APPIMAGETOOL:-}" ]; then appimage; fi
    ;;
esac
ls -l "$out/$name".*
