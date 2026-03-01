#!/usr/bin/env python3
"""Replay real mpv through timed TCode network outputs."""

import argparse
import json
import os
import socket
import tempfile
from contextlib import ExitStack
from pathlib import Path
from threading import Thread
from time import sleep

from mpv import execute, query
from serial_probe import SerialProbe
from smoke_shortcut_x11 import process
from smoke_tcp_x11 import StreamPeer
from smoke_udp_x11 import Datagrams
from smoke_vlc_x11 import create_media
from smoke_websocket_x11 import PATH as OUTPUT_PATH
from smoke_websocket_x11 import TCodePeer, prepare_view, tls_context
from smoke_x11 import Controls, media_ready, wait_for_window_manager


def configure_timing(controls, header, output):
    left = 321
    before = controls.screenshot()
    popup = (left + 2, header + 65, left + 270, header + 170)
    controls.click(536, header + 36)
    controls.wait(lambda: controls.changed_region(before, popup), "native Update settings opened")
    fixed = controls.screenshot()
    choices = (left + 89, header + 106, left + 229, header + 158)
    controls.click(left + 129, header + 87)
    controls.wait(lambda: controls.changed_region(fixed, choices), "update mode choices painted")
    controls.press("Down")
    controls.press("Down")
    controls.press("Return")
    controls.wait(
        lambda: controls.changed_region(fixed, (left + 99, header + 78, left + 164, header + 96)),
        "PolledUpdate selected",
    )
    controls.click(left + 156, header + 108)
    controls.replace_text("50", focus_point=(left + 132, header + 108))
    controls.press("Return")
    controls.screenshot().save(output / "update-settings.png")
    controls.press("Escape")
    controls.move(590, 700)
    controls.wait(lambda: not controls.changed_region(before, popup), "Update settings closed")


def open_socket(stack, root, transport):
    server = stack.enter_context(
        socket.socket(
            socket.AF_UNIX if transport == "pipe" else socket.AF_INET,
            socket.SOCK_DGRAM if transport == "udp" else socket.SOCK_STREAM,
        )
    )
    if transport == "pipe":
        server.bind(str(root / "CoreFxPipe_polled-test"))
        return server, {"pipe_name": "polled-test"}
    server.bind(("127.0.0.1", 0))
    return server, {"host": "127.0.0.1", "port": server.getsockname()[1]}


