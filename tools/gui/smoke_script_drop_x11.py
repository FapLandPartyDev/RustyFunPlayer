#!/usr/bin/env python3
"""Drop several real files in one Xdnd operation and inspect native serial output."""

import argparse
import json
import os
import tempfile
from contextlib import ExitStack
from pathlib import Path

from mpv import execute, query
from serial_probe import SerialProbe
from smoke_shortcut_x11 import process
from smoke_vlc_x11 import create_media
from smoke_x11 import Controls, media_ready, wait_for_window_manager


def script(path, percent):
    path.write_text(json.dumps({"actions": [{"at": 0, "pos": percent}, {"at": 30_000, "pos": percent}]}))
    return path


def drive(controls, endpoint, serial, directory, output):
    wait = controls.wait
    wait(controls.painted, "native RustyFunPlayer window")
    wait(endpoint.exists, "real mpv IPC socket")
    wait(lambda: media_ready(endpoint), "real paused MPV media")
    execute(endpoint, ["set_property", "time-pos", "8.0000"])
    wait(lambda: 7 < query(endpoint, "time-pos") < 9, "paused peer at eight seconds")
    controls.window.configure(height=760)
    controls.display.sync()
    wait(lambda: controls.window.get_geometry().height == 760, "resized native viewport")
    wait(lambda: min(controls.screenshot().getpixel((500, 720))) > 225, "painted resized viewport")
    wait(controls.locate_strips, "initial compact source and axis strips")
    controls.click(25, 99)
    wait(controls.connected, "actual source connection")
    header = controls.output_y
    wait(lambda: serial.status(controls, header, False), "serial entry is disconnected")
    start = serial.count()
    controls.click(25, header + 36)
    wait(lambda: serial.status(controls, header, True), "serial output connected")
    wait(lambda: serial.has_codes(start, {"L0": 5000, "L1": 5000, "L2": 5000, "R0": 5000}), "idle axes")

    plain = script(directory / "batch.funscript", 20)
    sway = script(directory / "batch.sway.funscript", 80)
    twist = script(directory / "batch.twist.funscript", 35)
    unavailable = script(directory / "unavailable.vib.funscript", 99)
    empty = directory / "unavailable-axis.funscript"
    empty.write_text(json.dumps({"axes": [{"id": "V0", "actions": [{"at": 0, "pos": 99}]}]}))
    broken = directory / "broken.twist.funscript"
    broken.write_text("{malformed")
    expected = {"L0": 5000, "L1": 3200, "L2": 6799, "R0": 4100}
    start = serial.count()
    controls.drop_files([unavailable, empty, plain, sway, broken, twist], 79, controls.axis_y)
    wait(lambda: serial.has_codes(start, expected), "one drop applied fallback and both explicit axes")
    controls.screenshot().save(output / "multiple-script-drop.png")

    one = script(directory / "single.sway.funscript", 65)
    start = serial.count()
    controls.drop_files([directory / "ignored.FUNSCRIPT", one], 33, controls.axis_y)
    wait(
        lambda: serial.has_codes(start, {**expected, "L0": 5899}),
        "single supported file filled the clicked axis and preserved the other three",
    )
    controls.screenshot().save(output / "single-script-drop.png")


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-script-drop-") as temporary, ExitStack() as stack:
        directory = Path(temporary)
        scripts = directory / "manual"
        scripts.mkdir()
        media = create_media(directory, "script drop fixture.wav")
        media.with_suffix(".funscript").unlink()
        endpoint = directory / "mpv.sock"
        config = directory / "config"
        runtime = directory / "runtime"
        runtime.mkdir(mode=0o700)
        serial = SerialProbe(config, args.output)
        stack.callback(serial.close)
        settings_file = config / "rustyfunplayer/settings.json"
        settings = json.loads(settings_file.read_text())
        settings.update(
            mpv_endpoint=str(endpoint),
            mpv_auto_start=False,
            source_visible=True,
            motion={axis: {"auto_home_enabled": False} for axis in ("L0", "L1", "L2", "R0")},
        )
        settings["serial"].update(visible=True, dirty_only=False)
        settings_file.write_text(json.dumps(settings))
        environment = dict(os.environ, XDG_CONFIG_HOME=str(config), XDG_RUNTIME_DIR=str(runtime))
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
        app = stack.enter_context(process([str(args.binary)], environment, args.output / "app.log"))
        controls = Controls(set(), args.timeout)
        stack.callback(controls.display.close)
        try:
            drive(controls, endpoint, serial, scripts, args.output)
            controls.close()
            controls.wait(lambda: app.poll() is not None, "normal desktop shutdown")
            assert app.returncode == 0
            controls.wait(lambda: serial.closed_sessions == 1, "serial output closed")
        finally:
            if not controls.closed:
                controls.screenshot().save(args.output / "last-state.png")
            serial.save()
    print("PASS native GPUI multi-file Xdnd → axis assignment → real mpv and serial TCode")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=lambda path: Path(path).resolve())
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--timeout", type=float, default=35.0)
    arguments = parser.parse_args()
    arguments.output.mkdir(parents=True, exist_ok=True)
    exercise(arguments)
