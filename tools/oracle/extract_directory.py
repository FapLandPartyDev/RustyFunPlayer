#!/usr/bin/env python3
"""Retain the unchanged native-directory guard from public 1.32.1."""

import argparse
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SOURCE = ROOT / "reference/upstream/Source/MultiFunPlayer/Common/Extensions.cs"
DESTINATION = ROOT / "tools/oracle/DirectorySource.cs"


def extract():
    source = SOURCE.read_text(encoding="utf-8-sig")
    body = source[
        source.index("public static class IOExtensions") : source.index(
            "public static class CollectionExtensions"
        )
    ]
    return (
        "// Generated unchanged from MIT upstream (Yoooi); do not edit.\nnamespace MultiFunPlayer.Common;\n\n"
        + body
    )


def check():
    if DESTINATION.read_text(encoding="utf-8") != extract():
        raise SystemExit("Directory guard differs from untouched upstream")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    if parser.parse_args().check:
        check()
    else:
        DESTINATION.write_text(extract(), encoding="utf-8")
