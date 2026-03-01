#!/usr/bin/env python3
"""Exercise native Pipe FixedUpdate with real mpv and a read-only .NET-style Unix peer."""

import argparse
import json
import os
import socket
import tempfile
from contextlib import ExitStack
from pathlib import Path

from mpv import execute, query
from serial_probe import SerialProbe
from smoke_shortcut_x11 import process
from smoke_tcp_x11 import StreamPeer
from smoke_vlc_x11 import create_media
from smoke_websocket_x11 import prepare_view
from smoke_x11 import Controls, media_ready, wait_for_window_manager

PIPE = "rfp-fixture"


def drive(app, controls, endpoint, capture, output):
    wait = controls.wait
    header = prepare_view(controls)
    wait(lambda: media_ready(endpoint), "real mpv ready")
    controls.click(25, 99)
    wait(controls.connected, "real mpv source connected")
    wait(lambda: SerialProbe.status(controls, header, False), "Pipe toolbar painted")
    focus = (105, header + 84)
    controls.click(165, header + 84)
    controls.replace_text(PIPE, focus_point=focus)
    controls.press("Tab")
    wait(lambda: controls.screenshot().getpixel(focus) != (37, 99, 235), "Pipe name edit committed")
    controls.click(25, header + 36)
    wait(lambda: SerialProbe.status(controls, header, True), "connected to read-only pipe")

    def seek(seconds, target):
        start = capture.frame_count()
        execute(endpoint, ["set_property", "time-pos", str(seconds)])
        wait(
            lambda: query(endpoint, "time-pos") == seconds and capture.reached(start, target),
            f"exact Pipe target {target} after seeking to {seconds}s",
        )

    seek(20, 6799)
    seek(5, 3200)
    seek(20, 6799)
    controls.screenshot().save(output / "pipe-connected.png")
    controls.click(62, header + 36)
    capture.close()
    wait(lambda: capture.frame_count() and capture.sessions == 2, "Pipe peer reconnect")
    wait(lambda: SerialProbe.status(controls, header, True), "reconnected Pipe toolbar painted")
    seek(5, 3200)
    controls.close()
    wait(lambda: app.poll() is not None, "joined Pipe worker on window close")
    assert app.returncode == 0
    wait(lambda: capture.frame_count() and capture.closed == 1, "Pipe peer observed EOF")


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-pipe-") as temporary, ExitStack() as stack:
        directory = Path(temporary)
        endpoint = directory / "mpv.sock"
        media = create_media(directory, "pipe fixture.wav")
        config = directory / "config" / "rustyfunplayer" / "settings.json"
        config.parent.mkdir(parents=True)
        runtime = directory / "runtime"
        runtime.mkdir(mode=0o700)
        config.write_text(
            json.dumps(
                {
                    "source_visible": True,
                    "mpv_endpoint": str(endpoint),
                    "mpv_auto_start": False,
                    "selected_output": "pipe",
                    "motion": {"L0": {"auto_home_enabled": False, "interpolation": "step"}},
                    "pipe": {
                        "visible": True,
                        "expanded": True,
                        "dirty_only": False,
                        "additional_elapsed_ms": 14.375,
                        "axes": {"L0": {"minimum": 0.2, "maximum": 0.8}},
                    },
                }
            )
        )
        listener = stack.enter_context(socket.socket(socket.AF_UNIX))
        listener.bind(str(directory / f"CoreFxPipe_{PIPE}"))
        listener.listen(5)
        capture = StreamPeer(listener, read_only=True)
        stack.callback(capture.stop)
        env = dict(
            os.environ,
            TMPDIR=str(directory),
            XDG_CONFIG_HOME=str(config.parent.parent),
            XDG_RUNTIME_DIR=str(runtime),
        )
        stack.enter_context(process(["openbox", "--sm-disable"], env, args.output / "openbox.log"))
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
                env,
                args.output / "mpv.log",
            )
        )
        app = stack.enter_context(process([str(args.binary)], env, args.output / "app.log"))
        controls = Controls(set(), args.timeout)
        stack.callback(controls.display.close)
        try:
            drive(app, controls, endpoint, capture, args.output)
            saved = json.loads(config.read_text())
            assert saved["selected_output"] == "pipe"
            assert saved["pipe"]["pipe_name"] == PIPE and saved["pipe"]["auto_connect"]
            assert saved["tcp"]["host"] == "127.0.0.1" and saved["tcp"]["port"] == 8080
        finally:
            if not controls.closed:
                controls.screenshot().save(args.output / "last-state.png")
            capture.save(args.output, "pipe-wire.jsonl")
        app = stack.enter_context(process([str(args.binary)], env, args.output / "restarted.log"))
        controls = Controls(set(), args.timeout)
        stack.callback(controls.display.close)
        try:
            header = prepare_view(controls)
            controls.wait(
                lambda: (
                    capture.frame_count()
                    and capture.sessions == 3
                    and SerialProbe.status(controls, header, True)
                ),
                "saved named pipe reconnected after restart",
            )
            controls.screenshot().save(args.output / "pipe-restarted.png")
            controls.close()
            controls.wait(lambda: app.poll() is not None, "restarted app exited cleanly")
            assert app.returncode == 0
            controls.wait(lambda: capture.frame_count() and capture.closed == 2, "restarted stream closed")
        finally:
            if not controls.closed:
                controls.screenshot().save(args.output / "restart-last-state.png")
            capture.save(args.output, "pipe-wire.jsonl")
    print("PASS native Pipe FixedUpdate with real mpv, exact TCode, reconnect and persisted pipe name")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=lambda path: Path(path).resolve())
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--timeout", default=45.0, type=float)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    exercise(args)
