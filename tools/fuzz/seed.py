#!/usr/bin/env python3
"""Write fuzz seed inputs from the upstream parity fixtures."""

import argparse
import hashlib
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
FIXTURES = ROOT / "parity" / "fixtures"

# Shapes the fixtures do not cover: UNC, IPv6 hosts, credentials and escapes.
MEDIA_PATHS = [
    "/media/video.mkv",
    r"C:\media\video.mkv",
    r"\\server\share\video.mkv",
    "file:///media/video%20one.mkv",
    "http://[::1]:8080/video.mp4?t=1#chapter",
    "https://user:secret@example.com:443/a/../b/./video.mp4",
    "smb://host/share/video.mkv",
]


def load(name):
    return json.loads((FIXTURES / name).read_text(encoding="utf-8"))


def funscript():
    return [case["Text"].encode() for case in load("upstream-core.json")["Scripts"]]


def csv():
    return [case["Text"].encode() for case in load("upstream-core.json")["Csv"]]


def media_resource():
    identity = load("upstream-media-identity.json")
    paths = sorted(
        {value for value in strings(identity) if any(c in value for c in "/\\:")} | set(MEDIA_PATHS)
    )
    # The target's first byte selects the Unix (even) or Windows (odd) flavor.
    return [bytes([flavor]) + path.encode("utf-16-le") for path in paths for flavor in (0, 1)]


def tcode_input():
    cases = load("upstream-engine.json")["Engine"]["TCodeInput"]
    cases += load("upstream-input-live-culture.json")["Cases"]
    return ["\x1f".join(step["Input"] for step in case["Steps"]).encode() for case in cases]


def tcode_command():
    lines = [
        b"L09999I100 R05000S50\n",
        b"l05 v1999i0\r\nD0\nD1\nD2\nDSTOP\n",
        b"L0500\x1f0I1000\n",
        b"A01S4294967296 L0123456789\n",
    ]
    return tcode_input() + lines


def ofs_message():
    events = [
        ("project_change", {}),
        ("media_change", {"path": "/media/video.mkv"}),
        ("play_change", {"playing": True}),
        ("duration_change", {"duration": 120.5}),
        ("time_change", {"time": 1e308}),
        ("playbackspeed_change", {"speed": 1.5}),
        ("funscript_change", {"name": "Video", "funscript": {"actions": [{"at": 0, "pos": 50}]}}),
        ("funscript_remove", {"name": "Video.funscript"}),
        ("device_hello", {"application": "FapLand", "version": "1.0", "protocol": 1}),
        ("fapland_hello", {"application": "FapLand", "version": "1.0", "protocol": 1}),
        ("device_set_range", {"output": "Serial", "axis": "L0", "minimum": 0.1, "maximum": 0.9}),
    ]
    return [json.dumps({"type": "event", "name": name, "data": data}).encode() for name, data in events]


def ive_page():
    html = """<a class="attachment" href="/uploads/x1.funscript">Test Video.twist.funscript</a>
<A HREF='https://cdn.example.test/files/Test%20Video.roll.funscript?dl=1&amp;x=2'><span>roll</span></A>
<a href="/files/Test Video.funscript">Test Video.funscript</a><a href=/plain>plain</a>"""
    script = {
        "actions": [{"at": 0, "pos": 0}],
        "axes": [{"id": "R0", "actions": [{"at": 0, "pos": 50}]}, {"id": "../x", "actions": []}],
    }
    return [f"{html}\x1f{json.dumps(script)}".encode(), html.encode()]


def faptap_csv():
    return csv() + [b"\xef\xbb\xbfat,pos\r\n10,20\r\nbroken\r\n30, 40\r\nNaN,1\r\n-5,1e400\r\n"]


def strings(value):
    if isinstance(value, str):
        yield value
    elif isinstance(value, list):
        for item in value:
            yield from strings(item)
    elif isinstance(value, dict):
        for item in value.values():
            yield from strings(item)


TARGETS = {
    "funscript": funscript,
    "csv": csv,
    "media_resource": media_resource,
    "tcode_input": tcode_input,
    "tcode_command": tcode_command,
    "ofs_message": ofs_message,
    "ive_page": ive_page,
    "faptap_csv": faptap_csv,
}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, help="corpus root; each target gets a subdirectory")
    arguments = parser.parse_args()
    for target, seeds in TARGETS.items():
        directory = arguments.output / target
        directory.mkdir(parents=True, exist_ok=True)
        for seed in seeds():
            (directory / hashlib.sha1(seed).hexdigest()).write_bytes(seed)


if __name__ == "__main__":
    main()
