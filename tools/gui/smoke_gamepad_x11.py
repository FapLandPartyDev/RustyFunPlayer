#!/usr/bin/env python3
"""Exercise the Linux gamepad settings and native evdev shortcut path."""

import argparse
import json
import os
import shlex
import tempfile
import time
from contextlib import ExitStack
from pathlib import Path

from smoke_shortcut_x11 import HEADER, SettingsControls, process
from smoke_tcode_gestures_x11 import bits
from smoke_x11 import Controls, wait_for, wait_for_window_manager

HOLD_SECONDS = 8.0

PLUGIN = """#:plugin
public class GamepadProbe : PluginBase
{
    protected override void OnLaunch()
    {
        foreach (var name in new[] {
            "readyInput", "press", "release", "arming", "holdRelease", "retired", "repeat0", "repeat1",
            "leftDiagonal", "leftNeutral", "rightDiagonal", "rightNeutral"
        })
            RegisterAction($"GamepadProbe::{name}",
                () => LogManager.GetCurrentClassLogger().Info($"[GamepadProbe:{name}]"));
        RegisterAction<IAxisInputGestureData>("GamepadProbe::Axis", data =>
            LogManager.GetCurrentClassLogger().Info($"[GamepadAxis:"
                + $"{BitConverter.DoubleToUInt64Bits(data.ValueOrDelta):X16}:{data.IsAbsolute}]"));
        LogManager.GetCurrentClassLogger().Info("[GamepadProbe:ready]");
    }
}
"""


def make_controller():
    from evdev import AbsInfo, UInput, ecodes

    keys = [
        ecodes.BTN_SOUTH,
        ecodes.BTN_EAST,
        ecodes.BTN_NORTH,
        ecodes.BTN_WEST,
        ecodes.BTN_SELECT,
        ecodes.BTN_START,
        ecodes.BTN_MODE,
        ecodes.BTN_THUMBL,
        ecodes.BTN_THUMBR,
        ecodes.BTN_TL,
        ecodes.BTN_TR,
        ecodes.BTN_TL2,
        ecodes.BTN_TR2,
    ]
    sticks = [ecodes.ABS_X, ecodes.ABS_Y, ecodes.ABS_RX, ecodes.ABS_RY]
    triggers = [ecodes.ABS_Z, ecodes.ABS_RZ]
    hat = [ecodes.ABS_HAT0X, ecodes.ABS_HAT0Y]
    axes = [
        *((axis, AbsInfo(0, -32768, 32768, 0, 0, 0)) for axis in sticks),
        *((axis, AbsInfo(0, 0, 255, 0, 0, 0)) for axis in triggers),
        *((axis, AbsInfo(0, -1, 1, 0, 0, 0)) for axis in hat),
    ]
    return UInput(
        {ecodes.EV_KEY: keys, ecodes.EV_ABS: axes},
        name="RustyFunPlayer virtual gamepad",
        vendor=0x045E,
        product=0x028E,
        version=0x0114,
        bustype=ecodes.BUS_USB,
    )


