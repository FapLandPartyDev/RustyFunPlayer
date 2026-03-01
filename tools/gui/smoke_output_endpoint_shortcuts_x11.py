#!/usr/bin/env python3
"""Exercise indexed output address shortcuts with real mpv and loopback TCode."""

import argparse
import json
import os
import socket
import tempfile
from contextlib import ExitStack
from pathlib import Path
from threading import Event, Thread

from mpv import execute, query
from serial_probe import SerialProbe, add_output, output_tab_selected, select_output
from smoke_media_shortcuts_x11 import SET_SPEED, chain
from smoke_shortcut_x11 import connect, press_button, process
from smoke_tcp_x11 import StreamPeer
from smoke_udp_x11 import Datagrams
from smoke_vlc_x11 import create_media
from smoke_websocket_x11 import PATH, TCodePeer
from smoke_x11 import Controls, wait_for_window_manager

TRANSPORTS = {
    "tcp": ("TCP", "Endpoint", "localhost"),
    "udp": ("UDP", "Endpoint", "localhost:0"),
    "pipe": ("Pipe", "PipeName", ""),
    "websocket": ("WebSocket", "Uri", "http://127.0.0.1"),
}


class WebSocketGate(TCodePeer):
    def __init__(self):
        super().__init__(None, False)
        self.accepted = Event()
        self.release = Event()

    def get_request(self):
        peer, address = super().get_request()
        self.accepted.set()
        if not self.release.wait(30):
            peer.close()
            raise OSError("WebSocket gate timed out")
        return peer, address


def start_websocket(stack, peer):
    stack.enter_context(peer)
    thread = Thread(target=peer.serve_forever, daemon=True)
    thread.start()
    stack.callback(thread.join)
    stack.callback(peer.shutdown)
    if isinstance(peer, WebSocketGate):
        stack.callback(peer.release.set)
    return f"ws://127.0.0.1:{peer.server_address[1]}{PATH}"


def make_peer(stack, transport, root, name):
    if transport == "websocket":
        peer = TCodePeer(None, False)
        uri = start_websocket(stack, peer)
        return (
            uri,
            {"uri": uri, "offload_elapsed_time": True},
            lambda: peer.status(lambda: [value for value, _ in peer.frames]),
        )
    family = socket.AF_UNIX if transport == "pipe" else socket.AF_INET
    kind = socket.SOCK_DGRAM if transport == "udp" else socket.SOCK_STREAM
    listener = stack.enter_context(socket.socket(family, kind))
    if transport == "pipe":
        listener.bind(str(root / f"CoreFxPipe_{name}"))
        action_value, address = name, {"pipe_name": name}
    else:
        listener.bind(("127.0.0.1", 0))
        port = listener.getsockname()[1]
        action_value, address = f"InterNetwork/127.0.0.1:{port}", {"host": "127.0.0.1", "port": port}
    if transport == "udp":
        peer = Datagrams(listener)

        def stroke_values():
            peer.drain()
            return [axes["L0"] for axes, _, _ in peer.frames]
    else:
        listener.listen(5)
        peer = StreamPeer(listener, read_only=transport == "pipe", minimum_duration_ms=0)
        stack.callback(peer.stop)

        def stroke_values():
            peer.frame_count()
            return [axes["L0"] for axes, _ in peer.frames]

    return action_value, address, stroke_values


def configured(address):
    return {
        **address,
        "visible": True,
        "dirty_only": False,
        "axes": {"L0": {"minimum": 0.2, "maximum": 0.8}},
    }


def run_app(stack, args, env, serial, endpoint, label):
    app = stack.enter_context(process([str(args.binary)], env, args.output / f"{label}.log"))
    ui = Controls(set(), args.timeout)
    stack.callback(ui.display.close)

    def capture_failure():
        if not ui.closed:
            ui.screenshot().save(args.output / f"{label}-last.png")

    stack.callback(capture_failure)
    connect(ui, endpoint, serial, args.output / f"{label}-serial-failure.png")
    return app, ui


def close_app(app, ui):
    ui.close()
    ui.wait(lambda: app.poll() is not None, "normal application exit")
    assert app.returncode == 0


def seek(ui, endpoint, seconds, expected, quiet=()):
    starts = [(peer, len(peer())) for peer in expected]
    quiet_counts = [(peer, len(peer())) for peer in quiet]
    execute(endpoint, ["set_property", "time-pos", seconds])
    stroke = {5: 3200, 20: 6799}[seconds]
    ui.wait(lambda: all(stroke in peer()[count:] for peer, count in starts), f"exact L0 {stroke}")
    assert all(len(peer()) == count for peer, count in quiet_counts), "an unselected peer received motion"


