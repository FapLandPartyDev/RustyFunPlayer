#!/usr/bin/env python3
"""Compare URI DNS/UNC labels and output lengths against the actual .NET 9 helpers."""

import itertools
import random

from differential_native_paths import units
from runtime_probe import run


def paths():
    for unit in range(65536):
        yield [unit]
        yield [97, unit, 98]
        yield [97, 46, unit, 46, 98]
    for text, count, suffix in itertools.product(
        ["a", "é", "α", "🦀", "\ud800", "aé", "aα"],
        range(70),
        ["", ".", "..", ".valid", ":80", "/path", "\\path", "?query", "#fragment"],
    ):
        yield units(text * count + suffix)
    for text in [
        "",
        "-a",
        "_a",
        ".a",
        "a-",
        "a_",
        "127.0.0.1",
        "a\u3002b",
        "a\uff0eb",
        "a\uff61b",
        "a%61",
        "a..b",
        "a.-",
        "a._",
        "a.-.b",
        "a.b.-",
        "a.b._",
        "123.a",
        "a.123",
        "_",
        "-",
        "a" * 257,
    ]:
        yield units(text)
    rng = random.Random(0xD059)
    alphabet = units("aAzZ012.-_:/\\?#@%[\0\t\r\n éα\u0080\u009f\u00a0\u3002\uff0e\uff61") + [
        0xD800,
        0xDC00,
        0xFFFF,
    ]
    for _ in range(8192):
        yield [rng.choice(alphabet) for _ in range(rng.randrange(120))]


def generate():
    for path in paths():
        for iri, not_implicit in itertools.product([False, True], repeat=2):
            yield {"Path": path, "Iri": iri, "NotImplicit": not_implicit}


def main():
    count = run(generate(), "--uri-dns", "uri_dns_probe")
    print(f"URI DNS/UNC label validation: PASS ({count} cases; canonicalization/full URI excluded)")


if __name__ == "__main__":
    main()
