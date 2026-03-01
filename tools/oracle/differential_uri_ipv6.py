#!/usr/bin/env python3
"""Compare raw URI IPv6 validation, formatting, scope and loopback to .NET 9."""

import itertools
import random

from runtime_probe import run


def units(text):
    encoded = text.encode("utf-16-le", errors="surrogatepass")
    return [int.from_bytes(encoded[index : index + 2], "little") for index in range(0, len(encoded), 2)]


def case(host, prefix="", suffix="", scope=None, loopback=False, cap=None):
    path = units(prefix + host + suffix)
    return {
        "Path": path,
        "Start": len(units(prefix)),
        "End": len(path) if cap is None else len(units(prefix)) + cap,
        "Scope": scope,
        "Loopback": loopback,
    }


def generate():
    addresses = [
        "::",
        "::1",
        "1::",
        "1::2",
        "1:2:3:4:5:6:7:8",
        "::ffff:127.0.0.1",
        "::127.0.0.1",
        "::127.0.0.2",
        "::ffff:0:1",
        "::ffff:0:127.0.0.1",
        "1:2:3:4:0:5efe:192.168.1.2",
        "::1.1.1.010",
        "::1.1.1.099",
        "::1.1.1.0255",
        "",
        ":",
        "1:",
        "1:2",
        "1:2:3:4:5:6:7",
        "1:2:3:4:5:6:7:8:9",
        ":::1",
        "1::2::3",
        "::00000",
        "::256.1.1.1",
        "::1.01.1.1",
        "::1.1.1.00",
    ]
    for address, scope, prefix in itertools.product(
        addresses,
        ["", "%", "%eth0", "%25eth0", "%a\x00\ud800", "%a/b"],
        ["", "/", "/0", "/9", "/00", "/99", "/128", "/a", "/0%id"],
    ):
        for offset in ["", "http://", "\ud800α🦀["]:
            yield case(f"[{address}{scope}{prefix}]", offset, ":80/path", [0xD801], True)
    # Every raw UTF-16 unit at a scope boundary, with the existing reference
    # deliberately distinct from the new scope content.
    for unit in range(65536):
        yield case(f"[fe80::1%{chr(unit)}]", scope=[37, unit], loopback=True)
        yield case(f"[::1/{chr(unit)}]", "http://", scope=[0xD802])
        # The original validator's initial lastSequence=1 can scan embedded
        # IPv4 text in a prefix. Its canonicalizer still reads the actual body.
        yield case(f"[::.{chr(unit)}]", "x1.2.3.4%", scope=[0xD800], loopback=True)
    for prefix, body in itertools.product(
        ["x1.2.3.4%", "x1.2.3.4]", "x1.2.3.4/"],
        ["[::.]", "[::.1]", "[::.g]", "[::./", "[::./99", "[::.1/99", "[::.%", "[::.:"],
    ):
        yield case(body, prefix, scope=[0xD800], loopback=True)
    rng = random.Random(0x6ADD9)
    alphabet = "0123456789abcdefABCDEF:.%/[]xyz\x00\ud800\udfff"
    for index in range(32768):
        words = [rng.choice([0, rng.randrange(65536)]) for _ in range(8)]
        address = ":".join(f"{word:x}" for word in words)
        if index % 2 == 0:
            address = rng.choice(addresses)
        if index % 3 == 0:
            offset = rng.randrange(len(address) + 1)
            address = address[:offset] + rng.choice(alphabet) + address[offset:]
        host = f"[{address}]"
        yield case(host, "http://", ":443/a", loopback=index % 2 == 0)
        yield case(host, "http://", ":443/a", [0], cap=rng.randrange(2, len(host) + 1))


def main():
    count = run(generate(), "--uri-ipv6", "uri_ipv6_probe")
    print(f"URI IPv6 helpers: PASS ({count} cases; full URI construction excluded)")


if __name__ == "__main__":
    main()
