#!/usr/bin/env python3
"""Exercise chapter and bookmark shortcuts through real mpv and native Serial."""

import argparse
import json
import os
import tempfile
from contextlib import ExitStack
from pathlib import Path

from mpv import WireCapture, execute, query
from serial_probe import SerialProbe
from smoke_media_shortcuts_x11 import binding
from smoke_shortcut_x11 import (
    HEADER,
    SettingsControls,
    action_divider,
    click_and_paint,
    connect,
    numeric_field_y,
    press_button,
    process,
)
from smoke_vlc_x11 import create_media
from smoke_x11 import Controls, media_ready, wait_for_window_manager

CHAPTER_NAME = "Media::Chapter::SeekToByName"
CHAPTER_VALUE = "bEtA cUt"
GESTURES = (
    ("CHAPTER_NAME", CHAPTER_NAME, CHAPTER_VALUE, 1.0, 16.0),
    ("CHAPTER_NEXT", "Media::Chapter::SeekToNext", None, 14.6, 24.0),
    ("CHAPTER_PREV", "Media::Chapter::SeekToPrev", None, 17.0, 5.0),
    ("CHAPTER_INDEX", "Media::Chapter::SeekToByIndex", 2, 10.0, 24.0),
    ("BOOKMARK_NAME", "Media::Bookmark::SeekToByName", "FINISH", 2.0, 25.0),
    ("BOOKMARK_NEXT", "Media::Bookmark::SeekToNext", None, 12.6, 25.0),
    ("BOOKMARK_PREV", "Media::Bookmark::SeekToPrev", None, 16.0, 14.0),
    ("BOOKMARK_INDEX", "Media::Bookmark::SeekToByIndex", 0, 19.0, 3.0),
)


def configure_name(ui, output):
    ui.open_settings()
    panel = SettingsControls(set(), ui.wait.keywords["timeout"])
    try:
        wait = panel.wait
        wait(lambda: panel.screenshot().getpixel((200, 16)) == HEADER, "Settings paints")
        wait(panel.active, "Settings is focused")
        panel.select_shortcut_tab()
        panel.select_binding(0, output, "chapter-binding")
        click_and_paint(panel, output, (58, 457), (25, 300, 550, 410), "chapter-actions")
        divider = action_divider(panel)
        assigned = divider - 43
        before = panel.screenshot()
        panel.click(197, divider + 18)
        panel.replace_text(CHAPTER_NAME)
        wait(lambda: panel.changed_region(before, (40, divider + 34, 440, divider + 86)), "chapter filter")
        click_and_paint(
            panel, output, (546, divider + 45), (28, assigned - 10, 430, assigned + 10), "chapter-assigned"
        )
        panel.click(474, assigned)
        y = numeric_field_y(panel)
        panel.click(286, y)
        panel.replace_text(CHAPTER_VALUE, (202, y))

        def name_painted():
            field = panel.screenshot().crop((210, y - 6, 310, y + 6))
            return sum(count for count, color in field.getcolors(1200) if max(color) < 100) > 20

        wait(name_painted, "chapter name visibly painted")
        panel.screenshot().save(output / "chapter-name.png")
        panel.press("Escape")
        wait(lambda: panel.screenshot().getpixel((10, 117)) == (248, 248, 248), "chapter dialog closes")
        panel.select_binding(1, output, "chapter-index-binding")
        panel.click(474, action_divider(panel) - 43)
        y = numeric_field_y(panel)
        panel.click(286, y)
        panel.replace_text("1.6", (202, y))
        panel.press("Return")
        panel.press("Escape")
        wait(lambda: panel.screenshot().getpixel((10, 117)) == (248, 248, 248), "index dialog closes")
        panel.dismiss()
        wait(lambda: panel.find_window() is None, "Settings closes")
    finally:
        if panel.find_window() is not None:
            panel.screenshot().save(output / "settings-last.png")
        panel.display.close()


