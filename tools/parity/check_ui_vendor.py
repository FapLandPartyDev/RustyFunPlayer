#!/usr/bin/env python3
"""Verify the GUI maintenance patches against the complete original packages."""

import hashlib
import json
import subprocess
import tempfile
from functools import partial
from pathlib import Path

from vendor_files import regular_files, verify_package

ROOT = Path(__file__).resolve().parents[2]


def patched(name, path, data):
    if name == "gpui-kit-assets":
        if path != "Cargo.toml":
            return data
        target = b"""[target.'cfg(target_family = "wasm")'.dependencies.reqwest]
version = "=0.12.15"
features = [
    "charset",
    "http2",
    "macos-system-configuration",
    "multipart",
    "rustls-tls-native-roots",
    "socks",
    "stream",
]
default-features = false
package = "gpui-pre-reqwest"
"""
        if data.count(target) != 1:
            raise ValueError("Original browser asset dependency changed")
        return b"# RustyFunPlayer maintenance: use browser Fetch TLS for WASM assets.\n" + data.replace(
            target, target.replace(b'    "rustls-tls-native-roots",\n', b"")
        )

    original_data = data
    if path == "Cargo.toml":
        original = b'[dependencies.instant]\nversion = "0.1"\nfeatures = ["wasm-bindgen"]'
        if data.count(original) != 1:
            raise ValueError(f"Original clock dependency changed: {name}")
        if name == "gpui-base":
            data = data.replace(original + b"\n\n", b"")
            existing = b'[dependencies.web-time]\nversion = "1"'
            if data.count(existing) != 1:
                raise ValueError("Original shared web-time dependency changed")
            data = data.replace(existing, b'[dependencies.web-time]\nversion = "=1.1.0"')
            original_ashpd = b'\'.dependencies.ashpd]\nversion = "0.13"'
            if data.count(original_ashpd) != 1:
                raise ValueError("Original ashpd dependency changed")
            data = data.replace(original_ashpd, b'\'.dependencies.ashpd]\nversion = "=0.14.0"')
        else:
            data = data.replace(original, b'[dependencies.web-time]\nversion = "=1.1.0"')
        if name == "gpui-component":
            original = b'[dependencies.paste]\nversion = "1"'
            if data.count(original) != 1:
                raise ValueError("Original macro dependency changed")
            data = data.replace(original, b'[dependencies.pastey]\nversion = "=0.2.3"')
    elif path.endswith(".rs"):
        data = data.replace(b"instant::", b"web_time::").replace(b"paste::", b"pastey::")
    if data != original_data:
        marker = b"#" if path == "Cargo.toml" else b"//"
        data = marker + b" RustyFunPlayer maintenance: use maintained clock/macro dependencies.\n" + data
    return data


def check_hash(pin):
    path = ROOT / pin["File"]
    if path.is_symlink() or hashlib.sha256(path.read_bytes()).hexdigest() != pin["Sha256"]:
        raise ValueError(f"GUI maintenance artifact changed: {path}")
    return path


def apply_menu_patch(expected, diff):
    files = {
        "src/button/button.rs",
        "src/dialog/dialog.rs",
        "src/menu/dropdown_menu.rs",
        "src/menu/popup_menu.rs",
    }
    with tempfile.TemporaryDirectory(prefix="rfp-gpui-menu-check-") as temporary:
        tree = Path(temporary)
        for name in files:
            path = tree / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(expected[name])
        subprocess.run(["git", "apply", "--", str(diff)], cwd=tree, check=True)
        result = regular_files(tree)
        if result.keys() != files:
            raise ValueError("Unexpected gpui-component menu patch paths")
        return expected | {name: path.read_bytes() for name, path in result.items()}


def cosmic_fontdb_backport(_crate, path, data):
    if path != "Cargo.toml":
        return data
    original = b'[dependencies.fontdb]\nversion = "0.23"'
    if data.count(original) != 1:
        raise ValueError("Original Cosmic fontdb dependency changed")
    return data.replace(
        original,
        b"[dependencies.fontdb]\n"
        b"# RustyFunPlayer backport of cosmic-text upstream commit 59089955.\n"
        b'version = "0.24"',
    )


def apply_vendor_patches(expected, diffs, menu_diff=None):
    if menu_diff is not None:
        expected = apply_menu_patch(expected, menu_diff)
    with tempfile.TemporaryDirectory(prefix="rfp-gpui-patch-check-") as temporary:
        tree = Path(temporary)
        for name, contents in expected.items():
            path = tree / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(contents)
        for diff in diffs:
            subprocess.run(["git", "apply", "--", str(diff)], cwd=tree, check=True)
        return {name: path.read_bytes() for name, path in regular_files(tree).items()}


