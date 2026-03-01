"""Validate the actual uploaded archive, including executable and hidden payloads."""

import hashlib
import io
import os
import subprocess
import tarfile
import tempfile
import unittest
from pathlib import Path

from artifacts import (
    SOURCE_ARCHIVE,
    archive_identity,
    bundle_manifest,
    inspect_archive,
    restore_reviewed_archive,
    verify_linux_elf,
    verify_source_archive,
)
from package import write_archive, write_source_archive
from subject import REQUIRED, manifest


class PackageTests(unittest.TestCase):
    @staticmethod
    def create_source_tree(root):
        for name in REQUIRED:
            file = root / name
            file.parent.mkdir(parents=True, exist_ok=True)
            file.write_text(f"# {name}\n")

    def test_restore_requires_exact_review_and_never_replaces_an_existing_payload(self):
        with tempfile.TemporaryDirectory(prefix="rfp-staged-delivery-") as temporary:
            root = Path(temporary)
            relative = ".artifacts/delivery/application.tar.gz"
            payload = root / "dist"
            payload.mkdir()
            binary = payload / "rustyfunplayer"
            binary.write_bytes(b"original reviewed binary")
            binary.chmod(0o755)
            write_archive(root, root / relative)
            reviewed = archive_identity(root, relative)
            with self.assertRaises(FileExistsError), restore_reviewed_archive(root, relative, reviewed):
                self.fail("The verifier must keep an existing dist directory untouched.")
            self.assertEqual(binary.read_bytes(), b"original reviewed binary")
            binary.unlink()
            payload.rmdir()

            with (
                self.assertRaisesRegex(ValueError, "differs from the reviewed archive"),
                restore_reviewed_archive(root, relative, reviewed | {"sha256": "changed"}),
            ):
                self.fail("The verifier must reject a changed archive before restoring it.")
            self.assertFalse(payload.exists())

            with restore_reviewed_archive(root, relative, reviewed) as archive:
                self.assertEqual(bundle_manifest(root), archive["files"])
                self.assertEqual(binary.stat().st_mode & 0o777, 0o755)
            self.assertFalse(payload.exists())
            self.assertEqual(archive_identity(root, relative), reviewed)

    def test_restore_rejects_and_cleans_an_invalid_member(self):
        with tempfile.TemporaryDirectory(prefix="rfp-staged-invalid-") as temporary:
            root = Path(temporary)
            relative = "application.tar.gz"
            with tarfile.open(root / relative, "w:gz") as archive:
                for name in ("rustyfunplayer/valid", "rustyfunplayer/../../escaped"):
                    member = tarfile.TarInfo(name)
                    member.size = 1
                    archive.addfile(member, io.BytesIO(b"a"))
            with (
                self.assertRaisesRegex(ValueError, "unsupported entry"),
                restore_reviewed_archive(root, relative, archive_identity(root, relative)),
            ):
                self.fail("The verifier must reject parent traversal.")
            self.assertFalse((root / "dist").exists())
            self.assertFalse((root / "escaped").exists())

    def test_staged_linux_executable_matches_its_target(self):
        with tempfile.TemporaryDirectory(prefix="rfp-staged-elf-") as temporary:
            binary = Path(temporary) / "rustyfunplayer"
            architecture_independent_header = b"\x7fELF\x02\x01\x01" + bytes(9) + b"\x03\0"
            binary.write_bytes(architecture_independent_header + b"\xb7\0")
            verify_linux_elf(binary, "aarch64-unknown-linux-gnu")
            with self.assertRaisesRegex(ValueError, "native ELF executable for x86_64"):
                verify_linux_elf(binary, "x86_64-unknown-linux-gnu")

    def test_archive_is_reproducible_and_preserves_the_complete_runnable_payload(self):
        with tempfile.TemporaryDirectory(prefix="rfp-package-test-") as temporary:
            root = Path(temporary)
            payload = root / "dist"
            payload.mkdir()
            binary = payload / "rustyfunplayer"
            binary.write_text("#!/bin/sh\nprintf 'native archive works'\n")
            binary.chmod(0o755)
            (payload / ".hidden-config").write_text("retained")
            (payload / "日本語.txt").write_text("retained Unicode path")
            first = root / "first.tar.gz"
            second = root / "second.tar.gz"
            write_archive(root, first)
            os.utime(binary, (123456789, 123456789))
            write_archive(root, second)
            self.assertEqual(first.read_bytes(), second.read_bytes())
            inspected = inspect_archive(root, "first.tar.gz")
            self.assertEqual(inspected["files"], bundle_manifest(root))
            self.assertEqual(inspected["sha256"], hashlib.sha256(first.read_bytes()).hexdigest())
            extracted = root / "extracted"
            extracted.mkdir()
            # This archive has just been validated: only canonical regular-file
            # entries under rustyfunplayer/, with no links or parent traversal.
            with tarfile.open(first) as archive:
                archive.extractall(extracted)
            result = subprocess.run(
                [str(extracted / "rustyfunplayer/rustyfunplayer")], capture_output=True, check=True
            )
            self.assertEqual(result.stdout, b"native archive works")
            self.assertEqual((extracted / "rustyfunplayer/.hidden-config").read_text(), "retained")

    def test_archive_reader_rejects_traversal_links_and_duplicate_names(self):
        for names, link in (
            (["rustyfunplayer/../escape"], False),
            (["rustyfunplayer/alias"], True),
            (["rustyfunplayer/app", "rustyfunplayer/app"], False),
        ):
            with self.subTest(names=names, link=link), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                with tarfile.open(root / "invalid.tar.gz", "w:gz") as archive:
                    for name in names:
                        info = tarfile.TarInfo(name)
                        info.mode = 0o644
                        if link:
                            info.type = tarfile.SYMTYPE
                            info.linkname = "/outside"
                            archive.addfile(info)
                        else:
                            info.size = 1
                            archive.addfile(info, io.BytesIO(b"x"))
                with self.assertRaises(ValueError):
                    inspect_archive(root, "invalid.tar.gz")

    def test_output_cannot_include_its_own_archive(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / "dist").mkdir()
            (root / "dist/app").write_text("app")
            with self.assertRaisesRegex(ValueError, "own payload"):
                write_archive(root, root / "dist/archive.tar.gz")

    def test_source_archive_matches_inputs_and_is_stable_across_review_updates(self):
        with tempfile.TemporaryDirectory(prefix="rfp-source-package-test-") as temporary:
            root = Path(temporary)
            self.create_source_tree(root)
            script = root / "build.sh"
            script.write_text("#!/bin/sh\ntrue\n")
            script.chmod(0o755)
            evidence = root / "parity/evidence/receipt.json"
            evidence.parent.mkdir(parents=True)
            evidence.write_text("first review")
            output = root / SOURCE_ARCHIVE
            write_source_archive(root, output)
            first = output.read_bytes()
            evidence.write_text("updated review")
            os.utime(script, (123456789, 123456789))
            write_source_archive(root, output)
            self.assertEqual(first, output.read_bytes())
            verify_source_archive(root, manifest(root))
            bundle = bundle_manifest(root)
            self.assertEqual(bundle[SOURCE_ARCHIVE]["sha256"], hashlib.sha256(first).hexdigest())
            script.write_text("#!/bin/sh\nexit 1\n")
            with self.assertRaisesRegex(ValueError, "differs from the build inputs"):
                verify_source_archive(root, manifest(root))

    def test_source_archive_rejects_untracked_inputs_in_a_checkout(self):
        with tempfile.TemporaryDirectory(prefix="rfp-source-package-untracked-") as temporary:
            root = Path(temporary)
            self.create_source_tree(root)
            subprocess.run(["git", "init", "--quiet"], cwd=root, check=True)
            subprocess.run(["git", "add", "."], cwd=root, check=True)
            (root / "private-profile.json").write_text("{}")
            output = root / SOURCE_ARCHIVE
            with self.assertRaisesRegex(ValueError, "untracked source inputs: private-profile.json"):
                write_source_archive(root, output)
            self.assertFalse(output.exists())

    def test_source_archive_rejects_missing_tracked_inputs_in_a_checkout(self):
        with tempfile.TemporaryDirectory(prefix="rfp-source-package-missing-") as temporary:
            root = Path(temporary)
            self.create_source_tree(root)
            source = root / "crates/rfp-core/src/extra.rs"
            source.parent.mkdir()
            source.write_text("// tracked file\n")
            subprocess.run(["git", "init", "--quiet"], cwd=root, check=True)
            subprocess.run(["git", "add", "."], cwd=root, check=True)
            source.unlink()
            output = root / SOURCE_ARCHIVE
            with self.assertRaisesRegex(
                ValueError, "missing tracked source inputs: crates/rfp-core/src/extra.rs"
            ):
                write_source_archive(root, output)
            self.assertFalse(output.exists())


if __name__ == "__main__":
    unittest.main()
