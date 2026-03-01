#!/usr/bin/env python3
"""Exercise common provider parameter shortcuts on independent motion generators."""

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

ACTIVE = "MotionProvider::Pattern::Speed::Set"
REVERSED = {3500, 6499}


def param(provider, setting, axis, value, *, relative=False):
    operation = "Offset" if relative else "Set"
    return (f"MotionProvider::{provider}::{setting}::{operation}", {"axis": axis, "value": value})


def knob(name, provider, setting, axis, mode):
    return {
        **chain(name, (f"MotionProvider::{provider}::{setting}::Drive", axis)),
        "trigger": {"kind": "axis_drive", "mode": mode, "invert": False},
    }


def configure_provider_number(ui, output, action, value, name):
    ui.open_settings()
    panel = SettingsControls(set(), ui.wait.keywords["timeout"])
    try:
        panel.wait(lambda: panel.screenshot().getpixel((200, 16)) == HEADER, "Settings paints")
        panel.wait(panel.active, "Settings becomes active")
        panel.select_shortcut_tab()
        panel.select_binding(0, output, f"{name}-binding")
        click_and_paint(panel, output, (58, 457), (25, 300, 550, 410), f"{name}-actions")
        divider = action_divider(panel)
        available = (25, divider + 34, 550, divider + 67)
        assigned = (25, divider - 58, 550, divider - 1)
        before = panel.screenshot()
        panel.click(197, divider + 18)
        panel.replace_text(action)
        panel.wait(lambda: panel.changed_region(before, available), "registered provider action")
        click_and_paint(panel, output, (546, divider + 45), assigned, f"{name}-added")
        click_and_paint(panel, output, (498, divider - 19), assigned, f"{name}-moved")
        panel.click(474, divider - 43)
        panel.wait(
            lambda: panel.detail_dialog_open() and panel.screenshot().getpixel((200, 221)) == (255, 255, 255),
            "compact provider dialog",
        )
        panel.screenshot().save(output / "speed-default.png")
        before = panel.screenshot()
        panel.click(308, 266)
        panel.wait(lambda: panel.changed_region(before, (298, 274, 365, 279)), "focused number underline")
        panel.replace_text(value)
        panel.press("Return")
        click_and_paint(panel, output, (365, 240), (298, 290, 385, 337), f"{name}-axis-menu")
        click_and_paint(panel, output, (322, 340), (297, 230, 370, 253), f"{name}-axis-assigned")
        panel.screenshot().save(output / "speed-configured.png")
        panel.press("Escape")
        panel.wait(lambda: not panel.detail_dialog_open(), "Dialog closes")
        panel.dismiss()
        panel.wait(lambda: panel.find_window() is None, "Settings closes")
    finally:
        if panel.find_window() is not None:
            panel.screenshot().save(output / "settings-last.png")
        panel.display.close()


def expect_pattern(ui, serial, start, targets):
    ui.wait(
        lambda: targets.issubset(serial.stroke_codes(start, "R0")),
        f"Pattern reaches exact {sorted(targets)}",
    )


def send_knob(serial, name, value):
    data = f"@{name}:{value}\n".encode()
    assert os.write(serial.master, data) == len(data)


def verify(ui, serial):
    start = serial.count()
    press_button(serial, "SPEED")
    expect_pattern(ui, serial, start, {LOW, HIGH})

    start = serial.count()
    press_button(serial, "RANGE")
    expect_pattern(ui, serial, start, REVERSED)
    fixed = serial.count()
    send_knob(serial, "RANDOMMAX", 32768)
    send_knob(serial, "PATSPEED", 0)
    expect_pattern(ui, serial, fixed, REVERSED)
    send_knob(serial, "PATSPEED", 16384)
    expect_pattern(ui, serial, serial.count(), REVERSED)
    wait_for_sync_to_settle(ui)
    stable = serial.count()
    press_button(serial, "DORMANT")
    expect(ui, serial, stable, HIGH, HIGH, "mixed dormant edits leave the following seek intact")
    expect_pattern(ui, serial, stable, REVERSED)
    assert set(serial.stroke_codes(stable, "R0")) == REVERSED, "parameter changes added intermediate motion"


def check_settings(saved, output):
    assert saved["shortcuts"]["buttons"][0]["actions"][0] == {
        "name": ACTIVE,
        "enabled": True,
        "value": {"axis": "R0", "value": 2.0},
    }
    motion = saved["motion"]
    active = motion["R0"]["provider_configuration"]
    assert active["pattern"] == {"speed": 2.5 + 16384 / 65535, "minimum": 0.75, "maximum": 0.25}
    assert active["random"]["maximum"] == 32768 / 65535
    assert motion["R1"]["provider_configuration"]["curve"] == {
        "speed": 0.75,
        "minimum": 0.25,
        "maximum": 0.875,
    }
    assert motion["R2"]["provider_configuration"]["script"] == {
        "speed": 0.5,
        "minimum": 0.25,
        "maximum": 0.75,
    }
    output.write_text(json.dumps(motion, indent=2))


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-provider-params-") as directory, ExitStack() as stack:
        root = Path(directory)
        config = root / "config"
        runtime = root / "runtime"
        runtime.mkdir(mode=0o700)
        media = create_media(root, "native provider parameters.wav")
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
                    chain("SPEED", (SEEK_TIME, 5.0)),
                    chain(
                        "RANGE",
                        param("Pattern", "Speed", "R0", 0.5, relative=True),
                        param("Pattern", "Minimum", "R0", 0.75),
                        param("Pattern", "Maximum", "R0", 0.25),
                    ),
                    knob("RANDOMMAX", "Random", "Maximum", "R0", "absolute"),
                    knob("PATSPEED", "Pattern", "Speed", "R0", "relative"),
                    chain(
                        "DORMANT",
                        param("Custom Curve", "Speed", "R1", 0.5),
                        param("Custom Curve", "Speed", "R1", 0.25, relative=True),
                        param("Custom Curve", "Minimum", "R1", 0.25),
                        param("Custom Curve", "Maximum", "R1", -0.125, relative=True),
                        param("Looping Script", "Speed", "R2", 0.5),
                        param("Looping Script", "Minimum", "R2", 0.25, relative=True),
                        param("Looping Script", "Maximum", "R2", 0.75),
                        param("Pattern", "Speed", None, 100.0),
                        param("Pattern", "Speed", "V9", 100.0),
                        (SEEK_TIME, 20.0),
                    ),
                ]
            },
        )
        provider = {
            "name": "Pattern",
            "blend": 1.0,
            "fill_gaps": False,
            "minimum_gap": 0.0,
            "match_speed": False,
            "when_paused": True,
            "without_script": True,
            "input": None,
        }
        settings["motion"]["R0"].update(
            provider=provider,
            provider_configuration={
                "pattern": {"speed": 1.0, "minimum": 0.2, "maximum": 0.8},
                "waveform": "square",
            },
        )
        for axis in ("R1", "R2"):
            settings["motion"][axis]["provider"] = dict(provider, name=None)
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
                    expect(ui, serial, start, LOW, LOW, "independent scripts begin at their baseline")
                    wait_for_sync_to_settle(ui)
                    if stage == "configure":
                        configure_provider_number(ui, args.output, ACTIVE, "200%", "speed")
                        verify(ui, serial)
                    else:
                        expect_pattern(ui, serial, serial.count(), REVERSED)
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
    print("PASS native common provider knobs, reversed waveform, separate settings, and restart")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=45)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    exercise(args)
