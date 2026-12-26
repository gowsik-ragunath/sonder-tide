# Sonder Tide

A local-first desktop recorder for screen, camera, and microphone. Record a composed 16:9 video, keep every take in a private library, and generate final captions with whisper.cpp. No account, no cloud, no uploads.

![Sonder Tide recorder](docs/screenshots/home.png)

## Highlights

- **One composed video** with screen, camera picture-in-picture, and microphone audio at up to 1080p 24 fps
- **Flexible capture** for whole screen or single-window on Wayland, with camera-only and screen-only modes
- **Hardware-first encoding** through FFmpeg H.264 encoders, with software fallback
- **Private local library** with deck and grid views, preview player, posters, rename, delete, and Open folder
- **Final-only transcription** with whisper.cpp and WebVTT captions, soft-muxed into the video
- **Crash recovery** for interrupted recordings and low-CPU capture focused on keeping recordings smooth


## Install

Linux x86_64 one-command installer. Downloads the latest AppImage plus pinned FFmpeg, whisper.cpp, and model files from GitHub Releases, installs locally, and creates the menu launcher:

```bash
curl -fsSL -o /tmp/sonder-install.sh https://raw.githubusercontent.com/gowsik-ragunath/sonder-tide/main/install.sh
bash /tmp/sonder-install.sh
```

Windows `.exe` installer downloads FFmpeg, whisper.cpp, and the transcription model into the user app-data folder during installation. macOS `.dmg` packaging is disabled for now. On Linux the AppImage and `.deb` are also available directly from GitHub Releases.

## Requirements

- Bun, Rust 1.85+, FFmpeg and `ffprobe` on `PATH`
- Linux: WebKitGTK 4.1, GTK 3, ALSA, and PipeWire client libraries
- Optional: whisper.cpp and a GGML model for transcription

## Run locally

```bash
bun install
bash scripts/setup-whisper.sh   # optional: whisper.cpp + quantized base model
bun run app:dev
```

Use `bun run dev` for the browser preview with generated sample data.

## Build

```bash
bun run app:build
```

Bundles are configured for `.deb` and AppImage on Linux and NSIS `.exe` on Windows. The GitHub Actions workflow in `.github/workflows/build.yml` builds Linux and Windows releases; macOS `.dmg` packaging is disabled for now.

On Linux, run `bash scripts/install-dev-desktop.sh` once after the first development build to register the taskbar icon and desktop entry.

## Stack

Tauri 2, Rust, React 19, TypeScript, Vite, Tailwind CSS, SQLite, FFmpeg, and whisper.cpp.

## Documentation

- [Architecture](docs/architecture.md)
- [Capture and encoding pipeline](docs/capture-pipeline.md)
- [Data model](docs/data-model.md)
- [Testing](docs/testing.md)
- [Platform support](docs/platform-support.md)
- [Build plan](docs/plans/v1-build-plan.md)
