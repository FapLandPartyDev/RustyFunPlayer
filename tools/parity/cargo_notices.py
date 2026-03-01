#!/usr/bin/env python3
"""Collect notices and a BOM for the locked native Cargo dependency graph."""

import argparse
import hashlib
import json
import os
import re
import subprocess
import tempfile
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CRATES_IO = "registry+https://github.com/rust-lang/crates.io-index"
NOTICE_REVIEWS = Path("vendor/cargo-notices")
LICENSE_NAME = re.compile(r"(?:licen[cs]e|copying|unlicense)(?:$|[._ -])", re.IGNORECASE)
LICENSE_SUFFIX = re.compile(r"[-_. ]licen[cs]e(?:\.(?:txt|md|rst))?$", re.IGNORECASE)
NOTICE_NAME = re.compile(
    r"(?:copyright|notices?|third[-_. ]?party[-_. ]?notices?)(?:$|[_ -]|\.(?:txt|md|rst|rtf|html|pdf|adoc)$)",
    re.IGNORECASE,
)


def release_packages(metadata, tree):
    """Join the release tree with package identities and paths from Cargo metadata."""
    workspace = set(metadata["workspace_members"])
    packages = {}
    for package in metadata["packages"]:
        label = f"{package['name']} v{package['version']}"
        if package["source"] is None:
            label += f" ({Path(package['manifest_path']).parent})"
        elif package["source"] != CRATES_IO:
            raise ValueError("Cargo notices support crates.io and repository-local dependencies")
        packages[label] = package
    labels = {line.removesuffix(" (*)").removesuffix(" (proc-macro)") for line in tree.splitlines() if line}
    if not labels or labels - packages.keys():
        raise ValueError("Release dependency tree differs from the locked Cargo metadata")
    for label in sorted(labels):
        package = packages[label]
        yield package, package["id"] in workspace


def contained_file(directory, relative):
    path = directory / relative
    resolved = path.resolve()
    if resolved.is_relative_to(directory) and resolved.is_file():
        return resolved
    return None


def license_file(relative):
    return (
        LICENSE_NAME.match(relative.name)
        or LICENSE_SUFFIX.search(relative.name)
        or any(part.lower() == "licenses" for part in relative.parts[:-1])
    )


def source_notices(directory):
    def walk_error(error):
        raise error

    for current, directories, files in os.walk(directory, onerror=walk_error):
        directories[:] = [name for name in directories if not name.startswith(".")]
        for name in files:
            relative = (Path(current) / name).relative_to(directory)
            if (license_file(relative) or NOTICE_NAME.match(name)) and contained_file(directory, relative):
                yield relative


def package_notices(root, directory, package, is_workspace):
    # Keep a declared license file even if its name does not match the discovery rules.
    files = {relative: (directory / relative, None) for relative in source_notices(directory)}
    declared = package["license_file"]
    declared_record = None
    if declared is not None:
        relative = Path(declared)
        if relative.is_absolute() or not (directory / relative).resolve().is_relative_to(directory):
            declared_record = {"status": "outside-package"}
        elif ".." in relative.parts or "\\" in declared:
            declared_record = {"status": "unsupported-path"}
        else:
            present = contained_file(directory, relative) is not None
            declared_record = {"status": "included" if present else "missing", "path": relative.as_posix()}
            if present:
                files[relative] = (directory / relative, None)

    if is_workspace and Path("LICENSE.md") not in files:
        files[Path("LICENSE.md")] = (root / "LICENSE.md", None)
    if directory == root / "vendor/gpui-kit-assets":
        maintenance = json.loads((root / "vendor/gpui-kit-maintenance.json").read_bytes())
        [pin] = (
            entry["License"]
            for entry in maintenance["Packages"]
            if (entry["Crate"], entry["Version"]) == (package["name"], package["version"])
        )
        retained = Path(pin["File"])
        files[Path(retained.name)] = (root / retained, pin)
    return files, declared_record


