#!/usr/bin/env python3
"""Compare the Criterion benchmarks with the same workloads on untouched upstream source.

Fails unless the port's median is below upstream's for every workload.
"""

import argparse
import json
import os
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PROJECT = ROOT / "tools/bench/upstream/UpstreamBench.csproj"
ASSEMBLY = PROJECT.parent / "bin/Release/net10.0/UpstreamBench.dll"
ARTIFACTS = ROOT / "target/bench-upstream"
UPSTREAM_REPORT = ARTIFACTS / "results/UpstreamBenchmarks-report-full.json"
CRITERION = ROOT / "target/criterion"


def run():
    dotnet = os.environ.get("DOTNET", "dotnet")
    subprocess.run([dotnet, "restore", str(PROJECT), "--locked-mode"], check=True, cwd=PROJECT.parent)
    subprocess.run(
        [dotnet, "build", str(PROJECT), "--configuration", "Release", "--no-restore"],
        check=True,
        cwd=PROJECT.parent,
    )
    # One after the other: concurrent runs share cores, caches and the thermal budget.
    subprocess.run([dotnet, str(ASSEMBLY), str(ARTIFACTS)], check=True, cwd=ROOT)
    subprocess.run(
        ["cargo", "bench", "--locked", "-p", "rfp-core", "--bench", "upstream"], check=True, cwd=ROOT
    )


def upstream_medians():
    report = json.loads(UPSTREAM_REPORT.read_text())
    return {item["MethodTitle"]: item["Statistics"]["Median"] for item in report["Benchmarks"]}


def port_median(name):
    path = CRITERION / name / "new/estimates.json"
    if not path.exists():
        return None
    return json.loads(path.read_text())["median"]["point_estimate"]


def format_time(nanoseconds):
    for unit, scale in (("s", 1e9), ("ms", 1e6), ("µs", 1e3)):
        if nanoseconds >= scale:
            return f"{nanoseconds / scale:.2f} {unit}"
    return f"{nanoseconds:.1f} ns"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--run", action="store_true", help="build and run both benchmark suites first")
    arguments = parser.parse_args()
    if arguments.run:
        run()

    upstream = upstream_medians()
    failures = []
    print(f"{'workload':<28}{'upstream':>12}{'port':>12}{'speedup':>10}")
    for name, reference in sorted(upstream.items()):
        port = port_median(name)
        if port is None:
            failures.append(f"{name}: no Criterion result")
            print(f"{name:<28}{format_time(reference):>12}{'missing':>12}")
            continue
        print(f"{name:<28}{format_time(reference):>12}{format_time(port):>12}{reference / port:>9.2f}x")
        if port >= reference:
            failures.append(f"{name}: port is not faster than upstream")
    if failures:
        sys.exit("\n".join(failures))


if __name__ == "__main__":
    main()
