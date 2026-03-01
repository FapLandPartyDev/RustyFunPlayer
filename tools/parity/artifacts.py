"""Require the exact packaged binary and its execution evidence to be reviewed."""

import hashlib
import json
import os
import re
import shutil
import stat
import tarfile
from contextlib import contextmanager
from pathlib import Path, PurePosixPath

TARGET = re.compile(r"[a-z0-9_]+(?:-[a-z0-9_]+){2,4}\Z")
SOURCE_ARCHIVE = "dist/rustyfunplayer-source.tar.gz"
ELF_MACHINE = {"x86_64-unknown-linux-gnu": 62, "aarch64-unknown-linux-gnu": 183}


def bundle_digest(bundle):
    contents = json.dumps(bundle, sort_keys=True, separators=(",", ":")).encode()
    return hashlib.sha256(contents).hexdigest()


def bundle_manifest(root):
    root = Path(root)
    directory = root / "dist"
    if not directory.is_dir() or directory.is_symlink():
        raise ValueError("delivery bundle must be a real dist directory")

    def walk_error(error):
        raise error

    files = {}
    for current, directories, names in os.walk(directory, followlinks=False, onerror=walk_error):
        current = Path(current)
        if any((current / name).is_symlink() for name in directories):
            raise ValueError("delivery bundle cannot contain symlinked directories")
        for name in names:
            path = current / name
            info = path.lstat()
            if not stat.S_ISREG(info.st_mode):
                raise ValueError("delivery bundle cannot contain symlinks or special files")
            with path.open("rb") as contents:
                checksum = hashlib.file_digest(contents, "sha256").hexdigest()
            files[path.relative_to(root).as_posix()] = {
                "mode": "100755" if info.st_mode & 0o111 else "100644",
                "sha256": checksum,
            }
    return files


def archive_path(root, relative):
    path = PurePosixPath(relative)
    if path.is_absolute() or ".." in path.parts or str(path) != relative or "\\" in relative:
        raise ValueError("archive path must be canonical and repository-relative")
    source = root / relative
    if source.is_symlink() or not source.resolve(strict=True).is_relative_to(root.resolve()):
        raise ValueError("delivery archive cannot be a symlink")
    return source


def archive_members(source, prefix, *, source_links=False, destination=None):
    files = {}
    with tarfile.open(source, mode="r:gz") as archive:
        for member in archive:
            path = PurePosixPath(member.name)
            if (
                not member.name.startswith(prefix)
                or path.is_absolute()
                or ".." in path.parts
                or "\\" in member.name
                or str(path) != member.name
            ):
                raise ValueError("delivery archive contains an unsupported entry")
            name = member.name.removeprefix(prefix)
            if name in files:
                raise ValueError("delivery archive contains duplicate entries")
            if source_links and member.issym() and member.mode == 0o777:
                files[name] = {"mode": "120000", "target": member.linkname}
                continue
            if not member.isfile() or member.mode not in (0o644, 0o755):
                raise ValueError("delivery archive contains an unsupported entry")
            contents = archive.extractfile(member)
            if contents is None:
                raise ValueError("delivery archive entry is unreadable")
            with contents:
                if destination is None:
                    checksum = hashlib.file_digest(contents, "sha256").hexdigest()
                else:
                    output = destination / name
                    output.parent.mkdir(parents=True, exist_ok=True)
                    with output.open("xb") as stream:
                        shutil.copyfileobj(contents, stream)
                    output.chmod(member.mode)
                    with output.open("rb") as stream:
                        checksum = hashlib.file_digest(stream, "sha256").hexdigest()
            files[name] = {"mode": "100755" if member.mode == 0o755 else "100644", "sha256": checksum}
    return files


def archive_identity(root, relative):
    source = archive_path(root, relative)
    with source.open("rb") as contents:
        checksum = hashlib.file_digest(contents, "sha256").hexdigest()
    return {"path": relative, "sha256": checksum}


