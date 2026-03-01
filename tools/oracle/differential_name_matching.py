#!/usr/bin/env python3
"""Compare complete script-name queries with unchanged DeviceAxisUtils."""

import itertools
import random

from differential_native_paths import units
from runtime_probe import run


def case(extensions, name, media, names, aliases, axes=None, unnamed=False):
    return {
        "Extensions": extensions,
        "Name": name,
        "Media": media,
        "Names": names,
        "Aliases": aliases,
        "Axes": axes if axes is not None else [aliases, [units("*")], [], [None]],
        "Unnamed": unnamed,
    }


def generate():
    aliases = [None, [], units("*"), units("roll"), units("ROLL"), units("a.roll"), [0xDC00]]
    names = [
        None,
        [],
        *map(
            units,
            [
                "movie",
                "movie.funscript",
                "movie.roll.funscript",
                "movie.a.roll.funscript",
                "dir/movie.ROLL.funscript",
                "movie..funscript",
                "movie.𐐀.funscript",
                "dir\\movie.roll.funscript",
                ".roll",
                "movie.",
            ],
        ),
    ]
    extensions = [
        [],
        [[]],
        [units(".roll")],
        [units(".roll"), units(".a.roll")],
        [units(".a.roll"), units(".roll")],
        [[46, 0xDC00]],
    ]
    for cache, name, media, alias in itertools.product(extensions, names, names, aliases):
        yield case(cache, name, media, names, [alias, alias])
    for unit in range(65536):
        name = units("movie.") + [unit] + units(".funscript")
        yield case([[46, unit]], name, units("movie.mp4"), [name], [[unit]])
    rng = random.Random(0x1321)
    alphabet = units("aA.*/\\rRoOlLiIıİKß𐐀𐐨") + [0, 0xD800, 0xDFFF]

    def text():
        return None if rng.randrange(12) == 0 else [rng.choice(alphabet) for _ in range(rng.randrange(28))]

    for _ in range(8192):
        names = [text() for _ in range(rng.randrange(12))]
        if names and rng.randrange(2):
            names.append(names[0])
        cache = [[46] + (text() or []) for _ in range(rng.randrange(5))]
        cache = list(dict.fromkeys(tuple(extension) for extension in cache))
        yield case(
            cache,
            text(),
            text(),
            names,
            [text() for _ in range(rng.randrange(5))],
            unnamed=bool(rng.randrange(2)),
        )


if __name__ == "__main__":
    count = run(generate(), "--name-matching", "name_matching_probe")
    print(f"Complete name matching: PASS ({count} cases; supplied ordered cache)")
