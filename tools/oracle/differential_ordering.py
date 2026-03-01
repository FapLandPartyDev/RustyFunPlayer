#!/usr/bin/env python3
"""Compare original LINQ index sorting, including nontransitive collation matrices."""

import itertools
import random

from runtime_probe import run


def generate():
    matrices = [
        [[0]],
        [[0, 0], [0, 0]],
        [[0, -1], [1, 0]],
        [[0, 1], [-1, 0]],
        [[0, 0, 0], [0, 0, -1], [0, 1, 0]],
        [[0, 0, -1], [0, 0, 0], [1, 0, 0]],
        [[-1, 0], [-1, -1]],
        [[1, 1], [1, 1]],
    ]
    for matrix, length in itertools.product(matrices, [0, 1, 2, 3, 15, 16, 17, 31, 32, 33, 64, 129, 1024]):
        for offset in range(len(matrix)):
            ids = [(index + offset) % len(matrix) for index in range(length)]
            yield {"Ids": ids, "Matrix": matrix}
            yield {"Ids": list(reversed(ids)), "Matrix": matrix}
    rng = random.Random(0x0D3121)
    for _ in range(2048):
        size = rng.randrange(1, 9)
        matrix = [[rng.choice([-1, 0, 1]) for _ in range(size)] for _ in range(size)]
        yield {"Ids": [rng.randrange(size) for _ in range(rng.randrange(129))], "Matrix": matrix}


if __name__ == "__main__":
    count = run(generate(), "--ordering", "ordering_probe")
    print(f"LINQ ordering: PASS ({count} cases; exact comparator traces)")
