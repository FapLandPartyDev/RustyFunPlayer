#!/usr/bin/env python3
"""Compare JSON.NET keyword/comment scan results, cursor state and refill calls."""

import itertools
import random

from differential_json_buffer import operation
from differential_json_strings import units
from runtime_probe import run


def case(text, op, word=0, chunk=0, errors=(), prefix=()):
    return {
        "Chars": list(prefix) + text,
        "MaxChunk": chunk,
        "ErrorCalls": list(errors),
        "ZeroCalls": [],
        "Operations": [
            operation("Ensure", len(prefix)),
            operation("Advance", len(prefix)),
            operation(op, word),
            operation("Ensure"),
        ],
    }


def generate():
    for unit in range(65536):
        yield case(units("null") + [unit, 97], "Keyword", 2)
        yield case([47, 42, unit, 42, 47], "Comment")
    words = ["true", "false", "null", "undefined", "NaN", "Infinity", "-Infinity", "new"]
    for index, word in enumerate(words):
        for suffix, chunk, op in itertools.product(
            ["", " ", ")", "/*a*/", "//x", "/", "/x", "x", "\0"],
            [0, 1, 3],
            ["Keyword", "KeywordCtor", "MatchValue"],
        ):
            for errors in [[], [1], [2]]:
                yield case(units(word + suffix), op, index, chunk, errors)
        for length in range(len(word)):
            yield case(units(word[:length]), "Keyword", index)
    comments = [
        "/",
        "//",
        "/*",
        "//\n",
        "//\r\n",
        "/*\r\n*/",
        "/**/",
        "/*a\0b*/",
        "/*😀*/",
        "/x",
        "/*a/*b*/c*/",
        "//x\r",
        "/*a*",
        "//x\nnext",
    ]
    for text, chunk, errors in itertools.product(comments, [0, 1, 2, 3], [[], [1], [2], [3]]):
        yield case(units(text), "Comment", chunk=chunk, errors=errors)
    for offset, text, chunk in itertools.product(
        [920, 921, 1020, 1021, 1022], ["null/*x*/", "/*x\r\n*/", "//x\n"], [0, 1, 1023]
    ):
        yield case(
            units(text), "Comment" if text.startswith("/") else "Keyword", 2, chunk, prefix=[32] * offset
        )
    rng = random.Random(0xC0AA1321)
    for _ in range(1024):
        body = [rng.choice([0, 10, 13, 42, 47, rng.randrange(65536)]) for _ in range(rng.randrange(64))]
        yield case([47, rng.choice([42, 47])] + body + [42, 47], "Comment", chunk=rng.choice([0, 1, 3, 17]))


if __name__ == "__main__":
    count = run(generate(), "--json-buffer", "json_buffer_probe")
    print(f"JSON keywords and comments: PASS ({count} cases; raw values, cursor and exact reads)")
