#!/usr/bin/env python3
"""Drive TCP-upgraded WebSocket output through native GPUI and real mpv."""

import argparse
import base64
import hashlib
import json
import os
import socket
import socketserver
import ssl
import subprocess
import sys
import tempfile
import threading
from contextlib import ExitStack
from pathlib import Path
from time import monotonic

from mpv import execute
from serial_probe import SerialProbe
from smoke_shortcut_x11 import process
from smoke_udp_x11 import COMMAND
from smoke_vlc_x11 import create_media
from smoke_x11 import Controls, media_ready, wait_for_window_manager

PATH = "/axis?units=normalized"
PING = b"probe"


class TCodeHandler(socketserver.StreamRequestHandler):
    """Verify actual RFC 6455 wire bytes using only the socket stream."""

    def handle(self):
        assert self.rfile.readline(4096) == f"GET {PATH} HTTP/1.1\r\n".encode()
        headers = {}
        for _ in range(32):
            line = self.rfile.readline(4096)
            if line == b"\r\n":
                break
            key, value = line.rstrip().split(b":", 1)
            headers[key.lower()] = value.strip()
        else:
            raise AssertionError("unterminated WebSocket upgrade")
        assert headers[b"upgrade"].lower() == b"websocket"
        assert headers[b"sec-websocket-version"] == b"13"
        key = headers[b"sec-websocket-key"] + b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11"
        accept = base64.b64encode(hashlib.sha1(key, usedforsecurity=False).digest())
        self.wfile.write(
            b"HTTP/1.1 101 Switching Protocols\r\n"
            b"Connection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Accept: " + accept + b"\r\n\r\n"
        )
        self.wfile.write(bytes([0x89, len(PING)]) + PING)
        self.server.connections += 1
        while True:
            first, second = self.read_exact(2)
            assert first & 0xF0 == 0x80 and second & 0x80
            opcode = first & 0xF
            length = second & 0x7F
            if length in (126, 127):
                length = int.from_bytes(self.read_exact(2 if length == 126 else 8), "big")
            assert length <= 8192
            mask = self.read_exact(4)
            payload = bytes(byte ^ mask[index % 4] for index, byte in enumerate(self.read_exact(length)))
            if opcode == 0xA:
                assert payload == PING
                self.server.pongs += 1
            elif opcode == 0x8:
                assert payload == b"\x03\xe8", f"Expected normal Close 1000, got {payload.hex()}"
                self.server.closed += 1
                return
            else:
                assert opcode == 1, f"Expected text frame, got opcode {opcode}"
                self.server.record(payload)

    def read_exact(self, length):
        data = self.rfile.read(length)
        assert len(data) == length, "WebSocket peer ended within a message or before Close"
        return data


class TCodePeer(socketserver.TCPServer):
    def __init__(self, tls, ipv6, *, polled=False):
        self.address_family = socket.AF_INET6 if ipv6 else socket.AF_INET
        super().__init__(("::1" if ipv6 else "127.0.0.1", 0), TCodeHandler)
        self.tls = tls
        self.polled = polled
        self.connections = 0
        self.pongs = 0
        self.closed = 0
        self.frames = []
        self.error = None

    def get_request(self):
        peer, address = super().get_request()
        try:
            peer.settimeout(30)
            if self.tls is not None:
                peer = self.tls.wrap_socket(peer, server_side=True)
            return peer, address
        except OSError:
            peer.close()
            raise

    def handle_error(self, _socket, _address):
        self.error = sys.exception()

    def record(self, raw):
        payload = raw.decode("ascii")
        assert payload.endswith("\n") and payload.count("\n") == 1
        commands = [COMMAND.fullmatch(command) for command in payload[:-1].split(" ")]
        assert all(commands), f"Invalid TCode text {payload!r}"
        assert all((match[3] is not None) == self.polled for match in commands), (
            "Unexpected WebSocket timing suffix"
        )
        axes = {match[1]: int(match[2]) for match in commands}
        assert len(axes) == len(commands) == (1 if self.polled else 6)
        assert 2000 <= axes["L0"] <= 7999
        assert len(self.frames) < 100_000
        self.frames.append((axes["L0"], {"time": monotonic(), "data": payload}))

    def status(self, predicate):
        assert self.error is None, repr(self.error)
        return predicate()

    def save(self, output):
        (output / "websocket-wire.jsonl").write_text(
            "".join(json.dumps(frame) + "\n" for _, frame in self.frames)
        )


def tls_context(directory, ipv6):
    # Issue a separate server certificate from a throwaway CA and trust only
    # that CA. crates/rfp-adapters/tests/native_tls.rs covers the self-signed
    # CA:TRUE certificate that is also its own trust anchor.
    authority_key = directory / "fixture-ca-key.pem"
    authority = directory / "fixture-ca.pem"
    private_key = directory / "fixture-key.pem"
    certificate = directory / "fixture-cert.pem"

    def openssl(*arguments):
        subprocess.run(["openssl", *arguments], check=True, capture_output=True)

    common = ["req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1"]
    openssl(*common, "-subj", "/CN=MFP fixture CA", "-keyout", str(authority_key), "-out", str(authority))
    openssl(
        *common,
        "-subj",
        "/CN=localhost",
        "-CA",
        str(authority),
        "-CAkey",
        str(authority_key),
        "-addext",
        "subjectAltName=IP:::1" if ipv6 else "subjectAltName=DNS:localhost",
        "-addext",
        "basicConstraints=critical,CA:FALSE",
        "-keyout",
        str(private_key),
        "-out",
        str(certificate),
    )
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain(certificate, private_key)
    return context, authority


