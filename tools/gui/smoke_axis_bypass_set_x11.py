#!/usr/bin/env python3
"""Exercise typed Bypass Set actions in native Settings and real serial playback."""

import argparse
import json
import os
import tempfile
from contextlib import ExitStack
from pathlib import Path

from mpv import execute
from serial_probe import SerialProbe
from smoke_axis_script_shortcuts_x11 import bypass_switches, expect
from smoke_media_shortcuts_x11 import SEEK_TIME, chain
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

LOW, HIGH = 3200, 6799


def action(target, axis, enabled):
    return (f"Axis::Bypass::{target}::Set", {"axis": axis, "enabled": enabled})


def configure_first(ui, output):
    ui.open_settings()
    panel = SettingsControls(set(), ui.wait.keywords["timeout"])
    try:
        panel.wait(lambda: panel.screenshot().getpixel((200, 16)) == HEADER, "Settings paints")
        panel.wait(panel.active, "Settings becomes active")
        panel.select_shortcut_tab()
        panel.select_binding(0, output, "set-binding")
        click_and_paint(panel, output, (58, 457), (25, 300, 550, 410), "set-actions")
        clear = panel.screenshot()
        panel.click(474, action_divider(panel) - 43)
        panel.wait(
            lambda: (
                panel.changed_region(clear, (185, 208, 403, 287))
                and panel.screenshot().getpixel((200, 240)) == (255, 255, 255)
            ),
            "Set dialog is painted",
        )
        panel.screenshot().save(output / "set-dialog.png")
        click_and_paint(panel, output, (371, 236), (285, 292, 385, 335), "set-axis-options")
        click_and_paint(panel, output, (298, 262), (276, 224, 380, 242), "set-axis-entered")
        click_and_paint(panel, output, (300, 264), (293, 257, 307, 270), "set-dialog-entered")
        panel.press("Escape")
        panel.wait(lambda: not panel.detail_dialog_open(), "Set dialog closes")
        panel.dismiss()
        panel.wait(lambda: panel.find_window() is None, "Settings closes")
    finally:
        if panel.find_window() is not None:
            panel.screenshot().save(output / "settings-last.png")
        panel.display.close()


def drive(ui, serial, output):
    sequence = (
        ("SCRIPT_ON", LOW, HIGH),
        ("SCRIPT_OFF", HIGH, HIGH),
        ("ALL_ON", HIGH, LOW),
        ("ALL_OFF", LOW, LOW),
        ("INVALID", HIGH, HIGH),
    )
    for button, stroke, surge in sequence:
        start = serial.count()
        press_button(serial, button)
        expect(ui, serial, start, stroke, surge, f"{button} keeps the other axis independent")
    press_button(serial, "INDIVIDUAL")
    ui.click(79, ui.axis_y)
    ui.wait(lambda: ui.selected_axis(1), "L1 selected")
    ui.click(100, ui.axis_y + 36)
    ui.wait(lambda: bypass_switches(ui) == [False, True, True], "only L1 provider and transition bypass")
    ui.screenshot().save(output)
    ui.press("Escape")


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-typed-bypass-set-") as directory, ExitStack() as stack:
        root = Path(directory)
        config = root / "config"
        runtime = root / "runtime"
        runtime.mkdir(mode=0o700)
        media = create_media(root, "typed bypass.wav")
        media.with_suffix(".surge.funscript").write_bytes(media.with_suffix(".funscript").read_bytes())
        serial = SerialProbe(config, args.output)
        stack.callback(serial.close)
        endpoint = root / "mpv.sock"
        settings_path = config / "rustyfunplayer/settings.json"
        settings = json.loads(settings_path.read_text())
        initial = [
            chain("SCRIPT_ON", ("Axis::Bypass::Script::Set", None), (SEEK_TIME, 20.0)),
            chain("SCRIPT_OFF", action("Script", "L0", False), (SEEK_TIME, 20.0)),
            chain("ALL_ON", action("All", "L0", True), (SEEK_TIME, 5.0)),
            chain("ALL_OFF", action("All", "L0", False), (SEEK_TIME, 5.0)),
            chain("INVALID", action("All", "V9", True), action("All", None, True), (SEEK_TIME, 20.0)),
            chain(
                "INDIVIDUAL",
                action("MotionProvider", "L1", True),
                action("Transition", "L1", True),
                action("MotionProvider", "L1", True),
            ),
            chain(
                "CLEAR_INDIVIDUAL", action("MotionProvider", "L1", False), action("Transition", "L1", False)
            ),
        ]
        settings.update(
            source_visible=True,
            mpv_endpoint=str(endpoint),
            mpv_auto_start=False,
            auto_skip={"enabled": False},
            motion={axis: {"auto_home_enabled": False} for axis in ("L0", "L1")},
            sync={"duration": 0.5, "ignored_reasons": [*REASONS, SEEK]},
            shortcuts={"buttons": initial},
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
                    ui.wait(lambda: media_ready(endpoint), "paused mpv")
                    execute(endpoint, ["set_property", "time-pos", "5.0000"])
                    start = serial.count()
                    connect(ui, endpoint, serial, args.output / "serial-connect-failure.png")
                    expect(ui, serial, start, LOW, LOW, "initial script values")
                    wait_for_sync_to_settle(ui)
                    if stage == "configure":
                        configure_first(ui, args.output)
                    drive(ui, serial, args.output / f"{stage}-bypass.png")
                    press_button(serial, "CLEAR_INDIVIDUAL")
                    ui.click(100, ui.axis_y + 36)
                    ui.wait(
                        lambda ui=ui: bypass_switches(ui) == [False, False, False],
                        "explicit individual clears",
                    )
                    ui.close()
                    ui.wait(lambda: app.poll() is not None, "normal shutdown")
                    assert app.returncode == 0
                    saved = json.loads(settings_path.read_text())
                    assert saved["shortcuts"]["buttons"][0]["actions"][0] == {
                        "name": "Axis::Bypass::Script::Set",
                        "value": {"axis": "L0", "enabled": True},
                        "enabled": True,
                    }
                    assert not any(
                        saved["motion"][axis][field]
                        for axis in ("L0", "L1")
                        for field in ("bypass_script", "bypass_motion_provider", "bypass_transition")
                    )
                finally:
                    if not ui.closed:
                        ui.screenshot().save(args.output / f"{stage}-last.png")
                    ui.display.close()
                    serial.save()
    print("PASS native Bypass Set actions, two-field configuration, mpv/serial and restart")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=45)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    exercise(args)
