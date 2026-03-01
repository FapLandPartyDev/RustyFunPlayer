#!/usr/bin/env python3
"""Run the author's unchanged C# and companion XAML in the native GPUI desktop."""

import argparse
import hashlib
import json
import os
import tempfile
import time
from contextlib import ExitStack
from pathlib import Path

from mpv import WireCapture, execute, query
from serial_probe import SerialProbe
from smoke_shortcut_x11 import process
from smoke_x11 import Controls

FIXTURE = {
    "ViewPlugin.cs": "fa6b31898e0cea8d7cdd4c61572bdcb0e7930d707c34341d7d8e7ecfc0efdf26",
    "ViewPlugin.xaml": "94dfab4c1ca4c5f1dabd9a83a667e97c547fb46d041e49c7dcd3c5f536dfe336",
}
DISCONNECTED = (240, 0, 24)
PENDING = (214, 129, 11)
CONNECTED = (0, 140, 26)


def status(controls, expected):
    return status_in(controls.screenshot(), expected)


def status_in(image, expected):
    band = image.crop((12, 59, 108, 80))
    return any(color == expected for _, color in band.getcolors(band.width * band.height))


def recompile(controls):
    controls.open_plugins()

    def running_row():
        image = controls.screenshot()
        return next(
            (y for y in range(280, 650) if any(image.getpixel((x, y)) == CONNECTED for x in range(95, 150))),
            None,
        )

    row = controls.wait(running_row, "view appears in the separate Plugins dialog")
    controls.click(482, row + 5)
    controls.press("Escape")
    controls.wait(lambda: status(controls, DISCONNECTED), "manual compile created a fresh disconnected view")


