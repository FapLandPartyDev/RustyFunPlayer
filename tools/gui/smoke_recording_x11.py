#!/usr/bin/env python3
"""Record the motion from real mpv using the File output controls."""

import argparse
import csv
import json
import os
import re
import shutil
import tempfile
from contextlib import ExitStack
from datetime import UTC, datetime, timedelta
from pathlib import Path
from time import monotonic

from mpv import execute, query
from serial_probe import SerialProbe
from smoke_shortcut_x11 import process
from smoke_vlc_x11 import create_media
from smoke_x11 import Controls, media_ready, wait_for_window_manager


def file_status(controls, header, connected):
    band = controls.screenshot().crop((105, header - 2, 198, header + 15))
    if connected:
        return sum(n for n, (r, g, b) in band.getcolors(4096) if g > r + 40 and g > b + 30) > 5
    return sum(n for n, (r, g, b) in band.getcolors(4096) if r > 200 and g < 100 and b < 150) > 5


def recorded_paths(directory, extension):
    paths = tuple(directory.glob(f"*.{extension}"))
    if paths:
        assert len(paths) == 1
        assert re.fullmatch(rf"RustyFunPlayer_\d{{8}}T\d{{6}}\.L0\.{extension}", paths[0].name)
    return paths


def validate_recording_time(path, started):
    local_time = path.name.removeprefix("RustyFunPlayer_").split(".", 1)[0]
    timestamp = datetime.strptime(local_time, "%Y%m%dT%H%M%S").replace(tzinfo=UTC)
    # The app runs with TZ=HST10. The filename truncates fractional seconds.
    recorded_at = timestamp + timedelta(hours=10)
    assert started.replace(microsecond=0) <= recorded_at <= datetime.now(UTC), path.name


def validate_recording(path):
    low = 0.2 + (0.8 - 0.2) * 0.2
    high = 0.2 + (0.8 - 0.2) * 0.8
    if path.suffix == ".funscript":
        rows = [(row["at"], row["pos"]) for row in json.loads(path.read_text())["actions"]]
        start, end, tolerance = low * 100, high * 100, 1e-8
    else:
        with path.open(newline="") as stream:
            reader = csv.reader(stream, delimiter=";")
            assert next(reader) == ["position", "value"]
            rows = [(float(seconds), float(value)) for seconds, value in reader]
        start, end, tolerance = high, low, 1e-10
    positions = [time for time, _ in rows]
    values = [value for _, value in rows]
    assert positions and positions[0] >= 0.0 and positions == sorted(positions)
    # The first sample is exact. The final sample can remain within the
    # original writer's dirty threshold after the synchronizer converges.
    assert values[0] == start and abs(values[-1] - end) <= tolerance, (
        start,
        end,
        values[:10],
        values[-10:],
    )
    assert all(
        (20 if path.suffix == ".funscript" else 0.2) <= value <= (80 if path.suffix == ".funscript" else 0.8)
        for value in values
    )


