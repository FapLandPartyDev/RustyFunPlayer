"""Check that the AppImage layout exposes the reviewed payload unchanged."""

import tempfile
import unittest
from pathlib import Path
from unittest import mock

from appimage import APP_ID, PAYLOAD, build_appdir, build_appimage, update_information
from artifacts import bundle_manifest
from package import write_archive

ELF_X86_64 = b"\x7fELF\x02\x01\x01" + bytes(9) + (2).to_bytes(2, "little") + (62).to_bytes(2, "little")


class AppImageTests(unittest.TestCase):
    @staticmethod
    def create_archive(root, *, omit=()):
        payload = root / "dist"
        (payload / "dotnet").mkdir(parents=True)
        contents = {
            "rustyfunplayer": ELF_X86_64,
            "Rfp.PluginHost.dll": b"helper",
            "dotnet/dotnet": b"runtime",
            f"{APP_ID}.desktop": b"[Desktop Entry]\n",
            f"{APP_ID}.metainfo.xml": b"<component/>\n",
            f"{APP_ID}.svg": b"<svg/>\n",
            f"{APP_ID}-symbolic.svg": b"<svg/>\n",
        }
        for name, data in contents.items():
            if name not in omit:
                (payload / name).write_bytes(data)
        (payload / "rustyfunplayer").chmod(0o755)
        (payload / "dotnet/dotnet").chmod(0o755)
        write_archive(root, root / "application.tar.gz")
        return root / "application.tar.gz"

    def test_appdir_links_entry_points_to_the_unchanged_payload(self):
        with tempfile.TemporaryDirectory(prefix="rfp-appdir-") as temporary:
            root = Path(temporary)
            archive = self.create_archive(root)
            appdir = root / "AppDir"
            files = build_appdir(archive, "x86_64-unknown-linux-gnu", appdir)

            self.assertEqual({"dist/" + name: entry for name, entry in files.items()}, bundle_manifest(root))
            payload = appdir / PAYLOAD
            self.assertEqual((appdir / "AppRun").resolve(), (payload / "rustyfunplayer").resolve())
            self.assertEqual((payload / "dotnet/dotnet").stat().st_mode & 0o777, 0o755)
            self.assertTrue((appdir / f"{APP_ID}.desktop").is_file())
            self.assertEqual((appdir / ".DirIcon").read_bytes(), b"<svg/>\n")
            for link in (
                f"usr/share/icons/hicolor/scalable/apps/{APP_ID}.svg",
                f"usr/share/icons/hicolor/scalable/apps/{APP_ID}-symbolic.svg",
                f"usr/share/metainfo/{APP_ID}.appdata.xml",
            ):
                self.assertTrue((appdir / link).resolve().is_relative_to(payload.resolve()), link)

    def test_appdir_requires_desktop_integration_and_matching_architecture(self):
        with tempfile.TemporaryDirectory(prefix="rfp-appdir-") as temporary:
            root = Path(temporary)
            archive = self.create_archive(root, omit=(f"{APP_ID}.desktop",))
            with self.assertRaisesRegex(ValueError, "lacks"):
                build_appdir(archive, "x86_64-unknown-linux-gnu", root / "missing")
        with tempfile.TemporaryDirectory(prefix="rfp-appdir-") as temporary:
            root = Path(temporary)
            archive = self.create_archive(root)
            with self.assertRaisesRegex(ValueError, "native ELF"):
                build_appdir(archive, "aarch64-unknown-linux-gnu", root / "foreign")

    def test_update_information_names_the_release_zsync_file(self):
        expected = "gh-releases-zsync|owner|name|latest|RustyFunPlayer-aarch64.AppImage.zsync"
        for repository in (
            "owner/name",
            " https://github.com/owner/name.git ",
            "github.com/owner/name/releases",
            "https://GitHub.com/owner/name/",
        ):
            self.assertEqual(update_information(repository, "aarch64"), expected, repository)
        for repository in ("owner", "owner/name/tree/main", "https://gitlab.com/owner/name", "owner/.."):
            with self.assertRaises(ValueError, msg=repository):
                update_information(repository, "x86_64")

    def test_update_information_requires_zsyncmake(self):
        with tempfile.TemporaryDirectory(prefix="rfp-appimage-") as temporary:
            root = Path(temporary)
            with (
                mock.patch("appimage.shutil.which", return_value=None),
                self.assertRaisesRegex(ValueError, "zsyncmake"),
            ):
                build_appimage(
                    root / "missing.tar.gz",
                    "x86_64-unknown-linux-gnu",
                    root / "RustyFunPlayer-x86_64.AppImage",
                    root / "cache",
                    "owner/name",
                )


if __name__ == "__main__":
    unittest.main()
