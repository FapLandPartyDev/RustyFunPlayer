"""Keep review records honest about the repository files they pin.

Review records under ``parity/reviews`` are point-in-time reports. Their file
hashes describe the reviewed inputs and are never rewritten afterwards. A record
whose pinned repository files have since changed must therefore be listed in
``parity/reviews/record-status.json``. That registry states why the record no
longer describes the tree and may link notes that describe the later changes.
Every other record must still match the files it pins.

Pins are found structurally: `{path: sha256}` members and `{path, sha256}`
objects whose path names a repository file. Records that pin a file under
another name (`"final_source_sha256": ...`) declare it in the registry's
`aliases`, which map a record's pinned hash to the repository path it describes.
"""

import hashlib
import json
import os
import re
import subprocess
from pathlib import Path

from subject import ENVELOPES, beneath, generated

REGISTRY = "parity/reviews/record-status.json"
SHA256 = re.compile(r"[0-9a-f]{64}")
# Absolute paths recorded by reviewers working in another checkout of this repository,
# named before or after the rename from MultiFunPlayer.
CHECKOUTS = ("/rustyfunplayer-linux/", "/multifunplayer-linux/")


def repository_files(root):
    """Relative paths of existing source files: the Git listing when available, else a walk.

    Ignored files (local worktrees, build outputs) and evidence envelopes never count.
    """
    if (root / ".git").exists():
        listing = subprocess.run(
            ["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard"],
            cwd=root,
            check=True,
            capture_output=True,
        ).stdout.decode("utf-8")
        candidates = {path for path in listing.split("\0") if path}
    else:
        candidates = set()
        for directory, directories, names in os.walk(root):
            directory = Path(directory)
            directories[:] = [name for name in directories if not (directory / name).is_symlink()]
            candidates.update((directory / name).relative_to(root).as_posix() for name in names)
    return {
        path
        for path in candidates
        if not generated(path) and not beneath(path, ENVELOPES) and (root / path).is_file()
    }


def pins(record):
    """Yield (key, sha256) pairs: `{key: hash}` members and `{path, sha256}` objects."""
    if isinstance(record, dict):
        path = record.get("path", record.get("file"))
        checksum = record.get("sha256")
        if isinstance(path, str) and isinstance(checksum, str) and SHA256.fullmatch(checksum):
            yield path, checksum
        for key, value in record.items():
            if isinstance(value, str) and SHA256.fullmatch(value):
                yield key, value
            else:
                yield from pins(value)
    elif isinstance(record, list):
        for value in record:
            yield from pins(value)


def resolve(key, root, files, top_level):
    """Map a pinned key to a repository path, or None when it names no repository file.

    Repository-relative paths resolve directly; one whose first component is a
    repository entry still counts when the file has since been removed. Bare
    names and shorter suffixes such as `text/ordinal.rs` resolve only when
    exactly one repository file matches. Keys naming external artifacts (logs,
    probes, archives) resolve to None.
    """
    if key.startswith("/"):
        checkout = next((name for name in CHECKOUTS if name in key), None)
        if checkout is None:
            return None
        key = key.rsplit(checkout, 1)[1]
    if (
        "." not in key.rsplit("/", 1)[-1]
        or key.startswith(("./", "../"))
        or "/../" in key
        or generated(key)
        or beneath(key, ENVELOPES)
    ):
        return None
    if "/" in key and (key in files or key.split("/", 1)[0] in top_level):
        return key
    matches = [path for path in files if path == key or path.endswith("/" + key)]
    return matches[0] if len(matches) == 1 else None


def stale_pins(record, root, files, top_level, digests, aliases=None):
    """Return the repository paths a record pins and those whose content differs."""
    aliases = aliases or {}
    pinned = set()
    stale = set()
    for key, checksum in pins(record):
        path = aliases.get(checksum) or resolve(key, root, files, top_level)
        if path is None:
            continue
        pinned.add(path)
        if path not in digests:
            target = root / path
            digests[path] = hashlib.sha256(target.read_bytes()).hexdigest() if target.is_file() else None
        if digests[path] != checksum:
            stale.add(path if digests[path] is not None else path + " (removed)")
    return pinned, sorted(stale)


def load_registry(root):
    """Return (historical entries, key aliases) by record file name."""
    path = root / REGISTRY
    if not path.is_file():
        return {}, {}
    registry = json.loads(path.read_text())
    records = registry.get("historical") if registry.get("schema") == 1 else None
    aliases = registry.get("aliases", {})
    if not isinstance(records, dict) or not isinstance(aliases, dict):
        raise ValueError(f"{REGISTRY} must be schema 1 with historical and aliases objects")
    for name, entry in records.items():
        if (
            not isinstance(entry, dict)
            or entry.get("status") not in {"historical", "superseded"}
            or not isinstance(entry.get("reason"), str)
            or not entry["reason"].strip()
        ):
            raise ValueError(f"{REGISTRY}: {name} needs status historical or superseded and a reason")
        notes = entry.get("notes", [])
        if entry["status"] == "superseded" and not notes:
            raise ValueError(f"{REGISTRY}: superseded record {name} must link its replacement")
        if not isinstance(notes, list):
            raise ValueError(f"{REGISTRY}: {name} notes must be a list")
        for note in notes:
            if not isinstance(note, str) or not file_inside(root, note):
                raise ValueError(f"{REGISTRY}: {name} links missing note {note}")
    for name, mapping in aliases.items():
        if (
            not isinstance(mapping, dict)
            or not mapping
            or any(
                not SHA256.fullmatch(checksum)
                or not isinstance(path, str)
                or path.startswith("/")
                or ".." in path.split("/")
                for checksum, path in mapping.items()
            )
        ):
            raise ValueError(f"{REGISTRY}: aliases for {name} must map pinned hashes to repository paths")
    return records, aliases


def file_inside(root, relative):
    path = (root / relative).resolve()
    return path.is_relative_to(root.resolve()) and path.is_file()


def check_review_pins(root):
    """Fail on unmarked records with stale pins and on registry entries without effect.

    Returns the unmarked records with their pinned repository files, which must
    keep matching, and the names of the historical records.
    """
    root = Path(root)
    historical, aliases = load_registry(root)
    files = repository_files(root)
    top_level = {entry.name for entry in root.iterdir()}
    digests = {}
    records = {path.name: path for path in (root / "parity/reviews").glob("*.json")}
    records.pop(Path(REGISTRY).name, None)
    unknown = sorted((set(historical) | set(aliases)) - set(records))
    if unknown:
        raise ValueError(f"{REGISTRY} lists missing review records: {', '.join(unknown)}")
    failures = []
    current = {}
    for name in sorted(records):
        record = json.loads(records[name].read_text())
        record_aliases = aliases.get(name, {})
        found = {checksum for _, checksum in pins(record)}
        for checksum in sorted(set(record_aliases) - found):
            failures.append(f"{name} pins no hash {checksum} to alias")
        pinned, stale = stale_pins(record, root, files, top_level, digests, record_aliases)
        if name in historical:
            if not pinned:
                failures.append(f"{name} is marked {historical[name]['status']} but pins no repository file")
        elif stale:
            failures.append(f"{name} pins changed files: {', '.join(stale)}")
        elif pinned:
            current[name] = sorted(pinned)
    if failures:
        raise ValueError(
            f"review records no longer match the tree; re-review them or mark them in {REGISTRY}:\n  "
            + "\n  ".join(failures)
        )
    return current, sorted(historical)
