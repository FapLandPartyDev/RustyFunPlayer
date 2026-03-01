#!/usr/bin/env python3
"""Compare requested UTF-16 reads and byte I/O with actual .NET9 StreamReader."""

import itertools
import random

from runtime_probe import run


def case(data, chunk=0, requests=(1023, 1, 1024, 0, 2048), errors=(), zeros=(), at=None, crossing=False):
    return {
        "Bytes": list(data),
        "MaxChunk": chunk,
        "Requests": list(requests),
        "ErrorCalls": list(errors),
        "ZeroCalls": list(zeros),
        "ErrorAt": at,
        "FailCrossing": crossing,
    }


def generate():
    values = ["", "a", "ab", "日本語😀", '{"actions":[{}]}', "\0\u017f\u0301", "\ud800x\udfff"]
    encodings = [
        ("utf-8", b""),
        ("utf-8", b"\xef\xbb\xbf"),
        ("utf-16-le", b"\xff\xfe"),
        ("utf-16-be", b"\xfe\xff"),
        ("utf-32-le", b"\xff\xfe\0\0"),
        ("utf-32-be", b"\0\0\xfe\xff"),
    ]
    for text, (encoding, bom), chunk in itertools.product(values, encodings, [0, 1, 2, 3, 4, 7, 1023, 1024]):
        data = bom + text.encode(encoding, errors="surrogatepass")
        for requests in [(0, 1, 1, 2, 0, 1023, 1025), (1023, 1024, 1025, 2048), (4096, 4096)]:
            yield case(data, chunk, requests)
    for length in [1021, 1022, 1023, 1024, 1025, 2047, 2048, 2049]:
        for (encoding, bom), chunk in itertools.product(encodings, [0, 1, 3, 1024]):
            data = bom + ("x" * length + "😀").encode(encoding)
            for errors, zeros, at, crossing in [
                ([], [], None, False),
                ([0], [], None, False),
                ([1], [], None, False),
                ([2], [], None, False),
                ([], [0], None, False),
                ([], [1], None, False),
                ([], [], 1024, False),
                ([], [], 1024, True),
            ]:
                yield case(data, chunk, errors=errors, zeros=zeros, at=at, crossing=crossing)
    for byte in range(256):
        for prefix, suffix, chunk in itertools.product(
            [b"", b"\xef", b"\xff\xfe"], [b"", b"a", b"\x80"], [0, 1, 2]
        ):
            yield case(prefix + bytes([byte]) + suffix, chunk, (1, 2, 3, 1, 1023))
    rng = random.Random(0x5EAD1321)
    for _ in range(4096):
        data = rng.randbytes(rng.randrange(192))
        if rng.randrange(2):
            data = rng.choice(encodings)[1] + data
        requests = [rng.choice([0, 1, 2, 3, 511, 512, 513, 514, 1023, 1025, 2048]) for _ in range(6)]
        yield case(
            data,
            rng.choice([0, 1, 2, 3, 7, 64]),
            requests,
            errors=[rng.randrange(5)] if rng.randrange(4) == 0 else [],
        )


if __name__ == "__main__":
    count = run(generate(), "--text-reader", "text_reader_probe")
    print(f"UTF-16 text reader: PASS ({count} cases; read traces and destination effects)")
