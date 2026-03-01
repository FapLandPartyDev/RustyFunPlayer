#!/usr/bin/env python3
"""Compare original number token scanning, including every UTF16 terminator."""

import itertools
import random

from differential_json_buffer import operation
from runtime_probe import run


def case(text, chunk=0, errors=(), zeros=()):
    return {
        "Chars": text,
        "MaxChunk": chunk,
        "ErrorCalls": list(errors),
        "ZeroCalls": list(zeros),
        "Operations": [operation("Ensure"), operation("Number"), operation("Ensure")],
    }


def generate():
    for unit in range(65536):
        yield case([48, unit, 57])
    for length, tail, chunk in itertools.product(
        [1021, 1022, 1023, 1024, 1025, 2047, 4097], [[], [0], [44], [0xD800], [32, 57]], [0, 1, 3, 1024]
    ):
        text = [49] * length + tail
        for errors, zeros in [([], []), ([1], []), ([2], []), ([], [1])]:
            yield case(text, chunk, errors, zeros)
    rng = random.Random(0xA0B3121)
    for _ in range(2048):
        text = [
            rng.choice([43, 45, 46, *range(48, 58), 65, 97, 69, 101, 88, 120])
            for _ in range(rng.randrange(1, 128))
        ]
        yield case(text + [rng.randrange(65536)], rng.choice([0, 1, 3, 17]))


if __name__ == "__main__":
    count = run(generate(), "--json-buffer", "json_buffer_probe")
    print(f"JSON number scanning: PASS ({count} cases; token spans, cursor and exact reads)")
