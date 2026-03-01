#!/usr/bin/env python3
"""Verify native X11 keyboard chords through the C# shortcut runner."""

import argparse
import json
import os
import re
import tempfile
import time
from contextlib import ExitStack
from pathlib import Path

from smoke_shortcut_x11 import (
    ADD_SHORTCUT,
    CAPTURE_BUTTON,
    GESTURE_FIELD,
    HEADER,
    TRIGGER_FIELD,
    SettingsControls,
    capture_in_progress,
    click_and_paint,
    gesture_selector_enabled,
    process,
)
from smoke_x11 import Controls, wait_for_window_manager
from Xlib import XK, X

PLUGIN = """#:plugin
public class KeyboardProbe : PluginBase
{
    protected override void OnLaunch()
    {
        foreach (var name in new[] { "probe", "left", "release", "right", "bare", "repeat", "barrier" })
            RegisterAction($"KeyboardProbe::{name}",
                () => LogManager.GetCurrentClassLogger().Info($"[KeyboardProbe:{name}]"));
        LogManager.GetCurrentClassLogger().Info("[KeyboardProbe:ready]");
    }
}
"""


def binding(message, *keys, release=False):
    return {
        "button": ",".join(map(str, sorted(XK.string_to_keysym(key) for key in keys))),
        "input_kind": "keyboard",
        "name": None,
        "handle_repeating": False,
        "trigger": {"kind": "button_release" if release else "button_press"},
        "actions": [{"name": f"KeyboardProbe::{message}", "value": None, "enabled": True}],
    }


def key(ui, name, pressed):
    ui.key(XK.string_to_keysym(name), pressed)
    ui.display.sync()


def focus_peer(ui):
    peer = ui.root.create_window(45, 75, 240, 120, 0, X.CopyFromParent)
    peer.set_wm_name("Keyboard focus probe")
    peer.map()
    ui.display.sync()
    ui.wait(lambda: peer.get_attributes().map_state == X.IsViewable, "unrelated client is mapped")
    peer.set_input_focus(X.RevertToParent, X.CurrentTime)
    ui.display.sync()
    ui.wait(lambda: ui.display.get_input_focus().focus.id == peer.id, "unrelated client owns keyboard focus")
    return peer


def capture_chord(panel, output):
    panel.click(*CAPTURE_BUTTON)
    panel.wait(lambda: capture_in_progress(panel), "keyboard capture starts")
    key(panel, "Control_R", True)
    key(panel, "F8", True)
    key(panel, "F8", False)
    key(panel, "Control_R", False)
    panel.wait(lambda: not capture_in_progress(panel), "keyboard capture finishes")
    panel.move(280, 400)
    panel.wait(
        lambda: gesture_selector_enabled(panel), "registered keyboard chord enables the gesture selector"
    )
    panel.screenshot().save(output / "keyboard-captured-gesture.png")
    click_and_paint(panel, output, GESTURE_FIELD, (96, 130, 440, 154), "keyboard-captured-menu")
    click_and_paint(panel, output, (145, 171), (93, 99, 320, 126), "keyboard-chord-selected")
    click_and_paint(panel, output, TRIGGER_FIELD, (96, 168, 440, 192), "keyboard-types")
    click_and_paint(panel, output, (145, 177), (93, 134, 320, 159), "keyboard-press-selected")
    panel.click(*ADD_SHORTCUT)


