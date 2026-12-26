#!/usr/bin/env bash
# Install a pinned whisper.cpp CLI and multilingual base model into .tools/.
# Everything stays inside the project folder and is git-ignored.
#
# Supported without a compiler:
#   - Linux x86_64 (prebuilt b5907, sha256 pinned)
#   - Windows x86_64 (see scripts/setup-whisper.ps1)
# Other macOS/Linux architectures: build whisper.cpp from source into
# .tools/whisper/build/bin/whisper-cli; Sonder Tide discovers that path too.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
WHISPER_RELEASE="b5907"
WHISPER_BIN_URL="https://github.com/ggml-org/whisper.cpp/releases/download/${WHISPER_RELEASE}/whisper-bin-ubuntu-x64.tar.gz"
WHISPER_BIN_SHA="a6199027fe5b4239c84171d2bca4c0ff44ec86a515494d5a39b237b212d429bd"
MODEL_NAME="ggml-base-q5_1.bin"
MODEL_URL="https://huggingface.co/ggerganov/whisper.cpp/resolve/main/${MODEL_NAME}"
MODEL_SHA="422f1ae452ade6f30a004d7e5c6a43195e4433bc370bf23fac9cc591f01a8898"

TOOLS_DIR="${ROOT}/.tools"
WHISPER_DIR="${TOOLS_DIR}/whisper"
WHISPER_BIN_DIR="${WHISPER_DIR}/bin"
MODEL_DIR="${TOOLS_DIR}/models"

sha256_of() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | awk '{print $1}'
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$1" | awk '{print $1}'
  else
    echo "No sha256sum or shasum found; cannot verify downloads." >&2
    exit 1
  fi
}

download_checked() {
  local url="$1" dest="$2" expected="$3" label="$4"
  local tmp="${dest}.download"
  echo "  downloading ${label}..."
  curl -fsSL --retry 3 --connect-timeout 20 -o "${tmp}" "${url}"
  local actual
  actual="$(sha256_of "${tmp}")"
  if [[ "${actual}" != "${expected}" ]]; then
    rm -f "${tmp}"
    echo "Checksum mismatch for ${label}." >&2
    echo "  expected ${expected}" >&2
    echo "  actual   ${actual}" >&2
    exit 1
  fi
  mv -f "${tmp}" "${dest}"
}

echo "Setting up whisper.cpp for Sonder Tide"
echo "  project: ${ROOT}"
mkdir -p "${TOOLS_DIR}" "${MODEL_DIR}"

MODEL_PATH="${MODEL_DIR}/${MODEL_NAME}"
if [[ -f "${MODEL_PATH}" ]] && [[ "$(sha256_of "${MODEL_PATH}")" == "${MODEL_SHA}" ]]; then
  echo "  model ${MODEL_NAME} already installed"
else
  download_checked "${MODEL_URL}" "${MODEL_PATH}" "${MODEL_SHA}" "${MODEL_NAME} (about 57 MB)"
fi

OS="$(uname -s)"
ARCH="$(uname -m)"
BIN_PATH="${WHISPER_BIN_DIR}/whisper-cli"

if [[ -x "${BIN_PATH}" ]]; then
  echo "  whisper-cli already installed at ${BIN_PATH}"
elif [[ "${OS}" == "Linux" && "${ARCH}" == "x86_64" ]]; then
  TMP_DIR="$(mktemp -d "${TMPDIR:-/tmp}/sonder-whisper.XXXXXX")"
  trap 'rm -rf "${TMP_DIR}"' EXIT
  ARCHIVE="${TMP_DIR}/whisper-bin.tar.gz"
  download_checked "${WHISPER_BIN_URL}" "${ARCHIVE}" "${WHISPER_BIN_SHA}" "whisper.cpp ${WHISPER_RELEASE} (Linux x86_64, about 10 MB)"
  tar -xzf "${ARCHIVE}" -C "${TMP_DIR}"
  EXTRACTED="${TMP_DIR}/whisper-bin-ubuntu-x64"
  if [[ ! -x "${EXTRACTED}/whisper-cli" ]]; then
    echo "The whisper.cpp archive did not contain whisper-cli." >&2
    exit 1
  fi
  rm -rf "${WHISPER_BIN_DIR}"
  mkdir -p "${WHISPER_BIN_DIR}"
  cp -a "${EXTRACTED}/." "${WHISPER_BIN_DIR}/"
  echo "  installed whisper-cli ${WHISPER_RELEASE} into ${WHISPER_BIN_DIR}"
else
  cat >&2 <<EOF
No prebuilt whisper.cpp binary is bundled for ${OS} ${ARCH}.
Build whisper.cpp (release ${WHISPER_RELEASE} or newer) with CMake, then copy the
whisper-cli binary and its shared libraries into:
  ${WHISPER_BIN_DIR}/
Sonder Tide also looks for:
  ${ROOT}/.tools/whisper/build/bin/whisper-cli
  ${ROOT}/src-tauri/binaries/whisper/whisper-cli
and for models in:
  ${ROOT}/.tools/models/
  ${ROOT}/models/
  <app data>/models/
EOF
  exit 0
fi

if [[ -x "${BIN_PATH}" ]]; then
  echo "  version: $("${BIN_PATH}" --version 2>&1 | head -n 1)"
fi

# Also mirror tools into Tauri's app-data folder so packaged builds (deb,
# AppImage, installed app menu launches) discover whisper without needing the
# source tree as the working directory.
APP_DATA_DIR="${SONDER_APP_DATA_DIR:-${XDG_DATA_HOME:-${HOME}/.local/share}/com.sondertide.app}"
if [[ -x "${BIN_PATH}" && -f "${MODEL_PATH}" ]]; then
  mkdir -p "${APP_DATA_DIR}/tools/whisper" "${APP_DATA_DIR}/models"
  cp -a "${WHISPER_BIN_DIR}/." "${APP_DATA_DIR}/tools/whisper/"
  cp -f "${MODEL_PATH}" "${APP_DATA_DIR}/models/${MODEL_NAME}"
  echo "  copied tools into ${APP_DATA_DIR}"
fi
echo
echo "Done. Transcription will be available the next time the app starts."
echo "Model: ${MODEL_PATH}"
echo "If a recording already shows a transcription error, press Retry in its transcript panel."
