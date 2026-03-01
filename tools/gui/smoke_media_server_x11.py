#!/usr/bin/env python3
"""Drive an installed media server through the native GPUI source and Serial."""

import argparse
import json
import os
import tempfile
import time
from contextlib import ExitStack
from pathlib import Path

from serial_probe import SerialProbe
from smoke_shortcut_x11 import process
from smoke_x11 import Controls, wait_for_window_manager


def exercise(args):
    auth = json.loads((args.server / "fixture-auth.json").read_text())
    controls_log = args.server / "received-controls.jsonl"
    proxy = args.output / "api-proxy-port.txt"
    endpoint = f"http://127.0.0.1:{proxy.read_text().strip()}" if proxy.is_file() else auth["base"]

    def received():
        if not controls_log.exists():
            return []
        return [json.loads(row) for row in controls_log.read_text().splitlines()]

    with tempfile.TemporaryDirectory(prefix="rfp-server-gui-") as temporary, ExitStack() as stack:
        directory = Path(temporary)
        settings_file = directory / "rustyfunplayer" / "settings.json"
        serial = SerialProbe(directory, args.output)
        stack.callback(serial.close)
        settings = json.loads(settings_file.read_text())
        settings.update(
            selected_source=args.kind,
            source_visible=False,
            source_expanded=True,
            auto_skip={"enabled": False},
            sync={"duration": 0.5},
            motion={"L0": {"auto_home_enabled": False}},
        )
        settings[args.kind] = {"visible": True, "endpoint": endpoint}
        settings["serial"].update(visible=True, dirty_only=False)
        settings_file.write_text(json.dumps(settings))
        environment = dict(os.environ, XDG_CONFIG_HOME=str(directory))
        stack.enter_context(process(["openbox", "--sm-disable"], environment, args.output / "openbox.log"))
        wait_for_window_manager(args.timeout)
        player = stack.enter_context(process([str(args.binary)], environment, args.output / "app.log"))
        controls = Controls(set(), args.timeout)
        stack.callback(controls.display.close)
        wait = controls.wait
        reopened = None

        def connect_source(ui):
            ui.click(26, 97)
            ui.wait(ui.connected, "native media server connected")
            ui.wait(ui.locate_strips, "Media server playback timeline and output")

        def connect_output(ui, expected):
            start = serial.count()
            ui.click(27, ui.output_y + 36)
            ui.wait(lambda: serial.status(ui, ui.output_y, True), "native Serial connected")
            ui.wait(
                lambda: serial.has_codes(start, {"L0": expected}), f"Media server script drives L0={expected}"
            )

        try:
            wait(controls.painted, "native media server source painted")
            controls.screenshot().save(args.output / "initial.png")
            controls.click(130, 177)
            controls.replace_text(auth["key"])
            controls.move(510, 94)
            wait(
                lambda: any(
                    max(color) < 100
                    for _, color in controls.screenshot().crop((552, 140, 565, 153)).getcolors(169)
                ),
                "entered API key enables Refresh",
            )
            menu = controls.screenshot()
            controls.click(558, 146)
            last_click = 0.0

            def open_client_menu():
                nonlocal last_click
                if controls.changed_region(menu, (350, 161, 512, 185)):
                    return True
                current = time.monotonic()
                if current - last_click > 0.35:
                    controls.click(420, 147)
                    last_click = current
                return False

            wait(open_client_menu, "Media server device discovery and menu")
            controls.screenshot().save(args.output / "server-device-menu.png")
            controls.press("Down")
            controls.press("Return")
            connect_source(controls)
            connect_output(controls, 3200)
            controls.screenshot().save(args.output / "server-connected.png")
            start = len(received())
            controls.click(controls.play_x, controls.play_y)
            wait(lambda: any(row["command"] == "Unpause" for row in received()[start:]), "client unpauses")
            wait(lambda: controls.paused(False), "native media server shows playing")
            wire_start = serial.count()
            wait(controls.locate_strips, "refreshed Media server playback timeline")
            controls.move(396, controls.heatmap_y)
            controls.screenshot().save(args.output / "server-before-seek.png")
            controls.pointer_button(True)
            controls.pointer_button(False)
            wait(
                lambda: any(row["command"] == "Seek" for row in received()[start:]), "remote received a seek"
            )
            seek = next(row for row in received()[start:] if row["command"] == "Seek")
            assert 195_000_000 < seek["positionTicks"] < 205_000_000
            wait(lambda: serial.has_codes(wire_start, {"L0": 6799}), "remote seek leads to exact output")
            controls.click(controls.play_x, controls.play_y)
            wait(lambda: any(row["command"] == "Pause" for row in received()[start:]), "client pauses")
            wait(lambda: controls.paused(True), "native media server shows paused")
            controls.close()
            wait(lambda: player.poll() is not None, "native app exits")
            assert player.returncode == 0
            wait(lambda: serial.closed_sessions == 1, "first native Serial descriptor closed")
            saved = json.loads(settings_file.read_text())[args.kind]
            assert saved["device_id"] == auth["device_id"] and saved["saved_key"]
            assert auth["key"] not in settings_file.read_text()
            (args.output / "server-settings.json").write_text(json.dumps(saved, indent=2) + "\n")

            restarted = stack.enter_context(
                process([str(args.binary)], environment, args.output / "restarted.log")
            )
            reopened = Controls(set(), args.timeout)
            stack.callback(reopened.display.close)
            reopened.wait(reopened.painted, "reopened native app")
            reopened.screenshot().save(args.output / "server-restart-initial.png")
            reopened.wait(
                lambda: (
                    sum(
                        count
                        for count, color in reopened.screenshot().crop((115, 173, 216, 184)).getcolors(1111)
                        if max(color) < 160
                    )
                    >= 8
                ),
                "stored masked credential has been restored",
            )
            reopened.screenshot().save(args.output / "server-restored-key.png")
            connect_source(reopened)
            connect_output(reopened, 6799)
            reopened.screenshot().save(args.output / "server-restarted.png")
            reopened.close()
            reopened.wait(lambda: restarted.poll() is not None, "reopened app exits")
            assert restarted.returncode == 0
            reopened.wait(lambda: serial.closed_sessions == 2, "second native Serial descriptor closed")
        finally:
            if not controls.closed:
                controls.screenshot().save(args.output / "last.png")
            if reopened is not None and not reopened.closed:
                reopened.screenshot().save(args.output / "server-restart-last.png")
            serial.save()
    print("PASS native media server device selection, remote playback, TCode and credential restart")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=lambda value: Path(value).resolve())
    parser.add_argument("--server", required=True, type=Path)
    parser.add_argument("--kind", choices=("emby", "jellyfin"), default="jellyfin")
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--timeout", type=float, default=70.0)
    arguments = parser.parse_args()
    arguments.output.mkdir(parents=True, exist_ok=True)
    exercise(arguments)
