#!/usr/bin/env python3
"""Exercise original provider-specific shortcut dialogs and their Serial output."""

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

PATTERN = "MotionProvider::Pattern::Pattern::Set"
LOOP = "MotionProvider::Looping Script::"
CURVE = "MotionProvider::Custom Curve::"
LOAD = LOOP + "Script::Set"


def configure_path(ui, output, path):
    ui.open_settings()
    panel = SettingsControls(set(), ui.wait.keywords["timeout"])
    try:
        panel.wait(lambda: panel.screenshot().getpixel((200, 16)) == HEADER, "Settings paints")
        panel.wait(panel.active, "Settings becomes active")
        panel.select_shortcut_tab()
        panel.select_binding(0, output, "path-binding")
        click_and_paint(panel, output, (58, 457), (25, 300, 550, 410), "path-actions")
        panel.click(474, action_divider(panel) - 43)
        panel.wait(
            lambda: panel.detail_dialog_open() and panel.screenshot().getpixel((200, 221)) == (255, 255, 255),
            "Script path dialog",
        )
        panel.screenshot().save(output / "script-path-empty.png")
        click_and_paint(panel, output, (365, 242), (298, 290, 385, 337), "script-axis-menu")
        click_and_paint(panel, output, (322, 362), (297, 232, 370, 255), "script-axis-assigned")
        before = panel.screenshot()
        panel.click(317, 268)
        panel.replace_text(path, (310, 279), (113, 135, 146))
        panel.wait(
            lambda: panel.changed_region(before, (295, 262, 362, 274)),
            "script path glyphs paint before capture",
        )
        panel.screenshot().save(output / "script-path-ready.png")
        panel.press("Escape")
        panel.wait(lambda: not panel.detail_dialog_open(), "Dialog closes")
        panel.dismiss()
        panel.wait(lambda: panel.find_window() is None, "Settings closes")
    finally:
        if panel.find_window() is not None:
            panel.screenshot().save(output / "settings-last.png")
        panel.display.close()


def write_script(path, value):
    path.write_text(json.dumps({"actions": [{"at": 0, "pos": value}, {"at": 1000, "pos": value}]}))


def configure_settings(path, endpoint, replacement):
    settings = json.loads(path.read_text())
    motion = {axis: {"auto_home_enabled": False} for axis in ("L0", "L1", "L2", "R0", "R1", "R2")}
    for axis, name in (("R0", "Pattern"), ("R1", "Looping Script"), ("R2", "Custom Curve")):
        motion[axis]["provider"] = {
            "name": name,
            "blend": 1,
            "fill_gaps": False,
            "minimum_gap": 0.0,
            "match_speed": False,
            "input": None,
            "when_paused": True,
            "without_script": True,
        }
    motion["R0"]["provider_configuration"] = {
        "pattern": {"speed": 2.5, "minimum": 0.25, "maximum": 0.75},
        "waveform": "triangle",
    }
    motion["R2"]["provider_configuration"] = {"curve_shape": {"sync_on_end": False}}
    motion["R2"]["curve_points"] = [{"position": 0.0, "value": 0.2}, {"position": 0.75, "value": 0.8}]
    settings.update(
        source_visible=True,
        mpv_endpoint=str(endpoint),
        mpv_auto_start=False,
        auto_skip={"enabled": False},
        motion=motion,
        sync={"duration": 0.50, "ignored_reasons": [*REASONS, SEEK]},
        shortcuts={
            "buttons": [
                chain("LOAD", (LOAD, {"axis": None, "text": ""}), (SEEK_TIME, 20.0)),
                chain(
                    "REPLACE",
                    (LOAD, {"axis": "R1", "text": str(replacement)}),
                    (LOOP + "Interpolation::Set", {"axis": "R1", "choice": "Step"}),
                    (SEEK_TIME, 5.0),
                ),
                chain(
                    "BAD",
                    (LOAD, {"axis": "R1", "text": str(replacement.with_name("missing.funscript"))}),
                    (SEEK_TIME, 20.0),
                ),
                chain(
                    "ANIMATE",
                    (LOAD, {"axis": "R1", "text": str(replacement.with_name("moving.funscript"))}),
                ),
                chain("PATTERN", (PATTERN, {"axis": "R0", "choice": "Square"})),
                chain(
                    "CURVE",
                    (CURVE + "InterpolationType::Set", {"axis": "R2", "choice": "Step"}),
                    (CURVE + "Duration::Set", {"axis": "R2", "value": 2.0}),
                    (CURVE + "IsLooping::Set", {"axis": "R2", "enabled": False}),
                    (CURVE + "IsLooping::Toggle", "R2"),
                    (CURVE + "IsLooping::Toggle", "R2"),
                    (CURVE + "Reset", {"axis": "R2", "enabled": False}),
                ),
                chain("RESET", (CURVE + "Reset", {"axis": "R2", "enabled": True})),
            ],
        },
    )
    settings["serial"].update(visible=True, dirty_only=False)
    path.write_text(json.dumps(settings))


