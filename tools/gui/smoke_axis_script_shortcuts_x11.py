#!/usr/bin/env python3
"""Verify target-specific script Clear and Reload through real mpv and Serial."""

import argparse
import json
import os
import tempfile
from contextlib import ExitStack
from pathlib import Path

from mpv import execute
from serial_probe import SerialProbe
from smoke_media_shortcuts_x11 import SEEK_TIME, binding
from smoke_shortcut_x11 import connect, press_button, process
from smoke_sync_x11 import REASONS, SEEK, wait_for_sync_to_settle
from smoke_vlc_x11 import create_media
from smoke_x11 import Controls, media_ready, wait_for_window_manager

CLEAR = "Axis::ClearScript"
RELOAD = "Axis::ReloadScript"
LOW, HIGH = 3200, 6799
CENTER = 5000


def bypass_switches(ui):
    shot = ui.screenshot()
    return [shot.getpixel((249, ui.axis_y + dy)) == (113, 135, 146) for dy in (123, 148, 173)]


def verify_bypass(ui, serial, endpoint, output):
    ui.wait(ui.locate_strips, "native axis controls")
    wait_for_sync_to_settle(ui)
    start = serial.count()
    press_button(serial, "BYPASS_AND_SEEK")
    expect(ui, serial, start, LOW, HIGH, "script bypass lets only L1 follow the seek")
    assert set(serial.stroke_codes(start, "L0")) == {LOW}
    start = serial.count()
    press_button(serial, "RESTORE_ALL")
    expect(ui, serial, start, HIGH, HIGH, "all toggle clears the existing script bypass")
    start = serial.count()
    execute(endpoint, ["set_property", "time-pos", "5.0000"])
    expect(ui, serial, start, LOW, LOW, "restored scripts reach both lower plateaus")
    popup = (85, ui.axis_y + 60, 285, ui.axis_y + 158)
    before = ui.screenshot()
    ui.click(100, ui.axis_y + 36)
    ui.wait(lambda: ui.changed_region(before, popup), "Bypass popup paints")
    ui.screenshot().save(output / "bypass-popup.png")

    ui.click(154, ui.axis_y + 65)
    ui.wait(lambda: all(bypass_switches(ui)), "Bypass all turns on all three switches")
    ui.screenshot().save(output / "bypass-all.png")
    ui.click(243, ui.axis_y + 65)
    ui.wait(lambda: not any(bypass_switches(ui)), "Disable all turns off all three switches")
    ui.screenshot().save(output / "bypass-none.png")
    ui.press("Escape")
    ui.wait(lambda: not ui.changed_region(before, popup), "Bypass popup closes")


def expect(ui, serial, start, l0, l1, description):
    ui.wait(lambda: serial.has_codes(start, {"L0": l0, "L1": l1}), description)


def verify_scripts(ui, serial, endpoint, surge):
    ui.wait(ui.locate_strips, "native timeline strips")
    wait_for_sync_to_settle(ui)
    start = serial.count()
    press_button(serial, "CLEAR_AND_SEEK")
    expect(ui, serial, start, HIGH, LOW, "clear targets only unlocked L1")
    ui.wait(lambda: serial.count() >= start + 15, "cleared axis stays at its last value")
    assert set(serial.stroke_codes(start, "L1")) == {LOW}

    replacement = json.loads(surge.read_text())
    replacement["actions"] = [
        {"at": 0, "pos": 50},
        {"at": 10_000, "pos": 50},
        {"at": 15_000, "pos": 50},
        {"at": 30_000, "pos": 50},
    ]
    surge.write_text(json.dumps(replacement))
    start = serial.count()
    press_button(serial, "RELOAD_L1")
    expect(ui, serial, start, HIGH, CENTER, "reload finds the updated script for L1")

    start = serial.count()
    execute(endpoint, ["set_property", "time-pos", "5.0000"])
    expect(ui, serial, start, LOW, CENTER, "locked L0 script remains in place after L1 reload")


