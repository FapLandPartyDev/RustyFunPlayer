"""Rebuild original Release probes with locked restore in one compiler invocation."""

import shutil
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PROJECT = ROOT / "tools/oracle/UpstreamOracle.csproj"


def build(dotnet):
    # Resolve a relative executable before changing working directory. The
    # project-local global.json selects the pinned original SDK.
    executable = Path(shutil.which(dotnet) or dotnet).resolve(strict=True)
    subprocess.run(
        [
            str(executable),
            "build",
            str(PROJECT),
            "--configuration",
            "Release",
            "--no-incremental",
            "-p:RestoreLockedMode=true",
        ],
        cwd=PROJECT.parent,
        check=True,
    )
    return str(executable), PROJECT.parent / "bin/Release/net9.0/UpstreamOracle.dll"