def exercise_motion(ui, serial, restart):
    start = serial.count()
    if restart:
        ui.wait(lambda: 5000 in serial.stroke_codes(start, "R1"), "unavailable loop starts at neutral")
    else:
        press_button(serial, "LOAD")
        ui.wait(
            lambda: serial.has_codes(start, {"L0": HIGH, "L1": HIGH, "R1": HIGH}),
            "initial motion script and following seek",
        )
    start = serial.count()
    press_button(serial, "REPLACE")
    ui.wait(
        lambda: serial.has_codes(start, {"L0": LOW, "L1": LOW, "R1": LOW}),
        "valid replacement drives the exact target",
    )
    if restart:
        return
    start = serial.count()
    press_button(serial, "PATTERN")
    targets = {3500, 6499}
    ui.wait(
        lambda: targets.issubset(serial.stroke_codes(start, "R0")),
        "Square reaches both exact targets after the switch",
    )
    # The sync indicator can still show its previous idle frame while the
    # shortcut is queued. Sample a second cycle after the first Square edge.
    start = serial.count()
    ui.wait(lambda: targets.issubset(serial.stroke_codes(start, "R0")), "settled Square repeats both targets")
    assert set(serial.stroke_codes(start, "R0")) == targets
    assert set(serial.stroke_codes(start, "R1")) == {LOW}, "pattern settings affected another axis"

    for button in ("CURVE", "RESET"):
        start = serial.count()
        press_button(serial, button)
        ui.wait(
            lambda start=start: LOW in serial.stroke_codes(start, "R2"),
            f"{button} starts curve at exact low plateau",
        )
        start = serial.count()
        ui.wait(
            lambda start=start: HIGH in serial.stroke_codes(start, "R2"),
            f"{button} reaches exact high plateau",
        )

    start = serial.count()
    press_button(serial, "ANIMATE")
    ui.wait(
        lambda: {LOW, HIGH}.issubset(serial.stroke_codes(start, "R1")),
        "the active loop alternates before replacing it",
    )
    start = serial.count()
    press_button(serial, "BAD")
    ui.wait(
        lambda: serial.has_codes(start, {"L0": HIGH, "L1": HIGH}),
        "the action after a failed loop read still seeks",
    )
    start = serial.count()

    def captured_cycle():
        if serial.count() < start + 30:
            return False
        with serial.lock:
            return serial.frames[-1]["time"] - serial.frames[start]["time"] >= 1.2

    ui.wait(captured_cycle, "observe a full former loop cycle")
    held = set(serial.stroke_codes(start, "R1"))
    assert held in ({LOW}, {HIGH}), f"missing replacement did not hold the last loop value: {held}"


def check_settings(saved, path, replacement, output):
    assert saved["shortcuts"]["buttons"][0]["actions"][0]["value"] == {"axis": "R1", "text": path}
    motion = saved["motion"]
    assert motion["R0"]["provider_configuration"]["waveform"] == "square"
    assert motion["R1"]["looping_motion_file"] == str(replacement)
    assert motion["R1"]["provider_configuration"]["script_interpolation"] == "step"
    assert motion["R2"]["provider_configuration"]["curve_shape"] == {
        "duration": 2.0,
        "interpolation": "step",
        "looping": False,
        "sync_on_end": False,
    }
    output.write_text(json.dumps(motion, indent=2))


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-provider-details-") as directory, ExitStack() as stack:
        root = Path(directory)
        config = root / "config"
        runtime = root / "runtime"
        runtime.mkdir(mode=0o700)
        media = create_media(root, "native provider details.wav")
        media.with_suffix(".surge.funscript").write_bytes(media.with_suffix(".funscript").read_bytes())
        initial = root / "first.funscript"
        replacement = root / "replace café.funscript"
        write_script(initial, 80)
        write_script(replacement, 20)
        replacement.with_name("moving.funscript").write_text(
            json.dumps({"actions": [{"at": 0, "pos": 20}, {"at": 500, "pos": 80}, {"at": 1000, "pos": 20}]})
        )
        relative = os.path.relpath(initial)
        serial = SerialProbe(config, args.output)
        stack.callback(serial.close)
        endpoint = root / "mpv.sock"
        settings_path = config / "rustyfunplayer/settings.json"
        configure_settings(settings_path, endpoint, replacement)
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
            binary = [str(args.binary.absolute())]
            with process(binary, env, args.output / f"{stage}.log") as app:
                ui = Controls(set(), args.timeout)
                try:
                    ui.wait(lambda: media_ready(endpoint), "paused real mpv")
                    execute(endpoint, ["set_property", "time-pos", "5.0000"])
                    start = serial.count()
                    connect(ui, endpoint, serial, args.output / "serial-connect-failure.png")
                    expect(ui, serial, start, LOW, LOW, "independent scripts begin at baseline")
                    wait_for_sync_to_settle(ui)
                    if stage == "configure":
                        configure_path(ui, args.output, relative)
                    exercise_motion(ui, serial, stage == "restart")
                    ui.close()
                    ui.wait(lambda: app.poll() is not None, "normal shutdown")
                    assert app.returncode == 0
                    check_settings(
                        json.loads(settings_path.read_text()),
                        relative,
                        replacement if stage == "restart" else replacement.with_name("missing.funscript"),
                        args.output / f"{stage}-motion.json",
                    )
                finally:
                    if not ui.closed:
                        ui.screenshot().save(args.output / f"{stage}-last.png")
                    ui.display.close()
                    serial.save()
    print("PASS native provider choices, missing loop, shortcut continuation, curve resets, and restart")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=45)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    exercise(args)
