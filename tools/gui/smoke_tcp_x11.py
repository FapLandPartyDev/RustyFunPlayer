#!/usr/bin/env python3
"""Exercise native TCP output with real mpv and a reconnecting socket peer."""

import argparse
import json
import os
import socket
import tempfile
from contextlib import ExitStack
from pathlib import Path
from threading import Event, Lock, Thread
from time import monotonic

from mpv import execute
from serial_probe import SerialProbe, add_output, select_output
from smoke_shortcut_x11 import process
from smoke_udp_x11 import COMMAND
from smoke_vlc_x11 import create_media
from smoke_x11 import Controls, media_ready, wait_for_window_manager


class StreamPeer:
    def __init__(self, listener, *, read_only=False, axes_per_frame=6, minimum_duration_ms=14):
        self.listener = listener
        self.listener.setblocking(False)
        self.peer = None
        self.sessions = 0
        self.closed = 0
        self.pending = bytearray()
        self.frames = []
        self.read_only = read_only
        self.axes_per_frame = axes_per_frame
        self.minimum_duration_ms = minimum_duration_ms
        self.lock = Lock()
        self.stopped = Event()
        self.failure = None
        self.worker = Thread(target=self.receive, daemon=True)
        self.worker.start()

    def close(self):
        with self.lock:
            self.close_peer()

    def close_peer(self):
        if self.peer is not None:
            self.peer.close()
            self.peer = None
        self.pending.clear()

    def stop(self):
        self.stopped.set()
        self.worker.join()
        self.close()

    def finish_write_side(self):
        with self.lock:
            assert self.peer is not None
            self.peer.shutdown(socket.SHUT_WR)

    def frame_count(self):
        with self.lock:
            if self.failure is not None:
                raise self.failure
            return len(self.frames)

    def receive(self):
        try:
            while not self.stopped.is_set():
                with self.lock:
                    self.receive_ready()
                self.stopped.wait(0.005)
        except Exception as error:
            with self.lock:
                self.failure = error

    def receive_ready(self):
        # Drain independently of GUI screenshots and mpv IPC. Bound each batch
        # so a writing peer cannot starve reconnect and shutdown operations.
        for _ in range(16):
            if self.peer is None:
                try:
                    self.peer, _ = self.listener.accept()
                except BlockingIOError:
                    return
                self.peer.setblocking(False)
                if self.read_only:
                    self.peer.shutdown(socket.SHUT_WR)
                self.sessions += 1
            try:
                data = self.peer.recv(8192)
            except BlockingIOError:
                return
            if not data:
                assert not self.pending, "Stream disconnected in the middle of a frame"
                self.close_peer()
                self.closed += 1
                continue
            self.pending.extend(data)
            while (end := self.pending.find(b"\n")) >= 0:
                payload = self.pending[:end].decode("ascii")
                del self.pending[: end + 1]
                commands = [COMMAND.fullmatch(command) for command in payload.split(" ")]
                assert all(commands), f"Invalid stream frame {payload!r}"
                axes = {match[1]: int(match[2]) for match in commands}
                assert len(axes) == len(commands) == self.axes_per_frame
                durations = {match[3] for match in commands}
                assert len(durations) == 1 and all(
                    value and int(value) >= self.minimum_duration_ms for value in durations
                ), f"Invalid stream duration {payload!r}"
                assert 2000 <= axes["L0"] <= 7999, f"Stroke outside configured range {payload!r}"
                assert len(self.frames) < 100_000, "Stream capture exceeded its frame budget"
                self.frames.append((axes, {"time": monotonic(), "data": payload + "\n"}))
            assert len(self.pending) < 2048, "Unterminated stream frame"

    def reached(self, after, target):
        self.frame_count()
        return any(axes["L0"] == target for axes, _ in self.frames[after:])

    def save(self, output, filename="tcp-wire.jsonl"):
        with self.lock:
            frames = self.frames.copy()
        (output / filename).write_text("".join(json.dumps(frame) + "\n" for _, frame in frames))
        self.frame_count()


def edit_output_scan(controls, header, output):
    wait = controls.wait
    background = controls.screenshot().getpixel((20, 700))
    controls.click(573, header)
    wait(
        lambda: controls.screenshot().getpixel((20, 700)) != background,
        "output scan dialog opened",
    )

    def surface_painted():
        blank_header = controls.screenshot().crop((311, 338, 396, 363)).convert("L")
        return sum(blank_header.histogram()[246:]) * 10 > blank_header.width * blank_header.height * 9

    wait(surface_painted, "output scan dialog surface painted")
    for x, y in [(392, 377), (278, 404)]:
        value_box = (306, y - 7, 346, y + 7)
        wait(
            lambda box=value_box: any(
                max(color) < 100 for _, color in controls.screenshot().crop(box).getcolors(1024)
            ),
            "scan value painted",
        )
        before = controls.screenshot()
        controls.click(x, y)
        wait(
            lambda before=before, box=value_box: controls.changed_region(before, box),
            "scan stepper changed its numeric value",
        )
    controls.screenshot().save(output / "tcp-common-settings.png")
    controls.click(420, 346)
    wait(lambda: controls.screenshot().getpixel((20, 700)) == background, "output scan dialog closed")


