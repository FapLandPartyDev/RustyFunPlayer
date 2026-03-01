#!/usr/bin/env python3
"""Exercise native MPC HTTP controls and reset handling against a local peer fixture."""

import argparse
import html
import json
import os
import tempfile
from contextlib import ExitStack, suppress
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path, PureWindowsPath
from threading import Lock, Thread
from urllib.parse import parse_qs, quote, urlsplit

from serial_probe import SerialProbe
from smoke_media_shortcuts_x11 import SEEK_TIME, binding, chain
from smoke_shortcut_x11 import connect_serial, press_button, process
from smoke_vlc_x11 import create_media
from smoke_x11 import Controls, wait_for_window_manager


class Peer(ThreadingHTTPServer):
    def __init__(self, first, second):
        super().__init__(("127.0.0.1", 0), Variables)
        self.paths = (first, second)
        self.lock = Lock()
        self.item = 0
        self.state = 1
        self.position = 6250
        self.commands = []
        self.worker = Thread(target=self.serve_forever, name="mpc-http-fixture")

    def __enter__(self):
        self.worker.start()
        return self

    def __exit__(self, *exc):
        self.shutdown()
        self.worker.join()
        self.server_close()

    def set_state(self, state, item=None, position=None):
        with self.lock:
            self.state = state
            if item is not None:
                self.item = item
            if position is not None:
                self.position = position

    def has(self, command):
        with self.lock:
            return command in self.commands

    def reply(self, route):
        parsed = urlsplit(route)
        with self.lock:
            if parsed.path == "/variables.html":
                path = self.paths[self.item]
                # Both variants expose the encoded argument. HC also escapes
                # the display field, while BE returns the raw display path.
                fields = {
                    "filepatharg": quote(path, safe=""),
                    "filepath": html.escape(path) if self.item == 0 else path,
                    "state": str(self.state),
                    "position": str(self.position),
                    "duration": "30000",
                    "playbackrate": "1,25" if self.item == 0 else "1",
                }
                return 200, "".join(f'<p id="{key}">{value}</p>' for key, value in fields.items())
            if parsed.path == "/command.html":
                self.commands.append(route)
                query = parse_qs(parsed.query)
                command = query.get("wm_command", [""])[0]
                if command == "887":
                    self.state = 2
                    return 200, ""
                if command == "888":
                    self.state = 1
                    return 200, ""
                if command == "-1":
                    hours, minutes, seconds = map(int, query["position"][0].split(":"))
                    self.position = 1000 * (3600 * hours + 60 * minutes + seconds)
                    return 200, ""
            return 404, ""


class Variables(BaseHTTPRequestHandler):
    def do_GET(self):
        status, body = self.server.reply(self.path)
        data = body.encode()
        self.send_response(status)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        with suppress(BrokenPipeError, ConnectionResetError):
            self.wfile.write(data)

    def log_message(self, *_):
        pass


