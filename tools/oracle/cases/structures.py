"""Deterministic structures cases from the independent reader audit."""

import itertools
import json
import random


def generate():
    r = random.Random(16719)
    out = []

    def add(kind, text, label):
        out.append({"name": str(len(out)) + ":" + label, "kind": kind, "text": text})

    def a(v):
        return '{"actions":[{"at":' + v + ',"pos":50}]}'

    def b(v):
        return '{"actions":[{}],"metadata":{"bookmarks":[{"name":' + v + ',"time":"0"}]}}'

    def unknown(v):
        return '{"actions":[{}],"unknown":' + v + "}"

    # Finite grammar: all short sign/currency/parenthesis/whitespace prefix and suffix strings.
    tokens = ["+", "-", "¤", "(", ")", " ", "\t", "\u00a0", "\0"]
    fragments = (
        [""]
        + tokens
        + ["".join(t) for t in itertools.product(tokens, repeat=2)]
        + ["".join(r.choices(tokens, k=r.randrange(3, 7))) for _ in range(300)]
    )
    for _ in range(35000):
        s = (
            r.choice(fragments)
            + r.choice(["1", "0", "1.2", ".5", "1e2", "1e-2", "Infinity", "NaN"])
            + r.choice(fragments)
        )
        add("csv", s + ";0.5", "csv:" + repr(s))
        add("json", a(json.dumps(s)), "quotednumber:" + repr(s))
    # Lexical/JSON.NET typed read differences.
    for tok in [
        "null",
        "undefined",
        "",
        ",",
        "new Date(0)",
        "true",
        "false",
        "0x000",
        "00",
        "NaN",
        "-Infinity",
        '""',
    ]:
        for field in ["actions", "axes", "metadata"]:
            add("json", '{"actions":[{}],"' + field + '":' + tok + "}", "typed:" + field + ":" + tok)
        for field in ["bookmarks", "chapters"]:
            add(
                "json",
                '{"actions":[{}],"metadata":{"' + field + '":' + tok + "}}",
                "typed:" + field + ":" + tok,
            )
        for field in ["name", "time"]:
            add(
                "json",
                '{"actions":[{}],"metadata":{"bookmarks":[{"' + field + '":' + tok + "}]}}",
                "typed:" + field + ":" + tok,
            )
        add("json", '{"axes":[{"id":' + tok + ',"actions":[{}]}]}', "typed:id:" + tok)
    for q in ["", '"']:
        for s in [
            "1.",
            "1e400",
            "0.000e-0",
            "0x10",
            "0X10",
            "0xF",
            "0x",
            "00",
            "00.5",
            "010",
            "08",
            "0x0000000000000000000000000001",
            "0x10000000000000000",
            "0" + "0" * 500 + "1",
            "1" + "0" * 500,
            "-0" + "0" * 100 + "1",
        ]:
            for fn, tag in [(a, "number"), (b, "name"), (unknown, "unknown")]:
                add("json", fn(q + s + q), tag + ":" + q + s + q)
    for ch in ["\u017f", "\u0131", "\u212a"]:
        for key in ["actions", "axes", "pos", "metadata", "bookmarks", "chapters", "startTime", "time"]:
            for target in ["s", "i", "k"]:
                if target not in key:
                    continue
                changed = key.replace(target, ch)
                if key == "pos":
                    text = '{"actions":[{"at":1000,"' + changed + '":50}]}'
                elif key == "actions":
                    text = '{"' + changed + '":[{}]}'
                elif key == "axes":
                    text = '{"' + changed + '":[{"id":"L0","actions":[{}]}]}'
                elif key == "metadata":
                    text = '{"actions":[{}],"' + changed + '":{"bookmarks":[{"time":"1"}]}}'
                elif key in ["bookmarks", "chapters"]:
                    text = '{"actions":[{}],"metadata":{"' + changed + '":[{}]}}'
                else:
                    text = '{"actions":[{}],"metadata":{"bookmarks":[{"' + changed + '":"1"}]}}'
                add("json", text, "casekey:" + changed)
    # Structural mutations near EOF, duplicate commas and comments.
    base = [
        '{"actions":[{}]}',
        '{"actions":[{"at":1,"pos":50}]}',
        '{"actions":[{}],"metadata":{"bookmarks":[{"name":"x","time":"1"}]}}',
    ]
    for text in base:
        for i in range(len(text)):
            add("json", text[:i], "truncate:" + str(i))
            if text[i] in ",:{}[]":
                for s in [",", ":", "/*x*/", "//x\n", "\0", " ", "[", "]", "{", "}"]:
                    add("json", text[:i] + s + text[i:], "insert:" + repr(s) + ":" + str(i))
    # TimeSpan syntax fuzz with weighted short valid tokens.
    values = [
        "0",
        "1",
        "2",
        "23",
        "24",
        "25",
        "59",
        "60",
        "99",
        "000000001",
        "2147483647",
        "10675199",
        "9223372036854775807",
    ]
    for _ in range(8000):
        text = r.choice(["", "-", "+", " ", " -"]) + r.choice(values)
        for _ in range(r.randrange(1, 5)):
            text += r.choice([":", ":", ":", ".", ".", " .", ": ", " :", ","]) + r.choice(values)
        text += r.choice(
            ["", "", ".0", ".0000000", ".0000001", ".1234567", ".12345678", " ", "\t", "\u00a0", "\0"]
        )
        add(
            "json",
            '{"actions":[{}],"metadata":{"bookmarks":[{"time":' + json.dumps(text) + "}]}}",
            "timespan:" + repr(text),
        )
    # Unicode handling in strings and keys, constructors and delimiter chars.
    for x in [
        "\\uD800",
        "\\uDC00",
        "\\uD800\\uD800",
        "\\uD800\\uDC00",
        "\\uD800x",
        "\\uD800\\u0061",
        "\\uDC00\\uD800",
        "\\uD800\\uDC00\\uDC00",
        "\\u0000",
        "\\v",
        "\\0",
        "\\a",
        "\\x41",
        "\\\n",
        "\\\r\n",
    ]:
        add("json", b('"' + x + '"'), "escape:" + x)
    for c in range(0, 160):
        if c in [34, 92]:
            continue
        add("json", b('"a' + chr(c) + 'b"'), "rawstring:" + hex(c))
        add("json", a("1" + chr(c)), "numdelim:" + hex(c))
        add("json", b("true" + chr(c)), "booldelim:" + hex(c))
    for ctor in ["Date", "A", "1", "", "_", "$", "A_B", "A1", "A١", "A\u2160", "Å", "A.B"]:
        for arg in ["", "0", ",", "1,", "undefined", "new Date(0)", "[1,,2]"]:
            add("json", unknown("new " + ctor + "(" + arg + ")"), "constructor:" + ctor + ":" + arg)
    return out
