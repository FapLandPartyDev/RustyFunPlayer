#!/usr/bin/env python3
"""Exercise axis choice settings and the resulting real mpv and serial motion."""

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

INTERPOLATION = "Axis::InterpolationType::Set"
SMART_TARGET = 5959
CENTER = 5000


def choice(name, axis, value):
    return (f"Axis::{name}::Set", {"axis": axis, "choice": value})


def configure(ui, output):
    ui.open_settings()
    panel = SettingsControls(set(), ui.wait.keywords["timeout"])
    try:
        panel.wait(lambda: panel.screenshot().getpixel((200, 16)) == HEADER, "Settings paints")
        panel.wait(panel.active, "Settings becomes active")
        panel.select_shortcut_tab()
        panel.select_binding(0, output, "choice-binding")
        click_and_paint(panel, output, (58, 457), (25, 300, 550, 410), "choice-actions")
        divider = action_divider(panel)
        available = (25, divider + 34, 550, divider + 67)
        assigned = (25, divider - 58, 550, divider - 1)
        before = panel.screenshot()
        panel.click(197, divider + 18)
        panel.replace_text(INTERPOLATION)
        panel.wait(lambda: panel.changed_region(before, available), "registered interpolation action")
        click_and_paint(panel, output, (546, divider + 45), assigned, "choice-added")
        click_and_paint(panel, output, (498, divider - 19), assigned, "choice-moved")
        panel.click(474, divider - 43)
        panel.wait(
            lambda: panel.detail_dialog_open() and panel.screenshot().getpixel((188, 221)) == (255, 255, 255),
            "both selectors paint",
        )
        panel.screenshot().save(output / "choice-dialog.png")
        click_and_paint(panel, output, (396, 263), (284, 301, 399, 351), "interpolation-options")
        click_and_paint(panel, output, (302, 354), (278, 250, 391, 276), "step-selected")
        click_and_paint(panel, output, (396, 233), (281, 290, 396, 345), "axis-options")
        click_and_paint(panel, output, (293, 264), (275, 220, 390, 241), "target-selected")
        panel.screenshot().save(output / "choices-entered.png")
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
        ("STEP", LOW, CENTER, "Step acts only on L0 during the live mpv seek"),
        ("LIMIT", SMART_TARGET, CENTER, "smart Value mode drives the configured L0 target"),
        ("SPEED", SMART_TARGET, HIGH, "zero-factor speed cap holds L0 through seek"),
        ("CLEAR_LIMIT", HIGH, HIGH, "clearing the input resumes the real L0 script"),
    )
    for button, stroke, surge, description in phases:
        start = serial.count()
        press_button(serial, button)
        expect(ui, serial, start, stroke, surge, description)
    start = serial.count()
    press_button(serial, "LINK")
    ui.wait(lambda: serial.has_codes(start, {"R1": HIGH, "L1": HIGH}), "R1 consumes L1's linked script")
    start = serial.count()
    press_button(serial, "CLEAR_LINK")
    ui.wait(
        lambda: serial.has_codes(start, {"L0": LOW, "L1": LOW, "R1": HIGH}),
        "clearing link keeps previously held R1 during the other axes' seek",
    )
    start = serial.count()
    press_button(serial, "PROVIDER")
    ui.wait(lambda: serial.has_codes(start, {"L0": LOW, "L1": LOW, "R0": HIGH}), "R0 Pattern drives")
    start = serial.count()
    press_button(serial, "PROVIDER_INPUT")
    expect(ui, serial, start, HIGH, HIGH, "provider input assignment completes before final seek")


def check_settings(saved, output):
    assert saved["shortcuts"]["buttons"][0]["actions"][0] == {
        "name": INTERPOLATION,
        "enabled": True,
        "value": {"axis": "L0", "choice": "Step"},
    }
    motion = saved["motion"]
    assert motion["L0"]["interpolation"] == "step"
    assert motion["L1"]["interpolation"] == "linear"
    assert motion["L0"]["smart_limit"]["mode"] == "speed"
    assert motion["L0"]["smart_limit"]["input"] is None
    assert motion["R1"]["link_axis"] is None
    assert motion["R0"]["provider"]["name"] == "Pattern"
    assert motion["R0"]["provider"]["input"] == "L0"
    output.write_text(json.dumps(motion, indent=2))


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-axis-choice-") as directory, ExitStack() as stack:
        root = Path(directory)
        config = root / "config"
        runtime = root / "runtime"
        runtime.mkdir(mode=0o700)
        media = create_media(root, "native axis choices.wav")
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
            motion={axis: {"auto_home_enabled": False} for axis in ("L0", "L1", "L2", "R0", "R1", "R2")},
            sync={"duration": 0.5, "ignored_reasons": [*REASONS, SEEK]},
            shortcuts={
                "buttons": [
                    chain("STEP", (SEEK_TIME, 12.5)),
                    chain(
                        "LIMIT",
                        choice("SmartLimitMode", "L0", "Value"),
                        choice("SmartLimitInputAxis", "L0", "L1"),
                    ),
                    chain("SPEED", choice("SmartLimitMode", "L0", "Speed"), (SEEK_TIME, 20.0)),
                    chain(
                        "CLEAR_LIMIT",
                        choice("SmartLimitInputAxis", "L0", "L0"),
                        choice("SmartLimitInputAxis", "L0", "V9"),
                        choice("SmartLimitInputAxis", "L0", None),
                    ),
                    chain("LINK", choice("LinkAxis", "R1", "L1")),
                    chain("CLEAR_LINK", choice("LinkAxis", "R1", None), (SEEK_TIME, 5.0)),
                    chain("PROVIDER", choice("MotionProvider", "R0", "Pattern")),
                    chain(
                        "PROVIDER_INPUT",
                        choice("UpdateMotionProviderWithAxis", "R0", "R0"),
                        choice("UpdateMotionProviderWithAxis", "R0", "L0"),
                        (SEEK_TIME, 20.0),
                    ),
                ]
            },
        )
        for axis in ("L0", "L1"):
            settings["motion"][axis]["interpolation"] = "linear"
        settings["motion"]["L0"]["smart_limit"] = {
            "input": None,
            "mode": "value",
            "points": [{"input": 0, "output": 0}, {"input": 100, "output": 0}],
            "target": 0.66,
        }
        settings["motion"]["R0"].update(
            provider={
                "name": None,
                "blend": 1.0,
                "fill_gaps": False,
                "minimum_gap": 0.0,
                "match_speed": False,
                "when_paused": True,
                "without_script": True,
                "input": None,
            },
            provider_configuration={
                "pattern": {"speed": 1.0, "minimum": 0.8, "maximum": 0.8},
                "waveform": "square",
            },
        )
        settings["motion"]["R1"]["provider"] = dict(settings["motion"]["R0"]["provider"])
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
                    expect(ui, serial, start, LOW, LOW, "independent script baselines")
                    wait_for_sync_to_settle(ui)
                    if stage == "configure":
                        configure(ui, args.output)
                        drive(ui, serial)
                    else:
                        execute(endpoint, ["set_property", "time-pos", "12.5000"])
                        expect(ui, serial, serial.count(), LOW, CENTER, "Step and Linear persist")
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
    print("PASS native axis choice shortcuts, real mpv/Serial, and restart")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=45)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    exercise(args)
