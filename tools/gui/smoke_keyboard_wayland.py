#!/usr/bin/env python3
"""Exercise focused Wayland shortcuts through a real Weston compositor and native C#."""

import argparse
import json
import os
import re
import tempfile
import time
from contextlib import ExitStack, contextmanager
from functools import partial
from pathlib import Path

from PIL import Image, ImageChops
from smoke_keyboard_x11 import PLUGIN, binding, capture_chord
from smoke_mouse_x11 import PLUGIN as MOUSE_PLUGIN
from smoke_mouse_x11 import binding as mouse_binding
from smoke_mouse_x11 import mouse_button, simple_click
from smoke_shortcut_x11 import HEADER, process
from smoke_tcode_gestures_x11 import bits
from smoke_x11 import wait_for
from Xlib import XK, X, display
from Xlib.ext import xtest

HEIGHT = 820
TITLE = (69, 90, 100)
HOLD_MS = 6500


def frame_origin(image, color, width, height):
    # A decoration can inset the solid title strip by a pixel on each side.
    pattern = bytes(color) * (width - 4)
    pixels = image.tobytes()
    stride = image.width * 3
    for y in range(40, image.height - height):
        row = pixels[y * stride : (y + 1) * stride]
        start = row.find(pattern)
        if start >= 0 and start % 3 == 0:
            return start // 3, y
    return None


class Weston:
    def __init__(self, connection, wait, width):
        self.display = connection
        self.wait = wait
        self.width = width
        root = connection.screen().root

        def surface():
            for window in root.query_tree().children:
                geometry = window.get_geometry()
                if (geometry.width, geometry.height) == (width, HEIGHT):
                    return window
            return None

        self.window = wait(surface, "nested Weston X11 output")
        self.origin = root.translate_coords(self.window, 0, 0)
        self.window.set_input_focus(X.RevertToParent, X.CurrentTime)
        connection.sync()

    def screenshot(self):
        data = self.window.get_image(0, 0, self.width, HEIGHT, X.ZPixmap, 0xFFFFFFFF)
        return Image.frombytes("RGB", (self.width, HEIGHT), data.data, "raw", "BGRX")

    def window_origin(self):
        return self.wait(lambda: frame_origin(self.screenshot(), TITLE, 600, 408), "native main title")

    def move(self, x, y):
        xtest.fake_input(self.display, X.MotionNotify, x=self.origin.x + x, y=self.origin.y + y)
        self.display.sync()

    def click(self, x, y):
        self.move(x, y)
        xtest.fake_input(self.display, X.ButtonPress, 1)
        xtest.fake_input(self.display, X.ButtonRelease, 1)
        self.display.sync()

    def key(self, symbol, pressed):
        code = self.display.keysym_to_keycode(symbol)
        xtest.fake_input(self.display, X.KeyPress if pressed else X.KeyRelease, code)
        self.display.sync()

    def press(self, name, pressed):
        self.key(XK.string_to_keysym(name), pressed)

    def tap(self, name):
        self.press(name, True)
        self.press(name, False)


class Settings:
    def __init__(self, ui):
        self.ui = ui
        self.display = ui.display
        self.wait = ui.wait
        self.key = ui.key

    def geometry(self):
        image = self.ui.screenshot()
        width, height = 590, 496
        origin = frame_origin(image, HEADER, width, height)
        return (*origin, width, height) if origin else None

    def screenshot(self):
        x, y, width, height = self.wait(self.geometry, "Settings paints")
        return self.ui.screenshot().crop((x, y, x + width, y + height))

    def changed_region(self, before, region):
        return (
            ImageChops.difference(before.crop(region), self.screenshot().crop(region)).getbbox() is not None
        )

    def click(self, x, y):
        left, top, _, _ = self.wait(self.geometry, "Settings frame")
        self.ui.click(left + x, top + y)

    def move(self, x, y):
        left, top, _, _ = self.wait(self.geometry, "Settings frame")
        self.ui.move(left + x, top + y)

    def select_tab(self, x):
        initial = self.wait(self.geometry, "Settings frame")
        self.click(x, 52)
        self.move(570, 85)
        self.wait(
            lambda: self.screenshot().getpixel((x - 30, 61)) == (231, 235, 237),
            f"Settings tab at x={x} paints",
        )
        assert self.geometry() == initial, "tab switch changed Settings geometry"


