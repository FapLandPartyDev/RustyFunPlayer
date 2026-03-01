"""Scoped milestones must not clear final requirements or waive replacements."""

import copy
import unittest
from unittest.mock import patch

import check


class GateTests(unittest.TestCase):
    def test_linux_baseline_checks_only_the_retained_baseline(self):
        manifest = {"controls": []}
        exclusions = {"excluded-control"}
        with (
            patch("sys.argv", ["check.py", "--linux-baseline"]),
            patch.object(check, "check_integrity", return_value=manifest),
            patch.object(check, "release_exclusions", return_value=(exclusions, {"deferred"})),
            patch.object(
                check, "linux_baseline_exclusions", return_value=exclusions | {"deferred-plugin"}
            ) as linux_scope,
            patch.object(check, "subject_digest", return_value="subject"),
            patch.object(check, "check_baseline") as baseline,
            patch.object(check, "check_patreon") as patreon,
        ):
            check.main()
        linux_scope.assert_called_once_with(manifest, exclusions)
        baseline.assert_called_once_with(
            manifest, "subject", exclusions | {"deferred-plugin"}, ui_scope="linux-baseline"
        )
        patreon.assert_not_called()

    def test_linux_delivery_retains_playback_and_builtin_shortcuts(self):
        manifest = check.load("parity/ui-manifest.json")
        release, _ = check.release_exclusions(manifest)
        linux = check.linux_baseline_exclusions(manifest, release)
        self.assertTrue(
            {
                "baseline.1e0ea9b1e98e",
                "MediaSource/Views/InternalMediaSource.xaml#ToggleButton-92d4cef233",
            }
            <= release
        )
        self.assertTrue({"baseline.c5b6fa34414e", "RootView.xaml#Button-3d0f79dbcf"} <= linux - release)
        self.assertFalse({"baseline.5e510bf13720", "baseline.207ca3d79377", "baseline.04368b63e860"} & linux)
        partial = check.load("parity/requirements-policy.json")["linuxBaseline"]["workflowScope"]
        self.assertTrue({"baseline.5e510bf13720", "baseline.04368b63e860"} <= partial.keys())
        self.assertFalse(partial.keys() & linux)

    def test_linux_plex_account_workflow_keeps_selection_refresh_and_credentials(self):
        manifest = check.load("parity/ui-manifest.json")
        release, _ = check.release_exclusions(manifest)
        linux = check.linux_baseline_exclusions(manifest, release)
        view = "MediaSource/Views/PlexMediaSource.xaml"
        self.assertIn(f"{view}#TextBlock-5fbb8bc0a2", linux - release)
        self.assertIn(f"{view}#TextBlock-6e9c21480b", linux - release)
        self.assertFalse(
            {
                "baseline.4ac7f8287a73",
                f"{view}#Button-23c046eed9",
                f"{view}#ToggleButton-5932e144b5",
                f"{view}#UriBox-6a953c2de5",
                f"{view}#Button-1ceb293b93",
                f"{view}#ComboBox-4b1dfc361e",
                f"{view}#TextBlock-13e4bf7e33",
                f"{view}#TextBox-c3ab56ad58",
            }
            & linux
        )

    def test_linux_scope_rejects_partial_notes_for_excluded_workflows(self):
        manifest = check.load("parity/ui-manifest.json")
        release, _ = check.release_exclusions(manifest)
        policy = check.load("parity/requirements-policy.json")
        policy["linuxBaseline"]["workflowScope"]["baseline.c5b6fa34414e"] = {
            "retained": "Unexpected",
            "excluded": "Unexpected",
        }
        original = check.load

        def load(path):
            return policy if path == "parity/requirements-policy.json" else original(path)

        with (
            patch.object(check, "load", side_effect=load),
            self.assertRaisesRegex(ValueError, "invalid retained Linux workflow scope"),
        ):
            check.linux_baseline_exclusions(manifest, release)

    def test_linux_scope_rejects_excluding_every_matched_state(self):
        policy = check.load("parity/requirements-policy.json")
        policy["linuxBaseline"]["uiStates"] = policy["uiReview"]["requiredStates"]["baseline"]
        with self.assertRaisesRegex(ValueError, "invalid Linux baseline UI state exclusions"):
            check.linux_review_states(policy)

    def test_conflicting_acceptance_scope_flags_are_rejected(self):
        with (
            patch("sys.argv", ["check.py", "--baseline", "--linux-baseline"]),
            patch("sys.stderr"),
            self.assertRaises(SystemExit) as error,
        ):
            check.main()
        self.assertEqual(error.exception.code, 2)

    def test_linux_delivery_still_verifies_the_source_and_exact_binary(self):
        arguments = [
            "check.py",
            "--linux-baseline",
            "--artifact",
            "binary",
            "--artifact-target",
            "target",
            "--archive",
            "archive",
        ]
        with (
            patch("sys.argv", arguments),
            patch.object(check, "check_integrity", return_value={}),
            patch.object(check, "release_exclusions", return_value=(set(), set())),
            patch.object(check, "linux_baseline_exclusions", return_value=set()),
            patch.object(check, "source_manifest", return_value={}),
            patch.object(check, "manifest_digest", return_value="subject"),
            patch.object(check, "check_baseline"),
            patch.object(check, "bundle_manifest", return_value={}),
            patch.object(check, "verify_source_archive") as source,
            patch.object(check, "inspect_archive", return_value={}),
            patch.object(check, "verify_artifact") as artifact,
            patch.object(check, "check_patreon") as patreon,
        ):
            check.main()
        source.assert_called_once_with(check.ROOT, {})
        artifact.assert_called_once()
        self.assertEqual(artifact.call_args.kwargs["subject"], "subject")
        patreon.assert_not_called()

    def test_user_exclusion_removes_only_named_rows_and_view(self):
        old_view, retained_view = "Sources/Excluded.xaml", "Sources/Retained.xaml"
        manifest = {
            "views": {old_view: "old", retained_view: "retained"},
            "controls": [
                {"id": "excluded.control", "view": old_view},
                {"id": "excluded.line", "view": retained_view},
                {"id": "kept", "view": retained_view},
            ],
        }
        baseline = {"requirements": [{"id": "old.source"}, {"id": "old.zip"}]}
        current = {"requirements": [{"id": "new.zip"}, {"id": "new.repository"}]}
        selection = {
            "integration": "Excluded source",
            "baseline": ["old.source"],
            "patreon": ["new.repository"],
            "views": [old_view],
            "controls": ["excluded.line"],
            "reason": "User excluded this integration",
        }
        policy = {
            "schema": 1,
            "target": "1.34.6",
            "superseded": [
                {
                    "id": "old.zip",
                    "replacement": "new.zip",
                    "reason": "Removed",
                    "source": "https://example.org",
                }
            ],
            "userExcluded": [selection],
        }
        files = {"parity/acceptance.json": baseline, "parity/requirements-policy.json": policy}
        with (
            patch.object(check, "load", side_effect=files.__getitem__),
            patch.object(check, "patreon_inventory", return_value=current),
        ):
            self.assertEqual(
                check.release_exclusions(manifest),
                ({"old.zip", "old.source", "excluded.control", "excluded.line"}, {"new.repository"}),
            )
            selection["controls"].append("unknown.line")
            with self.assertRaisesRegex(ValueError, "invalid user exclusion"):
                check.release_exclusions(manifest)
            selection["controls"].pop()
            selection["patreon"].append("new.zip")
            with self.assertRaisesRegex(ValueError, "invalid user exclusion"):
                check.release_exclusions(manifest)

    def test_linux_scope_preserves_retained_media_adapter_regressions(self):
        manifest = check.load("parity/ui-manifest.json")
        baseline, current = check.release_exclusions(manifest)
        self.assertIn("baseline.320565378eb4", baseline)
        self.assertTrue({"patreon.71d842bcfc82", "patreon.e563358f0e28"} <= current)
        self.assertNotIn("baseline.dfdafff9de3a", baseline)
        controls = {
            control["id"]
            for control in manifest["controls"]
            if control["view"] == "MediaSource/Views/MpcMediaSource.xaml"
        }
        self.assertTrue(controls)
        self.assertFalse(controls & baseline)
        self.assertNotIn("patreon.f2e04afa09ad", current)
        self.assertNotIn("patreon.8cb4a6f46db0", current)
        self.assertNotIn("patreon.4ac5abb0167c", current)

    def test_partial_requirements_retain_their_linux_workflows(self):
        manifest = check.load("parity/ui-manifest.json")
        policy = check.load("parity/requirements-policy.json")
        partial = policy["linuxWorkflowScope"]
        expected = {
            "baseline.2d0ff72edce4",
            "baseline.50d382584742",
            "baseline.487b092193e3",
            "baseline.c5b6fa34414e",
            "baseline.d67ed53b1d62",
        }
        self.assertEqual(partial.keys(), expected)
        self.assertFalse(expected & check.release_exclusions(manifest)[0])
        partial["baseline.320565378eb4"] = {"retained": "already retired", "excluded": "Windows"}
        original = check.load

        def load(relative):
            return policy if relative == "parity/requirements-policy.json" else original(relative)

        with (
            patch.object(check, "load", side_effect=load),
            self.assertRaisesRegex(ValueError, "invalid retained Linux workflow scope"),
        ):
            check.release_exclusions(manifest)

    def test_slr_exclusion_keeps_shared_web_and_other_repository_requirements(self):
        manifest = check.load("parity/ui-manifest.json")
        _, excluded = check.release_exclusions(manifest)
        slr = {row["id"] for row in check.patreon_inventory()["requirements"] if "SLR" in row["description"]}
        self.assertEqual(len(slr), 7)
        self.assertTrue(slr <= excluded)
        self.assertFalse({"patreon.0201a3b956a7", "patreon.3ce514c5fe6b", "patreon.cb9668b0fdd9"} & excluded)

    def test_wpf_infrastructure_stays_historical_and_rendered_elements_stay_required(self):
        manifest = check.load("parity/ui-manifest.json")
        excluded, _ = check.release_exclusions(manifest)
        for control in manifest["controls"]:
            if control["kind"] == "Application" or control["kind"].endswith("Converter"):
                self.assertIn(control["id"], excluded)
            elif control["view"] == "UI/Controls/Views/DeviceSettingsView.xaml" and control["kind"] in {
                "Button",
                "TextBlock",
                "DataGrid",
            }:
                self.assertNotIn(control["id"], excluded)
        historical_wpf = check.load("parity/requirements-policy.json")["historicalWpfKinds"]
        for requirement in historical_wpf["retainedRequirements"]:
            self.assertNotIn(requirement, excluded)

    def test_resource_policy_cannot_exempt_visible_control_types(self):
        manifest = check.load("parity/ui-manifest.json")
        policy = check.load("parity/requirements-policy.json")
        policy["historicalWpfKinds"]["kinds"].append("Button")
        original = check.load

        def load(relative):
            return policy if relative == "parity/requirements-policy.json" else original(relative)

        with (
            patch.object(check, "load", side_effect=load),
            self.assertRaisesRegex(ValueError, "invalid historical WPF resource policy"),
        ):
            check.release_exclusions(manifest)

    def test_release_reports_errors_in_both_requirement_sets(self):
        with (
            patch.object(check, "check_baseline", side_effect=ValueError("baseline failed")) as baseline,
            patch.object(check, "check_patreon", side_effect=ValueError("Patreon failed")) as patreon,
            self.assertRaisesRegex(ValueError, "baseline failed\nPatreon failed"),
        ):
            check.check_release_requirements({}, "subject", {"old"}, {"new"})
        baseline.assert_called_once_with({}, "subject", {"old"})
        patreon.assert_called_once_with("subject", {"new"})

    def test_removal_requires_an_existing_current_requirement_and_citation(self):
        manifest = {"controls": [{"id": "ui.old"}]}
        baseline = {"requirements": [{"id": "zip.old"}]}
        current = {"requirements": [{"id": "zip.removed"}]}
        policy = {
            "schema": 1,
            "target": "1.34.6",
            "superseded": [
                {
                    "id": "zip.old",
                    "replacement": "zip.removed",
                    "reason": "Removed upstream",
                    "source": "https://example.org/changelog",
                }
            ],
        }
        self.assertEqual(check.superseded_requirements(manifest, baseline, current, policy), {"zip.old"})
        for field, value in (("id", "unknown"), ("replacement", "unknown"), ("source", "")):
            invalid = copy.deepcopy(policy)
            invalid["superseded"][0][field] = value
            with self.assertRaises(ValueError):
                check.superseded_requirements(manifest, baseline, current, invalid)
        policy["superseded"] *= 2
        with self.assertRaises(ValueError):
            check.superseded_requirements(manifest, baseline, current, policy)


