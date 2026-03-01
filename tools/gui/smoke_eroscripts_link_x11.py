#!/usr/bin/env python3
"""Run the unchanged EroScripts AutoConfigureL1 sample in the native app."""

import argparse
import hashlib
import json
import os
import tempfile
from contextlib import ExitStack
from pathlib import Path

from mpv import execute, query
from serial_probe import SerialProbe
from smoke_shortcut_x11 import connect, process, wait_for_plugin
from smoke_vlc_x11 import create_media
from smoke_x11 import Controls, wait_for_window_manager

FIXTURE_HASH = "2c1ea36c5575c869ee7e8354a16892b6f242f703e6d1ba90ebdc9fc44329a90a"


def seek_targets(controls, endpoint, serial, position, stroke, surge, description, *, hold=0.0):
    count = serial.count()
    execute(endpoint, ["set_property", "time-pos", str(position)])
    controls.wait(lambda: query(endpoint, "time-pos") == position, "mpv paused at requested position")
    if hold == 0.0:
        controls.wait(lambda: serial.has_codes(count, {"L0": stroke, "L1": surge}), description)
        return

    expected = {f"L0{stroke:04d}", f"L1{surge:04d}"}

    def sustained():
        began = None
        with serial.lock:
            for frame in serial.frames[count:]:
                if not expected.issubset(command.partition("I")[0] for command in frame["data"].split()):
                    began = None
                elif began is None:
                    began = frame["time"]
                elif frame["time"] - began >= hold:
                    return True
        return False

    controls.wait(sustained, description)


def configure_link(controls, endpoint, serial, output):
    axis_y = controls.axis_y

    def icon_active():
        colors = controls.screenshot().crop((127, axis_y + 27, 148, axis_y + 47)).getcolors()
        return any(count > 8 and color == (0, 140, 26) for count, color in colors)

    def popup_open():
        return max(controls.screenshot().getpixel((118, axis_y + 105))) < 245

    def open_popup():
        controls.click(137, axis_y + 36)
        controls.wait(popup_open, "opaque link settings popup")

    seek_targets(controls, endpoint, serial, 3.0, 3750, 6499, "direct repository L1")
    open_popup()
    controls.click(137, axis_y + 107)
    controls.wait(icon_active, "link priority enabled without a target")
    seek_targets(controls, endpoint, serial, 3.5, 3875, 6499, "priority without a target retains direct L1")
    if not popup_open():
        open_popup()
    controls.click(200, axis_y + 77)

    def picker_open():
        colors = controls.screenshot().crop((182, axis_y + 147, 210, axis_y + 157)).getcolors()
        return sum(count for count, color in colors if max(color) < 80) > 5

    controls.wait(picker_open, "link target picker opened")
    controls.screenshot().save(output / "link-picker.png")
    controls.move(193, axis_y + 105)
    controls.wait(
        lambda: controls.screenshot().getpixel((215, axis_y + 105)) != (255, 255, 255),
        "first link target highlighted",
    )
    controls.pointer_button(True)
    controls.pointer_button(False)
    controls.wait(lambda: not picker_open(), "link target selection closed the picker")
    seek_targets(
        controls, endpoint, serial, 3.0, 3750, 4250, "priority-linked L1 and plugin adjustment", hold=0.65
    )
    controls.wait(
        lambda: controls.screenshot().getpixel((282, axis_y + 111)) == (113, 135, 146),
        "the applied 50% scale is painted",
    )
    if not popup_open():
        open_popup()
    controls.screenshot().save(output / "link-target-and-priority.png")
    controls.click(237, axis_y + 77)
    controls.click(494, axis_y + 46)
    seek_targets(controls, endpoint, serial, 3.5, 3875, 6499, "cleared link restores preferred direct L1")
    assert icon_active(), "Clearing the target should preserve the priority preference"