def drive(app, controls, endpoint, capture, output, port):
    wait = controls.wait
    wait(controls.painted, "native GPUI window painted")
    wait(lambda: media_ready(endpoint), "real paused mpv ready")
    controls.window.configure(height=760)
    controls.display.sync()
    wait(lambda: controls.window.get_geometry().height == 760, "native viewport resized")
    wait(lambda: min(controls.screenshot().getpixel((500, 720))) > 225, "resized viewport painted")
    wait(controls.locate_strips, "media and output strips painted")
    controls.click(25, 99)
    wait(controls.connected, "native mpv source connected")
    header = controls.output_y
    wait(lambda: SerialProbe.status(controls, header, False), "resting TCP card")

    panel = (35, header + 71, 333, header + 100)
    controls.move(420, header + 80)
    expanded_tcp = controls.screenshot()
    add_output(controls, header, "Serial")
    wait(
        lambda: any(
            max(color) < 100
            for _, color in controls.screenshot().crop((133, header - 13, 187, header)).getcolors()
        ),
        "new Serial tab paints after the existing TCP tab",
    )
    select_output(controls, header, 1)
    wait(lambda: SerialProbe.settings_expanded(controls, header), "new Serial inherits expanded output")
    controls.screenshot().save(output / "tcp-to-serial-expanded.png")
    controls.click(577, header + 36)
    wait(lambda: not SerialProbe.settings_expanded(controls, header), "Serial collapses shared output")
    select_output(controls, header, 0)
    controls.move(420, header + 80)
    wait(lambda: controls.changed_region(expanded_tcp, panel), "TCP also shows collapsed output")
    controls.screenshot().save(output / "serial-to-tcp-collapsed.png")
    controls.click(577, header + 36)
    controls.move(420, header + 80)
    wait(lambda: not controls.changed_region(expanded_tcp, panel), "TCP reopens its original fields")
    select_output(controls, header, 1)
    wait(lambda: SerialProbe.settings_expanded(controls, header), "Serial inherits re-expanded output")
    controls.click(201, header - 9)
    wait(
        lambda: not controls.changed_region(expanded_tcp, panel), "TCP remains expanded after Serial removal"
    )
    edit_output_scan(controls, header, output)

    def focused(border):
        y = header + 84
        return any(
            color == (37, 99, 235)
            for _, color in controls.screenshot().crop((border - 2, y - 2, border + 3, y + 3)).getcolors()
        )

    def focus_input(x, border):
        if focused(border):
            return True
        controls.click(x, header + 84)
        return False

    for x, border, value in [(145, 95, "localhost"), (269, 254, str(port))]:
        wait(lambda x=x, border=border: focus_input(x, border), "TCP endpoint input focused")
        controls.replace_text(value)
    controls.press("Tab")
    wait(
        lambda: not focused(254),
        "TCP port edit committed",
    )
    controls.click(25, header + 36)
    wait(lambda: SerialProbe.status(controls, header, True), "connected by the native TCP toolbar")

    def seek(seconds, target):
        start = capture.frame_count()
        execute(endpoint, ["set_property", "time-pos", str(seconds)])
        wait(lambda: capture.reached(start, target), f"exact TCP target {target}")

    seek(5, 3200)
    seek(20, 6799)
    controls.screenshot().save(output / "tcp-connected.png")

    def automatic_enabled():
        icon = controls.screenshot().crop((56, header + 26, 74, header + 46))
        return sum(count for count, color in icon.getcolors() if max(color) < 64) > 5

    controls.click(62, header + 36)
    wait(automatic_enabled, "TCP Auto-connect paints enabled")
    capture.finish_write_side()

    def reconnected():
        capture.frame_count()
        return capture.sessions == 2 and capture.closed == 1

    wait(reconnected, "TCP peer EOF observed and automatic reconnect established")
    wait(lambda: SerialProbe.status(controls, header, True), "TCP auto-connect state painted")
    seek(5, 3200)
    controls.screenshot().save(output / "tcp-reconnected.png")
    controls.close()
    wait(lambda: app.poll() is not None, "closed native window while TCP was connected")
    assert app.returncode == 0

    def closed():
        capture.frame_count()
        return capture.closed == 2

    wait(closed, "TCP stream closed with the application")