def view_controls(controls, endpoint, capture, serial, script, output, allow_coalescing):
    wait = controls.wait
    coalesced = []

    def transition(intermediate, final, label):
        def next_paint():
            image = controls.screenshot()
            if status_in(image, intermediate) or (allow_coalescing and status_in(image, final)):
                return (image,)
            return None

        (image,) = wait(next_paint, f"managed {label} style")
        if status_in(image, intermediate):
            image.save(output / f"view-{label.lower()}.png")
        else:
            coalesced.append(label)
        wait(lambda: status(controls, final), f"steady state after {label}")

    wait(controls.painted, "painted native app")
    controls.window.configure(height=920)
    controls.display.sync()
    wait(lambda: controls.window.get_geometry().height == 920, "viewport for serial and view")
    wait(lambda: status(controls, DISCONNECTED), "view loaded in the real desktop")
    controls.screenshot().save(output / "view-collapsed.png")
    controls.click(25, 195)
    wait(lambda: len(capture.frames()) >= 5, "native mpv subscriptions under plugin view")
    wait(controls.locate_strips, "settled resized GPUI layout")
    serial_header = controls.output_y
    wait(lambda: serial.status(controls, serial_header, False), "visible disconnected serial")
    controls.click(25, serial_header + 36)
    wait(lambda: serial.status(controls, serial_header, True), "painted serial connection")
    wait(lambda: serial.count() > 0, "first genuine PTY frame")
    controls.drop_files([script], 200, controls.axis_y + 36)
    execute(endpoint, ["set_property", "time-pos", "5.0000"])
    execute(endpoint, ["set_property", "pause", "no"])
    wait(lambda: serial.has_codes(0, {"L0": 3200}), "real mpv script value on L0")

    before = controls.screenshot()
    controls.click(572, 100)
    wait(lambda: controls.changed_region(before, (180, 130, 420, 184)), "XAML body expanded")
    controls.screenshot().save(output / "view-expanded.png")
    start = serial.count()
    controls.click(26, 100)
    transition(PENDING, CONNECTED, "Connecting")
    wait(lambda: serial.has_codes(start, {"L0": 3200, "L1": 3200}), "unchanged plugin copies low axis value")
    low = controls.screenshot()
    low.save(output / "view-low-axis.png")

    start = serial.count()
    execute(endpoint, ["set_property", "time-pos", "20.0000"])
    wait(lambda: serial.has_codes(start, {"L0": 6799, "L1": 6799}), "unchanged plugin copies high axis value")
    wait(lambda: controls.changed_region(low, (220, 167, 380, 200)), "bound XAML value text changes")
    controls.screenshot().save(output / "view-high-axis.png")

    controls.click(26, 100)
    transition(PENDING, DISCONNECTED, "Disconnecting")
    controls.screenshot().save(output / "view-disconnected.png")
    start = serial.count()
    execute(endpoint, ["set_property", "time-pos", "5.0000"])
    wait(lambda: serial.has_codes(start, {"L0": 3200}), "source moves after disconnect")
    time.sleep(0.3)
    assert not serial.has_codes(start, {"L1": 3200}), "Disconnected view still moved L1"
    (output / "coalesced-styles.json").write_text(json.dumps(coalesced) + "\n")


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-native-view-") as temporary, ExitStack() as stack:
        directory = Path(temporary)
        configuration = directory / "config"
        serial = SerialProbe(configuration, args.output, args.serial_max_bytes)
        stack.callback(serial.close)
        settings_path = configuration / "rustyfunplayer/settings.json"
        settings = json.loads(settings_path.read_text())
        endpoint = directory / "mpv.sock"
        gui_endpoint = directory / "gui.sock"
        settings.update(source_visible=True, mpv_endpoint=str(gui_endpoint), mpv_auto_start=False)
        settings["serial"].update(visible=True, dirty_only=False)
        settings_path.write_text(json.dumps(settings))
        plugins = settings_path.parent / "Plugins"
        plugins.mkdir()
        for name, checksum in FIXTURE.items():
            contents = (args.fixture / name).read_bytes()
            assert hashlib.sha256(contents).hexdigest() == checksum, f"Recorded author source changed: {name}"
            (plugins / name).write_bytes(contents)
        runtime = directory / "runtime"
        runtime.mkdir(mode=0o700)
        environment = dict(os.environ, XDG_RUNTIME_DIR=str(runtime), XDG_CONFIG_HOME=str(configuration))
        media = directory / "view.y4m"
        frame = bytes([16]) * 256 + bytes([128]) * 128
        media.write_bytes(b"YUV4MPEG2 W16 H16 F10:1 Ip A1:1 C420jpeg\n" + (b"FRAME\n" + frame) * 300)
        script = directory / "manual.funscript"
        script.write_text(
            json.dumps(
                {
                    "actions": [
                        {"at": 0, "pos": 20},
                        {"at": 10_000, "pos": 20},
                        {"at": 15_000, "pos": 80},
                        {"at": 30_000, "pos": 80},
                    ]
                }
            )
        )
        stack.enter_context(process(["openbox", "--sm-disable"], environment, args.output / "openbox.log"))
        stack.enter_context(
            process(
                [
                    "mpv",
                    "--no-config",
                    "--idle=yes",
                    "--ao=null",
                    "--vo=null",
                    "--pause",
                    "--speed=0.01",
                    f"--input-ipc-server={endpoint}",
                    str(media),
                ],
                environment,
                args.output / "mpv.log",
            )
        )
        capture = WireCapture(gui_endpoint, endpoint)
        stack.callback(capture.close)
        app = stack.enter_context(process([str(args.binary)], environment, args.output / "app.log"))
        controls = Controls(set(), args.timeout)
        stack.callback(controls.display.close)
        wait = controls.wait
        wait(endpoint.exists, "real mpv IPC ready")
        wait(lambda: query(endpoint, "time-pos") is not None, "mpv first frame")
        try:
            view_controls(
                controls, endpoint, capture, serial, script, args.output, args.allow_transient_coalescing
            )
            controls.click(26, 100)
            wait(lambda: status(controls, CONNECTED), "managed view reconnects")
            recompile(controls)
            controls.screenshot().save(args.output / "view-reloaded.png")
            controls.close()
            wait(lambda: app.poll() is not None, "normal native app close")
            assert app.returncode == 0
            wait(lambda: serial.closed_sessions == 1, "joined serial worker")
            print("PASS unchanged C# companion XAML → native GPUI → real mpv and exact serial motion")
        finally:
            if not controls.closed:
                controls.screenshot().save(args.output / "view-last.png")
            serial.save()
            (args.output / "mpv-wire.log").write_bytes(capture.raw_bytes())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=lambda name: Path(name).resolve(), required=True)
    parser.add_argument("--fixture", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=30)
    parser.add_argument("--serial-max-bytes", type=int, default=4_000_000)
    parser.add_argument(
        "--allow-transient-coalescing",
        action="store_true",
        help="record skipped transient paints while verifying steady states and motion",
    )
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    exercise(args)
