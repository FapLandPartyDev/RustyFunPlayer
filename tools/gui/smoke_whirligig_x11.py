#!/usr/bin/env python3
"""Exercise the native Whirligig source with an ordinary TimeCodeServer fixture."""

import argparse
import json
import os
import select
import socketserver
import tempfile
from contextlib import ExitStack
from pathlib import Path, PureWindowsPath
from threading import Lock, Thread

from serial_probe import SerialProbe
from smoke_media_shortcuts_x11 import chain
from smoke_shortcut_x11 import connect_serial, press_button, process
from smoke_vlc_x11 import create_media
from smoke_x11 import Controls, wait_for_window_manager


class TimestampPeer(socketserver.ThreadingTCPServer):
    daemon_threads = True

    def __init__(self, media):
        super().__init__(("127.0.0.1", 0), Timecodes)
        self.path = str(PureWindowsPath("Z:/Remote/Series", media.name))
        self.lock = Lock()
        self.position = None
        self.cleared = False
        self.sessions = self.closed_sessions = 0
        self.received = bytearray()
        self.worker = Thread(target=self.serve_forever, name="whirligig-timecodes")

    def __enter__(self):
        self.worker.start()
        return self

    def __exit__(self, *exception):
        self.shutdown()
        self.worker.join()
        self.server_close()

    def update(self, position, *, cleared=False):
        with self.lock:
            self.position = position
            self.cleared = cleared


class Timecodes(socketserver.StreamRequestHandler):
    def handle(self):
        peer = self.server
        with peer.lock:
            peer.sessions += 1
        identity = None
        try:
            while True:
                readable, _, _ = select.select([self.request], [], [], 0.1)
                if readable:
                    data = self.request.recv(65536)
                    if not data:
                        return
                    with peer.lock:
                        peer.received.extend(data)
                with peer.lock:
                    current = "" if peer.cleared else peer.path
                    seconds = peer.position
                if current != identity:
                    prefix = "\ufeff" if identity is None else ""
                    identity = current
                    if not identity:
                        self.request.sendall(f"{prefix}C\r\n".encode())
                    else:
                        header = f'{prefix}C "{identity}"\r\ndometype = 8\r\nduration = 30,0\r\n'
                        self.request.sendall(header.encode())
                if identity:
                    code = "S" if seconds is None else f"P {seconds:.3f}".replace(".", ",")
                    self.request.sendall(f"{code}\r\n".encode())
        except (BrokenPipeError, ConnectionResetError):
            return
        finally:
            with peer.lock:
                peer.closed_sessions += 1


