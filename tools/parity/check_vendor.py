#!/usr/bin/env python3
"""Verify the complete local GPUI Linux package against its pinned original."""

import hashlib
import io
import json
import subprocess
import tarfile
import tempfile
from pathlib import Path

from vendor_files import regular_files

ROOT = Path(__file__).resolve().parents[2]


def main():
    pin = json.loads((ROOT / "vendor/gpui-pre-linux.json").read_text())
    archive = ROOT / pin["Archive"]
    archive_bytes = archive.read_bytes()
    if hashlib.sha256(archive_bytes).hexdigest() != pin["Sha256"]:
        raise ValueError("GPUI original archive hash mismatch")
    prefix = f"{pin['Crate']}-{pin['Version']}/"
    expected = {}
    with tarfile.open(fileobj=io.BytesIO(archive_bytes), mode="r:gz") as source:
        for member in source:
            if not member.isfile() or not member.name.startswith(prefix):
                continue
            name = member.name[len(prefix) :]
            if name in ("Cargo.toml", "LICENSE-APACHE") or name.startswith("src/"):
                with source.extractfile(member) as stream:
                    expected[name] = stream.read()
    client = "src/linux/x11/client.rs"
    if expected[client].count(b"u16::MAX as f32") != 14:
        raise ValueError("Original XInput pointer handlers changed")
    expected[client] = (
        b"// RustyFunPlayer patch: XInput 16.16 coordinates use a 65,536 divisor.\n"
        + expected[client].replace(b"u16::MAX as f32", b"65_536.0")
    )
    with tempfile.TemporaryDirectory(prefix="rfp-gpui-check-") as temporary:
        tree = Path(temporary)
        for name, contents in expected.items():
            path = tree / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(contents)
        for key in ("WaylandPatch", "DBusPatch", "SnapshotPatch", "NotificationPatch"):
            pinned = pin[key]
            patch = ROOT / pinned["File"]
            if hashlib.sha256(patch.read_bytes()).hexdigest() != pinned["Sha256"]:
                raise ValueError(f"GPUI {key} hash mismatch")
            subprocess.run(["git", "apply", "--", str(patch)], cwd=tree, check=True)
        expected = {name: path.read_bytes() for name, path in regular_files(tree).items()}
    vendor = ROOT / "vendor/gpui-pre-linux"
    actual = regular_files(vendor)
    if actual.keys() != expected.keys():
        raise ValueError("Vendored GPUI file set differs")
    for name, path in actual.items():
        if path.is_symlink() or path.read_bytes() != expected[name]:
            raise ValueError(f"Undocumented GPUI source change: {name}")
    print(f"Verified {len(actual)} vendored GPUI Linux files with the pinned patches")


if __name__ == "__main__":
    main()
