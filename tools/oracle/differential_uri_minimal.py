#!/usr/bin/env python3
"""Compare the original absolute URI constructor's minimal parsing stage."""

import itertools
import random

from differential_native_paths import units
from runtime_probe import run


def case(text, distinct_empty=False):
    return {"Path": units(text), "DistinctEmpty": distinct_empty}


def generate():
    yield case("")
    yield case("", distinct_empty=True)
    schemes = [
        "http",
        "https",
        "file",
        "ftp",
        "mailto",
        "news",
        "nntp",
        "uuid",
        "ldap",
        "net.tcp",
        "net.pipe",
        "vsmacros",
        "custom",
        "X",
        "",
    ]
    bodies = [
        "",
        "a",
        "a/file",
        "a:80/file",
        "a:65536/file",
        "a\\file",
        "a?q#f",
        "user:pw@HOST/file",
        "[::1]/file",
        "[::1%scope]/file",
        "[::1/128]/file",
        "127.1/file",
        "1.1.1.099/file",
        "localhost/file",
        "LOOPBACK/file",
        "e\u0301/file",
        "a\u200eb/file",
        "a\ufffe/file",
        "a\ud800/file",
        "C:/file",
        "C|/file",
        "C:\\file",
        "C:",
        "C|",
        "C:x",
        "?q",
        "#f",
    ]
    slashes = [""] + ["/" * count for count in range(1, 8)]
    slashes += ["\\" * count for count in range(1, 8)]
    slashes += ["".join(value) for count in range(2, 5) for value in itertools.product("/\\", repeat=count)]
    for scheme, prefix, body, trailing in itertools.product(
        schemes, slashes, bodies, ["", " ", "\r\n", "\t ", "\u00a0"]
    ):
        yield case(scheme + ":" + prefix + body + trailing)
    for leading, prefix, body in itertools.product(
        ["", " ", "\t\r\n", "\0", "\u00a0"],
        ["", "/", "//", "///", "\\", "\\\\", "/\\", "\\/", "C:/", "C|/", "C:\\"],
        bodies,
    ):
        yield case(leading + prefix + body)
    for unit in range(65536):
        for prefix in ["http://", "file:///", "custom:", "mailto:"]:
            yield {"Path": units(prefix) + [unit] + units("/file"), "DistinctEmpty": False}
    for length in [0, 1, 2, 63, 64, 255, 256, 1023, 1024, 65518, 65519, 65520]:
        for prefix, fill in itertools.product(
            ["http://", "file:///", "custom:", "mailto:"], ["a", "\u0344", "\ud800"]
        ):
            yield case(prefix + fill * max(0, length - len(prefix)))
    rng = random.Random(0xA1150)
    alphabet = units("abAZ0139.:@/\\?#%[]+_|-é\u0301\0\r\n\t ") + [0xD800, 0xDC00, 0xFFFE]
    for _ in range(32768):
        prefix = rng.choice(schemes) + ":" + rng.choice(slashes)
        yield {
            "Path": units(prefix) + [rng.choice(alphabet) for _ in range(rng.randrange(96))],
            "DistinctEmpty": False,
        }


def main():
    count = run(generate(), "--uri-minimal", "uri_minimal_probe")
    print(f"URI minimal constructor: PASS ({count} cases; remaining components/getters excluded)")


if __name__ == "__main__":
    main()
