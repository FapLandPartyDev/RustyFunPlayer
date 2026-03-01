#!/usr/bin/env python3
"""Compare original update timers, deferred UI callbacks and loop seek effects."""

import itertools
import math
import random
import struct

from extract_cadence import DESTINATION, extract
from runtime_probe import run


def bits(value):
    return struct.pack(">d", value).hex() if value is not None else None


def step(elapsed=0.0, **changes):
    value = {
        "Elapsed": bits(elapsed),
        "Position": bits(4.0),
        "Duration": bits(10.0),
        "Start": bits(1.0),
        "End": bits(3.0),
        "Playing": False,
        "Dirty": False,
        "Visible": False,
        "Flush": True,
        "ThrowUi": False,
        "ThrowSeek": False,
    }
    for key, item in changes.items():
        value[key] = bits(item) if key in ["Position", "Duration", "Start", "End"] else item
    return value


def generate():
    elapsed = [0.0, -0.0, -0.1, 0.002, 0.01, 1 / 60, 0.1, 0.2, 1.0, math.inf, -math.inf, math.nan]
    elapsed += [
        math.nextafter(boundary, direction) for boundary in [1 / 60, 0.1] for direction in [0, math.inf]
    ]
    for time, playing, dirty, visible in itertools.product(
        elapsed, [False, True], [False, True], [False, True]
    ):
        yield {"Steps": [step(time, Playing=playing, Dirty=dirty, Visible=visible) for _ in range(8)]}
    for position, duration, start, end in itertools.product(
        [-math.inf, -1.0, -0.0, 0.0, 3.0, 4.0, math.inf, math.nan],
        [-1.0, -0.0, 0.0, 2.0, 10.0, 1e12, math.inf, math.nan],
        [None, -2.0, -0.0, 0.0, 1.0, 1e12, math.inf, math.nan],
        [None, -1.0, 0.0, 3.0, 1e13, math.inf, math.nan],
    ):
        yield {"Steps": [step(0.1, Position=position, Duration=duration, Start=start, End=end)]}
    for throw_ui, throw_seek, flush in itertools.product([False, True], repeat=3):
        yield {
            "Steps": [
                step(time, ThrowUi=throw_ui, ThrowSeek=throw_seek, Flush=flush, Visible=index % 2 == 0)
                for index, time in enumerate([0.01, 0.1, 0.1, 0.01, 0.2, 0.0])
            ]
            + [step(0.0)]
        }
    rng = random.Random(0xCAD30C3)
    for _ in range(8192):
        yield {
            "Steps": [
                step(
                    rng.choice(elapsed),
                    Position=rng.choice([-1.0, 2.0, 4.0, math.nan]),
                    Duration=rng.choice([10.0, -1.0, math.inf]),
                    Playing=bool(rng.randrange(2)),
                    Dirty=bool(rng.randrange(2)),
                    Visible=bool(rng.randrange(2)),
                    Flush=rng.randrange(4) == 0,
                    ThrowUi=rng.randrange(8) == 0,
                    ThrowSeek=rng.randrange(8) == 0,
                )
                for _ in range(rng.randrange(1, 65))
            ]
        }


def main():
    if DESTINATION.read_text() != extract():
        raise SystemExit("Cadence source differs from untouched upstream")
    count = run(generate(), "--cadence", "cadence_probe")
    print(f"Update cadence: PASS ({count} virtual-clock sequences; native thread timing excluded)")


if __name__ == "__main__":
    main()
