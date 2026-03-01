#!/usr/bin/env python3
"""Verify shipped SVGs against the reviewed original PackIcon geometry subset."""

import hashlib
import json
import re
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def load(relative):
    return json.loads((ROOT / relative).read_text())


def digest(contents):
    return hashlib.sha256(contents).hexdigest()


def check():
    oracle = load("parity/icon-oracle.json")
    for relative, checksum in oracle["files"].items():
        if digest((ROOT / relative).read_bytes()) != checksum:
            raise ValueError(f"Original icon reference changed: {relative}")
    original = load("reference/material-icons-4.7.0/selected-manifest.json")
    authors = load("reference/material-icons-4.7.0/authors.json")
    provenance = load("assets/icons/provenance.json")
    release = load("reference/windows-1.32.1/native-initial/reference-summary.json")
    if not (
        provenance["OriginalDLLSHA256"]
        == oracle["originalDLLSHA256"]
        == release["installedReleaseFiles"]["MaterialDesignThemes.Wpf.dll"]
    ):
        raise ValueError("Icon assembly differs from authenticated original release")
    for field in ("ToolkitCommit", "SourceFactorySHA256"):
        if provenance[field] != original[field]:
            raise ValueError(f"Icon source differs: {field}")
    if (
        provenance["ArtworkLicense"] != "Apache-2.0"
        or provenance["ToolkitLicense"] != "MIT"
        or provenance["AuthorMetadataSnapshot"] != authors["Snapshot"]
        or provenance["AuthorSnapshotIsNotClaimedAsGeneratorSource"] is not True
    ):
        raise ValueError("Icon license/author provenance differs")
    geometries = {row["Requested"]: row for row in original["Icons"]}
    names = set()
    for icon in provenance["Icons"]:
        name = icon["File"]
        if Path(name).name != name or not name.endswith(".svg") or name in names:
            raise ValueError(f"Invalid or repeated icon filename: {name}")
        names.add(name)
        expected = geometries[icon["Requested"]]
        for field in ("Canonical", "EnumValue", "PathSHA256"):
            if icon[field] != expected[field]:
                raise ValueError(f"Original icon mapping differs: {name}/{field}")
        if icon["Author"] != authors["Authors"][icon["Requested"]]:
            raise ValueError(f"Icon author differs: {name}")
        contents = (ROOT / "assets/icons" / name).read_bytes()
        svg = ET.fromstring(contents)
        if (
            svg.tag != "{http://www.w3.org/2000/svg}svg"
            or svg.attrib != {"viewBox": "0 0 24 24", "fill-rule": "evenodd"}
            or len(svg) != 1
            or svg[0].tag != "{http://www.w3.org/2000/svg}path"
            or svg[0].attrib != {"d": expected["Path"]}
            or digest(expected["Path"].encode()) != expected["PathSHA256"]
            or digest(contents) != icon["SHA256"]
        ):
            raise ValueError(f"Original viewport, fill rule, geometry or bytes differ: {name}")
    shipped = {file.name for file in (ROOT / "assets/icons").glob("*.svg")}
    # Lucide glyphs from the vendored GPUI Kit catalog share the namespace but
    # carry their own license; only the Material originals are checked here.
    registered = re.findall(
        r'"rfp/([^"/]+\.svg)",\s*include_bytes!\("[./]*assets/icons/\1"\)',
        (ROOT / "crates/rfp-ui/src/assets.rs").read_text(),
    )
    if names != shipped or names != set(registered) or len(registered) != len(names):
        raise ValueError("Shipped, registered and provenance icon sets differ")
    print(f"Original icon integrity: {len(names)} shipped geometries and original license notices")


if __name__ == "__main__":
    check()
