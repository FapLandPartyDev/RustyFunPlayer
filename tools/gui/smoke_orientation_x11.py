#!/usr/bin/env python3
"""Switch the native workspace orientation through General Settings."""

import argparse
import json
import os
import tempfile
from contextlib import ExitStack
from pathlib import Path

from mpv import WireCapture, execute, query
from serial_probe import SerialProbe
from smoke_shortcut_x11 import HEADER, SettingsControls, process
from smoke_vlc_x11 import create_media
from smoke_x11 import Controls, media_ready, wait_for_window_manager


class MainWindow(Controls):
    screenshot = SettingsControls.screenshot


def layout(controls, width, height):
    geometry = controls.window.get_geometry()
    if (geometry.width, geometry.height) != (width, height):
        return False
    picture = controls.screenshot()
    paper = (245, 245, 245)
    return (
        picture
        if picture.getpixel((width - 100, 44)) == paper
        and min(picture.getpixel((width - 100, height - 7))) >= 240
        else False
    )


def orient(controls, item, output, timeout):
    controls.open_settings()
    settings = SettingsControls(set(), timeout)
    try:
        wait = settings.wait
        wait(lambda: settings.screenshot().getpixel((200, 16)) == HEADER, "native Settings painted")
        settings.click(50, 51)
        wait(lambda: settings.screenshot().getpixel((20, 61)) == (231, 235, 237), "General tab selected")
        settings.screenshot().save(output)
        before = settings.screenshot()
        settings.click(150, 156)
        wait(lambda: settings.popup_changed(before), "orientation choices painted")
        for _ in range(item + 1):
            settings.press("Down")
        settings.press("Return")
        wait(lambda: not settings.popup_changed(before), "orientation choice accepted")
        settings.dismiss()
    finally:
        settings.display.close()


def toggle_mpv(main):
    before = main.screenshot()
    main.click(535, 61)
    # The horizontal menu is constrained by the shorter viewport and opens
    # over the pointer. Select the MPV row explicitly in both placements.
    item_y = 64 if before.width == 1200 else 97
    main.move(533, item_y)
    main.wait(
        lambda: (
            main.changed_region(before, (455, 80, min(before.width, 700), 147))
            and main.screenshot().getpixel((568, item_y)) == (229, 229, 229)
        ),
        "painted MPV source membership row",
    )
    main.click(533, item_y)


def exercise(args):
    args.output.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="rfp-orientation-") as temporary, ExitStack() as stack:
        root = Path(temporary)
        runtime = root / "runtime"
        runtime.mkdir(mode=0o700)
        config = root / "config"
        profile = config / "rustyfunplayer" / "settings.json"
        env = dict(os.environ, XDG_CONFIG_HOME=str(config), XDG_RUNTIME_DIR=str(runtime))
        stack.enter_context(process(["openbox", "--sm-disable"], env, args.output / "wm.log"))
        wait_for_window_manager(args.timeout)

        with process([str(args.binary)], env, args.output / "app.log") as app:
            main = MainWindow(set(), args.timeout)
            try:
                main.wait(lambda: layout(main, 600, 408), "default vertical workspace")
                orient(main, 0, args.output / "settings-vertical.png", args.timeout)
                horizontal = main.wait(lambda: layout(main, 1200, 316), "compact horizontal workspace")
                assert horizontal.getpixel((250, 100)) == (245, 245, 245), "output stayed in the left column"
                assert horizontal.getpixel((850, 68)) == (245, 245, 245), "media toolbar moved to the right"
                horizontal.save(args.output / "horizontal.png")
                toggle_mpv(main)
                main.wait(main.source_selected, "added MPV in left column")
                main.click(1171, 221)
                matched = main.wait(
                    lambda: layout(main, 1200, 410), "matched horizontal L0-expanded workspace"
                )
                matched.save(args.output / "horizontal-mpv-and-l0.png")
                main.close()
                assert app.wait(timeout=args.timeout) == 0
            finally:
                main.display.close()
        horizontal_settings = json.loads(profile.read_text())
        assert horizontal_settings["orientation"] == "horizontal"
        assert horizontal_settings["source_visible"] and not horizontal_settings["ofs"]["visible"]

        with process([str(args.binary)], env, args.output / "restart.log") as app:
            main = MainWindow(set(), args.timeout)
            try:
                main.wait(lambda: layout(main, 1200, 410), "horizontal state including L0 expansion restored")
                main.click(1171, 221)
                main.wait(lambda: layout(main, 1200, 316), "L0 collapsed in the horizontal workspace")
                orient(main, 1, args.output / "settings-horizontal.png", args.timeout)
                main.wait(lambda: layout(main, 600, 444), "returned to vertical workspace")
                toggle_mpv(main)
                main.wait(lambda: layout(main, 600, 408), "default vertical workspace restored").save(
                    args.output / "vertical.png"
                )
                main.close()
                assert app.wait(timeout=args.timeout) == 0
            finally:
                main.display.close()
        vertical_settings = json.loads(profile.read_text())
        assert vertical_settings["orientation"] == "vertical"
        assert not vertical_settings["source_visible"] and not vertical_settings["ofs"]["visible"]
    print("PASS native General Settings orientation, natural fit and restart")


