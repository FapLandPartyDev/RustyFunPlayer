#!/usr/bin/env python3
"""Exercise two native Handy tabs with an isolated HTTPS and Secret Service session."""

import argparse
import hashlib
import json
import os
import socket
import ssl
import subprocess
import tempfile
import threading
import time
from contextlib import ExitStack
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import urlsplit

from mpv import execute
from serial_probe import add_output, output_tab_selected, select_output
from smoke_indexed_serial_x11 import connected
from smoke_media_shortcuts_x11 import chain
from smoke_shortcut_x11 import process
from smoke_vlc_x11 import create_media
from smoke_x11 import Controls, media_ready, wait_for_window_manager
from Xlib import XK

HOST = "www.handyfeeling.com"
REST = "/api/handy-rest/v3/"
CREDENTIALS = [
    {"application": f"rfp-test-app-{index}", "connection": f"rfp-test-key-{index}"} for index in range(2)
]
RANGES = [(0.2, 0.8), (0.25, 0.75)]
SECOND_AXIS = {"enabled": True, "minimum": 0.0, "maximum": 0.875}
SHORTCUT = "F7"


class HandyPeer:
    def __init__(self, directory):
        self.traces = [[], []]
        self.modes = [7, 7]
        self.errors = []
        self.directory = directory

    def handle(self, method, address, headers, body):
        path = urlsplit(address)
        assert path.path.startswith(REST), path
        assert path.query == ("timeout=5000" if method == "PUT" else ""), path
        name = path.path.removeprefix(REST)
        if name == "servertime":
            assert method == "GET" and not headers.get("X-Api-Key") and not headers.get("X-Connection-Key")
            return {"server_time": time.time_ns() // 1_000_000}
        credentials = {"application": headers.get("X-Api-Key"), "connection": headers.get("X-Connection-Key")}
        index = CREDENTIALS.index(credentials)
        if method == "GET":
            result = {
                "connected": {"connected": True},
                "info": {"fw_version": "4.5.1", "fw_status": 0},
            }[name]
        elif name == "mode2":
            assert body["mode"] in (2, 7), body
            self.modes[index] = body["mode"]
            result = {"mode": self.modes[index]}
        else:
            assert name == "hdsp/xpt" and self.modes[index] == 2, (name, index)
            minimum, maximum = RANGES[index]
            assert minimum <= body["xp"] <= maximum
            assert body["t"] > 0 and not body["stop_on_target"] and body["immediate_rsp"]
            result = "ok"
        self.traces[index].append((name, body))
        return {"result": result}

    def motions(self, index):
        return [body for name, body in self.traces[index] if name == "hdsp/xpt"]

    def save(self):
        for index, trace in enumerate(self.traces):
            (self.directory / f"wire-{index}.json").write_text(json.dumps(trace, indent=2) + "\n")
        assert not self.errors, self.errors


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        self.respond("GET")

    def do_PUT(self):
        self.respond("PUT")

    def respond(self, method):
        try:
            length = int(self.headers.get("Content-Length", 0))
            assert length <= 8192
            body = json.loads(self.rfile.read(length)) if length else None
            result = self.server.peer.handle(method, self.path, self.headers, body)
        except (AssertionError, KeyError, ValueError) as error:
            self.server.peer.errors.append(str(error))
            self.send_error(400)
            return
        encoded = json.dumps(result).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(encoded)))
        self.end_headers()
        self.wfile.write(encoded)

    def log_message(self, *_message):
        pass


def start_peer(stack, args, peer):
    # Verify the private hosts mapping before the app can start any network I/O.
    assert args.address.startswith("127.") and socket.gethostbyname(HOST) == args.address
    assert os.environ.get("DBUS_SESSION_BUS_ADDRESS"), "Use a private Secret Service session"
    server = stack.enter_context(ThreadingHTTPServer((args.address, 443), Handler))
    server.peer = peer
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain(args.certificate, args.key)
    server.socket = context.wrap_socket(server.socket, server_side=True)
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    stack.callback(thread.join)
    stack.callback(server.shutdown)