def drive(controls, peer, serial, output, endpoint_shortcut):
    wait = controls.wait
    wait(controls.painted, "painted native application")
    controls.window.configure(height=700)
    controls.display.sync()
    wait(lambda: controls.window.get_geometry().height == 700, "resized native viewport")
    wait(lambda: min(controls.screenshot().getpixel((500, 680))) > 225, "painted viewport")
    wait(controls.locate_strips, "Whirligig endpoint controls")
    if endpoint_shortcut:
        connect_serial(controls, serial, output / "serial-failure.png")
        before = controls.screenshot()
        press_button(serial, "WHIRLENDPOINT")
        wait(
            lambda: controls.changed_region(before, (170, 141, 231, 155)),
            "shortcut updated Whirligig endpoint",
        )
    else:
        controls.click(195, 149)
        controls.replace_text(
            str(peer.server_address[1]), focus_point=(115, 159), focus_color=(113, 135, 146)
        )
    controls.click(25, 99)
    wait(lambda: controls.connected() and peer.sessions == 1, "native Whirligig socket connected")

    def chapter_visible():
        return controls.screenshot().getpixel((155, controls.marker_y)) == (217, 68, 82)

    wait(chapter_visible, "local script for Windows media path")
    controls.screenshot().save(output / "connected-endpoint.png")
    if not endpoint_shortcut:
        connect_serial(controls, serial, output / "serial-failure.png")
    start = serial.count()
    peer.update(0.250)
    wait(lambda: serial.has_codes(start, {"L0": 3200}) and controls.paused(False), "low TCode and playing")
    start = serial.count()
    peer.update(20.250)
    wait(lambda: serial.has_codes(start, {"L0": 6799}), "high TCode after decimal-comma seek")
    controls.screenshot().save(output / "playing-serial.png")
    controls.click(controls.play_x, controls.play_y)
    controls.click(400, controls.heatmap_y)
    controls.move(590, 680)
    peer.update(None)
    wait(lambda: controls.paused(True), "received pause")
    peer.update(None, cleared=True)
    wait(lambda: not chapter_visible(), "empty C cleared the script")
    peer.update(0.250)
    wait(chapter_visible, "restored the same media script")
    controls.click(25, 99)
    wait(lambda: peer.closed_sessions == 1 and controls.source_selected(), "manual disconnect and TCP EOF")
    controls.click(64, 99)
    controls.move(470, 98)
    wait(controls.source_auto_connect, "Auto-connect visibly enabled")


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-whirligig-desktop-") as temporary, ExitStack() as stack:
        directory = Path(temporary)
        media = create_media(directory, "Remote + café.wav")
        peer = stack.enter_context(TimestampPeer(media))
        configuration = directory / "config"
        runtime = directory / "runtime"
        runtime.mkdir(mode=0o700)
        serial = SerialProbe(configuration, args.output)
        stack.callback(serial.close)
        settings_file = configuration / "rustyfunplayer/settings.json"
        settings = json.loads(settings_file.read_text())
        settings.update(
            source_expanded=True,
            selected_source="whirligig",
            source_scan={"delay_ms": 200, "interval_ms": 250},
            script_repository={
                "enabled": True,
                "libraries": [{"directory": str(directory), "recursive": False}],
            },
            whirligig={"visible": True, "endpoint": "127.0.0.1:2000"},
        )
        settings["serial"].update(visible=True, dirty_only=False)
        if args.endpoint_shortcut:
            action = "Whirligig::Endpoint::Set"
            settings["shortcuts"] = {
                "buttons": [
                    chain(
                        "WHIRLENDPOINT",
                        (action, f"Unspecified/127.0.0.1:{peer.server_address[1]}"),
                        (action, "invalid-address"),
                    )
                ]
            }
        settings_file.write_text(json.dumps(settings))
        environment = dict(os.environ, XDG_CONFIG_HOME=str(configuration), XDG_RUNTIME_DIR=str(runtime))
        stack.enter_context(process(["openbox", "--sm-disable"], environment, args.output / "openbox.log"))
        wait_for_window_manager(args.timeout)
        app = stack.enter_context(process([str(args.binary)], environment, args.output / "app.log"))
        controls = Controls(set(), args.timeout)
        stack.callback(controls.display.close)
        try:
            drive(controls, peer, serial, args.output, args.endpoint_shortcut)
            controls.close()
            controls.wait(lambda: app.poll() is not None, "normal application exit")
            assert app.returncode == 0
            controls.wait(lambda: serial.closed_sessions == 1, "Serial output EOF")
            saved = json.loads(settings_file.read_text())["whirligig"]
            assert saved["endpoint"] == f"127.0.0.1:{peer.server_address[1]}" and saved["auto_connect"]
            # The scanner may reconnect between enabling auto-connect and
            # shutting down. Verify a new session from the restarted process.
            controls.wait(
                lambda: peer.sessions == peer.closed_sessions, "first process closed all source sockets"
            )
            sessions_before_restart = peer.sessions
            restart = stack.enter_context(
                process([str(args.binary)], environment, args.output / "restart.log")
            )
            restored = Controls({controls.window.id}, args.timeout)
            stack.callback(restored.display.close)
            try:
                restored.wait(
                    lambda: restored.connected() and peer.sessions == sessions_before_restart + 1,
                    "restored endpoint auto-connect",
                )
            finally:
                restored.screenshot().save(args.output / "restored.png")
                with peer.lock:
                    diagnostic = {
                        "endpoint": saved["endpoint"],
                        "auto_connect": saved["auto_connect"],
                        "accepted_before_restart": sessions_before_restart,
                        "accepted": peer.sessions,
                        "closed": peer.closed_sessions,
                        "outbound_bytes": len(peer.received),
                    }
                (args.output / "restored-peer.json").write_text(json.dumps(diagnostic, indent=2) + "\n")
            restored.close()
            restored.wait(lambda: restart.poll() is not None, "normal restart exit")
            assert restart.returncode == 0
            restored.wait(
                lambda: peer.closed_sessions == sessions_before_restart + 1, "all source TCP sessions closed"
            )
            assert not peer.received, "read-only timecode socket received control data"
        finally:
            if not controls.closed:
                controls.screenshot().save(args.output / "last.png")
            serial.save()
    print("PASS native Whirligig TCP fixture, local script, exact Serial TCode and restart")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=lambda path: Path(path).resolve())
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--timeout", type=float, default=30.0)
    parser.add_argument("--endpoint-shortcut", action="store_true")
    arguments = parser.parse_args()
    arguments.output.mkdir(parents=True, exist_ok=True)
    exercise(arguments)
