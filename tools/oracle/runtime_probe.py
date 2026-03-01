"""Run an original .NET 9 helper and a Rust probe against the same raw cases."""

import itertools
import json
import os
import subprocess
import tempfile
from pathlib import Path

from oracle_build import ROOT, build

# rfp-core exports its internal parser stages to probes only with this feature.
ORACLE_FEATURES = {"rfp-core": ["--features", "oracle"]}


def compare(cases, expected, actual):
    differences = 0
    count = 0
    with (
        cases.open(encoding="utf-8") as inputs,
        expected.open(encoding="utf-8") as upstream,
        actual.open(encoding="utf-8") as rust,
    ):
        for case, left, right in itertools.zip_longest(inputs, upstream, rust):
            if case is None or left is None or right is None:
                raise SystemExit("The probe output count differs from its inputs")
            count += 1
            left, right = json.loads(left), json.loads(right)
            if left != right:
                differences += 1
                if differences <= 5:
                    print(json.dumps({"case": json.loads(case), "upstream": left, "rust": right}))
    if differences:
        raise SystemExit(f"{cases.stem}: {differences} differences in {count} cases")
    print(f"{cases.stem}: {count} cases, zero differences")
    return count


def run(cases, original_mode, rust_example, package="rfp-core"):
    dotnet = os.environ.get("DOTNET", "dotnet")
    dotnet, original_assembly = build(dotnet)
    with tempfile.TemporaryDirectory(prefix=f"mfp-{rust_example}-") as temporary:
        directory = Path(temporary)
        inputs, expected, actual = (
            directory / name for name in ["cases.jsonl", "original.jsonl", "rust.jsonl"]
        )
        with inputs.open("w", encoding="utf-8") as writer:
            for case in cases:
                writer.write(json.dumps(case) + "\n")
        subprocess.run(
            [
                dotnet,
                "--fx-version",
                "9.0.0",
                "--roll-forward",
                "Disable",
                str(original_assembly),
                original_mode,
                str(inputs),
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
                package,
                *ORACLE_FEATURES.get(package, []),
                "--example",
                rust_example,
                "--",
                str(inputs),
                str(actual),
            ],
            cwd=ROOT,
            check=True,
        )
        return compare(inputs, expected, actual)
