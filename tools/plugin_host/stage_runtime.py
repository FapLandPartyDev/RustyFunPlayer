#!/usr/bin/env python3
"""Copy the native .NET runtime needed by a published plugin helper."""

import argparse
import hashlib
import json
import os
import platform
import shutil
import sys
import tarfile
import tempfile
import urllib.request
import zipfile
from pathlib import Path, PurePosixPath

DOTNET = "dotnet.exe" if os.name == "nt" else "dotnet"
ASSETS = Path(__file__).with_name("runtime-assets.json")


def stage(payload: Path, archive: Path | None, machine: str | None = None) -> Path:
    payload = payload.resolve(strict=True)
    config = payload / "Rfp.PluginHost.runtimeconfig.json"
    framework = json.loads(config.read_text(encoding="utf-8"))["runtimeOptions"]["framework"]
    assets = json.loads(ASSETS.read_text(encoding="utf-8"))
    version = assets["version"]
    if framework != {"name": "Microsoft.NETCore.App", "version": version}:
        raise ValueError(f"Unexpected plugin helper runtime {framework!r}")
    if not (payload / "Rfp.PluginHost.dll").is_file():
        raise FileNotFoundError(payload / "Rfp.PluginHost.dll")

    runtime = payload / "dotnet"
    if runtime.exists():
        raise FileExistsError(runtime)
    system = {"linux": "linux", "win32": "win", "darwin": "osx"}.get(sys.platform)
    # A cross build names the target's architecture; the default is this one.
    machine = machine or platform.machine()
    architecture = {"amd64": "x64", "x86_64": "x64", "arm64": "arm64", "aarch64": "arm64"}.get(
        machine.lower()
    )
    rid = f"{system}-{architecture}"
    sha512 = assets["sha512"].get(rid)
    if sha512 is None:
        raise ValueError(f"No .NET runtime pin for {sys.platform} {machine}")

    extension = "zip" if os.name == "nt" else "tar.gz"
    with tempfile.TemporaryDirectory(prefix=".rfp-dotnet-", dir=payload) as temporary:
        scratch = Path(temporary)
        if archive is None:
            archive = scratch / f"dotnet-runtime.{extension}"
            url = f"https://builds.dotnet.microsoft.com/dotnet/Runtime/{version}/dotnet-runtime-{version}-{rid}.{extension}"
            with urllib.request.urlopen(url, timeout=30) as response, archive.open("wb") as destination:
                shutil.copyfileobj(response, destination)
        with archive.open("rb") as original:
            if hashlib.file_digest(original, "sha512").hexdigest() != sha512:
                raise ValueError(f".NET runtime archive SHA-512 mismatch for {rid}")
            original.seek(0)
            staged = scratch / "runtime"
            if extension == "zip":
                with zipfile.ZipFile(original) as bundle:
                    bundle.extractall(staged)
            else:
                with tarfile.open(fileobj=original, mode="r:gz") as bundle:
                    members = bundle.getmembers()
                    for member in members:
                        path = PurePosixPath(member.name)
                        if (
                            path.is_absolute()
                            or ".." in path.parts
                            or "\\" in member.name
                            or not (member.isfile() or member.isdir())
                        ):
                            raise ValueError(f"Unsupported .NET runtime archive member {member.name!r}")
                    bundle.extractall(staged, members)
        for name in (DOTNET, "LICENSE.txt", "ThirdPartyNotices.txt"):
            if not (staged / name).is_file():
                raise FileNotFoundError(staged / name)
        staged.rename(runtime)
    return runtime / DOTNET


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--payload", required=True, type=Path)
    parser.add_argument(
        "--runtime-archive", type=Path, help="use a local copy of the pinned Microsoft archive"
    )
    parser.add_argument(
        "--architecture", help="the runtime's architecture, such as aarch64, instead of this machine's"
    )
    args = parser.parse_args()
    print(stage(args.payload, args.runtime_archive, args.architecture))


if __name__ == "__main__":
    main()
