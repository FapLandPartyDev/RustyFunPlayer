#!/usr/bin/env python3
"""Render assets/icon.svg into the macOS app icon, assets/macos/RustyFunPlayer.icns.

An .icns file is a list of typed chunks; macOS 10.7 and later read PNG data in
the ic07-ic14 chunks. Needs rsvg-convert, for example from
`nix shell nixpkgs#librsvg`. Run it again whenever icon.svg changes.
"""

import shutil
import struct
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SOURCE = ROOT / "assets/icon.svg"
OUTPUT = ROOT / "assets/macos/RustyFunPlayer.icns"
# Chunk type and pixel size: 16 to 512 points at 1x and 2x.
CHUNKS = [
    (b"icp4", 16),
    (b"ic11", 32),
    (b"icp5", 32),
    (b"ic12", 64),
    (b"ic07", 128),
    (b"ic13", 256),
    (b"ic08", 256),
    (b"ic14", 512),
    (b"ic09", 512),
    (b"ic10", 1024),
]


def render(size, directory):
    path = directory / f"{size}.png"
    if not path.exists():
        subprocess.run(
            ["rsvg-convert", "--width", str(size), "--height", str(size), "--output", path, SOURCE],
            check=True,
        )
    return path.read_bytes()


def main():
    if shutil.which("rsvg-convert") is None:
        raise SystemExit("rsvg-convert is missing; try `nix shell nixpkgs#librsvg`")
    with tempfile.TemporaryDirectory() as temporary:
        directory = Path(temporary)
        body = b"".join(
            kind + struct.pack(">I", 8 + len(png)) + png
            for kind, png in ((kind, render(size, directory)) for kind, size in CHUNKS)
        )
    OUTPUT.parent.mkdir(parents=True, exist_ok=True)
    OUTPUT.write_bytes(b"icns" + struct.pack(">I", 8 + len(body)) + body)
    print(OUTPUT)


if __name__ == "__main__":
    main()
