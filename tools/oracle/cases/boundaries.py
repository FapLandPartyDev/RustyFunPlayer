"""Deterministic boundaries cases from the independent reader audit."""

import itertools
import json


def generate():
    out = []

    def add(kind, text, label):
        out.append({"name": str(len(out)) + ":" + label, "kind": kind, "text": text})

    def action(v):
        return '{"actions":[{"at":' + v + ',"pos":50}]}'

    def book(v):
        return '{"actions":[{}],"metadata":{"bookmarks":[{"name":' + v + ',"time":"0"}]}}'

    prefixes = [
        "",
        " ",
        "\t",
        "\u00a0",
        "\u0085",
        "\ufeff",
        "\u001c",
        "+",
        "-",
        "+ ",
        "- ",
        "(",
        "( ",
        "¤",
        "¤ ",
        "+¤",
        "+ ¤",
        "¤+",
        "¤ +",
        "(¤",
        "¤(",
        "¤ (",
        "(-",
        "(+",
        "+(",
        "-(",
        "((\t",
    ]
    suffixes = [
        "",
        " ",
        "\t",
        "\u00a0",
        "\u0085",
        "\ufeff",
        "\0",
        "\0\0",
        "\0 ",
        "-",
        "+",
        " -",
        " +",
        ")",
        " )",
        "¤",
        "¤ ",
        "-¤",
        "+¤",
        "¤-",
        "¤+",
        "¤ -",
        "¤ +",
        ")¤",
        "¤)",
        ") ¤",
        "¤ )",
        "-)",
        ")-",
        "))",
    ]
    for p, n, s in itertools.product(prefixes, ["1", "0", "1.25", "1e2", "NaN", "Infinity"], suffixes):
        v = p + n + s
        add("csv", v + ";0.5", "csv:" + repr(v))
    for p, n, s in itertools.product(
        prefixes,
        ["1", "0", "1.25", "1e2", "NaN", "Infinity", ",100", "1,2", "1,,2", "1,.2", "1.2,3", "1,", "1e1,2"],
        suffixes[:14],
    ):
        v = p + n + s
        add("json", action(json.dumps(v)), "json-number-string:" + repr(v))
    nums = [
        "1",
        "01",
        "08",
        "010",
        "0x10",
        "0Xabcdef",
        "0xFFFFFFFFFFFFFFFF",
        "0x10000000000000000",
        "-0x10",
        "+1",
        "+0",
        "1.",
        ".1",
        "-.1",
        "-.",
        "00.5",
        "01.5",
        "1e2",
        "1E+2",
        "1e-2",
        "1e999",
        "1e-999",
        "0e999",
        "NaN",
        "+NaN",
        "-NaN",
        "Infinity",
        "+Infinity",
        "-Infinity",
        "nan",
        "null",
        "undefined",
        "true",
        "false",
        "new Date(0)",
        "123456789012345678901234567890123456789012345678901234567890",
    ]
    for n in nums:
        for fn, tag in [(action, "action"), (book, "name")]:
            add("json", fn(n), tag + ":" + n)
        add("json", '{"actions":[{}],"unknown":' + n + "}", "unknown:" + n)
    # TimeSpan: representative delimiters, padded fields and day/hour overflow.
    vals = ["0", "1", "23", "24", "25", "59", "60", "99", "10675199", "2147483647", "000000001"]
    spans = set(vals)
    for a, b in itertools.product(vals, repeat=2):
        for sep in [":", ".", " :", ": ", "::"]:
            spans.add(a + sep + b)
    for a, b, c in itertools.product(
        ["0", "1", "23", "24", "25", "59", "60"], ["0", "1", "23", "24", "59", "60"], ["0", "1", "59", "60"]
    ):
        for suffix in ["", ".0", ".0000000", ".0000001", ".1", ".12345678"]:
            spans.add(a + ":" + b + ":" + c + suffix)
    for a, b, c, d in itertools.product(
        ["0", "1", "10675199"], ["0", "1", "23", "24"], ["0", "1", "59", "60"], ["0", "1", "59", "60"]
    ):
        spans.add(a + ":" + b + ":" + c + ":" + d)
        spans.add(a + "." + b + ":" + c + ":" + d)
    for v in [
        "00:00:.5",
        "00:00:01.",
        " 1 ",
        "\u00a01\u00a0",
        "+1",
        "-0",
        "- 1",
        "1.02:03",
        "1.2:3",
        "1:2.3",
        "25:01:02.0",
        "24:0:0.0",
        "10675199.02:48:05.4775807",
        "-10675199.02:48:05.4775808",
        "10675199:02:48:05.4775807",
    ]:
        spans.add(v)
    for v in sorted(spans):
        for sign in ["", "-"]:
            s = sign + v
            add(
                "json",
                '{"actions":[{}],"metadata":{"bookmarks":[{"name":"probe","time":' + json.dumps(s) + "}]}}",
                "timespan:" + repr(s),
            )
    # Unknown values and map/array syntax mutations.
    for v in [
        "new Date()",
        "new ()",
        "new 1(0)",
        "new _(0)",
        "new A_B(0)",
        "new A.B(0)",
        "new NaN(0)",
        "new Date(undefined)",
        "new Date(,)",
        "new Date(1,)",
        "new Date(new Date(0))",
        "[1,,2]",
        "[,1]",
        "[1,]",
        "[,,]",
        '{"a":}',
        '{"a":,}',
        '{"a":,1:2}',
        '{"a":undefined}',
        '{"a":new Date(0)}',
    ]:
        add("json", '{"actions":[{}],"unknown":' + v + "}", "unknownsyntax:" + v)
    for key in ["π", "½", "Ⅳ", "\u0345", "é", "1a", "$", "_", "a-b", "a.b", "a\u200c", "\u2160"]:
        add("json", '{"actions":[{}],' + key + ":1}", "unquotedkey:" + key)
    for d in [60, 61, 62, 63, 64, 65, 66]:
        add("json", '{"actions":[{}],"unknown":' + "[" * d + "0" + "]" * d + "}", "depth:" + str(d))
    for s in ["\0", "\u00a0", "\u0085", "\ufeff", "\u001c", "/*a*/", "//a\n"]:
        add("json", s + '{"actions":[{}]}', "leadspace:" + repr(s))
        add("json", '{"actions":' + s + "[{}]}", "innerspace:" + repr(s))
        add("json", '{"actions":[{"at":1' + s + ',"pos":50}]}', "numspace:" + repr(s))
        add(
            "json",
            '{"actions":[{}],"metadata":{"bookmarks":[{"name":true' + s + ',"time":"0"}]}}',
            "literalspace:" + repr(s),
        )
    return out