def prepare_view(controls):
    wait = controls.wait
    wait(controls.painted, "native GPUI window painted")
    controls.window.configure(height=760)
    controls.display.sync()
    wait(lambda: controls.window.get_geometry().height == 760, "native viewport resized")
    wait(lambda: min(controls.screenshot().getpixel((500, 720))) > 225, "resized viewport painted")
    wait(controls.locate_strips, "native media and output strips")
    return controls.output_y


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-websocket-output-") as temporary, ExitStack() as stack:
        directory = Path(temporary)
        runtime = directory / "runtime"
        runtime.mkdir(mode=0o700)
        config = directory / "config"
        settings_file = config / "rustyfunplayer/settings.json"
        settings_file.parent.mkdir(parents=True)
        environment = dict(os.environ, XDG_CONFIG_HOME=str(config), XDG_RUNTIME_DIR=str(runtime))
        tls, certificate = tls_context(directory, args.ipv6) if args.tls else (None, None)
        if certificate:
            environment["SSL_CERT_FILE"] = str(certificate)
        scheme = "wss" if tls else "ws"
        peer = stack.enter_context(TCodePeer(tls, args.ipv6))
        server = threading.Thread(target=peer.serve_forever, name="tcode-websocket-peer", daemon=True)
        server.start()
        stack.callback(server.join)
        stack.callback(peer.shutdown)
        host = "[::1]" if args.ipv6 else "localhost"
        root = f"{scheme}://{host}:{peer.server_address[1]}"
        endpoint = directory / "mpv.sock"
        media = create_media(directory, "websocket fixture.wav")
        settings_file.write_text(
            json.dumps(
                {
                    "source_visible": True,
                    "mpv_endpoint": str(endpoint),
                    "mpv_auto_start": False,
                    "selected_output": "websocket",
                    "motion": {"L0": {"auto_home_enabled": False, "interpolation": "step"}},
                    "websocket": {
                        "visible": True,
                        "expanded": True,
                        "uri": root + "/ws",
                        "dirty_only": False,
                        "offload_elapsed_time": True,
                        "axes": {"L0": {"minimum": 0.2, "maximum": 0.8}},
                    },
                }
            )
        )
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
        wait = controls.wait
        try:
            header = prepare_view(controls)
            wait(lambda: media_ready(endpoint), "real paused mpv ready")
            controls.click(25, 99)
            wait(controls.connected, "real mpv source connected")
            wait(lambda: SerialProbe.status(controls, header, False), "planned WebSocket card visible")

            def path_focused():
                field = controls.screenshot().crop((362, header + 72, 515, header + 96))
                return any(color == (37, 99, 235) for _, color in field.getcolors(4096))

            controls.click(420, header + 84)
            wait(path_focused, "WebSocket path input focused")
            controls.replace_text(PATH)
            controls.press("Tab")
            wait(
                lambda: not path_focused(),
                "WebSocket path edit committed",
            )
            controls.click(25, header + 36)
            wait(lambda: peer.status(lambda: peer.pongs == 1), "native handshake and masked Pong")
            wait(lambda: SerialProbe.status(controls, header, True), "WebSocket connected")
            for seconds, target in [(5, 3200), (20, 6799)]:
                length = len(peer.frames)
                execute(endpoint, ["set_property", "time-pos", str(seconds)])
                wait(
                    lambda length=length, target=target: peer.status(
                        lambda: any(value == target for value, _ in peer.frames[length:])
                    ),
                    f"exact WebSocket TCode {target}",
                )
            controls.screenshot().save(args.output / "websocket-connected.png")
            controls.click(62, header + 36)
            controls.close()
            wait(lambda: app.poll() is not None, "application joined WebSocket output")
            assert app.returncode == 0
            wait(lambda: peer.status(lambda: peer.closed == 1), "normal Close 1000 reached peer")
            saved = json.loads(settings_file.read_text())
            assert saved["websocket"]["uri"] == root + PATH and saved["websocket"]["auto_connect"]
            assert saved["websocket"]["interval_ms"] == 16
        finally:
            if not controls.closed:
                controls.screenshot().save(args.output / "last-state.png")
            peer.save(args.output)

        restarted = stack.enter_context(
            process([str(args.binary)], environment, args.output / "restarted.log")
        )
        controls = Controls(set(), args.timeout)
        stack.callback(controls.display.close)
        try:
            header = prepare_view(controls)
            controls.wait(lambda: peer.status(lambda: peer.pongs == 2), "saved endpoint auto-connected")
            controls.wait(lambda: SerialProbe.status(controls, header, True), "restarted WebSocket connected")
            controls.screenshot().save(args.output / "websocket-restarted.png")
            controls.close()
            controls.wait(lambda: restarted.poll() is not None, "restarted app closed")
            assert restarted.returncode == 0
            controls.wait(lambda: peer.status(lambda: peer.closed == 2), "second normal close reached peer")
        finally:
            if not controls.closed:
                controls.screenshot().save(args.output / "restart-last-state.png")
            peer.save(args.output)
    print(f"PASS native {scheme} FixedUpdate, exact real-mpv TCode, Pong, normal close and restored URI")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=lambda path: Path(path).resolve())
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--timeout", type=float, default=45.0)
    parser.add_argument("--tls", action="store_true")
    parser.add_argument("--ipv6", action="store_true")
    arguments = parser.parse_args()
    arguments.output.mkdir(parents=True, exist_ok=True)
    exercise(arguments)