def drive(controls, endpoint, serial, directory, output, folder_fallback):
    wait = controls.wait
    wait(controls.painted, "native window rendered")
    wait(endpoint.exists, "real mpv endpoint")
    wait(lambda: media_ready(endpoint), "real paused media loaded")
    controls.window.configure(height=760)
    controls.display.sync()
    wait(lambda: controls.window.get_geometry().height == 760, "resized native viewport")
    wait(lambda: min(controls.screenshot().getpixel((500, 720))) > 225, "painted resized viewport")
    wait(controls.locate_strips, "source, media and output controls")
    controls.click(25, 99)
    wait(controls.connected, "connected to real mpv")
    header = controls.output_y

    def selected_tab(x):
        image = controls.screenshot()
        return any(image.getpixel((x, y)) == (113, 135, 146) for y in range(header + 12, header + 23))

    def seek(seconds, target):
        # Seek through the native IPC peer, then wait for settled motion on
        # the independent serial wire before closing the sampled file.
        start = serial.count()
        execute(endpoint, ["set_property", "time-pos", f"{seconds:.4f}"])
        wait(
            lambda: abs(query(endpoint, "time-pos") - seconds) < 1, f"mpv at approximately {seconds} seconds"
        )
        wait(lambda: serial.has_codes(start, {"L0": target}), f"settled serial target {target}")
        # A rounded wire target can appear before the four-second sync ends.
        settled_at = monotonic() + 4.1
        wait(lambda: monotonic() >= settled_at, "recording sampled the exact settled motion")

    controls.click(58, header)
    wait(lambda: selected_tab(58), "selected and painted Serial tab")
    controls.click(25, header + 36)
    wait(lambda: serial.status(controls, header, True), "connected the independent serial witness")
    seek(5, 3200)
    controls.click(149, header)
    wait(lambda: selected_tab(149), "selected and painted File tab")
    wait(lambda: file_status(controls, header, False), "File output tab is visible")
    if folder_fallback:
        background = controls.screenshot().getpixel((20, 700))
        controls.click(560, header + 111)
        wait(
            lambda: controls.screenshot().getpixel((20, 700)) != background,
            "folder path dialog opened without a desktop portal",
        )
        controls.screenshot().save(output / "folder-opened.png")
        controls.click(170, 370)
        wait(
            lambda: any(
                b > 160 and b > r + 30 and b > g + 15
                for _, (r, g, b) in controls.screenshot().crop((95, 355, 506, 405)).getcolors(4096)
            ),
            "folder path input focused",
        )
        blank = controls.screenshot().crop((105, 361, 456, 377)).tobytes()
        controls.replace_text(str(directory))
        wait(
            lambda: controls.screenshot().crop((105, 361, 456, 377)).tobytes() != blank,
            "entered folder path painted",
        )
        controls.screenshot().save(output / "folder-dialog.png")
        controls.click(464, 413)
        wait(
            lambda: controls.screenshot().getpixel((20, 700)) == background,
            "folder path dialog accepted",
        )
    started = datetime.now(UTC)
    controls.click(25, header + 36)
    wait(lambda: file_status(controls, header, True), "Funscript recording started")
    funscript = wait(lambda: recorded_paths(directory, "funscript"), "L0 Funscript created")[0]
    validate_recording_time(funscript, started)
    controls.screenshot().save(output / "recording-funscript.png")
    seek(20, 6799)
    controls.click(25, header + 36)
    wait(lambda: file_status(controls, header, False), "Funscript closed from the toolbar")
    validate_recording(funscript)

    controls.click(180, header + 86)
    wait(
        lambda: any(
            max(color) < 100
            for _, color in controls.screenshot().crop((132, header + 123, 214, header + 146)).getcolors(2000)
        ),
        "open output format list",
    )
    controls.press("Down")
    controls.press("Down")
    controls.press("Return")
    started = datetime.now(UTC)
    controls.click(25, header + 36)
    wait(lambda: file_status(controls, header, True), "CSV recording started")
    generated_csv = wait(lambda: recorded_paths(directory, "csv"), "L0 CSV created")[0]
    validate_recording_time(generated_csv, started)
    seek(5, 3200)
    controls.screenshot().save(output / "recording-csv.png")
    return funscript, generated_csv


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-file-output-") as temporary, ExitStack() as stack:
        directory = Path(temporary)
        recordings = directory / "recordings"
        recordings.mkdir()
        media = create_media(directory, "recording fixture.wav")
        endpoint = directory / "mpv.sock"
        configuration = directory / "config"
        runtime = directory / "runtime"
        runtime.mkdir(mode=0o700)
        serial = SerialProbe(configuration, args.output)
        stack.callback(serial.close)
        settings_file = configuration / "rustyfunplayer/settings.json"
        settings = json.loads(settings_file.read_text())
        settings.update(
            mpv_endpoint=str(endpoint),
            mpv_auto_start=False,
            source_visible=True,
            selected_output="file",
            motion={"L0": {"auto_home_enabled": False, "interpolation": "step"}},
            recording={
                "visible": True,
                "expanded": True,
                "directory": "" if args.folder_fallback else str(recordings),
                "axes": {
                    axis: {"enabled": axis == "L0", "minimum": 0.2, "maximum": 0.8}
                    for axis in ("L0", "L1", "L2", "R0", "R1", "R2")
                },
            },
        )
        settings["serial"].update(visible=True, dirty_only=False)
        settings_file.write_text(json.dumps(settings))
        environment = dict(
            os.environ, XDG_CONFIG_HOME=str(configuration), XDG_RUNTIME_DIR=str(runtime), TZ="HST10"
        )
        if args.folder_fallback:
            environment["DBUS_SESSION_BUS_ADDRESS"] = f"unix:path={directory / 'no-session-bus'}"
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
            funscript, generated_csv = drive(
                controls, endpoint, serial, recordings, args.output, args.folder_fallback
            )
            controls.close()
            controls.wait(lambda: app.poll() is not None, "closed while CSV and serial were connected")
            assert app.returncode == 0
            controls.wait(lambda: serial.closed_sessions == 1, "serial worker joined at shutdown")
            validate_recording(generated_csv)
            for source in (funscript, generated_csv):
                shutil.copyfile(source, args.output / f"recorded{source.suffix}")
            settings = json.loads(settings_file.read_text())
            assert settings["selected_output"] == "file" and settings["recording"]["format"] == "csv"
            assert settings["recording"]["directory"] == str(recordings)
            assert settings["recording"]["axes"]["L0"]["enabled"]
        finally:
            if not controls.closed:
                controls.screenshot().save(args.output / "last-state.png")
            serial.save()
    print("PASS native File output writes and finalizes Funscript and CSV from real mpv motion")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=lambda path: Path(path).resolve())
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--timeout", type=float, default=35.0)
    parser.add_argument("--folder-fallback", action="store_true")
    arguments = parser.parse_args()
    arguments.output.mkdir(parents=True, exist_ok=True)
    exercise(arguments)
