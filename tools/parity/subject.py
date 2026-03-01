"""Canonical acceptance inputs, independent of mutable coverage and evidence envelopes."""

import hashlib
import json
import os
import stat
import subprocess
from pathlib import Path

# These are generated outputs, never production source directories. In particular,
# Cargo's src/bin is source and must not be hidden by a generic "bin" exclusion.
GENERATED = (
    ".git",
    "target",
    "dist",
    ".artifacts",
    ".direnv",
    ".ruff_cache",
    "crates/rfp-adapters/.artifacts",
    "fuzz/target",
    "fuzz/corpus",
    "fuzz/artifacts",
    "fuzz/coverage",
    "tools/emulator/node_modules",
    "tools/oracle/bin",
    "tools/oracle/obj",
    "tools/woven-oracle/bin",
    "tools/woven-oracle/obj",
    "native/plugin-host/bin",
    "native/plugin-host/obj",
)
ENVELOPES = (
    "parity/acceptance.json",
    "parity/patreon-acceptance.json",
    "parity/artifact-acceptance.json",
    "parity/milestones.json",
    "parity/ui-manifest.json",
    "parity/reviews",
    "parity/evidence",
)
REQUIRED = (
    "Cargo.toml",
    "Cargo.lock",
    "rust-toolchain.toml",
    "LICENSE.md",
    "README.md",
    "flake.nix",
    "flake.lock",
    "deny.toml",
    "pyproject.toml",
    ".gitignore",
    ".github/workflows/quality.yml",
    ".github/workflows/delivery.yml",
    "crates/rfp-core/Cargo.toml",
    "crates/rfp-adapters/Cargo.toml",
    "crates/rfp-ui/Cargo.toml",
    "native/plugin-host/Rfp.PluginHost.csproj",
    "native/plugin-host/global.json",
    "native/plugin-host/packages.lock.json",
)


def beneath(path, prefixes):
    return any(path == prefix or path.startswith(prefix + "/") for prefix in prefixes)


def generated(path):
    return beneath(path, GENERATED) or (path.startswith("tools/") and "__pycache__" in path.split("/"))


def index_modes(root):
    if not (root / ".git").exists():
        return {}
    result = subprocess.run(["git", "ls-files", "--stage", "-z"], cwd=root, check=True, capture_output=True)
    modes = {}
    for entry in result.stdout.split(b"\0"):
        if not entry:
            continue
        header, path = entry.split(b"\t", 1)
        mode, _, stage = header.decode("ascii").split()
        path = path.decode("utf-8")
        if stage != "0":
            raise ValueError(f"unmerged acceptance input: {path}")
        if generated(path):
            raise ValueError(f"tracked source is inside an excluded build directory: {path}")
        modes[path] = mode
    return modes


def manifest(root, *, required=REQUIRED):
    root = root.resolve()
    modes = index_modes(root)
    files = {}

    def walk_error(error):
        raise error

    for directory, directories, names in os.walk(root, followlinks=False, onerror=walk_error):
        directory = Path(directory)
        # Include directory symlinks as entries, but never traverse through them.
        names.extend(name for name in directories if (directory / name).is_symlink())
        directories[:] = [
            name
            for name in directories
            if not (directory / name).is_symlink()
            and not generated((directory / name).relative_to(root).as_posix())
            and not beneath((directory / name).relative_to(root).as_posix(), ENVELOPES)
        ]
        for name in names:
            path = directory / name
            relative = path.relative_to(root).as_posix()
            if generated(relative) or beneath(relative, ENVELOPES):
                continue
            info = path.lstat()
            if stat.S_ISLNK(info.st_mode):
                target = Path(os.readlink(path))
                # Only direct file aliases are needed by the source tree. Reject
                # directory aliases and chains instead of interpreting a general
                # filesystem graph with mutable excluded intermediate entries.
                if target.is_absolute() or ".." in target.parts:
                    raise ValueError(f"acceptance symlink escapes direct relative file aliases: {relative}")
                destination = path.parent / target
                if (
                    not destination.is_relative_to(root)
                    or generated(destination.relative_to(root).as_posix())
                    or beneath(destination.relative_to(root).as_posix(), ENVELOPES)
                ):
                    raise ValueError(f"acceptance symlink escapes its source inputs: {relative}")
                current = root
                for component in destination.relative_to(root).parts:
                    current /= component
                    if current.is_symlink():
                        raise ValueError(f"acceptance symlink depends on another symlink: {relative}")
                if not destination.is_file():
                    raise ValueError(f"acceptance symlink must name a regular file directly: {relative}")
                files[relative] = {"mode": "120000", "target": os.readlink(path)}
            elif stat.S_ISREG(info.st_mode):
                if os.name == "nt":
                    mode = modes.get(relative)
                    if mode is None:
                        raise ValueError(f"untracked Windows input has no canonical Git mode: {relative}")
                else:
                    mode = "100755" if info.st_mode & 0o111 else "100644"
                with path.open("rb") as contents:
                    checksum = hashlib.file_digest(contents, "sha256").hexdigest()
                files[relative] = {"mode": mode, "sha256": checksum}
            else:
                raise ValueError(f"acceptance input is not a file or symlink: {relative}")
    missing = set(required) - files.keys()
    if missing:
        raise ValueError(f"missing acceptance inputs: {', '.join(sorted(missing))}")
    return files


def manifest_digest(files):
    contents = json.dumps(files, sort_keys=True, ensure_ascii=False, separators=(",", ":"))
    return hashlib.sha256(contents.encode("utf-8")).hexdigest()


def subject_digest(root):
    return manifest_digest(manifest(root))
