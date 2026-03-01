#!/usr/bin/env python3
"""Compare native path rules and real filesystem lookup with untouched upstream."""

import json
import os
import random
import subprocess
import tempfile
from pathlib import Path

from differential_readers import ROOT, compare
from oracle_build import build


def units(text):
    if text is None:
        return None
    encoded = text.encode("utf-16-le", errors="surrogatepass")
    return [int.from_bytes(encoded[index : index + 2], "little") for index in range(0, len(encoded), 2)]


def generate(directory):
    names = [
        None,
        "",
        " ",
        ".",
        "..",
        "README.md",
        "Cargo.toml",
        "missing-file.mfp",
        "a/b.ext",
        "a\\b.ext",
        "C:",
        "C:foo",
        "C:/foo",
        "C:\\foo",
        "file.ext:stream",
        "//host/share/file",
        "\\\\host\\share\\file",
        "\\\\?\\C:\\file",
        "\\??\\C:\\file",
        "\\\\.\\UNC\\server\\share\\file",
        "\\\\?\\UNC\\server\\share\\file",
    ]
    prefixes = ["", "/", "//", "///", "\\", "\\\\", "C:", "C:/", "C:\\", "//?/", "\\??\\"]
    suffixes = ["", "/", "\\", "/ ", "/\t", "/\0", "/\ud800", "/\udc00"]
    for prefix in prefixes:
        for name in names:
            for suffix in suffixes:
                if name is not None:
                    yield {"Path": units(prefix + name + suffix)}
    yield {"Path": None}
    for unit in range(65536):
        yield {"Path": [ord("a"), ord("/"), unit]}
    rng = random.Random(933842)
    alphabet = units("abc. :/\\?\0\t\r\n\u00a0\u0085日本語😀") + [0xD800, 0xDFFF, 0xFFFF]
    for _ in range(10000):
        yield {"Path": [rng.choice(alphabet) for _ in range(rng.randrange(100))]}

    file = directory / "file.txt"
    file.write_text("native lookup\n")
    subdirectory = directory / "folder"
    subdirectory.mkdir()
    replacement = directory / "\ufffd.txt"
    replacement.write_text("UTF-8 replacement boundary\n")
    entries = [file, subdirectory, replacement]
    for name, target, is_directory in [
        ("file-link", file, False),
        ("directory-link", subdirectory, True),
        ("broken-link", directory / "absent", False),
        ("broken-directory-link", directory / "absent-directory", True),
    ]:
        link = directory / name
        link.symlink_to(target, target_is_directory=is_directory)
        entries.append(link)
    if os.name == "nt":
        # Link attributes retain their creation-time kind even when a later
        # target has a different kind. File.Exists reads the link attributes.
        future_directory = directory / "future-directory"
        file_link = directory / "file-link-to-directory"
        file_link.symlink_to(future_directory, target_is_directory=False)
        future_directory.mkdir()
        future_file = directory / "future-file"
        directory_link = directory / "directory-link-to-file"
        directory_link.symlink_to(future_file, target_is_directory=True)
        future_file.write_text("file target")
        entries.extend([file_link, directory_link])
    else:
        fifo = directory / "fifo"
        os.mkfifo(fifo)
        entries.append(fifo)
    for entry in entries:
        for text in [str(entry), os.path.relpath(entry, ROOT)]:
            for suffix in ["", "/", "/.", "/..", "/../file.txt", "\0", " "]:
                yield {"Path": units(text + suffix)}
    for surrogate in [0xD800, 0xD801, 0xDC00, 0xDFFF]:
        yield {"Path": units(str(directory) + os.sep) + [surrogate] + units(".txt")}


def main():
    dotnet = os.environ.get("DOTNET", "dotnet")
    dotnet, assembly = build(dotnet)
    compiled = subprocess.run(
        [
            "cargo",
            "build",
            "--locked",
            "-p",
            "rfp-adapters",
            "--example",
            "media_path_probe",
            "--message-format=json",
        ],
        cwd=ROOT,
        check=True,
        stdout=subprocess.PIPE,
        text=True,
    )
    executables = [
        item["executable"]
        for line in compiled.stdout.splitlines()
        if (item := json.loads(line)).get("executable")
        and item.get("target", {}).get("name") == "media_path_probe"
    ]
    if len(executables) != 1:
        raise SystemExit("Expected one native path probe executable")
    with tempfile.TemporaryDirectory(prefix="mfp-native-paths-") as temporary:
        directory = Path(temporary)
        cases = directory / "cases.jsonl"
        expected = directory / "original.jsonl"
        actual = directory / "rust.jsonl"
        with cases.open("w", encoding="utf-8") as writer:
            for case in generate(directory):
                writer.write(json.dumps(case) + "\n")
        subprocess.run(
            [
                dotnet,
                "--fx-version",
                "9.0.0",
                "--roll-forward",
                "Disable",
                str(assembly),
                "--native-paths",
                str(cases),
                str(expected),
            ],
            cwd=ROOT,
            check=True,
        )
        subprocess.run([executables[0], str(cases), str(actual)], cwd=ROOT, check=True)
        count = compare(cases, expected, actual)
        if os.name != "nt":
            # A raw native byte cannot be represented by Environment.CurrentDirectory.
            # Test both the actual CWD and the distinct replacement-character path.
            native = os.fsencode(directory) + b"/cwd-\xff"
            decoded = directory / "cwd-\ufffd"
            os.mkdir(native)
            decoded.mkdir()
            Path(os.fsdecode(native + b"/only-native.txt")).write_text("native CWD")
            (decoded / "only-decoded.txt").write_text("decoded CWD")
            cases = directory / "invalid-cwd.jsonl"
            cases.write_text(
                "".join(
                    json.dumps({"Path": units(name)}) + "\n"
                    for name in [
                        "only-native.txt",
                        "only-decoded.txt",
                        "./only-native.txt",
                        "./only-decoded.txt",
                        "absent",
                        "",
                    ]
                )
            )
            subprocess.run(
                [
                    dotnet,
                    "--fx-version",
                    "9.0.0",
                    "--roll-forward",
                    "Disable",
                    str(assembly),
                    "--native-paths",
                    str(cases),
                    str(expected),
                ],
                cwd=native,
                check=True,
            )
            subprocess.run([executables[0], str(cases), str(actual)], cwd=native, check=True)
            count += compare(cases, expected, actual)
    print(f"Native path differential: PASS ({count} cases on {os.name}; URI construction excluded)")


if __name__ == "__main__":
    main()
