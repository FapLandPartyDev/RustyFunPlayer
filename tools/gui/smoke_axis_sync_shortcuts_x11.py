#!/usr/bin/env python3
"""Verify manual axis synchronization shortcuts through real mpv and Serial."""

import argparse
import json
import os
import tempfile
from contextlib import ExitStack
from pathlib import Path

from mpv import execute
from serial_probe import SerialProbe
from smoke_media_shortcuts_x11 import SEEK_TIME, binding
from smoke_shortcut_x11 import (
    HEADER,
    SettingsControls,
    action_divider,
    click_and_paint,
    connect,
    press_button,
    process,
)
from smoke_sync_x11 import REASONS, SEEK, wait_for_sync_to_settle
from smoke_vlc_x11 import create_media
from smoke_x11 import Controls, media_ready, wait_for_window_manager

SYNC = "Axis::Sync"
CANCEL = "Axis::Sync::Cancel"
SYNC_ALL = "Axis::SyncAll"
CANCEL_ALL = "Axis::SyncAll::Cancel"
LOW = 3200
HIGH = 6799


def chain(button, *actions):
    return dict(
        binding(button, SYNC), actions=[binding("", name, value)["actions"][0] for name, value in actions]
    )


def configure_target(ui, output):
    ui.open_settings()
    panel = SettingsControls(set(), ui.wait.keywords["timeout"])
    try:
        wait = panel.wait
        wait(lambda: panel.screenshot().getpixel((200, 16)) == HEADER, "Settings paints")
        wait(panel.active, "Settings is focused")
        panel.select_shortcut_tab()
        panel.select_binding(0, output, "sync-binding")
        click_and_paint(panel, output, (58, 457), (25, 300, 550, 410), "sync-actions")
        panel.click(474, action_divider(panel) - 43)

        def axis_modal_settled():
            shot = panel.screenshot()
            return shot.getpixel((10, 117)) != (248, 248, 248) and all(
                shot.getpixel(point) == (255, 255, 255) for point in ((190, 211), (396, 290))
            )

        wait(axis_modal_settled, "settled target axis modal")
        panel.screenshot().save(output / "sync-axis-dialog.png")
        click_and_paint(panel, output, (375, 260), (202, 251, 277, 268), "sync-axis-cleared")
        panel.click(282, 260)
        wait(lambda: panel.screenshot().getpixel((201, 335)) == (208, 208, 208), "axis options painted")
        panel.screenshot().save(output / "sync-axis-options.png")
        click_and_paint(panel, output, (229, 314), (202, 251, 277, 268), "sync-axis-selected")
        panel.press("Escape")
        wait(lambda: panel.screenshot().getpixel((10, 117)) == (248, 248, 248), "axis dialog closes")
        panel.screenshot().save(output / "sync-assigned.png")
        panel.dismiss()
        wait(lambda: panel.find_window() is None, "Settings closes")
    finally:
        if panel.find_window() is not None:
            panel.screenshot().save(output / "settings-last.png")
        panel.display.close()


