#!/usr/bin/env bash
# Install GammaLocal as a desktop app for the current user:
#   - copies the binary to ~/.local/bin/gammalocal-app
#   - installs the SVG icon and .desktop launcher
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")"

PREFIX="${HOME}/.local"
BIN_DIR="$PREFIX/bin"
APP_DIR="$PREFIX/share/applications"
ICON_DIR="$PREFIX/share/icons/hicolor/scalable/apps"
mkdir -p "$BIN_DIR" "$APP_DIR" "$ICON_DIR"

if [[ ! -x target/release/gammalocal-app ]]; then
  echo "Building release binary (this takes a few minutes the first time)…"
  cargo build --release --bin gammalocal-app
fi

install -m 755 target/release/gammalocal-app "$BIN_DIR/gammalocal-app"
install -m 644 assets/gammalocal.svg "$ICON_DIR/gammalocal.svg"
install -m 644 assets/gammalocal.desktop "$APP_DIR/gammalocal.desktop"
install -m 644 assets/gammalocal-kill.desktop "$APP_DIR/gammalocal-kill.desktop"

# Desktop-shortcut kill switch for users who launch from the desktop.
if [[ -d "$HOME/Desktop" ]]; then
  install -m 755 assets/gammalocal-kill.desktop "$HOME/Desktop/Stop GammaLocal.desktop"
fi

if ! printf '%s' "$PATH" | tr ':' '\n' | grep -qx "$BIN_DIR"; then
  echo "NOTE: add $BIN_DIR to your PATH:"
  echo "  echo 'export PATH=\"\$HOME/.local/bin:\$PATH\"' >> ~/.bashrc"
fi

echo "Installed GammaLocal."
echo "Launch it from your application menu, or run: gammalocal-app"
echo "Kill switch: 'Stop GammaLocal' desktop icon (stops app + local AI only)"
