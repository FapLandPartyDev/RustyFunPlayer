"""A passing source review must never authorize an untested replacement binary."""

import copy
import hashlib
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import Mock, patch

from artifacts import bundle_digest, bundle_manifest, inspect_archive, verify_artifact
from check import check_evidence
from package import write_archive


class ArtifactTests(unittest.TestCase):
    def setUp(self):
        self.arguments = {
            "path": "dist/rustyfunplayer",
            "target": "x86_64-unknown-linux-gnu",
            "subject": "current-source-subject",
            "bundle": {
                "dist/rustyfunplayer": {
                    "mode": "100755",
                    "sha256": hashlib.sha256(b"reviewed binary").hexdigest(),
                }
            },
            "evidence": Mock(return_value=True),
        }
        self.arguments["archive"] = {
            "path": ".artifacts/delivery/application.tar.gz",
            "sha256": hashlib.sha256(b"archive").hexdigest(),
            "files": copy.deepcopy(self.arguments["bundle"]),
        }
        self.record = {
            "schema": 1,
            "subject": self.arguments["subject"],
            "artifacts": [
                {
                    "target": self.arguments["target"],
                    "profile": "release",
                    "path": self.arguments["path"],
                    "sha256": self.arguments["bundle"]["dist/rustyfunplayer"]["sha256"],
                    "files": copy.deepcopy(self.arguments["bundle"]),
                    "archive": {key: self.arguments["archive"][key] for key in ("path", "sha256")},
                    "evidence": ["execution.json"],
                    "review": ["review.json"],
                }
            ],
        }

    def test_exact_binary_requires_execution_and_independent_review(self):
        verify_artifact(self.record, **self.arguments)
        calls = self.arguments["evidence"].call_args_list
        self.assertEqual(len(calls), 2)
        self.assertEqual(calls[0].args[0], ["execution.json"])
        self.assertEqual(calls[1].args[0], ["review.json"])
        self.assertEqual(calls[0].args[1], "artifact::x86_64-unknown-linux-gnu::release")
        self.assertEqual(calls[1].args[1], "artifact-review::x86_64-unknown-linux-gnu::release")
        self.assertEqual(calls[0].args[3], "dist/rustyfunplayer")
        for call, role in zip(calls, ("execution", "independent-review"), strict=True):
            self.assertEqual(call.kwargs["expected_kind"], role)
            self.assertEqual(
                call.kwargs["expected_build"],
                {
                    "target": self.arguments["target"],
                    "profile": "release",
                    "bundle": bundle_digest(self.arguments["bundle"]),
                    "archive": self.arguments["archive"]["sha256"],
                },
            )

    def test_changed_binary_source_target_or_profile_cannot_reuse_acceptance(self):
        for field, value in (
            ("subject", "stale-source"),
            ("target", "aarch64-apple-darwin"),
        ):
            with self.subTest(field=field), self.assertRaises(ValueError):
                verify_artifact(self.record, **(self.arguments | {field: value}))
        self.record["artifacts"][0]["profile"] = "debug"
        with self.assertRaises(ValueError):
            verify_artifact(self.record, **self.arguments)

    def test_changed_binary_and_extra_runtime_payloads_cannot_reuse_acceptance(self):
        for path in ("dist/rustyfunplayer", "dist/unreviewed-runtime.dll"):
            bundle = copy.deepcopy(self.arguments["bundle"])
            bundle[path] = {"mode": "100644", "sha256": hashlib.sha256(b"different").hexdigest()}
            with self.subTest(path=path), self.assertRaisesRegex(ValueError, "unreviewed|archive"):
                verify_artifact(self.record, **(self.arguments | {"bundle": bundle}))

    def test_one_record_cannot_claim_to_be_execution_and_review(self):
        self.record["artifacts"][0]["review"] = ["execution.json"]
        with self.assertRaisesRegex(ValueError, "also"):
            verify_artifact(self.record, **self.arguments)

    def test_build_profile_and_role_are_verified_against_real_evidence(self):
        with tempfile.TemporaryDirectory(prefix="rfp-artifact-test-") as temporary:
            root = Path(temporary)
            (root / "dist").mkdir()
            (root / "dist/rustyfunplayer").write_bytes(b"reviewed binary")
            archive_path = root / self.arguments["archive"]["path"]
            archive_path.parent.mkdir(parents=True)
            archive_path.write_bytes(b"archive")
            checksum = hashlib.sha256(b"reviewed binary").hexdigest()
            evidence = {
                "upstream": "36c08fbb99ac9398a63ff1cca1bbf68cd2228a94",
                "status": "pass",
                "kind": "execution",
                "covers": ["artifact::x86_64-unknown-linux-gnu::release"],
                "command": "execute candidate",
                "inputs": {
                    "dist/rustyfunplayer": checksum,
                    self.arguments["archive"]["path"]: self.arguments["archive"]["sha256"],
                },
                "outputs": {"dist/rustyfunplayer": checksum},
                "build": {
                    "subject": self.arguments["subject"],
                    "target": "aarch64-apple-darwin",
                    "profile": "debug",
                    "bundle": bundle_digest(self.arguments["bundle"]),
                    "archive": self.arguments["archive"]["sha256"],
                    "environment": "test",
                    "command": "build",
                    "toolchain": "test",
                },
            }
            (root / "execution.json").write_text(json.dumps(evidence))
            with patch("check.ROOT", root):
                with self.assertRaisesRegex(ValueError, "execution evidence"):
                    verify_artifact(self.record, **(self.arguments | {"evidence": check_evidence}))
                evidence["build"].update(target=self.arguments["target"], profile="release")
                evidence["kind"] = "independent-review"
                (root / "execution.json").write_text(json.dumps(evidence))
                with self.assertRaisesRegex(ValueError, "execution evidence"):
                    verify_artifact(self.record, **(self.arguments | {"evidence": check_evidence}))

    def test_changing_only_excluded_acceptance_cannot_relabel_bundle_modes(self):
        with tempfile.TemporaryDirectory(prefix="rfp-bundle-mode-test-") as temporary:
            root = Path(temporary)
            binary = root / "dist/rustyfunplayer"
            binary.parent.mkdir()
            binary.write_bytes(b"reviewed binary")
            binary.chmod(0o755)
            bundle = bundle_manifest(root)
            self.arguments["bundle"] = bundle
            self.record["artifacts"][0]["files"] = bundle
            archive_path = self.arguments["archive"]["path"]
            write_archive(root, root / archive_path)
            archive = inspect_archive(root, archive_path)
            self.arguments["archive"] = archive
            self.record["artifacts"][0]["archive"] = {key: archive[key] for key in ("path", "sha256")}
            for filename, role, requirement in (
                ("execution.json", "execution", "artifact"),
                ("review.json", "independent-review", "artifact-review"),
            ):
                (root / filename).write_text(
                    json.dumps(
                        {
                            "upstream": "36c08fbb99ac9398a63ff1cca1bbf68cd2228a94",
                            "status": "pass",
                            "kind": role,
                            "covers": [f"{requirement}::{self.arguments['target']}::release"],
                            "command": "execute",
                            "inputs": {
                                "dist/rustyfunplayer": bundle["dist/rustyfunplayer"]["sha256"],
                                archive_path: archive["sha256"],
                            },
                            "outputs": {"dist/rustyfunplayer": bundle["dist/rustyfunplayer"]["sha256"]},
                            "build": {
                                "subject": self.arguments["subject"],
                                "target": self.arguments["target"],
                                "profile": "release",
                                "bundle": bundle_digest(bundle),
                                "archive": archive["sha256"],
                                "environment": "test",
                                "command": "build",
                                "toolchain": "test",
                            },
                        }
                    )
                )
            with patch("check.ROOT", root):
                verify_artifact(self.record, **(self.arguments | {"evidence": check_evidence}))
                binary.chmod(0o644)
                changed = bundle_manifest(root)
                self.record["artifacts"][0]["files"] = changed
                write_archive(root, root / archive_path)
                changed_archive = inspect_archive(root, archive_path)
                self.record["artifacts"][0]["archive"] = {
                    key: changed_archive[key] for key in ("path", "sha256")
                }
                with self.assertRaisesRegex(ValueError, "execution evidence"):
                    verify_artifact(
                        self.record,
                        **(
                            self.arguments
                            | {"bundle": changed, "archive": changed_archive, "evidence": check_evidence}
                        ),
                    )

    def test_bundle_manifest_includes_runtime_libraries_and_rejects_symlinks(self):
        with tempfile.TemporaryDirectory(prefix="rfp-bundle-test-") as temporary:
            root = Path(temporary)
            (root / "dist").mkdir()
            (root / "dist/app").write_bytes(b"application")
            before = bundle_manifest(root)
            (root / "dist/runtime.dll").write_bytes(b"runtime")
            self.assertNotEqual(before, bundle_manifest(root))
            (root / "dist/alias").symlink_to("app")
            with self.assertRaisesRegex(ValueError, "symlinks"):
                bundle_manifest(root)

    def test_missing_or_rejected_evidence_fails(self):
        for responses in ((False,), (True, False)):
            with self.subTest(responses=responses), self.assertRaisesRegex(ValueError, "evidence|review"):
                verify_artifact(self.record, **(self.arguments | {"evidence": Mock(side_effect=responses)}))

    def test_duplicate_acceptance_cannot_select_a_convenient_record(self):
        self.record["artifacts"].append(copy.deepcopy(self.record["artifacts"][0]))
        with self.assertRaisesRegex(ValueError, "duplicate"):
            verify_artifact(self.record, **self.arguments)

    def test_noncanonical_paths_are_rejected(self):
        for path in ("../binary", "/tmp/binary", "dist/../binary", "dist//binary", "dist\\binary", "."):
            with self.subTest(path=path), self.assertRaisesRegex(ValueError, "canonical"):
                verify_artifact(self.record, **(self.arguments | {"path": path}))


if __name__ == "__main__":
    unittest.main()
