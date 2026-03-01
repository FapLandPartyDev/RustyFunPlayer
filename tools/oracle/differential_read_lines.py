#!/usr/bin/env python3
"""Compare StreamReader.ReadLine and mixed reads, including CR refill failures."""

import itertools
import random

from differential_text_reader import case
from differential_text_reader import generate as character_cases
from runtime_probe import run


def generate():
    yield from character_cases()
    encodings = [
        ("utf-8", b""),
        ("utf-8", b"\xef\xbb\xbf"),
        ("utf-16-le", b"\xff\xfe"),
        ("utf-16-be", b"\xfe\xff"),
        ("utf-32-le", b"\xff\xfe\0\0"),
        ("utf-32-be", b"\0\0\xfe\xff"),
    ]
    texts = ["", "\r", "\n", "\r\n", "a\r\nb\rc\nd", "\0😀\r\n日本語\n"]
    texts += [
        "x" * size + ending + "tail"
        for size, ending in itertools.product(
            [1021, 1022, 1023, 1024, 1025, 2047, 2048], ["\r", "\n", "\r\n"]
        )
    ]
    for text, (encoding, bom), chunk, errors in itertools.product(
        texts, encodings, [0, 1, 2, 3, 1023, 1024], [[], [0], [1], [2]]
    ):
        item = case(bom + text.encode(encoding), chunk, (1, 1025, 1, 0, 1, 4096), errors=errors)
        item["Operations"] = ["Line", "Read", "Line", "Line", "Read", "Line"]
        yield item
    rng = random.Random(0x11AE1321)
    for _ in range(1024):
        text = "".join(rng.choice(["a", "\r", "\n", "😀", "\ud800", "\0"]) for _ in range(rng.randrange(128)))
        encoding, bom = rng.choice(encodings)
        item = case(
            bom + text.encode(encoding, errors="surrogatepass"),
            rng.choice([0, 1, 2, 7]),
            (0, 1, 1023, 1, 2048, 0, 512, 1),
            errors=[rng.randrange(4)] if rng.randrange(3) == 0 else [],
            zeros=[rng.randrange(4)] if rng.randrange(4) == 0 else [],
        )
        item["Operations"] = [rng.choice(["Read", "Line"]) for _ in item["Requests"]]
        yield item


if __name__ == "__main__":
    count = run(generate(), "--text-reader", "text_reader_probe")
    print(f"UTF-16 lines and mixed reads: PASS ({count} cases; exact byte reads and follow-up state)")
