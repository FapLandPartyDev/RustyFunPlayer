#!/usr/bin/env python3
"""Check what a device stopped by `DSTOP` still receives, on live SR6 emulators.

Real mpv plays L0 and a V0 vibration script into UDP FixedUpdate and TCP
PolledUpdate, both with Stop device on pause. After the pause stops them,
L0 auto-home still moves each device to its home position, while V0 stays
silent, because `DSTOP` already zeroed it. Playback then resumes both axes.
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
from smoke_tcode_v04_x11 import POSITIONS, STEP_MS, Emulator, wait_for
from smoke_vlc_x11 import create_media
from smoke_x11 import wait_for_window_manager

AXES = ("L0", "L1", "L2", "R0", "R1", "R2", "V0")
MOVE = re.compile(r"([LRV]\d)(\d{4})")


def after_last(commands, token):
    index = max((i for i, command in enumerate(commands) if command == token), default=-1)
    return commands[index + 1 :]


def values(commands, axis):
    return [
        int(match.group(2))
        for command in commands
        if (match := MOVE.match(command)) and match.group(1) == axis
    ]


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-tcode04-stopped-") as temporary, ExitStack() as stack:
        directory = Path(temporary)
        endpoint = directory / "mpv.sock"
        media = create_media(directory, "stopped.wav", duration=30)
        actions = [{"at": index * STEP_MS, "pos": value} for index, value in enumerate(POSITIONS * 4)]
        media.with_suffix(".funscript").write_text(json.dumps({"actions": actions}))
        vibration = [{"at": index * 250, "pos": 30 + 40 * (index % 2)} for index in range(120)]
        media.with_suffix(".vib.funscript").write_text(json.dumps({"actions": vibration}))

        udp = Emulator(stack, args.emulator, args.output, "udp", "udp", "127.0.0.1:0")
        tcp = Emulator(stack, args.emulator, args.output, "tcp", "tcp", "127.0.0.1:0")
        emulators = (udp, tcp)

        def output(address, **extra):
            host, port = address.rsplit(":", 1)
            axes = {axis: {"enabled": axis in ("L0", "V0"), "minimum": 0.1, "maximum": 0.9} for axis in AXES}
            axes["V0"].update(minimum=0.0, maximum=1.0)
            return dict(
                visible=True,
                auto_connect=True,
                stop_on_pause=True,
                host=host,
                port=int(port),
                axes=axes,
                **extra,
            )

        motion = {axis: {"auto_home_enabled": False} for axis in AXES}
        # L0 homes a second after the pause, within one second.
        motion["L0"] = {"auto_home_enabled": True, "home_delay": 1.0, "home_duration": 1.0}
        motion["V0"] = {"auto_home_enabled": True, "home_delay": 0.0, "home_duration": 1.0}
        config = directory / "config"
        profile = config / "rustyfunplayer"
        profile.mkdir(parents=True)
        (profile / "settings.json").write_text(
            json.dumps(
                {
                    "source_visible": True,
                    "mpv_endpoint": str(endpoint),
                    "mpv_auto_start": False,
                    "mpv_auto_connect": True,
                    "devices": {"enabled": {"TCode-0.3": {"V0": True}}},
                    "motion": motion,
                    "udp": output(udp.endpoint("udp"), update_mode="fixed"),
                    "tcp": output(tcp.endpoint("tcp"), update_mode="polled"),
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
        wait_for(lambda: tcp.lines(), "TCP connected", args.timeout)
        time.sleep(1.0)

        def set_playing(playing):
            execute(endpoint, ["set_property", "pause", not playing])
            wait_for(lambda: query(endpoint, "pause") is not playing, f"mpv playing={playing}", args.timeout)

        set_playing(True)
        time.sleep(3.0)
        for emulator in emulators:
            assert values(emulator.commands(), "V0"), f"{emulator.name} played no vibration"
        set_playing(False)
        for emulator in emulators:
            wait_for(lambda e=emulator: "DSTOP" in e.commands(), f"{emulator.name} DSTOP", 5)

        # Auto-home moves L0 to its home, 50 % of the 10–90 % range.
        for emulator in emulators:
            wait_for(
                lambda e=emulator: (
                    4990 <= (values(after_last(e.commands(), "DSTOP"), "L0") or [0])[-1] <= 5010
                ),
                f"{emulator.name} homes L0 while stopped",
                6,
            )
        time.sleep(1.0)
        stopped = {emulator.name: after_last(emulator.commands(), "DSTOP") for emulator in emulators}
        for name, commands in stopped.items():
            assert not values(commands, "V0"), (name, "vibration while stopped", commands[:12])

        set_playing(True)
        for emulator in emulators:
            wait_for(
                lambda e=emulator: values(after_last(e.commands(), "DSTOP"), "V0"),
                f"{emulator.name} vibrates again after resume",
                5,
            )
        set_playing(False)
        time.sleep(0.5)

        wait_for(lambda: list(runtime.glob("rustyfunplayer/*.sock")), "MCP socket", args.timeout)
        with bridge_process(args.binary, environment, args.output / "bridge.log", "--mcp") as bridge:
            client = Client(bridge)
            client.initialize()
            window = wait_for(lambda: client.window("RustyFunPlayer"), "player window", args.timeout)
            client.tool("ui_window", window_id=window, operation={"type": "close"})
        wait_for(lambda: app.poll() is not None, "desktop closed", args.timeout)
        summary = {}
        for emulator in emulators:
            report = emulator.report()
            assert report["commands"]["malformed"] == 0, (emulator.name, report["malformed_examples"])
            assert report["kinematics"]["non_finite_acos"] == 0, (emulator.name, report["kinematics"])
            summary[emulator.name] = {"stopped": stopped[emulator.name][:12], "commands": report["commands"]}
        (args.output / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
    print("PASS stopped devices home L0, keep V0 silent and resume both on two live SR6 emulators")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=lambda path: Path(path).resolve())
    parser.add_argument("--emulator", required=True, type=lambda path: Path(path).resolve())
    parser.add_argument("--output", required=True, type=lambda path: Path(path).resolve())
    parser.add_argument("--timeout", type=float, default=40.0)
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)
    exercise(options)
