#!/usr/bin/env python3
"""Compare IRI ranges, the HasUnicode gate and raw/percent text transformation."""

import itertools
import random

from differential_native_paths import units
from runtime_probe import run


def case(path, query, value=0, start=0, end=None, distinct=False):
    return {
        "Path": path,
        "Query": query,
        "Value": value,
        "Start": start,
        "End": len(path) if end is None else end,
        "DistinctEmpty": distinct,
    }


def escaped(text, lower=False):
    return units("".join(f"%{byte:02x}" if lower else f"%{byte:02X}" for byte in text.encode("utf-8")))


def generate():
    for value in range(0x110000):
        path = units(chr(value))
        prefix = [[], [65], [37, 50, 53], [0xD800]][value % 4]
        for query in [False, True]:
            yield case(prefix + path + [88], query, value, len(prefix), len(prefix) + len(path))
            if not 0xD800 <= value <= 0xDFFF and (value % 128 == 0 or value & 0xFFFF >= 0xFFF0):
                yield case(escaped(chr(value), query), query, value)
    for unit in range(65536):
        yield case([37, unit, 65], unit % 2 == 0, unit)
        yield case([37, 65, unit], unit % 2 != 0, unit)
    for text, query in itertools.product(
        [
            "",
            "%",
            "%%",
            "%%41",
            "%2%41",
            "%c2%%a0",
            "%20%22%7f%00",
            "%E2%28%A1",
            "%f0%9f%a6%80",
            "%ED%A0%80",
            "A\ud800B\udfff",
            "%2520",
            "%F3%B0%80%80",
        ],
        [False, True],
    ):
        yield case(units(text), query)
    for query in [False, True]:
        yield case([], query, distinct=True)
    rng = random.Random(0x1A19)
    for _ in range(8192):
        path = []
        for _ in range(rng.randrange(64)):
            path.extend(units(f"%{rng.randrange(256):02x}") if rng.randrange(2) else [rng.randrange(65536)])
        start = rng.randrange(len(path) + 1)
        end = rng.randrange(start, len(path) + 1)
        for query in [False, True]:
            yield case(path, query, rng.getrandbits(32), start, end)


def main():
    count = run(generate(), "--uri-iri", "uri_iri_probe")
    print(f"URI IRI helpers: PASS ({count} cases; URI dispatch/full LocalPath excluded)")


if __name__ == "__main__":
    main()
