"""Rehashed SVG edits cannot silently replace reviewed original artwork."""

import contextlib
import hashlib
import io
import json
import shutil
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from inventory import ROOT

from tools.icons import check as icons


class IconIntegrityTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        oracle = json.loads((ROOT / "parity/icon-oracle.json").read_text())
        inputs = [
            "parity/icon-oracle.json",
            "assets/icons/provenance.json",
            "crates/rfp-ui/src/assets.rs",
            "reference/windows-1.32.1/native-initial/reference-summary.json",
            *oracle["files"],
        ]
        inputs.extend(file.relative_to(ROOT) for file in (ROOT / "assets/icons").glob("*.svg"))
        for relative in inputs:
            destination = self.root / relative
            destination.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / relative, destination)
        root_patch = patch.object(icons, "ROOT", self.root)
        root_patch.start()
        self.addCleanup(root_patch.stop)

    def change_svg_and_rehash(self, change):
        path = self.root / "assets/icons/play.svg"
        path.write_bytes(change(path.read_bytes()))
        manifest_path = self.root / "assets/icons/provenance.json"
        manifest = json.loads(manifest_path.read_text())
        next(row for row in manifest["Icons"] if row["File"] == "play.svg")["SHA256"] = hashlib.sha256(
            path.read_bytes()
        ).hexdigest()
        manifest_path.write_text(json.dumps(manifest))

    def test_reviewed_originals_pass(self):
        with contextlib.redirect_stdout(io.StringIO()):
            icons.check()

    def test_rehashed_geometry_edit_fails(self):
        self.change_svg_and_rehash(lambda data: data.replace(b'd="M8,5.14', b'd="M8,5.15'))
        with self.assertRaisesRegex(ValueError, "geometry or bytes differ"):
            icons.check()

    def test_rehashed_fill_rule_edit_fails(self):
        self.change_svg_and_rehash(lambda data: data.replace(b"evenodd", b"nonzero"))
        with self.assertRaisesRegex(ValueError, "fill rule"):
            icons.check()

    def test_asset_registration_mismatch_fails(self):
        path = self.root / "crates/rfp-ui/src/assets.rs"
        path.write_text(path.read_text().replace('"rfp/play.svg"', '"rfp/replacement.svg"'))
        with self.assertRaisesRegex(ValueError, "icon sets differ"):
            icons.check()

    def test_missing_artwork_license_fails(self):
        (self.root / "licenses/MaterialDesign-Icons-Apache-2.0.txt").unlink()
        with self.assertRaises(FileNotFoundError):
            icons.check()

    def test_modified_author_fails(self):
        path = self.root / "assets/icons/provenance.json"
        manifest = json.loads(path.read_text())
        manifest["Icons"][0]["Author"] = "Replacement"
        path.write_text(json.dumps(manifest))
        with self.assertRaisesRegex(ValueError, "author differs"):
            icons.check()


if __name__ == "__main__":
    unittest.main()
