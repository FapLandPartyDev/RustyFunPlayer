#!/usr/bin/env python3
"""Compare the exact URI properties consumed by the media resource builder."""

import itertools

from differential_native_paths import units
from differential_uri_components import generate as component_cases
from runtime_probe import run


def generate():
    yield from component_cases()
    for prefix, path in itertools.product(
        ["file:///", "file://HOST/", "net.pipe://a/", "net.tcp://a/", "http://a/"],
        ["./%%2e/", "./%%2f../a", "./%%5c../a", "./%g%2f../a", "./%%%2f../a", "./%25%2f../a"],
    ):
        yield {"Path": units(prefix + path)}
    for unit in range(65536):
        for suffix in [[37, 103, unit], [37, unit, 103]]:
            yield {"Path": units("file:///./") + suffix + units("/a")}
    for prefix, path, tail in itertools.product(
        [
            "http://HOST",
            "file:///",
            "file://HOST",
            "custom:",
            "custom://a",
            "mailto:a",
            "vsmacros:C:/",
            "C:/",
            "\\\\HOST\\",
        ],
        [
            "",
            "/",
            "/..",
            "/a/../",
            "/a/../../b",
            "/.//../a",
            "/a/.",
            "/a//b",
            "/a\\b",
            "/a%2Fb",
            "/a%5Cb",
            "/%2e%2e/b",
            "/a/%2e%2E/b",
            "/%2f../b",
            "/%5c../b",
            "/%252e%252e/b",
            "/a%2f%2e%2e%2fb",
        ],
        ["", "?q", "#f", " \t\r\n"],
    ):
        yield {"Path": units(prefix + path + tail)}


def main():
    count = run(generate(), "--uri-resource", "uri_resource_probe")
    print(f"URI resource properties: PASS ({count} cases; complete builder integration excluded)")


if __name__ == "__main__":
    main()