def seek(ui, serial, capture, endpoint, button, before, target):
    execute(endpoint, ["set_property", "time-pos", f"{before:.4f}"])
    ui.wait(lambda: ui.seeked(before, 30), f"presented starting position {before}")
    observed = len(capture.frames())
    press_button(serial, button)
    expected = f'{{ "command": ["set_property", "time-pos", "{target:.4f}"] }}\n'.encode()
    ui.wait(lambda: expected in capture.frames()[observed:], f"{button} sent exact seek {target}")
    ui.wait(lambda: abs((query(endpoint, "time-pos") or 0.0) - target) < 0.15, "mpv applied the seek")


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-marker-shortcuts-") as directory, ExitStack() as stack:
        root = Path(directory)
        config = root / "config"
        runtime = root / "runtime"
        runtime.mkdir(mode=0o700)
        media = create_media(root, "marker shortcut fixture.wav")
        sidecar = media.with_suffix(".funscript")
        script = json.loads(sidecar.read_text())
        script["metadata"] = {
            "chapters": [
                {"name": name, "startTime": f"00:00:{start:02}", "endTime": f"00:00:{end:02}"}
                for name, start, end in (("First", 5, 9), ("Beta Cut", 16, 19), ("Last", 24, 28))
            ],
            "bookmarks": [
                {"name": name, "time": f"00:00:{seconds:02}"}
                for name, seconds in (("Start", 3), ("Middle", 14), ("Finish", 25))
            ],
        }
        sidecar.write_text(json.dumps(script))
        serial = SerialProbe(config, args.output)
        stack.callback(serial.close)
        endpoint, gui_endpoint = root / "mpv.sock", root / "gui.sock"
        profile = config / "rustyfunplayer/settings.json"
        settings = json.loads(profile.read_text())
        ordered_bindings = (GESTURES[0], GESTURES[3], *GESTURES[1:3], *GESTURES[4:])
        configured = [binding(button, action, value) for button, action, value, _, _ in ordered_bindings]
        settings.update(
            source_visible=True,
            mpv_endpoint=str(gui_endpoint),
            mpv_auto_start=False,
            auto_skip={"enabled": False},
            motion={"L0": {"auto_home_enabled": False}},
            shortcuts={"buttons": [dict(configured[0], actions=[]), *configured[1:]]},
        )
        settings["serial"].update(visible=True, dirty_only=False)
        profile.write_text(json.dumps(settings))
        environment = dict(
            os.environ,
            XDG_CONFIG_HOME=str(config),
            XDG_STATE_HOME=str(root / "state"),
            XDG_RUNTIME_DIR=str(runtime),
        )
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
        capture = WireCapture(gui_endpoint, endpoint)
        stack.callback(capture.close)
        app = stack.enter_context(process([str(args.binary)], environment, args.output / "app.log"))
        ui = Controls(set(), args.timeout)
        stack.callback(ui.display.close)
        try:
            ui.wait(lambda: media_ready(endpoint), "real paused mpv media")
            connect(ui, endpoint, serial, args.output / "serial-connect-failure.png")
            ui.wait(lambda: serial.has_codes(0, {"L0": 3200}), "initial script lower plateau")
            configure_name(ui, args.output)
            ui.wait(ui.locate_strips, "painted timeline")
            start = serial.count()
            seek(ui, serial, capture, endpoint, "CHAPTER_NAME", 1.0, 16.0)
            ui.wait(
                lambda: serial.has_codes(start, {"L0": 6799}), "chapter seek settles at bounded upper plateau"
            )
            for button, _, _, before, target in GESTURES[1:]:
                seek(ui, serial, capture, endpoint, button, before, target)
            ui.wait(lambda: ui.seeked(GESTURES[-1][-1], 30), "final marker seek visibly painted")
            ui.screenshot().save(args.output / "marker-seek.png")
            ui.close()
            ui.wait(lambda: app.poll() is not None, "native shutdown")
            assert app.returncode == 0
            ui.wait(lambda: serial.closed_sessions == 1, "Serial closes")
            saved = json.loads(profile.read_text())["shortcuts"]["buttons"]
            assert [row["actions"] for row in saved] == [row["actions"] for row in configured]
        finally:
            if not ui.closed:
                ui.screenshot().save(args.output / "last.png")
            (args.output / "mpv-wire.jsonl").write_bytes(capture.raw_bytes())
            serial.save()
    print("PASS native chapter and bookmark shortcuts → exact mpv seeks → bounded Serial TCode")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=45)
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)
    exercise(options)
