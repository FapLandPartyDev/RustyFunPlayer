#!/usr/bin/env python3
"""Restore an original OFS profile and drive a native serial PTY."""

import argparse
import json
import os
import re
import tempfile
import time
from contextlib import ExitStack, suppress
from pathlib import Path

from serial_advanced import capture_window, find_popup
from serial_probe import SerialProbe
from smoke_ofs_x11 import green_status
from smoke_shortcut_x11 import connect_serial, process
from smoke_x11 import Controls, wait_for_window_manager
from Xlib.error import XError


def original_profile(endpoint, tty):
    return {
        "ConfigVersion": 44,
        "AllowWindowResize": True,
        "MediaSource": {
            "ContentVisible": True,
            "ScanDelay": 50,
            "ScanInterval": 150,
            "Items": ["MPV", "ofs", "DeoVR"],
            "ActiveItem": "ofs",
            "OFS": {"Uri": f"ws://{endpoint}/ofs", "ForceSeek": True, "AutoConnectEnabled": True},
            "VLC": {
                "Endpoint": "127.0.0.1:48080",
                "AutoConnectEnabled": True,
                "Password": "synthetic-windows-ciphertext",
            },
        },
        "OutputTarget": {
            "ContentVisible": True,
            "ActiveItem": "Serial/0",
            "Items": [
                {
                    "$type": "MultiFunPlayer.OutputTarget.ViewModels.SerialOutputTarget, MultiFunPlayer",
                    "$index": 0,
                    "SelectedSerialPort": tty,
                    "BaudRate": 115200,
                    "AxisSettings": {"L0": {"Minimum": 0.2, "Maximum": 0.8}},
                    "UpdateContextSettings": {
                        "TCodeThreadFixedUpdateContext": {
                            "UpdateInterval": 15,
                            "OffloadElapsedTime": True,
                            "SendDirtyValuesOnly": False,
                        }
                    },
                }
            ],
        },
    }


def allow_virtual_serial(ui, output):
    header = ui.output_y
    ui.wait(lambda: SerialProbe.settings_expanded(ui, header), "imported Serial settings expand")
    gear_y = header + 86
    gear = (214, gear_y - 10, 234, gear_y + 10)
    previous = ui.screenshot()
    ui.move(224, gear_y)
    ui.wait(lambda: ui.changed_region(previous, gear), "painted Serial Advanced gear hover")
    ui.pointer_button(True)
    ui.pointer_button(False)
    try:
        popup = ui.wait(lambda: find_popup(ui), "advanced options for the imported port")
    except AssertionError:
        viewable = []
        for candidate in ui.root.query_tree().children:
            with suppress(XError):
                attributes = candidate.get_attributes()
                geometry = candidate.get_geometry()
                if attributes.map_state == 2:
                    viewable.append(
                        [candidate.id, attributes.override_redirect, geometry.width, geometry.height]
                    )
        (output / "popup-window-inventory.json").write_text(json.dumps(viewable, indent=2))
        raise
    before = ui.wait(lambda: capture_window(popup), "painted serial options")
    main = ui.window
    ui.window = popup
    try:
        ui.click(11, 250)
        ui.move(120, 250)
        area = (2, 243, 20, 264)
        changed = ui.wait(
            lambda: (
                (after := capture_window(popup)) is not None
                and after.crop(area).tobytes() != before.crop(area).tobytes()
                and after
            ),
            "painted Preserve DTR/RTS for the test PTY",
        )
        changed.save(output / "serial-preserve-pins.png")
    finally:
        ui.window = main
    ui.press("Escape")
    ui.wait(lambda: find_popup(ui) is None, "closed native advanced settings")
    ui.click(577, header + 36)
    ui.wait(lambda: not SerialProbe.settings_expanded(ui, header), "collapsed imported serial settings")


def wait_for_serial_plateau(ui, serial, start, code):
    expected = re.compile(rf"(?:^| )L0{code:04d}(?:I\d+)?(?: |\n)")
    consecutive = 0

    def observe():
        nonlocal start, consecutive
        if serial.error:
            raise serial.error
        with serial.lock:
            frames = serial.frames[start:]
        start += len(frames)
        for frame in frames:
            consecutive = consecutive + 1 if expected.search(frame["data"]) else 0
            if consecutive == 5:
                return frame["time"]
        return None

    return ui.wait(observe, f"five consecutive exact L0 {code:04d} frames")