class EvidenceFixture(unittest.TestCase):
    def setUp(self):
        import tempfile
        from pathlib import Path

        self.directory = tempfile.TemporaryDirectory(prefix="rfp-gate-roles-")
        self.addCleanup(self.directory.cleanup)
        self.root = Path(self.directory.name)
        patcher = patch.object(check, "ROOT", self.root)
        patcher.start()
        self.addCleanup(patcher.stop)
        self.write("source.rs", "source")
        self.write("execution.log", "test passed")
        self.write("review.log", "independent scoped review")
        self.scope = {"milestones": {"scope": ["obligation", "nixos"]}}
        self.write_json("parity/requirements-policy.json", self.scope)
        self.milestone = {
            "requirements": [
                {"id": identity, "status": "pass", "evidence": ["execution.json"]}
                for identity in ("obligation", "nixos")
            ],
            "review": {"verdict": "pass", "evidence": ["review.json"]},
        }
        self.execution = self.record("execution", ["obligation", "nixos"], "execution.log")
        self.write_json("execution.json", self.execution)
        self.review = self.record("independent-review", ["milestone-review.scope"], "review.log")
        self.review["inputs"]["execution.json"] = check.digest(self.root / "execution.json")
        self.write_json("review.json", self.review)
        self.save()

    def write(self, path, contents):
        target = self.root / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(contents)

    def write_json(self, path, contents):
        import json

        self.write(path, json.dumps(contents))

    def record(self, kind, covers, output):
        return {
            "upstream": check.UPSTREAM,
            "status": "pass",
            "kind": kind,
            "covers": covers,
            "command": "actual command",
            "build": {
                "subject": "subject",
                "target": "linux",
                "environment": "test",
                "command": "build",
                "toolchain": "pinned",
            },
            "inputs": {"source.rs": check.digest(self.root / "source.rs")},
            "outputs": {output: check.digest(self.root / output)},
        }

    def save(self):
        self.write_json("parity/milestones.json", {"milestones": {"scope": self.milestone}})


