#!/usr/bin/env python3
"""Compare authority host classification, ports, normalized text and error state."""

import itertools
import random

from differential_native_paths import units
from runtime_probe import run

UNICODE = 0x200000000
IMPLICIT_FILE = 0x20000000
UNC_PATH = 0x10000000


def case(text, scheme="http", flags=0, prefix="", syntax=None):
    path = units(prefix + text)
    return {
        "Path": path,
        "Start": len(units(prefix)),
        "Length": len(path),
        "Flags": flags,
        "Scheme": scheme,
        "RawSyntax": syntax,
    }


def generate():
    hosts = [
        "",
        "a",
        "A",
        "localhost",
        "LOOPBACK",
        "a.-",
        "_",
        "123",
        "1.1.1.099",
        "1.1.1.256",
        "0x7f000001",
        "127.1",
        "[::1]",
        "[::1%id/99]",
        "[::1/128]",
        "[::1",
        ".",
        "..",
        "...",
        "a..b",
        "a" * 63,
        "a" * 64,
        "é",
        "e\u0301",
        "K",
        "a\ud800",
        "a\ufffe",
        "a\u200eb",
    ]
    for host, port, scheme, flags in itertools.product(
        hosts,
        ["", ":", ":80", ":65535", ":65536", ":+80", ":1x", ":80\\x"],
        ["http", "file", "custom", "mailto", "news", "net.pipe"],
        [0, UNICODE, IMPLICIT_FILE, UNICODE | IMPLICIT_FILE | UNC_PATH],
    ):
        for user in ["", "user:pw@", "a@b@"]:
            yield case(user + host + port + "/file?q#f", scheme, flags, scheme + "://")
    for unit in range(65536):
        for path in [[unit, 47, 97], [97, unit, 98], [65, 64, unit, 47]]:
            for flags in [0, UNICODE]:
                yield {
                    "Path": path,
                    "Start": 0,
                    "Length": len(path),
                    "Flags": flags,
                    "Scheme": ["http", "custom", "file"][unit % 3],
                    "RawSyntax": None,
                }
    rng = random.Random(0xA0709)
    bits = [1, 4, 8, 0x80, 0x100, 0x200, 0x400, 0x800, 0x1000, 0x2000, 0x4000, 0x10000, 0x4000000, 0x10000000]
    alphabet = units("aAzZ01239.:@/\\?#%[]+_-é\u0301\0\r\n") + [0xD800, 0xDC00, 0xFFFE]
    for _ in range(16384):
        path = [rng.choice(alphabet) for _ in range(rng.randrange(128))]
        start = rng.randrange(len(path) + 1)
        end = rng.randrange(start, len(path) + 1)
        syntax = sum(bit for bit in bits if rng.randrange(2)) | 0x20000
        yield {
            "Path": path,
            "Start": start,
            "Length": end,
            "Flags": rng.choice([0, UNICODE, IMPLICIT_FILE, UNICODE | IMPLICIT_FILE | UNC_PATH]),
            "Scheme": "custom",
            "RawSyntax": syntax,
        }
    for text in [
        "\ud800" * 8000 + "@a:80/file",
        "\u0080" * 12000 + "@a/file",
        "\u0344" * 40000 + "/file",
        "a:" + "0" * 70000 + "80/file",
        "x1.2.3.4%[::.g]",
        "x1.2.3.4][::.1]",
        "x1.2.3.4][::./",
    ]:
        for flags in [0, UNICODE]:
            yield case(text, flags=flags)
    for text in ["", "/file", "?q", "#f", "\\path"]:
        for flags in [0, UNICODE, IMPLICIT_FILE, UNC_PATH, UNICODE | IMPLICIT_FILE | UNC_PATH]:
            for scheme in ["file", "http", "custom"]:
                yield case(text, scheme, flags)

    for syntax, text, flags in itertools.product(
        [0xFFFFFFFF, 0x80000000, 0x80000001, 0x90031FFD, 0xFFFFFFFF ^ 0x10000000],
        ["", "user@a:80/path", "a:65536/path", "[::1]/path", "é/path", "a\\path", "../path"],
        [0, UNICODE],
    ):
        yield case(text, flags=flags, syntax=syntax)


def main():
    count = run(generate(), "--uri-authority", "uri_authority_probe")
    print(f"URI authority helper: PASS ({count} cases; constructor/LocalPath dispatch excluded)")


if __name__ == "__main__":
    main()
