#!/usr/bin/env python3
"""Drive two independent native Serial targets from real mpv and kernel PTYs."""

import argparse
import json
import os
import tempfile
from contextlib import ExitStack
from pathlib import Path

from mpv import execute, query
from serial_advanced import capture_window, find_popup
from serial_probe import SerialProbe, add_output, output_tab_selected, select_output
from smoke_axis_bypass_set_x11 import chain
from smoke_media_shortcuts_x11 import SEEK_TIME
from smoke_shortcut_x11 import press_button, process
from smoke_sync_x11 import REASONS, SEEK
from smoke_vlc_x11 import create_media
from smoke_x11 import Controls, media_ready, wait_for_window_manager

AXES = ("L0", "L1", "L2", "R0", "R1", "R2")


def connected(ui, header, index):
    offset = 100 * index
    colors = ui.screenshot().crop((12 + offset, header - 2, 103 + offset, header + 15)).getcolors()
    return sum(count for count, (r, g, b) in colors if g > r + 40 and g > b + 30) > 5


def connect_output(ui, header, serial, index):
    select_output(ui, header, index)
    start = serial.count()
    ui.click(25, header + 36)
    ui.wait(lambda: connected(ui, header, index), f"Serial index {index} is connected")
    return start


def open_both(ui, endpoint, primary, secondary):
    ui.wait(ui.painted, "main window painted")
    ui.wait(lambda: media_ready(endpoint), "real mpv ready")
    execute(endpoint, ["set_property", "time-pos", "5"])
    ui.click(25, 99)
    ui.wait(ui.connected, "real mpv connected")
    ui.wait(ui.locate_strips, "native output strip painted")
    header = ui.output_y
    first = connect_output(ui, header, primary, 0)
    second = connect_output(ui, header, secondary, 1)
    # A fresh Polled target waits for a new media event when joining paused
    # playback. Both outputs must see the same explicit seek.
    execute(endpoint, ["set_property", "time-pos", "7"])
    ui.wait(lambda: 3200 in primary.stroke_codes(first), "first Serial target applies its own mapping")
    ui.wait(lambda: 3500 in secondary.stroke_codes(second), "second Serial target applies its own mapping")
    return header


def seek_from_port(ui, endpoint, primary, secondary, button, time, first_code, second_code):
    before_first = primary.count()
    before_second = secondary.count()
    press_button(secondary, button)
    ui.wait(lambda: query(endpoint, "time-pos") == time, f"Serial index 1 controls real mpv at {time}s")
    if first_code is not None:
        ui.wait(lambda: first_code in primary.stroke_codes(before_first), "fixed output reaches its target")
    ui.wait(lambda: second_code in secondary.stroke_codes(before_second), "Polled output reaches its target")


def replace_first(ui, endpoint, header, primary, secondary, output):
    select_output(ui, header, 0)
    ui.click(101, header - 9)
    ui.wait(lambda: primary.count() and primary.closed_sessions == 2, "first Serial is removed and joined")
    ui.wait(lambda: connected(ui, header, 0), "second Serial stays connected in the remaining tab")
    before = primary.count()
    seek_from_port(ui, endpoint, primary, secondary, "LOW", 5, None, 3500)
    assert primary.count() == before

    add_output(ui, header, "Serial", keyboard=True)
    ui.wait(
        lambda: (
            output_tab_selected(ui, header, 1) and not connected(ui, header, 1) and connected(ui, header, 0)
        ),
        "lowest free index is reused with a fresh disconnected target",
    )
    ui.screenshot().save(output / "fresh-zero-with-running-one.png")
    ui.click(577, header + 36)
    ui.wait(lambda: SerialProbe.settings_expanded(ui, header), "new target has its own open settings")
    ui.click(224, header + 86)
    popup = ui.wait(lambda: find_popup(ui), "native Advanced Serial settings")
    before = ui.wait(lambda: capture_window(popup), "painted Advanced Serial settings")
    main = ui.window
    ui.window = popup
    try:
        ui.click(11, 250)
        ui.move(120, 250)
        ui.wait(
            lambda: (
                (after := capture_window(popup)) is not None
                and after.crop((2, 243, 20, 264)).tobytes() != before.crop((2, 243, 20, 264)).tobytes()
            ),
            "PTY pin preservation is checked for the new index",
        )
    finally:
        ui.window = main
    ui.press("Escape")
    ui.wait(lambda: find_popup(ui) is None, "closed Advanced settings")
    ui.click(107, header + 86)
    ui.replace_text(primary.path)
    ui.press("Return")
    SerialProbe.set_stroke_range(ui, header, initial=(0, 100))
    ui.move(420, header + 144)
    ui.screenshot().save(output / "fresh-zero-settings.png")
    ui.click(577, header + 36)
    ui.wait(lambda: not SerialProbe.settings_expanded(ui, header), "fresh target settings collapse")
    start = connect_output(ui, header, primary, 1)
    ui.wait(lambda: 3800 in primary.stroke_codes(start), "fresh range is active")
    # Continuous output makes the exact settled position observable even if
    # dirty-only suppression skips the last sub-increment change.
    primary.open_fixed_timing(ui, header)
    start = primary.count()
    ui.click(444, header + 230)
    ui.wait(lambda: primary.full_frame_after(start), "fresh Serial sends complete frames")
    ui.press("Escape")
    seek_from_port(ui, endpoint, primary, secondary, "HIGH", 20, 6199, 6499)
    assert connected(ui, header, 0) and connected(ui, header, 1)
    ui.screenshot().save(output / "reused-zero-both-connected.png")


