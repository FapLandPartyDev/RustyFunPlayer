#!/usr/bin/env python3
"""Compare complete absolute parsing flags, rewritten text and offsets."""

import itertools
import random

from differential_native_paths import units
from differential_uri_minimal import generate as minimal_cases
from runtime_probe import run


def generate():
    yield from minimal_cases()
    for scheme, host, ending in itertools.product(
        ["file://", "vsmacros://", "http://", "custom://", "mailto:"],
        ["\u200e", "\u200f", "\u202a", "\u202b", "\u202c", "\u202d", "\u202e", "\u200e\u202a", "user@\u200e"],
        ["", "/", "/file", "?q", "#f", ":80", " ", "\\file"],
    ):
        yield {"Path": units(scheme + host + ending)}
    paths = [
        "",
        "/",
        "/a",
        "/a/../b",
        "/a//b",
        "/a\\b",
        "/a/.",
        "/..",
        "/a%2Fb",
        "/%2e%2e/b",
        "/a%5Cb",
        "/a%20b",
        "/%E2%28%A1",
        "/%%41",
        "/é",
        "/\ud800",
        "/\U00010000",
        "/\U000f0000",
        "/\ufffe",
        "/a#b",
        "/a?b",
        "/a\0b",
        "/a\r\nb",
    ]
    for prefix, path, query, fragment, spaces in itertools.product(
        [
            "http://HOST",
            "http://e\u0301",
            "file:///",
            "file://HOST",
            "custom:",
            "custom://a",
            "mailto:a",
            "news:",
        ],
        paths,
        ["", "?q", "?é", "?\ue000", "?%E2%28%A1"],
        ["", "#f", "#é", "#\ud800"],
        ["", " \t\r\n"],
    ):
        yield {"Path": units(prefix + path + query + fragment + spaces)}
    rng = random.Random(0xC0A905)
    alphabet = units("abAZ019.:@/\\?#%[]+_|-é\u0301\0\r\n\t ") + [0xD800, 0xDC00, 0xFFFE, 0xFFFF]
    for _ in range(16384):
        yield {
            "Path": units(rng.choice(["http://a/", "file:///", "custom:", "mailto:"]))
            + [rng.choice(alphabet) for _ in range(rng.randrange(256))]
        }
    for prefix, character, count in itertools.product(
        ["http://a/", "http://a/?", "http://a/#", "custom:", "file:///", "vsmacros:C:/"],
        ["\ud800", "\ufffe", "\u0080", "%41"],
        [7280, 7281, 10922, 21844, 65500],
    ):
        yield {"Path": units(prefix + character * count)}


def main():
    count = run(generate(), "--uri-components", "uri_components_probe")
    print(f"URI remaining components: PASS ({count} cases; property strings excluded)")


if __name__ == "__main__":
    main()