def exercise(args):
    source = args.fixture.read_bytes()
    assert hashlib.sha256(source).hexdigest() == FIXTURE_HASH, "Unchanged EroScripts fixture required"
    with tempfile.TemporaryDirectory(prefix="rfp-eroscripts-link-") as temporary, ExitStack() as stack:
        directory = Path(temporary)
        configuration = directory / "config"
        endpoint = directory / "mpv.sock"
        serial = SerialProbe(configuration, args.output, args.serial_max_bytes)
        stack.callback(serial.close)
        settings_file = configuration / "rustyfunplayer/settings.json"
        settings = json.loads(settings_file.read_text())
        settings.update(
            source_visible=True,
            mpv_endpoint=str(endpoint),
            mpv_auto_start=False,
            sync={"duration": 0.5},
            motion={
                "L0": {"auto_home_enabled": False, "interpolation": "linear"},
                "L1": {
                    "auto_home_enabled": False,
                    "interpolation": "linear",
                    "link_axis": None if args.configure_link else "L0",
                },
            },
        )
        settings["serial"].update(visible=True, dirty_only=False)
        settings["serial"]["axes"]["L0"].update(minimum=0.3, maximum=0.7)
        settings_file.write_text(json.dumps(settings))
        plugins = settings_file.parent / "Plugins"
        plugins.mkdir()
        (plugins / "AutoConfigureL1.cs").write_bytes(source)
        runtime = directory / "runtime"
        runtime.mkdir(mode=0o700)
        env = dict(os.environ, XDG_RUNTIME_DIR=str(runtime), XDG_CONFIG_HOME=str(configuration))
        media = create_media(directory, "Linked input.wav", 20)
        media.with_suffix(".funscript").write_text(
            json.dumps({"actions": [{"at": 0, "pos": 0}, {"at": 8000, "pos": 50}, {"at": 16000, "pos": 100}]})
        )
        direct = directory / "Manual L1.funscript"
        direct.write_text(json.dumps({"actions": [{"at": 0, "pos": 75}, {"at": 16000, "pos": 75}]}))
        if args.configure_link:
            media.with_suffix(".surge.funscript").write_bytes(direct.read_bytes())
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
        app = stack.enter_context(process([str(args.binary)], env, args.output / "app.log"))
        controls = Controls(set(), args.timeout)
        stack.callback(controls.display.close)
        try:
            controls.wait(controls.painted, "native desktop painted")
            wait_for_plugin(controls, args.output / "plugin-running.png")
            connect(controls, endpoint, serial, args.output / "serial-connect-failure.png")
            if not args.configure_link:
                seek_targets(
                    controls, endpoint, serial, 3.0, 3750, 4250, "linked L1 at scale 50% and offset -1 s"
                )
            controls.click(79, controls.axis_y)
            controls.wait(lambda: controls.selected_axis(1), "L1 axis selected")
            controls.click(577, controls.axis_y + 36)

            def details_painted():
                picture = controls.screenshot()
                return picture.height >= 530 and picture.getpixel((3, picture.height - 4)) == (250, 250, 250)

            controls.wait(details_painted, "axis details expanded and painted")
            if args.configure_link:
                configure_link(controls, endpoint, serial, args.output)
                expected_scale, expected_offset, expected_target = 1.0, 0.0, None
                controls.screenshot().save(args.output / "link-cleared-axis-settings.png")
            else:
                controls.screenshot().save(args.output / "linked-axis-settings.png")
                expected_target = "L0"
                if args.linked_only:
                    expected_scale, expected_offset = 0.5, -1.0
                else:
                    controls.drop_files([direct], 79, controls.axis_y)
                    seek_targets(
                        controls, endpoint, serial, 3.5, 3875, 6499, "direct L1 at scale 100% and offset 0 s"
                    )
                    controls.screenshot().save(args.output / "direct-axis-settings.png")
                    expected_scale, expected_offset = 1.0, 0.0
            controls.close()
            controls.wait(lambda: app.poll() is not None, "normal app exit")
            assert app.returncode == 0
            controls.wait(lambda: serial.closed_sessions == 1, "native Serial session closed")
            saved = json.loads(settings_file.read_text())["motion"]["L1"]
            assert (saved["scale"], saved["offset"], saved["link_axis"]) == (
                expected_scale,
                expected_offset,
                expected_target,
            )
            if args.configure_link:
                assert saved["link_axis_has_priority"] is True
            (args.output / "saved-l1.json").write_text(json.dumps(saved, indent=2) + "\n")
        finally:
            if not controls.closed:
                controls.screenshot().save(args.output / "last.png")
            serial.save()
    print("PASS unchanged EroScripts AutoConfigureL1, real mpv, native Serial and exact script parameters")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=lambda path: Path(path).resolve())
    parser.add_argument("--fixture", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--timeout", type=float, default=45.0)
    parser.add_argument("--serial-max-bytes", type=int, default=4_000_000)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--linked-only", action="store_true")
    mode.add_argument("--configure-link", action="store_true")
    arguments = parser.parse_args()
    arguments.output.mkdir(parents=True, exist_ok=True)
    exercise(arguments)