def archived_bundle(source, destination=None):
    members = archive_members(source, "rustyfunplayer/", destination=destination)
    return {"dist/" + name: entry for name, entry in members.items()}


def inspect_archive(root, relative):
    return archive_identity(root, relative) | {"files": archived_bundle(archive_path(root, relative))}


@contextmanager
def restore_reviewed_archive(root, relative, reviewed):
    """Expose one reviewed payload at the paths bound by its receipts."""
    identity = archive_identity(root, relative)
    if reviewed != identity:
        raise ValueError("delivery archive differs from the reviewed archive")
    destination = root / "dist"
    destination.mkdir()
    try:
        files = archived_bundle(archive_path(root, relative), destination)
        yield identity | {"files": files}
    finally:
        shutil.rmtree(destination)


def verify_linux_elf(path, target):
    with path.open("rb") as contents:
        header = contents.read(20)
    if (
        len(header) != 20
        or header[:7] != b"\x7fELF\x02\x01\x01"
        or int.from_bytes(header[16:18], "little") not in (2, 3)
        or int.from_bytes(header[18:20], "little") != ELF_MACHINE.get(target)
    ):
        raise ValueError(f"packaged binary is not a native ELF executable for {target}")


def verify_source_archive(root, expected):
    archive = archive_path(root, SOURCE_ARCHIVE)
    if archive_members(archive, "rustyfunplayer-source/", source_links=True) != expected:
        raise ValueError("delivery source archive differs from the build inputs")


def reviewed_artifact(record, target, subject):
    if not TARGET.fullmatch(target):
        raise ValueError("invalid artifact target")
    if type(record.get("schema")) is not int or record["schema"] != 1 or record.get("subject") != subject:
        raise ValueError("artifact acceptance is missing or belongs to another source subject")
    artifacts = record.get("artifacts")
    if not isinstance(artifacts, list):
        raise ValueError("artifact acceptance must contain a list")
    keys = [(item["target"], item["profile"]) for item in artifacts]
    if len(keys) != len(set(keys)):
        raise ValueError("duplicate artifact acceptance")
    matches = [item for item in artifacts if item["target"] == target and item["profile"] == "release"]
    if len(matches) != 1:
        raise ValueError(f"no reviewed release artifact for {target}")
    return matches[0]


def verify_artifact(record, *, path, target, subject, bundle, archive, evidence):
    artifact = reviewed_artifact(record, target, subject)
    relative = PurePosixPath(path)
    if (
        not relative.parts
        or relative.is_absolute()
        or ".." in relative.parts
        or str(relative) != path
        or "\\" in path
        or not path.startswith("dist/")
    ):
        raise ValueError("artifact path must be canonical and repository-relative")
    if archive["files"] != bundle or artifact.get("archive") != {
        key: archive[key] for key in ("path", "sha256")
    }:
        raise ValueError("delivery archive differs from the reviewed bundle or archive")
    if artifact.get("files") != bundle or path not in bundle:
        raise ValueError("delivery bundle contains missing, changed or unreviewed files")
    if artifact.get("path") != path or artifact.get("sha256") != bundle[path]["sha256"]:
        raise ValueError("packaged binary differs from the reviewed artifact")
    execution = artifact.get("evidence", [])
    review = artifact.get("review", [])
    if set(execution).intersection(review):
        raise ValueError("execution evidence cannot also be the independent review")
    metadata = {
        "expected_build": {
            "target": target,
            "profile": "release",
            "bundle": bundle_digest(bundle),
            "archive": archive["sha256"],
        },
        "expected_inputs": {path: entry["sha256"] for path, entry in bundle.items()}
        | {archive["path"]: archive["sha256"]},
    }
    if not evidence(
        execution, f"artifact::{target}::release", subject, path, expected_kind="execution", **metadata
    ):
        raise ValueError("packaged binary has no current execution evidence")
    if not evidence(
        review,
        f"artifact-review::{target}::release",
        subject,
        path,
        expected_kind="independent-review",
        **metadata,
    ):
        raise ValueError("packaged binary has no current independent review")
