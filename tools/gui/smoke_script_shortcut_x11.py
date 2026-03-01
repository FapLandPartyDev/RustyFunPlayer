#!/usr/bin/env python3
"""Load a script with a native shortcut during real mpv and Serial playback."""

import argparse
import json
import math
import os
import tempfile
from contextlib import ExitStack, closing
from pathlib import Path

from mpv import WireCapture
from serial_probe import SerialProbe
from smoke_media_shortcuts_x11 import SEEK_TIME, binding
from smoke_script_drop_x11 import script
from smoke_shortcut_x11 import (
    HEADER,
    SettingsControls,
    action_divider,
    click_and_paint,
    connect,
    press_button,
    process,
)
from smoke_vlc_x11 import create_media
from smoke_x11 import Controls, media_ready, wait_for_window_manager

LOAD = "Axis::Script::Load"


def chain(button, path, seek):
    return dict(
        binding(button, LOAD),
        actions=binding("", LOAD, str(path))["actions"] + binding("", SEEK_TIME, seek)["actions"],
    )


def reject(ui, serial, capture, log, button, seek, error):
    script_label = (227, 151, 450, 166)
    before = ui.screenshot().crop(script_label).tobytes()
    start = serial.count()
    failures = log.read_text().count(f"Shortcut action {LOAD} failed")
    press_button(serial, button)

    def reported():
        text = log.read_text()
        return text.count(f"Shortcut action {LOAD} failed") > failures and error in text

    ui.wait(reported, f"{button} reports {error}")
    ui.wait(lambda: len(serial.stroke_codes(start)) >= 8, "output kept streaming")
    assert set(serial.stroke_codes(start)) == {3200}
    assert set(serial.stroke_codes(start, "L1")) == {5000}
    assert not capture.has_seek(seek)
    assert ui.screenshot().crop(script_label).tobytes() == before