def configure(ui, output, label, edit):
    ui.open_settings()
    panel = SettingsControls(set(), ui.wait.keywords["timeout"])
    try:
        panel.wait(lambda: panel.screenshot().getpixel((200, 16)) == HEADER, "Settings paints")
        panel.wait(panel.active, "Settings owns focus")

        dimensions = panel.screenshot().size

        def open_tab(point, underline_y):
            panel.click(*point)
            panel.move(312, 104)
            panel.wait(lambda: panel.screenshot().getpixel((70, underline_y)) == HEADER, "Input tab paints")
            assert panel.screenshot().size == dimensions

        def toggle_logging(row_y, *, keyboard):
            bounds = (32, row_y - 6, 57, row_y + 7)

            def checked():
                picture = panel.screenshot().crop(bounds)
                return sum(count for count, color in picture.getcolors(325) if color == (96, 125, 139)) > 55

            assert checked() is not edit, "the previous logging preference is painted"
            if keyboard:
                before = panel.screenshot()
                focus = (30, row_y - 9, 112, row_y + 9)
                for _ in range(32):
                    panel.press("Tab")
                    time.sleep(0.07)
                    if panel.changed_region(before, focus):
                        break
                else:
                    raise AssertionError("logging checkbox is absent from the tab order")
                panel.press("space")
            else:
                panel.click(70, row_y)
            panel.move(312, 104)
            panel.wait(lambda: checked() is edit, "logging checkbox updates")

        open_tab((350, 52), 126)
        toggle_logging(240, keyboard=True)
        panel.screenshot().save(output / f"gamepad-input-{label}.png")
        open_tab((70, 143), 162)
        toggle_logging(188, keyboard=False)
        panel.screenshot().save(output / f"gamepad-{label}.png")
        if edit:
            before = panel.screenshot()
            panel.click(375, 123)
            panel.replace_text("25", focus_point=(365, 136), focus_color=HEADER)
            panel.wait(lambda: panel.changed_region(before, (365, 116, 415, 132)), "right dead zone paints")
            panel.press("Return")
            panel.move(310, 210)
            panel.screenshot().save(output / "gamepad-dead-zone-edit.png")
        panel.dismiss()
        panel.wait(lambda: panel.find_window() is None, "Settings closes")
        ui.open_settings()
        panel.window = panel.wait(panel.find_window, "Settings owns a new X11 window")
        panel.wait(panel.active, "Settings reopens")
        panel.wait(
            lambda: (
                panel.screenshot().size == dimensions and panel.screenshot().getpixel((70, 162)) == HEADER
            ),
            "XInput remains selected in this session",
        )
        panel.dismiss()
        panel.wait(lambda: panel.find_window() is None, "Settings closes")
    finally:
        if panel.find_window() is not None:
            panel.screenshot().save(output / f"gamepad-last-{label}.png")
        panel.display.close()


