#!/usr/bin/env python3
"""Compare IPv6 name/loopback formatting; parsing and scope validation are excluded."""

import itertools
import random

from runtime_probe import run


def generate():
    for mask in range(256):
        for value in [1, 10, 0x5EFE, 0xFFFF]:
            yield {"Words": [value if mask & (1 << index) else 0 for index in range(8)]}
    for first, second, third, last in itertools.product(
        [0, 1], [0, 0xFFFF], [0, 0x5EFE, 0xFFFF], [0, 1, 2, 0x7F00, 0x7FFF, 0xFFFF]
    ):
        yield {"Words": [0, 0, 0, first, second, third, last, 1]}
    rng = random.Random(621893)
    for _ in range(8192):
        yield {"Words": [rng.choice([0, rng.randrange(65536)]) for _ in range(8)]}


def main():
    count = run(generate(), "--uri-ipv6-format", "uri_ipv6_format_probe")
    print(f"IPv6 canonical formatting: PASS ({count} word arrays; parsing/scope/full URI excluded)")


if __name__ == "__main__":
    main()
