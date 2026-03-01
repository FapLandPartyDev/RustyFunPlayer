"""Review records must match the files they pin or be marked historical."""

import hashlib
import json
import subprocess
import tempfile
import unittest
from pathlib import Path

from inventory import ROOT
from review_pins import REGISTRY, check_review_pins


def sha(text):
    return hashlib.sha256(text.encode()).hexdigest()


class ReviewPinTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.write("crates/core/src/text/ordinal.rs", "reviewed")
        self.write("crates/core/src/other.rs", "other")
        (self.root / "parity/reviews").mkdir(parents=True)

    def write(self, relative, text):
        path = self.root / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)

    def record(self, name, content):
        self.write(f"parity/reviews/{name}", json.dumps(content))

    def registry(self, historical=None, aliases=None):
        document = {"schema": 1, "historical": historical or {}, "aliases": aliases or {}}
        self.write(REGISTRY, json.dumps(document))

    def test_matching_path_pins_and_unique_suffixes_pass(self):
        self.record(
            "current.json",
            {
                "hashes": {"crates/core/src/other.rs": sha("other"), "text/ordinal.rs": sha("reviewed")},
                "inputs": [{"path": "ordinal.rs", "sha256": sha("reviewed")}],
                "external": {"probe.log": "0" * 64, "/tmp/elsewhere/report.json": "1" * 64},
            },
        )
        current, historical = check_review_pins(self.root)
        self.assertEqual(
            current, {"current.json": ["crates/core/src/other.rs", "crates/core/src/text/ordinal.rs"]}
        )
        self.assertEqual(historical, [])

    def test_changed_pinned_file_fails(self):
        self.record("ordinal.json", {"production_hashes": {"ordinal.rs": sha("reviewed")}})
        self.write("crates/core/src/text/ordinal.rs", "reformatted")
        message = "ordinal.json pins changed files: crates/core/src/text/ordinal.rs"
        with self.assertRaisesRegex(ValueError, message):
            check_review_pins(self.root)

    def test_removed_pinned_file_fails(self):
        self.record("icons.json", {"crates/core/src/removed.rs": sha("gone")})
        with self.assertRaisesRegex(ValueError, r"crates/core/src/removed.rs \(removed\)"):
            check_review_pins(self.root)

    def test_historical_marker_accepts_stale_record(self):
        self.record("ordinal.json", {"production_hashes": {"ordinal.rs": sha("old")}})
        self.write("notes/change.md", "change")
        self.registry({"ordinal.json": {"status": "historical", "reason": "Reviewed an older revision."}})
        self.assertEqual(check_review_pins(self.root), ({}, ["ordinal.json"]))
        self.registry(
            {"ordinal.json": {"status": "superseded", "reason": "Re-reviewed.", "notes": ["notes/change.md"]}}
        )
        self.assertEqual(check_review_pins(self.root), ({}, ["ordinal.json"]))

    def test_marker_requires_reason_and_superseding_note(self):
        self.record("ordinal.json", {"ordinal.rs": sha("old")})
        for entry, message in (
            ({"status": "historical", "reason": " "}, "a reason"),
            ({"status": "frozen", "reason": "x"}, "a reason"),
            ({"status": "superseded", "reason": "x"}, "must link its replacement"),
            ({"status": "historical", "reason": "x", "notes": ["missing.md"]}, "missing note"),
        ):
            with self.subTest(entry=entry):
                self.registry({"ordinal.json": entry})
                with self.assertRaisesRegex(ValueError, message):
                    check_review_pins(self.root)

    def test_marker_for_missing_or_unpinned_record_fails(self):
        self.registry({"gone.json": {"status": "historical", "reason": "x"}})
        with self.assertRaisesRegex(ValueError, "lists missing review records: gone.json"):
            check_review_pins(self.root)
        self.record("external.json", {"probe.log": sha("log")})
        self.registry({"external.json": {"status": "historical", "reason": "x"}})
        with self.assertRaisesRegex(ValueError, "pins no repository file"):
            check_review_pins(self.root)

    def test_alias_binds_non_path_key(self):
        self.record("final.json", {"final_source_sha256": sha("other")})
        self.assertEqual(check_review_pins(self.root), ({}, []))
        self.registry(aliases={"final.json": {sha("other"): "crates/core/src/other.rs"}})
        self.assertEqual(check_review_pins(self.root), ({"final.json": ["crates/core/src/other.rs"]}, []))
        self.write("crates/core/src/other.rs", "edited")
        with self.assertRaisesRegex(ValueError, "final.json pins changed files"):
            check_review_pins(self.root)

    def test_alias_must_name_a_pinned_hash(self):
        self.record("final.json", {"final_source_sha256": sha("other")})
        self.registry(aliases={"final.json": {sha("unrelated"): "crates/core/src/other.rs"}})
        with self.assertRaisesRegex(ValueError, "pins no hash"):
            check_review_pins(self.root)

    def test_ambiguous_bare_name_and_ignored_files_are_not_pins(self):
        self.write("vendor/plot/ordinal.rs", "vendored")
        self.write("target/debug/build.rs", "generated")
        self.record("ambiguous.json", {"ordinal.rs": sha("old"), "target/debug/build.rs": sha("old")})
        self.assertEqual(check_review_pins(self.root), ({}, []))

    def test_git_listing_skips_ignored_worktrees(self):
        self.write(".gitignore", "worktrees/\n")
        self.write("worktrees/copy/crates/core/src/text/ordinal.rs", "copy")
        subprocess.run(["git", "init", "-q"], cwd=self.root, check=True)
        self.record("ordinal.json", {"ordinal.rs": sha("reviewed")})
        current, _ = check_review_pins(self.root)
        self.assertEqual(current, {"ordinal.json": ["crates/core/src/text/ordinal.rs"]})

    def test_repository_records_pass(self):
        current, historical = check_review_pins(ROOT)
        self.assertTrue(historical)
        self.assertFalse(set(current) & set(historical))


if __name__ == "__main__":
    unittest.main()
