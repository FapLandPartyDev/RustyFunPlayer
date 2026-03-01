"""Observed NaN allowances cannot drift away from their original input and trace."""

import hashlib
import json
import shutil
import tempfile
import unittest
from pathlib import Path

from inventory import ROOT, UPSTREAM
from nan import check_nan_evidence


class NanEvidenceTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.metadata = json.loads((ROOT / "parity/nan-oracle.json").read_text())
        inputs = ["parity/nan-oracle.json", *self.metadata["fixtures"], *self.metadata["source"]]
        inputs += [record["path"] for record in self.metadata["origin"]["files"].values()]
        for relative in inputs:
            path = self.root / relative
            path.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / relative, path)

    def save_metadata(self):
        (self.root / "parity/nan-oracle.json").write_text(json.dumps(self.metadata))

    def change_fixture(self, change):
        relative = "parity/fixtures/upstream-nan-variants.json"
        path = self.root / relative
        fixture = json.loads(path.read_text())
        change(fixture)
        path.write_text(json.dumps(fixture))
        self.metadata["fixtures"][relative] = hashlib.sha256(path.read_bytes()).hexdigest()
        self.save_metadata()

    def test_original_observations_pass(self):
        check_nan_evidence(self.root, UPSTREAM)

    def test_falsified_origin_hash_fails(self):
        self.metadata["origin"]["inputSha256"] = "0" * 64
        self.save_metadata()
        with self.assertRaisesRegex(ValueError, "origin hash"):
            check_nan_evidence(self.root, UPSTREAM)

    def test_missing_original_evidence_role_fails(self):
        del self.metadata["origin"]["files"]["review"]
        self.save_metadata()
        with self.assertRaisesRegex(ValueError, "roles"):
            check_nan_evidence(self.root, UPSTREAM)

    def test_rehashed_observation_must_still_match_the_original_review(self):
        record = self.metadata["origin"]["files"]["observations"]
        path = self.root / record["path"]
        observations = json.loads(path.read_text())
        observations[0]["after"][0]["states"][0]["State"]["ScriptValue"] = "7ff800000000beef"
        path.write_text(json.dumps(observations))
        record["sha256"] = hashlib.sha256(path.read_bytes()).hexdigest()
        self.metadata["origin"]["observationSha256"] = record["sha256"]

        def change(fixture):
            fixture["cases"][0]["after"] = observations[0]["after"]

        self.change_fixture(change)
        with self.assertRaisesRegex(ValueError, "review attests different evidence"):
            check_nan_evidence(self.root, UPSTREAM)

    def test_rehashed_fixture_cannot_approve_an_unobserved_payload(self):
        def change(fixture):
            fixture["cases"][0]["after"][0]["states"][0]["State"]["ScriptValue"] = "7ff800000000beef"

        self.change_fixture(change)
        with self.assertRaisesRegex(ValueError, "differs from original"):
            check_nan_evidence(self.root, UPSTREAM)

    def test_rehashed_fixture_cannot_change_the_input(self):
        self.change_fixture(lambda fixture: fixture["cases"][0]["input"].update(position="8000000000000000"))
        with self.assertRaisesRegex(ValueError, "differs from original"):
            check_nan_evidence(self.root, UPSTREAM)

    def test_duplicate_case_cannot_replace_a_missing_case(self):
        def change(fixture):
            fixture["cases"][1] = fixture["cases"][0]

        self.change_fixture(change)
        with self.assertRaisesRegex(ValueError, "identities"):
            check_nan_evidence(self.root, UPSTREAM)


if __name__ == "__main__":
    unittest.main()
