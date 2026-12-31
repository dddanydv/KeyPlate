#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TAURI_DIR="$ROOT_DIR/apps/keyplate-ui/src-tauri"
OS="$(uname -s)"
ARCH="$(uname -m)"

case "$OS:$ARCH" in
  Darwin:arm64)
    PDFIUM_PKG="pdfium-mac-arm64.tgz"
    PDFIUM_LIB="libpdfium.dylib"
    ;;
  Darwin:x86_64)
    PDFIUM_PKG="pdfium-mac-x64.tgz"
    PDFIUM_LIB="libpdfium.dylib"
    ;;
  Linux:x86_64)
    PDFIUM_PKG="pdfium-linux-x64.tgz"
    PDFIUM_LIB="libpdfium.so"
    ;;
  Linux:aarch64|Linux:arm64)
    PDFIUM_PKG="pdfium-linux-arm64.tgz"
    PDFIUM_LIB="libpdfium.so"
    ;;
  *)
    echo "Piattaforma non supportata automaticamente: $OS $ARCH" >&2
    exit 1
    ;;
esac

if [ ! -f "$TAURI_DIR/$PDFIUM_LIB" ]; then
  echo "Scarico $PDFIUM_LIB ($PDFIUM_PKG)..."
  TMP_DIR="$(mktemp -d)"
  trap 'rm -rf "$TMP_DIR"' EXIT
  curl -fsSL "https://github.com/bblanchon/pdfium-binaries/releases/latest/download/$PDFIUM_PKG" -o "$TMP_DIR/pdfium.tgz"
  tar -xzf "$TMP_DIR/pdfium.tgz" -C "$TMP_DIR" "lib/$PDFIUM_LIB"
  cp "$TMP_DIR/lib/$PDFIUM_LIB" "$TAURI_DIR/$PDFIUM_LIB"
fi

echo "Compilo keyplate-spooler (release)..."
cd "$ROOT_DIR"
cargo build --release -p keyplate-spooler

echo "Compilo installer Keyplate UI..."
cd "$ROOT_DIR/apps/keyplate-ui"
npm ci
npm run tauri build

echo "Build completata. Artefatti in: $ROOT_DIR/target/release/bundle/"