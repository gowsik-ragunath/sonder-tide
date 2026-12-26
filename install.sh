#!/usr/bin/env bash
# One-click Sonder Tide installer for Linux x86_64.
# Downloads the latest release AppImage + pinned helper tools from GitHub
# Releases, extracts them into ~/.local/share, and creates the menu launcher.
set -euo pipefail

REPO="${SONDER_TIDE_REPO:-gowsik-ragunath/sonder-tide}"
BASE="${SONDER_TIDE_RELEASE_BASE:-https://github.com/${REPO}/releases/latest/download}"
DATA_HOME="${XDG_DATA_HOME:-${HOME}/.local/share}"
APP_DIR="${DATA_HOME}/sonder-tide"
APP_DATA="${DATA_HOME}/com.sondertide.app"
BIN_DIR="${HOME}/.local/bin"
APP_TAR="SonderTide-linux-x86_64.tar.xz"
APPIMAGE_NAME="SonderTide-linux-x86_64.AppImage"
TOOLS_NAME="SonderTide-linux-tools-x86_64.tar.xz"

if [[ "$(uname -s)" != "Linux" || "$(uname -m)" != "x86_64" ]]; then
  echo "This installer currently supports Linux x86_64." >&2
  exit 1
fi
for cmd in curl tar sha256sum xz; do
  command -v "${cmd}" >/dev/null 2>&1 || {
    echo "Missing required command: ${cmd}" >&2; exit 1;
  }
done

WORK="$(mktemp -d "${TMPDIR:-/tmp}/sonder-install.XXXXXX")"
trap 'rm -rf "${WORK}"' EXIT
echo "Downloading Sonder Tide from ${BASE}..."
curl -fsSL --retry 3 --connect-timeout 20 -o "${WORK}/SHA256SUMS" "${BASE}/SHA256SUMS"
if curl -fsSL --retry 3 --connect-timeout 20 -o "${WORK}/${APP_TAR}" "${BASE}/${APP_TAR}"; then
  APP_ASSET="${APP_TAR}"
  APP_FORMAT="tar"
else
  echo "No app tarball found; trying AppImage..."
  curl -fsSL --retry 3 --connect-timeout 20 -o "${WORK}/${APPIMAGE_NAME}" "${BASE}/${APPIMAGE_NAME}"
  APP_ASSET="${APPIMAGE_NAME}"
  APP_FORMAT="appimage"
fi
curl -fsSL --retry 3 --connect-timeout 20 -o "${WORK}/${TOOLS_NAME}" "${BASE}/${TOOLS_NAME}"

echo "Verifying downloads..."
for asset in "${APP_ASSET}" "${TOOLS_NAME}"; do
  expected="$(awk -v name="${asset}" '$2 == name { print $1 }' "${WORK}/SHA256SUMS")"
  if [[ -z "${expected}" ]]; then
    echo "Checksum entry missing for ${asset}." >&2
    exit 1
  fi
  actual="$(sha256sum "${WORK}/${asset}" | awk '{print $1}')"
  if [[ "${actual}" != "${expected}" ]]; then
    echo "Checksum mismatch for ${asset}." >&2
    exit 1
  fi
done

echo "Installing app to ${APP_DIR}..."
mkdir -p "${APP_DIR}" "${APP_DATA}" "${BIN_DIR}"
rm -rf "${WORK}/app-extracted"
mkdir -p "${WORK}/app-extracted"
if [[ "${APP_FORMAT}" == "tar" ]]; then
  tar -xJf "${WORK}/${APP_TAR}" -C "${WORK}/app-extracted"
else
  chmod +x "${WORK}/${APPIMAGE_NAME}"
  (cd "${WORK}" && "./${APPIMAGE_NAME}" --appimage-extract >/dev/null)
  mv "${WORK}/squashfs-root/." "${WORK}/app-extracted/"
  rm -rf "${WORK}/squashfs-root"
fi
if [[ ! -f "${WORK}/app-extracted/AppRun" ]]; then
  echo "Downloaded app bundle is missing AppRun." >&2
  exit 1
fi
rm -rf "${APP_DIR}/app.new"
mv "${WORK}/app-extracted" "${APP_DIR}/app.new"
rm -rf "${APP_DIR}/app"
mv "${APP_DIR}/app.new" "${APP_DIR}/app"

# Resolve symlinks to AppRun itself and export APPDIR before the GStreamer
# AppRun hook runs. Without this the hook points at host plugins while loading
# bundled libraries, and launching via ~/.local/bin/sonder-tide fails.
if [[ -f "${APP_DIR}/app/AppRun" ]]; then
  sed -i 's|^this_dir=.*|this_dir="$(dirname "$(readlink -f "$0")")"|' "${APP_DIR}/app/AppRun"
  if ! grep -q '^export APPDIR=' "${APP_DIR}/app/AppRun"; then
    sed -i '/^this_dir=/a export APPDIR="${APPDIR:-$this_dir}"' "${APP_DIR}/app/AppRun"
  fi
fi

echo "Installing helper tools into ${APP_DATA}..."
tar -xJf "${WORK}/${TOOLS_NAME}" -C "${APP_DATA}"
chmod +x "${APP_DATA}/tools/ffmpeg" "${APP_DATA}/tools/ffprobe" "${APP_DATA}/tools/whisper/whisper-cli" 2>/dev/null || true

ln -sfn "${APP_DIR}/app/AppRun" "${BIN_DIR}/sonder-tide"
mkdir -p "${DATA_HOME}/applications" "${DATA_HOME}/icons/hicolor/512x512/apps" "${DATA_HOME}/icons/hicolor/256x256/apps" "${DATA_HOME}/icons/hicolor/128x128/apps"
cp -f "${APP_DIR}/app/com.sondertide.app.png" "${DATA_HOME}/icons/hicolor/512x512/apps/com.sondertide.app.png" 2>/dev/null || true
if [[ -f "${APP_DIR}/app/usr/share/icons/hicolor/256x256/apps/com.sondertide.app.png" ]]; then
  cp -f "${APP_DIR}/app/usr/share/icons/hicolor/256x256/apps/com.sondertide.app.png" "${DATA_HOME}/icons/hicolor/256x256/apps/com.sondertide.app.png"
fi
if [[ -f "${APP_DIR}/app/usr/share/icons/hicolor/128x128/apps/com.sondertide.app.png" ]]; then
  cp -f "${APP_DIR}/app/usr/share/icons/hicolor/128x128/apps/com.sondertide.app.png" "${DATA_HOME}/icons/hicolor/128x128/apps/com.sondertide.app.png"
fi
if [[ ! -s "${DATA_HOME}/icons/hicolor/512x512/apps/com.sondertide.app.png" ]]; then
  cp -f "${APP_DIR}/app/usr/share/icons/hicolor/128x128/apps/sonder-tide.png" "${DATA_HOME}/icons/hicolor/512x512/apps/com.sondertide.app.png" 2>/dev/null || true
fi
cat > "${DATA_HOME}/applications/com.sondertide.app.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Sonder Tide
Comment=Local-first screen, camera, and microphone recorder
Exec=${APP_DIR}/app/AppRun
Icon=com.sondertide.app
Terminal=false
Categories=AudioVideo;Recorder;
StartupNotify=true
StartupWMClass=com.sondertide.app
DESKTOP
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t "${DATA_HOME}/icons/hicolor" 2>/dev/null || true
fi
if command -v kbuildsycoca6 >/dev/null 2>&1; then
  kbuildsycoca6 --noincremental >/dev/null 2>&1 || true
fi
echo
echo "Sonder Tide is installed."
echo "Launch it from your application menu or run: sonder-tide"
