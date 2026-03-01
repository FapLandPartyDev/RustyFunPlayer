#!/usr/bin/env python3
"""Compare original media seek, loop, chapter and gap commands."""

import itertools
import math
import random

from differential_cadence import bits
from extract_media_controls import DESTINATION, extract
from runtime_probe import run


def script(frames=None, chapters=None):
    return {
        "Frames": None if frames is None else [[bits(time), bits(value)] for time, value in frames],
        "Chapters": None if chapters is None else [[bits(start), bits(end)] for start, end in chapters],
    }


def step(
    command, argument=0.0, other=0.0, duration=10.0, position=0.0, indices=None, axes=None, only_before=False
):
    return {
        "Command": command,
        "Duration": bits(duration),
        "Position": bits(position),
        "Argument": bits(argument),
        "Other": bits(other),
        "Indices": indices or [-2147483648] * 2,
        "Axes": axes,
        "OnlyBefore": only_before,
    }


def generate():
    numbers = [
        -math.inf,
        -1e12,
        -10.0,
        -1.0,
        -0.0,
        0.0,
        math.ulp(0.0),
        0.5,
        1.0,
        3.0,
        10.0,
        1e12,
        1e300,
        math.inf,
        math.nan,
    ]
    valid = script([(1.0, 0.0), (2.0, 0.0), (3.0, 1.0), (4.0, 1.0), (8.0, 0.0)], [(1.0, 3.0), (5.0, 7.0)])
    configurations = [
        None,
        script(),
        script([], []),
        script([(1.0, 0.5)]),
        valid,
        script([(2.0, 0.0), (6.0, 1.0)]),
        script([(math.nan, 0.0), (3.0, 1.0)]),
        script([(-math.inf, 0.0), (3.0, 1.0)]),
        script(None, []),
        script(None, [(5.0, 7.0), (1.0, 3.0)]),
        script(None, [(7.0, 5.0), (2.0, 1.0)]),
        script(None, [(1.0, 5.0), (3.0, 7.0), (0.0, 10.0), (2.0, 3.0)]),
        script(None, [(math.nan, 3.0), (1.0, 4.0)]),
    ]
    for command, argument, duration in itertools.product(
        ["time", "percent", "script-start", "gap", "start", "end", "loop", "chapter"], numbers, numbers
    ):
        yield {"Scripts": [valid, valid], "Steps": [step(command, argument, 3.0, duration)]}
    for left, right, command, position, only_before in itertools.product(
        configurations,
        configurations,
        ["script-start", "gap", "chapter"],
        [math.nan, -1.0, 0.0, 2.0, 3.5, 10.0],
        [False, True],
    ):
        yield {
            "Scripts": [left, right],
            "Steps": [step(command, -0.5, position=position, only_before=only_before)],
        }
    for indices, axes in itertools.product(
        itertools.product([-2147483648, -1, 0, 1, 2, 3, 4, 2147483647], repeat=2),
        [None, [], [0], [1], [1, 0]],
    ):
        yield {
            "Scripts": [valid, script([(0.0, 0.0), (0.0, 0.9), (6.0, 0.0), (7.0, 1.0)])],
            "Steps": [step("gap", position=0.0, indices=indices, axes=axes)],
        }
    rng = random.Random(0xC01720)
    for _ in range(4096):
        yield {
            "Scripts": rng.choices(configurations, k=2),
            "Steps": [
                step(
                    rng.choice(
                        ["start", "end", "loop", "clear", "time", "percent", "script-start", "gap", "chapter"]
                    ),
                    rng.choice(numbers),
                    rng.choice(numbers),
                    rng.choice(numbers),
                    rng.choice(numbers),
                    [rng.choice([-1, 0, 1, 2, 3, 2147483647]) for _ in range(2)],
                    rng.choice([None, [], [0], [1]]),
                    bool(rng.randrange(2)),
                )
                for _ in range(32)
            ],
        }


def main():
    if DESTINATION.read_text() != extract():
        raise SystemExit("Media control source differs from untouched upstream")
    count = run(generate(), "--media-controls", "media_controls_probe")
    print(f"Media controls: PASS ({count} sequences; actual UI dispatch excluded)")


if __name__ == "__main__":
    main()
