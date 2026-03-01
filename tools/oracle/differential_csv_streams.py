#!/usr/bin/env python3
"""Compare unchanged original CSV resource results and exact underlying byte reads."""

import itertools
import random

from differential_text_reader import case
from runtime_probe import run


def generate():
    values = [
        "",
        "0;0.5",
        "0;0.5\r1;1\n2;0\r\n3;0.25",
        "NaN;NaN\n-0;-0\nInfinity;1",
        "bad\n0;0.3\n1;0.7\n0;0.9",
        "\ud800;0\n1;1\n",
        "0;1\0\n1;1",
        "0;0.5\r",
        "0;0.5\n",
        "0;0.5\r\n",
        "0;0.5\r\r1;1",
    ]
    for length in [1017, 1018, 1019, 1020, 1021, 1022, 1023, 1024, 2047, 4097]:
        values.extend(["x" * length + "\r0;0.5", "x" * length + "\r\n0;0.5"])
    encodings = [
        ("utf-8", b""),
        ("utf-8", b"\xef\xbb\xbf"),
        ("utf-16-le", b"\xff\xfe"),
        ("utf-16-be", b"\xfe\xff"),
        ("utf-32-le", b"\xff\xfe\0\0"),
        ("utf-32-be", b"\0\0\xfe\xff"),
    ]
    for text, (encoding, bom), chunk in itertools.product(values, encodings, [0, 1, 3, 1023, 1024]):
        data = bom + text.encode(encoding, "surrogatepass")
        for errors, zeros in [([], []), ([0], []), ([1], []), ([2], []), ([], [0]), ([], [1])]:
            value = case(data, chunk, requests=(), errors=errors, zeros=zeros)
            yield {**value, "Csv": True}
    rng = random.Random(0xC5B0F)
    for _ in range(512):
        lines = [rng.choice(["0;0", "1;1", "2;0,4", "NaN;NaN", "-1;1", "bad", "1;2;3"]) for _ in range(8)]
        value = case(
            rng.choice(["\r", "\n", "\r\n"]).join(lines).encode(),
            rng.choice([0, 1, 3, 17]),
            requests=(),
            errors=[rng.randrange(6)] if rng.randrange(4) == 0 else [],
        )
        yield {**value, "Csv": True}


if __name__ == "__main__":
    count = run(generate(), "--text-reader", "text_reader_probe")
    print(f"CSV stream reader: PASS ({count} cases; resource bits and exact byte-read traces)")
