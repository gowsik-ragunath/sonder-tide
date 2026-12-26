#!/usr/bin/env bash
# One-click Sonder Tide installer for Linux x86_64.
# Uses prebuilt GitHub Release assets when available; otherwise builds the app
# from the repository (or downloads the main source archive) and installs it.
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
WORK="$(mktemp -d "${TMPDIR:-/tmp}/sonder-install.XXXXXX")"
trap 'rm -rf "${WORK}"' EXIT

if [[ "$(uname -s)" != "Linux" || "$(uname -m)" != "x86_64" ]]; then
  echo "This installer currently supports Linux x86_64." >&2
  exit 1
fi

for cmd in curl tar sha256sum xz; do
  command -v "${cmd}" >/dev/null 2>&1 || {
    echo "Missing required command: ${cmd}" >&2; exit 1;
  }
done

patch_apprun() {
  local apprun="$1/AppRun"
  [[ -f "${apprun}" ]] || return 0
  sed -i 's|^this_dir=.*|this_dir="$(dirname "$(readlink -f "$0")")"|' "${apprun}"
  if ! grep -q '^export APPDIR=' "${apprun}"; then
    sed -i '/^this_dir=/a export APPDIR="${APPDIR:-$this_dir}"' "${apprun}"
  fi
}

install_launcher() {
  local exec_path="$1"
  mkdir -p "${BIN_DIR}" "${DATA_HOME}/applications" "${DATA_HOME}/icons/hicolor/512x512/apps"
  ln -sfn "${exec_path}" "${BIN_DIR}/sonder-tide"
  cp -f "${APP_ICON_SOURCE}" "${DATA_HOME}/icons/hicolor/512x512/apps/com.sondertide.app.png"
  cat > "${DATA_HOME}/applications/com.sondertide.app.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Sonder Tide
Comment=Local-first screen, camera, and microphone recorder
Exec=${exec_path}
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
}

tools_present() {
  [[ -x "${APP_DATA}/tools/ffmpeg" && -f "${APP_DATA}/tools/whisper/whisper-cli" && -f "${APP_DATA}/models/ggml-base-q5_1.bin" ]]
}

try_install_release() {
  [[ "${SONDER_TIDE_FROM_SOURCE:-0}" != "1" ]] || return 1
  echo "Checking for a prebuilt release at ${BASE}..."
  if ! curl -fsSL --retry 2 --connect-timeout 15 -o "${WORK}/SHA256SUMS" "${BASE}/SHA256SUMS"; then
    echo "No prebuilt release found."
    return 1
  fi
  local asset app_format
  if curl -fsSL --retry 2 --connect-timeout 15 -o "${WORK}/${APP_TAR}" "${BASE}/${APP_TAR}"; then
    asset="${APP_TAR}"; app_format="tar"
  elif curl -fsSL --retry 2 --connect-timeout 15 -o "${WORK}/${APPIMAGE_NAME}" "${BASE}/${APPIMAGE_NAME}"; then
    asset="${APPIMAGE_NAME}"; app_format="appimage"
  else
    echo "Release has no Linux app bundle."
    return 1
  fi
  if ! curl -fsSL --retry 2 --connect-timeout 15 -o "${WORK}/${TOOLS_NAME}" "${BASE}/${TOOLS_NAME}"; then
    echo "Release is missing ${TOOLS_NAME}."
    return 1
  fi

  echo "Verifying downloads..."
  for item in "${asset}" "${TOOLS_NAME}"; do
    local expected actual
    expected="$(awk -v name="${item}" '$2 == name { print $1 }' "${WORK}/SHA256SUMS")"
    if [[ -z "${expected}" ]]; then
      echo "Checksum entry missing for ${item}." >&2
      return 1
    fi
    actual="$(sha256sum "${WORK}/${item}" | awk '{print $1}')"
    if [[ "${actual}" != "${expected}" ]]; then
      echo "Checksum mismatch for ${item}." >&2
      return 1
    fi
  done

  echo "Installing app to ${APP_DIR}..."
  rm -rf "${WORK}/app-extracted"
  mkdir -p "${WORK}/app-extracted"
  if [[ "${app_format}" == "tar" ]]; then
    tar -xJf "${WORK}/${APP_TAR}" -C "${WORK}/app-extracted"
  else
    chmod +x "${WORK}/${APPIMAGE_NAME}"
    (cd "${WORK}" && "./${APPIMAGE_NAME}" --appimage-extract >/dev/null)
    mv "${WORK}/squashfs-root/." "${WORK}/app-extracted/"
    rm -rf "${WORK}/squashfs-root"
  fi
  [[ -f "${WORK}/app-extracted/AppRun" ]] || { echo "App bundle is missing AppRun." >&2; return 1; }
  rm -rf "${APP_DIR}/app.new"
  mkdir -p "${APP_DIR}"
  mv "${WORK}/app-extracted" "${APP_DIR}/app.new"
  rm -rf "${APP_DIR}/app"
  mv "${APP_DIR}/app.new" "${APP_DIR}/app"
  patch_apprun "${APP_DIR}/app"

  mkdir -p "${APP_DATA}"
  echo "Installing helper tools into ${APP_DATA}..."
  tar -xJf "${WORK}/${TOOLS_NAME}" -C "${APP_DATA}"
  chmod +x "${APP_DATA}/tools/ffmpeg" "${APP_DATA}/tools/ffprobe" "${APP_DATA}/tools/whisper/whisper-cli" 2>/dev/null || true

  APP_ICON_SOURCE="${APP_DIR}/app/usr/share/icons/hicolor/512x512/apps/com.sondertide.app.png"
  if [[ ! -f "${APP_ICON_SOURCE}" ]]; then
    APP_ICON_SOURCE="${APP_DIR}/app/com.sondertide.app.png"
  fi
  if [[ ! -f "${APP_ICON_SOURCE}" ]]; then
    APP_ICON_SOURCE="${APP_DIR}/app/usr/share/icons/hicolor/128x128/apps/sonder-tide.png"
  fi
  install_launcher "${APP_DIR}/app/AppRun"
  return 0
}

