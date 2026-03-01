#!/usr/bin/env python3
"""Exercise global X11 mouse buttons, motion and scroll through C# shortcuts."""

import argparse
import json
import os
import tempfile
import time
from contextlib import ExitStack, contextmanager
from pathlib import Path

from smoke_keyboard_x11 import focus_peer, key
from smoke_shortcut_x11 import HEADER, SettingsControls, process
from smoke_tcode_gestures_x11 import bits
from smoke_x11 import Controls, wait_for_window_manager
from Xlib import X

PLUGIN = """#:plugin
public class MouseProbe : PluginBase
{
    protected override void OnLaunch()
    {
        foreach (var name in new[] { "press", "release", "side", "barrier" })
            RegisterAction($"MouseProbe::{name}",
                () => LogManager.GetCurrentClassLogger().Info($"[MouseProbe:{name}]"));
        foreach (var name in new[] { "X", "Y", "MouseWheel", "MouseHorizontalWheel" })
            RegisterAction<IAxisInputGestureData>($"MouseProbe::{name}", data =>
                LogManager.GetCurrentClassLogger().Info($"[MouseAxis:{name}:"
                    + $"{BitConverter.DoubleToUInt64Bits(data.ValueOrDelta):X16}:"
                    + $"{BitConverter.DoubleToUInt64Bits(data.DeltaTime):X16}:"
                    + $"{data.IsAbsolute}]"));
        LogManager.GetCurrentClassLogger().Info("[MouseProbe:ready]");
    }
}
"""
MEASURED_AXES = ("X", "Y", "MouseWheel", "MouseHorizontalWheel")


def binding(name, action, trigger="button_press", input_kind="mouse"):
    trigger = {"kind": trigger}
    if trigger["kind"] == "axis_drive":
        trigger.update(mode="relative" if name in ("X", "Y") else "absolute", invert=False)
    return {
        "button": name,
        "input_kind": input_kind,
        "name": None,
        "handle_repeating": False,
        "trigger": trigger,
        "actions": [{"name": f"MouseProbe::{action}", "value": None, "enabled": True}],
    }


def mouse_button(ui, button, pressed):
    ui.display.xtest_fake_input(X.ButtonPress if pressed else X.ButtonRelease, button)
    ui.display.sync()


def simple_click(ui, button):
    mouse_button(ui, button, True)
    mouse_button(ui, button, False)


def modify_preferences(ui, output, current_height):
    ui.open_settings()
    panel = SettingsControls(set(), ui.wait.keywords["timeout"])
    try:
        panel.wait(lambda: panel.screenshot().getpixel((200, 16)) == HEADER, "Settings paints")
        panel.wait(panel.active, "Settings owns keyboard focus")
        panel.click(350, 52)
        panel.move(310, 260)
        panel.wait(
            lambda: panel.screenshot().getpixel((310, 61)) == (231, 235, 237),
            "Input page paints",
        )
        panel.screenshot().save(output / f"mouse-preferences-{current_height}.png")
        if current_height == 20:
            before = panel.screenshot()
            panel.click(375, 201)
            panel.replace_text("8", focus_point=(365, 214), focus_color=HEADER)
            panel.wait(lambda: panel.changed_region(before, (365, 194, 415, 210)), "edited wheel zone paints")
            panel.press("Return")
            panel.move(315, 260)
            panel.screenshot().save(output / "mouse-edited.png")
        panel.dismiss()
        panel.wait(lambda: panel.find_window() is None, "Settings closes")
    finally:
        panel.display.close()


def verify_dispatch(ui, log, wheel_height):
    def read():
        return log.read_text()

    def expect_axis(name, value, absolute):
        record = f"[MouseAxis:{name}:{bits(value)}:{bits(0.0)}:{absolute}]"
        ui.wait(lambda: record in read(), f"exact {name} action")
        return record

    own = focus_peer(ui)
    try:
        ui.wait(lambda: "[MouseProbe:ready]" in read(), "C# registers mouse actions")

        def service_ready():
            if "[MouseProbe:barrier]" in read():
                return True
            key(ui, "F9", True)
            key(ui, "F9", False)
            return False

        ui.wait(service_ready, "C# shortcut runner accepts dispatch")
        ui.display.xtest_fake_input(X.MotionNotify, x=80, y=150)
        ui.display.sync()
        time.sleep(0.15)
        mouse_button(ui, 3, True)
        ui.wait(lambda: "[MouseProbe:press]" in read(), "foreground peer does not block a right press")
        assert "[MouseProbe:release]" not in read()
        mouse_button(ui, 3, False)
        ui.wait(lambda: "[MouseProbe:release]" in read(), "right release dispatches")
        simple_click(ui, 8)
        ui.wait(lambda: "[MouseProbe:side]" in read(), "side button dispatches")
        simple_click(ui, 4)
        vertical = expect_axis("MouseWheel", 0.5 + 1 / wheel_height, True)
        simple_click(ui, 6)
        horizontal = expect_axis("MouseHorizontalWheel", 0.5 - 1 / 10, True)
        time.sleep(0.1)
        ui.display.xtest_fake_input(X.MotionNotify, detail=1, x=125, y=-125)
        ui.display.sync()
        motion_x = expect_axis("X", 0.25, False)
        motion_y = expect_axis("Y", -0.25, False)
        assert ui.display.get_input_focus().focus.id == own.id
        return [vertical, horizontal, motion_x, motion_y]
    finally:
        own.destroy()
        ui.display.sync()


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-mouse-") as temporary, ExitStack() as stack:
        profile = Path(temporary) / "rustyfunplayer"
        plugins = profile / "Plugins"
        plugins.mkdir(parents=True)
        path = profile / "settings.json"
        shortcuts = [
            binding("Right", "press"),
            binding("Right", "release", "button_release"),
            binding("XButton1", "side"),
            *(binding(axis, axis, "axis_drive") for axis in MEASURED_AXES),
            binding("65478", "barrier", input_kind="keyboard"),
        ]
        path.write_text(json.dumps({"shortcuts": {"buttons": shortcuts}}))
        (plugins / "MouseProbe.cs").write_text(PLUGIN)
        environment = dict(os.environ, XDG_CONFIG_HOME=temporary)
        stack.enter_context(process(["openbox", "--sm-disable"], environment, args.output / "openbox.log"))
        wait_for_window_manager(args.timeout)

        @contextmanager
        def session(label):
            log = args.output / f"app-{label}.log"
            with process([str(args.binary)], environment, log) as app:
                ui = Controls(set(), args.timeout)
                try:
                    ui.wait(ui.painted, "app paints")
                    yield ui, log
                    ui.close()
                    ui.wait(lambda: app.poll() is not None, "normal close")
                    assert app.returncode == 0
                finally:
                    ui.display.close()

        receipts = {}
        for wheel_height, label in ((20, "first"), (8, "restarted")):
            with session(label) as (ui, log):
                receipts[label] = verify_dispatch(ui, log, wheel_height)
                modify_preferences(ui, args.output, wheel_height)
            saved = json.loads(path.read_text())["shortcuts"]
            assert saved["mouse"]["wheel_height"] == 8, saved["mouse"]
            for expected, actual in zip(shortcuts, saved["buttons"], strict=True):
                assert all(actual[name] == value for name, value in expected.items())
        (args.output / "receipt.json").write_text(json.dumps(receipts, indent=2) + "\n")
        print("PASS native X11 mouse buttons, signed motion, scroll, editable zones and restart")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=60)
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)
    exercise(options)
