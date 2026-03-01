#!/usr/bin/env python3
"""Drive the TCode v0.4 paths smoke_tcode_v04_x11.py leaves out into six live SR6 emulators.

Real mpv plays three axes: L0 with Makima, L1 and R0 with PCHIP. Serial,
TCP and WebSocket use PolledUpdate with cubic moves, so they negotiate and
send gradients or eases. A second Serial output, UDP and Pipe use
FixedUpdate and resend every axis after a stop. Serial starts with Stop
device on pause off and turns it on while paused. Every Identify button
reads its device, and the modern interface's Stop and Resume buttons stop,
hold and restore all six outputs.
"""

import argparse
import json
import os
import re
import tempfile
import time
from contextlib import ExitStack
from pathlib import Path

from mpv import execute, query
from smoke_mcp import Client
from smoke_mcp import process as bridge_process
from smoke_shortcut_x11 import process
from smoke_tcode_v04_x11 import POSITIONS, STEP_MS, Emulator, check_device, wait_for
from smoke_vlc_x11 import create_media
from smoke_x11 import wait_for_window_manager

AXES = ("L0", "L1", "L2", "R0", "R1", "R2")
ENABLED = {"L0", "L1", "R0"}
MOVE = re.compile(r"([LRV]\d)(\d{4})(?:I(\d+))?")


def axes_settings():
    return {axis: {"enabled": axis in ENABLED, "minimum": 0.1, "maximum": 0.9} for axis in AXES}


def after_last(lines, token):
    """The lines after the last one holding `token`."""
    index = max((i for i, line in enumerate(lines) if token in line.split()), default=-1)
    return lines[index + 1 :]


