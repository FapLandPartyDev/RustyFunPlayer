"""Enumerate vendored files without following aliases or hiding special entries."""

import hashlib
import io
import os
import stat
import tarfile
from pathlib import Path


def regular_files(root):
    if root.is_symlink() or not root.is_dir() or root.parent.is_symlink():
        raise ValueError(f"Vendor root must be a repository directory: {root}")

    def failed(error):
        raise error

    result = {}
    for directory, directories, files in os.walk(root, followlinks=False, onerror=failed):
        directory = Path(directory)
        for name in directories:
            path = directory / name
            if not stat.S_ISDIR(path.lstat().st_mode):
                raise ValueError(f"Vendor directory alias or special entry: {path}")
        for name in files:
            path = directory / name
            if not stat.S_ISREG(path.lstat().st_mode):
                raise ValueError(f"Vendor file alias or special entry: {path}")
            result[path.relative_to(root).as_posix()] = path
    return result


def verify_package(root, pin, transform, postprocess=None):
    """Compare every package file with its original archive plus explicit patches."""
    package = f"{pin['Crate']}-{pin['Version']}"
    relative = f"reference/vendor/{package}.crate"
    if pin["Archive"] != relative:
        raise ValueError("Vendor archive path differs from its package identity")
    archive_path = root / relative
    if any(path.is_symlink() for path in (archive_path, archive_path.parent, archive_path.parent.parent)):
        raise ValueError("Original vendor archive must not use file or directory aliases")
    contents = archive_path.read_bytes()
    if hashlib.sha256(contents).hexdigest() != pin["Sha256"]:
        raise ValueError(f"Original vendor archive changed: {package}")
    expected = {}
    with tarfile.open(fileobj=io.BytesIO(contents), mode="r:gz") as archive:
        for member in archive:
            if member.isdir():
                continue
            if not member.isfile() or not member.name.startswith(package + "/"):
                raise ValueError("Original vendor archive has an unexpected entry")
            name = member.name[len(package) + 1 :]
            if Path(name).is_absolute() or ".." in Path(name).parts or name in expected:
                raise ValueError("Original vendor archive has an invalid or repeated path")
            with archive.extractfile(member) as stream:
                expected[name] = transform(pin["Crate"], name, stream.read())
    if postprocess is not None:
        expected = postprocess(expected)
    actual = regular_files(root / "vendor" / pin["Crate"])
    if expected.keys() != actual.keys():
        raise ValueError(f"Vendor file set differs: {package}")
    for name, path in actual.items():
        if path.read_bytes() != expected[name]:
            raise ValueError(f"Undocumented vendor change: {package}/{name}")
    return len(actual)
