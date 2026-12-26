# Releasing Sonder Tide

## Linux: build and test a local release

Linux release artifacts are built locally. Requires Bun, Rust, the Tauri Linux
dependencies, and `patchelf` (the example below uses `/tmp/opencode/bin`; adjust if
`patchelf` is installed elsewhere).

```bash
cd /home/gowsik/Projects/sonder-tide

VERSION=$(grep -m1 '"version"' src-tauri/tauri.conf.json | sed -E 's/.*"version": "([^"]+)".*/\1/')

mkdir -p dist-release

PATH="/tmp/opencode/bin:$PATH" APPIMAGE_EXTRACT_AND_RUN=1 \
  bun run tauri build --bundles appimage

cp "target/release/bundle/appimage/Sonder Tide_${VERSION}_amd64.AppImage" \
   dist-release/SonderTide-linux-x86_64.AppImage

bash scripts/prepare-release-tools.sh dist-release

(cd dist-release && sha256sum \
  SonderTide-linux-x86_64.AppImage \
  SonderTide-linux-tools-x86_64.tar.xz > SHA256SUMS)

SONDER_TIDE_RELEASE_BASE="file://$PWD/dist-release" bash install.sh
```

`dist-release/` then contains:

- `SonderTide-linux-x86_64.AppImage`
- `SonderTide-linux-tools-x86_64.tar.xz` (FFmpeg, ffprobe, transcription CLI, model, notices)
- `SHA256SUMS`

The final `install.sh` call tests the one-click installer against those local files and installs
to `~/.local/share/sonder-tide`, keeping recordings and app data.

To publish the local Linux build, create the GitHub Release and upload `install.sh` together with
the files in `dist-release/`:

```bash
gh release create "v${VERSION}" \
  "dist-release/SonderTide-linux-x86_64.AppImage" \
  "dist-release/SonderTide-linux-tools-x86_64.tar.xz" \
  "dist-release/SHA256SUMS" \
  install.sh \
  --target main \
  --title "Sonder Tide ${VERSION}" \
  --notes "Linux release ${VERSION}"
```

## Windows: GitHub Actions

Pushing a `v*` tag runs `.github/workflows/build.yml`, which:

1. Creates the GitHub Release if needed.
2. Builds the NSIS installer on Windows.
3. Packages the Windows tool bundle with `scripts/prepare-windows-tools.ps1`.
4. Uploads:
   - `SonderTide-windows-x86_64-setup.exe`
   - `SonderTide-windows-tools-x86_64.zip`
   - `SonderTide-windows-tools-x86_64.zip.sha256`

The Windows installer downloads the tool bundle from the latest GitHub Release during
installation.
