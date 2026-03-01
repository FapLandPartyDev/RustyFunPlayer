#!/usr/bin/env python3
"""Record two independently configured File outputs on real mpv."""

import argparse
import csv
import json
import os
import shutil
import tempfile
from contextlib import ExitStack
from pathlib import Path
from time import monotonic

from mpv import execute
from serial_probe import SerialProbe, add_output, output_tab_selected, select_output
from smoke_indexed_serial_x11 import connected
from smoke_recording_x11 import recorded_paths
from smoke_shortcut_x11 import connect_serial, process
from smoke_vlc_x11 import create_media
from smoke_x11 import Controls, media_ready, wait_for_window_manager

AXES = ("L0", "L1", "L2", "R0", "R1", "R2")


def target(directory, format_name, minimum, maximum):
    return {
        "visible": True,
        "expanded": True,
        "directory": str(directory),
        "format": format_name,
        "axes": {axis: {"enabled": axis == "L0", "minimum": minimum, "maximum": maximum} for axis in AXES},
    }


def samples(path):
    if path.suffix == ".funscript":
        return [(action["at"], action["pos"] / 100) for action in json.loads(path.read_text())["actions"]]
    with path.open(newline="") as stream:
        reader = csv.reader(stream, delimiter=";")
        assert next(reader) == ["position", "value"]
        return [(float(at), float(value)) for at, value in reader]


def drive(ui, endpoint, serial, directories, output):
    ui.wait(ui.painted, "native dashboard")
    ui.wait(lambda: media_ready(endpoint), "real paused mpv")
    execute(endpoint, ["set_property", "time-pos", "5"])
    ui.click(25, 99)
    ui.wait(ui.connected, "native mpv connected")
    ui.wait(ui.locate_strips, "native output row")
    select_output(ui, ui.output_y, 0)
    first = serial.count()
    connect_serial(ui, serial, output / "serial-connect-failure.png")
    ui.wait(lambda: serial.has_codes(first, {"L0": 3200}), "initial Serial low plateau")
    header = ui.output_y
    captures = []
    for position, (directory, extension) in enumerate(zip(directories, ("funscript", "csv"), strict=True), 1):
        select_output(ui, header, position)
        ui.click(25, header + 36)
        ui.wait(lambda position=position: connected(ui, header, position), f"File tab {position} records")
        files = ui.wait(
            lambda directory=directory, extension=extension: recorded_paths(directory, extension),
            f"File owns its {extension} output",
        )
        captures.append(files[0])
    ui.screenshot().save(output / "both-file-outputs.png")

    def seek(seconds, code):
        before = serial.count()
        execute(endpoint, ["set_property", "time-pos", str(seconds)])
        ui.wait(lambda: serial.has_codes(before, {"L0": code}), f"independent Serial reaches {code}")
        settled = monotonic() + 0.6
        ui.wait(lambda: monotonic() >= settled, "recorders sample the exact settled position")

    seek(20, 6799)
    select_output(ui, header, 1)
    ui.click(201, header - 9)
    ui.wait(
        lambda: output_tab_selected(ui, header, 0) and connected(ui, header, 1),
        "removing File 0 leaves File 1 recording and selects the previous neighbor",
    )
    ui.wait(
        lambda: captures[0].stat().st_size > 0,
        "removed File 0 finalizes its Funscript while File 1 remains active",
    )
    ui.screenshot().save(output / "file-one-survives.png")

    add_output(ui, header, "File", keyboard=True)
    ui.wait(
        lambda: output_tab_selected(ui, header, 2) and connected(ui, header, 1),
        "fresh File 0 appends after the recording File 1",
    )
    ui.screenshot().save(output / "fresh-file-zero.png")
    seek(5, 3200)
    select_output(ui, header, 1)
    return captures


