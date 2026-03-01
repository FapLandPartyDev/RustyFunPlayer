#!/usr/bin/env python3
"""Compare full URI percent decoding, malformed UTF-8 and string identity."""

import itertools
import random

from differential_native_paths import units
from runtime_probe import run


def escaped(data, lower=False):
    return units("".join(f"%{byte:02x}" if lower else f"%{byte:02X}" for byte in data))


def paths():
    yield [], True
    for scalar in range(0x110000):
        if not 0xD800 <= scalar <= 0xDFFF:
            yield escaped(chr(scalar).encode("utf-8"), scalar % 2 == 0), False
    for first, second in itertools.product(range(256), repeat=2):
        yield escaped([first, second], first % 2 == 0), False
    for unit in range(65536):
        yield [unit], False
        yield [37, unit, 49], False
        yield [37, 49, unit], False
    for text in [
        "",
        "%",
        "%%",
        "%2",
        "%u1234",
        "%25",
        "%2520",
        "%E2%28%A1",
        "%F0%9f%92",
        "%ED%A0%80",
        "%f4%90%80%80",
        "%C0%AF",
        "%E2%82%AC%ff%F0%9F%A6%80",
        "%ff" * 8192,
    ]:
        yield units(text), False
    rng = random.Random(0xDEC09)
    for _ in range(16384):
        path = []
        for _ in range(rng.randrange(40)):
            path.extend(
                escaped([rng.randrange(256)], rng.choice([False, True]))
                if rng.randrange(2)
                else [rng.randrange(65536)]
            )
        yield path, False


def generate():
    for path, distinct in paths():
        yield {"Path": path, "DistinctEmpty": distinct, "Prefix": [0xD800, 65, 0xDC00]}


def main():
    count = run(generate(), "--uri-unescape", "uri_unescape_probe")
    print(f"URI full percent decoding: PASS ({count} cases; other modes/full URI excluded)")


if __name__ == "__main__":
    main()
