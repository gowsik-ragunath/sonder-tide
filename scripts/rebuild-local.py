#!/usr/bin/env python3
"""Rebuild Sonder Tide's AppImage and install it for the current user.

This script intentionally avoids manual shell steps:
  1. builds the release AppImage with Tauri
  2. extracts it into ~/.local/share/sonder-tide/app
  3. patches AppRun so the bundled GStreamer plugins are used
  4. refreshes the local launcher and icon

Existing recordings and tools in ~/.local/share/com.sondertide.app are kept.
"""
from __future__ import annotations

import os
import shutil
import stat
import subprocess
import sys
import tempfile
from pathlib import Path


def find_patchelf() -> Path | None:
    candidates = [
        shutil.which("patchelf"),
        "/tmp/opencode/bin/patchelf",
        str(Path.home() / ".local/bin/patchelf"),
    ]
    for candidate in candidates:
        if candidate:
            path = Path(candidate)
            if path.is_file() and os.access(path, os.X_OK):
                return path
    return None


def run(cmd: list[str], *, cwd: Path, env: dict[str, str] | None = None) -> None:
    print("+", " ".join(cmd), flush=True)
    subprocess.run(cmd, cwd=str(cwd), env=env, check=True)


def main() -> int:
    root = Path(__file__).resolve().parent.parent
    if shutil.which("bun") is None:
        print("bun is required.", file=sys.stderr)
        return 1

    patchelf = find_patchelf()
    if patchelf is None:
        print(
            "patchelf is required to build the AppImage. Install it with:\n"
            "  sudo pacman -S patchelf\n"
            "or place the binary in ~/.local/bin/patchelf.",
            file=sys.stderr,
        )
        return 1

    env = os.environ.copy()
    env["APPIMAGE_EXTRACT_AND_RUN"] = "1"
    env["PATH"] = f"{patchelf.parent}:{env.get('PATH', '')}"

    run(["bun", "run", "tauri", "build", "--bundles", "appimage"], cwd=root, env=env)

    image_dir = root / "target/release/bundle/appimage"
    images = [p for p in image_dir.glob("*.AppImage") if p.name.startswith("Sonder Tide_")]
    if not images:
        print(f"No built AppImage found in {image_dir}", file=sys.stderr)
        return 1
    appimage = max(images, key=lambda p: p.stat().st_mtime)

    data_home = Path(os.environ.get("XDG_DATA_HOME", Path.home() / ".local/share"))
    app_dir = data_home / "sonder-tide" / "app"
    bin_dir = Path.home() / ".local/bin"

    with tempfile.TemporaryDirectory(prefix="sonder-rebuild-") as temp:
        temp_dir = Path(temp)
        local_image = temp_dir / appimage.name
        shutil.copy2(appimage, local_image)
        local_image.chmod(local_image.stat().st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)
        run([str(local_image), "--appimage-extract"], cwd=temp_dir, env=env)
        extracted = temp_dir / "squashfs-root"
        if not (extracted / "AppRun").is_file():
            print("AppImage extraction did not produce AppRun.", file=sys.stderr)
            return 1

        apprun = extracted / "AppRun"
        text = apprun.read_text()
        if "\nexport APPDIR=" not in text:
            marker = 'this_dir="$(readlink -f "$(dirname "$0")")"'
            if marker in text:
                text = text.replace(marker, marker + '\nexport APPDIR="${APPDIR:-$this_dir}"', 1)
                apprun.write_text(text)
                apprun.chmod(apprun.stat().st_mode | 0o111)

        if app_dir.exists():
            shutil.rmtree(app_dir)
        app_dir.parent.mkdir(parents=True, exist_ok=True)
        shutil.move(str(extracted), str(app_dir))

    # Keep command, launcher, and icons in sync with the installed app.
    bin_dir.mkdir(parents=True, exist_ok=True)
    launcher = bin_dir / "sonder-tide"
    if launcher.is_symlink() or launcher.exists():
        launcher.unlink()
    launcher.symlink_to(app_dir / "AppRun")

    icon_dir = data_home / "icons/hicolor/512x512/apps"
    icon_dir.mkdir(parents=True, exist_ok=True)
    app_icon = app_dir / "usr/share/icons/hicolor/512x512/apps/com.sondertide.app.png"
    if not app_icon.is_file():
        app_icon = app_dir / "com.sondertide.app.png"
    if app_icon.is_file():
        shutil.copy2(app_icon, icon_dir / "com.sondertide.app.png")

    desktop_dir = data_home / "applications"
    desktop_dir.mkdir(parents=True, exist_ok=True)
    desktop = desktop_dir / "com.sondertide.app.desktop"
    desktop.write_text(
        "[Desktop Entry]\n"
        "Type=Application\n"
        "Name=Sonder Tide\n"
        "Comment=Local-first screen, camera, and microphone recorder\n"
        f"Exec={app_dir / 'AppRun'}\n"
        "Icon=com.sondertide.app\n"
        "Terminal=false\n"
        "Categories=AudioVideo;Recorder;\n"
        "StartupNotify=true\n"
        "StartupWMClass=com.sondertide.app\n"
    )

    tools_dir = data_root = data_home / "com.sondertide.app"
    checks = [
        tools_dir / "tools/ffmpeg",
        tools_dir / "tools/whisper/whisper-cli",
        tools_dir / "models/ggml-base-q5_1.bin",
    ]
    missing = [str(p) for p in checks if not p.is_file()]
    print(f"Installed {appimage.name} to {app_dir}")
    if missing:
        print("Warning: helper tools missing:")
        for item in missing:
            print(f"  {item}")
        print("Run scripts/prepare-release-tools.sh or reinstall from a release.")
    print("Launch from the app menu or run: sonder-tide")
    print("Close any running Sonder Tide window before launching the new build.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
