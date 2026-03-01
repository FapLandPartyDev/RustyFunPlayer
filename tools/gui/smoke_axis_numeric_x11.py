#!/usr/bin/env python3
"""Exercise the typed numeric Settings editors and native motion over a PTY."""

import argparse
import json
import os
import tempfile
from contextlib import ExitStack
from pathlib import Path

from mpv import execute
from serial_probe import SerialProbe
from smoke_axis_bypass_set_x11 import chain
from smoke_axis_script_shortcuts_x11 import HIGH, LOW, expect
from smoke_media_shortcuts_x11 import SEEK_TIME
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

SCALED_HIGH = 5899
SCRIPT_OFFSET = "Axis::ScriptOffset::Set"
LOCAL_SETTINGS = (
    ("SmartLimitTargetValue", "L2", 0.375, 0.25),
    ("SpeedLimitUnitsPerSecond", "L2", 2.0, 0.34),
    ("SpeedLimitSecondsPerUnit", "R0", 0.5, 0.3),
    ("AutoHomeDelay", "L2", 8.25, -1.5),
    ("AutoHomeDuration", "L2", 1.125, 0.5),
    ("AutoHomeTargetValue", "L2", 0.75, 0.5),
    ("MotionProviderBlend", "L2", 0.5, 0.25),
    ("MotionProviderMinimumGapDuration", "L2", 8.5, -1.125),
)


def action(parameter, axis, value, *, relative=False):
    operation = "Offset" if relative else "Set"
    return (f"Axis::{parameter}::{operation}", {"axis": axis, "value": value})


def configure_offset(ui, output):
    ui.open_settings()
    panel = SettingsControls(set(), ui.wait.keywords["timeout"])
    try:
        panel.wait(lambda: panel.screenshot().getpixel((200, 16)) == HEADER, "Settings paints")
        panel.wait(panel.active, "Settings becomes active")
        panel.select_shortcut_tab()
        panel.select_binding(0, output, "number-binding")
        click_and_paint(panel, output, (58, 457), (25, 300, 550, 410), "number-actions")
        divider = action_divider(panel)
        available = (25, divider + 34, 550, divider + 67)
        assigned = (25, divider - 58, 550, divider - 1)
        before = panel.screenshot()
        panel.click(197, divider + 18)
        panel.replace_text(SCRIPT_OFFSET)
        panel.wait(lambda: panel.changed_region(before, available), "filter finds the registered action")
        click_and_paint(panel, output, (546, divider + 45), assigned, "number-action-added")
        click_and_paint(panel, output, (498, divider - 19), assigned, "number-action-moved")
        panel.click(474, divider - 43)
        panel.wait(
            lambda: panel.detail_dialog_open() and panel.screenshot().getpixel((200, 221)) == (255, 255, 255),
            "numeric dialog paints",
        )
        panel.screenshot().save(output / "number-dialog.png")
        panel.click(298, 263)
        panel.replace_text("15.00s", (250, 263))
        panel.press("Return")
        panel.move(407, 301)
        panel.screenshot().save(output / "number-entered.png")
        click_and_paint(panel, output, (371, 230), (285, 292, 385, 335), "number-axis-menu")
        click_and_paint(panel, output, (298, 262), (276, 221, 381, 241), "number-axis-assigned")
        panel.screenshot().save(output / "number-ready.png")
        panel.press("Escape")
        panel.wait(lambda: not panel.detail_dialog_open(), "Dialog closes")
        panel.dismiss()
        panel.wait(lambda: panel.find_window() is None, "Settings closes")
    finally:
        if panel.find_window() is not None:
            panel.screenshot().save(output / "settings-last.png")
        panel.display.close()


def drive(ui, serial):
    phases = (
        ("DELAY", LOW, HIGH, "15 seconds offsets only L0 at the real seek"),
        ("RESTORE_DELAY", HIGH, HIGH, "relative -15 restores L0 at the same clock"),
        ("SCALE", SCALED_HIGH, HIGH, "50% scales L0 about its center"),
        ("RESTORE_SCALE", HIGH, HIGH, "relative +50% restores L0 at the same clock"),
        ("ALL_NUMBERS", LOW, LOW, "other axis parameters leave both direct scripts intact"),
    )
    for button, stroke, surge, description in phases:
        start = serial.count()
        press_button(serial, button)
        expect(ui, serial, start, stroke, surge, description)


