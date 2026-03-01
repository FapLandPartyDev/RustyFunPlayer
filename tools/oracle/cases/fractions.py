"""Deterministic fractions cases from the independent reader audit."""

import json
import unicodedata


def generate():
    out = []

    def add(text, label, kind="json"):
        out.append({"name": str(len(out)) + ":" + label, "kind": kind, "text": text})

    def b(s):
        return '{"actions":[{}],"metadata":{"bookmarks":[{"name":"x","time":' + json.dumps(s) + "}]}}"

    for nz in range(25):
        for digits in ["0", "1", "12", "1234567", "12345678", "9999999", "99999999"]:
            frac = "0" * nz + digits
            add(b("0:0:0." + frac), "frac-leading:" + frac)
            add(b("1:0:0." + frac), "frac-leading-hour:" + frac)
            add(b("0:0:0." + digits + "0" * nz), "frac-trailing:" + digits + "0" * nz)
    for n in [1, 10, 100, 300, 350, 379, 380, 381, 382, 400, 500, 1000, 10000]:
        for sign in ["", "-"]:
            for suffix in ["", ".0", "e0"]:
                v = sign + "1" + "0" * (n - 1) + suffix
                add('{"actions":[{}],"u":' + v + "}", "unknown-integer:" + str(n) + ":" + sign + ":" + suffix)
                add('{"actions":[{"at":' + v + "}]}", "typed-integer:" + str(n) + ":" + sign + ":" + suffix)
    for v in ['""', '" "', "undefined", ",", "null"]:
        for field in ["at", "pos"]:
            add('{"actions":[{"' + field + '":' + v + "}]}", "empty-number:" + field + ":" + v)
        add('{"axes":[{"id":"X9","actions":[' + v + "]}]}", "unknown-axis-action:" + v)
        add('{"axes":[{"id":"X9","actions":[{"at":' + v + "}]}]}", "unknown-axis-at:" + v)
    for s in ["/*a*/", "\0", "\u00a0", " ", "\t", "\r\n"]:
        for pos in ["actions", '"actions"']:
            add("{" + pos + s + ":[{}]}", "key-delimiter:" + repr(s) + ":" + pos)
    # Distinguish Unicode category and scalar-vs-UTF16 behavior for identifiers.
    for ch in [
        "𐐀",
        "𝒜",
        "𐒠",
        "𞓐",
        "𞓑",
        "\u2160",
        "\u00b2",
        "\u0345",
        "\u1885",
        "\u1886",
        "\u2118",
        "\u212e",
        "\u0e33",
        "\u0eb3",
    ]:
        add('{"actions":[{}],' + ch + ":1}", "unicode-key:" + hex(ord(ch)) + ":" + unicodedata.category(ch))
        add('{"actions":[{}],"u":new ' + ch + "(0)}", "unicode-constructor:" + hex(ord(ch)))
    return out
