#!/usr/bin/env python3
"""Verify the native X11 Serial settings popup, its anchor, focus and saved edits."""

import argparse
import json
import os
import tempfile
import time
from contextlib import ExitStack
from pathlib import Path

from serial_advanced import capture_window, find_popup
from serial_probe import select_output
from smoke_shortcut_x11 import process
from smoke_x11 import Controls, wait_for, wait_for_window_manager

GEAR = (223, 240)
TAB_Y = 153


class HorizontalControls(Controls):
    def screenshot(self):
        return wait_for(lambda: capture_window(self.window), "painted application capture", timeout=4)

    def open_advanced(self, target, output, capture_name):
        select_output(self, TAB_Y, target)
        origin = self.root.translate_coords(self.window, 0, 0)
        self.click(*GEAR)
        popup = self.wait(lambda: find_popup(self), "native Serial popup is mapped")
        self.wait(
            lambda: getattr(self.display.get_input_focus().focus, "id", None) == popup.id,
            "native popup receives keyboard focus",
        )
        self.wait(
            lambda: (
                (paint := capture_window(popup)) is not None and paint.getpixel((1, 2)) == (255, 255, 255)
            ),
            "the native popup paints its solid surface",
        )
        frame = popup.get_geometry()
        position = self.root.translate_coords(popup, 0, 0)
        relative = [position.x - origin.x, position.y - origin.y, frame.width, frame.height]
        assert abs(relative[0] + frame.width - 234) <= 3, relative
        assert abs(relative[1] + frame.height - 225) <= 3, relative
        assert relative[1] < 0, "menu was constrained to the main window"
        capture_window(popup).save(output / f"{capture_name}.png")
        (output / f"{capture_name}.json").write_text(json.dumps(relative))
        return popup

    def edit(self, popup, coordinates, value):
        main = self.window
        self.window = popup
        try:
            before = self.screenshot()
            self.click(*coordinates)
            self.replace_text(value)
            self.wait(
                lambda: self.changed_region(before, (68, coordinates[1] - 10, 172, coordinates[1] + 10)),
                "numeric editor accepts native keystrokes",
            )
            self.press("Return")
        finally:
            self.window = main


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-native-serial-popup-") as temporary, ExitStack() as stack:
        root = Path(temporary)
        configuration = root / "config"
        profile = configuration / "rustyfunplayer/settings.json"
        profile.parent.mkdir(parents=True)
        runtime = root / "runtime"
        runtime.mkdir(mode=0o700)
        profile.write_text(
            json.dumps(
                {
                    "orientation": "horizontal",
                    "allow_window_resize": False,
                    "source_visible": True,
                    "selected_output": "serial",
                    "output_expanded": True,
                    "serial": {"visible": True, "baud_rate": 9600, "line": {"parity": "even"}},
                    "serial_instances": {
                        "1": {"visible": True, "baud_rate": 19200, "line": {"parity": "odd"}}
                    },
                }
            )
        )
        env = dict(
            os.environ,
            XDG_CONFIG_HOME=str(configuration),
            XDG_RUNTIME_DIR=str(runtime),
            XDG_STATE_HOME=str(root / "state"),
        )
        stack.enter_context(process(["openbox", "--sm-disable"], env, args.output / "openbox.log"))
        wait_for_window_manager(args.timeout)
        app = stack.enter_context(process([str(args.binary)], env, args.output / "app.log"))
        controls = HorizontalControls(set(), args.timeout)
        stack.callback(controls.display.close)
        try:
            controls.wait(controls.painted, "native horizontal main window painted")
            controls.screenshot().save(args.output / "serial-before-popup.png")
            controls.open_advanced(0, args.output, "primary-advanced")
            controls.click(*GEAR)
            controls.wait(lambda: find_popup(controls) is None, "second gear click closes the native popup")
            time.sleep(0.25)
            assert find_popup(controls) is None, "second gear click reopened the popup"
            controls.open_advanced(0, args.output, "primary-reopened")
            controls.press("Escape")
            controls.wait(lambda: find_popup(controls) is None, "Escape dismissed the native popup")

            popup = controls.open_advanced(1, args.output, "second-advanced")
            controls.edit(popup, (96, 21), "38400")
            controls.edit(popup, (114, 204), "721")
            capture_window(popup).save(args.output / "second-edited.png")
            controls.click(620, 92)
            controls.wait(lambda: find_popup(controls) is None, "outside pointer dismisses the native popup")
            controls.open_advanced(1, args.output, "second-reopened")
            controls.press("Escape")
            controls.wait(lambda: find_popup(controls) is None, "popup reopens and closes again")

            controls.open_advanced(1, args.output, "secondary-at-parent-close")
            controls.close()
            controls.wait(lambda: app.poll() is not None, "application exits normally")
            assert app.returncode == 0
            saved = json.loads(profile.read_text())
            assert saved["serial"]["baud_rate"] == 9600 and saved["serial"]["line"]["read_timeout_ms"] == 250
            sibling = saved["serial_instances"]["1"]
            assert sibling["baud_rate"] == 38400 and sibling["line"]["read_timeout_ms"] == 721
            assert sibling["line"]["parity"] == "odd"
            (args.output / "saved.json").write_text(json.dumps(saved, indent=2) + "\n")
        finally:
            if not controls.closed:
                if popup := find_popup(controls):
                    capture_window(popup).save(args.output / "last-popup.png")
                controls.screenshot().save(args.output / "last-main.png")
    print("PASS native Serial popup anchor, focus, independent edits and dismissal")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=lambda path: Path(path).resolve(), required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=40)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    exercise(args)