def drive(ui, peer, serial, output, endpoint_shortcut):
    wait = ui.wait
    wait(ui.painted, "painted native application")
    ui.window.configure(height=700)
    ui.display.sync()
    wait(lambda: ui.window.get_geometry().height == 700, "resized native viewport")
    wait(lambda: min(ui.screenshot().getpixel((500, 680))) > 225, "painted viewport")
    wait(ui.locate_strips, "MPC endpoint controls")
    if endpoint_shortcut:
        connect_serial(ui, serial, output / "serial-failure.png")
        before = ui.screenshot()
        press_button(serial, "MPCENDPOINT")
        wait(lambda: ui.changed_region(before, (170, 141, 231, 155)), "shortcut updated MPC endpoint")
    else:
        ui.click(195, 149)
        ui.replace_text(str(peer.server_address[1]), focus_point=(115, 159), focus_color=(113, 135, 146))
    ui.click(25, 99)
    wait(ui.connected, "MPC variables peer accepted")
    wait(lambda: ui.screenshot().getpixel((155, ui.marker_y)) == (217, 68, 82), "Windows sidecar resolves")
    ui.screenshot().save(output / "mpc-connected.png")
    if not endpoint_shortcut:
        connect_serial(ui, serial, output / "serial-failure.png")
    wait(lambda: serial.has_codes(0, {"L0": 3200}), "initial script uses lower plateau")

    ui.click(ui.play_x, ui.play_y)
    wait(lambda: peer.has("/command.html?wm_command=887") and ui.paused(False), "play state is observed")
    ui.click(ui.play_x, ui.play_y)
    wait(lambda: peer.has("/command.html?wm_command=888") and ui.paused(True), "pause state is observed")

    start = serial.count()
    press_button(serial, "SEEK")
    wait(lambda: peer.has("/command.html?wm_command=-1&position=00:00:21"), "original whole-second seek")
    wait(lambda: serial.has_codes(start, {"L0": 6799}), "seek actuates exact upper plateau")
    ui.screenshot().save(output / "mpc-seek.png")

    # A closed player may retain its last filepath in the response.
    peer.set_state(-1)
    wait(lambda: ui.screenshot().getpixel((155, ui.marker_y)) != (217, 68, 82), "closed resource resets")
    assert ui.connected(), "closed media should keep the HTTP source connected"
    ui.screenshot().save(output / "mpc-closed.png")
    start = serial.count()
    peer.set_state(1, item=1)
    wait(lambda: serial.has_codes(start, {"L0": 4100}), "replacement script reaches the value at 21 seconds")
    wait(lambda: ui.seeked(21, 30), "replacement timeline paints the retained 21-second cursor")
    marker = 10 + round(580 * 20.5 / 30)
    wait(
        lambda: ui.screenshot().getpixel((marker, ui.marker_y)) == (217, 68, 82), "replacement chapter paints"
    )
    ui.screenshot().save(output / "mpc-reopened.png")
    ui.click(64, 99)


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-mpc-desktop-") as directory, ExitStack() as stack:
        root = Path(directory)
        first = create_media(root, "MPC & café.wav")
        second = root / "MPC next & test.wav"
        second.with_suffix(".funscript").write_text(
            json.dumps(
                {
                    "actions": [
                        {"at": 0, "pos": 55},
                        {"at": 10000, "pos": 55},
                        {"at": 19000, "pos": 35},
                        {"at": 30000, "pos": 35},
                    ],
                    "metadata": {
                        "chapters": [{"name": "Replacement", "startTime": "00:00:19", "endTime": "00:00:23"}],
                    },
                }
            )
        )
        remote = PureWindowsPath("Z:/Remote/Series")
        peer = stack.enter_context(Peer(str(remote / first.name), str(remote / second.name)))
        config = root / "config"
        runtime = root / "runtime"
        runtime.mkdir(mode=0o700)
        serial = SerialProbe(config, args.output)
        stack.callback(serial.close)
        profile = config / "rustyfunplayer/settings.json"
        settings = json.loads(profile.read_text())
        settings.update(
            source_visible=False,
            source_expanded=True,
            selected_source="mpc",
            mpc={"visible": True, "endpoint": "127.0.0.1:13579"},
            source_scan={"delay_ms": 150, "interval_ms": 200},
            script_repository={"enabled": True, "libraries": [{"directory": str(root), "recursive": False}]},
            shortcuts={"buttons": [binding("SEEK", SEEK_TIME, 21.75)]},
            motion={"L0": {"auto_home_enabled": False}},
        )
        settings["serial"].update(visible=True, dirty_only=False)
        if args.endpoint_shortcut:
            action = "MPC-HC::Endpoint::Set"
            settings["shortcuts"]["buttons"].append(
                chain(
                    "MPCENDPOINT",
                    (action, f"InterNetwork/127.0.0.1:{peer.server_address[1]}"),
                    (action, "127.0.0.1:65536"),
                )
            )
        profile.write_text(json.dumps(settings))
        environment = dict(
            os.environ,
            XDG_CONFIG_HOME=str(config),
            XDG_STATE_HOME=str(root / "state"),
            XDG_RUNTIME_DIR=str(runtime),
        )
        stack.enter_context(process(["openbox", "--sm-disable"], environment, args.output / "openbox.log"))
        wait_for_window_manager(args.timeout)
        app = stack.enter_context(process([str(args.binary)], environment, args.output / "app.log"))
        ui = Controls(set(), args.timeout)
        stack.callback(ui.display.close)
        try:
            drive(ui, peer, serial, args.output, args.endpoint_shortcut)
            ui.close()
            ui.wait(lambda: app.poll() is not None, "native shutdown")
            assert app.returncode == 0
            ui.wait(lambda: serial.closed_sessions == 1, "Serial closed")
            saved = json.loads(profile.read_text())
            assert saved["mpc"]["auto_connect"] and saved["selected_source"] == "mpc", saved["mpc"]
            assert saved["mpc"]["endpoint"] == f"127.0.0.1:{peer.server_address[1]}"
            restart = stack.enter_context(
                process([str(args.binary)], environment, args.output / "restart.log")
            )
            restored = Controls({ui.window.id}, args.timeout)
            stack.callback(restored.display.close)
            restored.wait(restored.connected, "saved MPC endpoint auto-connects on restart")
            restored.screenshot().save(args.output / "mpc-restored.png")
            restored.close()
            restored.wait(lambda: restart.poll() is not None, "restarted desktop closes normally")
            assert restart.returncode == 0
        finally:
            if not ui.closed:
                ui.screenshot().save(args.output / "last.png")
            serial.save()
            (args.output / "mpc-commands.json").write_text(json.dumps(peer.commands, indent=2) + "\n")
    print("PASS native MPC HTTP fixture → local Windows-path script mapping → bounded Serial TCode")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=45)
    parser.add_argument("--endpoint-shortcut", action="store_true")
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)
    exercise(options)
