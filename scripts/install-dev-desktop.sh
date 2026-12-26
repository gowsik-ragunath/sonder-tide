#!/usr/bin/env bash
# Register the development build with the desktop so Linux taskbars and docks
# can match the window's GTK application id (com.sondertide.app) to the Sonder
# Tide icon and name. Packaged installers ship the same desktop entry.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
APP_ID="com.sondertide.app"
BIN="${SONDER_DEV_BIN:-${ROOT}/target/debug/sonder-tide}"
DATA_HOME="${XDG_DATA_HOME:-${HOME}/.local/share}"
ICON_SOURCE="${ROOT}/src-tauri/icons/icon.png"
DESKTOP_DIR="${DATA_HOME}/applications"
ICON_DIR="${DATA_HOME}/icons/hicolor"

if [[ ! -x "${BIN}" ]]; then
  echo "Development binary not found at ${BIN}." >&2
  echo "Run 'bun run app:dev' once (or set SONDER_DEV_BIN), then rerun this script." >&2
  exit 1
fi

mkdir -p "${DESKTOP_DIR}"
for size in 32 64 128 256; do
  mkdir -p "${ICON_DIR}/${size}x${size}/apps"
done
cp -f "${ROOT}/src-tauri/icons/32x32.png" "${ICON_DIR}/32x32/apps/${APP_ID}.png"
cp -f "${ROOT}/src-tauri/icons/64x64.png" "${ICON_DIR}/64x64/apps/${APP_ID}.png"
cp -f "${ROOT}/src-tauri/icons/128x128.png" "${ICON_DIR}/128x128/apps/${APP_ID}.png"
cp -f "${ROOT}/src-tauri/icons/128x128@2x.png" "${ICON_DIR}/256x256/apps/${APP_ID}.png"

cat > "${DESKTOP_DIR}/${APP_ID}.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Sonder Tide
Comment=Local-first screen, camera, and microphone recorder
Exec=${BIN}
Icon=${APP_ID}
Terminal=false
Categories=AudioVideo;Recorder;
StartupNotify=true
StartupWMClass=${APP_ID}
DESKTOP

if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t "${ICON_DIR}" 2>/dev/null || true
fi
if command -v kbuildsycoca6 >/dev/null 2>&1; then
  kbuildsycoca6 --noincremental >/dev/null 2>&1 || true
elif command -v kbuildsycoca5 >/dev/null 2>&1; then
  kbuildsycoca5 --noincremental >/dev/null 2>&1 || true
fi
echo "Installed ${DESKTOP_DIR}/${APP_ID}.desktop"
