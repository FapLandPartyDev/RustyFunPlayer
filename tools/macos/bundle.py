#!/usr/bin/env python3
"""Build RustyFunPlayer.app and a drag-to-install disk image on macOS.

Run on a Mac with Rust (the toolchain in rust-toolchain.toml) and the Xcode
command line tools. With the .NET SDK installed, the plugin helper and its
pinned runtime are bundled too; without it, plugins stay unavailable.

    python3 tools/macos/bundle.py                  # this Mac's architecture
    python3 tools/macos/bundle.py --target aarch64-apple-darwin

The result lands in .artifacts/macos/: RustyFunPlayer.app and
RustyFunPlayer-<arch>.dmg. Without --sign or RFP_CODESIGN_IDENTITY the bundle
is signed ad hoc. There is no Apple Developer ID, so a downloaded copy needs
Open from the Finder's context menu, or System Settings > Privacy & Security >
Open Anyway, the first time.
"""

import argparse
import os
import platform
import plistlib
import shutil
import subprocess
import sys
import time
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
APP = "RustyFunPlayer.app"
BINARIES = ("rustyfunplayer", "rustyfunplayer-detect")
TARGETS = {"x86_64": "x86_64-apple-darwin", "arm64": "aarch64-apple-darwin"}


def run(*command, cwd=ROOT, env=None):
    print("+", " ".join(map(str, command)), flush=True)
    subprocess.run(command, cwd=cwd, env=env, check=True)


def version():
    with (ROOT / "Cargo.toml").open("rb") as manifest:
        return tomllib.load(manifest)["workspace"]["package"]["version"]


def build(target):
    # The build script lists every crate's license through cargo metadata,
    # which needs the crates of all platforms downloaded.
    run("cargo", "fetch", "--locked")
    if shutil.which("rustup"):
        # The pinned toolchain lacks the other Mac architecture's library.
        run("rustup", "target", "add", target)
    arguments = ["cargo", "build", "--release", "--locked", "--target", target]
    for binary in BINARIES:
        arguments += ["--bin", binary]
    env = dict(os.environ)
    # The minimum macOS the binaries and Info.plist promise.
    env.setdefault("MACOSX_DEPLOYMENT_TARGET", "11.0")
    run(*arguments, env=env)
    return ROOT / "target" / target / "release"


def plugin_helper(resources, target, identity):
    """Publishes the .NET plugin helper and its runtime into the resources.

    `Contents/MacOS` may hold only signed code, so the helper's assemblies
    and data live in `Contents/Resources/plugin-host`, where the app looks.
    """
    helper = resources / "plugin-host"
    if shutil.which("dotnet") is None:
        print("dotnet is missing: the bundle has no plugin helper", file=sys.stderr)
        return
    project = ROOT / "native/plugin-host"
    run("dotnet", "restore", "--locked-mode", cwd=project)
    run(
        "dotnet",
        "publish",
        "--configuration",
        "Release",
        "--no-restore",
        "-p:UseAppHost=false",
        "--output",
        helper,
        cwd=project,
    )
    run(
        sys.executable,
        ROOT / "tools/plugin_host/stage_runtime.py",
        "--payload",
        helper,
        "--architecture",
        target.split("-")[0],
    )
    # The runtime's executables and libraries keep their own signatures
    # under the bundle's seal.
    for path in sorted(helper.rglob("*")):
        if path.is_file() and not path.is_symlink() and is_mach_o(path):
            sign(path, identity)


def is_mach_o(path):
    with path.open("rb") as file:
        magic = file.read(4)
    return magic in (b"\xcf\xfa\xed\xfe", b"\xce\xfa\xed\xfe", b"\xca\xfe\xba\xbe")


def notices(resources, target):
    licenses = resources / "licenses"
    licenses.mkdir()
    shutil.copy(ROOT / "LICENSE.md", resources)
    for notice in (ROOT / "licenses").iterdir():
        shutil.copy(notice, licenses)
    shutil.copy(ROOT / "assets/fonts/LICENSE.txt", licenses / "Roboto-Apache-2.0.txt")
    shutil.copy(ROOT / "assets/fonts/README.md", resources / "fonts-README.md")
    run(
        sys.executable,
        ROOT / "tools/parity/cargo_notices.py",
        "--target",
        target,
        "--output",
        licenses / "cargo",
    )


