#!/usr/bin/env python3
"""Round-trip the native desktop clipboard and preserve disabled shortcut actions."""

import argparse
import json
import math
import os
import tempfile
from pathlib import Path

from smoke_shortcut_x11 import HEADER, SettingsControls, action_divider, click_and_paint, process
from smoke_x11 import Controls, wait_for_window_manager


def copy_and_paste(ui, output):
    ui.open_settings()
    panel = SettingsControls(set(), ui.wait.keywords["timeout"])
    try:
        panel.wait(lambda: panel.screenshot().getpixel((200, 16)) == HEADER, "Settings paints")
        panel.wait(panel.active, "Settings has keyboard focus")
        panel.select_shortcut_tab()
        panel.select_binding(0, output, "clipboard-shortcut-selected")
        panel.click(498, 458)
        click_and_paint(panel, output, (522, 458), (28, 226, 540, 256), "clipboard-shortcut-pasted")
        click_and_paint(panel, output, (58, 457), (25, 299, 550, 381), "clipboard-actions-opened")
        panel.wait_for_stable_region((25, 280, 550, 475), "Actions finish expanding")
        divider = action_divider(panel)
        # A copied shortcut cannot be pasted as a list of actions.
        panel.click(547, divider + 15)
        panel.click(519, divider + 15)
        click_and_paint(panel, output, (547, divider + 15), (395, 226, 478, 256), "clipboard-actions-pasted")
        panel.dismiss()
        panel.wait(lambda: panel.find_window() is None, "Settings closes")
    finally:
        if panel.find_window() is not None:
            panel.screenshot().save(output / "clipboard-last.png")
        panel.display.close()


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-shortcut-clipboard-") as directory:
        root = Path(directory)
        config = root / "config/rustyfunplayer"
        config.mkdir(parents=True)
        settings_file = config / "settings.json"
        original = {
            "button": "CLIPBOARD",
            "name": "Portable shortcut",
            "enabled": False,
            "handle_repeating": False,
            "actions": [
                {"name": "Media::Position::Percent::Set", "value": 0.75, "enabled": True},
                {"name": "Portable::DelayedRegistration", "value": -0.0, "enabled": False},
            ],
        }
        settings_file.write_text(
            json.dumps(
                {
                    "error_display": "none",
                    "shortcuts": {"buttons": [original]},
                }
            )
        )
        environment = dict(
            os.environ, XDG_CONFIG_HOME=str(root / "config"), XDG_STATE_HOME=str(root / "state")
        )
        with process(["openbox", "--sm-disable"], environment, args.output / "openbox.log"):
            wait_for_window_manager(args.timeout)
            for stage in ("copy", "restore"):
                with process([str(args.binary)], environment, args.output / f"{stage}.log") as app:
                    ui = Controls(set(), args.timeout)
                    try:
                        ui.wait(ui.painted, "native desktop renders")
                        if stage == "copy":
                            copy_and_paste(ui, args.output)
                        ui.close()
                        ui.wait(lambda: app.poll() is not None, "application exits normally")
                        assert app.returncode == 0
                    finally:
                        ui.display.close()
                saved = json.loads(settings_file.read_text())["shortcuts"]["buttons"]
                assert len(saved) == 2, saved
                for entry in saved:
                    assert all(entry[key] == value for key, value in original.items() if key != "actions"), (
                        entry
                    )
                assert saved[0]["actions"] == original["actions"]
                assert saved[1]["actions"] == original["actions"] * 2, saved[1]
                assert all(math.copysign(1, row["value"]) == -1 for row in saved[1]["actions"][1::2])
        (args.output / "saved-shortcuts.json").write_text(json.dumps(saved, indent=2) + "\n")
    print("PASS native shortcut clipboard round-trip preserved order, disabled state and signed zero")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=45)
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)
    exercise(options)
