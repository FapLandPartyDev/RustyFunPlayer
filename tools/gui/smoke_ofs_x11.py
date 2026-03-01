#!/usr/bin/env python3
"""Exercise desktop OFS controls with an external, unmodified OFS 3.2 peer."""

import argparse
import json
import os
import signal
import subprocess
import tempfile
import time
from contextlib import suppress
from functools import partial
from pathlib import Path

from serial_probe import SerialProbe
from smoke_media_shortcuts_x11 import binding, chain
from smoke_shortcut_x11 import press_button
from smoke_x11 import Controls, publish_plugin_control, wait_for, wait_for_window_manager
from Xlib import X, display
from Xlib.error import BadMatch, XError


def green_status(controls):
    colors = controls.screenshot().crop((105, 43, 200, 78)).getcolors(4096)
    return sum(count for count, (r, g, b) in colors if g > r + 40 and g > b + 30) > 10


def stop_process(process):
    if process.poll() is not None:
        return
    with suppress(ProcessLookupError):
        os.killpg(process.pid, signal.SIGTERM)
    try:
        process.wait(timeout=5)
    except subprocess.TimeoutExpired:
        with suppress(ProcessLookupError):
            os.killpg(process.pid, signal.SIGKILL)
        process.wait()


def exercise_axis_settings(controls, serial, wait, output):
    toolbar = controls.axis_y + 36
    primary = (113, 135, 146)
    controls.click(572, toolbar)
    wait(lambda: controls.screenshot().getpixel((300, toolbar + 18)) == primary, "expanded axis settings")
    controls.screenshot().save(output / "axis-settings-default.png")

    def settled(start, code):
        return serial.stroke_codes(start)[-5:] == [code] * 5

    start = serial.count()
    controls.click(113, toolbar + 80)

    def offset_focused():
        image = controls.screenshot()
        return any(image.getpixel((96, y)) == primary for y in range(toolbar + 85, toolbar + 99))

    wait(offset_focused, "focused offset input")
    controls.replace_text("10")
    controls.press("Return")
    wait(lambda: settled(start, 3200), "offset shifts playback before the second keyframe")
    controls.screenshot().save(output / "axis-settings-offset.png")

    def set_half_scale():
        before = controls.screenshot()
        controls.click(470, toolbar + 80)
        wait(
            lambda: controls.changed_region(before, (529, toolbar + 68, 570, toolbar + 88)),
            "focused scale slider",
        )
        controls.press("Home")
        for _ in range(4):
            controls.press("Prior")
        for _ in range(9):
            controls.press("Right")

    start = serial.count()
    set_half_scale()
    wait(lambda: settled(start, 4100), "50% scale on the live serial wire")
    controls.screenshot().save(output / "axis-settings-scaled.png")

    start = serial.count()
    controls.click(350, toolbar + 80)
    controls.click(350, toolbar + 80)
    wait(lambda: settled(start, 3200), "double-click restores 100% scale")
    controls.screenshot().save(output / "axis-settings-scale-reset.png")
    start = serial.count()
    set_half_scale()
    wait(lambda: settled(start, 4100), "50% scale before saving settings")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--endpoint", required=True, help="host and port of the original peer")
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--timeout", type=float, default=30.0)
    parser.add_argument(
        "--axis-settings", action="store_true", help="test offset and scale with the OFS fixture"
    )
    parser.add_argument("--plugin-media", action="store_true", help="exercise native C# media controls")
    parser.add_argument("--auto-connect-shortcuts", action="store_true")
    parser.add_argument("--endpoint-shortcut", action="store_true")
    arguments = parser.parse_args()
    output = arguments.output
    output.mkdir(parents=True, exist_ok=True)
    wait = partial(wait_for, timeout=arguments.timeout)
    serial_first = arguments.auto_connect_shortcuts or arguments.endpoint_shortcut

    initial_display = display.Display()
    clients = initial_display.screen().root.get_full_property(
        initial_display.intern_atom("_NET_CLIENT_LIST"), X.AnyPropertyType
    )
    initial_windows = set(clients.value) if clients else set()
    initial_display.close()

    with tempfile.TemporaryDirectory(prefix="rfp-ofs-gui-") as temporary:
        directory = Path(temporary)
        config = directory / "config"
        runtime = directory / "runtime"
        runtime.mkdir(mode=0o700)
        serial = SerialProbe(config, output)
        processes = []
        controls = None
        settings_file = config / "rustyfunplayer/settings.json"
        settings = json.loads(settings_file.read_text())
        settings["serial"]["visible"] = True
        settings["serial"]["dirty_only"] = False
        settings["serial"]["offload_elapsed_time"] = True
        settings["motion"] = {"L0": {"interpolation": "step", "auto_home_enabled": False}}
        settings["source_visible"] = True
        buttons = []
        if arguments.auto_connect_shortcuts:
            buttons.extend(
                (
                    binding("OFSAUTO", "OFS::AutoConnectEnabled::Set", True),
                    binding("OFSDISARM", "OFS::AutoConnectEnabled::Set", False),
                    binding("OFSTOGGLE", "OFS::AutoConnectEnabled::Toggle"),
                )
            )
        if arguments.endpoint_shortcut:
            buttons.append(
                chain(
                    "OFSURI",
                    ("OFS::Uri::Set", f"WS://{arguments.endpoint}/ofs"),
                    ("OFS::Uri::Set", "invalid endpoint"),
                    ("OFS::Uri::Set", "ws://127.0.0.1:65536/ofs"),
                )
            )
        if buttons:
            settings["shortcuts"] = {"buttons": buttons}
        settings_file.write_text(json.dumps(settings))
        environment = dict(os.environ, XDG_CONFIG_HOME=str(config), XDG_RUNTIME_DIR=str(runtime))

        try:
            with (output / "openbox.log").open("w") as wm_log, (output / "app.log").open("w") as app_log:
                for command, log in (
                    (["openbox", "--sm-disable"], wm_log),
                    ([str(arguments.binary.resolve())], app_log),
                ):
                    processes.append(
                        subprocess.Popen(
                            command, stdout=log, stderr=log, env=environment, start_new_session=True
                        )
                    )
                    if command[0] == "openbox":
                        wait_for_window_manager(arguments.timeout)
                controls = Controls(initial_windows, arguments.timeout)
                wait(controls.painted, "painted desktop")
                # GetImage requires the full window to lie inside the root.
                # Openbox can place the initial compact window near the
                # center, where resizing only its height clips the bottom.
                controls.window.configure(x=40, y=36, height=920)
                controls.display.sync()

                def resized_capture():
                    if controls.window.get_geometry().height != 920:
                        return None
                    with suppress(BadMatch):
                        return controls.screenshot()
                    return None

                wait(resized_capture, "fully visible resized desktop")
                controls.click(535, 61)
                wait(
                    lambda: any(
                        max(color) < 120
                        for _, color in controls.screenshot().crop((494, 114, 537, 125)).getcolors(500)
                    ),
                    "painted OFS entry in the source membership menu",
                )
                controls.click(509, 119)
                underline = (113, 135, 146)
                wait(lambda: controls.screenshot().getpixel((130, 78)) == underline, "selected OFS tab")
                controls.click(55, 54)
                wait(lambda: controls.screenshot().getpixel((35, 78)) == underline, "clicked MPV tab")
                controls.press("End")
                wait(lambda: controls.screenshot().getpixel((130, 78)) == underline, "End selects OFS")
                controls.press("Home")
                wait(lambda: controls.screenshot().getpixel((35, 78)) == underline, "Home selects MPV")
                controls.press("Right")
                wait(lambda: controls.screenshot().getpixel((130, 78)) == underline, "Right selects OFS")
                controls.screenshot().save(output / "ofs-source-tabs.png")

                before = controls.screenshot().getpixel((10, 10))
                controls.click(572, 61)
                wait(
                    lambda: (
                        (image := controls.screenshot()).getpixel((10, 10)) != before
                        and min(image.getpixel((425, 500))) > 247
                    ),
                    "shared scan settings",
                )
                controls.screenshot().save(output / "ofs-common-settings.png")
                controls.click(325, 457)
                controls.replace_text("2600", focus_point=(300, 448))
                controls.click(325, 484)
                controls.replace_text("5100", focus_point=(300, 475))
                controls.press("Escape")
                wait(lambda: controls.screenshot().getpixel((10, 10)) == before, "closed scan settings")

                controls.click(573, 98)
                wait(
                    lambda: controls.locate_strips() and controls.heatmap_y > 240,
                    "expanded OFS endpoint and force-seek controls",
                )
                controls.screenshot().save(output / "ofs-settings.png")
                host, port = arguments.endpoint.rsplit(":", 1)
                before = controls.screenshot()
                controls.click(239, 149)
                controls.replace_text(
                    "1" if arguments.endpoint_shortcut else port,
                    focus_point=(175, 159),
                    focus_color=underline,
                )
                wait(lambda: controls.changed_region(before, (218, 135, 268, 157)), "edited OFS port")
                controls.click(160, 149)
                controls.replace_text(host, focus_point=(175, 159), focus_color=underline)
                controls.press("Home")
                assert controls.screenshot().getpixel((130, 78)) == underline
                controls.screenshot().save(output / "ofs-endpoint-edited.png")
                before = controls.screenshot()
                controls.click(528, 149)
                wait(lambda: controls.changed_region(before, (508, 136, 549, 162)), "enabled Force seek")
                if serial_first:
                    controls.click(25, controls.output_y + 36)
                    wait(
                        lambda: serial.status(controls, controls.output_y, True),
                        "connected kernel PTY before OFS starts",
                    )
                    assert not green_status(controls)
                if arguments.endpoint_shortcut:
                    before = controls.screenshot()
                    press_button(serial, "OFSURI")
                    wait(
                        lambda: controls.changed_region(before, (218, 136, 268, 156)),
                        "shortcut paints the new OFS port",
                    )
                    controls.screenshot().save(output / "ofs-shortcut-endpoint.png")
                if arguments.auto_connect_shortcuts:
                    press_button(serial, "OFSAUTO")
                else:
                    controls.click(25, 98)
                wait(lambda: green_status(controls), "connected original OFS")

                def script_loaded():
                    top, bottom = controls.heatmap_bounds
                    curve = controls.screenshot().crop((120, top, 220, bottom))
                    return any(max(color) < 170 for _, color in curve.getcolors(4096))

                wait(script_loaded, "painted OFS script curve")
                controls.screenshot().save(output / "ofs-connected.png")

                header = controls.output_y
                if not serial_first:
                    controls.click(25, header + 36)
                    wait(lambda: serial.status(controls, header, True), "connected kernel PTY")
                controls.screenshot().save(output / "ofs-serial-connected.png")

                # Each click goes through the actual GPUI timeline, playback
                # owner and live peer. Step makes each settled target exact.
                for seconds, code in ((10, 3200), (20, 6799)):
                    start = serial.count()
                    controls.click(10 + round(580 * seconds / 30), controls.heatmap_y)
                    wait(
                        lambda seconds=seconds: controls.seeked(seconds, 30),
                        f"peer-reported seek to {seconds} seconds",
                    )
                    wait(
                        lambda code=code, start=start: code in serial.stroke_codes(start),
                        f"exact TCode {code}",
                    )
                    controls.screenshot().save(output / f"ofs-seek-{seconds}.png")

                if not controls.paused(True):
                    controls.click(controls.play_x, controls.play_y)
                    wait(lambda: controls.paused(True), "confirmed OFS pause")
                controls.click(controls.play_x, controls.play_y)
                wait(lambda: controls.paused(False), "confirmed OFS play")
                controls.click(controls.play_x, controls.play_y)
                wait(lambda: controls.paused(True), "confirmed OFS pause")

                if arguments.plugin_media:
                    publish = partial(publish_plugin_control, config)
                    start = serial.count()
                    publish("new MediaSeekMessage(TimeSpan.FromSeconds(10))")
                    wait(lambda: controls.seeked(10, 30), "C# plugin seeks the real OFS peer")
                    wait(lambda: 3200 in serial.stroke_codes(start), "C# plugin seek reaches TCode")
                    publish("new MediaPlayPauseMessage(true)")
                    wait(lambda: controls.paused(False), "C# plugin plays the OFS peer")
                    publish("new MediaPlayPauseMessage(false)")
                    wait(lambda: controls.paused(True), "C# plugin pauses the OFS peer")
                    start = serial.count()
                    publish("new MediaSeekMessage(TimeSpan.FromSeconds(20))")
                    wait(lambda: controls.seeked(20, 30), "C# plugin restores the second OFS position")
                    wait(
                        lambda: 6799 in serial.stroke_codes(start),
                        "C# plugin restores the second TCode target",
                    )
                    print("PASS native C# media controls → OFS → TCode L0=3200 and 6799")

                if arguments.axis_settings:
                    exercise_axis_settings(controls, serial, wait, output)

                before = controls.screenshot()
                if arguments.auto_connect_shortcuts:
                    press_button(serial, "OFSDISARM")
                    wait(
                        lambda: controls.changed_region(before, (52, 90, 77, 110)),
                        "Set disables OFS auto-connect",
                    )
                    assert green_status(controls), "changing the preference disconnected the peer"
                controls.click(25, 98)
                wait(lambda: not green_status(controls), "joined OFS disconnect")
                if arguments.auto_connect_shortcuts:
                    deadline = time.monotonic() + 5.4

                    def remained_disconnected():
                        assert not green_status(controls), "OFS reattached while the preference was off"
                        return time.monotonic() >= deadline

                    wait(remained_disconnected, "OFS remains disconnected across a scan")
                    press_button(serial, "OFSTOGGLE")
                    wait(lambda: green_status(controls), "Toggle re-enables OFS automatic attachment")
                    wait(script_loaded, "reattached OFS project script")
                    controls.screenshot().save(output / "ofs-toggle-reattached.png")
                else:
                    before = controls.screenshot()
                    controls.click(64, 98)
                    wait(
                        lambda: controls.changed_region(before, (52, 90, 77, 110)),
                        "enabled OFS auto-connect",
                    )
                controls.close()
                wait(lambda: processes[-1].poll() is not None, "normal desktop shutdown")
                assert processes[-1].returncode == 0
                wait(lambda: serial.closed_sessions >= 1, "serial EOF after desktop close")
                restored = json.loads(settings_file.read_text())
                assert restored["ofs"]["visible"] is True
                assert restored["ofs"]["endpoint"] == f"ws://{arguments.endpoint}/ofs"
                assert restored["ofs"]["force_seek"] is True
                assert restored["ofs"]["auto_connect"] is True
                assert restored["selected_source"] == "ofs"
                assert restored["source_scan"] == {"delay_ms": 2600, "interval_ms": 5100}
                if arguments.axis_settings:
                    assert restored["axis_expanded"] is True
                    assert restored["motion"]["L0"]["offset"] == 10.0
                    assert restored["motion"]["L0"]["scale"] == 0.5
                (output / "ofs-settings-saved.json").write_text(json.dumps(restored, indent=2) + "\n")
                controls.display.close()
                controls = None
                with (output / "app-restarted.log").open("w") as restart_log:
                    processes.append(
                        subprocess.Popen(
                            [str(arguments.binary.resolve())],
                            stdout=restart_log,
                            stderr=restart_log,
                            env=environment,
                            start_new_session=True,
                        )
                    )
                    controls = Controls(initial_windows, arguments.timeout)
                    wait(controls.locate_strips, "restored OFS source layout")
                    wait(lambda: green_status(controls), "restored OFS auto-connect after restart")
                    wait(script_loaded, "restored OFS project script")
                    controls.screenshot().save(output / "ofs-restarted.png")
                    controls.close()
                    wait(lambda: processes[-1].poll() is not None, "restarted desktop shutdown")
                    assert processes[-1].returncode == 0
                if arguments.auto_connect_shortcuts:
                    print("PASS original OFS with native Auto-connect shortcuts and timed serial seeks")
                if arguments.endpoint_shortcut:
                    print("PASS native OFS URI shortcut replaces an incorrect port and survives restart")
                print("PASS native GPUI OFS source: original peer, exact PTY seeks, play/pause and settings")
        finally:
            if controls and not controls.closed:
                with suppress(OSError, XError, AssertionError):
                    controls.screenshot().save(output / "last-state.png")
            for process in reversed(processes):
                stop_process(process)
            if controls:
                controls.display.close()
            serial.close()


if __name__ == "__main__":
    main()
