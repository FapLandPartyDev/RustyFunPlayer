#!/usr/bin/env python3
"""Drive TCode v0.4 output from real mpv into four live SR6 emulators.

Serial and UDP negotiate TCode v0.4 for PolledUpdate. Serial sends gradient
(`G`) moves and UDP, without a delivery receipt, sends ease (`<`, `>`) moves.
TCP stays PolledUpdate without negotiation and WebSocket uses FixedUpdate.
Each pause sends `DSTOP` to all four. Through MCP the test then identifies
the Serial device (`D1`, `D0`, `D2`), applies the device's saved ranges and
saves the output ranges back (`$L0-0000-9999`). Each emulator compiles the
unchanged motion rules of the original firmware, so its report also checks
the configured ranges, kinematics and command grammar on the device side.
"""

import argparse
import json
import os
import re
import subprocess
import tempfile
import time
from contextlib import ExitStack
from pathlib import Path

from mpv import execute, query
from smoke_mcp import Client
from smoke_mcp import process as bridge_process
from smoke_shortcut_x11 import process
from smoke_vlc_x11 import create_media
from smoke_x11 import wait_for_window_manager

AXES = ("L0", "L1", "L2", "R0", "R1", "R2")
# A turning point every half second, with a monotonic run in the middle.
POSITIONS = (50, 90, 15, 85, 20, 40, 60, 80, 10, 90, 30, 70, 50)
STEP_MS = 500


def wait_for(check, description, timeout):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if result := check():
            return result
        time.sleep(0.05)
    raise AssertionError(f"Timed out waiting for {description}")


class Emulator:
    """One SR6 emulator process with its own wire log and report."""

    def __init__(self, stack, binary, output, name, transport, endpoint):
        self.name = name
        self.directory = output / name
        self.directory.mkdir(parents=True, exist_ok=True)
        self.wire = self.directory / "wire.jsonl"
        self.report_file = self.directory / "report.json"
        command = [
            str(binary),
            f"--{transport}",
            str(endpoint),
            "--wire",
            str(self.wire),
            "--samples",
            str(self.directory / "samples.csv"),
            "--report",
            str(self.report_file),
            # Every move stays inside the configured 10–90 % stroke range.
            "--minimum",
            "L0=1000",
            "--maximum",
            "L0=9000",
        ]
        log = (self.directory / "emulator.log").open("w")
        stack.callback(log.close)
        self.process = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=log, text=True)
        stack.callback(self.stop)
        self.ready = json.loads(self.process.stdout.readline())
        assert self.ready.get("event") == "ready", self.ready

    def endpoint(self, kind):
        return self.ready[kind]

    def lines(self):
        if not self.wire.exists():
            return []
        return [json.loads(line)["data"].strip() for line in self.wire.read_text().splitlines() if line]

    def commands(self):
        return [command for line in self.lines() for command in line.split()]

    def stop(self):
        if self.process.poll() is None:
            self.process.terminate()
            self.process.wait(timeout=10)

    def report(self):
        self.stop()
        return json.loads(self.report_file.read_text())


def axes_settings(enabled):
    return {axis: {"enabled": axis in enabled, "minimum": 0.1, "maximum": 0.9} for axis in AXES}


