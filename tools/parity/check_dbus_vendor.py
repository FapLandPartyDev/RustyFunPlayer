#!/usr/bin/env python3
"""Verify the Linux D-Bus package ports against their pinned registry archives."""

import hashlib
import json
import subprocess
import tempfile
from functools import partial
from pathlib import Path

from vendor_files import regular_files, verify_package

ROOT = Path(__file__).resolve().parents[2]


def checked_file(pin):
    path = ROOT / pin["File"]
    if path.is_symlink() or hashlib.sha256(path.read_bytes()).hexdigest() != pin["Sha256"]:
        raise ValueError(f"D-Bus maintenance artifact changed: {path}")
    return path


def patch_package(expected, pin):
    patch = checked_file(pin["Patch"])
    with tempfile.TemporaryDirectory(prefix="rfp-dbus-check-") as temporary:
        tree = Path(temporary)
        for name, contents in expected.items():
            path = tree / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(contents)
        subprocess.run(["git", "apply", "--", str(patch)], cwd=tree, check=True)
        result = {name: path.read_bytes() for name, path in regular_files(tree).items()}
    for license_file in pin.get("Licenses", []):
        path = checked_file(license_file)
        if path.name in result:
            raise ValueError(f"Refusing to replace a published license: {path.name}")
        result[path.name] = path.read_bytes()
    return result


def main():
    metadata = json.loads((ROOT / "vendor/linux-dbus-maintenance.json").read_text())
    count = sum(
        verify_package(ROOT, pin, lambda _crate, _name, data: data, partial(patch_package, pin=pin))
        for pin in metadata["Packages"]
    )
    print(f"Verified {count} D-Bus vendor files against the pinned originals")


if __name__ == "__main__":
    main()
