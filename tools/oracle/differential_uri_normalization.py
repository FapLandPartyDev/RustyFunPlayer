#!/usr/bin/env python3
"""Compare Unicode 15 NFC, URI bidi removal, CLR errors and string identity."""

import itertools
import os
import random

from differential_native_paths import units
from runtime_probe import run


def paths():
    yield [], "Nfc", True
    yield [], "StripBacking", True
    yield [], "StripFresh", True
    for scalar in range(0x110000):
        if not 0xD800 <= scalar <= 0xDFFF:
            yield units(chr(scalar)), "Nfc", False
    for unit in range(65536):
        for operation in ["Nfc", "StripBacking", "StripFresh"]:
            yield [65, unit, 0x200E], operation, False
    for base, first, second in itertools.product(
        ["A", "a", "I", "i", "é", "Å", "α", "ι", "א", "\u1100", "\uac00"],
        range(0x300, 0x370),
        [0x300, 0x315, 0x327, 0x345, 0x34F, 0x301],
    ):
        yield units(base) + [first, second], "Nfc", False
    for text in [
        "",
        "abc",
        "K",
        "A\0\u0301",
        "e\u0301",
        "a\u200e\u0301",
        "\u200e\u200f\u202a\u202e",
        "\u2066\u2067\u2068\u2069",
        "\ufffe",
        "\uffff",
        "\ud800",
        "\udfff",
        "🦀",
        "\ud83f\udffe",
    ]:
        for operation in ["Nfc", "StripBacking", "StripFresh"]:
            yield units(text), operation, False
    rng = random.Random(0xF04C)
    alphabet = units("aAéαKÅ\u0300\u0301\u0315\u0327\u200e\u200f\u202a\u202b\u202c\u202d\u202e\u2066\0") + [
        0xD800,
        0xDC00,
        0xFFFE,
        0xFFFF,
    ]
    for _ in range(8192):
        path = [rng.choice(alphabet) for _ in range(rng.randrange(120))]
        for operation in ["Nfc", "StripBacking", "StripFresh"]:
            yield path, operation, False


def generate():
    for path, operation, distinct in paths():
        yield {"Path": path, "Operation": operation, "DistinctEmpty": distinct}


def main():
    os.environ["DOTNET_SYSTEM_GLOBALIZATION_INVARIANT"] = "0"
    count = run(generate(), "--uri-normalization", "uri_normalization_probe")
    print(f"URI NFC/bidi helpers: PASS ({count} cases; other globalization data/full URI excluded)")


if __name__ == "__main__":
    main()
