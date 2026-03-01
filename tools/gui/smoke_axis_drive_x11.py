#!/usr/bin/env python3
"""Exercise original transition, axis-drive and gap shortcuts over real mpv and Serial."""

import argparse
import json
import os
import tempfile
from contextlib import ExitStack
from pathlib import Path

from mpv import execute, query
from serial_probe import SerialProbe
from smoke_axis_bypass_set_x11 import chain
from smoke_axis_script_shortcuts_x11 import HIGH, LOW
from smoke_shortcut_x11 import connect, press_button, process
from smoke_sync_x11 import REASONS, SEEK, wait_for_sync_to_settle
from smoke_vlc_x11 import create_media
from smoke_x11 import Controls, media_ready, wait_for_window_manager

GAP = "Script::SkipGap"


def transition(axis, value, duration, relative=False):
    return (
        f"Axis::Value::{'Offset' if relative else 'Set'}",
        {"axis": axis, "value": value, "duration": duration},
    )


def knob(name, target, axis, mode):
    return {
        **chain(name, (target, axis)),
        "trigger": {"kind": "axis_drive", "mode": mode, "invert": False},
    }


def waveform(location, plateau):
    location.write_text(
        json.dumps(
            {
                "actions": [
                    {"at": 0, "pos": 20},
                    {"at": plateau, "pos": 20},
                    {"at": plateau + 4000, "pos": 80},
                    {"at": 30000, "pos": 80},
                ]
            }
        )
    )


def await_axes(ui, serial, since, expected, reason):
    ui.wait(lambda: serial.has_codes(since, expected), reason)


def press(ui, serial, name, expected):
    start = serial.count()
    press_button(serial, name)
    await_axes(ui, serial, start, expected, name)


def send_axis(ui, serial, name, value, expected):
    start = serial.count()
    payload = f"@{name}:{value}\n".encode()
    assert os.write(serial.master, payload) == len(payload)
    await_axes(ui, serial, start, expected, name)


def verify(ui, serial, endpoint):
    press(ui, serial, "TARGET", {"L0": LOW, "L1": LOW, "R0": 4100})
    press(ui, serial, "OFFSET", {"L0": LOW, "L1": LOW, "R0": 5899})
    press(ui, serial, "APPEND", {"L0": LOW, "L1": LOW, "R0": 6499})
    press(ui, serial, "ATTACHED", {"L0": LOW, "L1": LOW, "R0": 4400})
    send_axis(ui, serial, "MOVE", 65535, {"L0": LOW, "L1": LOW, "R0": 7999})
    send_axis(ui, serial, "BLEND", 65535, {"L0": HIGH, "L1": LOW, "R0": 7999})
    send_axis(ui, serial, "BLEND", 0, {"L0": LOW, "L1": LOW, "R0": 7999})
    send_axis(ui, serial, "RELATIVE_BLEND", 0, {"L0": LOW, "L1": LOW})
    send_axis(ui, serial, "RELATIVE_BLEND", 16384, {"L0": 4100, "L1": LOW})
    press(ui, serial, "RESTORE_BLEND", {"L0": LOW, "L1": LOW, "R0": 7999})
    press(ui, serial, "SHORT_GAP", {"L0": LOW, "L1": LOW, "R0": 4700})
    assert abs(query(endpoint, "time-pos") - 5.0) < 0.01
    press_button(serial, "SKIP")
    ui.wait(
        lambda: abs(query(endpoint, "time-pos") - 7.5) < 0.01, "defaults skip to the earliest script gap end"
    )
    ui.screenshot().save(serial.output / "after-gap.png")


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-native-drive-") as directory, ExitStack() as stack:
        root = Path(directory)
        config = root / "config"
        runtime = root / "runtime"
        runtime.mkdir(mode=0o700)
        endpoint = root / "mpv.sock"
        media = create_media(root, "native drive.wav")
        waveform(media.with_suffix(".funscript"), 10000)
        waveform(media.with_suffix(".surge.funscript"), 7500)
        serial = SerialProbe(config, args.output)
        stack.callback(serial.close)
        settings_path = config / "rustyfunplayer/settings.json"
        settings = json.loads(settings_path.read_text())
        rows = [
            chain("TARGET", transition("R0", 0.35, 0.0)),
            chain("OFFSET", transition("R0", 0.30, 0.25, relative=True)),
            chain("APPEND", transition("R0", 0.25, 0.4), transition("R0", 0.5, 0.4, relative=True)),
            chain("ATTACHED", transition("L0", 0.95, 0.0), transition("R0", 0.4, 0.0)),
            knob("MOVE", "Axis::Value::Drive", "R0", "absolute"),
            knob("BLEND", "Axis::MotionProviderBlend::Drive", "L0", "absolute"),
            knob("RELATIVE_BLEND", "Axis::MotionProviderBlend::Drive", "L0", "relative"),
            chain("RESTORE_BLEND", ("Axis::MotionProviderBlend::Set", {"axis": "L0", "value": 0.0})),
            chain("SHORT_GAP", (GAP, {"axis": "L0", "value": 3.0}), transition("R0", 0.45, 0.0)),
            chain("SKIP", (GAP, None)),
        ]
        settings.update(
            source_visible=True,
            mpv_endpoint=str(endpoint),
            mpv_auto_start=False,
            auto_skip={"enabled": False},
            sync={"duration": 0.5, "ignored_reasons": [*REASONS, SEEK]},
            motion={axis: {"auto_home_enabled": False} for axis in ("L0", "L1", "L2", "R0", "R1", "R2")},
            shortcuts={"buttons": rows},
        )
        settings["motion"]["L0"].update(
            provider={
                "name": "Pattern",
                "blend": 0.0,
                "fill_gaps": False,
                "minimum_gap": 0.0,
                "match_speed": False,
                "when_paused": True,
                "without_script": False,
                "input": None,
            },
            provider_configuration={
                "pattern": {"speed": 1.0, "minimum": 0.8, "maximum": 0.8},
                "waveform": "square",
            },
        )
        settings["motion"]["R0"]["provider"] = dict(settings["motion"]["L0"]["provider"], name=None)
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
                    await_axes(ui, serial, start, {"L0": LOW, "L1": LOW, "R0": 5000}, "initial actual values")
                    wait_for_sync_to_settle(ui)
                    verify(ui, serial, endpoint)
                    ui.click(25, 99)
                    ui.wait(lambda ui=ui: not ui.connected(), "mpv disconnected while Serial stays connected")
                    ui.wait(lambda ui=ui: serial.status(ui, ui.output_y, True), "serial remains connected")
                    press(ui, serial, "TARGET", {"R0": 4100})
                    ui.screenshot().save(args.output / f"{stage}-serial-only.png")
                    ui.close()
                    ui.wait(lambda: app.poll() is not None, "normal shutdown")
                    assert app.returncode == 0
                    saved = json.loads(settings_path.read_text())
                    assert [item["actions"] for item in saved["shortcuts"]["buttons"]] == [
                        item["actions"] for item in rows
                    ]
                    assert saved["motion"]["L0"]["provider"]["blend"] == 0.0
                    (args.output / f"{stage}-shortcuts.json").write_text(
                        json.dumps(saved["shortcuts"], indent=2)
                    )
                finally:
                    if not ui.closed:
                        ui.screenshot().save(args.output / f"{stage}-last.png")
                    ui.display.close()
                    serial.save()
    print("PASS native transitions, absolute and relative axis gestures, and original gap selection")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=45)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    exercise(args)