def first_change(ui, serial, button, before, target, smooth):
    start = serial.count()
    press_button(serial, button)
    ui.wait(lambda: serial.has_codes(start, {"L0": target, "L1": target}), f"{button} completed both axes")
    actual = [
        next(code for code in serial.stroke_codes(start, axis) if code != before) for axis in ("L0", "L1")
    ]
    for changed, coalesced in zip(actual, smooth, strict=True):
        if coalesced:
            assert min(before, target) < changed < max(before, target), (button, actual)
        else:
            assert changed == target, (button, actual)
    return actual


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-axis-sync-") as directory, ExitStack() as stack:
        root = Path(directory)
        config = root / "config"
        runtime = root / "runtime"
        runtime.mkdir(mode=0o700)
        media = create_media(root, "axis synchronization fixture.wav")
        media.with_suffix(".surge.funscript").write_bytes(media.with_suffix(".funscript").read_bytes())
        serial = SerialProbe(config, args.output)
        stack.callback(serial.close)
        endpoint = root / "mpv.sock"
        settings_path = config / "rustyfunplayer" / "settings.json"
        settings = json.loads(settings_path.read_text())
        bindings = [
            chain("ONE", (SYNC, "L0"), (SEEK_TIME, 20.0)),
            chain("CANCEL_ONE", (SYNC_ALL, None), (CANCEL, "L1"), (SEEK_TIME, 5.0)),
            chain("ALL", (SYNC_ALL, None), (SEEK_TIME, 20.0)),
            chain("CANCEL_ALL", (SYNC_ALL, None), (CANCEL_ALL, None), (SEEK_TIME, 5.0)),
        ]
        settings.update(
            source_visible=True,
            mpv_endpoint=str(endpoint),
            mpv_auto_start=False,
            auto_skip={"enabled": False},
            motion={axis: {"auto_home_enabled": False} for axis in ("L0", "L1")},
            sync={"duration": 5.0, "ignored_reasons": [*REASONS, SEEK]},
            shortcuts={"buttons": bindings},
        )
        settings["serial"].update(visible=True, dirty_only=False)
        settings_path.write_text(json.dumps(settings))
        environment = dict(
            os.environ,
            XDG_CONFIG_HOME=str(config),
            XDG_STATE_HOME=str(root / "state"),
            XDG_RUNTIME_DIR=str(runtime),
        )
        stack.enter_context(process(["openbox", "--sm-disable"], environment, args.output / "openbox.log"))
        wait_for_window_manager(args.timeout)
        stack.enter_context(
            process(
                [
                    "mpv",
                    "--no-config",
                    "--ao=null",
                    "--vo=null",
                    "--pause",
                    f"--input-ipc-server={endpoint}",
                    str(media),
                ],
                environment,
                args.output / "mpv.log",
            )
        )
        observations = {}
        try:
            for attempt in ("write", "restart"):
                with process([args.binary], environment, args.output / f"app-{attempt}.log") as app:
                    ui = Controls(set(), args.timeout)
                    try:
                        ui.wait(lambda: media_ready(endpoint), "real paused mpv media")
                        execute(endpoint, ["set_property", "time-pos", "5.0000"])
                        start = serial.count()
                        connect(ui, endpoint, serial, args.output / "serial-connect-failure.png")
                        ui.wait(
                            lambda start=start: serial.has_codes(start, {"L0": LOW, "L1": LOW}),
                            "both lower plateaus",
                        )
                        ui.wait(ui.locate_strips, "native timeline strips")
                        wait_for_sync_to_settle(ui)
                        if attempt == "write":
                            configure_target(ui, args.output)
                        observations[attempt] = {
                            "sync_one": first_change(ui, serial, "ONE", LOW, HIGH, (False, True)),
                            "cancel_one": first_change(ui, serial, "CANCEL_ONE", HIGH, LOW, (True, False)),
                            "sync_all": first_change(ui, serial, "ALL", LOW, HIGH, (True, True)),
                            "cancel_all": first_change(ui, serial, "CANCEL_ALL", HIGH, LOW, (False, False)),
                        }
                        ui.close()
                        ui.wait(lambda: app.poll() is not None, "normal application shutdown")
                        assert app.returncode == 0
                        saved = json.loads(settings_path.read_text())["shortcuts"]["buttons"]
                        assert saved[0]["actions"][0]["value"] == "L1"
                        (args.output / "saved-shortcuts.json").write_text(json.dumps(saved, indent=2) + "\n")
                    finally:
                        if not ui.closed:
                            ui.screenshot().save(args.output / f"last-{attempt}.png")
                        ui.display.close()
        finally:
            serial.save()
        (args.output / "motion.json").write_text(json.dumps(observations, indent=2) + "\n")
    print("PASS native single/all-axis Sync and Cancel shortcuts through mpv and bounded Serial")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=50)
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)
    exercise(options)