def run(args):
    with tempfile.TemporaryDirectory(prefix="rfp-indexed-serial-") as directory, ExitStack() as stack:
        root = Path(directory)
        configuration = root / "config"
        runtime = root / "runtime"
        runtime.mkdir(mode=0o700)
        endpoint = root / "mpv.sock"
        media = create_media(root, "two native Serial targets.wav")
        script = media.with_suffix(".funscript").read_bytes()
        for suffix in (".surge", ".sway", ".twist", ".roll", ".pitch"):
            media.with_suffix(f"{suffix}.funscript").write_bytes(script)
        (args.output / "primary").mkdir()
        (args.output / "secondary").mkdir()
        primary = SerialProbe(configuration, args.output / "primary")
        stack.callback(primary.close)
        secondary = SerialProbe(root / "other-config", args.output / "secondary")
        stack.callback(secondary.close)

        profile = configuration / "rustyfunplayer/settings.json"
        settings = json.loads(profile.read_text())
        settings["serial"].update(visible=True, dirty_only=False, update_mode="fixed")
        settings.update(
            allow_window_resize=True,
            window_height=900,
            source_visible=True,
            mpv_endpoint=str(endpoint),
            mpv_auto_start=False,
            auto_skip={"enabled": False},
            motion={axis: {"auto_home_enabled": False} for axis in AXES},
            sync={"duration": 0.50, "ignored_reasons": [*REASONS, SEEK]},
            serial_instances={
                "1": {
                    "visible": True,
                    "path": secondary.path,
                    "preserve_pins": True,
                    "update_mode": "polled",
                    "additional_polled_duration_ms": 25,
                    "axes": {axis: {"minimum": 0.25, "maximum": 0.75} for axis in AXES},
                }
            },
            shortcuts={
                "buttons": [
                    chain("HIGH", (SEEK_TIME, 20.0)),
                    chain("LOW", (SEEK_TIME, 5.0)),
                ],
            },
        )
        profile.write_text(json.dumps(settings))
        env = dict(
            os.environ,
            XDG_CONFIG_HOME=str(configuration),
            XDG_RUNTIME_DIR=str(runtime),
            XDG_STATE_HOME=str(root / "state"),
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
        for stage in ("initial", "restart"):
            with process([args.binary], env, args.output / f"{stage}.log") as app:
                ui = Controls(set(), args.timeout)
                try:
                    header = open_both(ui, endpoint, primary, secondary)
                    seek_from_port(ui, endpoint, primary, secondary, "HIGH", 20, 6799, 6499)
                    ui.screenshot().save(args.output / f"{stage}-two-serial.png")
                    if stage == "restart":
                        replace_first(ui, endpoint, header, primary, secondary, args.output)
                    ui.close()
                    ui.wait(lambda: app.poll() is not None, "normal shutdown")
                    assert app.returncode == 0
                    n_primary, n_secondary = (1, 1) if stage == "initial" else (3, 2)
                    ui.wait(
                        lambda expected=(n_primary, n_secondary): (
                            (
                                primary.closed_sessions,
                                secondary.closed_sessions,
                            )
                            == expected
                        ),
                        "all target endpoints close",
                    )
                    saved = json.loads(profile.read_text())
                    assert saved["serial"]["path"] == primary.path
                    assert saved["serial"]["preserve_pins"]
                    assert saved["serial"]["update_mode"] == "fixed"
                    assert saved["serial_instances"]["1"]["path"] == secondary.path
                    assert saved["serial_instances"]["1"]["update_mode"] == "polled"
                    assert saved["serial_instances"]["1"]["additional_polled_duration_ms"] == 25
                    assert saved["selected_output"] == "serial"
                    assert saved["selected_output_index"] == int(stage == "initial")
                    if stage == "restart":
                        assert saved["serial"]["dirty_only"] is False
                        assert saved["serial"]["axes"]["L0"]["minimum"] == 0.3
                        assert saved["serial"]["axes"]["L0"]["maximum"] == 0.7
                    (args.output / f"{stage}-settings.json").write_text(json.dumps(saved, indent=2))
                finally:
                    if not ui.closed:
                        ui.screenshot().save(args.output / f"{stage}-last.png")
                    ui.display.close()
                    primary.save()
                    secondary.save()
    print("PASS native two indexed Serial targets, restart, removal, index reuse, and shutdown")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=45)
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)
    run(options)
