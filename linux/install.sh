#!/usr/bin/env bash
# Build Excalibur in release mode and install it for the current user:
#   app      -> ~/.local/opt/excalibur (binary + CEF runtime, debug symbols stripped)
#   launcher -> ~/.local/share/applications/excalibur.desktop (+ a copy on the desktop)
#   icon     -> ~/.local/share/icons/hicolor/512x512/apps/excalibur.png
# Usage: linux/install.sh [--no-build] [--uninstall]
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
PREFIX="${PREFIX:-$HOME/.local/opt/excalibur}"
APPS="$HOME/.local/share/applications"
ICON_DIR="$HOME/.local/share/icons/hicolor/512x512/apps"
DESKTOP_DIR="$(xdg-user-dir DESKTOP 2>/dev/null || echo "$HOME/Desktop")"
RELEASE="${CARGO_TARGET_DIR:-$ROOT/target}/release"
RUNTIME=(excalibur libcef.so libvk_swiftshader.so libvulkan.so.1 vk_swiftshader_icd.json
         chrome_100_percent.pak chrome_200_percent.pak resources.pak icudtl.dat
         v8_context_snapshot.bin)

if [[ "${1:-}" == "--uninstall" ]]; then
    rm -rf "$PREFIX" "$APPS/excalibur.desktop" "$DESKTOP_DIR/excalibur.desktop" "$ICON_DIR/excalibur.png"
    echo "Removed Excalibur (your history and settings in ~/.local/share/excalibur are kept)."
    exit 0
fi

if [[ "${1:-}" != "--no-build" ]]; then
    cargo build --release --manifest-path "$ROOT/Cargo.toml" -p excalibur-app
fi
if [[ ! -f "$RELEASE/libcef.so" ]]; then
    # cef-dll-sys copies the CEF runtime when its build script runs; one more pass fixes a miss.
    touch "$ROOT/crates/excalibur-app/build.rs"
    cargo build --release --manifest-path "$ROOT/Cargo.toml" -p excalibur-app
fi

staging="$PREFIX.new"
rm -rf "$staging"
mkdir -p "$staging"
for f in "${RUNTIME[@]}"; do cp -a "$RELEASE/$f" "$staging/"; done
mkdir -p "$staging/locales"
cp -a "$RELEASE/locales/en-US.pak" "$staging/locales/"   # English only
strip --strip-unneeded "$staging/libcef.so" "$staging/excalibur"
rm -rf "$PREFIX"
mv "$staging" "$PREFIX"

mkdir -p "$APPS" "$ICON_DIR"
cp "$ROOT/crates/excalibur-app/assets/logo.png" "$ICON_DIR/excalibur.png"
sed "s|@PREFIX@|$PREFIX|g" "$ROOT/linux/excalibur.desktop" > "$APPS/excalibur.desktop"
if [[ -d "$DESKTOP_DIR" ]]; then
    install -m 755 "$APPS/excalibur.desktop" "$DESKTOP_DIR/excalibur.desktop"
    # Xfce asks before running an unknown launcher unless its checksum is recorded.
    gio set "$DESKTOP_DIR/excalibur.desktop" metadata::xfce-exe-checksum \
        "$(sha256sum "$DESKTOP_DIR/excalibur.desktop" | cut -d' ' -f1)" 2>/dev/null || true
fi
gtk-update-icon-cache -f -t "$HOME/.local/share/icons/hicolor" 2>/dev/null || true
update-desktop-database "$APPS" 2>/dev/null || true

echo "Installed to $PREFIX ($(du -sh "$PREFIX" | cut -f1))."