def run(args):
    args.output.mkdir(parents=True, exist_ok=True)
    with (
        tempfile.TemporaryDirectory(prefix=f"rfp-{args.transport}-polled-") as temporary,
        ExitStack() as stack,
    ):
        root = Path(temporary)
        datagram = args.transport == "udp"
        websocket = args.transport == "websocket"
        certificate = None
        if websocket:
            tls, certificate = tls_context(root, False) if args.tls else (None, None)
            peer = stack.enter_context(TCodePeer(tls, False, polled=True))
            thread = Thread(target=peer.serve_forever, daemon=True)
            thread.start()
            stack.callback(thread.join)
            stack.callback(peer.shutdown)
            stack.callback(peer.save, args.output)
            scheme = "wss" if args.tls else "ws"
            address = {"uri": f"{scheme}://localhost:{peer.server_address[1]}{OUTPUT_PATH}"}

            def frame_count():
                return peer.status(lambda: len(peer.frames))

            def reaches(after, value):
                frame_count()
                return any(target == value for target, _ in peer.frames[after:])
        elif datagram:
            server, address = open_socket(stack, root, args.transport)
            peer = Datagrams(server)
            stack.callback(peer.save, args.output)
            frame_count = peer.drain

            def reaches(after, value):
                return peer.has(after, {"L0": value})
        else:
            server, address = open_socket(stack, root, args.transport)
            server.listen(3)
            peer = StreamPeer(server, read_only=args.transport == "pipe", axes_per_frame=1)
            stack.callback(peer.stop)
            stack.callback(peer.save, args.output, "stream-wire.jsonl")
            frame_count = peer.frame_count
            reaches = peer.reached

        def connected(count):
            if websocket:
                return peer.status(lambda: peer.connections == count and peer.pongs == count)
            return datagram or peer.sessions == count

        def closed(count):
            if websocket:
                return peer.status(lambda: peer.closed == count)
            return datagram or peer.closed == count

        media = create_media(root, "stream-polled.wav")
        media.with_suffix(".funscript").write_text(
            json.dumps(
                {"actions": [{"at": i * 2000, "pos": value} for i, value in enumerate((20, 80, 50, 20, 50))]}
            )
        )
        endpoint = root / "player.sock"
        profile_dir = root / "config"
        settings_file = profile_dir / "rustyfunplayer" / "settings.json"
        settings_file.parent.mkdir(parents=True)
        settings_file.write_text(
            json.dumps(
                {
                    "source_visible": True,
                    "mpv_endpoint": str(endpoint),
                    "mpv_auto_start": False,
                    "selected_output": args.transport,
                    "motion": {"L0": {"auto_home_enabled": False, "interpolation": "step"}},
                    args.transport: {
                        **address,
                        "visible": True,
                        "axes": {
                            axis: {"minimum": 0.2, "maximum": 0.8, "enabled": axis == "L0"}
                            for axis in ("L0", "L1", "L2", "R0", "R1", "R2")
                        },
                    },
                }
            )
        )
        runtime = root / "runtime"
        runtime.mkdir(mode=0o700)
        env = dict(
            os.environ, XDG_CONFIG_HOME=str(profile_dir), XDG_RUNTIME_DIR=str(runtime), TMPDIR=str(root)
        )
        if certificate:
            env["SSL_CERT_FILE"] = str(certificate)
        stack.enter_context(process(["openbox", "--sm-disable"], env, args.output / "wm.log"))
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
        header = prepare_view(controls)
        wait = controls.wait
        wait(lambda: media_ready(endpoint), "real mpv ready")
        configure_timing(controls, header, args.output)
        controls.click(25, header + 36)
        wait(
            lambda: connected(1) and SerialProbe.status(controls, header, True),
            "output connected",
        )
        controls.click(25, 98)
        wait(controls.connected, "mpv attached")
        wait(lambda: reaches(0, 6799), "first timed target")
        assert query(endpoint, "pause") is True
        sleep(0.3)
        assert frame_count() == 1, "paused connection emitted periodic frames"
        execute(endpoint, ["set_property", "time-pos", "4.1000"])
        wait(lambda: reaches(1, 3200), "observed seek selected the new segment")
        controls.click(25, header + 36)
        wait(
            lambda: closed(1) and SerialProbe.status(controls, header, False),
            "output ended and Disconnected painted",
        )
        controls.click(25, header + 36)
        wait(
            lambda: connected(2) and SerialProbe.status(controls, header, True),
            "fresh connection",
        )
        sleep(0.3)
        assert frame_count() == 2, "reconnect repeated a previous segment"
        execute(endpoint, ["set_property", "time-pos", "0.1000"])
        wait(lambda: reaches(2, 6799), "explicit seek produced a fresh move")
        controls.screenshot().save(args.output / "connected.png")
        controls.close()
        wait(lambda: app.poll() is not None, "normal application exit")
        assert app.returncode == 0
        wait(lambda: closed(2), "output closed with the application")
        frame_count()
        assert [frame[-1]["data"] for frame in peer.frames] == [
            "L06799I2050\n",
            "L03200I2050\n",
            "L06799I2050\n",
        ], peer.frames
        persisted = json.loads(settings_file.read_text())[args.transport]
        assert persisted["update_mode"] == "polled" and persisted["additional_polled_duration_ms"] == 50
    print(f"PASS native {args.transport} PolledUpdate with exact mpv segments, reconnect and persistence")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=lambda path: Path(path).resolve())
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--transport", required=True, choices=("tcp", "pipe", "udp", "websocket"))
    parser.add_argument("--tls", action="store_true", help="use a trusted local TLS fixture for WebSocket")
    parser.add_argument("--timeout", type=float, default=45.0)
    run(parser.parse_args())
