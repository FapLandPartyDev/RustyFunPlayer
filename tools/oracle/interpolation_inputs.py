"""Reproduce the independently reviewed interpolation input corpus, without expected outputs."""

import itertools
import json
import random
import struct


def bits(value):
    return struct.pack(">d", value).hex()


def generate():
    modes = {
        "hermite": [0.0, 0.2, 1.0, 0.8, 0.1, 0.3, 0.4],
        "pchip": [-1.0, 0.1, 0.0, 0.2, 1.0, 0.8, 2.0, 0.9, 0.4],
        "linear": [0.0, 0.2, 1.0, 0.8, 0.4],
        "makima": [-2.0, 0.1, -1.0, 0.2, 0.0, 0.3, 1.0, 0.7, 2.0, 0.8, 3.0, 0.9, 0.4],
    }
    special = [
        "7ff8000000000042",
        "fff8000000000100",  # distinct quiet NaNs
        "7ff0000000000021",
        "fff0000000000084",  # distinct signaling NaNs
        "7ff0000000000000",
        "fff0000000000000",  # infinities
        "0000000000000000",
        "8000000000000000",  # signed zeroes
    ]
    cases = []
    for mode, values in modes.items():
        base = list(map(bits, values))
        cases.append({"mode": mode, "args": base, "name": "finite"})
        for index in range(len(values)):
            for value in special:
                arguments = base.copy()
                arguments[index] = value
                cases.append({"mode": mode, "args": arguments, "name": f"single-{index}-{value}"})
        for left, right in itertools.combinations(range(len(values)), 2):
            for first, second in itertools.product(special, repeat=2):
                arguments = base.copy()
                arguments[left], arguments[right] = first, second
                cases.append(
                    {
                        "mode": mode,
                        "args": arguments,
                        "name": f"pair-{left}-{right}-{first}-{second}",
                    }
                )
    random_source = random.Random(784153)
    for _ in range(10000):
        mode = random_source.choice(list(modes))
        arguments = [
            random_source.choice(special + [bits(random_source.random() * 4 - 2)]) for _ in modes[mode]
        ]
        cases.append({"mode": mode, "args": arguments, "name": "random"})
    return "".join(json.dumps(case) + "\n" for case in cases).encode()