@contextmanager
def compositor(args, name, width, bindings, plugin):
    output = args.output / name
    output.mkdir(parents=True, exist_ok=True)
    wait = partial(wait_for, timeout=args.timeout)
    with tempfile.TemporaryDirectory(prefix="rfp-wayland-keyboard-") as directory, ExitStack() as stack:
        root = Path(directory)
        config = root / "config"
        profile = config / "rustyfunplayer"
        plugins = profile / "Plugins"
        plugins.mkdir(parents=True)
        settings = profile / "settings.json"
        settings.write_text(json.dumps({"shortcuts": {"buttons": bindings}}))
        if plugin:
            (plugins / "KeyboardProbe.cs").write_text(plugin)
        environment = dict(
            os.environ,
            XDG_RUNTIME_DIR=str(root),
            XDG_SESSION_TYPE="wayland",
            WAYLAND_DISPLAY="rfp-keyboard",
            XDG_CONFIG_HOME=str(config),
            XDG_STATE_HOME=str(root / "state"),
        )
        stack.enter_context(
            process(
                [
                    args.weston,
                    "--backend=x11",
                    "--renderer=pixman",
                    f"--width={width}",
                    f"--height={HEIGHT}",
                    "--socket=rfp-keyboard",
                    "--no-config",
                ],
                environment,
                output / "weston.log",
            )
        )
        wait(lambda: (root / "rfp-keyboard").is_socket(), "private Weston socket")
        connection = display.Display()
        stack.callback(connection.close)
        ui = Weston(connection, wait, width)
        environment.pop("DISPLAY", None)
        environment["WAYLAND_DEBUG"] = "1"
        yield ui, settings, environment, output


def keyboard_events(log, name):
    return len(re.findall(rf"wl_keyboard[#@]\d+\s*\.\s*{name}\(", log.read_text(errors="replace")))


