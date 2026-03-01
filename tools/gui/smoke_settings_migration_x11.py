#!/usr/bin/env python3
"""Open an original or pre-date profile in a native Linux desktop."""

import argparse
import hashlib
import json
import os
import tempfile
from pathlib import Path

from smoke_shortcut_x11 import process
from smoke_x11 import Controls, wait_for_window_manager

LEGACY_NAME = "MultiFunPlayer.config.json"
NATIVE_BEFORE = b'{ "schema": 1, "orientation": "horizontal", "global_offset": -0.0 }'
LEGACY_BEFORE = b"""{
  "ConfigVersion": 44,
  "AppOrientation": "Horizontal",
  "ErrorDisplayType": "Dialog",
  "LogLevel": "Warn",
  "EnableUILogging": true,
  "EnableJsonLogging": true
}
"""


def run_profile(args, root, name, raw, input_name):
    settings_dir = root / name / "rustyfunplayer"
    settings_dir.mkdir(parents=True)
    source = settings_dir / input_name
    source.write_bytes(raw)
    native = settings_dir / "settings.json"
    original = input_name == LEGACY_NAME
    before = json.loads(raw.decode("utf-8-sig"))
    orientation = before.get("AppOrientation", "Vertical").lower() if original else before["orientation"]
    width = 1200 if orientation == "horizontal" else 600
    env = dict(os.environ, XDG_CONFIG_HOME=str(settings_dir.parent), XDG_STATE_HOME=str(root / "state"))

    def launch(suffix):
        with process([str(args.binary)], env, args.output / f"{name}-{suffix}.log") as app:
            ui = Controls(set(), args.timeout)
            try:
                ui.wait(lambda: ui.window.get_geometry().width == width, "migrated window orientation")
                saved = json.loads(native.read_bytes())
                assert saved["schema"] >= 20260101, saved["schema"]
                assert saved["orientation"] == orientation
                backups = list(settings_dir.glob("settings-before-*"))
                assert len(backups) == 1 and backups[0].read_bytes() == raw
                assert all(path.stat().st_mode & 0o777 == 0o600 for path in (native, backups[0]))
                if original:
                    assert source.read_bytes() == raw
                    expected = {
                        "level": before.get("LogLevel", "Info").lower(),
                        "ui": before.get("EnableUILogging", False),
                        "json": before.get("EnableJsonLogging", False),
                    }
                    assert saved["logging"] == expected
                    assert saved["error_display"] == before.get("ErrorDisplayType", "Snackbar").lower()
                    if name == "original-internal":
                        original_media = before["MediaSource"]
                        assert saved["source_visible"] and saved["source_expanded"]
                        assert saved["selected_source"] == "internal"
                        assert saved["source_scan"] == {"delay_ms": 25, "interval_ms": 700}
                        assert saved["internal"] == {
                            "visible": True,
                            "auto_connect": True,
                            "playlist": [
                                path
                                for path in original_media["Internal"]["ScriptPlaylist"]
                                if path.startswith("/")
                            ],
                            "shuffle": False,
                            "looping": True,
                        }
                        if suffix == "first":
                            assert saved["mpv_executable"] is None
                        else:
                            executable = Path(saved["mpv_executable"])
                            assert executable.is_absolute() and executable.is_file()
                        assert saved["mpv_arguments"] == "--keep-open --pause --no-terminal"
                        assert not saved["mpv_auto_start"]
                        assert saved["mpv_auto_connect"]

                        def playlist_connected():
                            header = ui.screenshot().crop((10, 60, 218, 78))
                            return any(
                                green - red > 40 and green - blue > 30
                                for _, (red, green, blue) in header.getcolors(4096)
                            )

                        ui.wait(
                            playlist_connected, "original Internal connects using its imported preference"
                        )
                        ui.screenshot().save(args.output / f"{name}-{suffix}.png")
                else:
                    assert json.dumps(saved["global_offset"]) == "-0.0"
                ui.close()
                ui.wait(lambda: app.poll() is not None, "native desktop exits")
                assert app.returncode == 0
                return backups[0].name
            finally:
                ui.display.close()

    assert launch("first") == launch("restart"), "already migrated profile created another backup"
    return {"name": name, "original_sha256": hashlib.sha256(raw).hexdigest(), "width": width}


def original_internal(root):
    script = root / "Selected.funscript"
    script.write_text(json.dumps({"actions": [{"at": 0, "pos": 20}, {"at": 10000, "pos": 80}]}))
    profile = {
        "ConfigVersion": 44,
        "MediaSource": {
            "ContentVisible": True,
            "ScanDelay": 25,
            "ScanInterval": 700,
            "Items": ["MPV", "iNtErNaL", "HereSphere"],
            "ActiveItem": "internal",
            "MPV": {
                "Executable": "C:\\Tools\\mpv.exe",
                "Arguments": "--keep-open --pause --no-terminal",
                "AutoConnectEnabled": True,
                "AutoStartEnabled": False,
            },
            "Internal": {
                "AutoConnectEnabled": True,
                "IsShuffling": True,
                "IsLooping": True,
                "ScriptPlaylist": [str(script), "Y:\\Scripts\\Old.funscript", str(script)],
            },
        },
    }
    return b"\xef\xbb\xbf" + (json.dumps(profile, indent=2) + "\n").replace("\n", "\r\n").encode()


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-settings-migration-") as temporary:
        root = Path(temporary)
        legacy_bytes = args.legacy_input.read_bytes() if args.legacy_input else LEGACY_BEFORE
        with process(["openbox", "--sm-disable"], os.environ, args.output / "openbox.log"):
            wait_for_window_manager(args.timeout)
            receipts = [
                run_profile(args, root, "desktop-v1", NATIVE_BEFORE, "settings.json"),
                run_profile(args, root, "original", legacy_bytes, LEGACY_NAME),
                run_profile(args, root, "original-internal", original_internal(root), LEGACY_NAME),
            ]
        (args.output / "receipt.json").write_text(json.dumps(receipts, indent=2) + "\n")
    print("PASS native profile upgrade, original General settings import and exact private backups")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--legacy-input", type=Path)
    parser.add_argument("--timeout", type=float, default=45)
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)
    exercise(options)