def verify_toggles(ui, serial):
    start = serial.count()
    press_button(serial, "INVERT_L0")
    expect(ui, serial, start, HIGH, CENTER, "invert changes only L0's motion")
    start = serial.count()
    press_button(serial, "TOGGLE_L1_SETTINGS")
    expect(ui, serial, start, LOW, CENTER, "settings sequence reaches its final seek")


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-axis-script-actions-") as directory, ExitStack() as stack:
        root = Path(directory)
        config = root / "config"
        runtime = root / "runtime"
        runtime.mkdir(mode=0o700)
        media = create_media(root, "targeted scripts.wav")
        surge = media.with_suffix(".surge.funscript")
        surge.write_bytes(media.with_suffix(".funscript").read_bytes())
        serial = SerialProbe(config, args.output)
        stack.callback(serial.close)
        endpoint = root / "mpv.sock"
        settings_path = config / "rustyfunplayer" / "settings.json"
        settings = json.loads(settings_path.read_text())
        clear_and_seek = binding("CLEAR_AND_SEEK", CLEAR, "L0")
        clear_and_seek["actions"].extend(
            [
                *binding("", CLEAR)["actions"],
                *binding("", CLEAR, "L1")["actions"],
                *binding("", SEEK_TIME, 20.0)["actions"],
            ]
        )
        toggle_settings = binding("TOGGLE_L1_SETTINGS", "Axis::Lock::Toggle", "L1")
        for name in ("SpeedLimitEnabled", "AutoHomeEnabled", "AutoHomeInsideScript"):
            toggle_settings["actions"].extend(binding("", f"Axis::{name}::Toggle", "L1")["actions"])
        toggle_settings["actions"].extend(binding("", SEEK_TIME, 20.0)["actions"])
        bypass = binding("BYPASS_AND_SEEK", "Axis::Bypass::Script::Toggle", "L0")
        bypass["actions"].extend(binding("", SEEK_TIME, 20.0)["actions"])
        bindings = [
            clear_and_seek,
            binding("RELOAD_L1", RELOAD, "L1"),
            binding("INVERT_L0", "Axis::InvertScript::Toggle", "L0"),
            toggle_settings,
            bypass,
            binding("RESTORE_ALL", "Axis::Bypass::All::Toggle", "L0"),
            binding("BYPASS_PROVIDER", "Axis::Bypass::MotionProvider::Toggle", "L1"),
            binding("BYPASS_TRANSITION", "Axis::Bypass::Transition::Toggle", "L1"),
        ]
        settings.update(
            source_visible=True,
            mpv_endpoint=str(endpoint),
            mpv_auto_start=False,
            auto_skip={"enabled": False},
            motion={
                "L0": {"auto_home_enabled": False, "lock_script": True},
                "L1": {
                    "auto_home_enabled": False,
                    "home_delay": 15,
                    "home_inside_script": False,
                    "speed_limit_enabled": False,
                },
            },
            sync={"duration": 0.5, "ignored_reasons": [*REASONS, SEEK]},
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
        with process([args.binary], environment, args.output / "app.log") as app:
            ui = Controls(set(), args.timeout)
            try:
                ui.wait(lambda: media_ready(endpoint), "real paused mpv media")
                execute(endpoint, ["set_property", "time-pos", "5.0000"])
                start = serial.count()
                connect(ui, endpoint, serial, args.output / "serial-connect-failure.png")
                expect(ui, serial, start, LOW, LOW, "both scripts reach their lower plateau")
                verify_bypass(ui, serial, endpoint, args.output)
                verify_scripts(ui, serial, endpoint, surge)
                ui.screenshot().save(args.output / "reloaded.png")
                verify_toggles(ui, serial)
                press_button(serial, "BYPASS_PROVIDER")
                press_button(serial, "BYPASS_TRANSITION")
                ui.click(79, ui.axis_y)
                ui.click(100, ui.axis_y + 36)
                ui.wait(
                    lambda: bypass_switches(ui) == [False, True, True],
                    "only provider and transition bypass are set on L1",
                )
                ui.press("Escape")
                ui.close()
                ui.wait(lambda: app.poll() is not None, "normal application shutdown")
                assert app.returncode == 0
                saved = json.loads(settings_path.read_text())
                assert [row["actions"] for row in saved["shortcuts"]["buttons"]] == [
                    row["actions"] for row in bindings
                ]
                motion = saved["motion"]
                assert saved["inverted_axes"] == ["L0"]
                assert motion["L0"]["lock_script"]
                assert not motion["L0"]["auto_home_enabled"]
                assert not any(
                    motion["L0"][name]
                    for name in ("bypass_script", "bypass_motion_provider", "bypass_transition")
                )
                assert not motion["L1"]["bypass_script"]
                assert motion["L1"]["bypass_motion_provider"] and motion["L1"]["bypass_transition"]
                assert all(
                    motion["L1"][name]
                    for name in (
                        "lock_script",
                        "speed_limit_enabled",
                        "auto_home_enabled",
                        "home_inside_script",
                    )
                )
            finally:
                if not ui.closed:
                    ui.screenshot().save(args.output / "last.png")
                ui.display.close()
                serial.save()
        with process([args.binary], environment, args.output / "restart.log") as restart:
            ui = Controls(set(), args.timeout)
            try:
                ui.wait(ui.locate_strips, "restored axis controls")
                ui.click(79, ui.axis_y)
                ui.wait(lambda: ui.selected_axis(1), "L1 is selected")
                ui.click(100, ui.axis_y + 36)
                ui.wait(lambda: bypass_switches(ui) == [False, True, True], "L1 bypass switches restore")
                ui.screenshot().save(args.output / "bypass-restart.png")
                ui.press("Escape")
                ui.close()
                ui.wait(lambda: restart.poll() is not None, "normal shutdown after restart")
                assert restart.returncode == 0
            finally:
                ui.display.close()
    print("PASS native Bypass, Clear, Reload and axis toggles through real mpv and Serial")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=50)
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)
    exercise(options)