def run(args):
    transport = args.transport
    target, field, invalid = TRANSPORTS[transport]
    with tempfile.TemporaryDirectory(prefix="rfp-endpoint-shortcuts-") as temporary, ExitStack() as stack:
        root = Path(temporary)
        config = root / "config"
        profile = config / "rustyfunplayer/settings.json"
        runtime = root / "runtime"
        runtime.mkdir(mode=0o700)
        endpoint = root / "mpv.sock"
        media = create_media(root, "indexed output endpoints.wav")
        _, primary_address, primary = make_peer(stack, transport, root, "primary")
        old_value, old_address, old = make_peer(stack, transport, root, "old")
        new_value, new_address, new = make_peer(stack, transport, root, "new")
        serial = SerialProbe(config, args.output)
        stack.callback(serial.close)
        data = json.loads(profile.read_text())
        data["serial"].update(visible=True, dirty_only=False)
        connect_primary = f"{target}/0::Connection::Connect"
        connect_indexed = f"{target}/1::Connection::Connect"
        disconnect_indexed = f"{target}/1::Connection::Disconnect"
        set_address = f"{target}/1::{field}::Set"
        shortcuts = [
            chain("JOIN", (connect_primary, None), (connect_indexed, None), (SET_SPEED, 1.25)),
            chain("CHANGE", (set_address, new_value), (SET_SPEED, 1.5)),
            chain(
                "REJOIN",
                (set_address, invalid),
                (disconnect_indexed, None),
                (connect_indexed, None),
                (SET_SPEED, 1.75),
            ),
            chain("RESTORE", (set_address, old_value), (SET_SPEED, 2.0)),
        ]
        order = [
            {"kind": kind, "index": index}
            for kind, index in (
                ("serial", 0),
                (transport, 0),
                (transport, 1),
            )
        ]
        gate = None
        if transport == "tcp":
            gate = WebSocketGate()
            data["websocket"] = configured(
                {"uri": start_websocket(stack, gate), "offload_elapsed_time": True}
            )
            order.append({"kind": "websocket", "index": 0})
            shortcuts.extend(
                [
                    chain("LEAVE", (disconnect_indexed, None), (SET_SPEED, 1.375)),
                    chain(
                        "STALE",
                        ("WebSocket/0::Connection::Connect", None),
                        (set_address, new_value),
                        (SET_SPEED, 2.25),
                    ),
                ]
            )
        data.update(
            source_visible=True,
            mpv_auto_start=False,
            mpv_endpoint=str(endpoint),
            selected_output="serial",
            output_order=order,
            output_expanded=True,
            allow_window_resize=True,
            window_height=760,
            auto_skip={"enabled": False},
            motion={"L0": {"auto_home_enabled": False, "interpolation": "step"}},
            network_instances={transport: {"1": configured(old_address)}},
            shortcuts={"buttons": shortcuts},
        )
        data[transport] = configured(primary_address)
        profile.write_text(json.dumps(data))
        env = dict(os.environ, TMPDIR=str(root), XDG_CONFIG_HOME=str(config), XDG_RUNTIME_DIR=str(runtime))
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

        with ExitStack() as lifetime:
            app, ui = run_app(lifetime, args, env, serial, endpoint, "first")
            press_button(serial, "JOIN")
            ui.wait(lambda: query(endpoint, "speed") == 1.25, "initial connection actions complete")
            seek(ui, endpoint, 20, (primary, old), quiet=(new,))
            press_button(serial, "CHANGE")
            ui.wait(lambda: query(endpoint, "speed") == 1.5, "address change runs while connected")
            seek(ui, endpoint, 5, (primary, old), quiet=(new,))
            press_button(serial, "REJOIN")
            ui.wait(lambda: query(endpoint, "speed") == 1.75, "invalid edit and explicit reconnect complete")
            seek(ui, endpoint, 20, (primary, new), quiet=(old,))
            press_button(serial, "RESTORE")
            ui.wait(lambda: query(endpoint, "speed") == 2.0, "new future address runs while connected")
            seek(ui, endpoint, 5, (primary, new), quiet=(old,))
            close_app(app, ui)

        saved = json.loads(profile.read_text())
        assert all(saved[transport][key] == value for key, value in primary_address.items())
        indexed = saved["network_instances"][transport]["1"]
        assert all(indexed[key] == value for key, value in old_address.items())
        assert saved["shortcuts"]["buttons"][1]["actions"][0]["value"] == new_value
        (args.output / "saved-profile.json").write_text(json.dumps(saved, indent=2) + "\n")

        with ExitStack() as lifetime:
            app, ui = run_app(lifetime, args, env, serial, endpoint, "restart")
            press_button(serial, "JOIN")
            ui.wait(lambda: query(endpoint, "speed") == 1.25, "restart connects both saved peers")
            seek(ui, endpoint, 20, (primary, old), quiet=(new,))
            if gate is not None:
                press_button(serial, "LEAVE")
                ui.wait(lambda: query(endpoint, "speed") == 1.375, "TCP/1 disconnects before removal")
                press_button(serial, "STALE")
                ui.wait(gate.accepted.is_set, "local WebSocket accept holds the scheduled group")
                header = ui.output_y
                select_output(ui, header, 2)
                ui.click(301, header - 9)
                ui.wait(lambda: output_tab_selected(ui, header, 1), "TCP/1 removed")
                add_output(ui, header, "TCP", keyboard=True)
                ui.wait(lambda: output_tab_selected(ui, header, 3), "fresh TCP reuses index 1")
                gate.release.set()
                ui.wait(lambda: query(endpoint, "speed") == 2.25, "queued group completes after reuse")
            close_app(app, ui)
        if gate is not None:
            recreated = json.loads(profile.read_text())["network_instances"]["tcp"]["1"]
            assert recreated["port"] == 8080, "a queued action modified the replacement TCP/1"
        (args.output / "stroke-values.json").write_text(
            json.dumps({"primary": primary(), "old": old(), "new": new()}) + "\n"
        )
    print(
        f"PASS {target}/1 endpoint shortcut, live peer isolation, invalid input, reconnect, and restart"
        + (" with queued action isolation after index reuse" if gate is not None else "")
    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=30.0)
    parser.add_argument("--transport", choices=TRANSPORTS, required=True)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    run(args)
