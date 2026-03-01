#!/usr/bin/env python3
"""Replay captured commands through the unchanged Tempest TCode v0.4 interpreter."""

import argparse
import hashlib
import json
import math
import os
import re
import shutil
import subprocess
import tempfile
from pathlib import Path

AXES = ("L0", "L1", "L2", "R0", "R1", "R2")
REVISION = "762a469ed0e5eed25d56c5ec5cb269c4ddeae8b1"
SOURCE_HASHES = {
    "LICENSE": "092f33852309c5d24a969d13c8f03e65cf7c6b2fd435d1681ad3100e61ff5c37",
    "src/Axis.cpp": "6e7b037d3cc8e12f52e08cee4bed8a7eb39d2bc52f50e46a50441890d52ad483",
    "src/Axis.h": "31f3bcec1d817ec259f263e0e2a7bd14d2bf1328b7e690037e9005eb2a965331",
    "src/TCode.cpp": "9ac51ee25a83752124ca759ef19e94f41a96576ebe981d059d9bc02fc1c83e2d",
    "src/TCode.h": "0e655a50e2a674c83bee459225af49aa48ff0b82a5d0d42c97762b9df30b3104",
}
COMMAND = re.compile(r"([LR][012])([0-9]{1,4})I([1-9][0-9]*)(?:G(-?[0-9]+))?")


def build(reference, interpreter):
    for path, digest in SOURCE_HASHES.items():
        actual = hashlib.sha256((reference / path).read_bytes()).hexdigest()
        if actual != digest:
            raise ValueError(f"Tempest source {path} differs from revision {REVISION}")
    fixture = Path(__file__).resolve().parent
    subprocess.run(
        [
            os.getenv("CXX", "c++"),
            "-std=c++17",
            "-O2",
            "-I",
            str(fixture),
            "-I",
            str(reference / "src"),
            str(reference / "src/TCode.cpp"),
            str(reference / "src/Axis.cpp"),
            str(fixture / "replay.cpp"),
            "-o",
            str(interpreter),
        ],
        check=True,
    )


def parse_capture(capture, require_gradient):
    frames = []
    endpoints = {}
    prior = first = None
    commands = gradients = 0
    for line in capture:
        packet = json.loads(line)
        timestamp = packet["time"]
        if not math.isfinite(timestamp) or prior is not None and timestamp < prior:
            raise ValueError("Capture times must be finite and in arrival order")
        first = timestamp if first is None else first
        prior = timestamp
        payload = packet["data"]
        if not payload.endswith("\n") or "\n" in payload[:-1]:
            raise ValueError(f"Expected one complete newline-terminated frame, received {payload!r}")
        if payload == "D1\n":
            continue
        milliseconds = round((timestamp - first) * 1000)
        for command in payload[:-1].split(" "):
            match = COMMAND.fullmatch(command)
            if match is None:
                raise ValueError(f"Malformed TCode frame {payload!r}")
            axis, code, duration, gradient = match.groups()
            if int(duration) > 2_147_483_647:
                raise ValueError(f"Native interval overflow in {command!r}")
            if gradient is not None and not -(2**31) <= int(gradient) < 2**31:
                raise ValueError(f"Native gradient overflow in {command!r}")
            endpoints[axis] = (int(code.ljust(4, "0")), milliseconds + int(duration))
            commands += 1
            gradients += gradient is not None
        frames.append(f"{milliseconds}\t{payload}")
    if not commands or require_gradient and not gradients:
        raise ValueError("The capture must exercise the requested motion commands")
    return "".join(frames), endpoints, commands, gradients


def verify(args):
    with args.capture.open() as capture:
        frames, endpoints, commands, gradients = parse_capture(capture, args.require_gradient)
    end = max(timestamp for _, timestamp in endpoints.values()) + 2_000
    with tempfile.TemporaryDirectory(prefix="rfp-tempest-") as temporary:
        interpreter = Path(temporary) / "replay"
        build(args.reference, interpreter)
        with tempfile.TemporaryFile(mode="w+") as samples:
            subprocess.run(
                [str(interpreter), str(end), *map(str, args.initial)],
                input=frames,
                stdout=samples,
                text=True,
                check=True,
            )
            samples.seek(0)
            check_samples(samples, endpoints, args)
            if args.samples:
                samples.seek(0)
                with args.samples.open("w") as output:
                    shutil.copyfileobj(samples, output)
    print(f"PASS TempestTCode {REVISION}: {commands} commands, {gradients} gradients, {end + 1} samples")


def check_samples(samples, endpoints, args):
    final = None
    for row in samples:
        sample, *values = map(int, row.split(","))
        positions, velocities = values[::2], values[1::2]
        if not all(args.minimum <= position <= args.maximum for position in positions):
            raise AssertionError(f"Firmware left the configured range at {sample} ms: {positions}")
        if args.max_velocity is not None and any(abs(v) > args.max_velocity for v in velocities):
            raise AssertionError(f"Firmware exceeded the speed limit at {sample} ms: {velocities}")
        final = dict(zip(AXES, positions, strict=True))
    if final is None or any(final[axis] != code for axis, (code, _) in endpoints.items()):
        raise AssertionError(f"Firmware did not settle at the final targets: {final!r}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reference", type=Path, help="checkout of the pinned TempestTCode source")
    parser.add_argument("capture", type=Path, help="recorded JSONL serial frames")
    parser.add_argument("--initial", type=int, nargs=6, default=[5000] * 6, metavar="POSITION")
    parser.add_argument("--minimum", type=int, default=0)
    parser.add_argument("--maximum", type=int, default=10_000)
    parser.add_argument("--max-velocity", type=int)
    parser.add_argument("--require-gradient", action="store_true")
    parser.add_argument("--samples", type=Path)
    verify(parser.parse_args())