def check_settings(saved, output):
    assert saved["shortcuts"]["buttons"][0]["actions"][0] == {
        "name": SCRIPT_OFFSET,
        "enabled": True,
        "value": {"axis": "L0", "value": 15.0},
    }
    motion = saved["motion"]
    assert motion["L0"]["offset"] == 0
    assert motion["L0"]["scale"] == 1
    assert motion["L2"]["smart_limit"]["target"] == 0.625
    assert motion["L2"]["speed_limit"] == 2.34
    assert motion["R0"]["speed_limit"] == 1.25
    assert motion["R2"]["speed_limit"] == "Infinity"
    assert motion["L2"]["home_delay"] == 6.75
    assert motion["L2"]["home_duration"] == 1.625
    assert motion["L2"]["home_target"] == 1
    assert motion["L2"]["provider"]["blend"] == 0.75
    assert motion["L2"]["provider"]["minimum_gap"] == 7.375
    output.write_text(json.dumps(motion, indent=2))


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-axis-number-") as directory, ExitStack() as stack:
        root = Path(directory)
        config = root / "config"
        runtime = root / "runtime"
        runtime.mkdir(mode=0o700)
        media = create_media(root, "axis numeric playback.wav")
        script = media.with_suffix(".funscript")
        media.with_suffix(".surge.funscript").write_bytes(script.read_bytes())
        serial = SerialProbe(config, args.output)
        stack.callback(serial.close)
        endpoint = root / "mpv.sock"
        settings_path = config / "rustyfunplayer/settings.json"
        settings = json.loads(settings_path.read_text())
        parameters = [
            item
            for parameter, axis, value, offset in LOCAL_SETTINGS
            for item in (action(parameter, axis, value), action(parameter, axis, offset, relative=True))
        ]
        settings.update(
            source_visible=True,
            mpv_endpoint=str(endpoint),
            mpv_auto_start=False,
            auto_skip={"enabled": False},
            motion={axis: {"auto_home_enabled": False} for axis in ("L0", "L1", "L2", "R0", "R1", "R2")},
            sync={"duration": 0.5, "ignored_reasons": [*REASONS, SEEK]},
            shortcuts={
                "buttons": [
                    chain("DELAY", (SEEK_TIME, 20.0)),
                    chain("RESTORE_DELAY", action("ScriptOffset", "L0", -15.0, relative=True)),
                    chain("SCALE", action("ScriptScale", "L0", 0.5)),
                    chain("RESTORE_SCALE", action("ScriptScale", "L0", 0.5, relative=True)),
                    chain(
                        "ALL_NUMBERS",
                        *parameters,
                        action("SpeedLimitSecondsPerUnit", "R2", 0.0),
                        action("ScriptOffset", None, -100),
                        action("ScriptOffset", "V9", 100),
                        (SEEK_TIME, 5.0),
                    ),
                ]
            },
        )
        settings["serial"].update(visible=True, dirty_only=False)
        settings_path.write_text(json.dumps(settings))
        env = dict(
            os.environ,
            XDG_CONFIG_HOME=str(config),
            XDG_STATE_HOME=str(root / "state"),
            XDG_RUNTIME_DIR=str(runtime),
        )
        stack.enter_context(process(["openbox", "--sm-disable"], env, args.output / "openbox.log"))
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
                env,
                args.output / "mpv.log",
            )
        )
        for stage in ("configure", "restart"):
            with process([args.binary], env, args.output / f"{stage}.log") as app:
                ui = Controls(set(), args.timeout)
                try:
                    ui.wait(lambda: media_ready(endpoint), "paused real mpv")
                    execute(endpoint, ["set_property", "time-pos", "5.0000"])
                    start = serial.count()
                    connect(ui, endpoint, serial, args.output / "serial-connect-failure.png")
                    expect(ui, serial, start, LOW, LOW, "both scripts begin at their lower plateaus")
                    wait_for_sync_to_settle(ui)
                    if stage == "configure":
                        configure_offset(ui, args.output)
                        drive(ui, serial)
                    ui.close()
                    ui.wait(lambda: app.poll() is not None, "normal shutdown")
                    assert app.returncode == 0
                    check_settings(
                        json.loads(settings_path.read_text()), args.output / f"{stage}-motion.json"
                    )
                finally:
                    if not ui.closed:
                        ui.screenshot().save(args.output / f"{stage}-last.png")
                    ui.display.close()
                    serial.save()
    print("PASS native numeric shortcuts, mpv/Serial, exact settings and Infinity across restart")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=45)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    exercise(args)
