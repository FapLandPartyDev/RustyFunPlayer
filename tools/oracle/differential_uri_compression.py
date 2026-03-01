#!/usr/bin/env python3
"""Compare in-place URI path compression against the actual .NET 9 helper."""

import itertools
import random

from differential_native_paths import units
from runtime_probe import run


def paths():
    for length in range(7):
        for parts in itertools.product("./\\a", repeat=length):
            yield units("".join(parts))
    for unit in range(65536):
        yield [47, unit, 47, 46, 46, 47, unit]
    segments = ["", ".", "..", "...", "....", "a", "a.", ".a", "a..", "%2e", "%2f", "é", "\ud800", "\udfff"]
    rng = random.Random(0xC04F)
    for _ in range(8192):
        result = "".join(
            rng.choice(segments) + rng.choice(["/", "\\", "//", ""]) for _ in range(rng.randrange(16))
        )
        yield units(result)
    for text in [
        "/a//../b",
        "/a///./b",
        "../../../a",
        ".../a",
        "a/../../b",
        "././",
        "../..",
        "a.../b",
        "a/./../.../b",
    ]:
        yield units(text)


def generate():
    for index, path in enumerate(paths()):
        prefix = units(["", "C:", "//host/share", "\ud800α/"][index % 4])
        for scheme in ["http", "file", "custom", "mailto", "news", "vsmacros"]:
            yield {
                "Path": prefix + path + [88, 89],
                "Start": len(prefix),
                "Length": len(prefix) + len(path),
                "Scheme": scheme,
            }


def main():
    count = run(generate(), "--uri-compression", "uri_compression_probe")
    print(f"URI path compression: PASS ({count} cases; URI dispatch/secured-prefix selection excluded)")


if __name__ == "__main__":
    main()
