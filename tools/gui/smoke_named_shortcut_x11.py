#!/usr/bin/env python3
"""Drive named Shortcut Enable actions through real mpv and a Serial PTY."""

import argparse
import json
import os
import tempfile
import time
from contextlib import ExitStack
from pathlib import Path

from mpv import WireCapture
from serial_probe import SerialProbe
from smoke_media_shortcuts_x11 import SEEK_TIME, SET_SPEED, binding
from smoke_shortcut_x11 import connect, press_button, process
from smoke_sync_x11 import REASONS, SEEK
from smoke_vlc_x11 import create_media
from smoke_x11 import Controls, media_ready, wait_for_window_manager

SET = "Shortcut::Enabled::Set"
TOGGLE = "Shortcut::Enabled::Toggle"
NAME = "Named target"
AXIS_NAME = "Named offset"
LOW = b'{ "command": ["set_property", "time-pos", "5.0000"] }\n'
HIGH = b'{ "command": ["set_property", "time-pos", "20.0000"] }\n'
SPEED = b'{ "command": ["set_property", "speed", "1.0000"] }\n'


def drive(ui, endpoint, serial, capture, output):
    ui.wait(endpoint.exists, "real mpv IPC socket")
    ui.wait(lambda: media_ready(endpoint), "real paused mpv")
    connect(ui, endpoint, serial, output / "serial-connect-failure.png")

    def expect(button, frame, expected):
        previous = capture.frames().count(frame)
        barrier = capture.frames().count(SPEED)
        press_button(serial, button)
        press_button(serial, "BARRIER")
        ui.wait(lambda: capture.frames().count(SPEED) > barrier, "group reaches the peer")
        assert capture.frames().count(frame) == previous + expected, button

    expect("FIRST", LOW, 1)
    expect("DISABLE", LOW, 0)
    expect("FIRST", LOW, 0)
    before = serial.count()
    expect("SECOND", HIGH, 1)
    ui.wait(lambda: serial.has_codes(before, {"L0": 6799}), "same-name second binding stays enabled")
    expect("MISS", LOW, 0)
    expect("FIRST", LOW, 0)
    expect("TOGGLE", LOW, 0)
    before = serial.count()
    expect("FIRST", LOW, 1)
    ui.wait(lambda: serial.has_codes(before, {"L0": 3200}), "exact name toggles the first binding")
    expect("DISABLE", LOW, 0)
    expect("ENABLE", LOW, 0)
    expect("FIRST", LOW, 1)
    expect("DISABLE", LOW, 0)
    expect("FIRST", LOW, 0)
    expect("SECOND", HIGH, 1)

    def rotation():
        codes = serial.stroke_codes(0, "R0")
        return codes[-1] if codes else 0

    def send_offset(value):
        payload = f"@OFFSET:{value}\n".encode()
        assert os.write(serial.master, payload) == len(payload)

    before = rotation()
    expect("START_OFFSET", LOW, 0)
    ui.wait(lambda: rotation() < before, "set starting rotation")
    before = rotation()
    send_offset(32768)
    ui.wait(lambda: rotation() > before, "named axis offset starts repeating")
    expect("DISABLE_AXIS", LOW, 0)
    time.sleep(0.3)
    before = rotation()
    time.sleep(0.3)
    assert rotation() == before, "disabled axis offset still repeats"
    expect("ENABLE_AXIS", LOW, 0)
    send_offset(65535)
    ui.wait(lambda: rotation() > before, "named axis offset restarts without a neutral event")
    send_offset(0)


def run(args):
    with tempfile.TemporaryDirectory(prefix="rfp-named-shortcut-") as temporary, ExitStack() as stack:
        root = Path(temporary)
        config = root / "config"
        serial = SerialProbe(config, args.output)
        stack.callback(serial.close)
        profile = config / "rustyfunplayer/settings.json"
        endpoint = root / "mpv.sock"
        gui_endpoint = root / "gui.sock"
        runtime = root / "runtime"
        runtime.mkdir(mode=0o700)
        settings = json.loads(profile.read_text())
        settings.update(
            source_visible=True,
            mpv_endpoint=str(gui_endpoint),
            mpv_auto_start=False,
            auto_skip={"enabled": False},
            motion={
                "L0": {"auto_home_enabled": False, "interpolation": "step"},
                "R0": {"auto_home_enabled": False, "bypass_motion_provider": True},
            },
            sync={"duration": 0.5, "ignored_reasons": [*REASONS, SEEK]},
            shortcuts={
                "buttons": [
                    dict(binding("FIRST", SEEK_TIME, 5.0), name=NAME),
                    dict(binding("SECOND", SEEK_TIME, 20.0), name=NAME),
                    binding("DISABLE", SET, {"name": NAME, "enabled": False}),
                    binding("ENABLE", SET, {"name": NAME, "enabled": True}),
                    binding("TOGGLE", TOGGLE, NAME),
                    binding("MISS", TOGGLE, NAME.lower()),
                    dict(
                        binding("OFFSET", "Axis::Value::Drive", "R0"),
                        name=AXIS_NAME,
                        trigger={"kind": "axis_offset", "mode": "absolute", "speed": 0.2, "invert": False},
                    ),
                    binding("START_OFFSET", "Axis::Value::Set", {"axis": "R0", "value": 0.3}),
                    binding("DISABLE_AXIS", SET, {"name": AXIS_NAME, "enabled": False}),
                    binding("ENABLE_AXIS", SET, {"name": AXIS_NAME, "enabled": True}),
                    binding("BARRIER", SET_SPEED, 1.0),
                ]
            },
        )
        settings["serial"].update(visible=True, dirty_only=False)
        profile.write_text(json.dumps(settings))
        env = dict(
            os.environ,
            XDG_CONFIG_HOME=str(config),
            XDG_STATE_HOME=str(root / "state"),
            XDG_RUNTIME_DIR=str(runtime),
            RFP_DOTNET=str(root / "unused-dotnet"),
        )
        stack.enter_context(process(["openbox", "--sm-disable"], env, args.output / "openbox.log"))
        wait_for_window_manager(args.timeout)
        media = create_media(root, "named shortcut fixture.wav")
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
        ui = None
        capture = WireCapture(gui_endpoint, endpoint)
        stack.callback(capture.close)
        app = stack.enter_context(process([str(args.binary)], env, args.output / "app.log"))
        try:
            ui = Controls(set(), args.timeout)
            stack.callback(ui.display.close)
            drive(ui, endpoint, serial, capture, args.output)
            ui.close()
            ui.wait(lambda: app.poll() is not None, "application exits normally")
            assert app.returncode == 0
            ui.wait(lambda: serial.closed_sessions == 1, "Serial closes normally")
            saved = json.loads(profile.read_text())["shortcuts"]["buttons"]
            first, second = saved[:2]
            assert first["name"] == second["name"] == NAME
            assert first["enabled"] is False and second["enabled"] is True
            (args.output / "shortcuts.json").write_text(json.dumps(saved, indent=2) + "\n")
        finally:
            (args.output / "mpv-wire.jsonl").write_bytes(capture.raw_bytes())
            if ui is not None and not ui.closed:
                ui.screenshot().save(args.output / "last-state.png")
    print("PASS named shortcut first-match order and axis repeat retirement through real mpv")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--timeout", default=45.0, type=float)
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)
    run(options)
