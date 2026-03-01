#!/usr/bin/env python3
"""Exercise negotiated TCode v0.4 motion with real mpv and a serial peer."""

import argparse
import json
import os
import re
import tempfile
from contextlib import ExitStack
from pathlib import Path

from mpv import WireCapture, query
from serial_probe import SerialProbe
from smoke_shortcut_x11 import process
from smoke_vlc_x11 import create_media
from smoke_websocket_x11 import prepare_view
from smoke_x11 import Controls, media_ready, wait_for_window_manager

FIRMWARE = {"v04": "TCode v0.4", "v03": "TCode v0.3", "silent": ""}
COMMAND = re.compile(r"L0(\d{4})I2050(?:G(-?\d+))?\n")
TARGETS = ["4220", "5419", "6199", "5239", "4580", "3620"]


def commands(serial):
    serial.count()
    with serial.lock:
        return [packet["data"] for packet in serial.frames]


def drive(controls, endpoint, serial, cubic, output):
    header = prepare_view(controls)
    wait = controls.wait
    wait(lambda: media_ready(endpoint), "real mpv ready")
    popup = (278, header + 65, 540, header + 175)
    before = controls.screenshot()
    controls.click(536, header + 36)
    wait(lambda: controls.changed_region(before, popup), "Serial settings opened")
    unchecked = controls.screenshot()
    controls.click(310, header + 166)
    wait(
        lambda: controls.changed_region(unchecked, (301, header + 155, 320, header + 173)),
        "cubic checkbox checked",
    )
    controls.screenshot().save(output / "serial-update-settings.png")
    controls.press("Escape")
    controls.move(588, 500)
    wait(lambda: not controls.changed_region(before, popup), "Serial settings closed")
    controls.click(25, header + 36)
    wait(lambda: SerialProbe.status(controls, header, True), "serial connected")
    wait(lambda: commands(serial) == ["D1\n"], "exact version query on the serial wire")
    controls.click(25, 99)
    wait(controls.connected, "real mpv connected")
    wait(lambda: len(commands(serial)) >= 2, "first media segment on the serial wire")
    controls.click(controls.play_x, controls.play_y)
    wait(lambda: query(endpoint, "pause") is False, "real mpv playing")
    wait(lambda: len(commands(serial)) >= 7, "playing through the final scripted segment")
    controls.click(controls.play_x, controls.play_y)
    wait(lambda: query(endpoint, "pause") is True, "real mpv paused")
    controls.screenshot().save(output / "playback.png")
    controls.close()

    frames = commands(serial)
    assert frames.count("D1\n") == 1, frames
    parsed = [COMMAND.fullmatch(frame) for frame in frames[1:]]
    assert all(parsed), frames
    assert [match[1] for match in parsed] == TARGETS, frames
    assert parsed[0][2] is None, "the first ramp starts with an unknown device position and velocity"
    gradients = [int(match[2]) for match in parsed if match[2] is not None]
    if cubic:
        assert gradients and min(gradients) < 0 < max(gradients) and 0 in gradients, frames
        assert parsed[-1][2] == "0", "final script segment must stop without an arrival velocity"
    else:
        assert not gradients, frames


def verify_source_timing(wire, serial, output):
    observations = [
        (event["time"], float(event["data"]["data"]))
        for event in wire.timeline_records()
        if event["direction"] == "from_mpv"
        and event["data"].get("name") == "time-pos"
        and event["data"].get("data") is not None
    ]
    with serial.lock:
        movements = serial.frames[1:]
    witnessed = []
    position = None
    index = 0
    for segment, command in enumerate(movements):
        while index < len(observations) and observations[index][0] <= command["time"]:
            position = observations[index][1]
            index += 1
        start = segment * 2
        assert position is not None and start <= position < start + 2, (position, start, command)
        witnessed.append({"source_position": position, "segment_start": start, "command": command["data"]})
    (output / "source-alignment.json").write_text(json.dumps(witnessed, indent=2) + "\n")


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-cubic-") as temporary, ExitStack() as stack:
        directory = Path(temporary)
        endpoint = directory / "mpv.sock"
        proxy = directory / "trace.sock"
        media = create_media(directory, "cubic.wav")
        values = (25, 37, 57, 70, 54, 43, 27)
        media.with_suffix(".funscript").write_text(
            json.dumps({"actions": [{"at": tick * 2000, "pos": value} for tick, value in enumerate(values)]})
        )
        config = directory / "config"
        serial = SerialProbe(config, args.output, firmware=FIRMWARE[args.firmware])
        stack.callback(serial.close)
        settings_file = config / "rustyfunplayer" / "settings.json"
        settings = json.loads(settings_file.read_text())
        settings.update(
            source_visible=True,
            mpv_endpoint=str(proxy),
            mpv_auto_start=False,
            motion={
                axis: {"auto_home_enabled": False, "interpolation": args.interpolation}
                for axis in settings["serial"]["axes"]
            },
        )
        serial_settings = settings["serial"]
        serial_settings.update(
            visible=True,
            update_mode="polled",
            cubic_moves=False,
            additional_polled_duration_ms=50.0,
        )
        for axis, bound in serial_settings["axes"].items():
            bound["enabled"] = axis == "L0"
        settings_file.write_text(json.dumps(settings))
        runtime = directory / "runtime"
        runtime.mkdir(mode=0o700)
        environment = dict(os.environ, XDG_CONFIG_HOME=str(config), XDG_RUNTIME_DIR=str(runtime))
        stack.enter_context(process(["openbox", "--sm-disable"], environment, args.output / "wm.log"))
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
        wire = WireCapture(proxy, endpoint, record_timeline=True)
        stack.callback(wire.save_timeline, args.output / "mpv-timeline.jsonl")
        stack.callback(wire.close)
        app = stack.enter_context(process([str(args.binary)], environment, args.output / "app.log"))
        controls = Controls(set(), args.timeout)
        stack.callback(controls.display.close)
        try:
            cubic = args.firmware == "v04" and args.interpolation != "step"
            drive(controls, endpoint, serial, cubic, args.output)
            controls.wait(lambda: app.poll() is not None, "desktop closed while serial connected")
            assert app.returncode == 0
            saved = json.loads(settings_file.read_text())["serial"]
            assert saved["cubic_moves"] and saved["update_mode"] == "polled"
            verify_source_timing(wire, serial, args.output)
        finally:
            if not controls.closed:
                controls.screenshot().save(args.output / "last-state.png")
            serial.save()
    print(f"PASS native Serial {args.firmware}/{args.interpolation} negotiation and motion")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=lambda path: Path(path).resolve())
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--firmware", choices=FIRMWARE, default="v04")
    parser.add_argument("--interpolation", choices=("pchip", "makima", "step"), default="pchip")
    parser.add_argument("--timeout", type=float, default=40.0)
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)
    exercise(options)