def drive_session(ui, serial, label, output):
    ui.wait(ui.painted, "painted imported OFS desktop")
    ui.wait(lambda: green_status(ui), "automatic attach using the original OFS address")
    ui.wait(ui.locate_strips, "imported playback and serial strips")
    if label == "imported":
        ui.window.configure(x=44, y=40, height=920)
        ui.display.sync()
        ui.wait(
            lambda: ui.window.get_geometry().height == 920 and ui.locate_strips(),
            "painted serial options viewport",
        )
        allow_virtual_serial(ui, output)
    connect_serial(ui, serial, output / f"{label}-serial-failure.png")

    def script_painted():
        top, bottom = ui.heatmap_bounds
        pixels = ui.screenshot().crop((120, top, 220, bottom)).getcolors(4096)
        return any(max(color) < 170 for _, color in pixels)

    ui.wait(script_painted, "painted OFS script")
    ui.screenshot().save(output / f"{label}-ofs.png")
    if not ui.paused(True):
        ui.click(ui.play_x, ui.play_y)
        ui.wait(lambda: ui.paused(True), "paused original OFS peer")
    if label == "imported":
        # Wait for the inherited -5s auto-skip to finish before any manual seek.
        ui.wait(lambda: ui.seeked(7, 30), "painted automatic seek before the 12s keyframe")
        ui.screenshot().save(output / "imported-auto-skip.png")
    ui.click(ui.play_x, ui.play_y)
    ui.wait(lambda: ui.paused(False), "OFS reports play")
    ui.click(ui.play_x, ui.play_y)
    ui.wait(lambda: ui.paused(True), "OFS reports pause")
    seeks = []
    receipts = output / f"{label}-seeks.json"

    def seek(seconds, code, phase=""):
        top, _ = ui.heatmap_bounds
        x = 10 + round(580 * seconds / 30)
        previous = ui.screenshot()
        ui.move(x, ui.heatmap_y)
        ui.wait(
            lambda previous=previous, x=x: ui.changed_region(previous, (x - 70, top - 70, x + 70, top - 8)),
            "painted seek preview before pressing",
        )
        # A slow X11 repaint can outlast the exact plateau before auto-home.
        # Keep every frame after the request instead of sampling after paint.
        requested_at = time.monotonic()
        start = serial.count()
        receipt = {
            "seconds": seconds,
            "serialCode": code,
            "requestedAt": requested_at,
            "serialStartFrame": start,
            "phase": phase,
        }
        seeks.append(receipt)
        try:
            ui.pointer_button(True)
            ui.pointer_button(False)
            ui.wait(lambda: ui.seeked(seconds, 30), f"OFS acknowledged {seconds}s")
            receipt["paintedAt"] = time.monotonic()
            ui.screenshot().save(output / f"{label}-seek-{seconds}{phase}.png")
            receipt["serialSettledAt"] = wait_for_serial_plateau(ui, serial, start, code)
            receipt["serialObservedAt"] = time.monotonic()
        finally:
            receipts.write_text(json.dumps(seeks, indent=2) + "\n")

    if label == "imported":
        seek(10, 3200)
        seek(20, 6799)
        ui.click(28, 96)
        ui.wait(lambda: not green_status(ui), "painted OFS disconnection")
        ui.wait(lambda: green_status(ui), "source scan automatically reconnects after the Serial popup")
        ui.wait(lambda: ui.seeked(20, 30), "painted position restored from the reconnected OFS peer")
        ui.wait(script_painted, "project script repainted after the source reconnects")
        seek(10, 3200, "-after-reconnect")
    else:
        seek(20, 6799)
        seek(10, 3200)


def inspect_profile(native, endpoint, tty):
    profile = native.read_text()
    restored = json.loads(profile)
    assert restored["selected_source"] == "ofs"
    assert restored["ofs"] == {
        "visible": True,
        "endpoint": f"ws://{endpoint}/ofs",
        "force_seek": True,
        "auto_connect": True,
    }
    assert restored["vlc"]["auto_connect"] and not restored["vlc"]["saved_password"]
    assert restored["source_scan"] == {"delay_ms": 50, "interval_ms": 150}
    assert "synthetic-windows-ciphertext" not in profile
    serial = restored["serial"]
    assert serial["path"] == tty and serial["preserve_pins"]
    assert serial["baud_rate"] == 115200
    assert serial["axes"]["L0"] == {"enabled": True, "minimum": 0.2, "maximum": 0.8}
    assert serial["update_mode"] == "fixed" and serial["interval_ms"] == 15
    assert serial["offload_elapsed_time"] and not serial["dirty_only"]
    return restored


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-legacy-ofs-") as temporary, ExitStack() as stack:
        root = Path(temporary)
        config = root / "config"
        runtime = root / "runtime"
        runtime.mkdir(mode=0o700)
        serial = SerialProbe(config, args.output)
        stack.callback(serial.close)
        state = config / "rustyfunplayer"
        native = state / "settings.json"
        native.unlink()
        previous = state / "MultiFunPlayer.config.json"
        payload = (
            b"\xef\xbb\xbf"
            + (json.dumps(original_profile(args.endpoint, serial.path), indent=2) + "\n")
            .replace("\n", "\r\n")
            .encode()
        )
        previous.write_bytes(payload)
        environment = dict(
            os.environ,
            XDG_CONFIG_HOME=str(config),
            XDG_RUNTIME_DIR=str(runtime),
            XDG_STATE_HOME=str(root / "state"),
        )
        stack.enter_context(process(["openbox", "--sm-disable"], environment, args.output / "openbox.log"))
        wait_for_window_manager(args.timeout)
        for sessions, label in enumerate(("imported", "reopened"), 1):
            with process([str(args.binary)], environment, args.output / f"{label}.log") as app:
                ui = Controls(set(), args.timeout)
                try:
                    drive_session(ui, serial, label, args.output)
                    ui.close()
                    ui.wait(lambda app=app: app.poll() is not None, "normal desktop shutdown")
                    ui.wait(lambda sessions=sessions: serial.closed_sessions == sessions, "Serial EOF")
                    assert app.returncode == 0
                    restored = inspect_profile(native, args.endpoint, serial.path)
                finally:
                    with suppress(OSError, XError, AssertionError):
                        if not ui.closed:
                            ui.screenshot().save(args.output / f"{label}-failure.png")
                    ui.display.close()
        assert previous.read_bytes() == payload
        backups = list(state.glob("settings-before-legacy-44-*.json"))
        assert len(backups) == 1
        assert backups[0].read_bytes() == payload
        assert backups[0].stat().st_mode & 0o777 == 0o600
        assert serial.closed_sessions == 2
        (args.output / "restored.json").write_text(json.dumps(restored, indent=2) + "\n")
    print("PASS original OFS configuration imports, connects, persists and produces exact Serial output")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=lambda value: Path(value).resolve(), required=True)
    parser.add_argument("--endpoint", required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=70)
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)
    exercise(options)