def verify_session(args, environment, attempt):
    app_log = args.output / f"app-{attempt}.log"
    with process([str(args.binary)], environment, app_log) as app:
        ui = Controls(set(), args.timeout)

        def observations():
            return re.findall(r"\[KeyboardProbe:([a-z]+)\]", app_log.read_text())

        def gestures():
            return [name for name in observations() if name in {"left", "release", "right", "bare"}]

        def ready():
            count = observations().count("probe")

            def probe():
                if observations().count("probe") > count:
                    return True
                key(ui, "F9", True)
                key(ui, "F9", False)
                return False

            ui.wait(probe, "native keyboard shortcut can reach the helper")

        try:
            ui.wait(ui.painted, "native player paints")
            owned = focus_peer(ui)
            try:
                ui.wait(lambda: "ready" in observations(), "plugin registers actions")
                ready()
                key(ui, "Control_L", True)
                key(ui, "a", True)
                ui.wait(lambda: gestures() == ["left"], "global left Control+A dispatch")
                key(ui, "a", False)
                key(ui, "b", True)
                time.sleep(0.2)
                assert gestures() == ["left"], "release shortcut fired on press"
                key(ui, "b", False)
                ui.wait(lambda: gestures() == ["left", "release"], "held modifier can form another chord")
                key(ui, "Control_L", False)

                key(ui, "Control_R", True)
                key(ui, "a", True)
                ui.wait(lambda: gestures() == ["left", "release", "right"], "right Control is distinct")
                key(ui, "a", False)
                key(ui, "Control_R", False)
                assert ui.display.get_input_focus().focus.id == owned.id
                repeat_key = ui.display.keysym_to_keycode(XK.string_to_keysym("F10"))
                barrier_key = ui.display.keysym_to_keycode(XK.string_to_keysym("F11"))
                ui.display.change_keyboard_control(auto_repeat_mode=X.AutoRepeatModeOn)
                ui.display.change_keyboard_control(key=repeat_key, auto_repeat_mode=X.AutoRepeatModeOn)
                ui.display.change_keyboard_control(key=barrier_key, auto_repeat_mode=X.AutoRepeatModeOff)
                ui.display.sync()
                key(ui, "F10", True)
                ui.wait(
                    lambda: observations().count("repeat") >= 3,
                    "a repeat-enabled action follows the XKB repeat rate",
                )
                key(ui, "F10", False)
                # XSync drains the server, not the asynchronous shortcut runner.
                # A later distinct action establishes that earlier repeats were delivered.
                key(ui, "F11", True)
                key(ui, "F11", False)
                ui.wait(lambda: observations().count("barrier") == 1, "post-release action is received")
                count = observations().count("repeat")
                time.sleep(0.25)
                assert observations().count("repeat") == count, "keyboard repeated after release"
            finally:
                owned.destroy()
                ui.display.sync()

            ui.open_settings()
            panel = SettingsControls(set(), args.timeout)
            try:
                panel.wait(lambda: panel.screenshot().getpixel((200, 16)) == HEADER, "Settings paints")
                panel.select_shortcut_tab()
                key(panel, "Control_L", True)
                key(panel, "a", True)
                key(panel, "a", False)
                key(panel, "Control_L", False)
                time.sleep(0.2)
                assert gestures() == ["left", "release", "right"], "keyboard invoked during editing"
                if attempt == "first":
                    capture_chord(panel, args.output)
                    assert gestures() == ["left", "release", "right"], "keyboard invoked during capture"
                panel.screenshot().save(args.output / f"settings-{attempt}.png")
                # Keep Control held across listener reactivation.
                key(panel, "Control_L", True)
                panel.dismiss()
                panel.wait(lambda: panel.find_window() is None, "Settings closes")
            finally:
                if panel.find_window() is not None:
                    panel.screenshot().save(args.output / f"settings-last-{attempt}.png")
                panel.display.close()
            ready()
            key(ui, "a", True)
            ui.wait(
                lambda: gestures() == ["left", "release", "right", "left"],
                "held Control across Settings close never invokes the bare binding",
            )
            key(ui, "a", False)
            key(ui, "Control_L", False)
            key(ui, "a", True)
            key(ui, "a", False)
            ui.wait(lambda: gestures()[-1:] == ["bare"], "the bare binding works after Control release")
            ui.close()
            ui.wait(lambda: app.poll() is not None, "normal shutdown")
            assert app.returncode == 0
        finally:
            if not ui.closed:
                ui.screenshot().save(args.output / f"last-{attempt}.png")
            ui.display.close()


def exercise(args):
    repeating = binding("repeat", "F10")
    repeating["handle_repeating"] = True
    bindings = [
        binding("probe", "F9"),
        binding("probe", "Control_L", "F9"),
        binding("left", "Control_L", "a"),
        binding("release", "Control_L", "b", release=True),
        binding("right", "Control_R", "a"),
        binding("bare", "a"),
        repeating,
        binding("barrier", "F11"),
    ]
    with tempfile.TemporaryDirectory(prefix="rfp-native-keyboard-") as temporary, ExitStack() as stack:
        config = Path(temporary) / "configuration"
        profile = config / "rustyfunplayer"
        plugins = profile / "Plugins"
        plugins.mkdir(parents=True)
        settings_path = profile / "settings.json"
        settings_path.write_text(json.dumps({"shortcuts": {"buttons": bindings}}))
        (plugins / "KeyboardProbe.cs").write_text(PLUGIN)
        environment = dict(os.environ, XDG_CONFIG_HOME=str(config))
        stack.enter_context(process(["openbox", "--sm-disable"], environment, args.output / "openbox.log"))
        wait_for_window_manager(args.timeout)

        for attempt in ("first", "restarted"):
            verify_session(args, environment, attempt)
            restored = json.loads(settings_path.read_text())["shortcuts"]["buttons"]
            captured = binding("probe", "Control_R", "F8")
            captured["actions"] = []
            for expected, actual in zip([*bindings, captured], restored, strict=True):
                assert all(actual[name] == value for name, value in expected.items())
        (args.output / "saved-shortcuts.json").write_text(json.dumps(restored, indent=2) + "\n")
        print("PASS native X11 keyboard chords, held modifiers, XKB repeat, capture and restart")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=50)
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)
    exercise(options)
