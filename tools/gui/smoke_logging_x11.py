#!/usr/bin/env python3
"""Verify General logging controls, Debug Log actions, XDG state and rotation."""

import argparse
import json
import os
import re
import tempfile
from contextlib import ExitStack, contextmanager
from pathlib import Path

from smoke_error_display_x11 import drop
from smoke_shortcut_x11 import HEADER, SettingsControls, process
from smoke_x11 import Controls, wait_for_window_manager
from Xlib import XK


def open_general(ui):
    ui.open_settings()
    panel = SettingsControls(set(), ui.wait.keywords["timeout"])
    panel.wait(lambda: panel.screenshot().getpixel((200, 16)) == HEADER, "Settings paints")
    panel.wait(panel.active, "Settings owns keyboard focus")
    panel.click(52, 52)

    def general_visible():
        image = panel.screenshot().crop((113, 89, 132, 108))
        return sum(count for count, color in image.getcolors() if color == (96, 125, 139)) >= 30

    panel.wait(general_visible, "General renders")
    return panel


def select_level(panel, level, output):
    choices = ("trace", "debug", "info", "warn", "error", "fatal", "off")
    panel.click(160, 204)

    def menu_box():
        image = panel.screenshot()
        white = [y for y in range(75, 273) if image.getpixel((187, y)) == (255, 255, 255)]
        if len(white) >= 150:
            return min(white), max(white)

    top, bottom = panel.wait(menu_box, "all logging levels render")
    panel.screenshot().save(output / f"level-{level}-menu.png")
    center = round(top + 3 + (choices.index(level) + 0.5) * (bottom - top - 6) / len(choices))
    panel.click(116, center)
    panel.wait(lambda: not menu_box(), "level menu closes")
    panel.screenshot().save(output / f"level-{level}-selected.png")


def close_settings(panel):
    panel.dismiss()
    panel.wait(lambda: panel.find_window() is None, "Settings closes")
    panel.display.close()


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-logging-") as directory, ExitStack() as stack:
        root = Path(directory)
        settings = root / "config/rustyfunplayer/settings.json"
        active = root / "state/rustyfunplayer/application.log"
        active.parent.mkdir(parents=True)
        active.write_text("archived startup fixture\n")
        settings.parent.mkdir(parents=True)
        private_value = "PRIVATE-MFP-TEST-VALUE"
        settings.write_text(json.dumps({"unrecognized": private_value, "error_display": "none"}))
        malformed = root / "malformed-at-error-level.funscript"
        malformed.write_text("{invalid")
        environment = dict(
            os.environ, XDG_CONFIG_HOME=str(root / "config"), XDG_STATE_HOME=str(root / "state")
        )
        stack.enter_context(process(["openbox", "--sm-disable"], environment, args.output / "openbox.log"))
        wait_for_window_manager(args.timeout)

        @contextmanager
        def session(name):
            with process([str(args.binary)], environment, args.output / f"{name}.stderr.log") as app:
                ui = Controls(set(), args.timeout)
                try:
                    ui.wait(ui.painted, "main paints")
                    yield ui
                    ui.close()
                    ui.wait(lambda: app.poll() is not None, "app shuts down normally")
                    assert app.returncode == 0
                finally:
                    ui.display.close()

        with session("enable") as ui:
            panel = open_general(ui)
            panel.screenshot().save(args.output / "general-default.png")
            for x, y in ((141, 224), (162, 242)):
                before = panel.screenshot()
                panel.click(x, y)
                panel.move(320, 155)
                bounds = (x - 5, y - 5, x + 6, y + 6)
                panel.wait(
                    lambda before=before, bounds=bounds: panel.changed_region(before, bounds),
                    "diagnostic setting paints as enabled",
                )
            panel.screenshot().save(args.output / "general-enabled.png")
            close_settings(panel)

        exact = {"level": "info", "ui": True, "json": True}
        assert json.loads(settings.read_text())["logging"] == exact
        first_log = active.read_text()
        assert "Settings closed" in first_log and "Wrote desktop settings" in first_log
        assert "Main window opened" not in first_log and "Read desktop settings" not in first_log
        assert any(
            path.read_text() == "archived startup fixture\n"
            for path in active.parent.glob("application.*.log")
        )
        (args.output / "first.txt").write_text(first_log)

        with session("off") as ui:
            ui.wait(
                lambda: active.exists() and "Read desktop settings" in active.read_text(),
                "logging settings restored",
            )
            panel = open_general(ui)
            select_level(panel, "error", args.output)
            close_settings(panel)
            drop(ui, malformed)
            ui.wait(
                lambda: "malformed-at-error-level.funscript: invalid funscript" in active.read_text(),
                "Error level logs a malformed script even with notifications disabled",
            )
            panel = open_general(ui)
            select_level(panel, "off", args.output)
            close_settings(panel)
        off_log = active.read_text()
        (args.output / "second.txt").write_text(off_log)
        (args.output / "saved.json").write_text(settings.read_text())
        assert "Main window opened" in off_log and "Settings opened" in off_log
        assert "Changing log level to Error" in off_log and "Changing log level to Off" not in off_log
        assert off_log.count("malformed-at-error-level.funscript") == 1
        assert "Settings closed" not in off_log and "Wrote desktop settings" not in off_log
        assert json.loads(settings.read_text())["logging"] == dict(exact, level="off")
        assert all(
            re.match(r"^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d\d\dZ ", line) for line in off_log.splitlines()
        )
        assert private_value not in first_log + off_log

        archives = sorted(active.parent.glob("application.*.log"))
        with session("off-restart"):
            pass
        assert sorted(active.parent.glob("application.*.log")) == archives and active.read_text() == off_log
        print("PASS native Log level, UI and JSON toggles, live Off, UTC records, rotation and restart")

        profile = json.loads(settings.read_text())
        profile["logging"]["level"] = "warn"
        entries = [
            ("info", "shortcut-filtered-info"),
            ("warn", "shortcut-visible-warn"),
            ("fatal", "shortcut-visible-fatal"),
            ("off", "shortcut-filtered-off"),
        ]
        profile["shortcuts"]["buttons"] = [
            {
                "button": str(XK.string_to_keysym("F8")),
                "input_kind": "keyboard",
                "handle_repeating": False,
                "trigger": {"kind": "button_press"},
                "actions": [
                    {"name": "Debug::Log", "value": {"level": level, "message": message}}
                    for level, message in entries
                ],
            },
        ]
        settings.write_text(json.dumps(profile))
        with session("debug-action") as ui:
            ui.wait(ui.active, "main window owns keyboard focus")
            ui.press("F8")
            ui.wait(
                lambda: active.is_file() and "shortcut-visible-fatal" in active.read_text(),
                "Debug Log shortcut emits the Fatal record",
            )
        shortcut_log = active.read_text()
        assert shortcut_log.count("shortcut-visible-warn") == 1
        assert shortcut_log.count("shortcut-visible-fatal") == 1
        assert shortcut_log.index("shortcut-visible-warn") < shortcut_log.index("shortcut-visible-fatal")
        assert "shortcut-filtered-info" not in shortcut_log and "shortcut-filtered-off" not in shortcut_log
        saved_actions = json.loads(settings.read_text())["shortcuts"]["buttons"][0]["actions"]
        assert [(row["value"]["level"], row["value"]["message"]) for row in saved_actions] == entries
        assert all(row["name"] == "Debug::Log" for row in saved_actions)
        (args.output / "debug-action.txt").write_text(shortcut_log)
        print("PASS typed Debug Log order, levels, threshold filtering, and persistence")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=60)
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)
    exercise(options)