def secret(profile, index):
    suffix = b"device" if index == 0 else b"device-1"
    account = (
        "handy:" + hashlib.sha256(os.fsencode(profile.with_name("Plugins")) + b"\0" + suffix).hexdigest()
    )
    lookup = subprocess.run(
        ["secret-tool", "lookup", "service", "io.github.faplandpartydev.RustyFunPlayer", "username", account],
        capture_output=True,
        text=True,
        check=False,
        timeout=5,
    )
    assert lookup.returncode in (0, 1) and not lookup.stderr, lookup
    return json.loads(lookup.stdout) if lookup.returncode == 0 else None


def write_settings(profile, endpoint):
    def settings(index):
        minimum, maximum = RANGES[index]
        return {
            "visible": True,
            "expanded": True,
            "axis": "L0",
            "mode": "hdsp",
            "range": {"minimum": minimum, "maximum": maximum},
        }

    profile.write_text(
        json.dumps(
            {
                "source_visible": True,
                "mpv_auto_start": False,
                "mpv_endpoint": str(endpoint),
                "selected_output": "handy",
                "auto_skip": {"enabled": False},
                "motion": {"L0": {"auto_home_enabled": False}},
                "handy": settings(0),
                "handy_instances": {"1": settings(1)},
                "shortcuts": {
                    "buttons": [
                        dict(
                            chain(
                                str(XK.string_to_keysym(SHORTCUT)),
                                (
                                    "The Handy/1::Axis::Range::Size::Offset",
                                    {
                                        "axis": "L0",
                                        "offset": -0.2,
                                        "minimum_limit": 0.25,
                                        "maximum_limit": 0.75,
                                    },
                                ),
                                ("The Handy/1::Axis::Range::Maximum::Set", {"axis": "R0", "value": 0.875}),
                            ),
                            input_kind="keyboard",
                        ),
                    ],
                },
            }
        )
    )