def exercise_dispatch(args):
    repeat = dict(binding("repeat", "F10"), handle_repeating=True)
    hold = dict(
        binding("hold", "F12"),
        trigger={
            "kind": "button_hold",
            "mode": "while_holding",
            "minimum_duration_ms": HOLD_MS,
            "maximum_duration_ms": -1,
        },
    )
    bindings = [
        binding("left", "Control_L", "a"),
        binding("right", "Control_R", "a"),
        binding("release", "Control_L", "b", release=True),
        binding("bare", "a"),
        repeat,
        binding("barrier", "F11"),
        hold,
    ]
    plugin = PLUGIN.replace('"barrier" }', '"barrier", "hold" }')
    with compositor(args, "dispatch", 1000, bindings, plugin) as (ui, _, environment, output):
        log = output / "app.log"
        with process([args.binary], environment, log) as app:

            def observed():
                return re.findall(r"\[KeyboardProbe:([a-z]+)\]", log.read_text(errors="replace"))

            try:
                ui.wait(lambda: "ready" in observed(), "C# plugin is ready")
                x, y = ui.window_origin()
                ui.wait(lambda: keyboard_events(log, "enter"), "Wayland keyboard focus")
                ui.screenshot().save(output / "main.png")
                ui.press("Control_L", True)
                ui.tap("a")
                ui.press("b", True)
                ui.wait(lambda: observed().count("left") == 1, "left Control+A")
                assert "release" not in observed()
                ui.press("b", False)
                ui.press("Control_L", False)
                ui.wait(lambda: observed().count("release") == 1, "held Control participates in release")
                ui.press("Control_R", True)
                ui.tap("a")
                ui.press("Control_R", False)
                ui.wait(lambda: observed().count("right") == 1, "right Control+A")
                assert "bare" not in observed()
                ui.tap("a")
                ui.wait(lambda: observed().count("bare") == 1, "bare key after release")
                ui.press("F10", True)
                ui.wait(lambda: observed().count("repeat") >= 3, "compositor repeats a held key")
                ui.press("F10", False)
                ui.tap("F11")
                ui.wait(lambda: observed().count("barrier") == 1, "repeat release barrier")
                count = observed().count("repeat")
                time.sleep(0.25)
                assert observed().count("repeat") == count

                ui.press("F12", True)
                ui.wait(lambda: observed().count("hold") == 1, "holding in focus dispatches")
                ui.press("F12", False)
                leaves = keyboard_events(log, "leave")
                began = time.monotonic()
                ui.press("F12", True)
                # Weston's desktop-shell launcher opens a separate native Wayland
                # terminal. Clicking the wallpaper leaves the old client focused.
                ui.click(21, 16)
                ui.wait(lambda: keyboard_events(log, "leave") > leaves, "compositor transfers focus")
                delay = time.monotonic() - began
                assert delay < HOLD_MS / 1000
                ui.press("F12", False)
                ui.tap("a")
                time.sleep(max(0, HOLD_MS / 1000 - delay) + 0.2)
                assert observed().count("hold") == 1 and observed().count("bare") == 1

                enters = keyboard_events(log, "enter")
                ui.click(x + 200, y + 16)
                ui.wait(lambda: keyboard_events(log, "enter") > enters, "compositor returns focus")
                ui.tap("a")
                ui.wait(lambda: observed().count("bare") == 2, "focused shortcut restored")
                ui.screenshot().save(output / "refocused.png")
                ui.click(x + 580, y + 16)
                ui.wait(lambda: app.poll() is not None, "normal shutdown")
                assert app.returncode == 0
                receipt = {"actions": observed(), "leave_seconds_after_press": delay}
                (output / "receipt.json").write_text(json.dumps(receipt, indent=2) + "\n")
            finally:
                ui.screenshot().save(output / "last.png")


def exercise_editor_session(args, ui, environment, output, attempt):
    log = output / f"{attempt}.log"
    with process([args.binary], environment, log) as app:

        def observed(action):
            return log.read_text(errors="replace").count(f"[KeyboardProbe:{action}]")

        try:
            ui.wait(lambda: observed("ready") == 1, "C# plugin is ready")
            x, y = ui.window_origin()
            ui.click(x + 420, y + 16)
            panel = Settings(ui)
            panel.screenshot().save(output / f"general-{attempt}.png")
            surface = ui.wait(
                lambda: re.search(
                    r"(xdg_surface[#@]\d+)\.set_window_geometry\(20, 20, 590, 496\)",
                    log.read_text(errors="replace"),
                ),
                "native Settings geometry",
            )[1]
            tabs_start = log.stat().st_size
            for tab in (150, 250, 350):
                panel.select_tab(tab)
            initial = panel.geometry()
            panel.click(70, 143)
            panel.move(312, 104)
            ui.wait(lambda: panel.screenshot().getpixel((70, 162)) == HEADER, "XInput is selected")
            assert panel.geometry() == initial, "Input subtab changed Settings geometry"
            panel.select_tab(450)
            geometry_calls = re.findall(
                rf"{re.escape(surface)}\.set_window_geometry\(([^)]+)\)",
                log.read_bytes()[tabs_start:].decode(errors="replace"),
            )
            assert set(geometry_calls) <= {"20, 20, 590, 496"}, geometry_calls
            ui.tap("a")
            time.sleep(0.25)
            assert observed("bare") == 0
            if attempt == "write":
                capture_chord(panel, output)
            panel.screenshot().save(output / f"settings-{attempt}.png")
            ui.press("Control_L", True)
            panel.click(567, 16)
            ui.wait(lambda: not panel.geometry(), "Settings closes")
            ui.click(x + 200, y + 130)
            ui.tap("a")
            ui.wait(lambda: observed("left") == 1, "held modifier survives Settings close")
            assert observed("bare") == 0
            ui.press("Control_L", False)
            ui.tap("a")
            ui.wait(lambda: observed("bare") == 1, "bare action restored after modifier release")
            ui.click(x + 580, y + 16)
            ui.wait(lambda: app.poll() is not None, "normal shutdown")
            assert app.returncode == 0
        finally:
            ui.screenshot().save(output / f"last-{attempt}.png")


