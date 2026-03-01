#!/usr/bin/env python3
"""Exercise the native UDP output with real mpv and a kernel datagram socket."""

import argparse
import json
import os
import re
import socket
import tempfile
import time
from contextlib import ExitStack
from pathlib import Path

from mpv import execute
from serial_probe import SerialProbe, add_output
from smoke_shortcut_x11 import process
from smoke_x11 import Controls, media_ready

COMMAND = re.compile(r"([LR][012])(\d{4})(?:I(\d+))?")


class Datagrams:
    def __init__(self, receiver):
        self.receiver = receiver
        self.receiver.setblocking(False)
        self.frames = []

    def drain(self):
        while True:
            try:
                packet, _ = self.receiver.recvfrom(65535)
            except BlockingIOError:
                return len(self.frames)
            payload = packet.decode("ascii")
            assert payload.endswith("\n") and payload.count("\n") == 1
            commands = [COMMAND.fullmatch(command) for command in payload[:-1].split(" ")]
            assert all(commands), f"Unexpected UDP packet: {payload!r}"
            axes = {match[1]: int(match[2]) for match in commands}
            assert len(axes) == len(commands), f"Duplicate axis: {payload!r}"
            durations = {match[3] for match in commands}
            assert len(durations) == 1, f"Inconsistent fixed-update durations: {payload!r}"
            (duration,) = durations
            assert 2000 <= axes["L0"] <= 7999, f"Stroke exceeded its configured range: {payload!r}"
            assert len(self.frames) < 100_000, "UDP capture exceeded its frame budget"
            self.frames.append(
                (
                    axes,
                    None if duration is None else int(duration),
                    {"time": time.monotonic(), "data": payload},
                )
            )

    def has(self, after, axes):
        self.drain()
        return any(
            all(frame.get(axis) == value for axis, value in axes.items())
            for frame, _, _ in self.frames[after:]
        )

    def has_duration(self, after, expected):
        self.drain()
        return (
            sum(axes["L0"] == 6799 and expected(duration) for axes, duration, _ in self.frames[after:]) >= 3
        )

    def save(self, output):
        self.drain()
        (output / "udp-wire.jsonl").write_text(
            "".join(json.dumps(frame) + "\n" for _, _, frame in self.frames)
        )