def remove_restored_target(app, controls, capture, output):
    wait = controls.wait
    wait(controls.painted, "restarted GPUI window painted")
    controls.window.configure(height=760)
    controls.display.sync()
    wait(lambda: controls.window.get_geometry().height == 760, "restarted viewport resized")
    wait(lambda: min(controls.screenshot().getpixel((500, 720))) > 225, "restarted viewport painted")
    wait(controls.locate_strips, "restarted output strip painted")
    header = controls.output_y
    wait(lambda: SerialProbe.status(controls, header, True), "saved TCP target auto-connected")
    capture.frame_count()
    assert capture.sessions == 3 and capture.closed == 2
    controls.click(101, header - 9)

    def removed():
        capture.frame_count()
        return capture.closed == 3 and not SerialProbe.status(controls, header, True)

    wait(removed, "removed the active TCP target and joined its worker")
    add_output(controls, header, "TCP")
    wait(lambda: SerialProbe.status(controls, header, False), "fresh TCP target added")
    controls.screenshot().save(output / "tcp-fresh-target.png")
    deadline = monotonic() + 5.1

    def silent():
        capture.frame_count()
        assert capture.sessions == 3, "a fresh target reconnected to the removed endpoint"
        return monotonic() >= deadline

    wait(silent, "no connection during another scan interval")
    controls.close()
    wait(lambda: app.poll() is not None, "closed after replacing the TCP target")
    assert app.returncode == 0


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-tcp-output-") as temporary, ExitStack() as stack:
        directory = Path(temporary)
        endpoint = directory / "mpv.sock"
        media = create_media(directory, "tcp fixture.wav")
        config = directory / "config"
        settings_file = config / "rustyfunplayer/settings.json"
        settings_file.parent.mkdir(parents=True)
        runtime = directory / "runtime"
        runtime.mkdir(mode=0o700)
        settings_file.write_text(
            json.dumps(
                {
                    "source_visible": True,
                    "mpv_endpoint": str(endpoint),
                    "mpv_auto_start": False,
                    "selected_output": "tcp",
                    "motion": {"L0": {"auto_home_enabled": False, "interpolation": "step"}},
                    "tcp": {
                        "visible": True,
                        "expanded": True,
                        "dirty_only": False,
                        "additional_elapsed_ms": 14.375,
                        "axes": {"L0": {"minimum": 0.2, "maximum": 0.8}},
                    },
                }
            )
        )
        listener = stack.enter_context(socket.socket())
        listener.bind(("127.0.0.1", 0))
        listener.listen(5)
        port = listener.getsockname()[1]
        capture = StreamPeer(listener)
        stack.callback(capture.stop)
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
            drive(app, controls, endpoint, capture, args.output, port)
            settings = json.loads(settings_file.read_text())
            assert settings["selected_output"] == "tcp"
            assert settings["output_expanded"] is True
            assert settings["tcp"]["host"] == "localhost" and settings["tcp"]["port"] == port
            assert settings["tcp"]["auto_connect"] is True
            assert settings["tcp"]["additional_elapsed_ms"] == 14.375
            assert settings["udp"]["host"] == "tcode.local" and settings["udp"]["port"] == 8000
            assert settings["output_scan"] == {"delay_ms": 2600, "interval_ms": 4900}
            assert settings["source_scan"] == {"delay_ms": 2500, "interval_ms": 5000}
        finally:
            if not controls.closed:
                controls.screenshot().save(args.output / "last-state.png")
            capture.save(args.output)
        restarted = stack.enter_context(
            process([str(args.binary)], environment, args.output / "restarted.log")
        )
        controls = Controls(set(), args.timeout)
        stack.callback(controls.display.close)
        try:
            remove_restored_target(restarted, controls, capture, args.output)
            settings = json.loads(settings_file.read_text())
            assert settings["tcp"]["host"] == "127.0.0.1" and settings["tcp"]["port"] == 8080
            assert settings["tcp"]["auto_connect"] is False
            assert settings["tcp"]["additional_elapsed_ms"] == 0.0
            assert settings["output_expanded"] is True
            assert settings["tcp"]["expanded"] is True
            assert settings["output_scan"] == {"delay_ms": 2600, "interval_ms": 4900}
        finally:
            if not controls.closed:
                controls.screenshot().save(args.output / "restart-last-state.png")
            capture.save(args.output)
    print("PASS native TCP FixedUpdate with real mpv, exact TCode, automatic reconnect and saved endpoint")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=lambda path: Path(path).resolve())
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--timeout", type=float, default=40.0)
    arguments = parser.parse_args()
    arguments.output.mkdir(parents=True, exist_ok=True)
    exercise(arguments)
