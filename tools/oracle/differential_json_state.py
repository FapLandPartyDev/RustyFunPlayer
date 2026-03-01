#!/usr/bin/env python3
"""Compare real JsonReader token/container state and raw UTF16 paths."""

import itertools
import random

from differential_json_strings import units
from runtime_probe import run


def operation(token=None, name=None, update=True, op="Set"):
    return {"Op": op, "Token": token, "Name": name, "UpdateIndex": update}


def generate():
    for sign in [[], [45], [8722], [1564, 45], [0xD800], [0, 93, 39], units("minus")]:
        yield {
            "MaxDepth": 64,
            "Multiple": False,
            "NegativeSign": sign,
            "Operations": [
                operation("StartArray"),
                operation(op="Base"),
                operation("StartArray"),
                operation(op="Base"),
                operation("EndArray"),
                operation("EndArray"),
            ],
        }
    names = [None, [], units("plain"), units("a.b"), units("a/b"), units("a'b"), units('a"b'), [0xD800], [0]]
    for unit in range(65536):
        names.append([97, unit, 98])
    for name in names:
        yield {
            "MaxDepth": 64,
            "Multiple": False,
            "Operations": [
                operation("StartObject"),
                operation("PropertyName", name),
                operation("StartArray"),
                operation("Null"),
                operation("Comment"),
                operation("EndArray"),
                operation("EndObject"),
            ],
        }
    for maximum, multiple, length in itertools.product(
        [1, 2, 64, None], [False, True], [1, 2, 63, 64, 65, 66, 129]
    ):
        yield {
            "MaxDepth": maximum,
            "Multiple": multiple,
            "Operations": [operation("StartArray")] * length + [operation("EndArray")] * length,
        }
    rng = random.Random(0x57A7E1321)
    tokens = [
        "None",
        "StartObject",
        "StartArray",
        "StartConstructor",
        "PropertyName",
        "Comment",
        "Integer",
        "Float",
        "String",
        "Boolean",
        "Null",
        "Undefined",
        "Date",
        "Raw",
        "Bytes",
        "EndObject",
        "EndArray",
        "EndConstructor",
    ]
    for _ in range(2048):
        ops = []
        for _ in range(rng.randrange(1, 65)):
            ops.append(
                operation(
                    rng.choice(tokens),
                    rng.choice(names[:9]),
                    bool(rng.randrange(2)),
                    rng.choice(["Set", "Set", "Set", "Post", "Base", "Close"]),
                )
            )
        yield {
            "MaxDepth": rng.choice([1, 2, 3, 64, None]),
            "Multiple": bool(rng.randrange(2)),
            "Operations": ops,
        }


if __name__ == "__main__":
    count = run(generate(), "--json-state", "json_state_probe")
    print(f"JSON reader state: PASS ({count} cases; state, depth, paths and error mutations)")