find_source_root() {
  local script_dir
  script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
  if [[ -f "${script_dir}/src-tauri/tauri.conf.json" ]]; then
    printf '%s\n' "${script_dir}"
    return 0
  fi
  local tarball="${WORK}/source.tar.gz"
  echo "Downloading source from GitHub..."
  curl -fsSL --retry 3 --connect-timeout 20 -o "${tarball}" \
    "https://github.com/${REPO}/archive/refs/heads/main.tar.gz"
  mkdir -p "${WORK}/source"
  tar -xzf "${tarball}" -C "${WORK}/source"
  local root
  root="$(find "${WORK}/source" -maxdepth 1 -mindepth 1 -type d | head -n 1)"
  if [[ -z "${root}" || ! -f "${root}/src-tauri/tauri.conf.json" ]]; then
    echo "Downloaded source archive is missing the project." >&2
    return 1
  fi
  printf '%s\n' "${root}"
}

install_from_source() {
  for cmd in bun cargo rustc; do
    command -v "${cmd}" >/dev/null 2>&1 || {
      echo "Building from source requires ${cmd}. Install the Linux build requirements and retry." >&2
      exit 1;
    }
  done
  local root
  root="$(find_source_root)"
  echo "Building Sonder Tide from source..."
  (cd "${root}" && bun install --frozen-lockfile && bun run tauri build --no-bundle)

  local binary="${root}/target/release/sonder-tide"
  if [[ ! -f "${binary}" ]]; then
    echo "Build finished without producing ${binary}." >&2
    exit 1
  fi

  echo "Installing app to ${APP_DIR}..."
  rm -rf "${APP_DIR}/app"
  mkdir -p "${APP_DIR}/app"
  cp -f "${binary}" "${APP_DIR}/app/sonder-tide"
  chmod +x "${APP_DIR}/app/sonder-tide"

  if ! tools_present; then
    echo "Installing helper tools..."
    mkdir -p "${APP_DATA}"
    bash "${root}/scripts/prepare-release-tools.sh" "${WORK}/tools-build"
    tar -xJf "${WORK}/tools-build/${TOOLS_NAME}" -C "${APP_DATA}"
    chmod +x "${APP_DATA}/tools/ffmpeg" "${APP_DATA}/tools/ffprobe" "${APP_DATA}/tools/whisper/whisper-cli" 2>/dev/null || true
  fi

  APP_ICON_SOURCE="${root}/src-tauri/icons/icon.png"
  install_launcher "${APP_DIR}/app/sonder-tide"
}

if try_install_release; then
  :
else
  install_from_source
fi

echo
echo "Sonder Tide is installed."
echo "Launch it from your application menu or run: sonder-tide"
