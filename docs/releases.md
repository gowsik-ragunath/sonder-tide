# Releasing Sonder Tide

## Linux

Linux release assets:

- `SonderTide-linux-x86_64.tar.xz`
- `SonderTide-linux-tools-x86_64.tar.xz` (FFmpeg, ffprobe, transcription CLI, model, notices)
- `SHA256SUMS`
- `install.sh`

Build the app bundle with the Tauri CLI and package the generated AppDir:

```bash
bun run tauri build --bundles appimage
tar -cf - -C "target/release/bundle/appimage/Sonder Tide.AppDir" . | xz -T0 -3 > dist-release/SonderTide-linux-x86_64.tar.xz
```

Build the helper-tool bundle:

```bash
bash scripts/prepare-release-tools.sh dist-release
```

Publish the assets with GitHub Releases:

```bash
gh release create "v${VERSION}" \
  "dist-release/SonderTide-linux-x86_64.tar.xz" \
  "dist-release/SonderTide-linux-tools-x86_64.tar.xz" \
  "dist-release/SHA256SUMS" \
  install.sh \
  --target main \
  --title "Sonder Tide ${VERSION}" \
  --notes "Linux release ${VERSION}"
```

## Windows

Pushing a `v*` tag runs `.github/workflows/build.yml`, which:

1. Creates the GitHub Release if needed.
2. Builds the NSIS installer on Windows.
3. Packages the Windows tool bundle with `scripts/prepare-windows-tools.ps1`.
4. Uploads:
   - `SonderTide-windows-x86_64-setup.exe`
   - `SonderTide-windows-tools-x86_64.zip`
   - `SonderTide-windows-x86_64.zip.sha256`

The Windows installer downloads the tool bundle from the latest GitHub Release during
installation.