def verify_outputs(captures, output):
    for path, targets in zip(captures, [(0.32, 0.68), (0.35, 0.65, 0.35)], strict=True):
        captured = output / ("axis-L0" + path.suffix)
        shutil.copyfile(path, captured)
        rows = samples(captured)
        assert rows and rows == sorted(rows, key=lambda row: row[0]), rows
        values = iter(value for _, value in rows)
        for target_value in targets:
            assert any(abs(value - target_value) < 1e-10 for value in values), (
                path.suffix,
                target_value,
                rows,
            )


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-indexed-file-") as directory, ExitStack() as stack:
        root = Path(directory)
        config = root / "config"
        runtime = root / "runtime"
        runtime.mkdir(mode=0o700)
        folders = (root / "first", root / "second")
        for folder in folders:
            folder.mkdir()
        serial = SerialProbe(config, args.output)
        stack.callback(serial.close)
        endpoint = root / "mpv.sock"
        media = create_media(root, "two file targets.wav")
        profile = config / "rustyfunplayer/settings.json"
        settings = json.loads(profile.read_text())
        settings["serial"].update(visible=True, dirty_only=False)
        settings.update(
            source_visible=True,
            mpv_endpoint=str(endpoint),
            mpv_auto_start=False,
            selected_output="file",
            selected_output_index=1,
            allow_window_resize=True,
            window_height=760,
            auto_skip={"enabled": False},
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
            recording=target(folders[0], "funscript", 0.2, 0.8),
            recording_instances={"1": target(folders[1], "csv", 0.25, 0.75)},
        )
        profile.write_text(json.dumps(settings))
        env = dict(
            os.environ,
            XDG_CONFIG_HOME=str(config),
            XDG_STATE_HOME=str(root / "state"),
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
        try:
            with process([args.binary], env, args.output / "app.log") as app:
                ui = Controls(set(), args.timeout)
                try:
                    captures = drive(ui, endpoint, serial, folders, args.output)
                    ui.close()
                    ui.wait(lambda: app.poll() is not None, "normal shutdown finalizes File 1")
                    assert app.returncode == 0
                    verify_outputs(captures, args.output)
                    saved = json.loads(profile.read_text())
                    assert saved["selected_output"] == "file" and saved["selected_output_index"] == 1
                    assert saved["recording"]["directory"] == ""
                    assert saved["recording_instances"]["1"]["directory"] == str(folders[1])
                    assert saved["recording_instances"]["1"]["format"] == "csv"
                    assert saved["output_order"] == [
                        {"kind": "serial", "index": 0},
                        {"kind": "file", "index": 1},
                        {"kind": "file", "index": 0},
                    ]
                    (args.output / "settings.json").write_text(json.dumps(saved, indent=2) + "\n")
                finally:
                    if not ui.closed:
                        ui.screenshot().save(args.output / "last-state.png")
                    ui.display.close()
            with process([args.binary], env, args.output / "restart.log") as app:
                ui = Controls(set(), args.timeout)
                try:
                    ui.wait(ui.painted, "dashboard after restart")
                    ui.wait(ui.locate_strips, "restored File tab row")
                    ui.wait(
                        lambda: output_tab_selected(ui, ui.output_y, 1),
                        "saved File 1 selection restores in the recorded position",
                    )
                    ui.screenshot().save(args.output / "restored-file-one.png")
                    ui.close()
                    ui.wait(lambda: app.poll() is not None, "normal restart shutdown")
                    assert app.returncode == 0
                    restored = json.loads(profile.read_text())
                    for key in ("output_order", "selected_output_index", "recording", "recording_instances"):
                        assert restored[key] == saved[key], key
                finally:
                    ui.display.close()
        finally:
            serial.save()
    print("PASS independent native Funscript and CSV recording, live removal and fresh reuse")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=lambda path: Path(path).resolve())
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--timeout", type=float, default=45.0)
    arguments = parser.parse_args()
    arguments.output.mkdir(parents=True, exist_ok=True)
    exercise(arguments)
