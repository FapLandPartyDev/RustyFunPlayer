#!/usr/bin/env python3
"""Check Plex account playback and advertised control in the native desktop."""

import argparse
import json
import os
import re
import tempfile
import threading
from contextlib import ExitStack
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

from serial_probe import SerialProbe
from smoke_media_shortcuts_x11 import binding
from smoke_shortcut_x11 import connect_serial, press_button, process
from smoke_x11 import Controls, wait_for_window_manager

TOKEN = "local-plex-test-key"


class PlexPeer:
    def __init__(self, path):
        self.path = str(path)
        self.advertised = False
        self.playing = False
        self.position = 0
        self.commands = []
        self.polls = []
        self.failures = []
        self.lock = threading.Lock()
        self.accounts_requested = threading.Event()

        class Handler(BaseHTTPRequestHandler):
            def log_message(self, *_message):
                pass

            def do_GET(self):
                request = urlsplit(self.path)
                query = parse_qs(request.query)
                with self.server.peer.lock:
                    try:
                        assert self.headers.get("X-Plex-Token") == TOKEN, "fixture token mismatch"
                        identifier = self.headers["X-Plex-Client-Identifier"]
                        assert re.fullmatch("[0-9a-f]{32}", identifier), "invalid client identifier"
                        assert self.headers.get("Accept") == "application/json", "missing JSON negotiation"
                        assert TOKEN not in self.path, "token leaked in request URL"
                        result = self.server.peer.request(request.path, query, self.headers)
                    except (AssertionError, KeyError, TypeError) as error:
                        self.server.peer.failures.append(f"{request.path}: {error!r}")
                        self.send_error(400)
                        return
                payload = json.dumps({"MediaContainer": result}).encode()
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(payload)))
                self.end_headers()
                self.wfile.write(payload)

        self.server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.server.peer = self
        self.worker = threading.Thread(target=self.server.serve_forever)
        self.worker.start()

    def close(self):
        self.server.shutdown()
        self.worker.join()
        self.server.server_close()
        assert not self.failures, self.failures

    def request(self, path, query, headers):
        if path == "/accounts":
            self.accounts_requested.set()
            return {
                "Account": [
                    {"id": 1, "name": "Fixture user"},
                    {"id": 1, "name": "Duplicate"},
                    {"id": 2, "name": ""},
                ]
            }
        if path == "/clients":
            return (
                {
                    "Server": [
                        {"machineIdentifier": "plex-test-client", "protocolCapabilities": "timeline,playback"}
                    ]
                }
                if self.advertised
                else {"size": 0}
            )
        if path == "/status/sessions":
            return {
                "Metadata": [
                    {
                        "sessionKey": "1",
                        "ratingKey": "8",
                        "type": "movie",
                        "duration": 30000,
                        "viewOffset": self.position,
                        "User": {"id": "1", "title": "Fixture user"},
                        "Player": {
                            "machineIdentifier": "plex-test-client",
                            "state": "playing" if self.playing else "paused",
                        },
                        "Media": [{"Part": [{"file": self.path}]}],
                    }
                ]
            }
        assert self.advertised, "Companion control not advertised"
        assert headers.get("X-Plex-Target-Client-Identifier") == "plex-test-client"
        sequence = int(query["commandID"][0])
        assert headers.get("X-Plex-Device-Name") == "RustyFunPlayer"
        assert sequence == len(self.commands) + len(self.polls) + 1, f"unexpected command ID {sequence}"
        if path == "/player/timeline/poll":
            assert query["wait"] == ["0"]
            self.polls.append(sequence)
            return {}
        assert query["type"] == ["video"]
        assert self.polls[-1] == sequence - 1
        control = path.rsplit("/", 1)[1]
        assert control in ("seekTo", "play", "pause"), control
        if control == "seekTo":
            self.position = int(query["offset"][0])
        else:
            self.playing = control == "play"
        self.commands.append({"action": control, "position": self.position, "id": sequence})
        return {}


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-plex-desktop-") as temporary, ExitStack() as stack:
        directory = Path(temporary)
        media = directory / "Plex fixture.mp4"
        media.touch()
        media.with_suffix(".funscript").write_text(
            json.dumps(
                {
                    "actions": [
                        {"at": 0, "pos": 20},
                        {"at": 10000, "pos": 20},
                        {"at": 15000, "pos": 80},
                        {"at": 30000, "pos": 80},
                    ]
                }
            )
        )
        peer = PlexPeer(media)
        stack.callback(peer.close)
        config = directory / "config"
        settings_file = config / "rustyfunplayer/settings.json"
        serial = SerialProbe(config, args.output)
        stack.callback(serial.close)
        settings = json.loads(settings_file.read_text())
        settings.update(
            selected_source="plex",
            source_expanded=True,
            source_visible=False,
            auto_skip={"enabled": False},
            sync={"duration": 0.5},
            motion={"L0": {"auto_home_enabled": False}},
            plex={"visible": True, "endpoint": f"http://127.0.0.1:{peer.server.server_port}"},
        )
        settings["serial"].update(visible=True, dirty_only=False)
        if args.auto_connect:
            settings["source_scan"] = {"delay_ms": 20, "interval_ms": 130}
            settings["shortcuts"] = {"buttons": [binding("PLEXAUTO", "Plex::AutoConnectEnabled::Set", True)]}
        settings_file.write_text(json.dumps(settings))
        environment = dict(os.environ, XDG_CONFIG_HOME=str(config))
        stack.enter_context(process(["openbox", "--sm-disable"], environment, args.output / "openbox.log"))
        wait_for_window_manager(args.timeout)
        app = stack.enter_context(process([str(args.binary)], environment, args.output / "app.log"))
        ui = Controls(set(), args.timeout)
        stack.callback(ui.display.close)
        wait = ui.wait
        restored = None

        def flush_read_only_input():
            # A painted layout change confirms that the preceding gestures
            # were dispatched while the peer still denied playback controls.
            viewport = ui.window.get_geometry().height
            ui.click(571, 97)
            wait(
                lambda: ui.window.get_geometry().height < viewport - 50,
                "read-only input dispatched before enabling controls",
            )
            ui.click(571, 97)
            wait(lambda: ui.window.get_geometry().height >= viewport - 10, "Plex configuration restored")
            wait(ui.locate_strips, "Plex timeline located after layout update")

        try:
            wait(ui.painted, "Plex source painted")
            ui.click(130, 177)
            ui.replace_text(TOKEN, focus_point=(30, 178), focus_color=(37, 99, 235))
            ui.move(510, 94)
            wait(
                lambda: (
                    sum(
                        count
                        for count, color in ui.screenshot().crop((550, 139, 567, 155)).getcolors(272)
                        if max(color) < 100
                    )
                    >= 5
                ),
                "token enables account refresh",
            )
            ui.click(558, 146)

            def accounts_loaded():
                with peer.lock:
                    assert not peer.failures, peer.failures
                    return peer.accounts_requested.is_set()

            wait(accounts_loaded, "Plex account refresh reached the server")

            def account_selector_enabled():
                pixels = ui.screenshot().crop((391, 138, 445, 153)).getcolors(810)
                return sum(count for count, color in pixels if max(color) < 85) >= 10

            wait(account_selector_enabled, "loaded accounts enable the selector")
            before = ui.screenshot()
            ui.click(420, 147)
            wait(lambda: ui.changed_region(before, (350, 161, 512, 185)), "Plex account menu opened")
            ui.screenshot().save(args.output / "accounts.png")
            ui.click(363, 171)

            def connect_enabled():
                pixels = ui.screenshot().crop((22, 90, 36, 105)).getcolors(210)
                return sum(count for count, color in pixels if max(color) < 85) >= 10

            wait(connect_enabled, "selected Plex account enables Connect")
            ui.screenshot().save(args.output / "selected.png")
            if args.auto_connect:
                connect_serial(ui, serial, args.output / "serial-failure.png")
                assert not ui.connected()
                press_button(serial, "PLEXAUTO")
            else:
                ui.click(26, 97)
            wait(ui.connected, "Plex account connected")
            wait(ui.locate_strips, "Plex timeline painted")
            if not args.auto_connect:
                connect_serial(ui, serial, args.output / "serial-failure.png")
            wait(lambda: serial.has_codes(0, {"L0": 3200}), "read-only Plex drives exact first target")
            ui.move(580, 100)
            before = ui.screenshot()
            before.save(args.output / "read-only.png")
            ui.click(ui.play_x, ui.play_y)
            ui.click(396, ui.heatmap_y)
            flush_read_only_input()
            with peer.lock:
                assert not peer.commands
                peer.advertised = True
            ui.move(580, 100)

            def play_colors():
                return (
                    ui.screenshot()
                    .crop((ui.play_x - 12, ui.play_y - 13, ui.play_x + 13, ui.play_y + 12))
                    .getcolors(625)
                )

            def play_available():
                return sum(n for n, (r, g, b) in play_colors() if g > r + 60 and g > b + 60) >= 10

            wait(
                play_available,
                "advertised Plex control renders green",
            )
            ui.click(ui.play_x, ui.play_y)
            wait(lambda: len(peer.commands) >= 1, "Plex device receives play")
            wait(lambda: ui.paused(False), "Plex shows playing")
            ui.screenshot().save(args.output / "remote-play.png")
            start = serial.count()
            ui.click(396, ui.heatmap_y)
            wait(
                lambda: any(command["action"] == "seekTo" for command in peer.commands),
                "Plex receives a millisecond seek",
            )
            wait(lambda: serial.has_codes(start, {"L0": 6799}), "Plex remote seek drives exact target")
            ui.click(ui.play_x, ui.play_y)
            wait(lambda: len(peer.commands) == 3, "Plex receives pause")
            wait(lambda: ui.paused(True), "native Plex shows paused")
            assert [command["action"] for command in peer.commands] == ["play", "seekTo", "pause"]
            assert peer.polls == [1, 3, 5]
            assert 19500 <= peer.commands[1]["position"] <= 20500
            with peer.lock:
                peer.advertised = False
            wait(lambda: not play_available(), "Plex play is disabled after the capability is revoked")
            ui.screenshot().save(args.output / "revoked-control.png")
            start = serial.count()
            ui.click(ui.play_x, ui.play_y)
            ui.click(160, ui.heatmap_y)
            wait(lambda: len(serial.stroke_codes(start)) >= 80, "Plex keeps publishing read-only motion")
            assert set(serial.stroke_codes(start)) == {6799}
            flush_read_only_input()
            with peer.lock:
                assert len(peer.commands) == 3
                peer.advertised = True
            wait(play_available, "Restored Plex capability paints ready without changing the media")
            ui.screenshot().save(args.output / "after-seek.png")
            ui.close()
            wait(lambda: app.poll() is not None, "Plex application closed")
            assert app.returncode == 0
            saved = json.loads(settings_file.read_text())["plex"]
            assert saved["device_id"] == "1" and saved["saved_key"]
            assert saved["auto_connect"] == args.auto_connect
            assert TOKEN not in settings_file.read_text()
            wait(lambda: serial.closed_sessions == 1, "first kernel Serial descriptor closes")
            (args.output / "saved-plex.json").write_text(json.dumps(saved, indent=2) + "\n")

            reopened = stack.enter_context(
                process([str(args.binary)], environment, args.output / "reopened.log")
            )
            restored = Controls(set(), args.timeout)
            stack.callback(restored.display.close)
            restored.wait(restored.painted, "Plex restored desktop")

            def masked_key():
                colors = restored.screenshot().crop((95, 173, 114, 185)).getcolors(228)
                return sum(count for count, color in colors if max(color) < 160) >= 5

            restored.wait(masked_key, "Plex token restored to masked field")
            restored.screenshot().save(args.output / "restored-token.png")
            if not args.auto_connect:
                restored.click(26, 97)
            restored.wait(restored.connected, "saved Plex account reconnects")
            restored.wait(
                lambda: restored.locate_strips() and serial.status(restored, restored.output_y, False),
                "reopened native Serial footer",
            )
            start = serial.count()
            restored.click(27, restored.output_y + 36)
            restored.wait(lambda: serial.status(restored, restored.output_y, True), "reopened native Serial")
            restored.wait(lambda: serial.has_codes(start, {"L0": 6799}), "saved Plex account restores motion")
            restored.screenshot().save(args.output / "reopened.png")
            restored.close()
            restored.wait(lambda: reopened.poll() is not None, "restored Plex application closes")
            assert reopened.returncode == 0
            restored.wait(lambda: serial.closed_sessions == 2, "second kernel Serial descriptor closes")
        finally:
            with peer.lock:
                (args.output / "commands.json").write_text(json.dumps(peer.commands, indent=2) + "\n")
                (args.output / "polls.json").write_text(json.dumps(peer.polls) + "\n")
            if not ui.closed:
                ui.screenshot().save(args.output / "last.png")
            if restored is not None and not restored.closed:
                restored.screenshot().save(args.output / "reopened-last.png")
            serial.save()
    if args.auto_connect:
        print("PASS native Plex Auto-connect shortcut and credential-backed restart")
    print("PASS native Plex account, read-only motion, advertised controls and private settings")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=lambda value: Path(value).resolve())
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--timeout", type=float, default=60)
    parser.add_argument("--auto-connect", action="store_true")
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)
    exercise(options)