def sign(path, identity):
    arguments = ["codesign", "--force", "--sign", identity or "-"]
    # A real identity needs a secure timestamp only for notarization.
    arguments.append("--timestamp=none")
    run(*arguments, path)


def bundle(target, output, with_plugins, identity):
    release = build(target)
    app = output / APP
    if app.exists():
        shutil.rmtree(app)
    contents = app / "Contents"
    macos = contents / "MacOS"
    resources = contents / "Resources"
    macos.mkdir(parents=True)
    resources.mkdir()
    for binary in BINARIES:
        shutil.copy2(release / binary, macos / binary)
    info = (ROOT / "assets/macos/Info.plist").read_text(encoding="utf-8")
    (contents / "Info.plist").write_text(info.replace("@VERSION@", version()), encoding="utf-8")
    plistlib.loads((contents / "Info.plist").read_bytes())
    (contents / "PkgInfo").write_text("APPL????", encoding="ascii")
    shutil.copy(ROOT / "assets/macos/RustyFunPlayer.icns", resources)
    localized = resources / "zh-Hans.lproj"
    localized.mkdir()
    shutil.copy(ROOT / "assets/macos/zh-Hans.InfoPlist.strings", localized / "InfoPlist.strings")
    (resources / "en.lproj").mkdir()
    notices(resources, target)
    if with_plugins:
        plugin_helper(resources, target, identity)
    # macOS refuses unsigned arm64 code, and signing the bundle keeps its
    # resources sealed: the detector first, then the bundle, which seals the
    # main program, Info.plist and resources. macOS ties Input Monitoring
    # and Keychain access to the signature; an ad hoc one changes with every
    # build, so a release needs the same identity each time to keep them.
    sign(macos / "rustyfunplayer-detect", identity)
    sign(app, identity)
    run("codesign", "--verify", "--deep", "--strict", "--verbose=2", app)
    return app


def disk_image(app, output, architecture):
    staging = output / "dmg"
    if staging.exists():
        shutil.rmtree(staging)
    staging.mkdir()
    run("ditto", app, staging / APP)
    (staging / "Applications").symlink_to("/Applications")
    image = output / f"RustyFunPlayer-{architecture}.dmg"
    image.unlink(missing_ok=True)
    # hdiutil sometimes fails with "Resource busy" while Spotlight or
    # XProtect still look at the staging folder; that passes on its own.
    for attempt in range(1, 4):
        try:
            run(
                "hdiutil",
                "create",
                "-volname",
                "RustyFunPlayer",
                "-srcfolder",
                staging,
                "-fs",
                "HFS+",
                "-format",
                "UDZO",
                "-ov",
                image,
            )
            break
        except subprocess.CalledProcessError:
            if attempt == 3:
                raise
            time.sleep(10 * attempt)
    shutil.rmtree(staging)
    return image


def main():
    if sys.platform != "darwin":
        raise SystemExit("Build the macOS bundle on a Mac")
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--target", default=TARGETS.get(platform.machine()))
    parser.add_argument("--output", type=Path, default=ROOT / ".artifacts/macos")
    parser.add_argument("--no-plugins", action="store_true", help="skip the .NET plugin helper")
    parser.add_argument("--no-dmg", action="store_true", help="only build the app bundle")
    parser.add_argument(
        "--sign",
        default=os.environ.get("RFP_CODESIGN_IDENTITY"),
        help="code signing identity, by default RFP_CODESIGN_IDENTITY; ad hoc without one",
    )
    arguments = parser.parse_args()
    if arguments.target not in TARGETS.values():
        raise SystemExit(f"Unsupported target {arguments.target!r}")
    arguments.output.mkdir(parents=True, exist_ok=True)
    app = bundle(arguments.target, arguments.output, not arguments.no_plugins, arguments.sign)
    print(app)
    if not arguments.no_dmg:
        architecture = arguments.target.split("-")[0]
        print(disk_image(app, arguments.output, architecture))


if __name__ == "__main__":
    main()