def edit_duration(controls, header, capture, output):
    wait = controls.wait
    controls.click(535, header + 36)

    def published_timing_menu():
        # The expanded settings beneath the popup also have gray range sliders.
        # Require the popup's dark Update type text before finding its switches.
        band = controls.screenshot().crop((342, header + 79, 460, header + 95))
        return sum(count for count, color in band.getcolors(2048) if max(color) < 110) > 12

    wait(published_timing_menu, "painted UDP timing popup")

    def offload_thumb():
        image = controls.screenshot()
        rows = [
            y
            for y in range(header + 171, header + 193)
            if sum(image.getpixel((x, y)) == (113, 135, 146) for x in range(469, 503)) >= 7
        ]
        return rows[len(rows) // 2] if rows else None

    offload_y = wait(offload_thumb, "painted Offload elapsed time switch")
    controls.screenshot().save(output / "udp-timing-settings.png")
    controls.click(486, offload_y)
    start = capture.drain()
    wait(
        lambda: capture.has_duration(start, lambda duration: duration is not None),
        "UDP frames carry intervals",
    )
    duration_y = offload_y + 46
    controls.click(510, duration_y)
    wait(
        lambda: any(
            color == (37, 99, 235)
            for _, color in controls.screenshot()
            .crop((469, duration_y - 8, 565, duration_y + 8))
            .getcolors(1600)
        ),
        "additional duration editor focused",
    )
    controls.replace_text("24.375")
    controls.press("Return")
    start = capture.drain()
    wait(
        lambda: capture.has_duration(start, lambda duration: duration is not None and 25 <= duration < 1000),
        "UDP frame duration includes the configured stretch",
    )
    controls.screenshot().save(output / "udp-timing-stretched.png")
    controls.replace_text("NaN")
    controls.press("Return")
    start = capture.drain()
    wait(
        lambda: capture.has_duration(start, lambda duration: duration is not None and 25 <= duration < 1000),
        "invalid edit preserves the live stretch",
    )
    controls.click(486, offload_y)
    start = capture.drain()
    wait(
        lambda: capture.has_duration(start, lambda duration: duration is None),
        "Offload removes intervals again",
    )
    controls.press("Escape")


def drive(controls, endpoint, capture, script, output, port, *, automatic):
    wait = controls.wait
    wait(controls.painted, "painted native application")
    wait(lambda: media_ready(endpoint), "paused real mpv with its first frame")
    controls.click(25, 99)
    wait(controls.connected, "connected real mpv")
    controls.window.configure(height=920)
    controls.display.sync()
    wait(lambda: controls.window.get_geometry().height == 920, "UDP settings viewport")
    wait(controls.locate_strips, "painted playback layout")
    header = controls.output_y

    add_output(controls, header, "UDP", output / "udp-menu.png")
    wait(lambda: SerialProbe.status(controls, header, False), "visible disconnected UDP tab")
    before = controls.screenshot()
    controls.click(577, header + 36)
    wait(
        lambda: controls.changed_region(before, (20, header + 64, 275, header + 100)), "expanded UDP settings"
    )
    controls.screenshot().save(output / "udp-expanded.png")
    for x, border, value in [(145, 95, "localhost"), (269, 254, str(port))]:
        controls.click(x, header + 84)
        controls.replace_text(value, focus_point=(border, header + 84))
    controls.press("Tab")
    wait(
        lambda: controls.screenshot().getpixel((254, header + 84)) != (37, 99, 235),
        "UDP port editor committed",
    )

    before = controls.screenshot()
    controls.move(25, header + 36)
    wait(
        lambda: controls.changed_region(before, (15, header + 23, 38, header + 50)),
        "painted UDP Connect hover",
    )
    controls.click(64 if automatic else 25, header + 36)
    wait(lambda: SerialProbe.status(controls, header, True), "connected UDP status")
    wait(lambda: capture.drain() > 0, "first complete UDP datagram")
    assert len(capture.frames[0][0]) == 6, "First frame omitted a configured axis"
    controls.screenshot().save(output / "udp-connected.png")

    controls.drop_files([script], 200, controls.axis_y + 36)
    execute(endpoint, ["set_property", "time-pos", "5.0000"])
    execute(endpoint, ["set_property", "pause", "no"])
    wait(lambda: capture.has(0, {"L0": 3200}), "exact low TCode from real playback")
    start = capture.drain()
    execute(endpoint, ["set_property", "time-pos", "20.0000"])
    wait(lambda: capture.has(start, {"L0": 6799}), "exact high TCode from real playback")

    start = capture.drain()
    controls.click(224, header + 168)
    wait(
        lambda: capture.has(start, {"L0": 6799, "R1": None}),
        "disabled UDP axis omitted from subsequent datagrams",
    )
    controls.screenshot().save(output / "udp-axis-disabled.png")

    edit_duration(controls, header, capture, output)

    if automatic:
        controls.click(64, header + 36)
    controls.click(25, header + 36)
    wait(lambda: SerialProbe.status(controls, header, False), "disconnected UDP status")
    before = capture.drain()
    time.sleep(0.25)
    assert capture.drain() == before, "UDP output continued after disconnect"


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-udp-") as temporary, ExitStack() as stack:
        directory = Path(temporary)
        configuration = directory / "config"
        settings_path = configuration / "rustyfunplayer/settings.json"
        settings_path.parent.mkdir(parents=True)
        endpoint = directory / "mpv.sock"
        settings_path.write_text(
            json.dumps(
                {
                    "source_visible": True,
                    "mpv_endpoint": str(endpoint),
                    "mpv_auto_start": False,
                    "udp": {
                        "host": "127.0.0.1",
                        "dirty_only": False,
                        "offload_elapsed_time": True,
                        "axes": {"L0": {"minimum": 0.2, "maximum": 0.8}},
                    },
                }
            )
        )
        runtime = directory / "runtime"
        runtime.mkdir(mode=0o700)
        environment = dict(os.environ, XDG_RUNTIME_DIR=str(runtime), XDG_CONFIG_HOME=str(configuration))
        media = directory / "udp.y4m"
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
        receiver = stack.enter_context(socket.socket(socket.AF_INET, socket.SOCK_DGRAM))
        receiver.bind(("127.0.0.1", 0))
        port = receiver.getsockname()[1]
        capture = Datagrams(receiver)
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
        app = stack.enter_context(process([str(args.binary)], environment, args.output / "app.log"))
        controls = Controls(set(), args.timeout)
        stack.callback(controls.display.close)
        try:
            drive(controls, endpoint, capture, script, args.output, port, automatic=args.auto_connect)
            controls.close()
            controls.wait(lambda: app.poll() is not None, "normal native app close")
            assert app.returncode == 0
            settings = json.loads(settings_path.read_text())
            assert settings["selected_output"] == "udp" and settings["udp"]["visible"]
            assert settings["udp"]["host"] == "localhost" and settings["udp"]["port"] == port
            assert settings["udp"]["axes"]["R1"]["enabled"] is False
            assert settings["udp"]["additional_elapsed_ms"] == 24.375
            assert settings["udp"]["offload_elapsed_time"] is True
            assert settings["udp"]["auto_connect"] is False
            print("PASS native GPUI UDP → real mpv script → exact TCode datagrams and persisted target")
        finally:
            if not controls.closed:
                controls.screenshot().save(args.output / "udp-last.png")
            capture.save(args.output)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=lambda name: Path(name).resolve(), required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=30)
    parser.add_argument("--auto-connect", action="store_true")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    exercise(args)
