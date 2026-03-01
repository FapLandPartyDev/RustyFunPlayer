#!/usr/bin/env python3
"""Original JSON.NET buffer/refill operations and exact character source calls."""

import itertools
import random

from runtime_probe import run


def operation(name, value=0, append=False):
    return {"Op": name, "Value": value, "Append": append}


def generate():
    rng = random.Random(0x13B0FF)
    for length, chunk, append in itertools.product(
        [0, 1, 1022, 1023, 1024, 1025, 2047, 2048, 4097], [0, 1, 17, 1023], [False, True]
    ):
        ops = []
        for _ in range(5):
            ops.extend([operation("Ensure", 1023, append), operation("Advance", 1000), operation("Shift")])
        for error, zero in [([], []), ([0], []), ([1], []), ([3], []), ([], [0]), ([], [2])]:
            yield {
                "Chars": [rng.randrange(65536) for _ in range(length)],
                "MaxChunk": chunk,
                "ErrorCalls": error,
                "ZeroCalls": zero,
                "Operations": ops,
            }
    for _ in range(512):
        yield {
            "Chars": [rng.randrange(65536) for _ in range(rng.randrange(5000))],
            "MaxChunk": rng.choice([0, 1, 3, 97, 1024]),
            "ErrorCalls": rng.sample(range(15), rng.randrange(4)),
            "ZeroCalls": rng.sample(range(15), rng.randrange(3)),
            "Operations": [
                operation(
                    rng.choice(["Read", "Ensure", "Advance", "Shift"]),
                    rng.randrange(2049),
                    bool(rng.randrange(2)),
                )
                for _ in range(24)
            ],
        }


if __name__ == "__main__":
    count = run(generate(), "--json-buffer", "json_buffer_probe")
    print(f"JSON text buffer: PASS ({count} cases; exact source reads and state)")
