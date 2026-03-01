#!/usr/bin/env python3
"""Regenerate golden vectors from untouched C# source; --check never changes the fixture."""

import argparse
import hashlib
import json
import os
import platform
import subprocess
import tempfile
from pathlib import Path

from extract_engine import DESTINATION, extract
from extract_lifecycle import check as check_lifecycle
from extract_media_samples import check as check_media_samples
from extract_motion import check as check_motion
from extract_mpv import check as check_mpv
from extract_output import check as check_output
from interpolation_inputs import generate as interpolation_inputs

ROOT = Path(__file__).resolve().parents[2]
DEPENDENCY_PROVENANCE = "reference/windows-1.32.1/native-initial/reference-summary.json#installedReleaseFiles"


def dependency_provenance():
    """Derive pins from both locked projects and the authenticated native release."""
    release_path = DEPENDENCY_PROVENANCE.split("#", 1)[0]
    release = json.loads((ROOT / release_path).read_text())["installedReleaseFiles"]
    locks = [
        json.loads((ROOT / f"tools/{project}/packages.lock.json").read_text())["dependencies"]["net9.0"]
        for project in ("oracle", "woven-oracle")
    ]
    dependencies = {}
    for name in ("Newtonsoft.Json", "NLog"):
        version = locks[0][name]["resolved"]
        if locks[1][name]["resolved"] != version:
            raise ValueError(f"Oracle projects disagree about {name}")
        dependencies[name] = {"version": version, "sha256": release[name + ".dll"]}
    return {
        "dependencies": dependencies,
        "dependencyProvenance": DEPENDENCY_PROVENANCE,
        "historicalDependencies": {
            "Newtonsoft.Json": "13.0.3",
            "NLog": "5.4.0",
            "note": (
                "Existing fixture bytes retained; regeneration --check reproduced them under "
                "authenticated release dependency pins. Earlier scoped reports keep their "
                "historical dependency versions."
            ),
        },
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    dependencies = dependency_provenance()
    input_path = "parity/fixtures/interpolation-inputs.jsonl"
    inputs = interpolation_inputs()
    if (ROOT / input_path).read_bytes() != inputs:
        raise SystemExit("Interpolation inputs differ from the independent corpus generator")
    if DESTINATION.read_text() != extract():
        raise SystemExit("Engine extraction differs from untouched upstream source")
    check_motion()
    check_media_samples()
    check_mpv()
    check_lifecycle()
    check_output()
    dotnet = os.environ.get("DOTNET", "dotnet")
    project = ROOT / "tools/oracle/UpstreamOracle.csproj"
    woven = ROOT / "tools/woven-oracle/WovenOracle.csproj"
    for current in (project, woven):
        subprocess.run([dotnet, "restore", str(current), "--locked-mode"], check=True, cwd=current.parent)
        subprocess.run(
            [dotnet, "build", str(current), "--configuration", "Release", "--no-restore"],
            check=True,
            cwd=current.parent,
        )
    fixtures = {}
    with tempfile.TemporaryDirectory(prefix="mfp-oracle-") as temporary:
        assembly = project.parent / "bin/Release/net9.0/UpstreamOracle.dll"
        subprocess.run(
            [
                dotnet,
                "--fx-version",
                "9.0.0",
                "--roll-forward",
                "Disable",
                str(assembly),
                "--nan-observations",
                str(ROOT / "parity/fixtures/upstream-nan-variants.json"),
            ],
            check=True,
            cwd=ROOT,
        )
        cases = (
            [
                ("upstream-core.json", assembly, []),
                ("upstream-engine.json", assembly, ["4", "--engine-only"]),
                ("upstream-interpolation.json", assembly, ["4", "--interpolation-only"]),
                ("upstream-mpv.json", assembly, ["4", "--mpv-only"]),
                ("upstream-devices.json", assembly, ["4", "--devices-only"]),
                ("upstream-media-identity.json", assembly, ["4", "--media-identity-only"]),
                ("upstream-media-builder.json", assembly, ["4", "--media-builder-only"]),
                ("upstream-output-3.json", assembly, ["3", "--output-only"]),
                ("upstream-output-4.json", assembly, ["4", "--output-only"]),
                ("upstream-input-live-culture.json", assembly, ["4", "--live-input-only"]),
                ("upstream-woven.json", woven.parent / "bin/Release/net9.0/WovenOracle.dll", []),
            ]
            + [
                (
                    f"upstream-tcode-symbols-{precision}.json",
                    assembly,
                    [str(precision), "--tcode-symbols-only"],
                )
                for precision in (1, 3, 4, 10)
            ]
            + [
                (f"upstream-wire-{precision}.json", assembly, [str(precision), "--wire-only"])
                for precision in range(1, 11)
            ]
        )
        for name, current, arguments in cases:
            generated = Path(temporary) / name
            subprocess.run(
                [
                    dotnet,
                    "--fx-version",
                    "9.0.0",
                    "--roll-forward",
                    "Disable",
                    str(current),
                    str(generated),
                    *arguments,
                ],
                check=True,
                cwd=ROOT,
            )
            contents = generated.read_bytes()
            runtime = json.loads(contents)["Runtime"]
            if runtime != "9.0.0":
                raise SystemExit(f"Unexpected oracle runtime: {runtime}")
            fixtures["parity/fixtures/" + name] = contents
    if args.check:
        for relative, contents in fixtures.items():
            if contents != (ROOT / relative).read_bytes():
                raise SystemExit(f"Generated behavior differs from the recorded oracle: {relative}")
        print("Untouched-source oracle is reproducible")
        return
    for relative, contents in fixtures.items():
        (ROOT / relative).write_bytes(contents)
    provenance = {
        "upstream": "36c08fbb99ac9398a63ff1cca1bbf68cd2228a94",
        "runtime": "Microsoft.NETCore.App " + runtime,
        "environment": {
            "os": platform.system(),
            "architecture": platform.machine(),
            "sdk": "9.0.100",
            "configuration": "Release",
            "tieredCompilation": "runtime default",
        },
        "generator": "tools/oracle/UpstreamOracle.csproj",
        "inputs": {input_path: hashlib.sha256(inputs).hexdigest()},
        "fixtures": {
            relative: hashlib.sha256(contents).hexdigest() for relative, contents in fixtures.items()
        },
        **dependencies,
    }
    (ROOT / "parity/oracle.json").write_text(json.dumps(provenance, indent=2) + "\n")


if __name__ == "__main__":
    main()
