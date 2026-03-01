#!/usr/bin/env python3
"""Inventory upstream controls and state definitions; never mark implementation coverage automatically."""

import hashlib
import json
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SOURCE = ROOT / "reference/upstream/Source/MultiFunPlayer"
UPSTREAM = "36c08fbb99ac9398a63ff1cca1bbf68cd2228a94"
IGNORED = {
    "ResourceDictionary",
    "Style",
    "Setter",
    "Binding",
    "MultiBinding",
    "RelativeSource",
    "Condition",
    "Trigger",
    "DataTrigger",
    "MultiDataTrigger",
    "MultiTrigger",
    "EventTrigger",
    "ControlTemplate",
    "DataTemplate",
    "ItemsPanelTemplate",
    "Storyboard",
    "DoubleAnimation",
    "BeginStoryboard",
    "RemoveStoryboard",
    "CubicEase",
    "RowDefinition",
    "ColumnDefinition",
}


def inventory(source=SOURCE):
    controls = []
    files = {}

    def visit(node, path, relative):
        kind = node.tag.rsplit("}", 1)[-1]
        attrs = {name.rsplit("}", 1)[-1]: value for name, value in node.attrib.items()}
        if "." not in kind and kind not in IGNORED:
            name = (attrs.get("Name") or kind) + "-" + hashlib.sha256(path.encode()).hexdigest()[:10]
            controls.append(
                {
                    "id": relative + "#" + name,
                    "view": relative,
                    "kind": kind,
                    "attributes": attrs,
                    "text": (node.text or "").strip(),
                    "required": True,
                    "implementation": None,
                    "evidence": [],
                }
            )
        for index, child in enumerate(node):
            visit(child, path + "/" + str(index), relative)

    for file in sorted(source.rglob("*.xaml")):
        relative = file.relative_to(source).as_posix()
        files[relative] = hashlib.sha256(file.read_bytes()).hexdigest()
        visit(ET.parse(file).getroot(), "0", relative)
    return {"upstream": UPSTREAM, "views": files, "controls": controls}


def main():
    output = ROOT / "parity/ui-manifest.json"
    if output.exists():
        raise SystemExit("Inventory exists; do not overwrite recorded coverage without review")
    manifest = inventory()
    output.write_text(json.dumps(manifest, indent=2) + "\n")
    print(f"Inventoried {len(manifest['views'])} views and {len(manifest['controls'])} required entries")


if __name__ == "__main__":
    main()
