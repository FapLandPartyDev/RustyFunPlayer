#!/usr/bin/env python3
"""Create a deterministic, mode-preserving native delivery archive."""

import argparse
import gzip
import tarfile
import tempfile
from pathlib import Path

from artifacts import bundle_manifest
from subject import ENVELOPES, beneath, generated, index_modes, manifest

ROOT = Path(__file__).resolve().parents[2]


def write_files(root, output, files, prefix, strip_prefix=""):
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=output.parent, delete=False) as temporary:
        temporary_path = Path(temporary.name)
    try:
        with (
            temporary_path.open("wb") as destination,
            gzip.GzipFile(filename="", mode="wb", fileobj=destination, mtime=0) as compressed,
            tarfile.open(mode="w", fileobj=compressed, format=tarfile.PAX_FORMAT) as archive,
        ):
            for relative, entry in sorted(files.items()):
                source = root / relative
                info = tarfile.TarInfo(prefix + relative.removeprefix(strip_prefix))
                info.mtime = 0
                if entry["mode"] == "120000":
                    info.type = tarfile.SYMTYPE
                    info.mode = 0o777
                    info.linkname = entry["target"]
                    archive.addfile(info)
                    continue
                info.size = source.stat().st_size
                info.mode = 0o755 if entry["mode"] == "100755" else 0o644
                with source.open("rb") as contents:
                    archive.addfile(info, contents)
        temporary_path.replace(output)
    finally:
        temporary_path.unlink(missing_ok=True)


def write_archive(root, output):
    files = bundle_manifest(root)
    if not files:
        raise ValueError("cannot package an empty delivery bundle")
    output = Path(output)
    if output.resolve().is_relative_to((root / "dist").resolve()):
        raise ValueError("delivery archive cannot be inside its own payload")
    write_files(root, output, files, "rustyfunplayer/", "dist/")


def write_source_archive(root, output):
    root = root.resolve()
    output = Path(output)
    destination = output.resolve()
    if destination.is_relative_to(root) and not generated(destination.relative_to(root).as_posix()):
        raise ValueError("source archive cannot be inside its own inputs")
    files = manifest(root)
    if invalid := next((name for name in files if "\\" in name), None):
        raise ValueError(f"noncanonical source path: {invalid}")
    if (root / ".git").exists():
        tracked = {path for path in index_modes(root) if not beneath(path, ENVELOPES)}
        if untracked := files.keys() - tracked:
            raise ValueError(f"untracked source inputs: {', '.join(sorted(untracked))}")
        if missing := tracked - files.keys():
            raise ValueError(f"missing tracked source inputs: {', '.join(sorted(missing))}")
    write_files(root, output, files, "rustyfunplayer-source/")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--source", action="store_true", help="archive the delivery build inputs")
    args = parser.parse_args()
    writer = write_source_archive if args.source else write_archive
    writer(ROOT, args.output)


if __name__ == "__main__":
    main()
