#!/usr/bin/env python3
"""Compare only System.Uri's first scheme-recognition stage, not complete URI parsing."""

import json
import os
import random
import subprocess
import tempfile
from pathlib import Path

from differential_native_paths import units
from differential_readers import ROOT, compare
from oracle_build import build


def generate():
    schemes = [
        "http",
        "https",
        "ws",
        "wss",
        "ftp",
        "file",
        "gopher",
        "nntp",
        "news",
        "mailto",
        "uuid",
        "telnet",
        "ldap",
        "net.tcp",
        "net.pipe",
        "vsmacros",
        "custom+v1",
        "X",
        "",
        "1a",
        "a b",
        "httpſ",
        "wſ",
    ]
    for scheme in schemes:
        for casing in [scheme, scheme.upper()]:
            for leading in ["", " ", "\t\r\n", "\0", "\u00a0"]:
                for suffix in [":", ":/", "://", ":host/file", "://HOST/file", "|/file"]:
                    yield {"Path": units(leading + casing + suffix)}
    for unit in range(65536):
        for path in [
            [unit, 58, 47],
            [97, unit, 58, 47],
            [104, 116, 116, 112, unit, 58, 47],
            [119, unit, 58, 47],
        ]:
            yield {"Path": path}
    for prefix in ["", " ", "/", "\\", "//", "\\\\", "/\\", "\\/", "C:/", "C:\\", "C|/", "C|\\"]:
        for tail in ["", "a", "/", "\\", "host/share/file", "\ud800", "http://host/file"]:
            yield {"Path": units(prefix + tail)}
    for length in [0, 1, 2, 1023, 1024, 1025, 1026, 65518, 65519, 65520, 65521]:
        for text in [
            "a" * length,
            "a" * length + ":/file",
            "http:" + "a" * max(0, length - 5),
            "\ud800" * length,
        ]:
            yield {"Path": units(text)}
    rng = random.Random(681417)
    alphabet = units("abcXYZ019:+-.|/\\? #\0\r\n\t日本語😀") + [0xD800, 0xDFFF]
    for _ in range(10000):
        yield {"Path": [rng.choice(alphabet) for _ in range(rng.randrange(80))]}


def main():
    dotnet = os.environ.get("DOTNET", "dotnet")
    dotnet, assembly = build(dotnet)
    with tempfile.TemporaryDirectory(prefix="mfp-uri-scheme-") as temporary:
        directory = Path(temporary)
        cases, expected, actual = (
            directory / name for name in ["cases.jsonl", "original.jsonl", "rust.jsonl"]
        )
        with cases.open("w", encoding="utf-8") as writer:
            for case in generate():
                writer.write(json.dumps(case) + "\n")
        subprocess.run(
            [
                dotnet,
                "--fx-version",
                "9.0.0",
                "--roll-forward",
                "Disable",
                str(assembly),
                "--uri-scheme",
                str(cases),
                str(expected),
            ],
            cwd=ROOT,
            check=True,
        )
        subprocess.run(
            [
                "cargo",
                "run",
                "--quiet",
                "--locked",
                "-p",
                "rfp-core",
                "--features",
                "oracle",
                "--example",
                "uri_scheme_probe",
                "--",
                str(cases),
                str(actual),
            ],
            cwd=ROOT,
            check=True,
        )
        count = compare(cases, expected, actual)
    print(f"URI scheme stage: PASS ({count} native-host cases; full URI acceptance excluded)")


if __name__ == "__main__":
    main()