def assert_input(ui, controller, log):
    from evdev import ecodes

    def count(marker):
        return log.read_text().count(f"[GamepadProbe:{marker}]")

    def send(kind, code, value, *, device=controller):
        device.write(kind, code, value)
        device.syn()

    def ready():
        if count("readyInput"):
            return True
        send(ecodes.EV_KEY, ecodes.BTN_EAST, 1)
        send(ecodes.EV_KEY, ecodes.BTN_EAST, 0)
        return False

    ui.wait(lambda: count("ready"), "C# action registration")
    ui.wait(ready, "native gamepad button reaches the C# runner")
    send(ecodes.EV_KEY, ecodes.BTN_SOUTH, 1)
    ui.wait(lambda: count("press"), "A button press")
    assert not count("release")
    send(ecodes.EV_KEY, ecodes.BTN_SOUTH, 0)
    ui.wait(lambda: count("release"), "A button release")
    send(ecodes.EV_ABS, ecodes.ABS_RX, 16384)
    expected = 0.5 + 0.5 * ((0.5 - 0.25) / (1.0 - 0.25))
    sample = f"[GamepadAxis:{bits(expected)}:True]"
    ui.wait(lambda: sample in log.read_text(), "exact right-stick reading after the 25% dead zone")
    send(ecodes.EV_ABS, ecodes.ABS_RX, 0)
    ui.wait(lambda: f"[GamepadAxis:{bits(0.5)}:True]" in log.read_text(), "stick returns to neutral")
    for x, y, pitch, yaw, pressed, released in (
        (ecodes.ABS_X, ecodes.ABS_Y, -24576, -24576, "leftDiagonal", "leftNeutral"),
        (ecodes.ABS_RX, ecodes.ABS_RY, 24576, 24576, "rightDiagonal", "rightNeutral"),
    ):
        controller.write(ecodes.EV_ABS, x, pitch)
        controller.write(ecodes.EV_ABS, y, yaw)
        controller.syn()
        ui.wait(lambda pressed=pressed: count(pressed) == 1, f"{pressed} generates the XInput thumb button")
        assert not count(released)
        controller.write(ecodes.EV_ABS, x, 0)
        controller.write(ecodes.EV_ABS, y, 0)
        controller.syn()
        ui.wait(lambda released=released: count(released) == 1, f"{released} releases the thumb button")

    with make_controller() as second:

        def second_ready():
            if count("repeat1"):
                return True
            send(ecodes.EV_KEY, ecodes.BTN_EAST, 1, device=second)
            send(ecodes.EV_KEY, ecodes.BTN_EAST, 0, device=second)
            return False

        ui.wait(second_ready, "second controller reaches its own slot")
        counts = count("repeat0"), count("repeat1")
        send(ecodes.EV_KEY, ecodes.BTN_EAST, 1)
        send(ecodes.EV_KEY, ecodes.BTN_EAST, 1, device=second)
        ui.wait(
            lambda: count("repeat0") >= counts[0] + 4 and count("repeat1") >= counts[1] + 4,
            "both held controllers repeat independently",
        )
        send(ecodes.EV_KEY, ecodes.BTN_EAST, 0)
        send(ecodes.EV_KEY, ecodes.BTN_EAST, 0, device=second)

    arming = count("arming")
    released = count("holdRelease")
    completed = count("retired")
    send(ecodes.EV_KEY, ecodes.BTN_SOUTH, 1)
    ui.wait(lambda: count("arming") == arming + 1, "first real Hold arms")
    ui.wait(lambda: count("retired") == completed + 1, "connected controller Hold reaches its deadline")
    send(ecodes.EV_KEY, ecodes.BTN_SOUTH, 0)
    ui.wait(lambda: count("holdRelease") == released + 1, "fixture releases the first hold")
    pressed_at = time.monotonic()
    send(ecodes.EV_KEY, ecodes.BTN_SOUTH, 1)
    ui.wait(lambda: count("arming") == arming + 2, "second real Hold is armed before unplug")
    controller.close()
    unplugged_after = time.monotonic() - pressed_at
    print(f"Controller unplug at {unplugged_after:.3f}s before {HOLD_SECONDS:.1f}s Hold deadline", flush=True)
    assert unplugged_after < HOLD_SECONDS, "fixture unplugged the controller too late"
    time.sleep(HOLD_SECONDS + 0.2)
    assert count("retired") == completed + 1, "disconnected controller leaked a Hold action"
    receipt = {"hold_seconds": HOLD_SECONDS, "unplugged_after_seconds": unplugged_after}
    return sample, receipt