def check_device(name, report, *, pauses):
    commands = report["commands"]
    assert commands["malformed"] == 0, (name, report["malformed_examples"])
    assert commands["DSTOP"] >= pauses, (name, commands)
    kinematics = report["kinematics"]
    assert kinematics["non_finite_acos"] == 0, (name, kinematics)
    limits = report["limits"]["axes"]["L0"]
    assert not (limits["below_minimum"] or limits["above_maximum"]), (name, report["limits"])
    stroke = report["axes"]["L0"]
    # The stroke followed the script across most of its configured range.
    assert stroke["min"] < 3000 and stroke["max"] > 7000, (name, stroke)
    return commands


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-tcode04-") as temporary, ExitStack() as stack:
        directory = Path(temporary)
        endpoint = directory / "mpv.sock"
        media = create_media(directory, "tcode04.wav", duration=20)
        actions = [{"at": index * STEP_MS, "pos": value} for index, value in enumerate(POSITIONS)]
        media.with_suffix(".funscript").write_text(json.dumps({"actions": actions}))

        serial = Emulator(stack, args.emulator, args.output, "serial", "pty", directory / "tty")
        udp = Emulator(stack, args.emulator, args.output, "udp", "udp", "127.0.0.1:0")
        tcp = Emulator(stack, args.emulator, args.output, "tcp", "tcp", "127.0.0.1:0")
        websocket = Emulator(stack, args.emulator, args.output, "websocket", "ws", "127.0.0.1:0")
        emulators = (serial, udp, tcp, websocket)

        def network(address, **extra):
            host, port = address.rsplit(":", 1)
            return dict(
                visible=True,
                auto_connect=True,
                stop_on_pause=True,
                host=host,
                port=int(port),
                axes=axes_settings({"L0"}),
                **extra,
            )

        config = directory / "config"
        profile = config / "rustyfunplayer"
        profile.mkdir(parents=True)
        settings_file = profile / "settings.json"
        settings_file.write_text(
            json.dumps(
                {
                    # Room for the expanded Serial panel down to its device row.
                    "allow_window_resize": True,
                    "window_height": 1250.0,
                    "source_visible": True,
                    "mpv_endpoint": str(endpoint),
                    "mpv_auto_start": False,
                    "mpv_auto_connect": True,
                    "output_expanded": True,
                    "selected_output": "serial",
                    "motion": {axis: {"auto_home_enabled": False, "interpolation": "pchip"} for axis in AXES},
                    "serial": {
                        "visible": True,
                        "auto_connect": True,
                        "path": str(directory / "tty"),
                        "preserve_pins": True,
                        "update_mode": "polled",
                        "cubic_moves": True,
                        "stop_on_pause": True,
                        "axes": axes_settings({"L0"}),
                    },
                    "udp": network(udp.endpoint("udp"), update_mode="polled", cubic_moves=True),
                    "tcp": network(tcp.endpoint("tcp"), update_mode="polled"),
                    "websocket": {
                        "visible": True,
                        "auto_connect": True,
                        "stop_on_pause": True,
                        "uri": websocket.endpoint("ws"),
                        "axes": axes_settings({"L0"}),
                    },
                }
            )
        )
        runtime = directory / "runtime"
        runtime.mkdir(mode=0o700)
        environment = dict(
            os.environ,
            XDG_CONFIG_HOME=str(config),
            XDG_RUNTIME_DIR=str(runtime),
            XDG_STATE_HOME=str(directory / "state"),
            XDG_DATA_HOME=str(directory / "data"),
        )
        # The test runs on its own X display, even inside a Wayland session.
        environment.pop("WAYLAND_DISPLAY", None)
        stack.enter_context(process(["openbox", "--sm-disable"], environment, args.output / "wm.log"))
        wait_for_window_manager(args.timeout)
        stack.enter_context(
            process(
                [
                    "mpv",
                    "--no-config",
                    "--ao=null",
                    "--vo=null",
                    "--pause",
                    "--keep-open=yes",
                    f"--input-ipc-server={endpoint}",
                    str(media),
                ],
                environment,
                args.output / "mpv.log",
            )
        )
        wait_for(lambda: endpoint.exists() and query(endpoint, "duration"), "mpv ready", args.timeout)
        app = stack.enter_context(process([str(args.binary)], environment, args.output / "app.log"))

        # Serial and UDP negotiate before their first polled move.
        for emulator in (serial, udp):
            wait_for(
                lambda emulator=emulator: "D1" in emulator.commands(), f"{emulator.name} D1", args.timeout
            )
        time.sleep(1.0)

        def play(seconds):
            execute(endpoint, ["set_property", "pause", False])
            wait_for(lambda: query(endpoint, "pause") is False, "mpv playing", args.timeout)
            time.sleep(seconds)
            execute(endpoint, ["set_property", "pause", True])
            wait_for(lambda: query(endpoint, "pause") is True, "mpv paused", args.timeout)

        play(3.0)
        for emulator in emulators:
            wait_for(lambda emulator=emulator: "DSTOP" in emulator.commands(), f"{emulator.name} DSTOP", 5)
        play(2.5)
        for emulator in emulators:
            wait_for(
                lambda emulator=emulator: emulator.commands().count("DSTOP") >= 2,
                f"{emulator.name} second DSTOP",
                5,
            )

        # Identify the Serial device, use its saved ranges and save them back.
        wait_for(lambda: list(runtime.glob("rustyfunplayer/*.sock")), "MCP socket", args.timeout)
        with bridge_process(args.binary, environment, args.output / "bridge.log", "--mcp") as bridge:
            client = Client(bridge)
            client.initialize()
            window = wait_for(lambda: client.window("RustyFunPlayer"), "player window", args.timeout)
            (args.output / "accessibility.json").write_text(json.dumps(client.inspect(window), indent=1))
            before = len(serial.lines())
            client.action(window, "Identify")
            wait_for(
                lambda: (
                    [line for line in serial.lines()[before:] if line.startswith("D")] == ["D1", "D0", "D2"]
                ),
                "sequenced D1, D0 and D2",
                args.timeout,
            )
            client.action(window, "Use device ranges")
            before = len(serial.lines())
            client.action(window, "Save ranges to device")
            wait_for(lambda: "D2" in serial.lines()[before:], "saved ranges listed", args.timeout)
            saves = [line for line in serial.lines()[before:] if line.startswith("$")]
            assert "$L0-0000-9999" in saves, saves
            client.tool("ui_window", window_id=window, operation={"type": "close"})
        wait_for(lambda: app.poll() is not None, "desktop closed", args.timeout)

        serial_report = check_device("serial", serial.report(), pauses=2)
        assert serial_report["gradient"] > 0 and serial_report["save"] >= 1, serial_report
        assert serial_report["D0"] >= 1 and serial_report["D2"] >= 2, serial_report
        udp_report = check_device("udp", udp.report(), pauses=2)
        assert udp_report["ease_both"] + udp_report["ease_in"] + udp_report["ease_out"] > 0, udp_report
        assert udp_report["gradient"] == 0, udp_report
        tcp_report = check_device("tcp", tcp.report(), pauses=2)
        assert tcp_report["interval"] > 0, tcp_report
        assert tcp_report["D1"] == 0 and tcp_report["gradient"] + tcp_report["ease_both"] == 0, tcp_report
        websocket_report = check_device("websocket", websocket.report(), pauses=2)
        # FixedUpdate frames, with the elapsed time offloaded as an interval.
        assert websocket_report["interval"] > 0 and websocket_report["D1"] == 0, websocket_report

        # Serial negotiated despite the firmware's unterminated boot command.
        replies = json.loads(serial.report_file.read_text())["replies"]
        assert replies.get("TCode", 0) >= 2 and replies.get("STOP", 0) >= 2, replies
        eased = [command for command in udp.commands() if re.fullmatch(r"L0\d{4}I\d+[<>]+", command)]
        summary = {
            "serial": serial_report,
            "udp": udp_report,
            "tcp": tcp_report,
            "websocket": websocket_report,
            "eased_examples": eased[:6],
            "gradient_examples": [command for command in serial.commands() if "G" in command][:6],
        }
        (args.output / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
    print("PASS TCode v0.4 negotiation, gradients, eases, DSTOP and device ranges on four live SR6 emulators")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=lambda path: Path(path).resolve())
    parser.add_argument("--emulator", required=True, type=lambda path: Path(path).resolve())
    parser.add_argument("--output", required=True, type=lambda path: Path(path).resolve())
    parser.add_argument("--timeout", type=float, default=40.0)
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)
    exercise(options)
