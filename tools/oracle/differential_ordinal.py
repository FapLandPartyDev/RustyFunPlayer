#!/usr/bin/env python3
"""Compare raw ordinal matches against the actual .NET 9 string methods."""

import argparse
import hashlib
import itertools
import random
import urllib.request

from differential_native_paths import units
from generate_ordinal import SHA256, SOURCE
from runtime_probe import run


def generate(data):
    for line in data.decode("utf-8").splitlines():
        fields = line.split(";")
        original = units(chr(int(fields[0], 16)))
        for field in [12, 13, 14]:
            if not fields[field]:
                continue
            mapped = units(chr(int(fields[field], 16)))
            for left, right in [(original, mapped), (mapped, original)]:
                yield {"Left": left, "Right": right}
                yield {"Left": units("a.") + left, "Right": right}
                yield {"Left": units("a.") + left + units(".b"), "Right": units("A.") + right + units(".B")}
    for unit in range(65536):
        for left, right in [
            ([unit], [unit]),
            ([unit], [unit ^ 32]),
            ([0xD800, unit], [0xD800, unit ^ 32]),
            ([unit, 0xDC00], [unit ^ 32, 0xDC00]),
        ]:
            yield {"Left": left, "Right": right}
    for left, right in itertools.product(
        ["", "k", "K", "K", "s", "S", "ſ", "i", "I", "ı", "İ", "ß", "ẞ", "ᾀ", "ᾈ"], repeat=2
    ):
        yield {"Left": units(left), "Right": units(right)}
    rng = random.Random(0x09D1A1)
    alphabet = units("aAZziIıİkKKsSſßẞ.στςάᾀᾈЯя𐐀𐐨") + [0xD800, 0xDBFF, 0xDC00, 0xDFFF]
    for _ in range(65536):
        left = [rng.choice(alphabet) for _ in range(rng.randrange(64))]
        right = left[rng.randrange(len(left) + 1) :]
        if rng.randrange(2) and right:
            right = right.copy()
            right[rng.randrange(len(right))] ^= 32
        yield {"Left": left, "Right": right}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source")
    args = parser.parse_args()
    if args.source:
        from pathlib import Path

        data = Path(args.source).read_bytes()
    else:
        with urllib.request.urlopen(SOURCE, timeout=30) as response:
            data = response.read()
    if hashlib.sha256(data).hexdigest() != SHA256:
        raise SystemExit("Unicode source checksum mismatch")
    count = run(generate(data), "--ordinal", "ordinal_probe")
    print(f"Ordinal ignore-case matching: PASS ({count} cases; pinned .NET9/ICU72 behavior)")


if __name__ == "__main__":
    main()
