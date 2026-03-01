#!/usr/bin/env python3
"""Compare incremental JSON.NET quoted strings, cursor state and source reads."""

import itertools
import random

from differential_json_buffer import operation
from runtime_probe import run


def units(text):
    data = text.encode("utf-16-le", "surrogatepass")
    return [int.from_bytes(data[i : i + 2], "little") for i in range(0, len(data), 2)]


def generate():
    contents = ["", "plain", "α😀", "\ud800x\udfff", "a\0b", "a\rb\nc\r\nd", "\\n\\b\\t\\f\\r\\/\\'\\\"\\\\"]
    escapes = [
        "\\u0000",
        "\\u0041",
        "\\ud800",
        "\\udfff",
        "\\ud800\\udc00",
        "\\ud800\\ud800\\udc00",
        "\\ud800\\u0041",
        "\\ud800\\udfff\\ud800",
        "\\uFFFF",
        "\\u123",
        "\\uZZZZ",
        "\\q",
        "\\",
    ]
    contents += escapes
    for length, tail in itertools.product(
        [1018, 1019, 1020, 1021, 1022, 1023, 1024, 2047], ["\\u0041", "\\ud800\\udc00", "\r\n", "\\n", ""]
    ):
        contents.append("x" * length + tail)
    for content, quote, close, chunk in itertools.product(
        contents, ["'", '"'], [False, True], [0, 1, 3, 17, 1023]
    ):
        text = units(quote + content + (quote if close else ""))
        for errors in [[], [0], [1], [3]]:
            # Initial I/O failure is observed before invoking the string scanner.
            if errors == [0]:
                continue
            yield {
                "Chars": text,
                "MaxChunk": chunk,
                "ErrorCalls": errors,
                "ZeroCalls": [],
                "Operations": [operation("Ensure"), operation("String", ord(quote)), operation("Ensure")],
            }
    rng = random.Random(0x5711321)
    for _ in range(2048):
        quote = rng.choice(["'", '"'])
        text = units(
            quote
            + "".join(rng.choice(["a", "\0", "\r", "\n", *escapes]) for _ in range(rng.randrange(24)))
            + quote
        )
        yield {
            "Chars": text,
            "MaxChunk": rng.choice([0, 1, 3, 7, 1024]),
            "ErrorCalls": [],
            "ZeroCalls": [],
            "Operations": [operation("Ensure"), operation("String", ord(quote)), operation("Ensure")],
        }


if __name__ == "__main__":
    count = run(generate(), "--json-buffer", "json_buffer_probe")
    print(f"JSON strings: PASS ({count} cases; UTF16 values, cursor state and exact reads)")
