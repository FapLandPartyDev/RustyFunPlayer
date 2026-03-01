#!/usr/bin/env python3
"""Compare local-library filename patterns with actual .NET FileSystemName."""

import itertools
import random

from differential_native_paths import units
from runtime_probe import run


def generate():
    values = [
        "",
        "a",
        "A",
        ".",
        "*",
        "?",
        "\\",
        "<",
        ">",
        '"',
        "..",
        "a.b",
        "ab.c.d",
        "𐐀",
        "𐐨",
        "ſ",
        "S",
        "ı",
        "I",
        "İ",
        "i",
        "ß",
        "ẞ",
        "K",
        "K",
    ]
    patterns = values + [a + b for a, b in itertools.product(values, repeat=2)]
    names = values + ["movie.funscript", "movie.roll.funscript", "movie..funscript", "a\\b", "a?b", "A.B"]
    for pattern, name in itertools.product(patterns, names):
        yield {"Pattern": units(pattern), "Name": units(name)}
    for unit in range(65536):
        for pattern in [[unit], [42, unit], [unit, 42], [92, unit]]:
            yield {"Pattern": pattern, "Name": [unit]}
    rng = random.Random(0xF11E)
    alphabet = units('aAbB.*?<>"\\𐐀𐐨ıİKſß') + [0, 0xD800, 0xDFFF]
    for _ in range(32768):
        yield {
            "Pattern": [rng.choice(alphabet) for _ in range(rng.randrange(35))],
            "Name": [rng.choice(alphabet) for _ in range(rng.randrange(35))],
        }
    for length in [16, 17, 32, 33, 128, 1024]:
        for pattern in ["*a", "<a", ">.", "??", '"*']:
            yield {"Pattern": units(pattern * length), "Name": units("a." * length)}


if __name__ == "__main__":
    count = run(generate(), "--file-pattern", "file_pattern_probe")
    print(f"Win32 filename matching: PASS ({count} cases)")