def exercise_editor(args):
    bindings = [binding("left", "Control_L", "a"), binding("bare", "a"), binding("barrier", "F11")]
    captured = binding("probe", "Control_R", "F8")
    captured["actions"] = []
    # Leave enough room for the Settings toplevel when Shortcut expands it.
    with compositor(args, "editor", 1200, bindings, PLUGIN) as (ui, settings, environment, output):
        for attempt in ("write", "restart"):
            exercise_editor_session(args, ui, environment, output, attempt)
            restored = json.loads(settings.read_text())["shortcuts"]["buttons"]
            for expected, actual in zip([*bindings, captured], restored, strict=True):
                assert all(actual[name] == value for name, value in expected.items()), (expected, actual)
        (output / "saved-shortcuts.json").write_text(json.dumps(restored, indent=2) + "\n")


def exercise_mouse(args):
    bindings = [
        mouse_binding("Right", "press"),
        mouse_binding("Right", "release", "button_release"),
        mouse_binding("MouseWheel", "MouseWheel", "axis_drive"),
        mouse_binding("MouseHorizontalWheel", "MouseHorizontalWheel", "axis_drive"),
        mouse_binding("X", "X", "axis_drive"),
        mouse_binding("Y", "Y", "axis_drive"),
    ]
    with compositor(args, "mouse", 1200, bindings, MOUSE_PLUGIN) as (ui, _, environment, output):
        log = output / "app.log"

        def observed(record):
            return record in log.read_text(errors="replace")

        with process([args.binary], environment, log) as app:
            x, y = ui.window_origin()
            ui.wait(lambda: keyboard_events(log, "enter"), "Wayland keyboard focus")
            ui.wait(lambda: observed("[MouseProbe:ready]"), "mouse actions registered")
            ui.move(x + 150, y + 20)
            ui.wait(
                lambda: re.search(r"wl_pointer[#@]\d+\s*\.\s*enter\(", log.read_text(errors="replace")),
                "Wayland pointer enters the app",
            )
            mouse_button(ui, 3, True)
            ui.wait(lambda: observed("[MouseProbe:press]"), "focused right button press")
            assert not observed("[MouseProbe:release]")
            mouse_button(ui, 3, False)
            ui.wait(lambda: observed("[MouseProbe:release]"), "focused right button release")

            def expect_axis(axis, value, absolute):
                record = f"[MouseAxis:{axis}:{bits(value)}:{bits(0.0)}:{absolute}]"
                ui.wait(lambda: observed(record), f"focused {axis} gesture")

            for button, axis, value in [(4, "MouseWheel", 0.55), (6, "MouseHorizontalWheel", 0.4)]:
                simple_click(ui, button)
                expect_axis(axis, value, True)
            time.sleep(0.1)
            ui.move(x + 200, y + 150)
            expect_axis("X", 0.1, False)
            expect_axis("Y", 0.26, False)
            time.sleep(0.1)
            ui.move(x + 325, y + 25)
            expect_axis("X", 0.25, False)
            expect_axis("Y", -0.25, False)
            ui.click(x + 580, y + 16)
            ui.wait(lambda: app.poll() is not None, "normal shutdown after mouse gestures")
            assert app.returncode == 0


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--weston", default="weston")
    parser.add_argument("--timeout", type=float, default=90)
    options = parser.parse_args()
    exercise_dispatch(options)
    exercise_editor(options)
    print("PASS focused Wayland keyboard dispatch, repeat, focus cancellation, capture and restart")
    exercise_mouse(options)
    print("PASS focused Wayland mouse buttons, motion and both scroll axes")