def exercise(args):
    def binding(name, action, trigger=None, *, slot=0, repeating=False):
        return {
            "button": f"{slot}/{name}",
            "input_kind": "gamepad",
            "name": None,
            "handle_repeating": repeating,
            "trigger": trigger or {"kind": "button_press"},
            "actions": [{"name": f"GamepadProbe::{action}", "value": None, "enabled": True}],
        }

    with tempfile.TemporaryDirectory(prefix="rfp-gamepad-") as temporary, ExitStack() as stack:
        root = Path(temporary)
        profile = root / "config/rustyfunplayer"
        plugins = profile / "Plugins"
        plugins.mkdir(parents=True)
        path = profile / "settings.json"
        bindings = [
            binding("B", "readyInput"),
            binding("B", "repeat0", repeating=True),
            binding("B", "repeat1", slot=1, repeating=True),
            binding("A", "press"),
            binding("A", "release", {"kind": "button_release"}),
            binding("A", "arming"),
            binding("A", "holdRelease", {"kind": "button_release"}),
            binding("RightThumbX", "Axis", {"kind": "axis_drive", "mode": "absolute", "invert": False}),
            binding("LeftThumbUpLeft", "leftDiagonal"),
            binding("LeftThumbUpLeft", "leftNeutral", {"kind": "button_release"}),
            binding("RightThumbDownRight", "rightDiagonal"),
            binding("RightThumbDownRight", "rightNeutral", {"kind": "button_release"}),
            binding(
                "A",
                "retired",
                {
                    "kind": "button_hold",
                    "mode": "while_holding",
                    "minimum_duration_ms": int(HOLD_SECONDS * 1000),
                    "maximum_duration_ms": -1,
                },
            ),
        ]
        path.write_text(json.dumps({"logging": {"level": "trace"}, "shortcuts": {"buttons": bindings}}))
        (plugins / "GamepadProbe.cs").write_text(PLUGIN)
        environment = dict(
            os.environ, XDG_CONFIG_HOME=str(root / "config"), XDG_STATE_HOME=str(root / "state")
        )
        ready = root / "openbox-ready"
        command = ["openbox", "--sm-disable", "--startup", shlex.join(["touch", str(ready)])]
        stack.enter_context(process(command, environment, args.output / "openbox.log"))
        wait_for_window_manager(args.timeout)
        wait_for(ready.is_file, "Openbox startup command", timeout=args.timeout)
        input_log = root / "state/rustyfunplayer/application.log"
        for label in ("first", "restart"):
            log = args.output / f"{label}.log"
            logging = label == "first"
            with (
                ExitStack() as session,
                process([str(args.binary)], environment, log) as app,
            ):
                controller = None if args.settings_only else session.enter_context(make_controller())
                ui = Controls(set(), args.timeout)
                try:
                    ui.wait(ui.painted, "main window paints")
                    configure(ui, args.output, label, edit=logging)
                    previous_log = input_log.read_text()

                    def keyboard_logged(control=ui, prefix=previous_log):
                        if (
                            "rustyfunplayer::input Keyboard 65477 Button"
                            in input_log.read_text().removeprefix(prefix)
                        ):
                            return True
                        control.press("F8")
                        return False

                    def pointer_logged(control=ui, prefix=previous_log):
                        if "rustyfunplayer::input Mouse " in input_log.read_text().removeprefix(prefix):
                            return True
                        control.move(30, 30)
                        control.move(100, 80)
                        return False

                    if logging:
                        ui.wait(keyboard_logged, "logged keyboard event with RawInput enabled")
                        ui.wait(pointer_logged, "logged pointer event with RawInput enabled")
                    else:
                        keyboard_logged()
                        pointer_logged()
                    if controller is not None:
                        sample, receipt = assert_input(ui, controller, log)
                        (args.output / f"{label}-axis.txt").write_text(sample + "\n")
                        (args.output / f"{label}-hold.json").write_text(json.dumps(receipt) + "\n")
                    ui.close()
                    ui.wait(lambda: app.poll() is not None, "application exits cleanly")
                    assert app.returncode == 0
                finally:
                    ui.display.close()
            saved = json.loads(path.read_text())["shortcuts"]
            assert saved["gamepad"]["right_dead_zone"] == 0.25, saved.get("gamepad")
            assert saved.get("mouse", {}).get("logging", False) is logging
            assert saved["gamepad"]["logging"] is logging
            records = input_log.read_text().removeprefix(previous_log)
            assert ("rustyfunplayer::input Keyboard 65477 Button" in records) is logging
            assert ("rustyfunplayer::input Mouse " in records) is logging
            if not args.settings_only:
                assert ("rustyfunplayer::input Gamepad(" in records) is logging
            (args.output / f"{label}-input.txt").write_text(
                "".join(
                    line for line in records.splitlines(keepends=True) if "rustyfunplayer::input " in line
                )
            )
        if args.settings_only:
            print("PASS native gamepad settings editor and restart")
        else:
            print("PASS native uinput gamepad, typed C# axes, hot unplug, dead zone edit and restart")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=60)
    parser.add_argument("--settings-only", action="store_true")
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)
    exercise(options)