def notice_reviews(root):
    groups = json.loads((root / NOTICE_REVIEWS / "index.json").read_bytes())
    reviews = {}
    for group_name, group in groups.items():
        for crate in group["crates"]:
            key = crate["name"], crate["version"]
            if key in reviews:
                raise ValueError(f"Duplicate Cargo notice review for {crate['name']}")
            reviews[key] = group_name, group, crate
    return reviews


def reviewed_notices(root, directory, origin, expression, review, payload):
    group_name, group, crate = review
    revision = crate["revision"]
    if (origin["sha256"], expression) != (crate["crate_sha256"], crate["license_expression"]):
        raise ValueError(f"Published identity differs from the notice review for {crate['name']}")
    evidence = {"repository": group["repository"], "revision": revision, "path_in_vcs": crate["path_in_vcs"]}
    if "verified_tag" in crate:
        evidence["verified_tag"] = crate["verified_tag"]
    else:
        vcs = json.loads((directory / ".cargo_vcs_info.json").read_bytes())
        if (vcs["git"]["sha1"], vcs.get("path_in_vcs", "")) != (revision, crate["path_in_vcs"]):
            raise ValueError(f"Published revision differs from the notice review for {crate['name']}")
    if "missing_reason" in crate:
        evidence["missing_reason"] = crate["missing_reason"]
    if "audit" in crate:
        evidence["audit"] = crate["audit"]

    notices = []
    for pin in group["files"]:
        source = pin["sources"].get(revision)
        if source is None:
            continue
        if isinstance(source, str):
            source = {"url": source, "kind": "upstream-revision", "revision": revision, "path": pin["path"]}
        relative = Path(group_name) / pin["path"]
        retained = contained_file(root / NOTICE_REVIEWS, relative)
        if retained is None:
            raise ValueError(f"Missing retained upstream notice for {crate['name']}")
        destination = (Path("notices/upstream") / relative).as_posix()
        if destination not in payload:
            contents = retained.read_bytes()
            if hashlib.sha256(contents).hexdigest() != pin["sha256"]:
                raise ValueError(f"Changed retained upstream notice for {crate['name']}")
            payload[destination] = contents
        notices.append(
            {
                "path": destination,
                "sha256": pin["sha256"],
                "source_path": source["path"],
                "upstream_source": source["url"],
                "source_kind": source["kind"],
                "source_revision": source["revision"],
                "spdx": pin["spdx"],
            }
        )
    return evidence, notices