def exercise(args):
    results = {}
    with tempfile.TemporaryDirectory(prefix="rfp-tcode04-paths-") as temporary, ExitStack() as stack:
        directory = Path(temporary)
        endpoint = directory / "mpv.sock"
        media = create_media(directory, "paths.wav", duration=30)
        actions = [{"at": index * STEP_MS, "pos": value} for index, value in enumerate(POSITIONS * 4)]
        media.with_suffix(".funscript").write_text(json.dumps({"actions": actions}))
        surge = [{"at": action["at"], "pos": 100 - action["pos"]} for action in actions]
        media.with_suffix(".surge.funscript").write_text(json.dumps({"actions": surge}))
        media.with_suffix(".twist.funscript").write_text(json.dumps({"actions": actions[::2]}))

        serial = Emulator(stack, args.emulator, args.output, "serial", "pty", directory / "tty")
        serial_fixed = Emulator(
            stack, args.emulator, args.output, "serial-fixed", "pty", directory / "tty-fixed"
        )
        tcp = Emulator(stack, args.emulator, args.output, "tcp", "tcp", "127.0.0.1:0")
        websocket = Emulator(stack, args.emulator, args.output, "websocket", "ws", "127.0.0.1:0")
        udp = Emulator(stack, args.emulator, args.output, "udp", "udp", "127.0.0.1:0")
        pipe = Emulator(stack, args.emulator, args.output, "pipe", "unix", directory / "pipe.sock")
        emulators = (serial, serial_fixed, tcp, websocket, udp, pipe)
        polled = (serial, tcp, websocket)
        fixed = (serial_fixed, udp, pipe)
        # Pipe shuts its read half, so only the others can identify a device.
        identifiable = (serial, serial_fixed, tcp, websocket, udp)

        def socket(address):
            host, port = address.rsplit(":", 1)
            return {"host": host, "port": int(port)}

        common = {"visible": True, "auto_connect": True, "stop_on_pause": True, "axes": axes_settings()}
        cubic = {"update_mode": "polled", "cubic_moves": True}
        line = {"preserve_pins": True}
        motion = {axis: {"auto_home_enabled": False, "interpolation": "pchip"} for axis in AXES}
        motion["L0"]["interpolation"] = "makima"
        # R0 keeps its default Random provider, but without matching the
        # speed of L0, which holds FixedUpdate twist close to its default
        # while PolledUpdate sends the script's own points.
        motion["R0"]["provider"] = {
            "name": "Random",
            "blend": 0.0,
            "fill_gaps": False,
            "minimum_gap": 5.0,
            "match_speed": False,
            "when_paused": False,
            "without_script": True,
            "input": "L0",
        }
        config = directory / "config"
        profile = config / "rustyfunplayer"
        profile.mkdir(parents=True)
        (profile / "settings.json").write_text(
            json.dumps(
                {
                    "interface": {"style": "modern"},
                    "allow_window_resize": True,
                    "window_height": 1250.0,
                    "source_visible": True,
                    "mpv_endpoint": str(endpoint),
                    "mpv_auto_start": False,
                    "mpv_auto_connect": True,
                    "output_expanded": True,
                    "selected_output": "serial",
                    "motion": motion,
                    "serial": {
                        **common,
                        **cubic,
                        **line,
                        "stop_on_pause": False,
                        "path": str(directory / "tty"),
                    },
                    "serial_instances": {
                        "1": {**common, **line, "path": str(directory / "tty-fixed"), "update_mode": "fixed"}
                    },
                    "tcp": {**common, **cubic, **socket(tcp.endpoint("tcp"))},
                    "websocket": {**common, **cubic, "uri": websocket.endpoint("ws")},
                    "udp": {**common, **socket(udp.endpoint("udp")), "update_mode": "fixed"},
                    "pipe": {**common, "pipe_name": str(directory / "pipe.sock"), "update_mode": "fixed"},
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

        # Each PolledUpdate output with cubic moves negotiates, and no other.
        for emulator in polled:
            wait_for(lambda e=emulator: "D1" in e.commands(), f"{emulator.name} D1", args.timeout)
        time.sleep(1.0)
        assert all("D1" not in emulator.commands() for emulator in fixed), "a FixedUpdate output negotiated"
        negotiated = {emulator.name: emulator.commands().count("D1") for emulator in emulators}

        def set_playing(playing):
            execute(endpoint, ["set_property", "pause", not playing])
            wait_for(lambda: query(endpoint, "pause") is not playing, f"mpv playing={playing}", args.timeout)

        # A pause stops every device except Serial, whose option is off.
        set_playing(True)
        time.sleep(3.0)
        for emulator in fixed:
            assert emulator.lines(), f"{emulator.name} received no frames while playing"
        set_playing(False)
        for emulator in emulators[1:]:
            wait_for(lambda e=emulator: "DSTOP" in e.commands(), f"{emulator.name} DSTOP", 5)
        time.sleep(1.5)
        assert "DSTOP" not in serial.commands(), "Serial stopped with Stop device on pause off"

        wait_for(lambda: list(runtime.glob("rustyfunplayer/*.sock")), "MCP socket", args.timeout)
        bridge = stack.enter_context(
            bridge_process(args.binary, environment, args.output / "bridge.log", "--mcp")
        )
        client = Client(bridge)
        client.initialize()
        window = wait_for(
            lambda: next(iter(client.value("ui_list_windows")["windows"]), {}).get("window_id"),
            "player window",
            args.timeout,
        )

        def labelled(text):
            return [
                node
                for node in client.inspect(window)["tree"]["nodes"].values()
                if text in (node["aria"].get("label"), node["aria"].get("description"))
            ]

        def click(node):
            # Accessibility bounds are physical pixels, pointer input is logical.
            scale = client.inspect(window)["window"]["scale_factor"]
            bounds = node["aria"]["bounds"]
            at = {
                "x": (bounds["x"] + bounds["width"] / 2) / scale,
                "y": (bounds["y"] + bounds["height"] / 2) / scale,
            }
            client.input(window, {"type": "click", "at": at})

        # Turning the option on while paused stops the Serial device. Its
        # checkbox sits in the Update settings popup, which has no Click action.
        client.action(window, "Outputs")
        triggers = wait_for(lambda: labelled("Update settings"), "Update settings triggers", 10)
        for index in range(len(triggers)):
            click(labelled("Update settings")[index])
            time.sleep(0.4)
            unchecked = [
                box
                for box in labelled("Stop device on pause (DSTOP)")
                if str(box["aria"].get("toggled")).lower() == "false"
            ]
            if unchecked:
                click(unchecked[0])
                break
            client.input(window, {"type": "key", "key": "escape"})
            time.sleep(0.3)
        else:
            raise AssertionError("no unchecked Stop device on pause checkbox")
        wait_for(lambda: "DSTOP" in serial.commands(), "Serial DSTOP after enabling the option", 5)
        client.input(window, {"type": "key", "key": "escape"})
        time.sleep(0.3)

        # Every Identify button asks its own device, one command at a time.
        before = {emulator.name: len(emulator.lines()) for emulator in emulators}
        buttons = labelled("Identify")
        assert len(buttons) == len(identifiable), [button["aria"]["bounds"] for button in buttons]
        for index in range(len(buttons)):
            client.input(
                window,
                {
                    "type": "accessible",
                    "node_id": labelled("Identify")[index]["accesskit_id"],
                    "action": "Click",
                },
            )
        for emulator in identifiable:
            wait_for(
                lambda e=emulator: (
                    [line for line in e.lines()[before[e.name] :] if line.startswith("D")]
                    == ["D1", "D0", "D2"]
                ),
                f"{emulator.name} sequenced D1, D0 and D2",
                args.timeout,
            )
        assert len(pipe.lines()) == before["pipe"], "Pipe received device commands"
        for emulator in identifiable:
            negotiated[emulator.name] = emulator.commands().count("D1")

        # Resuming playback: FixedUpdate resends every axis in its first
        # frame and PolledUpdate moves in the current segment's remaining time.
        before = {emulator.name: len(emulator.lines()) for emulator in emulators}
        set_playing(True)
        for emulator in emulators:
            wait_for(lambda e=emulator: len(e.lines()) > before[e.name], f"{emulator.name} resumes", 5)
        for emulator in fixed:
            # Identify left an empty line and its D commands after the stop.
            frame = next(line for line in after_last(emulator.lines(), "DSTOP") if MOVE.match(line))
            assert {match.group(1) for match in MOVE.finditer(frame)} >= ENABLED, (emulator.name, frame)
            results[f"{emulator.name}_first_frame_after_stop"] = frame
        time.sleep(2.0)
        for emulator in polled:
            moves = [command for line in after_last(emulator.lines(), "DSTOP") for command in line.split()]
            stroke = [command for command in moves if command.startswith("L0")]
            assert stroke, (emulator.name, moves[:10])
            first = MOVE.match(stroke[0])
            assert first and first.group(3) and int(first.group(3)) <= STEP_MS + 50, (
                emulator.name,
                stroke[0],
            )
            results[f"{emulator.name}_first_moves_after_stop"] = moves[:4]

        # Stop pauses playback and disconnects every output, and nothing
        # reconnects on its own.
        stops = {emulator.name: emulator.commands().count("DSTOP") for emulator in emulators}
        client.action(window, "Stop")
        wait_for(lambda: query(endpoint, "pause") is True, "Stop paused mpv", 5)
        for emulator in emulators:
            wait_for(
                lambda e=emulator: e.commands().count("DSTOP") > stops[e.name],
                f"{emulator.name} DSTOP on Stop",
                5,
            )
        time.sleep(0.5)
        quiet = {emulator.name: len(emulator.lines()) for emulator in emulators}
        time.sleep(4.0)
        assert {emulator.name: len(emulator.lines()) for emulator in emulators} == quiet, (
            "auto-connect after Stop"
        )

        # Resume reconnects the same outputs and plays again.
        client.action(window, "Resume")
        wait_for(lambda: query(endpoint, "pause") is False, "Resume played mpv", 5)
        for emulator in polled:
            wait_for(
                lambda e=emulator: e.commands().count("D1") > negotiated[e.name],
                f"{emulator.name} negotiates again",
                args.timeout,
            )
        for emulator in emulators:
            wait_for(lambda e=emulator: len(e.lines()) > quiet[e.name] + 3, f"{emulator.name} motion", 5)
        time.sleep(2.0)
        set_playing(False)
        time.sleep(1.0)

        client.tool("ui_window", window_id=window, operation={"type": "close"})
        wait_for(lambda: app.poll() is not None, "desktop closed", args.timeout)

        reports = {
            emulator.name: check_device(emulator.name, emulator.report(), pauses=3) for emulator in emulators
        }
        assert reports["serial"]["gradient"] > 0, reports["serial"]
        for name in ("tcp", "websocket"):
            report = reports[name]
            assert report["ease_both"] + report["ease_in"] + report["ease_out"] > 0, (name, report)
            assert report["gradient"] == 0, (name, report)
        for emulator in fixed:
            report = reports[emulator.name]
            eases = report["gradient"] + report["ease_both"] + report["ease_in"] + report["ease_out"]
            assert eases == 0 and report["interval"] > 0, (emulator.name, report)
        gradients = [command for command in serial.commands() if "G" in command]
        assert any(command.startswith("L0") for command in gradients), "no Makima gradient on L0"
        assert any(command.startswith("L1") for command in gradients), "no PCHIP gradient on L1"
        for emulator in emulators:
            full = json.loads(emulator.report_file.read_text())
            warnings = dict(full["warnings"])
            if emulator in (udp, pipe):
                # As in the original, the first FixedUpdate frame of a new
                # connection can carry the zero time since its loop started.
                lines = emulator.lines()
                for zero in (line for line in lines if re.search(r"I0(\s|$)", line)):
                    assert lines[lines.index(zero) - 1] == "DSTOP", (emulator.name, zero)
                warnings.pop("zero_parameter_treated_as_short", None)
            assert not warnings, (emulator.name, full["warnings"])
            for axis in ("L1", "R0"):
                span = full["axes"][axis]
                assert span["max"] - span["min"] > 3000, (emulator.name, axis, span)
        results["reports"] = reports
        results["gradient_examples"] = gradients[:8]
        results["ease_examples"] = [command for command in tcp.commands() if re.search(r"[<>]", command)][:6]
        (args.output / "summary.json").write_text(json.dumps(results, indent=2) + "\n")
    print("PASS TCode v0.4 Makima, Fixed and Polled paths, Identify, Stop and Resume on six SR6 emulators")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=lambda path: Path(path).resolve())
    parser.add_argument("--emulator", required=True, type=lambda path: Path(path).resolve())
    parser.add_argument("--output", required=True, type=lambda path: Path(path).resolve())
    parser.add_argument("--timeout", type=float, default=40.0)
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)
    exercise(options)