class MilestoneEvidenceTests(EvidenceFixture):
    def test_real_execution_and_bound_independent_review_pass(self):
        check.check_milestone("scope", "subject")

    def test_scope_cannot_shrink_in_mutable_envelope(self):
        self.milestone["requirements"].pop()
        self.save()
        with self.assertRaisesRegex(ValueError, "source-bound scope"):
            check.check_milestone("scope", "subject")

    def test_missing_or_stale_execution_and_pending_review_fail(self):
        for identity in ("missing", "pass"):
            self.milestone["requirements"][0]["status"] = identity
            self.milestone["review"]["verdict"] = "pending"
            self.save()
            with self.assertRaises(ValueError):
                check.check_milestone("scope", "subject")
        self.milestone["review"]["verdict"] = "pass"
        self.save()
        self.write("execution.log", "modified after execution")
        with self.assertRaises(ValueError):
            check.check_milestone("scope", "subject")

    def test_review_cannot_replace_execution_or_reuse_its_record(self):
        self.execution["kind"] = "independent-review"
        self.execution["covers"].append("milestone-review.scope")
        self.write_json("execution.json", self.execution)
        self.milestone["review"]["evidence"] = ["execution.json"]
        self.save()
        with self.assertRaises(ValueError):
            check.check_milestone("scope", "subject")

    def test_execution_cannot_replace_review(self):
        self.review["kind"] = "execution"
        self.write_json("review.json", self.review)
        with self.assertRaises(ValueError):
            check.check_milestone("scope", "subject")

    def test_changed_execution_metadata_invalidates_approval(self):
        for field in ("command", "environment"):
            altered = copy.deepcopy(self.execution)
            altered["build"][field] = "changed after review"
            self.write_json("execution.json", altered)
            with self.assertRaises(ValueError):
                check.check_milestone("scope", "subject")