def collect(root, target, build_host, metadata, tree):
    lock_contents = (root / "Cargo.lock").read_bytes()
    lock = tomllib.loads(lock_contents.decode("utf-8"))
    locked = {(entry["name"], entry["version"], entry.get("source")): entry for entry in lock["package"]}
    reviews = notice_reviews(root)
    packages = []
    payload = {}
    for package, is_workspace in release_packages(metadata, tree):
        name, version, source = (package[key] for key in ("name", "version", "source"))
        identity = f"{name}-{version}"
        directory = Path(package["manifest_path"]).parent.resolve(strict=True)
        entry = locked[name, version, source]
        if source == CRATES_IO:
            origin = {"kind": "registry", "source": source, "sha256": entry["checksum"]}
        elif source is None and directory.is_relative_to(root):
            origin = {
                "kind": "workspace" if is_workspace else "path",
                "manifest": (directory / "Cargo.toml").relative_to(root).as_posix(),
            }
        else:
            raise ValueError(f"{identity} has an unsupported Cargo source")

        notices, declared = package_notices(root, directory, package, is_workspace)
        declared_path = declared["path"] if declared and declared["status"] == "included" else None
        notice_records = []
        has_root_license = False
        has_nested_license = False
        for relative, (path, pin) in sorted(notices.items()):
            destination = (Path("notices") / origin["kind"] / identity / relative).as_posix()
            contents = path.read_bytes()
            checksum = hashlib.sha256(contents).hexdigest()
            if pin and checksum != pin["Sha256"]:
                raise ValueError(f"{identity} has a changed retained license")
            if destination in payload:
                raise ValueError(f"{identity} has a duplicate notice path")
            payload[destination] = contents
            record = {
                "path": destination,
                "source_path": (path.relative_to(directory) if source else path.relative_to(root)).as_posix(),
                "sha256": checksum,
            }
            if pin:
                record["upstream_source"] = pin["Source"]
            notice_records.append(record)
            is_declared = relative.as_posix() == declared_path
            if pin or is_declared or license_file(relative):
                if len(relative.parts) == 1 or is_declared:
                    has_root_license = True
                else:
                    has_nested_license = True

        # Cargo still accepts slash-delimited alternatives from old manifests.
        raw_license = package["license"]
        expression = re.sub(r"\s*/\s*", " OR ", raw_license) if raw_license else None
        review_evidence = None
        if source == CRATES_IO and (review := reviews.get((name, version))):
            review_evidence, supplemental = reviewed_notices(
                root, directory, origin, expression, review, payload
            )
            notice_records.extend(supplemental)
            has_root_license |= any(notice["spdx"] is not None for notice in supplemental)
        record = {
            "name": name,
            "version": version,
            "origin": origin,
            "license_expression": expression,
            "license_notice_status": (
                "included" if has_root_license else "nested-only" if has_nested_license else "missing"
            ),
            "notices": notice_records,
        }
        if review_evidence is not None:
            record["notice_review"] = review_evidence
        if declared is not None:
            record["declared_license_file"] = declared
        if expression != raw_license:
            record["license_as_declared"] = raw_license
        packages.append(record)
    bom = {
        "schema": 1,
        "target": target,
        "build_host": build_host,
        "profile": "release",
        "cargo_lock_sha256": hashlib.sha256(lock_contents).hexdigest(),
        "packages": sorted(
            packages, key=lambda package: (package["name"], package["version"], package["origin"]["kind"])
        ),
    }
    payload["bom.json"] = (json.dumps(bom, indent=2, sort_keys=True) + "\n").encode("utf-8")
    return payload


def write_notices(output, payload):
    if output.exists() or output.is_symlink():
        raise ValueError("Cargo notice output directory already exists")
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output.parent) as temporary:
        stage = Path(temporary)
        for relative, contents in payload.items():
            path = stage / relative
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(contents)
        stage.chmod(0o755)
        stage.rename(output)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", required=True, help="Cargo target triple used to build rustyfunplayer")
    parser.add_argument("--output", type=Path, required=True, help="new BOM and notices directory")
    parser.add_argument(
        "--offline", action="store_true", help="use Cargo's locally available package sources"
    )
    args = parser.parse_args()
    rustc_version = subprocess.check_output([os.environ.get("RUSTC", "rustc"), "-vV"], cwd=ROOT, text=True)
    [host] = [line.removeprefix("host: ") for line in rustc_version.splitlines() if line.startswith("host: ")]
    lock_flags = ["--locked", "--offline"] if args.offline else ["--locked"]
    metadata_flags = ["--format-version", "1", "--filter-platform", args.target]
    if host != args.target:
        metadata_flags += ["--filter-platform", host]
    metadata = json.loads(
        subprocess.check_output(["cargo", "metadata", *lock_flags, *metadata_flags], cwd=ROOT)
    )
    # Metadata's workspace-wide feature resolution may activate optional dependencies
    # through dev edges. Query Cargo again with dev features excluded.
    tree = subprocess.check_output(
        [
            "cargo",
            "tree",
            *lock_flags,
            "--package",
            "rfp-ui",
            "--target",
            args.target,
            "--edges",
            "normal,build",
            "--prefix",
            "none",
            "--format",
            "{p}",
            "--color",
            "never",
        ],
        cwd=ROOT,
        text=True,
    )
    write_notices(args.output, collect(ROOT, args.target, host, metadata, tree))


if __name__ == "__main__":
    main()
