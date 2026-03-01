#!/usr/bin/env python3
"""Import original typed output settings through the native application's normal entry point."""

import argparse
import json
import os
import socket
import tempfile
from contextlib import ExitStack
from functools import partial
from pathlib import Path
from shutil import copyfile
from time import sleep

from mpv import execute
from serial_probe import output_tab_selected, select_output
from smoke_indexed_file_x11 import AXES, samples
from smoke_indexed_serial_x11 import connected
from smoke_recording_x11 import recorded_paths
from smoke_shortcut_x11 import process
from smoke_tcp_x11 import StreamPeer
from smoke_vlc_x11 import create_media
from smoke_x11 import Controls, media_ready, wait_for_window_manager

PREFIX = "MultiFunPlayer.OutputTarget.ViewModels."
ORDER = [
    {"kind": "udp", "index": 1},
    {"kind": "serial", "index": 2},
    {"kind": "tcp", "index": 0},
    {"kind": "file", "index": 1},
    {"kind": "file", "index": 2},
]


def original_profile(port, recording):
    def target(kind, index, **properties):
        return {"$type": f"{PREFIX}{kind}OutputTarget, MultiFunPlayer", "$index": index, **properties}

    return {
        "ConfigVersion": 44,
        "AllowWindowResize": True,
        "WindowHeight": 750,
        "OutputTarget": {
            "ContentVisible": True,
            "ScanDelay": 0,
            "ScanInterval": 100,
            "ActiveItem": "Serial/2",
            "Items": [
                target("Udp", 1, Endpoint="127.0.0.1:8000", UpdateType="PolledUpdate"),
                target(
                    "Serial",
                    2,
                    SelectedSerialPort="USB\\VID_DEMO&PID_DEMO",
                    BaudRate=57600,
                    Parity="Even",
                    ReadTimeout=125,
                ),
                target(
                    "Tcp",
                    0,
                    Endpoint=f"127.0.0.1:{port}",
                    AutoConnectEnabled=True,
                    AxisSettings={"L0": {"Minimum": 0.25, "Maximum": 1.0}},
                    UpdateContextSettings={
                        "TCodeThreadFixedUpdateContext": {
                            "UpdateInterval": 20,
                            "UsePreciseSleep": False,
                            "OffloadElapsedTime": False,
                            "SendDirtyValuesOnly": False,
                        }
                    },
                ),
                target(
                    "File",
                    1,
                    AutoConnectEnabled=True,
                    OutputDirectory=str(recording),
                    ScriptType=1,
                    AxisSettings={
                        axis: {"Enabled": axis == "L0", "Minimum": 0.25, "Maximum": 0.75} for axis in AXES
                    },
                    UpdateContextSettings={
                        "ThreadFixedUpdateContext": {"UpdateInterval": 25, "UsePreciseSleep": False}
                    },
                ),
                target("File", 2, OutputDirectory=r"C:\Recordings", ScriptType="Funscript"),
            ],
        },
    }


