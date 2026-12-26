#!/usr/bin/env bash
# Build the pinned Linux x86_64 helper-tool bundle used by the one-click
# installer: static FFmpeg/ffprobe + whisper.cpp CLI + quantized base model.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT_DIR="${1:-${ROOT}/dist-release}"
mkdir -p "${OUT_DIR}"

FFMPEG_URL="${FFMPEG_URL:-https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/download/latest/ffmpeg-n9.1-latest-linux64-gpl-9.1.tar.xz}"
WHISPER_URL="${WHISPER_URL:-https://github.com/ggml-org/whisper.cpp/releases/download/b5907/whisper-bin-ubuntu-x64.tar.gz}"
WHISPER_SHA="a6199027fe5b4239c84171d2bca4c0ff44ec86a515494d5a39b237b212d429bd"
MODEL_URL="${MODEL_URL:-https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base-q5_1.bin}"
MODEL_SHA="422f1ae452ade6f30a004d7e5c6a43195e4433bc370bf23fac9cc591f01a8898"

sha256_of() {
  if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | awk '{print $1}';
  elif command -v shasum >/dev/null 2>&1; then shasum -a 256 "$1" | awk '{print $1}';
  else echo "No sha256 tool found." >&2; exit 1; fi
}

check_sha() {
  local path="$1" expected="$2" label="$3"
  local actual; actual="$(sha256_of "${path}")"
  if [[ "${actual}" != "${expected}" ]]; then
    echo "Checksum mismatch for ${label}: expected ${expected}, got ${actual}" >&2
    exit 1
  fi
}

CACHE_DIR="${SONDER_TOOLS_CACHE:-${XDG_CACHE_HOME:-${HOME}/.cache}/sonder-tide-tools}"
mkdir -p "${CACHE_DIR}"
WORK="$(mktemp -d "${TMPDIR:-/tmp}/sonder-tools.XXXXXX")"
trap 'rm -rf "${WORK}"' EXIT
STAGE="${WORK}/stage"
mkdir -p "${STAGE}/tools/whisper" "${STAGE}/models" "${STAGE}/licenses"

TARGET="${OUT_DIR}/SonderTide-linux-tools-x86_64.tar.xz"
CACHED_TARGET="${CACHE_DIR}/SonderTide-linux-tools-x86_64.tar.xz"
if [[ -f "${CACHED_TARGET}" ]]; then
  echo "Using cached $(basename "${CACHED_TARGET}")"
  cp -f "${CACHED_TARGET}" "${TARGET}"
  ls -lh "${TARGET}"
  exit 0
fi

echo "Preparing Linux helper tools..."
# FFmpeg + ffprobe
FFMPEG_ARCHIVE="${FFMPEG_ARCHIVE:-${CACHE_DIR}/ffmpeg-n9.1-linux64-gpl.tar.xz}"
if [[ ! -f "${FFMPEG_ARCHIVE}" ]]; then
  curl -fsSL --retry 3 --connect-timeout 20 -o "${FFMPEG_ARCHIVE}" "${FFMPEG_URL}"
fi
[[ -f "${FFMPEG_ARCHIVE}" ]] || { echo "FFmpeg archive not found." >&2; exit 1; }
mkdir -p "${WORK}/ffmpeg"
tar -xf "${FFMPEG_ARCHIVE}" -C "${WORK}/ffmpeg"
FFDIR="$(find "${WORK}/ffmpeg" -maxdepth 1 -mindepth 1 -type d | head -n 1)"
[[ -n "${FFDIR}" ]] || { echo "FFmpeg archive was empty." >&2; exit 1; }
cp -a "${FFDIR}/bin/ffmpeg" "${STAGE}/tools/ffmpeg"
cp -a "${FFDIR}/bin/ffprobe" "${STAGE}/tools/ffprobe"
if [[ -f "${FFDIR}/LICENSE.txt" ]]; then
  cp -f "${FFDIR}/LICENSE.txt" "${STAGE}/licenses/FFmpeg-LICENSE.txt"
fi

# whisper.cpp CLI + shared libraries
WHISPER_ARCHIVE="${WHISPER_ARCHIVE:-${CACHE_DIR}/whisper-b5907-ubuntu-x64.tar.gz}"
if [[ ! -f "${WHISPER_ARCHIVE}" ]]; then
  curl -fsSL --retry 3 --connect-timeout 20 -o "${WHISPER_ARCHIVE}" "${WHISPER_URL}"
fi
check_sha "${WHISPER_ARCHIVE}" "${WHISPER_SHA}" "whisper.cpp b5907"
mkdir -p "${WORK}/whisper"
tar -xzf "${WHISPER_ARCHIVE}" -C "${WORK}/whisper"
WDIR="$(find "${WORK}/whisper" -maxdepth 1 -mindepth 1 -type d | head -n 1)"
[[ -n "${WDIR}" ]] || { echo "whisper archive was empty." >&2; exit 1; }
cp -a "${WDIR}/." "${STAGE}/tools/whisper/"
if [[ -f "${WDIR}/LICENSE" ]]; then
  cp -f "${WDIR}/LICENSE" "${STAGE}/licenses/whisper.cpp-LICENSE.txt"
fi

# Quantized multilingual base model
MODEL_PATH="${MODEL_PATH:-${CACHE_DIR}/ggml-base-q5_1.bin}"
if [[ ! -f "${MODEL_PATH}" ]]; then
  curl -fsSL --retry 3 --connect-timeout 20 -o "${MODEL_PATH}" "${MODEL_URL}"
fi
check_sha "${MODEL_PATH}" "${MODEL_SHA}" "ggml-base-q5_1.bin"
cp -f "${MODEL_PATH}" "${STAGE}/models/ggml-base-q5_1.bin"

echo "Packaging ${TARGET}..."
tar -cf - -C "${STAGE}" . | xz -T0 -3 > "${TARGET}"
cp -f "${TARGET}" "${CACHED_TARGET}"
ls -lh "${TARGET}"
