"""Deterministic lexemes cases from the independent reader audit."""

import json
import random


def generate():
    out = []
    r = random.Random(98332)

    def add(text, label):
        out.append({"name": str(len(out)) + ":" + label, "kind": "json", "text": text})

    def a(v):
        return '{"actions":[{"at":' + v + ',"pos":50}]}'

    def b(v):
        return '{"actions":[{}],"metadata":{"bookmarks":[{"name":' + v + ',"time":"0"}]}}'

    def u(v):
        return '{"actions":[{}],"u":' + v + "}"

    def t(s):
        return '{"actions":[{}],"metadata":{"bookmarks":[{"time":' + json.dumps(s) + "}]}}"

    for esc in [
        "+001",
        "+000",
        "-001",
        "00+1",
        " 001",
        "001 ",
        "+D80",
        "+FFF",
        "FFFF",
        "d800",
        "dc00",
        "+abc",
    ]:
        for fn, kind in [(b, "name"), (u, "unknown")]:
            add(fn('"\\u' + esc + '"'), "escape:" + kind + ":" + esc)
    for digits in [
        "+1",
        "+0",
        "+ffffffffffffffff",
        "-1",
        " 1",
        "1 ",
        "00000000000000000000000001",
        "0" * 379 + "1",
        "0" * 380 + "1",
        "0" * 1000 + "1",
        "0" * 1000,
    ]:
        for prefix in ["0x", "0X", "0", "-0x", "-0"]:
            for fn, kind in [(a, "double"), (b, "name"), (u, "unknown")]:
                add(fn(prefix + digits), "number:" + kind + ":" + prefix + digits)
    # Fraction numeric token boundary, tick rounding and full signed TimeSpan range.
    fracs = [
        "0",
        "0000000",
        "00000005",
        "000000049",
        "000000050",
        "000000051",
        "00000015",
        "000000149",
        "000000150",
        "09999995",
        "09999994",
        "09999999",
        "099999999",
        "0268435455",
        "0268435456",
        "0000268435455",
        "0000268435456",
        "0" * 1000,
        "0" * 1000 + "1",
        "268435455",
        "268435456",
        "02684354550",
        "0000000000000268435455",
    ]
    for frac in fracs:
        for prefix in [
            "0:0:0.",
            "1.2:3:4.",
            "1:2:3:4.",
            "1:2:.",
            "1.2:3:.",
            "10675199.02:48:05.",
            "-10675199.02:48:05.",
        ]:
            add(t(prefix + frac), "timespan:" + prefix + frac)
    for last in range(4775780, 4775830):
        for prefix in [
            "10675199.02:48:05.",
            "-10675199.02:48:05.",
            "10675199:02:48:05.",
            "-10675199:02:48:05.",
        ]:
            add(t(prefix + str(last)), "timespan-limit:" + prefix + str(last))
    # Numeric lexemes across read types, signs, exponents, incomplete delimiters.
    numchars = "0123456789abcdefxX+-.eE"
    for _ in range(20000):
        s = "".join(r.choices(numchars, k=r.randrange(1, 20)))
        for fn, kind in [(a, "double"), (b, "name"), (u, "unknown")]:
            add(fn(s), "randomnumber:" + kind + ":" + s)
    # Comments positioned between keys, colon, values, trailing commas, and constructors.
    for comment in ["/**/", "/*x*/", "//x\n", "/*/**/*/", "/*x\x00x*/", "//x\r", "//x\u2028", "//x\u0085"]:
        for template in [
            "{{actions{}:[{{}}]}}",
            '{{"actions"{}:[{{}}]}}',
            "{{actions:{}[{{}}]}}",
            "{{actions:[{{}}]{} }}",
            "{{actions:[{{}}], u:new {}Date(0)}}",
            "{{actions:[{{}}], u:new Date{}(0)}}",
            "{{actions:[{{}}], u:new Date({}0)}}",
        ]:
            add(template.format(comment), "comments:" + repr(comment) + ":" + template)
    return out