def drive_recording(ui, endpoint, target, header, peer, output):
    select_output(ui, header, 3)
    assert not list(target.iterdir()), "Auto-connect started an imported recording"
    ui.click(25, header + 36)
    ui.wait(lambda: connected(ui, header, 3), "imported CSV target records")
    file = ui.wait(lambda: recorded_paths(target, "csv"), "recording file created")[0]
    sleep(0.5)
    before = peer.frame_count()
    execute(endpoint, ["set_property", "time-pos", "5"])
    ui.wait(lambda: peer.reached(before, 4000), "concurrent TCP target reaches the low level")
    sleep(0.5)
    ui.click(25, header + 36)
    ui.wait(lambda: not connected(ui, header, 3) and file.stat().st_size > 0, "recording finalizes")
    copyfile(file, output / "migrated-L0.csv")
    assert len(list(target.iterdir())) == 1
    values = iter(value for _, value in samples(file))
    for value in [0.25 + 0.5 * 0.60, 0.25 + 0.5 * 0.20]:
        assert any(actual == value for actual in values), f"Missing exact CSV value {value}"
    ui.screenshot().save(output / "migrated-file.png")


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-output-profile-import-") as directory, ExitStack() as stack:
        root = Path(directory)
        settings = root / "config/rustyfunplayer/settings.json"
        settings.parent.mkdir(parents=True)
        legacy = settings.with_name("MultiFunPlayer.config.json")
        runtime = root / "runtime"
        runtime.mkdir(mode=0o700)
        listener = stack.enter_context(socket.socket())
        listener.bind(("127.0.0.1", 0))
        listener.listen(5)
        peer = StreamPeer(listener, minimum_duration_ms=0)
        stack.callback(peer.stop)
        port = listener.getsockname()[1]
        recording = root / "recordings"
        recording.mkdir()
        originals = b"\xef\xbb\xbf" + json.dumps(original_profile(port, recording), indent=2).encode()
        legacy.write_bytes(originals)
        env = dict(
            os.environ,
            XDG_CONFIG_HOME=str(root / "config"),
            XDG_RUNTIME_DIR=str(runtime),
            XDG_STATE_HOME=str(root / "state"),
        )
        stack.enter_context(process(["openbox", "--sm-disable"], env, args.output / "openbox.log"))
        wait_for_window_manager(args.timeout)

        endpoint = root / "mpv.sock"
        media = create_media(root, "Migration fixture.wav")
        script = media.with_suffix(".funscript")
        funscript = json.loads(script.read_text())
        for action in funscript["actions"][2:]:
            action["pos"] = 60
        script.write_text(json.dumps(funscript))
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

        for index in range(2):
            if index == 1:
                # Add the native source settings after the original import.
                native = json.loads(settings.read_text())
                native.update(
                    source_visible=True,
                    mpv_auto_start=False,
                    mpv_endpoint=str(endpoint),
                    motion={"L0": {"auto_home_enabled": False, "interpolation": "step"}},
                    sync={
                        "duration": 0.5,
                        "ignored_reasons": [
                            "Media::Event::Seek",
                            "Media::Event::PositionInitialized",
                            "Media::Event::ResourceChanged",
                            "Axis::Event::Script::ResourceChanged",
                        ],
                    },
                )
                settings.write_text(json.dumps(native))
            with process([args.binary], env, args.output / f"app-{index}.log") as app:
                ui = Controls(set(), args.timeout)
                try:
                    ui.wait(ui.painted, "native window painted")
                    ui.wait(ui.locate_strips, "imported native output tabs exist")
                    header = ui.output_y
                    ui.wait(
                        partial(output_tab_selected, ui, header, 1 if index == 0 else 2),
                        "original selection or its saved native successor appears",
                    )
                    imported = json.loads(settings.read_text())
                    assert imported["output_order"] == ORDER and imported["output_expanded"] is True
                    assert imported["output_scan"] == {"delay_ms": 0, "interval_ms": 100}
                    serial = imported["serial_instances"]["2"]
                    assert serial["path"] == "" and serial["baud_rate"] == 57600
                    assert serial["line"]["parity"] == "even" and serial["line"]["read_timeout_ms"] == 125
                    assert imported["network_instances"]["udp"]["1"]["update_mode"] == "polled"
                    assert imported["tcp"]["port"] == port and imported["tcp"]["interval_ms"] == 20
                    csv_target, windows_target = (imported["recording_instances"][idx] for idx in ("1", "2"))
                    assert csv_target["directory"] == str(recording) and csv_target["format"] == "csv"
                    assert csv_target["interval_ms"] == 25 and not csv_target["precise"]
                    assert csv_target["auto_connect"] and windows_target["directory"] == ""
                    assert windows_target["format"] == "funscript"
                    backups = list(legacy.parent.glob("settings-before-legacy-44-*.json"))
                    assert len(backups) == 1 and legacy.read_bytes() == originals == backups[0].read_bytes()
                    ui.screenshot().save(args.output / f"imported-{index}.png")
                    sleep(0.35)
                    assert not imported["tcp"]["auto_connect"] and peer.sessions == index
                    before = peer.frame_count()
                    select_output(ui, header, 2)
                    ui.click(28, header + 36)
                    ui.wait(
                        lambda ui=ui, header=header, before=before: (
                            connected(ui, header, 2) and peer.reached(before, 6249)
                        ),
                        "imported TCP endpoint opens and transmits six native axes",
                    )
                    if index == 1:
                        ui.wait(lambda: media_ready(endpoint), "paused real mpv available")
                        ui.click(25, 99)
                        ui.wait(ui.connected, "native source connects after migration")
                        for seconds, expected in [(5, 4000), (20, 6999)]:
                            start = peer.frame_count()
                            execute(endpoint, ["set_property", "time-pos", str(seconds)])
                            ui.wait(
                                lambda start=start, expected=expected: peer.reached(start, expected),
                                f"imported range delivers exact script position {expected}",
                            )
                        ui.wait(
                            lambda before=before: peer.frame_count() >= before + 16,
                            "recorded timed motion frames",
                        )
                        ui.screenshot().save(args.output / "migrated-playback.png")
                        drive_recording(ui, endpoint, recording, header, peer, args.output)
                    ui.close()
                    ui.wait(lambda: app.poll() is not None, "application exits normally")
                    assert app.returncode == 0
                    ui.wait(lambda index=index: peer.closed == index + 1, "TCP worker joined")
                    (args.output / f"native-{index}.json").write_text(settings.read_text())
                finally:
                    if not ui.closed:
                        ui.screenshot().save(args.output / f"last-{index}.png")
                    ui.display.close()
        peer.save(args.output, "tcp-wire.jsonl")
        (args.output / "original.json").write_bytes(originals)
    print("PASS original indexed output migration, native settings and TCP persistence")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=lambda path: Path(path).resolve(), required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=45)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    exercise(args)
