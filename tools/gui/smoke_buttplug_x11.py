#!/usr/bin/env python3
"""Drive real mpv into a native Intiface Engine and its TCode device peer."""

import argparse
import json
import os
import re
import tempfile
import time
from contextlib import ExitStack
from pathlib import Path

from mpv import execute, query
from serial_probe import SerialProbe
from smoke_shortcut_x11 import process
from smoke_vlc_x11 import create_media
from smoke_x11 import Controls, wait_for_window_manager


def positions(wire, start=0):
    if not wire.is_file():
        return []
    result = []
    for line in wire.read_text().splitlines()[start:]:
        packet = json.loads(line)
        parsed = re.fullmatch(r"L0(\d{3})I(\d+)\n", packet["wire"])
        assert parsed, packet["wire"]
        result.append(tuple(map(int, parsed.groups())))
    return result


def motor_packets(wire, start=0):
    if not wire.is_file():
        return []
    packets = [bytes.fromhex(json.loads(line)["hex"]) for line in wire.read_text().splitlines()[start:]]
    for packet in packets:
        assert packet[-1] == 0xEC
        if packet[0] in (0xF0, 0xA0):
            assert packet[1:-1] == bytes(4)
        else:
            assert len(packet) == 17 and packet[0] in (0xFF, 0xAF)
            assert sum(packet[1:-2]) % 256 == packet[-2]
    return packets


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-intiface-") as temp, ExitStack() as stack:
        directory = Path(temp)
        config = directory / "config"
        settings = config / "rustyfunplayer/settings.json"
        settings.parent.mkdir(parents=True)
        endpoint = directory / "mpv.sock"
        media = create_media(directory, "Intiface test.wav", 30)
        mapping = {
            "device_name": "TCode v0.3 (Single Linear Axis)",
            "destination": {"device_index": 0, "actuator": {"index": 0, "kind": "linear"}},
            "mode": "polled" if args.polled else "fixed",
            "axis": "L0",
        }
        mappings = [mapping]
        if args.persistent:
            mappings = [
                {
                    **mapping,
                    "device_name": "Motorbunny Device",
                    "destination": {"device_index": 0, "actuator": {"index": 0, "kind": kind}},
                }
                for kind in ({"scalar": "Vibrate"}, "rotate")
            ]
        settings.write_text(
            json.dumps(
                {
                    "selected_source": "mpv",
                    "source_visible": True,
                    "mpv_auto_start": False,
                    "mpv_endpoint": str(endpoint),
                    "selected_output": "buttplug",
                    "auto_skip": {"enabled": False},
                    "motion": {"L0": {"auto_home_enabled": False}},
                    "sync": {"duration": 0.5, "ignored_reasons": ["Media::Event::Seek"]},
                    "buttplug": {
                        "visible": True,
                        "expanded": True,
                        "map_expanded": True,
                        "endpoint": os.environ["RFP_INTIFACE_ENDPOINT"],
                        "axes": {"L0": {"minimum": 0.2, "maximum": 0.8}},
                        "mappings": [] if args.configure else mappings,
                    },
                }
            )
        )
        runtime = directory / "runtime"
        runtime.mkdir(mode=0o700)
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
                    "--keep-open",
                    f"--input-ipc-server={endpoint}",
                    str(media),
                ],
                environment,
                args.output / "mpv.log",
            )
        )

        def launch(name):
            app = stack.enter_context(process([str(args.binary)], environment, args.output / f"{name}.log"))
            ui = Controls(set(), args.timeout)
            stack.callback(ui.display.close)
            return app, ui

        def connect(ui):
            ui.wait(ui.painted, "native desktop painted")
            ui.wait(lambda: endpoint.is_socket() and query(endpoint, "duration") == 30.0, "real mpv ready")
            ui.click(26, 97)
            ui.wait(ui.connected, "mpv source connected")
            ui.wait(lambda: ui.locate_strips() and SerialProbe.status(ui, ui.output_y, False), "Buttplug tab")
            ui.move(27, ui.output_y + 36)
            ui.pointer_button(True)
            ui.pointer_button(False)
            ui.wait(lambda: SerialProbe.status(ui, ui.output_y, True), "Buttplug tab connected")

        def close(app, ui):
            ui.close()
            ui.wait(lambda: app.poll() is not None, "application exits normally")
            assert app.returncode == 0

        def frames(start=0):
            return (motor_packets if args.persistent else positions)(args.wire, start)

        def motion(start, after_seek, exact=False):
            packets = frames(start)
            if args.persistent:
                angle = 0x2A if after_seek else 0x29
                speed = 173 if after_seek else 82
                return any(
                    packet[0] == 0xAF and packet[1] == angle and 85 <= packet[2] <= 98 for packet in packets
                ) and any(packet[0] == 0xFF and abs(packet[1] - speed) <= 3 for packet in packets)
            if exact:
                return any(value == 679 for value, _ in packets)
            code = 679 if after_seek else 319
            return any(abs(value - code) <= 5 for value, _ in packets)

        def assert_stopped(ui, start):
            if not args.persistent:
                return

            def stopped():
                packets = frames(start)
                # Intiface sends distinct zero packets for vibration and rotation.
                return len(packets) >= 2 and {packet[0] for packet in packets[-2:]} == {0xF0, 0xA0}

            ui.wait(stopped, "real Intiface peer stops both configured persistent outputs")

        def move_mpv(ui, seconds):
            execute(endpoint, ["set_property", "time-pos", seconds])
            ui.wait(lambda: abs(query(endpoint, "time-pos") - seconds) < 0.05, "fresh position in real mpv")

        def stroke_enabled(ui, y):
            colors = ui.screenshot().crop((32, y - 5, 47, y + 6)).getcolors(165)
            return sum(count for count, color in colors if color == (113, 135, 146)) >= 30

        def toggle_stroke(ui, y, enabled):
            ui.move(250, y)
            ui.wait(lambda: stroke_enabled(ui, y) != enabled, "settled stroke state before toggling")
            before = ui.screenshot()
            ui.move(40, y)
            ui.wait(
                lambda: ui.changed_region(before, (28, y - 6, 53, y + 7)),
                "native stroke toggle hover",
            )
            ui.pointer_button(True)
            ui.pointer_button(False)
            ui.move(250, y)

            # Leaving the hover also removes enabled ink, so a disabled look
            # counts only once the toggle stopped repainting.
            def settled():
                ui.wait_for_stable_region((28, y - 6, 53, y + 7), "stroke toggle repaint")
                return stroke_enabled(ui, y) == enabled

            ui.wait(settled, "painted stroke enabled state")

        def disable_stroke(ui):
            picture = ui.screenshot()
            rows = [
                y
                for y in range(ui.output_y + 79, ui.output_y + 190)
                if sum(picture.getpixel((x, y)) == (113, 135, 146) for x in range(32, 47)) >= 8
            ]
            assert len(rows) >= 6, "painted L0 range and enable button"
            y = rows[0] + 6
            toggle_stroke(ui, y, False)
            return y

        def configure(ui):
            y = ui.window.get_geometry().height - 60

            def choose(x, items, item):
                before = ui.screenshot()
                button = (max(20, x - 25), y - 9, x + 25, y + 9)
                ui.move(x, y)
                ui.wait(
                    lambda: ui.changed_region(before, button),
                    "native device-map selector hover",
                )
                hovered = ui.screenshot()
                ui.pointer_button(True)
                ui.pointer_button(False)

                # Popup rows are 23 logical pixels high. The full popup
                # moves up when displaying every row would overflow the window.
                height = hovered.height
                first = min(y + 26, height - 22 - 23 * (items - 1))
                selected = first + 23 * (item - 1)

                def item_painted():
                    current = ui.screenshot()
                    return (
                        sum(
                            max(current.getpixel((column, line))) < 125
                            and max(hovered.getpixel((column, line))) > 147
                            for column in range(max(12, x - 55), x + 62)
                            for line in range(selected - 6, selected + 6)
                        )
                        >= 6
                    )

                ui.wait(item_painted, "intended native device-map menu row painted")
                ui.screenshot().save(args.output / f"device-map-menu-{x}.png")
                painted = ui.screenshot()
                ui.move(x, selected)
                ui.wait(
                    lambda: ui.changed_region(painted, (x - 9, selected - 9, x + 20, selected + 9)),
                    "intended device-map row hovered",
                )
                ui.pointer_button(True)
                ui.pointer_button(False)
                ui.wait(
                    lambda: not item_painted(),
                    "native device-map popup closed after selection",
                )
                ui.move(560, 499)

            for x, items, item in ((70, 6, 1), (192, 1, 1), (361, 2, 2), (459, 1, 1)):
                choose(x, items, item)
            ui.screenshot().save(args.output / "configured-device.png")
            ui.click(514, y)

        app, ui = launch("app")
        restored = None
        try:
            connect(ui)
            if args.configure:
                configure(ui)
            if args.polled:
                move_mpv(ui, 2)
            # Fixed updates suppress changes below 0.005 after the connection
            # ramp. Intiface encodes on 0..999, so the final accepted target
            # can sit within five device steps of the nominal plateau.
            ui.wait(lambda: motion(0, False), "initial target after the connection ramp")
            ui.screenshot().save(args.output / "buttplug-connected.png")
            # connect() located the timeline. Scanning again can fail once the
            # Polled seek puts the playhead on a sampled column.
            start = len(frames())
            ui.move(396, ui.heatmap_y)
            before = ui.screenshot()
            ui.move(403, ui.heatmap_y)
            y = ui.heatmap_y
            ui.wait(lambda: ui.changed_region(before, (345, y - 100, 460, y - 14)), "painted heatmap cursor")
            previous_click = 0.0

            def seek_with_gui():
                nonlocal previous_click
                if 19.5 <= query(endpoint, "time-pos") <= 20.5:
                    return True
                now = time.monotonic()
                if now - previous_click >= 0.8:
                    ui.pointer_button(True)
                    ui.pointer_button(False)
                    previous_click = now
                return False

            ui.wait(seek_with_gui, "GUI seek in real mpv")
            ui.wait(
                lambda: motion(start, True, exact=True),
                "mapped output after seek",
            )
            ui.screenshot().save(args.output / "buttplug-after-seek.png")
            if args.polled:
                # A segment joined part way moves in its remaining time: the
                # GUI seek lands within 19.5-20.5 s of the 15-30 s segment.
                assert any(value == 679 and 9_400 <= duration <= 10_600 for value, duration in frames(start))
                y = disable_stroke(ui)
                start = len(frames())
                move_mpv(ui, 3)
                # Two complete source polls while the axis is disabled.

                time.sleep(1.2)
                assert len(frames()) == start, "disabled polled axis still emitted motion"
                toggle_stroke(ui, y, True)
                time.sleep(0.55)
                assert len(frames()) == start, "enabling replayed a stale polled event"
                move_mpv(ui, 12)
                # 12 s is three seconds before the end of the 10-15 s segment.
                ui.wait(
                    lambda: any(
                        value == 679 and 2_900 <= duration <= 3_100 for value, duration in frames(start)
                    ),
                    "fresh Polled motion after re-enabling L0",
                )
            start = len(frames())
            close(app, ui)
            assert_stopped(ui, start)
            persisted = json.loads(settings.read_text())["buttplug"]
            assert persisted["mappings"] == mappings
            assert persisted["axes"]["L0"] == {"enabled": True, "minimum": 0.2, "maximum": 0.8}
            (args.output / "saved-buttplug.json").write_text(json.dumps(persisted, indent=2) + "\n")
            start = len(frames())
            reopened, restored = launch("reopened")
            connect(restored)
            if args.polled:
                move_mpv(restored, 21)
            restored.wait(
                lambda: motion(start, True),
                "restored device mapping drives the current mpv position",
            )
            restored.screenshot().save(args.output / "buttplug-reopened.png")
            start = len(frames())
            close(reopened, restored)
            assert_stopped(restored, start)
            if not args.persistent and not args.polled:
                assert all(
                    200 <= position <= 799 and 16 <= duration <= 200 for position, duration in frames()
                )
        finally:
            if not ui.closed:
                ui.screenshot().save(args.output / "last.png")
            if restored is not None and not restored.closed:
                restored.screenshot().save(args.output / "reopened-last.png")
    print("PASS native Intiface, real mpv, configured limits and restored device mapping")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=lambda path: Path(path).resolve())
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--timeout", type=float, default=45)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--configure", action="store_true")
    mode.add_argument("--persistent", action="store_true")
    mode.add_argument("--polled", action="store_true")
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)
    options.wire = options.output / "hardware.jsonl"
    exercise(options)
