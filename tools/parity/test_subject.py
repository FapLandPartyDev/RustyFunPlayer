"""Acceptance must become stale when any build, source or quality input changes."""

import os
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from subject import manifest


class SubjectTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory(prefix="rfp-subject-test-")
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)

    def write(self, name, content="source"):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(content)
        return path

    def snapshot(self):
        return manifest(self.root, required=())

    def test_new_root_configuration_and_rust_binary_sources_are_inputs(self):
        self.write("crates/app/src/bin/helper.rs")
        before = self.snapshot()
        self.assertIn("crates/app/src/bin/helper.rs", before)
        self.write("future-linter.toml")
        self.assertNotEqual(self.snapshot(), before)

    def test_changing_linter_policy_invalidates_subject(self):
        policy = self.write("pyproject.toml", "strict = true")
        before = self.snapshot()
        policy.write_text("strict = false")
        self.assertNotEqual(self.snapshot(), before)

    def test_executable_bit_and_symlink_target_are_inputs(self):
        source = self.write("launch")
        before = self.snapshot()
        source.chmod(0o755)
        self.assertNotEqual(self.snapshot(), before)
        self.write("other")
        link = self.root / "alias"
        link.symlink_to("launch")
        before = self.snapshot()
        link.unlink()
        link.symlink_to("other")
        self.assertNotEqual(self.snapshot(), before)

    def test_external_and_generated_symlinks_cannot_hide_dependencies(self):
        with tempfile.TemporaryDirectory(prefix="rfp-outside-") as outside:
            target = Path(outside) / "external"
            target.write_text("external build input")
            link = self.root / "link"
            link.symlink_to(target)
            with self.assertRaisesRegex(ValueError, "escapes"):
                self.snapshot()
            link.unlink()
        self.write("target/generated.rs")
        (self.root / "link").symlink_to("target/generated.rs")
        with self.assertRaisesRegex(ValueError, "escapes"):
            self.snapshot()

    def test_only_named_build_outputs_and_evidence_envelopes_are_excluded(self):
        self.write("source.rs")
        before = self.snapshot()
        self.write("tools/oracle/bin/generated.dll")
        self.write("tools/woven-oracle/obj/generated.json")
        self.write("parity/evidence/current.json")
        self.assertEqual(self.snapshot(), before)
        self.write("tools/new-tool/bin/source.rs")
        self.assertNotEqual(self.snapshot(), before)

    def test_excluded_intermediate_symlink_cannot_redirect_source(self):
        self.write("source-a")
        self.write("source-b")
        intermediate = self.root / "parity/evidence/redirect"
        intermediate.parent.mkdir(parents=True)
        intermediate.symlink_to("../../source-a")
        (self.root / "source-alias").symlink_to("parity/evidence/redirect")
        with self.assertRaisesRegex(ValueError, "escapes"):
            self.snapshot()

    def test_directory_alias_cannot_hide_an_excluded_intermediate_link(self):
        self.write("source-a")
        self.write("source-b")
        intermediate = self.root / "parity/evidence/redirect"
        intermediate.parent.mkdir(parents=True)
        intermediate.symlink_to("../../source-a")
        (self.root / "parent-alias").symlink_to("parity", target_is_directory=True)
        (self.root / "source-alias").symlink_to("parent-alias/evidence/redirect")
        with self.assertRaises(ValueError):
            self.snapshot()

    def test_unreadable_source_directory_fails_instead_of_disappearing(self):
        source = self.write("unreadable/source.rs").parent
        scandir = os.scandir

        def failing_scandir(path):
            if Path(path) == source:
                raise PermissionError("source directory is unreadable")
            return scandir(path)

        with patch("subject.os.scandir", side_effect=failing_scandir), self.assertRaises(PermissionError):
            self.snapshot()

    def test_missing_required_inputs_fail(self):
        with self.assertRaisesRegex(ValueError, "Cargo.toml"):
            manifest(self.root, required=("Cargo.toml",))

    def test_evidence_symlinks_cannot_hide_source_changes(self):
        self.write("parity/evidence/source.rs")
        (self.root / "source.rs").symlink_to("parity/evidence/source.rs")
        with self.assertRaisesRegex(ValueError, "escapes"):
            self.snapshot()

    def test_tracked_source_cannot_be_hidden_inside_a_build_directory(self):
        self.write("tools/oracle/bin/hidden.rs")
        subprocess.run(["git", "init", "--quiet"], cwd=self.root, check=True)
        subprocess.run(["git", "add", "tools/oracle/bin/hidden.rs"], cwd=self.root, check=True)
        with self.assertRaisesRegex(ValueError, "tracked source"):
            self.snapshot()


if __name__ == "__main__":
    unittest.main()
