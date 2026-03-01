#!/usr/bin/env python3
"""Compare raw IPv4 helper behavior with the actual unchanged .NET9 runtime."""

import itertools
import json
import os
import random
import subprocess
import tempfile
from pathlib import Path

from differential_native_paths import units
from differential_readers import ROOT, compare
from oracle_build import build


def paths():
    numbers = [
        "",
        "0",
        "00",
        "01",
        "08",
        "099",
        "255",
        "256",
        "65535",
        "65536",
        "16777215",
        "16777216",
        "4294967295",
        "4294967296",
        "0x",
        "0xff",
        "0XFFFFFFFF",
        "0400",
        "+1",
        "-1",
    ]
    for count in range(1, 4):
        for parts in itertools.product(numbers, repeat=count):
            for terminator in ["", ":80", "/path", "\\path", "?q", "#f", "]", "%zone", "x"]:
                yield units(".".join(parts) + terminator)
    for last in numbers:
        for prefix in ["127.0.0.", "1.1.1.", "0.0.0.", "255.255.255.", "1..1.", "1.2.3.4."]:
            yield units(prefix + last)
    for unit in range(65536):
        yield [49, 46, 50, 46, 51, 46, unit]
        yield [unit]
    rng = random.Random(681492)
    alphabet = units("0123456789abcdefABCDEFxX./\\?#:%]+- \0\r\n") + [0xD800, 0xFFFF]
    for _ in range(10000):
        yield [rng.choice(alphabet) for _ in range(rng.randrange(80))]


def main():
    dotnet = os.environ.get("DOTNET", "dotnet")
    dotnet, assembly = build(dotnet)
    with tempfile.TemporaryDirectory(prefix="mfp-uri-ipv4-") as temporary:
        directory = Path(temporary)
        cases, expected, actual = (
            directory / name for name in ["cases.jsonl", "original.jsonl", "rust.jsonl"]
        )
        with cases.open("w", encoding="utf-8") as writer:
            for path in paths():
                for not_implicit, ipv6 in itertools.product([False, True], repeat=2):
                    writer.write(
                        json.dumps({"Path": path, "NotImplicit": not_implicit, "AllowIpv6": ipv6}) + "\n"
                    )
        subprocess.run(
            [
                dotnet,
                "--fx-version",
                "9.0.0",
                "--roll-forward",
                "Disable",
                str(assembly),
                "--uri-ipv4",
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
                "uri_ipv4_probe",
                "--",
                str(cases),
                str(actual),
            ],
            cwd=ROOT,
            check=True,
        )
        count = compare(cases, expected, actual)
    print(f"URI IPv4 helper: PASS ({count} cases; full host/URI acceptance excluded)")


if __name__ == "__main__":
    main()
