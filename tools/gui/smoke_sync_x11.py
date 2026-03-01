#!/usr/bin/env python3
"""Verify live sync preferences against real mpv and exact serial output."""

import argparse
import json
import os
import tempfile
from contextlib import ExitStack
from pathlib import Path

from mpv import execute
from serial_probe import SerialProbe
from smoke_media_shortcuts_x11 import SEEK_TIME, chain
from smoke_shortcut_x11 import press_button, process
from smoke_vlc_x11 import create_media
from smoke_websocket_x11 import prepare_view
from smoke_x11 import Controls, media_ready, wait_for_window_manager

REASONS = [
    "Axis::Event::Script::End",
    "Axis::Event::Script::Start",
    "Media::Event::ResourceChanged",
]
SEEK = "Media::Event::Seek"
STROKE = {"low": 3200, "high": 6799}
SET_SYNC_SEEK = "Sync::SyncOnSeek::Set"
SHORTCUT_REASONS = [
    *REASONS[:2],
    SEEK,
    "Axis::Event::Script::ResourceChanged",
    "Media::Event::Play",
    "Media::Event::Pause",
    "Axis::Event::AutoHome::End",
]


def marked_rows(controls, first_x, last_x, color, start=0):
    image = controls.screenshot()
    rows = []
    for row in range(start, image.height):
        if any(image.getpixel((x, row)) == color for x in range(first_x, last_x)):
            if not rows or row - rows[-1][-1] > 5:
                rows.append([row])
            else:
                rows[-1].append(row)
    return [row[len(row) // 2] for row in rows]


def sync_dialog(controls):
    rows = marked_rows(controls, 235, 250, (255, 220, 0))
    return rows[0] if rows else None


def ignored_rows(controls):
    title_y = sync_dialog(controls)
    return marked_rows(controls, 465, 477, (199, 0, 22), title_y + 35) if title_y else []


def open_sync(controls):
    controls.click(536, controls.play_y)
    return controls.wait(lambda: sync_dialog(controls), "Sync Settings dialog painted")


def add_reason(controls, title_y, reason, count):
    row = title_y + 27
    controls.click(195, row)
    controls.replace_text(reason, focus_point=(101, row))
    controls.press("Return")
    controls.wait(lambda: len(ignored_rows(controls)) == count, f"added {reason}")


def close_sync(controls):
    controls.press("Escape")
    controls.wait(lambda: sync_dialog(controls) is None, "Sync Settings closed")


def capture_shortcut_reasons(controls, output, tag):
    title = open_sync(controls)
    controls.wait(lambda: len(ignored_rows(controls)) >= 5, "shortcut reasons paint")
    before = controls.screenshot()
    before.save(output / f"{tag}.png")
    controls.move(320, title + 112)
    for _ in range(4):
        controls.pointer_button(True, button=5)
        controls.pointer_button(False, button=5)
    region = (102, title + 56, 450, title + 154)
    controls.wait(lambda: controls.changed_region(before, region), "scroll to the remaining reasons")
    controls.screenshot().save(output / f"{tag}-scrolled.png")
    close_sync(controls)


def wait_for_sync_to_settle(controls):
    def settled():
        y = controls.play_y
        colors = controls.screenshot().crop((522, y - 13, 550, y + 13)).getcolors(1024)
        colors = {color for _, color in colors}
        return (113, 135, 146) in colors and (225, 27, 45) not in colors

    controls.wait(settled, "previous motion sync completed")


def connect(controls, endpoint):
    header = prepare_view(controls)
    controls.wait(lambda: media_ready(endpoint), "real paused mpv ready")
    controls.click(25, 99)
    controls.wait(controls.connected, "real mpv connected")
    controls.click(25, header + 36)
    controls.wait(lambda: SerialProbe.status(controls, header, True), "serial output connected")


def seek(controls, endpoint, serial, seconds, target):
    start = serial.count()
    execute(endpoint, ["set_property", "time-pos", str(seconds)])
    controls.wait(lambda: target in serial.stroke_codes(start), f"serial reached {target}")
    return serial.stroke_codes(start)


def drive(controls, endpoint, serial, output):
    connect(controls, endpoint)
    seek(controls, endpoint, serial, 5, STROKE["low"])
    title = open_sync(controls)
    controls.wait(lambda: len(ignored_rows(controls)) == 3, "saved ignored reasons painted")
    controls.screenshot().save(output / "sync-settings.png")
    controls.click(219, title - 29)
    add_reason(controls, title, SEEK, 4)
    controls.screenshot().save(output / "sync-ignore-seek.png")
    close_sync(controls)
    wait_for_sync_to_settle(controls)

    codes = seek(controls, endpoint, serial, 20, STROKE["high"])
    assert next(code for code in codes if code != STROKE["low"]) == STROKE["high"], codes

    open_sync(controls)
    rows = controls.wait(lambda: len(rows := ignored_rows(controls)) == 4 and rows, "ignored row removable")
    controls.click(470, rows[-1])
    controls.wait(lambda: len(ignored_rows(controls)) == 3, "removed the seek reason")
    close_sync(controls)
    codes = seek(controls, endpoint, serial, 5, STROKE["low"])
    assert next(code for code in codes if code != STROKE["high"]) != STROKE["low"], codes

    for shortcut, previous, target, direct in (
        ("SYNC_SKIP", STROKE["low"], STROKE["high"], True),
        ("SYNC_BLEND", STROKE["high"], STROKE["low"], False),
    ):
        wait_for_sync_to_settle(controls)
        start = serial.count()
        press_button(serial, shortcut)
        controls.wait(
            lambda target=target, start=start: target in serial.stroke_codes(start),
            f"{shortcut} reached {target}",
        )
        codes = serial.stroke_codes(start)
        assert (next(code for code in codes if code != previous) == target) is direct, codes

    seek(controls, endpoint, serial, 20, STROKE["high"])
    before = controls.screenshot()
    controls.click(572, controls.play_y)
    offset_y = controls.play_y + 90
    controls.wait(
        lambda: controls.changed_region(before, (25, offset_y - 13, 240, offset_y + 13)),
        "expanded media offset painted",
    )
    controls.click(123, offset_y)
    controls.replace_text("12.00", focus_point=(79, offset_y))
    controls.press("Tab")
    start = serial.count()
    controls.wait(lambda: STROKE["low"] in serial.stroke_codes(start), "media offset applied to real motion")
    controls.screenshot().save(output / "media-offset.png")
    controls.click(572, controls.play_y)
    title = open_sync(controls)
    add_reason(controls, title, SEEK, 4)
    close_sync(controls)
    press_button(serial, "SYNC_FLAGS")
    capture_shortcut_reasons(controls, output, "sync-from-shortcuts")


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-sync-") as temporary, ExitStack() as stack:
        directory = Path(temporary)
        endpoint = directory / "mpv.sock"
        media = create_media(directory, "sync fixture.wav")
        configuration = directory / "config"
        serial = SerialProbe(configuration, args.output)
        stack.callback(serial.close)
        settings_file = configuration / "rustyfunplayer" / "settings.json"
        settings = json.loads(settings_file.read_text())
        settings |= {
            "source_visible": True,
            "mpv_endpoint": str(endpoint),
            "mpv_auto_start": False,
            "motion": {"L0": {"auto_home_enabled": False, "interpolation": "step"}},
            "sync": {"ignored_reasons": REASONS},
            "shortcuts": {
                "buttons": [
                    chain(
                        "SYNC_SKIP", ("Sync::Duration::Set", 1.25), (SET_SYNC_SEEK, False), (SEEK_TIME, 20)
                    ),
                    chain("SYNC_BLEND", (SET_SYNC_SEEK, True), (SEEK_TIME, 5)),
                    chain(
                        "SYNC_FLAGS",
                        ("Sync::SyncOnMediaResourceChanged::Set", True),
                        ("Sync::SyncOnScriptResourceChanged::Set", False),
                        ("Sync::SyncOnMediaPlayPause::Set", False),
                        ("Sync::SyncOnAutoHomeStartEnd::Set", False),
                    ),
                ]
            },
        }
        settings["serial"].update({"visible": True, "dirty_only": False, "offload_elapsed_time": True})
        settings_file.write_text(json.dumps(settings))
        runtime = directory / "runtime"
        runtime.mkdir(mode=0o700)
        env = dict(os.environ, XDG_CONFIG_HOME=str(configuration), XDG_RUNTIME_DIR=str(runtime))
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
            for generation in ("app", "restart"):
                with ExitStack() as lifetime:
                    app = lifetime.enter_context(
                        process([str(args.binary)], env, args.output / f"{generation}.log")
                    )
                    controls = Controls(set(), args.timeout)
                    lifetime.callback(controls.display.close)
                    try:
                        if generation == "app":
                            drive(controls, endpoint, serial, args.output)
                        else:
                            start = serial.count()
                            connect(controls, endpoint)
                            controls.wait(
                                lambda start=start: STROKE["low"] in serial.stroke_codes(start),
                                "restored offset affected serial motion",
                            )
                            capture_shortcut_reasons(controls, args.output, "sync-restored")
                        controls.close()
                        controls.wait(lambda app=app: app.poll() is not None, "native application closed")
                        assert app.returncode == 0
                        saved = json.loads(settings_file.read_text())
                        assert saved["global_offset"] == 12.0
                        assert saved["sync"] == {"duration": 1.25, "ignored_reasons": SHORTCUT_REASONS}
                    finally:
                        if not controls.closed:
                            controls.screenshot().save(args.output / f"{generation}-last-state.png")
        finally:
            serial.save()
    print("PASS native Sync Settings, per-reason real-mpv motion, global offset and restart")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=lambda path: Path(path).resolve())
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--timeout", default=45.0, type=float)
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)
    exercise(options)
