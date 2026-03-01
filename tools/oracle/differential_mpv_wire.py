#!/usr/bin/env python3
"""Compare MPV control bytes and write/disposal failures with the original formatter."""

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


def generate():
    basic = [None, [], units("plain.mp4"), units("C:\\media\\α.mp4"), units('a"b.mp4'), units("a\nb.mp4")]
    basic += [units("a") + [unit] + units("b.mp4") for unit in range(32)]
    basic += [[0xD800], [0xDC00], [0xD83D, 0xDE00]]
    for path in basic:
        for newline in [[10], [13, 10]]:
            yield {"Kind": "load", "Culture": "", "Path": path, "Newline": newline}
    for length, fill, broken in itertools.product(
        list(range(990, 1003)) + list(range(2015, 2027)) + list(range(4088, 4102)),
        [65, 0xE9, 0x20AC],
        [[0xD800], [0xDC00], [0xD800, 0xD800], [0xD83D, 0xDE00], [0xDC00, 0xD800], [0xD800, 65]],
    ):
        yield {"Kind": "load", "Culture": "", "Path": [fill] * length + broken + units(".x")}
    rng = random.Random(981437)
    patterns = [
        0,
        0x8000000000000000,
        0x7FF8000000000042,
        0xFFF8000000000100,
        0x7FF0000000000000,
        0xFFF0000000000000,
    ]
    patterns += [rng.getrandbits(64) for _ in range(1024)]
    custom = {
        "Negative": units('neg,"\n'),
        "Decimal": units("^,"),
        "NaN": units('n,"an'),
        "PositiveInfinity": units("p,\tinf"),
        "NegativeInfinity": units("n,\ninf"),
    }
    for culture in ["", "en-US", "ar-SA", "nb-NO", "fr-FR", "fa-IR", "sv-SE", "custom"]:
        for pattern in patterns:
            case = {
                "Kind": "speed",
                "Culture": culture if culture != "custom" else "",
                "Bits": f"{pattern:016x}",
            }
            if culture == "custom":
                case["Custom"] = custom
            yield case
        for ticks in [-(1 << 63), (1 << 63) - 1, -500, -1, 0, 1, 500, 12345678]:
            case = {"Kind": "seek", "Culture": culture if culture != "custom" else "", "Ticks": ticks}
            if culture == "custom":
                case["Custom"] = custom
            yield case
    for key in custom:
        for length in [0, 990, 996, 997, 1024, 2048]:
            symbols = dict(custom)
            symbols[key] = [65] * length + [0xD800]
            for bits in ["bff3c0ca4283de1b", "7ff8000000000000", "7ff0000000000000", "fff0000000000000"]:
                yield {"Kind": "speed", "Culture": "", "Bits": bits, "Custom": symbols}
    for playing in [False, True]:
        yield {"Kind": "pause", "Culture": "", "Playing": playing}


def main():
    dotnet = os.environ.get("DOTNET", "dotnet")
    dotnet, assembly = build(dotnet)
    with tempfile.TemporaryDirectory(prefix="mfp-mpv-wire-") as temporary:
        directory = Path(temporary)
        cases, original, inputs, expected, actual = (
            directory / name
            for name in ["cases.jsonl", "original.jsonl", "inputs.jsonl", "expected.jsonl", "actual.jsonl"]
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
                "--mpv-wire",
                str(cases),
                str(original),
            ],
            cwd=ROOT,
            check=True,
        )
        with (
            cases.open() as source,
            original.open() as reference,
            inputs.open("w") as destination,
            expected.open("w") as results,
        ):
            for case, observation in itertools.zip_longest(source, reference):
                if case is None or observation is None:
                    raise SystemExit("Original wire output count differs")
                case, observation = json.loads(case), json.loads(observation)
                # Only runtime NumberFormat metadata and newline are supplied to
                # Rust. The original bytes/errors never become encoder inputs.
                item = {key: case.get(key) for key in ["Kind", "Path", "Playing", "Ticks", "Bits"]}
                item.update(Symbols=observation["Symbols"], Newline=observation["Newline"])
                destination.write(json.dumps(item) + "\n")
                results.write(json.dumps(observation["Result"]) + "\n")
        subprocess.run(
            [
                "cargo",
                "run",
                "--quiet",
                "--locked",
                "-p",
                "rfp-adapters",
                "--example",
                "mpv_wire_probe",
                "--",
                str(inputs),
                str(actual),
            ],
            cwd=ROOT,
            check=True,
        )
        count = compare(cases, expected, actual)
    print(
        f"MPV control encoding: PASS ({count} cases; before/after disposal bytes and exception classes exact)"
    )


if __name__ == "__main__":
    main()
