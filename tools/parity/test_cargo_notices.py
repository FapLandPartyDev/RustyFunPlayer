import hashlib
import json
import tempfile
import unittest
from pathlib import Path

from cargo_notices import CRATES_IO, NOTICE_REVIEWS, collect, write_notices

TARGET = "x86_64-unknown-linux-gnu"
LICENSE = b"Original copyright and license\r\n"
CHECKSUM = "a" * 64


class CargoNoticesTest(unittest.TestCase):
    def setUp(self):
        self.root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.workspace = self.root / "checkout"
        self.packages = []
        self.tree = []
        self.lock = []
        self.app = self.package("rfp-ui", local="crates/rfp-ui", license="AGPL-3.0-or-later")
        self.include(self.app)
        self.write(self.workspace / "LICENSE.md", LICENSE)
        self.write(self.workspace / NOTICE_REVIEWS / "index.json", b"{}")

    @staticmethod
    def write(path, content):
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(content)

    def package(self, name, *, version="1.0.0", local=None, license="MIT", license_file=None):
        directory = self.workspace / local if local else self.root / "cargo-cache" / f"{name}-{version}"
        manifest = directory / "Cargo.toml"
        self.write(manifest, b"")
        package = {
            "id": f"{directory}#{name}@{version}",
            "name": name,
            "version": version,
            "manifest_path": str(manifest),
            "source": None if local else CRATES_IO,
            "license": license,
            "license_file": license_file,
        }
        self.packages.append(package)
        self.lock.append(f'[[package]]\nname = "{name}"\nversion = "{version}"\n')
        if local is None:
            self.lock[-1] += f'source = "{CRATES_IO}"\nchecksum = "{CHECKSUM}"\n'
        return package

    def include(self, package, suffix=""):
        label = f"{package['name']} v{package['version']}"
        if package["source"] is None:
            label += f" ({Path(package['manifest_path']).parent})"
        self.tree.append(label + suffix)

    def notice(self, package, relative, content=LICENSE):
        path = Path(package["manifest_path"]).parent / relative
        self.write(path, content)
        return path

    def collect(self):
        # Keep equivalent lockfile bytes when only the metadata order changes.
        self.write(self.workspace / "Cargo.lock", "\n".join(self.lock).encode())
        metadata = {
            "packages": self.packages,
            "workspace_members": [self.app["id"]],
        }
        payload = collect(self.workspace, TARGET, TARGET, metadata, "\n".join(self.tree))
        bom = json.loads(payload["bom.json"])
        packages = {(record["name"], record["version"]): record for record in bom["packages"]}
        return payload, packages

    def test_target_graph_origins_and_reproducibility(self):
        runtime = self.package("common", license="Apache-2.0 WITH LLVM-exception OR (MIT AND Unicode-3.0)")
        build = self.package("common", version="2.0.0", license="MIT/Apache-2.0")
        patched = self.package("patched", local="vendor/patched")
        self.package("dev-only")
        self.include(runtime)
        self.include(runtime, " (*)")
        self.include(build, " (proc-macro) (*)")
        self.include(patched)
        self.notice(runtime, "LICENSE-MIT")
        self.notice(build, "COPYING")
        self.notice(patched, "LICENSE.md")

        payload, packages = self.collect()
        self.assertEqual(
            set(packages),
            {("common", "1.0.0"), ("common", "2.0.0"), ("rfp-ui", "1.0.0"), ("patched", "1.0.0")},
        )
        self.assertEqual(
            packages["common", "1.0.0"]["origin"],
            {"kind": "registry", "source": CRATES_IO, "sha256": CHECKSUM},
        )
        self.assertEqual(packages["common", "1.0.0"]["license_expression"], runtime["license"])
        self.assertEqual(packages["common", "2.0.0"]["license_expression"], "MIT OR Apache-2.0")
        self.assertEqual(packages["common", "2.0.0"]["license_as_declared"], build["license"])
        self.assertEqual(
            packages["patched", "1.0.0"]["origin"], {"kind": "path", "manifest": "vendor/patched/Cargo.toml"}
        )
        self.assertEqual(packages["rfp-ui", "1.0.0"]["notices"][0]["source_path"], "LICENSE.md")
        self.assertNotIn(str(self.root).encode(), payload["bom.json"])
        self.packages.reverse()
        self.tree.reverse()
        self.assertEqual(self.collect()[0], payload)
        self.tree.append("unknown v1.0.0")
        with self.assertRaisesRegex(ValueError, "differs from the locked Cargo metadata"):
            self.collect()

    def test_original_notice_bytes_and_declared_license_paths(self):
        explicit = self.package("explicit", license=None, license_file="legal/terms")
        nested = self.package("nested")
        for package in (explicit, nested):
            self.include(package)
        self.notice(explicit, "legal/terms")
        self.notice(explicit, "Third-Party-Notices.rtf", b"{\\rtf1\r\n}")
        self.notice(nested, "vendor/fonts/FiraMono-LICENSE")
        self.notice(nested, "vendor/fonts/LICENSES/MIT.txt")
        payload, packages = self.collect()
        explicit_package = packages["explicit", "1.0.0"]
        self.assertIsNone(explicit_package["license_expression"])
        self.assertEqual(explicit_package["license_notice_status"], "included")
        self.assertEqual(
            explicit_package["declared_license_file"], {"path": "legal/terms", "status": "included"}
        )
        for record in explicit_package["notices"]:
            self.assertEqual(
                payload[record["path"]],
                (Path(explicit["manifest_path"]).parent / record["source_path"]).read_bytes(),
            )
            self.assertEqual(record["sha256"], hashlib.sha256(payload[record["path"]]).hexdigest())
        self.assertEqual(packages["nested", "1.0.0"]["license_notice_status"], "nested-only")
        self.assertEqual(len(packages["nested", "1.0.0"]["notices"]), 2)
        output = self.root / "dist/licenses/cargo"
        write_notices(output, payload)
        self.assertEqual((output / "bom.json").read_bytes(), payload["bom.json"])
        with self.assertRaisesRegex(ValueError, "already exists"):
            write_notices(output, {})

    def test_missing_license_with_notice_and_outside_package_alias(self):
        private = self.root / "private.txt"
        self.write(private, b"Private content")
        outside = self.package("outside", license_file=str(private))
        missing = self.package("missing", license_file="emptied.txt")
        for package in (outside, missing):
            self.include(package)
        self.notice(missing, "COPYRIGHT")
        (Path(outside["manifest_path"]).parent / "LICENSE").symlink_to(private)

        _, packages = self.collect()
        self.assertEqual(packages["outside", "1.0.0"]["declared_license_file"], {"status": "outside-package"})
        self.assertEqual(packages["outside", "1.0.0"]["notices"], [])
        self.assertEqual(
            packages["missing", "1.0.0"]["declared_license_file"],
            {"status": "missing", "path": "emptied.txt"},
        )
        self.assertEqual(packages["missing", "1.0.0"]["license_notice_status"], "missing")
        self.assertEqual(len(packages["missing", "1.0.0"]["notices"]), 1)

    def test_pinned_gpui_assets_license(self):
        assets = self.package("gpui-kit-assets", local="vendor/gpui-kit-assets", version="0.10.0")
        self.include(assets)
        self.notice(assets, "LICENSE-LUCIDE")
        retained = "licenses/GPUI-Kit-Assets-Apache-2.0.txt"
        self.write(self.workspace / retained, LICENSE)
        upstream = "https://example.org/source/pinned-revision/LICENSE-APACHE"
        pin = {"File": retained, "Sha256": hashlib.sha256(LICENSE).hexdigest(), "Source": upstream}
        manifest = {"Packages": [{"Crate": assets["name"], "Version": assets["version"], "License": pin}]}
        self.write(self.workspace / "vendor/gpui-kit-maintenance.json", json.dumps(manifest).encode())
        _, packages = self.collect()
        notices = packages["gpui-kit-assets", "0.10.0"]["notices"]
        self.assertEqual(len(notices), 2)
        self.assertEqual(notices[0]["source_path"], retained)
        self.assertEqual(notices[0]["upstream_source"], upstream)
        self.write(self.workspace / retained, b"different")
        with self.assertRaisesRegex(ValueError, "changed retained license"):
            self.collect()

    def reviewed_fixture(self, packages, *, filename="LICENSE", spdx="MIT", missing_reason=None):
        repository = "https://example.org/upstream"
        revision = "b" * 40
        url = f"{repository}/{revision}/{filename}"
        crates = []
        for package in packages:
            self.include(package)
            crate = {
                "name": package["name"],
                "version": package["version"],
                "crate_sha256": CHECKSUM,
                "license_expression": "MIT",
                "revision": revision,
                "path_in_vcs": package["name"],
            }
            if missing_reason is None:
                self.notice(
                    package,
                    ".cargo_vcs_info.json",
                    json.dumps(
                        {
                            "git": {"sha1": revision},
                            "path_in_vcs": package["name"],
                        }
                    ).encode(),
                )
            else:
                crate.update(verified_tag="1.0.0", missing_reason=missing_reason)
            crates.append(crate)
        pin = {
            "path": filename,
            "sha256": hashlib.sha256(LICENSE).hexdigest(),
            "sources": {revision: url},
            "spdx": spdx,
        }
        index = {"upstream": {"repository": repository, "crates": crates, "files": [pin]}}
        self.write(self.workspace / NOTICE_REVIEWS / "index.json", json.dumps(index).encode())
        self.write(self.workspace / NOTICE_REVIEWS / "upstream" / filename, LICENSE)
        return url, revision

    def test_reviewed_license_shared_without_replacing_package_notices(self):
        first, second = self.package("first"), self.package("second")
        self.notice(first, "docs/COPYING")
        url, revision = self.reviewed_fixture([first, second])
        payload, packages = self.collect()
        first_record = packages["first", "1.0.0"]
        second_record = packages["second", "1.0.0"]
        self.assertEqual(first_record["license_notice_status"], "included")
        self.assertEqual(second_record["license_notice_status"], "included")
        self.assertEqual(len(first_record["notices"]), 2)
        [shared] = second_record["notices"]
        self.assertEqual(first_record["notices"][-1], shared)
        self.assertEqual(shared["upstream_source"], url)
        self.assertEqual(shared["spdx"], "MIT")
        self.assertEqual(payload[shared["path"]], LICENSE)
        self.assertEqual(second_record["notice_review"]["revision"], revision)

        self.write(self.workspace / NOTICE_REVIEWS / "upstream/LICENSE", b"changed")
        with self.assertRaisesRegex(ValueError, "Changed retained upstream notice"):
            self.collect()
        self.write(self.workspace / NOTICE_REVIEWS / "upstream/LICENSE", LICENSE)
        self.notice(first, ".cargo_vcs_info.json", b'{"git":{"sha1":"different"}}')
        with self.assertRaisesRegex(ValueError, "Published revision differs"):
            self.collect()

    def test_reviewed_attribution_does_not_mark_missing_license_included(self):
        package = self.package("old")
        self.reviewed_fixture([package], filename="README.md", spdx=None, missing_reason="Declaration only.")
        _, packages = self.collect()
        old = packages["old", "1.0.0"]
        self.assertEqual(old["license_notice_status"], "missing")
        self.assertEqual(old["notice_review"]["missing_reason"], "Declaration only.")
        self.assertEqual(old["notice_review"]["verified_tag"], "1.0.0")
        self.assertEqual(old["notices"][0]["source_path"], "README.md")
        package["license"] = "ISC"
        with self.assertRaisesRegex(ValueError, "Published identity differs"):
            self.collect()

    def test_supplement_preserves_distinct_published_and_notice_revisions(self):
        package = self.package("split-crate")
        _, published = self.reviewed_fixture([package], filename="LICENSE-RETAINED")
        index_path = self.workspace / NOTICE_REVIEWS / "index.json"
        index = json.loads(index_path.read_bytes())
        group = index["upstream"]
        snapshot = "c" * 40
        group["crates"][0]["audit"] = {"matching_revision": snapshot, "published_files_matched": 10}
        group["files"][0]["sources"][published] = {
            "kind": "matching-upstream-snapshot",
            "revision": snapshot,
            "path": "LICENSE",
            "url": f"https://example.org/upstream/{snapshot}/LICENSE",
        }
        index_path.write_text(json.dumps(index), encoding="utf-8")
        _, packages = self.collect()
        reviewed = packages["split-crate", "1.0.0"]
        self.assertEqual(reviewed["license_notice_status"], "included")
        self.assertEqual(reviewed["notice_review"]["revision"], published)
        self.assertEqual(reviewed["notice_review"]["audit"]["matching_revision"], snapshot)
        [notice] = reviewed["notices"]
        self.assertEqual(notice["source_revision"], snapshot)
        self.assertEqual(notice["source_kind"], "matching-upstream-snapshot")
        self.assertEqual(notice["source_path"], "LICENSE")
        self.assertTrue(notice["path"].endswith("/LICENSE-RETAINED"))
