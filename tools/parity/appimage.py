#!/usr/bin/env python3
"""Pack a verified delivery archive into an AppImage without altering its payload."""

import argparse
import hashlib
import os
import re
import shutil
import subprocess
import tempfile
import urllib.request
from pathlib import Path

from artifacts import ELF_MACHINE, archive_members, verify_linux_elf

APP_ID = "io.github.faplandpartydev.RustyFunPlayer"
PAYLOAD = "usr/lib/rustyfunplayer"
ARCHITECTURES = {"x86_64-unknown-linux-gnu": "x86_64", "aarch64-unknown-linux-gnu": "aarch64"}
APPIMAGETOOL = (
    "https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage",
    "ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0",
)
RUNTIMES = {
    "x86_64": (
        "https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64",
        "2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d",
    ),
    "aarch64": (
        "https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-aarch64",
        "00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444",
    ),
}


def update_information(repository, architecture):
    """The AppImage update information for the GitHub releases of `repository`.

    Accepts `owner/name` or a github.com URL, like `RFP_UPDATE_REPOSITORY`.
    AppImage updaters then follow the newest stable release's zsync file.
    """
    path = re.sub(r"^(https?://)?github\.com/", "", repository.strip(), flags=re.IGNORECASE)
    path = path.strip("/").removesuffix("/releases").removesuffix(".git")
    parts = path.split("/")
    valid = all(re.fullmatch(r"[A-Za-z0-9._-]+", part) and part not in (".", "..") for part in parts)
    if len(parts) != 2 or not valid:
        raise ValueError(f"unsupported update repository {repository!r}")
    owner, name = parts
    return f"gh-releases-zsync|{owner}|{name}|latest|RustyFunPlayer-{architecture}.AppImage.zsync"


def fetch(pin, destination):
    url, sha256 = pin
    if not destination.exists():
        with urllib.request.urlopen(url, timeout=60) as response, destination.open("xb") as output:
            shutil.copyfileobj(response, output)
    with destination.open("rb") as contents:
        if hashlib.file_digest(contents, "sha256").hexdigest() != sha256:
            raise ValueError(f"SHA-256 mismatch for {url}")
    return destination


def build_appdir(archive, target, appdir):
    """Lay out the archived payload unchanged beneath an AppDir."""
    if target not in ELF_MACHINE:
        raise ValueError(f"unsupported AppImage target {target}")
    payload = appdir / PAYLOAD
    payload.mkdir(parents=True)
    files = archive_members(archive, "rustyfunplayer/", destination=payload)
    for required in ("rustyfunplayer", f"{APP_ID}.desktop", f"{APP_ID}.svg", f"{APP_ID}.metainfo.xml"):
        if required not in files:
            raise ValueError(f"delivery archive lacks {required}")
    verify_linux_elf(payload / "rustyfunplayer", target)

    # The plugin helper and its runtime are found beside the executable, so the
    # entry point links to the payload instead of copying or wrapping it.
    (appdir / "AppRun").symlink_to(f"{PAYLOAD}/rustyfunplayer")
    shutil.copyfile(payload / f"{APP_ID}.desktop", appdir / f"{APP_ID}.desktop")
    shutil.copyfile(payload / f"{APP_ID}.svg", appdir / f"{APP_ID}.svg")
    (appdir / ".DirIcon").symlink_to(f"{APP_ID}.svg")
    icons = appdir / "usr/share/icons/hicolor/scalable/apps"
    icons.mkdir(parents=True)
    for icon in (f"{APP_ID}.svg", f"{APP_ID}-symbolic.svg"):
        if icon in files:
            (icons / icon).symlink_to(os.path.relpath(payload / icon, icons))
    metainfo = appdir / "usr/share/metainfo"
    metainfo.mkdir(parents=True)
    (metainfo / f"{APP_ID}.appdata.xml").symlink_to(
        os.path.relpath(payload / f"{APP_ID}.metainfo.xml", metainfo)
    )
    return files


def build_appimage(archive, target, output, cache, update_repository=None):
    """Packs the AppImage. With `update_repository`, it carries update
    information and gets a zsync file beside it, which needs `zsyncmake`."""
    architecture = ARCHITECTURES[target]
    updates = update_repository and update_information(update_repository, architecture)
    zsyncmake = updates and shutil.which("zsyncmake")
    if updates and not zsyncmake:
        raise ValueError("zsyncmake is required to publish update information")
    cache.mkdir(parents=True, exist_ok=True)
    tool = fetch(APPIMAGETOOL, cache / "appimagetool-x86_64.AppImage")
    tool.chmod(0o755)
    runtime = fetch(RUNTIMES[architecture], cache / f"runtime-{architecture}")
    output = Path(output).resolve()
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="rfp-appdir-") as temporary:
        appdir = Path(temporary) / "MultiFunPlayer.AppDir"
        build_appdir(Path(archive), target, appdir)
        environment = os.environ | {
            "ARCH": architecture,
            "APPIMAGE_EXTRACT_AND_RUN": "1",
            "SOURCE_DATE_EPOCH": "0",
        }
        subprocess.run(
            [tool, "--no-appstream", "--runtime-file", runtime]
            + (["--updateinformation", updates] if updates else [])
            + [appdir, output],
            check=True,
            env=environment,
        )
    if updates:
        # appimagetool skips zsync generation without saying so, so the
        # control file is made here, naming the image relative to itself.
        control = output.with_name(output.name + ".zsync")
        subprocess.run(
            [zsyncmake, "-u", output.name, "-o", control, output],
            check=True,
            cwd=output.parent,
        )
    return output


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archive", type=Path, required=True)
    parser.add_argument("--target", choices=sorted(ARCHITECTURES), required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument(
        "--update-repository",
        help="GitHub repository whose releases update the AppImage; adds update information and a zsync file",
    )
    parser.add_argument(
        "--cache", type=Path, default=Path(".artifacts/appimage-tools"), help="pinned tool downloads"
    )
    args = parser.parse_args()
    print(build_appimage(args.archive, args.target, args.output, args.cache, args.update_repository or None))


if __name__ == "__main__":
    main()