class VisualReviewTests(EvidenceFixture):
    """Synthetic images exercise evidence binding, not actual visual acceptance."""

    def ui_evidence(self):
        from PIL import Image

        for name in ("original.png", "candidate.png"):
            Image.new("RGBA", (600, 408), (245, 245, 245, 255)).save(self.root / name)
        self.scope["uiStandard"] = check.UI_STANDARD
        self.scope["uiReview"] = {"requiredStates": {"baseline": ["idle"]}}
        self.write_json("parity/requirements-policy.json", self.scope)
        self.review["inputs"]["original.png"] = check.digest(self.root / "original.png")
        self.review["outputs"]["candidate.png"] = check.digest(self.root / "candidate.png")
        self.review["ui"] = {
            "standard": check.UI_STANDARD,
            "visual": "pass",
            "functional": "pass",
            "comparisons": [
                {
                    "state": "idle",
                    "reference": "original.png",
                    "candidate": "candidate.png",
                    "matchedState": {"size": [600, 408], "dpi": 96, "theme": "light", "content": "idle"},
                }
            ],
            "deviations": [],
        }
        self.write_json("review.json", self.review)

    def accepted(self):
        return check.check_review(
            self.milestone["review"],
            "milestone-review.scope",
            "subject",
            [["execution.json"]],
            ui_required=True,
        )

    def test_functional_only_review_cannot_pass_visual_ui_gate(self):
        self.scope["uiStandard"] = check.UI_STANDARD
        self.write_json("parity/requirements-policy.json", self.scope)
        self.assertFalse(self.accepted())
        self.ui_evidence()
        self.assertTrue(self.accepted())

    def test_visual_and_functional_verdicts_and_matched_captures_are_required(self):
        self.ui_evidence()
        original = copy.deepcopy(self.review)
        for key, value in (("visual", "fail"), ("functional", "fail"), ("comparisons", [])):
            self.review = copy.deepcopy(original)
            self.review["ui"][key] = value
            self.write_json("review.json", self.review)
            self.assertFalse(self.accepted())
        self.review = copy.deepcopy(original)
        del self.review["ui"]["comparisons"][0]["matchedState"]["dpi"]
        self.write_json("review.json", self.review)
        self.assertFalse(self.accepted())

    def test_only_justified_minor_deviations_can_pass(self):
        self.ui_evidence()
        deviation = {
            "state": "idle",
            "severity": "minor",
            "description": "Small platform raster difference",
            "reason": "Independently judged minor in the matched screenshots",
        }
        self.review["ui"]["deviations"] = [deviation]
        self.write_json("review.json", self.review)
        self.assertTrue(self.accepted())
        for field, value in (("severity", "major"), ("reason", ""), ("state", "uncompared")):
            changed = copy.deepcopy(self.review)
            changed["ui"]["deviations"][0][field] = value
            self.write_json("review.json", changed)
            self.assertFalse(self.accepted())

    def test_stale_or_unbound_images_cannot_pass(self):
        self.ui_evidence()
        del self.review["outputs"]["candidate.png"]
        self.write_json("review.json", self.review)
        self.assertFalse(self.accepted())
        self.ui_evidence()
        (self.root / "candidate.png").write_bytes(b"changed after review")
        self.assertFalse(self.accepted())

    def test_image_geometry_and_metadata_cannot_be_fabricated(self):
        from PIL import Image

        self.ui_evidence()
        for size in ([True, 408], [-1, 408], [600.0, 408], "600x408"):
            changed = copy.deepcopy(self.review)
            changed["ui"]["comparisons"][0]["matchedState"]["size"] = size
            self.write_json("review.json", changed)
            self.assertFalse(self.accepted())
        for dpi in (True, 0, -96, float("nan"), 1000000, "96"):
            changed = copy.deepcopy(self.review)
            changed["ui"]["comparisons"][0]["matchedState"]["dpi"] = dpi
            self.write_json("review.json", changed)
            self.assertFalse(self.accepted())
        self.write_json("review.json", self.review)
        Image.new("RGBA", (1, 1)).save(self.root / "candidate.png")
        self.review["outputs"]["candidate.png"] = check.digest(self.root / "candidate.png")
        self.write_json("review.json", self.review)
        self.assertFalse(self.accepted())

    def test_text_and_invalid_compressed_pixels_cannot_be_screenshots(self):
        import struct
        import zlib

        self.ui_evidence()

        def chunk(kind, data):
            return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

        header = chunk(b"IHDR", struct.pack(">IIBBBBB", 600, 408, 8, 6, 0, 0, 0))
        incomplete = (
            b"\x89PNG\r\n\x1a\n" + header + chunk(b"IDAT", zlib.compress(b"\0short")) + chunk(b"IEND", b"")
        )
        for data in (b"a text log with a PNG filename", incomplete):
            (self.root / "candidate.png").write_bytes(data)
            self.review["outputs"]["candidate.png"] = check.digest(self.root / "candidate.png")
            self.write_json("review.json", self.review)
            self.assertFalse(self.accepted())

    def test_linux_review_omits_plugin_states_but_keeps_playback_states(self):
        self.ui_evidence()
        states = self.scope["uiReview"]["requiredStates"]["baseline"]
        states.append("plugin-view")
        self.scope["linuxBaseline"] = {"uiStates": ["plugin-view"]}
        self.write_json("parity/requirements-policy.json", self.scope)
        self.assertFalse(check.check_ui_review(["review.json"], "baseline"))
        self.assertTrue(check.check_ui_review(["review.json"], "linux-baseline"))
        states.append("expanded")
        self.write_json("parity/requirements-policy.json", self.scope)
        self.assertFalse(check.check_ui_review(["review.json"], "linux-baseline"))

    def test_required_representative_states_cannot_be_omitted(self):
        from PIL import Image

        self.ui_evidence()
        self.scope["uiReview"]["requiredStates"]["baseline"].append("expanded")
        self.write_json("parity/requirements-policy.json", self.scope)
        self.assertFalse(self.accepted())
        comparison = copy.deepcopy(self.review["ui"]["comparisons"][0])
        comparison["state"] = "expanded"
        self.review["ui"]["comparisons"].append(comparison)
        self.write_json("review.json", self.review)
        self.assertFalse(self.accepted(), "The same capture pair cannot be relabeled as another state")
        for role, name in (("inputs", "expanded-original.png"), ("outputs", "expanded-candidate.png")):
            Image.new("RGBA", (600, 538), (240, 240, 240, 255)).save(self.root / name)
            self.review[role][name] = check.digest(self.root / name)
        comparison["reference"] = "expanded-original.png"
        comparison["candidate"] = "expanded-candidate.png"
        comparison["matchedState"] = {
            "size": [600, 538],
            "dpi": 96,
            "theme": "light",
            "content": "expanded axis controls",
        }
        self.write_json("review.json", self.review)
        self.assertTrue(self.accepted())

    def test_copied_pairs_need_an_explicit_reviewed_equivalence(self):
        self.ui_evidence()
        self.scope["uiReview"]["requiredStates"]["baseline"].append("restored")
        self.write_json("parity/requirements-policy.json", self.scope)
        comparison = copy.deepcopy(self.review["ui"]["comparisons"][0])
        comparison["state"] = "restored"
        for key, role in (("reference", "inputs"), ("candidate", "outputs")):
            copied = "restored-" + comparison[key]
            (self.root / copied).write_bytes((self.root / comparison[key]).read_bytes())
            comparison[key] = copied
            self.review[role][copied] = check.digest(self.root / copied)
        self.review["ui"]["comparisons"].append(comparison)
        self.write_json("review.json", self.review)
        self.assertFalse(self.accepted())
        comparison["equivalentTo"] = {
            "state": "idle",
            "reason": "Independent review checked restoration interactions and identical rendered controls",
        }
        self.write_json("review.json", self.review)
        self.assertTrue(self.accepted())
        for field, value in (("state", "uncompared"), ("reason", " ")):
            changed = copy.deepcopy(self.review)
            changed["ui"]["comparisons"][1]["equivalentTo"][field] = value
            self.write_json("review.json", changed)
            self.assertFalse(self.accepted())
