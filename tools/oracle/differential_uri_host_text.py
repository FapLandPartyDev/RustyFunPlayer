#!/usr/bin/env python3
"""Compare invariant casing, DNS canonical text and CLR string identity."""

import itertools
import random

from differential_native_paths import units
from runtime_probe import run


def case(path, operation, start=0, end=None, identity="Normal", loopback=False):
    return {
        "Path": path,
        "Operation": operation,
        "Start": start,
        "End": len(path) if end is None else end,
        "Identity": identity,
        "Loopback": loopback,
    }


def generate():
    # Bind the jointly pinned Rust/category-data mapping to every actual CLR
    # scalar result; no expectations come from Python's Unicode database.
    for scalar in range(0x110000):
        if 0xD800 <= scalar <= 0xDFFF:
            continue
        yield case(units(chr(scalar)), "Lower")
    for unit in range(65536):
        yield case([unit], "Canonical", loopback=True)
        yield case([65, unit], "Canonical")
        yield case([0xD800, unit, 0xDFFF], "Lower", loopback=True)
    for text, suffix in itertools.product(
        [
            "",
            "localhost",
            "loopback",
            "LOCALHOST",
            "LOOPBACK",
            "LOOPBACK",
            "loopbacK",
            "É",
            "AÉ",
            "İ",
            "Aİ",
            "ſ",
            "Aſ",
            "\ud800A\udfff",
            "Aα🦀",
        ],
        ["", ":", ":80", ":ABC", ":a:80", ":\ud800", ":\0"],
    ):
        path = units(text + suffix)
        for start in range(len(path) + 1):
            for end in range(start, len(path) + 1):
                for operation in ["Canonical", "Substring"]:
                    yield case(path, operation, start, end, loopback=True)
    for operation, loopback in itertools.product(["Canonical", "Substring", "Lower"], [False, True]):
        yield case([], operation, identity="EmptyDistinct", loopback=loopback)
        yield case(units("localhost"), operation, identity="Localhost", loopback=loopback)
    rng = random.Random(0xC4519)
    for _ in range(8192):
        path = [rng.randrange(65536) for _ in range(rng.randrange(80))]
        if rng.randrange(2):
            path.insert(0, 65)
        start = rng.randrange(len(path) + 1)
        end = rng.randrange(start, len(path) + 1)
        for operation in ["Canonical", "Substring", "Lower"]:
            yield case(path, operation, start, end, loopback=rng.choice([False, True]))


def main():
    count = run(generate(), "--uri-host-text", "uri_host_text_probe")
    print(f"URI host text: PASS ({count} cases; full host normalization/dispatch excluded)")


if __name__ == "__main__":
    main()
