#!/usr/bin/env python3
"""Verify event-driven serial output with real mpv and a kernel PTY."""

import argparse
import json
import os
import tempfile
from contextlib import ExitStack
from pathlib import Path
from time import sleep

from mpv import execute, query
from serial_probe import SerialProbe
from smoke_shortcut_x11 import process
from smoke_vlc_x11 import create_media
from smoke_websocket_x11 import prepare_view
from smoke_x11 import Controls, media_ready, wait_for_window_manager

AXES = dict(
    zip(
        ("L0", "L1", "L2", "R0", "R1", "R2"),
        ("", ".surge", ".sway", ".twist", ".roll", ".pitch"),
        strict=True,
    )
)


def captured(serial, after):
    count = serial.count()
    with serial.lock:
        return {frame["data"] for frame in serial.frames[after:count]}


def expect(controls, serial, after, values, milliseconds, description):
    expected = {f"{axis}{value:04d}I{milliseconds}\n" for axis, value in zip(AXES, values, strict=True)}
    controls.wait(lambda: expected <= captured(serial, after), description)


def select_polled(controls, header):
    y = header + 36
    background = controls.screenshot()
    surface = (300, y + 40, 380, y + 63)
    controls.click(536, y)
    controls.wait(lambda: controls.changed_region(background, surface), "serial update settings opened")
    submenu = (400, y + 90, 530, y + 110)
    previous = controls.screenshot()
    controls.click(425, y + 52)
    controls.wait(lambda: controls.changed_region(previous, submenu), "update mode list painted")
    controls.press("Down")
    controls.press("Down")
    controls.press("Return")
    controls.wait(
        lambda: controls.screenshot().getpixel((424, y + 78)) != background.getpixel((424, y + 78)),
        "PolledUpdate additional duration field painted",
    )
    controls.click(448, y + 78)
    controls.replace_text("25", focus_point=(423, y + 78))
    controls.press("Tab")
    controls.press("Escape")


def drive(controls, endpoint, serial, output, restart):
    header = prepare_view(controls)
    wait = controls.wait
    wait(lambda: media_ready(endpoint), "real mpv ready")
    execute(endpoint, ["set_property", "speed", "2"])
    assert query(endpoint, "speed") == 2
    if not restart:
        select_polled(controls, header)
    start = serial.count()
    controls.click(25, header + 36)
    wait(lambda: SerialProbe.status(controls, header, True), "polled serial connected")
    controls.click(25, 99)
    wait(controls.connected, "real mpv connected")
    if not restart:
        expect(
            controls,
            serial,
            start,
            (4100, 6799, 6799, 6799, 6799, 6799),
            5025,
            "scaled and inverted first moves",
        )
        stable = serial.count()
        sleep(0.25)
        assert serial.count() == stable, "paused PolledUpdate emitted a periodic frame"
    start = serial.count()
    execute(endpoint, ["set_property", "time-pos", "12"])
    expect(
        controls,
        serial,
        start,
        (5599, 3800, 3800, 3800, 3800, 3800),
        5025,
        "exact transformed moves after seek",
    )
    start = serial.count()
    execute(endpoint, ["set_property", "time-pos", "22"])
    expect(
        controls,
        serial,
        start,
        (4400, 6199, 6199, 6199, 6199, 6199),
        5025,
        "exact final segment targets",
    )
    controls.screenshot().save(output / ("restarted.png" if restart else "connected.png"))
    controls.click(536, header + 36)
    controls.move(590, 550)
    sleep(0.2)
    controls.screenshot().save(output / ("update-type-restored.png" if restart else "update-type.png"))
    controls.press("Escape")
    controls.close()


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-polled-") as temporary, ExitStack() as stack:
        directory = Path(temporary)
        endpoint = directory / "mpv.sock"
        media = create_media(directory, "polled.wav")
        script = json.dumps(
            {
                "actions": [
                    {"at": 0, "pos": 20},
                    {"at": 10000, "pos": 80},
                    {"at": 20000, "pos": 30},
                    {"at": 30000, "pos": 70},
                ]
            }
        )
        for suffix in AXES.values():
            media.with_name(f"{media.stem}{suffix}.funscript").write_text(script)
        config = directory / "config"
        serial = SerialProbe(config, args.output)
        stack.callback(serial.close)
        settings_file = config / "rustyfunplayer" / "settings.json"
        settings = json.loads(settings_file.read_text())
        settings.update(
            source_visible=True,
            mpv_endpoint=str(endpoint),
            mpv_auto_start=False,
            inverted_axes=["L0"],
            motion={
                axis: {"auto_home_enabled": False, "scale": 0.5 if axis == "L0" else 1.0} for axis in AXES
            },
        )
        settings["serial"].update(visible=True)
        settings_file.write_text(json.dumps(settings))
        runtime = directory / "runtime"
        runtime.mkdir(mode=0o700)
        env = dict(os.environ, XDG_CONFIG_HOME=str(config), XDG_RUNTIME_DIR=str(runtime))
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
        try:
            for restart in (False, True):
                label = "restart" if restart else "app"
                with ExitStack() as lifetime:
                    app = lifetime.enter_context(
                        process([str(args.binary)], env, args.output / f"{label}.log")
                    )
                    controls = Controls(set(), args.timeout)
                    lifetime.callback(controls.display.close)
                    try:
                        drive(controls, endpoint, serial, args.output, restart)
                        controls.wait(lambda app=app: app.poll() is not None, "polled desktop closed")
                        assert app.returncode == 0
                        saved = json.loads(settings_file.read_text())["serial"]
                        assert saved["update_mode"] == "polled"
                        assert saved["additional_polled_duration_ms"] == 25.0
                    finally:
                        if not controls.closed:
                            controls.screenshot().save(args.output / f"{label}-last-state.png")
                execute(endpoint, ["set_property", "time-pos", "0"])
        finally:
            serial.save()
    print("PASS native polled serial with exact six-axis targets, scaled timing, and restart")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=lambda path: Path(path).resolve())
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--timeout", default=45.0, type=float)
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)
    exercise(options)