def main():
    metadata = json.loads((ROOT / "vendor/gpui-kit-maintenance.json").read_text())
    chrono = json.loads((ROOT / "vendor/gpui-chrono.json").read_text())
    svg = json.loads((ROOT / "vendor/gpui-svg.json").read_text())
    mcp = json.loads((ROOT / "vendor/gpui-mcp.json").read_text())
    image = json.loads((ROOT / "vendor/gpui-image.json").read_text())
    software = json.loads((ROOT / "vendor/gpui-software.json").read_text())
    frame_pacing = json.loads((ROOT / "vendor/gpui-frame-pacing.json").read_text())
    if [pin["Crate"] for pin in metadata["Packages"]] != [
        "gpui-base",
        "gpui-component",
        "gpui-kit-assets",
    ]:
        raise ValueError("GUI maintenance package set differs")
    if set(chrono["KitPatches"]) != {"gpui-base", "gpui-component"}:
        raise ValueError("GUI kit Chrono replacement package set differs")
    if [pin["Crate"] for pin in chrono["Packages"]] != ["gpui-pre", "gpui-pre-scheduler"]:
        raise ValueError("GUI wall-clock replacement package set differs")
    if set(svg["Patches"]) != {"gpui-pre", "gpui-component"}:
        raise ValueError("GUI SVG replacement package set differs")
    svg_patches = {crate: check_hash(pin) for crate, pin in svg["Patches"].items()}
    if set(image["Patches"]) != {"gpui-pre", "gpui-pre-wgpu"}:
        raise ValueError("GUI image codec package set differs")
    image_patches = {crate: check_hash(pin) for crate, pin in image["Patches"].items()}
    if set(software["Patches"]) != {"gpui-pre", "gpui-pre-wgpu"}:
        raise ValueError("GUI software rendering package set differs")
    software_patches = {crate: check_hash(pin) for crate, pin in software["Patches"].items()}
    if set(frame_pacing["Patches"]) != {"gpui-pre", "gpui-pre-wgpu"}:
        raise ValueError("GUI frame pacing package set differs")
    frame_pacing_patches = {crate: check_hash(pin) for crate, pin in frame_pacing["Patches"].items()}
    for notice in svg["Notices"]:
        check_hash(notice)
    count = 0
    for pin in metadata["Packages"]:
        postprocess = None
        if pin["Crate"] == "gpui-kit-assets":
            check_hash(pin["License"])
        else:
            menu_diff = check_hash(pin["MenuPatch"]) if "MenuPatch" in pin else None
            diffs = [check_hash(chrono["KitPatches"][pin["Crate"]])]
            if pin["Crate"] in svg_patches:
                diffs.append(svg_patches[pin["Crate"]])
            postprocess = partial(apply_vendor_patches, diffs=diffs, menu_diff=menu_diff)
        count += verify_package(ROOT, pin, patched, postprocess)
    cosmic = json.loads((ROOT / "vendor/cosmic-text-fontdb.json").read_text())
    count += verify_package(ROOT, cosmic, cosmic_fontdb_backport)
    for notice in cosmic["Notices"]:
        check_hash(notice)
    for pin in chrono["Packages"]:
        diffs = [check_hash(pin["Patch"])]
        if pin["Crate"] in svg_patches:
            diffs.append(svg_patches[pin["Crate"]])
        if pin["Crate"] == "gpui-pre":
            diffs.append(check_hash(mcp["CorePatch"]))
        if pin["Crate"] in image_patches:
            diffs.append(image_patches[pin["Crate"]])
        if pin["Crate"] in software_patches:
            diffs.append(software_patches[pin["Crate"]])
        if pin["Crate"] in frame_pacing_patches:
            diffs.append(frame_pacing_patches[pin["Crate"]])
        patch = partial(apply_vendor_patches, diffs=diffs)
        count += verify_package(ROOT, pin, lambda _crate, _path, data: data, patch)
    renderer = mcp["Renderer"]
    renderer_diffs = [
        check_hash(renderer["Patch"]),
        image_patches[renderer["Crate"]],
        software_patches[renderer["Crate"]],
        frame_pacing_patches[renderer["Crate"]],
    ]
    patch = partial(apply_vendor_patches, diffs=renderer_diffs)
    count += verify_package(ROOT, renderer, lambda _crate, _path, data: data, patch)
    print(f"Verified {count} GUI vendor files; only the documented maintenance patches differ")


if __name__ == "__main__":
    main()
