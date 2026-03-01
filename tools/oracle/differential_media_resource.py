#!/usr/bin/env python3
"""Compare complete original builder results, including string aliases."""

import tempfile
from pathlib import Path

from differential_native_paths import generate as native_paths
from differential_uri_resource import generate as uri_paths
from runtime_probe import run


def generate(directory):
    yield {"Path": None}
    yield from uri_paths()
    yield from native_paths(directory)


def main():
    with tempfile.TemporaryDirectory(prefix="mfp-resource-files-") as temporary:
        count = run(
            generate(Path(temporary)), "--media-resource", "media_resource_probe", package="rfp-adapters"
        )
    print(f"Media resource builder: PASS ({count} cases; native host filesystem)")


if __name__ == "__main__":
    main()
