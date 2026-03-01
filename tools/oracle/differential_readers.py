#!/usr/bin/env python3
"""Compare every generated reader case with the untouched .NET 9 implementation."""

import json
import os
import subprocess
import tempfile
from pathlib import Path

from cases import boundaries, fractions, lexemes, structures
from extract_engine import DESTINATION, extract
from extract_lifecycle import check as check_lifecycle
from extract_motion import check as check_motion
from oracle_build import build
from runtime_probe import ROOT, compare


def main():
    if DESTINATION.read_text() != extract():
        raise SystemExit("Engine extraction differs from untouched upstream source")
    check_motion()
    check_lifecycle()
    dotnet = os.environ.get("DOTNET", "dotnet")
    dotnet, assembly = build(dotnet)
    total = 0
    with tempfile.TemporaryDirectory(prefix="mfp-reader-differential-") as temporary:
        directory = Path(temporary)
        for generator in (boundaries, structures, fractions, lexemes):
            name = generator.__name__.rsplit(".", 1)[-1]
            cases = directory / (name + ".jsonl")
            with cases.open("w") as output:
                for case in generator.generate():
                    output.write(json.dumps(case) + "\n")
            expected = directory / (name + "-upstream.jsonl")
            actual = directory / (name + "-rust.jsonl")
            subprocess.run(
                [
                    dotnet,
                    "--fx-version",
                    "9.0.0",
                    "--roll-forward",
                    "Disable",
                    str(assembly),
                    "--readers",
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
                    "--locked",
                    "--quiet",
                    "-p",
                    "rfp-core",
                    "--features",
                    "oracle",
                    "--example",
                    "reader_probe",
                    "--",
                    str(cases),
                    str(actual),
                ],
                cwd=ROOT,
                check=True,
            )
            total += compare(cases, expected, actual)
    print(f"Reader differential: PASS ({total} generated cases)")


if __name__ == "__main__":
    main()