def configure(ui, path, output):
    ui.open_settings()
    panel = SettingsControls(set(), ui.wait.keywords["timeout"])
    try:
        wait = panel.wait
        wait(lambda: panel.screenshot().getpixel((200, 16)) == HEADER, "Settings paints")
        wait(panel.active, "Settings is focused")
        panel.select_shortcut_tab()
        panel.select_binding(0, output, "script-binding-selected")
        click_and_paint(panel, output, (58, 457), (25, 300, 550, 410), "script-action-list")
        divider = action_divider(panel)
        assigned_y = divider - 43
        available = (40, divider + 34, 440, divider + 86)
        before = panel.screenshot()
        panel.click(197, divider + 18)
        panel.replace_text(LOAD)
        wait(lambda: panel.changed_region(before, available), "script load action is listed")
        click_and_paint(
            panel,
            output,
            (546, divider + 45),
            (28, assigned_y - 10, 430, assigned_y + 10),
            "load-action-assigned",
        )
        panel.click(474, assigned_y)

        def field_y():
            shot = panel.screenshot()
            if shot.getpixel((10, 117)) == (248, 248, 248):
                return None
            border = [
                y
                for y in range(205, 275)
                if shot.getpixel((132, y)) == (229, 229, 229) and shot.getpixel((235, y)) == (255, 255, 255)
            ]
            return border[len(border) // 2] if len(border) >= 12 else None

        y = wait(field_y, "path input paints")
        panel.click(286, y)
        panel.replace_text(str(path), (132, y))
        panel.screenshot().save(output / "script-path-configured.png")
        panel.press("Escape")
        wait(lambda: panel.screenshot().getpixel((10, 117)) == (248, 248, 248), "path dialog closes")
        panel.dismiss()
        wait(lambda: panel.find_window() is None, "Settings closes")
    finally:
        if panel.find_window() is not None:
            panel.screenshot().save(output / "last-settings.png")
        panel.display.close()


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-script-shortcut-") as directory, ExitStack() as stack:
        root = Path(directory)
        config = root / "config"
        runtime = root / "runtime"
        runtime.mkdir(mode=0o700)
        media = create_media(root, "script shortcut fixture.wav")
        replacement = script(root / "preset with spaces.funscript", 80)
        chained = script(root / "chained preset.funscript", 35)
        missing = root / "missing preset.funscript"
        unsupported = root / "unsupported axis.funscript"
        unsupported.write_text(json.dumps({"axes": [{"id": "V0", "actions": [{"at": 0, "pos": 90}]}]}))
        empty = root / "empty axis.funscript"
        empty.write_text(json.dumps({"axes": [{"id": "L0", "actions": [{"at": -1, "pos": 90}]}]}))
        locked = root / "multiple axes.funscript"
        actions = [{"at": 0, "pos": 80}, {"at": 30_000, "pos": 80}]
        locked.write_text(json.dumps({"axes": [{"id": axis, "actions": actions} for axis in ("L1", "L0")]}))
        linked = root / "linked axes.funscript"
        linked.write_text(
            json.dumps(
                {
                    "axes": [
                        {"id": "L0", "actions": [{"at": item["at"], "pos": 20} for item in actions]},
                        {"id": "L1", "actions": actions},
                    ]
                }
            )
        )
        endpoint, gui_endpoint = root / "mpv.sock", root / "gui.sock"
        serial = SerialProbe(config, args.output)
        stack.callback(serial.close)
        profile = config / "rustyfunplayer/settings.json"
        settings = json.loads(profile.read_text())
        settings.update(
            source_visible=True,
            mpv_endpoint=str(gui_endpoint),
            mpv_auto_start=False,
            error_display="none",
            motion={"L0": {"auto_home_enabled": False}},
            shortcuts={
                "buttons": [
                    dict(binding("LOAD", LOAD), actions=[]),
                    chain("CHAIN", chained, 6.25),
                    chain("INVALID", missing, 22.5),
                    chain("UNSUPPORTED", unsupported, 22.75),
                    chain("EMPTY", empty, 23.0),
                    chain("LOCKED", locked, 23.25),
                    chain("LINKED", linked, 9.5),
                    dict(binding("LEGACY", LOAD, -0.0), enabled=False),
                ],
            },
        )
        settings["serial"].update(visible=True, dirty_only=False)
        profile.write_text(json.dumps(settings))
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
        try:
            for index in range(4):
                if index:
                    gui_endpoint.unlink()
                if index == 2:
                    saved = json.loads(profile.read_text())
                    saved["motion"]["L0"]["lock_script"] = True
                    profile.write_text(json.dumps(saved))
                if index == 3:
                    media.with_suffix(".funscript").unlink()
                    saved = json.loads(profile.read_text())
                    saved["motion"]["L1"].update(
                        auto_home_enabled=False,
                        lock_script=True,
                        link_axis="L0",
                        link_axis_has_priority=False,
                    )
                    profile.write_text(json.dumps(saved))
                with closing(WireCapture(gui_endpoint, endpoint)) as capture:
                    log = args.output / f"app-{index}.log"
                    start = serial.count()
                    with process([str(args.binary)], environment, log) as app:
                        ui = Controls(set(), args.timeout)
                        try:
                            ui.wait(lambda: media_ready(endpoint), "real paused mpv media")
                            connect(ui, endpoint, serial, args.output / "serial-connect-failure.png")
                            initial = 5000 if index == 3 else 3200
                            ui.wait(
                                lambda start=start, initial=initial: serial.has_codes(
                                    start, {"L0": initial, "L1": 5000}
                                ),
                                "initial media state",
                            )
                            if index == 0:
                                configure(ui, replacement, args.output)
                                reject(ui, serial, capture, log, "INVALID", 22.5, "No such file")
                                reject(ui, serial, capture, log, "UNSUPPORTED", 22.75, "no keyframes")
                                reject(ui, serial, capture, log, "EMPTY", 23.0, "no keyframes")
                            if index == 2:
                                reject(
                                    ui, serial, capture, log, "LOCKED", 23.25, "axis L0 has a locked script"
                                )
                            elif index == 3:
                                start = serial.count()
                                press_button(serial, "LINKED")
                                ui.wait(lambda: capture.has_seek(9.5), "linked load admits the next action")
                                ui.wait(
                                    lambda start=start: serial.has_codes(start, {"L0": 3200, "L1": 6799}),
                                    "explicit target fills the empty locked linked axis",
                                )
                                ui.screenshot().save(args.output / "linked-loaded.png")
                            else:
                                start = serial.count()
                                press_button(serial, "LOAD")
                                ui.wait(
                                    lambda start=start: serial.has_codes(start, {"L0": 6799}),
                                    "shortcut loaded the selected script",
                                )
                                ui.screenshot().save(args.output / f"loaded-{index}.png")
                                start = serial.count()
                                press_button(serial, "CHAIN")
                                ui.wait(
                                    lambda: capture.has_seek(6.25), "successful load admits the next action"
                                )
                                ui.wait(
                                    lambda start=start: serial.has_codes(start, {"L0": 4100}),
                                    "chained action uses its own script",
                                )
                            ui.close()
                            ui.wait(lambda: app.poll() is not None, "application exits normally")
                            assert app.returncode == 0
                            ui.wait(
                                lambda index=index: serial.closed_sessions == index + 1,
                                "serial joins on shutdown",
                            )
                        finally:
                            if not ui.closed:
                                ui.screenshot().save(args.output / f"last-{index}.png")
                            ui.display.close()
                            (args.output / f"mpv-wire-{index}.jsonl").write_bytes(capture.raw_bytes())
                saved = json.loads(profile.read_text())["shortcuts"]["buttons"]
                assert saved[0]["actions"] == binding("LOAD", LOAD, str(replacement))["actions"], saved[0]
                assert saved[-1]["enabled"] is False
                assert saved[-1]["actions"][0]["name"] == LOAD
                assert math.copysign(1, saved[-1]["actions"][0]["value"]) == -1
        finally:
            serial.save()
    print("PASS native script-load shortcut → mpv timeline and exact Serial TCode across restart")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=45)
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)
    exercise(options)
