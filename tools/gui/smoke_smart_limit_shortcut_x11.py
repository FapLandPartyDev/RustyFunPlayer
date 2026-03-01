#!/usr/bin/env python3
"""Edit a shortcut curve without affecting hold motion until real Serial fires it."""

import argparse
import json
import os
import tempfile
from contextlib import ExitStack
from pathlib import Path

from mpv import execute
from serial_probe import SerialProbe
from smoke_axis_bypass_set_x11 import chain
from smoke_axis_script_shortcuts_x11 import LOW, expect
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

ACTION = "Axis::SmartLimitPoints::Set"
BASE_CURVE = [{"input": 0, "output": 100}, {"input": 100, "output": 100}]
LIMIT_CURVE = [{"input": 100, "output": 0}]
CENTER = 5000


def double_click(controls, position):
    controls.click(*position)
    controls.click(*position)


def configure(ui, output):
    ui.open_settings()
    panel = SettingsControls(set(), ui.wait.keywords["timeout"])
    try:
        panel.wait(lambda: panel.screenshot().getpixel((200, 16)) == HEADER, "Settings paints")
        panel.wait(panel.active, "Settings becomes active")
        panel.select_shortcut_tab()
        panel.select_binding(0, output, "limit-binding")
        click_and_paint(panel, output, (58, 457), (25, 300, 550, 410), "limit-actions")
        divider = action_divider(panel)
        available = (25, divider + 34, 550, divider + 67)
        assigned = (25, divider - 58, 550, divider - 1)
        before = panel.screenshot()
        panel.click(197, divider + 18)
        panel.replace_text(ACTION)
        panel.wait(lambda: panel.changed_region(before, available), "registered smart-limit action")
        click_and_paint(panel, output, (546, divider + 45), assigned, "limit-added")
        click_and_paint(panel, output, (498, divider - 19), assigned, "limit-moved")
        panel.click(474, divider - 43)
        panel.wait(
            lambda: panel.detail_dialog_open() and panel.screenshot().getpixel((200, 220)) == (255, 255, 255),
            "smart-limit dialog",
        )
        panel.screenshot().save(output / "limit-dialog.png")

        middle = (294, 264)
        added = (326, 292)
        graph = (233, 202, 357, 327)
        handle = (113, 135, 146)
        double_click(panel, middle)
        panel.wait(lambda: panel.screenshot().getpixel(middle) == handle, "last handle retained")
        panel.screenshot().save(output / "single-point-protected.png")
        before = panel.screenshot()
        double_click(panel, added)
        panel.wait(
            lambda: panel.changed_region(before, graph) and panel.screenshot().getpixel(added) == handle,
            "a second point is painted",
        )
        panel.screenshot().save(output / "second-point.png")
        panel.move(*added)
        panel.pointer_button(True)
        try:
            panel.move(390, 347)
            panel.wait(lambda: panel.screenshot().getpixel((355, 325)) == handle, "clamped handle paints")
            panel.screenshot().save(output / "clamped-drag.png")
        finally:
            panel.pointer_button(False)
        double_click(panel, middle)
        panel.wait(lambda: panel.screenshot().getpixel(middle) != handle, "old point removed")
        panel.move(404, 344)
        panel.wait(lambda: panel.screenshot().getpixel(middle) != handle, "removed point stays absent")
        panel.screenshot().save(output / "old-point-removed.png")
        click_and_paint(panel, output, (377, 156), (279, 177, 386, 226), "limit-target-menu")
        click_and_paint(panel, output, (289, 186), (274, 148, 385, 170), "limit-target-selected")
        panel.screenshot().save(output / "limit-configured.png")
        panel.press("Escape")
        panel.wait(
            lambda: not panel.detail_dialog_open(),
            "Dialog closes",
        )
        panel.dismiss()
        panel.wait(lambda: panel.find_window() is None, "Settings closes")
    finally:
        if panel.find_window() is not None:
            panel.screenshot().save(output / "settings-last.png")
        panel.display.close()


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-smart-limit-shortcut-") as directory, ExitStack() as stack:
        root = Path(directory)
        config = root / "config"
        runtime = root / "runtime"
        runtime.mkdir(mode=0o700)
        media = create_media(root, "smart limit shortcut.wav")
        media.with_suffix(".surge.funscript").write_bytes(media.with_suffix(".funscript").read_bytes())
        serial = SerialProbe(config, args.output)
        stack.callback(serial.close)
        endpoint = root / "mpv.sock"
        settings_path = config / "rustyfunplayer/settings.json"
        settings = json.loads(settings_path.read_text())
        settings.update(
            source_visible=True,
            mpv_endpoint=str(endpoint),
            mpv_auto_start=False,
            auto_skip={"enabled": False},
            motion={
                "L0": {
                    "auto_home_enabled": False,
                    "smart_limit": {"input": "L1", "mode": "value", "points": BASE_CURVE, "target": 0.5},
                },
                "L1": {"auto_home_enabled": False},
            },
            sync={"duration": 0.5, "ignored_reasons": [*REASONS, SEEK]},
            shortcuts={"buttons": [chain("LIMIT", (SEEK_TIME, 5.0))]},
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
                    ui.wait(lambda: media_ready(endpoint), "real paused mpv")
                    execute(endpoint, ["set_property", "time-pos", "5.0000"])
                    start = serial.count()
                    connect(ui, endpoint, serial, args.output / "serial-connect-failure.png")
                    if stage == "configure":
                        expect(ui, serial, start, LOW, LOW, "initial curves drive both scripts")
                        wait_for_sync_to_settle(ui)
                        configure(ui, args.output)
                        after_configuration = serial.count()
                        ui.wait(
                            lambda after_configuration=after_configuration: (
                                serial.count() >= after_configuration + 20
                            ),
                            "draft not yet executed",
                        )
                        assert set(serial.stroke_codes(after_configuration, "L0")) == {LOW}
                        press_button(serial, "LIMIT")
                        expect(ui, serial, after_configuration, CENTER, LOW, "only L0 follows the new curve")
                    else:
                        expect(ui, serial, start, CENTER, LOW, "applied curve survives restart")
                    ui.close()
                    ui.wait(lambda: app.poll() is not None, "normal shutdown")
                    assert app.returncode == 0
                    saved = json.loads(settings_path.read_text())
                    (args.output / f"{stage}-shortcuts.json").write_text(
                        json.dumps(saved["shortcuts"], indent=2)
                    )
                    assert saved["motion"]["L0"]["smart_limit"]["points"] == LIMIT_CURVE
                    assert saved["shortcuts"]["buttons"][0]["actions"][0] == {
                        "name": ACTION,
                        "enabled": True,
                        "value": {"axis": "L0", "points": LIMIT_CURVE},
                    }
                finally:
                    if not ui.closed:
                        ui.screenshot().save(args.output / f"{stage}-last.png")
                    ui.display.close()
                    serial.save()
    print("PASS native smart-limit point setting draft, physical input, mpv/Serial, and restart")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=45)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    exercise(args)
