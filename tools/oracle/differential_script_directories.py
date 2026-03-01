#!/usr/bin/env python3
"""Compare real native directory searches before culture sorting and script reads."""

import itertools
import os
import random
import tempfile
from pathlib import Path

from differential_native_paths import units
from extract_directory import check
from runtime_probe import run


def generate(root):
    directories = [root, root / "sub", root / "sub/deep", root / ".hidden", root / "visible"]
    names = [
        "film.funscript",
        "film.roll.funscript",
        "film.ROLL.FUNSCRIPT",
        "film..funscript",
        ".film.funscript",
        "film.é.funscript",
        "film.é.funscript",
        "film.zip",
        "other.funscript",
        "film.funscript.bak",
        "a",
        "a.b",
        "a.b.c",
    ]
    if os.name == "posix":
        names += ["film.?.funscript", "film.*.funscript", "film.\\.funscript", "film.\u00ad.funscript"]
    for directory in directories:
        directory.mkdir(parents=True, exist_ok=True)
        for name in names:
            (directory / name).write_text("{}", encoding="utf-8")
    if os.name == "posix":
        (root / "linked-directory").symlink_to(root / "sub", target_is_directory=True)
        (root / "linked-file.funscript").symlink_to(root / "film.funscript")
        (root / "dangling.funscript").symlink_to(root / "missing")
        (root / ".hidden-link").symlink_to(root / "sub", target_is_directory=True)
        raw_directory = os.fsencode(root) + b"/bad\xffdir"
        os.mkdir(raw_directory)
        with open(raw_directory + b"/child.funscript", "wb") as stream:
            stream.write(b"{}")
        os.symlink(raw_directory, os.fsencode(root) + b"/link\xffdir")
        for byte in [b"\xfe", b"\xff"]:
            with open(os.fsencode(root) + b"/film." + byte + b".funscript", "wb") as stream:
                stream.write(b"{}")
    roots = [root, root / "sub/..", root / "missing", root / "film.funscript", root / ".hidden"]
    patterns = [
        "*",
        "*.*",
        "",
        "film.*funscript",
        "film.zip",
        "film.?.funscript",
        "film.*.funscript",
        "*.FUNSCRIPT",
        ".*",
        "*.",
        "a?",
        "film.\\.funscript",
        "film.\0.funscript",
        "sub/*.funscript",
        "./*",
        "../*",
        str(root / "*"),
    ]
    rng = random.Random(0xD1321)
    for _ in range(512):
        patterns.append("".join(rng.choice('afilm.*?<>"\\éſIı\0') for _ in range(rng.randrange(16))))
    for directory, pattern, (library, recursive), ordinal in itertools.product(
        roots, patterns, [(False, False), (True, False), (True, True)], [False, True]
    ):
        yield {
            "Directory": units(str(directory)),
            "Pattern": units(pattern),
            "Library": library,
            "Recursive": recursive,
            "Ordinal": ordinal,
        }


if __name__ == "__main__":
    check()
    with tempfile.TemporaryDirectory(prefix="mfp-script-directory-inputs-") as temporary:
        count = run(
            generate(Path(temporary) / "sandbox/inputs"),
            "--script-directory",
            "script_directory_probe",
            "rfp-adapters",
        )
    print(f"Native script directories: PASS ({count} cases; controlled ordering)")