def playback(args):
    output = args.output / "playback"
    output.mkdir()
    with tempfile.TemporaryDirectory(prefix="rfp-wide-playback-") as temporary, ExitStack() as stack:
        root = Path(temporary)
        endpoint = root / "mpv.sock"
        proxy = root / "trace.sock"
        runtime = root / "runtime"
        runtime.mkdir(mode=0o700)
        config = root / "config"
        env = dict(os.environ, XDG_CONFIG_HOME=str(config), XDG_RUNTIME_DIR=str(runtime))
        profile = config / "rustyfunplayer" / "settings.json"
        serial = SerialProbe(config, output)
        stack.callback(serial.close)
        stack.callback(serial.save)
        settings = json.loads(profile.read_text())
        settings.update(source_visible=True, mpv_endpoint=str(proxy), mpv_auto_start=False)
        settings["serial"].update(visible=True, dirty_only=False)
        profile.write_text(json.dumps(settings))

        media = create_media(root, "orientation.wav")
        media.with_suffix(".funscript").write_text(
            json.dumps(
                {
                    "actions": [
                        {"at": at, "pos": value}
                        for at, value in ((0, 20), (10000, 20), (14000, 80), (29000, 80))
                    ]
                }
            )
        )
        stack.enter_context(process(["openbox", "--sm-disable"], env, output / "wm.log"))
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
                output / "mpv.log",
            )
        )
        wire = WireCapture(proxy, endpoint)
        stack.callback(wire.close)
        app = stack.enter_context(process([str(args.binary)], env, output / "app.log"))
        main = MainWindow(set(), args.timeout)
        stack.callback(main.display.close)
        try:
            wait = main.wait
            wait(lambda: layout(main, 600, 480), "vertical app with source and Serial")
            wait(main.locate_strips, "idle vertical strips")
            wait(lambda: media_ready(endpoint), "real mpv ready")
            main.click(25, 98)
            wait(main.connected, "mpv connected through the native card")
            main.click(25, main.output_y + 36)
            wait(lambda: SerialProbe.status(main, main.output_y, True), "Serial connected before rotation")
            execute(endpoint, ["set_property", "speed", "0.0100"])
            execute(endpoint, ["set_property", "pause", "no"])
            wait(lambda: query(endpoint, "pause") is False, "mpv playing")
            wait(lambda: serial.has_codes(0, {"L0": 3200}), "pre-rotation script target")

            orient(main, 0, output / "vertical-setting.png", args.timeout)
            wait(lambda: layout(main, 1200, 316), "horizontal workspace while playing")
            assert query(endpoint, "pause") is False
            assert SerialProbe.status(main, 153, True), "Serial connection survived rotation"
            after = serial.count()
            main.click(901, 106)
            wait(lambda: wire.has_seek(15.0), "exact 15s seek from the horizontal heatmap")
            wait(lambda: serial.has_codes(after, {"L0": 6799}), "horizontal script target reached Serial")
            assert query(endpoint, "pause") is False
            main.screenshot().save(output / "horizontal-playing.png")
            main.close()
            assert app.wait(timeout=args.timeout) == 0
        finally:
            (output / "mpv-wire.jsonl").write_bytes(wire.raw_bytes())
    print("PASS real mpv and Serial stay active across orientation changes")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=lambda path: Path(path).resolve())
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--timeout", type=float, default=35.0)
    parser.add_argument("--playback", action="store_true")
    options = parser.parse_args()
    exercise(options)
    if options.playback:
        playback(options)
