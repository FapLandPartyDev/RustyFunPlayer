#!/usr/bin/env python3
"""Give original Roboto faces a private family without changing glyphs or metrics.

GPUI appends embedded fonts after installed fonts. A private family prevents an
installed Roboto version from winning an otherwise equal font match. This tool
changes only SFNT names and checksums; the pinned originals remain reproducible.
"""

import argparse
import hashlib
import io
import json
import struct
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
ASSETS = ROOT / "assets/fonts"
FAMILY = "MFP Roboto"


def require(condition, message):
    if not condition:
        raise ValueError(message)


def checksum(data):
    padded = data + bytes(-len(data) % 4)
    return sum(struct.unpack(f">{len(padded) // 4}I", padded)) & 0xFFFFFFFF


def tables(data):
    require(data[:4] == b"\0\1\0\0", "Expected the pinned TrueType format")
    count = struct.unpack_from(">H", data, 4)[0]
    result = {}
    for index in range(count):
        tag, _, offset, length = struct.unpack_from(">4sIII", data, 12 + index * 16)
        require(offset + length <= len(data) and tag not in result, "Invalid SFNT table directory")
        result[tag] = data[offset : offset + length]
    return result


def names(data):
    version, count, start = struct.unpack_from(">HHH", data)
    require(version == 0, "Expected the pinned format-0 name table")
    records = bytearray()
    strings = bytearray()
    offsets = {}
    for index in range(count):
        platform, encoding, language, name, length, offset = struct.unpack_from(">6H", data, 6 + index * 12)
        value = data[start + offset : start + offset + length]
        if name in (1, 3, 4, 6, 16, 18, 21):
            codec = "utf-16-be" if platform in (0, 3) else "mac-roman"
            require(platform in (0, 3) or (platform, encoding) == (1, 0), "Unsupported name encoding")
            alias = "MFPRoboto" if name == 6 else FAMILY
            value = value.decode(codec).replace("Roboto", alias).encode(codec)
        if value not in offsets:
            offsets[value] = len(strings)
            strings.extend(value)
        records.extend(struct.pack(">6H", platform, encoding, language, name, len(value), offsets[value]))
    return struct.pack(">HHH", 0, count, 6 + count * 12) + records + strings


def namespace(source):
    original = tables(source)
    rewritten = dict(original)
    rewritten[b"name"] = names(original[b"name"])
    head = bytearray(original[b"head"])
    head[8:12] = bytes(4)
    rewritten[b"head"] = bytes(head)
    require(b"DSIG" not in rewritten, "Signed fonts require a separate migration")
    directory = bytearray(source[:12])
    payload = bytearray()
    offset = 12 + len(rewritten) * 16
    head_offset = None
    for tag, value in rewritten.items():
        directory.extend(struct.pack(">4sIII", tag, checksum(value), offset, len(value)))
        if tag == b"head":
            head_offset = offset
        padded = value + bytes(-len(value) % 4)
        payload.extend(padded)
        offset += len(padded)
    result = directory + payload
    require(head_offset is not None, "Font has no head table")
    struct.pack_into(">I", result, head_offset + 8, (0xB1B0AFBA - checksum(result)) & 0xFFFFFFFF)
    require(checksum(result) == 0xB1B0AFBA, "Invalid whole-font checksum")
    output = tables(result)
    for tag in original.keys() - {b"name", b"head"}:
        require(original[tag] == output[tag], f"Unexpected change to {tag!r}")
    require(original[b"head"][:8] == output[b"head"][:8], "Changed head table prefix")
    require(original[b"head"][12:] == output[b"head"][12:], "Changed head table metrics")
    return bytes(result)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="verify without writing assets")
    args = parser.parse_args()
    provenance = json.loads((ASSETS / "provenance.json").read_text())
    archive = ROOT / provenance["SourceArchive"]["Path"]
    archive_bytes = archive.read_bytes()
    require(
        hashlib.sha256(archive_bytes).hexdigest() == provenance["SourceArchive"]["Sha256"],
        "Original font archive hash mismatch",
    )
    require(provenance["Family"] == FAMILY, "Font family mismatch")
    distributed = 0
    with zipfile.ZipFile(io.BytesIO(archive_bytes)) as fonts:
        require(
            set(fonts.namelist()) == {face["File"] for face in provenance["Faces"]},
            "Font archive members differ",
        )
        for face in provenance["Faces"]:
            source = fonts.read(face["File"])
            require(
                hashlib.sha256(source).hexdigest() == face["SourceSha256"],
                f"Original hash mismatch: {face['File']}",
            )
            output = namespace(source)
            require(
                hashlib.sha256(output).hexdigest() == face["Sha256"],
                f"Generated hash mismatch: {face['File']}",
            )
            path = ASSETS / face["File"]
            if not face.get("Distributed", True):
                # Faces the interface never renders stay reproducible from the
                # pinned archive but are not shipped.
                require(not path.exists(), f"Undistributed font is present: {path.name}")
                continue
            distributed += 1
            if args.check:
                require(path.read_bytes() == output, f"Outdated font: {path.name}")
            else:
                path.write_bytes(output)
    print(
        f"Verified {len(provenance['Faces'])} private font faces ({distributed} distributed); "
        "glyph and metric tables unchanged"
    )


if __name__ == "__main__":
    main()