def run_phase(args, environment, profile, endpoint, peer, phase):
    with process([args.binary], environment, args.output / f"app-{phase}.log") as app:
        ui = Controls(set(), args.timeout)
        try:
            ui.wait(ui.painted, "native window painted")
            ui.wait(lambda: media_ready(endpoint), "real mpv ready")
            execute(endpoint, ["set_property", "time-pos", 5], timeout=args.timeout)
            ui.click(26, 97)
            ui.wait(ui.connected, "native mpv connects")
            ui.wait(ui.locate_strips, "output row painted")
            y = ui.output_y
            assert secret(profile, 1) == (None if phase == 0 else CREDENTIALS[1])
            owners = ((0, 1),) if phase == 2 else ((0, 0), (1, 1))
            for slot, index in owners:
                select_output(ui, y, slot)
                if phase == 0:
                    key_y = y + 100
                    ui.click(110, key_y)
                    ui.replace_text(CREDENTIALS[index]["connection"], (31, key_y))
                    ui.click(350, key_y)
                    ui.replace_text(CREDENTIALS[index]["application"], (261, key_y))

                ui.move(500, y + 68)
                ui.wait(
                    lambda: (
                        sum(
                            n
                            for n, color in ui.screenshot().crop((21, y + 30, 37, y + 43)).getcolors()
                            if max(color) < 90
                        )
                        >= 8
                    ),
                    "the selected Handy tab can connect",
                )
                ui.click(27, y + 36)
                ui.wait(lambda slot=slot: connected(ui, y, slot), f"Handy tab {slot} is connected")

            def expect(index, target, duration, start):
                ui.wait(
                    lambda: any(
                        abs(motion["xp"] - target) < 1e-6 and motion["t"] == duration
                        for motion in peer.motions(index)[start:]
                    ),
                    f"exact mapped Handy/{index} position {target} at {duration} ms",
                )

            def seek(seconds, values, duration):
                starts = [len(peer.motions(index)) for index in range(2)]
                execute(endpoint, ["set_property", "time-pos", seconds], timeout=args.timeout)
                for _, index in owners:
                    expect(index, values[index], duration, starts[index])

            second_low, second_high = (0.35, 0.65) if phase == 0 else (0.41, 0.59)
            # A segment joined part way moves in its remaining time: 2 s into the
            # 0-10 s segment and 5 s into the 15-30 s one.
            seek(2, (0.32, second_low), 8000)
            seek(20, (0.68, second_high), 10000)
            ui.screenshot().save(args.output / f"connected-{phase}.png")
            if phase == 0:
                start = len(peer.traces[1])
                ui.press(SHORTCUT)
                ui.wait(
                    lambda: (
                        [body["mode"] for name, body in peer.traces[1][start:] if name == "mode2"] == [7, 2]
                    ),
                    "secondary Handy output rearms with the shortcut range",
                )
                seek(2, (0.32, 0.41), 8000)
                seek(20, (0.68, 0.59), 10000)
                ui.screenshot().save(args.output / "updated-secondary.png")

            if phase == 1:
                select_output(ui, y, 0)
                ui.click(101, y - 9)
                ui.wait(
                    lambda: peer.modes == [7, 2] and connected(ui, y, 0),
                    "only the second device stays active",
                )
                first, second = (len(peer.motions(index)) for index in range(2))
                execute(endpoint, ["set_property", "time-pos", 2], timeout=args.timeout)
                expect(1, 0.41, 8000, second)
                assert len(peer.motions(0)) == first
                add_output(ui, y, "The Handy", keyboard=True)
                ui.wait(lambda: output_tab_selected(ui, y, 1), "fresh Handy index appended and selected")
                ui.screenshot().save(args.output / "fresh-index-zero.png")
                select_output(ui, y, 0)

            ui.close()
            ui.wait(lambda: app.poll() is not None, "normal Handy shutdown")
            assert app.returncode == 0 and peer.modes == [7, 7]
            text = profile.read_text()
            saved = json.loads(text)
            for index, entry in enumerate((saved["handy"], saved["handy_instances"]["1"])):
                credentials = CREDENTIALS[index] if index == 1 or phase == 0 else None
                assert entry["saved_key"] == bool(credentials)
                assert secret(profile, index) == credentials
                assert all(value not in text for value in CREDENTIALS[index].values())
            assert saved["handy_instances"]["1"]["axes"] == {
                "L0": {"enabled": True, "minimum": 0.35, "maximum": 0.65},
                "R0": SECOND_AXIS,
            }
            if phase == 0:
                assert saved["handy"]["axes"] == {
                    "L0": {"enabled": True, "minimum": 0.2, "maximum": 0.8},
                }
            else:
                assert saved["output_order"] == [{"kind": "handy", "index": index} for index in (1, 0)]
                assert saved["selected_output_index"] == 1 and saved["handy"]["axis"] is None
            (args.output / f"profile-{phase}.json").write_text(text)
        finally:
            if not ui.closed:
                ui.screenshot().save(args.output / f"last-{phase}.png")
            ui.display.close()


def exercise(args):
    args.output.mkdir(parents=True, exist_ok=True)
    peer = HandyPeer(args.output)
    try:
        with tempfile.TemporaryDirectory(prefix="rfp-indexed-handy-") as temporary, ExitStack() as stack:
            root = Path(temporary)
            start_peer(stack, args, peer)
            profile = root / "config/rustyfunplayer/settings.json"
            profile.parent.mkdir(parents=True)
            endpoint = root / "mpv.sock"
            media = create_media(root, "Handy index fixture.wav")
            write_settings(profile, endpoint)
            environment = dict(
                os.environ, XDG_CONFIG_HOME=str(root / "config"), XDG_STATE_HOME=str(root / "state")
            )
            stack.enter_context(
                process(["openbox", "--sm-disable"], environment, args.output / "openbox.log")
            )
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
            for phase in range(3):
                run_phase(args, environment, profile, endpoint, peer, phase)
    finally:
        peer.save()
    print("PASS indexed Handy shortcut ranges, independent HTTPS motion and Secret Service slots")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=lambda path: Path(path).resolve(), required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--address", required=True)
    parser.add_argument("--certificate", type=Path, required=True)
    parser.add_argument("--key", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=45.0)
    exercise(parser.parse_args())
