#!/usr/bin/env python3
"""Exercise native GPUI controls against mpv; this is not the visual parity gate."""

import argparse
import json
import os
import signal
import subprocess
import sys
import tempfile
import time
from contextlib import suppress
from functools import partial
from itertools import pairwise
from pathlib import Path

from mpv import WireCapture, execute, query
from PIL import Image
from serial_probe import SerialProbe
from Xlib import XK, X, display
from Xlib.error import BadMatch, BadWindow, XError
from Xlib.ext import xtest
from Xlib.protocol import event

ROOT = Path(__file__).resolve().parents[2]


def wait_for(operation, description, *, timeout=30):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        result = operation()
        if result:
            return result
        time.sleep(0.025)
    raise AssertionError(f"Timed out waiting for {description}")


def wait_for_window_manager(timeout):
    connection = display.Display()
    try:
        wm_check = connection.intern_atom("_NET_SUPPORTING_WM_CHECK")
        wait_for(
            lambda: connection.screen().root.get_full_property(wm_check, X.AnyPropertyType),
            "native window manager",
            timeout=timeout,
        )
    finally:
        connection.close()


def media_ready(endpoint, *, duration=30):
    try:
        return (
            query(endpoint, "duration") == duration
            and query(endpoint, "time-pos") is not None
            and query(endpoint, "pause") is True
        )
    except (FileNotFoundError, ConnectionRefusedError, TimeoutError):
        # The endpoint can appear before listening or processing requests. Retry
        # startup readiness within the same bounded observation deadline.
        return False


def exercise_repository(controls, wait, endpoint, media, script, output):
    second = media.with_stem("second")
    second.write_bytes(media.read_bytes())
    third = media.with_stem("no-script")
    third.write_bytes(media.read_bytes())
    adjacent = second.with_suffix(".funscript")
    resource = json.loads(script.read_text())

    def write_chapter(start, end):
        resource["metadata"]["chapters"] = [
            {"name": "Repository chapter", "startTime": f"00:00:{start:02}", "endTime": f"00:00:{end:02}"}
        ]
        adjacent.write_text(json.dumps(resource))

    def chapter_at(x):
        return controls.screenshot().getpixel((x, controls.marker_y)) == (217, 68, 82)

    def select_script_action(down_count):
        y = controls.axis_y + 36
        before = controls.screenshot()
        controls.click(25, y)
        wait(lambda: controls.changed_region(before, (10, y + 21, 155, y + 85)), "script menu")
        for _ in range(down_count):
            controls.press("Down")
        controls.press("Return")

    write_chapter(12, 16)
    execute(endpoint, ["loadfile", str(second)])
    wait(lambda: chapter_at(260) and not chapter_at(150), "media change loads the adjacent script")
    controls.screenshot().save(output / "repository-media-change.png")
    select_script_action(3)
    wait(lambda: not chapter_at(260), "Clear removes the active repository script")
    write_chapter(17, 19)
    select_script_action(2)
    wait(lambda: chapter_at(351) and not chapter_at(260), "Reload searches media directory after Clear")
    controls.screenshot().save(output / "repository-reload.png")

    # Linux refuses special files before reading their contents, so a
    # dropped FIFO cannot stall script workers while mpv changes media.
    pending = media.with_name("pending.funscript")
    os.mkfifo(pending)
    controls.drop_files([pending], 200, controls.axis_y + 36)
    wait(
        lambda: f"{pending}: Expected a regular script file" in (output / "app.log").read_text(),
        "native script drop rejects a FIFO without blocking",
    )
    assert chapter_at(351), "Rejecting a special file cleared the active script"
    execute(endpoint, ["loadfile", str(third)])
    wait(
        lambda: query(endpoint, "path") == str(third) and not chapter_at(351),
        "media change clears script",
    )
    deadline = time.monotonic() + 1.0
    while time.monotonic() < deadline:
        assert not chapter_at(351), "A script from previous media became active again"
        time.sleep(0.025)
    controls.screenshot().save(output / "repository-no-match.png")
    execute(endpoint, ["loadfile", str(second)])
    wait(lambda: chapter_at(351), "returning to media searches its repository again")
    execute(endpoint, ["loadfile", str(third)])
    wait(lambda: not chapter_at(351), "cleared chapter before alternate pack")
    adjacent.rename(second.with_name(f"{second.stem} [alternate].FUNSCRIPT"))
    execute(endpoint, ["loadfile", str(second)])
    wait(lambda: chapter_at(351), "media change loads a spaced alternate script name")
    controls.screenshot().save(output / "repository-alternate.png")


def exercise_local_library(controls, wait, endpoint, media, library, output, serial):
    library_media = media.with_stem("library-media")
    library_media.write_bytes(media.read_bytes())
    nested = library / "nested"
    nested.mkdir()
    for directory, stroke, sway in ((media.parent, 20, 20), (library, 70, 10), (nested, 90, 80)):
        for suffix, position in (("", stroke), (".sway", sway)):
            script = directory / f"{library_media.stem}{suffix}.funscript"
            script.write_text(
                json.dumps({"actions": [{"at": 0, "pos": position}, {"at": 30000, "pos": position}]})
            )
    start = serial.count() if serial else 0
    execute(endpoint, ["loadfile", str(library_media)])
    execute(endpoint, ["set_property", "pause", "no"])
    if serial:
        wait(
            lambda: serial.has_codes(start, {"L0": 3800, "L2": 3200}), "adjacent group before library choice"
        )
    axis_y = controls.axis_y
    file_y = axis_y + 80
    controls.click(577, axis_y + 36)
    wait(
        lambda: controls.screenshot().getpixel((66, file_y)) == (255, 171, 0),
        "adjacent group shown first",
    )
    controls.click(200, file_y)
    wait(
        lambda: any(
            color == (170, 0, 255)
            for _, color in controls.screenshot().crop((61, file_y + 24, 90, file_y + 140)).getcolors(4096)
        ),
        "library group shown in the selector",
    )
    before_recursion = controls.screenshot().crop((61, file_y + 24, 90, file_y + 140))
    assert all(color != (0, 140, 201) for _, color in before_recursion.getcolors(4096))
    controls.screenshot().save(output / "library-candidates.png")
    start = serial.count() if serial else 0
    controls.press("Down")
    controls.press("Down")
    controls.press("Return")
    wait(
        lambda: controls.screenshot().getpixel((66, file_y)) == (170, 0, 255),
        "library group selected in the File field",
    )
    if serial:
        wait(lambda: serial.has_codes(start, {"L0": 5799, "L2": 2600}), "library assignments on serial wire")
    controls.click(577, axis_y + 36)
    wait(
        lambda: controls.screenshot().getpixel((66, file_y)) != (170, 0, 255),
        "collapsed axis File field",
    )
    before = controls.screenshot()
    controls.click(64, controls.play_y)

    def local_tab_line():
        image = controls.screenshot()
        return next(
            (
                y
                for y in range(70, image.height - 180)
                if image.getpixel((150, y)) != (113, 135, 146)
                and all(image.getpixel((x, y)) == (113, 135, 146) for x in range(67, 122))
            ),
            None,
        )

    line_y = wait(local_tab_line, "painted Local repository tab and settings")
    controls.click(443, line_y + 150)
    recursive_bounds = (434, line_y + 139, 452, line_y + 162)
    wait(
        lambda: any(
            count >= 70 and color == (96, 125, 139)
            for count, color in controls.screenshot().crop(recursive_bounds).getcolors(4096)
        ),
        "enabled recursive library scanning",
    )
    controls.screenshot().save(output / "script-library-dialog.png")
    controls.press("Escape")
    wait(
        lambda: not controls.changed_region(before, (65, 160, 540, 185)), "closed script repositories dialog"
    )
    controls.click(577, axis_y + 36)
    wait(
        lambda: controls.screenshot().getpixel((66, file_y)) == (170, 0, 255),
        "recursive scan preserved the current group",
    )
    controls.click(200, file_y)
    wait(
        lambda: any(
            color == (0, 140, 201)
            for _, color in controls.screenshot().crop((61, file_y + 24, 90, file_y + 140)).getcolors(4096)
        ),
        "recursive group shown in the selector",
    )
    controls.screenshot().save(output / "library-recursive-candidates.png")
    start = serial.count() if serial else 0
    for _ in range(3):
        controls.press("Down")
    controls.press("Return")
    wait(
        lambda: controls.screenshot().getpixel((66, file_y)) == (0, 140, 201),
        "recursive group selected in the File field",
    )
    if serial:
        wait(
            lambda: serial.has_codes(start, {"L0": 6599, "L2": 6799}),
            "recursive group assignments on serial wire",
        )
    controls.click(577, axis_y + 36)
    execute(endpoint, ["set_property", "pause", "yes"])


def exercise_script_groups(controls, wait, endpoint, media, output, serial):
    grouped = media.with_stem("script-groups")
    grouped.write_bytes(media.read_bytes())

    def write_script(suffix, value, chapter=None):
        resource = {"actions": [{"at": 0, "pos": value}, {"at": 30000, "pos": value}]}
        if chapter is not None:
            resource["metadata"] = {
                "chapters": [
                    {
                        "name": "Group candidate",
                        "startTime": f"00:00:{chapter:02}",
                        "endTime": f"00:00:{chapter + 1:02}",
                    }
                ]
            }
        grouped.with_name(f"{grouped.stem}{suffix}.funscript").write_text(json.dumps(resource))

    write_script("", 10, 4)
    write_script(".other", 30, 8)
    write_script(".sway", 20)
    write_script(".surge", 14)
    write_script(".slow", 80, 12)
    write_script(".slow.sway", 75)
    axis_y = controls.axis_y
    file_y = axis_y + 79
    colors = {"directory": (255, 171, 0), "slow": (170, 0, 255)}

    def wait_on_script(chapter, expected, description):
        marker_x = 10 + int(chapter / 30 * 580) + 9
        wait(
            lambda: controls.screenshot().getpixel((marker_x, controls.marker_y)) == (217, 68, 82),
            description,
        )
        if serial:
            wait(lambda: serial.has_codes(start, expected), f"{description} on the TCode wire")

    def select_candidate(group, index=0, capture=None, *, keyboard=False):
        controls.click(200, file_y)
        color = colors[group]

        def rows():
            image = controls.screenshot()
            result = []
            for y in range(file_y + 20, min(file_y + 200, image.height - 1)):
                if any(image.getpixel((x, y)) == color for x in range(50, 103)):
                    if not result or y != result[-1][-1] + 1:
                        result.append([])
                    result[-1].append(y)
            return result if len(result) > index else None

        candidates = wait(rows, f"visible {group} script candidates")
        if capture:
            controls.screenshot().save(output / capture)
        target = candidates[index]
        if keyboard:
            controls.press("Down")
            controls.press("Return")
        else:
            controls.click(180, target[len(target) // 2])

    start = serial.count() if serial else 0
    execute(endpoint, ["loadfile", str(grouped)])
    execute(endpoint, ["set_property", "pause", "no"])
    wait_on_script(4, {"L0": 3400, "L1": 2840, "L2": 3200}, "selected conventional script group")
    controls.click(577, axis_y + 36)
    wait(
        lambda: any(
            color == colors["directory"]
            for _, color in controls.screenshot().crop((45, file_y - 7, 95, file_y + 7)).getcolors(700)
        ),
        "compact File selector with the current group strip",
    )
    start = serial.count() if serial else 0
    select_candidate("directory", 1, capture="repository-groups-menu.png")
    wait_on_script(8, {"L0": 4200, "L1": 2840, "L2": 3200}, "independent within-group replacement")
    write_script(".other", 40, 9)
    start = serial.count() if serial else 0
    before = controls.screenshot()
    controls.click(25, axis_y + 36)
    wait(lambda: controls.changed_region(before, (10, axis_y + 58, 155, axis_y + 120)), "Script menu")
    controls.press("Up")
    controls.press("Up")
    controls.press("Return")
    wait_on_script(9, {"L0": 4600, "L1": 2840, "L2": 3200}, "reloaded the selected candidate")
    start = serial.count() if serial else 0
    select_candidate("slow")
    wait_on_script(12, {"L0": 6199, "L1": 5000, "L2": 6499}, "cross-axis group replacement")
    controls.screenshot().save(output / "repository-groups-switched.png")
    controls.click(126, axis_y)
    wait(lambda: controls.selected_axis(2), "selected Left/Right axis")
    start = serial.count() if serial else 0
    select_candidate("directory")
    wait_on_script(4, {"L0": 3400, "L1": 2840, "L2": 3200}, "returned from Left/Right to the first group")
    controls.click(33, axis_y)
    wait(lambda: controls.selected_axis(0), "selected Stroke axis")
    for keyboard in (True, False):
        start = serial.count() if serial else 0
        controls.click(549, file_y + 4)
        wait(
            lambda: controls.screenshot().getpixel((96, controls.marker_y)) != (217, 68, 82),
            "inline Clear removes the selected axis script",
        )
        if serial:
            wait(
                lambda start=start: serial.has_codes(start, {"L0": 5000, "L1": 2840, "L2": 3200}),
                "inline Clear preserves other axes on the TCode wire",
            )
        start = serial.count() if serial else 0
        select_candidate(
            "directory",
            capture="repository-groups-after-clear.png" if keyboard else None,
            keyboard=keyboard,
        )
        wait_on_script(4, {"L0": 3400, "L1": 2840, "L2": 3200}, "inline Clear keeps the catalog")

    def toggle_lock(locked):
        before = controls.screenshot()
        controls.click(25, axis_y + 36)
        wait(lambda: controls.changed_region(before, (10, axis_y + 58, 155, axis_y + 120)), "Script menu")
        if not locked:
            controls.screenshot().save(output / "repository-script-unlock-menu.png")
        controls.press("Up")
        controls.press("Return")
        border = (117, 117, 117) if locked else (113, 135, 146)

        def has_border():
            image = controls.screenshot()
            return any(image.getpixel((430, y)) == border for y in range(file_y + 14, file_y + 24))

        wait(has_border, f"script selection {'locked' if locked else 'unlocked'}")

    toggle_lock(True)
    controls.click(126, axis_y)
    wait(lambda: controls.selected_axis(2), "selected Left/Right to switch around a locked script")
    start = serial.count() if serial else 0
    select_candidate("slow")
    wait_on_script(4, {"L0": 3400, "L1": 5000, "L2": 6499}, "switch keeps the locked Stroke axis")
    controls.click(33, axis_y)
    wait(lambda: controls.selected_axis(0), "selected the locked Stroke axis")
    toggle_lock(False)
    start = serial.count() if serial else 0
    select_candidate("slow")
    wait_on_script(12, {"L0": 6199, "L1": 5000, "L2": 6499}, "unlock permits an independent script change")
    write_script(".tab-target", 90)
    target = grouped.with_name(f"{grouped.stem}.tab-target.funscript")
    start = serial.count() if serial else 0
    controls.drop_files([target], 79, axis_y)
    if serial:
        wait(
            lambda: serial.has_codes(start, {"L0": 6199, "L1": 7399, "L2": 6499}),
            "drop assigns the file to the target tab on the TCode wire",
        )
    assert controls.selected_axis(0), "Dropping onto Forward/Backward changed the selected tab"
    controls.click(79, axis_y)
    wait(lambda: controls.selected_axis(1), "selected Forward/Backward after targeted drop")
    wait(
        lambda: controls.screenshot().crop((65, file_y, 280, file_y + 12)).getextrema()[0][0] < 70,
        "targeted tab displays its own file",
    )
    controls.screenshot().save(output / "repository-tab-drop.png")
    controls.click(33, axis_y)
    wait(lambda: controls.selected_axis(0), "returned to Stroke after targeted drop")
    toggle_lock(True)
    controls.click(79, axis_y)
    wait(lambda: controls.selected_axis(1), "selected Forward/Backward before locked-tab drop")
    write_script(".blocked", 40)
    blocked = grouped.with_name(f"{grouped.stem}.blocked.funscript")
    start = serial.count() if serial else 0
    controls.drop_files([blocked], 33, axis_y)
    if serial:
        wait(lambda: serial.count() >= start + 30, "serial samples after a locked-tab drop")
        assert set(serial.stroke_codes(start)) == {6199}, "A drop replaced the locked Stroke script"
        assert set(serial.stroke_codes(start, "L1")) == {7399}, (
            "A locked-tab drop fell back to the selected axis"
        )
    assert controls.selected_axis(1), "Dropping onto locked Stroke changed the selected tab"
    controls.click(33, axis_y)
    wait(lambda: controls.selected_axis(0), "returned to Stroke after locked-tab drop")
    controls.click(577, axis_y + 36)
    execute(endpoint, ["set_property", "pause", "yes"])


def write_media_plugin(configuration, member):
    directory = configuration / "rustyfunplayer" / "Plugins"
    directory.mkdir(parents=True, exist_ok=True)
    source = directory / "OpenMedia.cs"
    source.write_text(
        f"#:plugin\npublic class OpenMedia : PluginBase\n{{\n{member}\n}}\n",
        encoding="utf-8",
    )


def publish_plugin_control(configuration, expression):
    write_media_plugin(
        configuration, f"  protected override void OnLaunch() => PublishMessage({expression});"
    )


def exercise_plugin_media(wait, endpoint, media, configuration, serial, app_log):
    target = media.with_name("plugin-media.y4m")
    target.write_bytes(media.read_bytes())
    target.with_suffix(".sway.funscript").write_text(
        json.dumps({"actions": [{"at": 0, "pos": 80}, {"at": 30_000, "pos": 80}]})
    )
    path = json.dumps(str(target))
    publish = partial(publish_plugin_control, configuration)
    publish(f"new MediaChangePathMessage({path})")
    wait(lambda: query(endpoint, "path") == str(target), "plugin opens media through mpv")
    publish("new MediaSeekMessage(TimeSpan.FromSeconds(8))")
    wait(lambda: query(endpoint, "time-pos") == 8, "plugin seek reaches mpv")
    publish("new MediaChangeSpeedMessage(0.5)")
    wait(lambda: query(endpoint, "speed") == 0.5, "plugin speed reaches mpv")
    start = serial.count() if serial else 0
    publish("new MediaPlayPauseMessage(true)")
    wait(lambda: query(endpoint, "pause") is False, "plugin play reaches mpv")
    if serial:
        wait(lambda: serial.has_codes(start, {"L2": 6799}), "plugin-opened media reaches exact TCode")
        print("PASS native C# media controls → mpv → TCode L2=6799")
    publish("new MediaPlayPauseMessage(false)")
    wait(lambda: query(endpoint, "pause") is True, "plugin pause reaches mpv")
    write_media_plugin(
        configuration,
        """\
  private bool _handled;
  protected override void OnLaunch() => LogManager.GetCurrentClassLogger().Info("position fixture loaded");
  protected override async ValueTask HandleMessageAsync(
      MediaPositionChangedMessage message, CancellationToken token)
  {
    if (_handled || message.Position.TotalSeconds < 10) return;
    _handled = true;
    await Task.Yield();
    PublishMessage(new MediaPlayPauseMessage(false));
    PublishMessage(new MediaSeekMessage(TimeSpan.FromSeconds(4)));
  }
""",
    )
    wait(lambda: "position fixture loaded" in app_log.read_text(), "observing plugin starts")
    execute(endpoint, ["set_property", "pause", "no"])
    execute(endpoint, ["set_property", "time-pos", "10.0000"])
    wait(
        lambda: query(endpoint, "pause") is True and query(endpoint, "time-pos") == 4,
        "plugin responds to an observed position without deadlocking",
    )
    print("PASS observed mpv position → async C# handler → pause and seek")
    return [
        f'{{ "command": ["loadfile", {path}] }}\n'.encode(),
        b'{ "command": ["set_property", "time-pos", "8.0000"] }\n',
        b'{ "command": ["set_property", "speed", "0.5000"] }\n',
        b'{ "command": ["set_property", "pause", "no"] }\n',
        b'{ "command": ["set_property", "pause", "yes"] }\n',
        b'{ "command": ["set_property", "pause", "yes"] }\n',
        b'{ "command": ["set_property", "time-pos", "4.0000"] }\n',
    ]


def exercise_plugin_axis(wait, endpoint, configuration, serial, app_log):
    plugin = configuration / "rustyfunplayer" / "Plugins" / "AxisRelay.cs"
    plugin.write_text(
        """\
#:plugin
public class AxisRelay : PluginBase
{
  private static readonly DeviceAxis Input = DeviceAxis.Parse("L2");
  protected override void OnLaunch() => StartTask(Forward);
  private async Task Forward(CancellationToken token)
  {
    while (!token.IsCancellationRequested)
    {
      double value = ReadProperty<DeviceAxis, double>("Axis::Value", Input);
      if (value == 0.8)
      {
        // Let the transition finish after the source's four-second sync window.
        InvokeAction("Axis::Value::Set", DeviceAxis.Parse("L1"), value, 5.0);
        LogManager.GetCurrentClassLogger().Info("axis relay scheduled");
        return;
      }
      await Task.Delay(20, token);
    }
  }
}
""",
        encoding="utf-8",
    )
    start = serial.count() if serial else 0
    execute(endpoint, ["set_property", "speed", "0.0100"])
    execute(endpoint, ["set_property", "pause", "no"])
    wait(
        lambda: "axis relay scheduled" in app_log.read_text(), "live axis read and native transition accepted"
    )
    if serial:
        wait(lambda: serial.has_codes(start, {"L1": 6799}), "exact TCode from the plugin axis transition")
    execute(endpoint, ["set_property", "pause", "yes"])
    wait(lambda: query(endpoint, "pause") is True, "restored mpv pause after axis relay")
    print("PASS live L2 → C# property and action → L1 axis transition")


class Controls:
    play_x = 500

    def __init__(self, existing_windows, timeout):
        self.existing_windows = existing_windows
        self.wait = partial(wait_for, timeout=timeout)
        self.display = display.Display()
        self.root = self.display.screen().root
        self.window = self.wait(self.find_window, "native application window")
        self.window.set_input_focus(X.RevertToParent, X.CurrentTime)
        self.display.sync()
        self.wait(self.active, "window-manager activation")
        self.heatmap_y = None
        self.heatmap_bounds = None
        self.marker_y = None
        self.axis_y = None
        self.output_y = None
        self.play_y = None
        self.closed = False

    def active(self):
        active = self.root.get_full_property(
            self.display.intern_atom("_NET_ACTIVE_WINDOW"), X.AnyPropertyType
        )
        return active is not None and int(active.value[0]) == self.window.id

    def open_mpv_menu(self):
        self.click(535, 61)
        self.move(500, 95)
        self.wait(
            lambda: self.screenshot().getpixel((568, 97)) == (229, 229, 229),
            "painted MPV source menu item",
        )

    def find_window(self):
        clients = self.root.get_full_property(self.display.intern_atom("_NET_CLIENT_LIST"), X.AnyPropertyType)
        for identifier in clients.value if clients else []:
            window = self.display.create_resource_object("window", int(identifier))
            with suppress(BadWindow):
                if int(identifier) not in self.existing_windows and window.get_wm_name() == "RustyFunPlayer":
                    return window
        return None

    def move(self, x, y):
        origin = self.root.translate_coords(self.window, 0, 0)
        xtest.fake_input(self.display, X.MotionNotify, x=origin.x + x, y=origin.y + y)
        self.display.sync()

    def click(self, x, y):
        self.move(x, y)
        self.pointer_button(True)
        self.pointer_button(False)

    # The Xvfb/Openbox test desktop supplies its own native window controls.
    def open_settings(self):
        self.click(self.window.get_geometry().width - 77, 16)

    def open_plugins(self):
        self.click(self.window.get_geometry().width - 117, 16)

    def pointer_button(self, pressed, button=1):
        xtest.fake_input(self.display, X.ButtonPress if pressed else X.ButtonRelease, button)
        self.display.sync()

    def close(self):
        self.window.send_event(
            event.ClientMessage(
                window=self.window,
                client_type=self.display.intern_atom("WM_PROTOCOLS"),
                data=(32, [self.display.intern_atom("WM_DELETE_WINDOW"), X.CurrentTime, 0, 0, 0]),
            ),
            event_mask=0,
        )
        self.display.flush()
        self.closed = True

    def key(self, symbol, pressed):
        code = self.display.keysym_to_keycode(symbol)
        assert code, f"No X11 keycode for {symbol}"
        xtest.fake_input(self.display, X.KeyPress if pressed else X.KeyRelease, code)

    def press(self, name, *, control=False, shift=False):
        modifiers = ["Control_L"] if control else []
        if shift:
            modifiers.append("Shift_L")
        for modifier in modifiers:
            self.key(XK.string_to_keysym(modifier), True)
        symbol = XK.string_to_keysym(name)
        self.key(symbol, True)
        self.key(symbol, False)
        for modifier in reversed(modifiers):
            self.key(XK.string_to_keysym(modifier), False)
        self.display.sync()

    def replace_text(self, text, focus_point=None, focus_color=(37, 99, 235)):
        # Wait for the focused input's frame and key context before sending shortcuts.
        if focus_point is not None:
            x, y = focus_point
            self.wait(
                lambda: any(
                    color == focus_color
                    for _, color in self.screenshot().crop((x - 2, y - 2, x + 3, y + 3)).getcolors()
                ),
                "input focus",
            )
        control = XK.string_to_keysym("Control_L")
        shift = XK.string_to_keysym("Shift_L")
        self.key(control, True)
        self.key(ord("a"), True)
        self.key(ord("a"), False)
        self.key(control, False)
        for character in text:
            symbol = ord(character)
            code = self.display.keysym_to_keycode(symbol)
            mapping = self.display.get_keyboard_mapping(code, 1)[0]
            assert symbol in mapping[:2], f"Unsupported test keyboard character: {character}"
            shifted = mapping[0] != symbol
            if shifted:
                self.key(shift, True)
            self.key(symbol, True)
            self.key(symbol, False)
            if shifted:
                self.key(shift, False)
        self.display.sync()

    def screenshot(self):
        def capture():
            geometry = self.window.get_geometry()
            assert geometry.width == 600 and geometry.height >= 300
            try:
                raw = self.window.get_image(0, 0, geometry.width, geometry.height, X.ZPixmap, 0xFFFFFFFF)
            except BadMatch:
                return None  # A resize can occur between these two X11 requests.
            return Image.frombytes("RGB", (geometry.width, geometry.height), raw.data, "raw", "BGRX")

        return wait_for(capture, "stable X11 capture geometry", timeout=0.5)

    def painted(self):
        return self.screenshot().getpixel((200, 10)) == (69, 90, 100)

    def source_auto_connect(self):
        """The native active glyph is black; the inactive glyph is muted."""
        colors = self.screenshot().crop((55, 90, 76, 105)).getcolors()
        return sum(count for count, color in colors if max(color) < 60) > 8

    def source_selected(self):
        image = self.screenshot()
        return (
            sum(
                count
                for count, (red, green, blue) in image.crop((10, 43, 106, 78)).getcolors(4096)
                if red > 200 and green < 100 and blue < 150
            )
            > 10
        )

    def source_expanded(self):
        return self.locate_strips() and self.heatmap_bounds[0] > 250

    def source_hidden(self):
        return self.screenshot().crop((12, 46, 100, 73)).getcolors(4096) == [(88 * 27, (245, 245, 245))]

    def changed_region(self, before, bounds):
        return self.screenshot().crop(bounds).tobytes() != before.crop(bounds).tobytes()

    def wait_for_stable_region(self, bounds, description):
        previous = None
        changed_at = time.monotonic()

        def settled():
            nonlocal previous, changed_at
            picture = self.screenshot().crop(bounds).tobytes()
            now = time.monotonic()
            if picture != previous:
                previous = picture
                changed_at = now
            return now - changed_at >= 0.12

        self.wait(settled, description)

    def axis_value_color(self, color):
        picture = self.screenshot()
        y = self.axis_y + 124
        return y < picture.height and picture.getpixel((85, y)) == color

    def selected_axis(self, index):
        # Original 46px tab / 2px primary underline, independent of label ink.
        image = self.screenshot()
        x = 10 + 46 * index + 23
        return all(image.getpixel((x, self.axis_y + offset)) == (113, 135, 146) for offset in (16, 17))

    def seeked(self, seconds, duration):
        image = self.screenshot()
        x = 10 + int(seconds / duration * (image.width - 20))
        top, bottom = self.heatmap_bounds
        # A scrubber spans the strip; the script's diagonal range line does not.
        return any(
            sum(max(image.getpixel((column, y))) < 100 for y in range(top + 2, bottom - 2)) >= 26
            for column in range(x - 3, x + 4)
        )

    def locate_strips(self):
        """Find the painted checker strips before loading any script geometry."""
        image = self.screenshot()
        rows = [
            y
            for y in range(image.height)
            if sum(
                {image.getpixel((column, y)), image.getpixel((column + 10, y))}
                == {(255, 255, 255), (248, 248, 248)}
                for column in (50, 200, 400, 550)
            )
            >= 2
        ]
        bands = []
        for y in rows:
            if bands and bands[-1][1] == y:
                bands[-1][1] += 1
            else:
                bands.append([y, y + 1])
        for heatmap, markers in pairwise(bands):
            if heatmap[1] - heatmap[0] == 36 and markers[1] - markers[0] == 18:
                self.heatmap_y = (heatmap[0] + heatmap[1]) // 2
                self.heatmap_bounds = heatmap
                self.marker_y = (markers[0] + markers[1]) // 2
                self.axis_y = markers[1] + 20 + 18
                self.output_y = self.axis_y + 138
                self.play_y = heatmap[0] - 26
                return True
        return False

    def drop_files(self, paths, x, y):
        """Send a real XDND file offer, including the selection exchange."""
        atoms = {
            name: self.display.intern_atom(name)
            for name in (
                "XdndSelection",
                "XdndEnter",
                "XdndPosition",
                "XdndDrop",
                "XdndFinished",
                "XdndActionCopy",
                "text/uri-list",
            )
        }
        source = self.root.create_window(0, 0, 1, 1, 0, X.CopyFromParent)
        source.set_selection_owner(atoms["XdndSelection"], X.CurrentTime)
        data = ("\r\n".join(path.resolve().as_uri() for path in paths) + "\r\n").encode()
        selected = False
        finished = False

        def send(name, values):
            self.window.send_event(
                event.ClientMessage(
                    window=self.window,
                    client_type=atoms[name],
                    data=(32, values),
                ),
                event_mask=0,
            )
            self.display.flush()

        def pump():
            nonlocal selected, finished
            while self.display.pending_events():
                message = self.display.next_event()
                if message.type == X.SelectionRequest and message.selection == atoms["XdndSelection"]:
                    assert message.target == atoms["text/uri-list"], message
                    target = self.display.create_resource_object("window", message.requestor.id)
                    property_name = message.property or message.target
                    target.change_property(property_name, message.target, 8, data)
                    target.send_event(
                        event.SelectionNotify(
                            time=message.time,
                            requestor=message.requestor,
                            selection=message.selection,
                            target=message.target,
                            property=property_name,
                        ),
                        event_mask=0,
                    )
                    self.display.flush()
                    selected = True
                elif message.type == X.ClientMessage and message.client_type == atoms["XdndFinished"]:
                    finished = True
            return selected

        try:
            origin = self.root.translate_coords(self.window, 0, 0)
            xtest.fake_input(self.display, X.MotionNotify, x=origin.x + x, y=origin.y + y)
            send("XdndEnter", [source.id, 5 << 24, atoms["text/uri-list"], 0, 0])
            send(
                "XdndPosition",
                [
                    source.id,
                    0,
                    ((origin.x + x) << 16) | (origin.y + y),
                    X.CurrentTime,
                    atoms["XdndActionCopy"],
                ],
            )
            self.wait(pump, "native XDND selection exchange")
            # SelectionNotify is queued before these messages, so GPUI receives
            # the paths before dispatching Submit rather than relying on a sleep.
            send(
                "XdndPosition",
                [
                    source.id,
                    0,
                    ((origin.x + x) << 16) | (origin.y + y),
                    X.CurrentTime,
                    atoms["XdndActionCopy"],
                ],
            )
            send("XdndDrop", [source.id, 0, X.CurrentTime, 0, 0])
            self.wait(lambda: pump() and finished, "native XDND completion")
        finally:
            source.destroy()
            self.display.flush()

    def markers_loaded(self):
        return self.screenshot().getpixel((150, self.marker_y)) == (217, 68, 82)

    def paused(self, expected):
        # The center of the triangle is filled; the pause glyph has a gap here.
        # mpv can acknowledge a command before GPUI receives and paints its event.
        red, green, blue = self.screenshot().getpixel((self.play_x, self.play_y))
        return min(red, green, blue) < 100 if expected else min(red, green, blue) > 150

    def connected(self):
        image = self.screenshot()
        # Verify actual painting as well as protocol behavior: a black GPU window must fail.
        return (
            image.getpixel((200, 10)) == (69, 90, 100)
            and sum(
                count
                for count, (red, green, blue) in image.crop((10, 43, 104, 82)).getcolors(4096)
                if green - red > 40 and green - blue > 30
            )
            > 10
        )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=ROOT / "target/debug/rustyfunplayer")
    parser.add_argument("--plugin-media", action="store_true", help="exercise a native C# path callback")
    parser.add_argument("--output", type=Path, default=ROOT / ".artifacts/gui-smoke")
    parser.add_argument("--serial", action="store_true", help="exercise actual desktop serial/TCode output")
    parser.add_argument("--serial-max-bytes", type=int, default=4_000_000, help="serial trace capture budget")
    parser.add_argument("--timeout", type=float, default=30, help="seconds allowed per observed transition")
    args = parser.parse_args()
    if args.serial_max_bytes <= 0:
        parser.error("--serial-max-bytes must be positive")
    wait = partial(wait_for, timeout=args.timeout)
    args.output.mkdir(parents=True, exist_ok=True)
    processes = []
    logs = []
    controls = None
    capture = None
    serial = None
    extra_commands = []
    connection = display.Display()
    clients = connection.screen().root.get_full_property(
        connection.intern_atom("_NET_CLIENT_LIST"), X.AnyPropertyType
    )
    existing_windows = set(clients.value) if clients else set()
    connection.close()
    try:
        with tempfile.TemporaryDirectory(prefix="rfp-gui-") as temporary:
            directory = Path(temporary)
            configuration = directory / "config"
            if args.serial:
                serial = SerialProbe(configuration, args.output, args.serial_max_bytes)
            library = directory / "script-library"
            library.mkdir()
            settings_file = configuration / "rustyfunplayer/settings.json"
            settings_file.parent.mkdir(parents=True, exist_ok=True)
            settings = json.loads(settings_file.read_text()) if settings_file.exists() else {}
            # This fixture verifies the exact manually issued controls.
            settings["auto_skip"] = {"enabled": False}
            settings["script_repository"] = {"libraries": [{"directory": str(library)}]}
            settings_file.write_text(json.dumps(settings))
            endpoint = directory / "mpv.sock"
            gui_endpoint = directory / "gui.sock"
            media = directory / "fixture.y4m"
            script = directory / "manual.funscript"
            script.write_text(
                json.dumps(
                    {
                        "actions": [{"at": 0, "pos": 0}, {"at": 30000, "pos": 100}],
                        "metadata": {
                            "chapters": [
                                {"name": "First", "startTime": "00:00:05", "endTime": "00:00:10"},
                                {"name": "Second", "startTime": "00:00:20", "endTime": "00:00:25"},
                            ],
                            "bookmarks": [{"name": "Middle", "time": "00:00:15"}],
                        },
                    }
                )
            )
            runtime = directory / "runtime"
            runtime.mkdir(mode=0o700)
            # Exact video-frame targets avoid an audio sink's queue/delay
            # changes when toggling pause. No external fixture encoder needed.
            with media.open("wb") as writer:
                writer.write(b"YUV4MPEG2 W16 H16 F10:1 Ip A1:1 C420jpeg\n")
                frame = bytes([16]) * 256 + bytes([128]) * 128
                for _ in range(300):
                    writer.write(b"FRAME\n" + frame)
            commands = [
                ["openbox", "--sm-disable"],
                [
                    "mpv",
                    "--no-config",
                    "--idle=yes",
                    "--ao=null",
                    "--vo=null",
                    "--pause",
                    "--speed=0.01",
                    f"--input-ipc-server={endpoint}",
                    str(media),
                ],
                [str(args.binary.resolve())],
            ]
            for name, command in zip(("openbox", "mpv", "app"), commands, strict=True):
                log = (args.output / (name + ".log")).open("w")
                logs.append(log)
                environment = dict(
                    os.environ, XDG_RUNTIME_DIR=str(runtime), XDG_CONFIG_HOME=str(configuration)
                )
                processes.append(
                    subprocess.Popen(command, stdout=log, stderr=log, env=environment, start_new_session=True)
                )
            wait(endpoint.exists, "mpv IPC endpoint")
            wait(lambda: media_ready(endpoint), "mpv media load")
            # The backend can align seeks to audio packets. Measure its exact
            # result for the original string-valued set_property command; this
            # range only waits for completion, never accepts a port difference.
            expected_positions = {}
            for seconds in (5, 10, 15, 0):
                execute(endpoint, ["set_property", "time-pos", f"{seconds:.4f}"])

                def settled(seconds=seconds):
                    value = query(endpoint, "time-pos")
                    return (value,) if value is not None and abs(value - seconds) < 0.25 else None

                expected_positions[seconds] = wait(
                    settled, f"original-command backend seek to {seconds:.4f}"
                )[0]
            (args.output / "backend-seek-baseline.json").write_text(
                json.dumps(expected_positions, indent=2) + "\n"
            )
            capture = WireCapture(gui_endpoint, endpoint)
            controls = Controls(existing_windows, args.timeout)
            wait(controls.painted, "first painted GPUI frame")
            controls.screenshot().save(args.output / "initial.png")
            controls.open_mpv_menu()
            controls.screenshot().save(args.output / "source-menu.png")
            controls.click(500, 95)
            wait(controls.source_selected, "selected MPV source")
            controls.click(577, 97)
            wait(controls.source_expanded, "expanded MPV configuration")
            wait(lambda: controls.screenshot().height == 545, "compact MPV settings painted")
            expanded = controls.screenshot()
            expanded.save(args.output / "expanded.png")
            controls.click(101, 97)
            controls.click(528, 148)

            def ipc_dialog_painted():
                image = controls.screenshot()
                return min(image.getpixel((300, 301))) >= 248 and max(image.getpixel((130, 220))) < 240

            wait(ipc_dialog_painted, "IPC endpoint dialog content painted")
            controls.click(300, 282)
            controls.replace_text(str(gui_endpoint), focus_point=(138, 282))
            controls.screenshot().save(args.output / "endpoint-settings.png")
            controls.press("Escape")
            wait(
                lambda: controls.screenshot().getpixel((12, 200)) == expanded.getpixel((12, 200)),
                "IPC endpoint dialog closed",
            )
            controls.click(25, 100)
            wait(controls.connected, "painted connected status")
            assert query(endpoint, "pause") is True
            controls.click(577, 97)
            wait(
                lambda: controls.locate_strips() and controls.heatmap_bounds[0] < 220,
                "collapsed source and painted timeline",
            )
            wait(lambda: controls.paused(True), "painted play control")
            controls.click(controls.play_x, controls.play_y)
            wait(lambda: query(endpoint, "pause") is False, "GUI play command")
            wait(lambda: controls.paused(False), "painted pause control")
            controls.screenshot().save(args.output / "playing.png")
            controls.click(controls.play_x, controls.play_y)
            wait(lambda: query(endpoint, "pause") is True, "GUI pause command")
            wait(lambda: controls.paused(True), "painted play control after pause")
            wait(controls.locate_strips, "painted heatmap and marker strips")
            heatmap_x = 155
            heatmap_seek = (heatmap_x - 11) * 30 / 578
            controls.click(heatmap_x, controls.heatmap_y)
            wait(lambda: capture.has_seek(heatmap_seek), "exact heatmap pointer-to-seek conversion")
            wait(lambda: 7 < query(endpoint, "time-pos") < 8, "heatmap mouse-down seek command")
            controls.click(550, controls.marker_y)
            assert 7 < query(endpoint, "time-pos") < 8, "Empty marker background must not seek"
            controls.click(79, controls.axis_y)
            wait(lambda: controls.selected_axis(1), "L1 selection on native mouse-down")
            controls.press("Right")
            wait(lambda: controls.selected_axis(2), "Right selects the adjacent axis")
            controls.press("Left")
            wait(lambda: controls.selected_axis(1), "Left selects the adjacent axis")
            controls.press("End")
            wait(lambda: controls.selected_axis(5), "End selects the last axis")
            controls.press("Tab", control=True)
            wait(lambda: controls.selected_axis(0), "Ctrl+Tab wraps to the first axis")
            controls.press("Tab", control=True, shift=True)
            wait(lambda: controls.selected_axis(5), "Ctrl+Shift+Tab wraps to the last axis")
            controls.press("Home")
            wait(lambda: controls.selected_axis(0), "Home selects the first axis")
            controls.press("Tab", control=True)
            wait(lambda: controls.selected_axis(1), "Ctrl+Tab selects the next axis")
            controls.press("Tab", control=True, shift=True)
            wait(lambda: controls.selected_axis(0), "Ctrl+Shift+Tab selects the previous axis")
            controls.screenshot().save(args.output / "axis-keyboard.png")
            controls.drop_files([directory / "ignored.FUNSCRIPT", script], 200, controls.axis_y + 36)
            wait(controls.markers_loaded, "painted chapters from native file drop")
            controls.screenshot().save(args.output / "markers.png")
            controls.click(577, controls.axis_y + 92)
            wait(lambda: controls.axis_value_color((69, 90, 100)), "expanded live axis value")
            controls.screenshot().save(args.output / "axis-values-expanded.png")
            controls.click(108, controls.marker_y)
            wait(lambda: capture.has_seek(5), "exact chapter start wire command")
            wait(lambda: query(endpoint, "time-pos") == expected_positions[5], "chapter start seek")
            # Paused axes correctly auto-home after five seconds. Software
            # rendering in an emulated guest can miss that transient script
            # value, so keep the real player running slowly for value checks.
            # Restore pause before the subsequent exact-position assertions.
            controls.click(controls.play_x, controls.play_y)
            wait(lambda: query(endpoint, "pause") is False, "play during live axis checks")
            wait(lambda: controls.paused(False), "painted pause during live axis checks")
            wait(
                lambda: controls.axis_value_color((160, 183, 194)),
                "axis value follows chapter seek through engine synchronization",
            )
            controls.screenshot().save(args.output / "axis-values-chapter.png")
            controls.click(64, controls.axis_y + 36)
            wait(
                lambda: controls.axis_value_color((69, 90, 100)),
                "inverted script value reaches the live bar after synchronization",
            )
            controls.screenshot().save(args.output / "axis-values-inverted.png")
            controls.click(64, controls.axis_y + 36)
            wait(
                lambda: controls.axis_value_color((160, 183, 194)),
                "original script value returns after disabling inversion",
            )
            controls.click(controls.play_x, controls.play_y)
            wait(lambda: query(endpoint, "pause") is True, "pause after live axis checks")
            wait(lambda: controls.paused(True), "painted play after live axis checks")
            controls.click(200, controls.marker_y)
            wait(lambda: capture.has_seek(10), "exact chapter end wire command")
            wait(lambda: query(endpoint, "time-pos") == expected_positions[10], "chapter end seek")
            controls.click(300, controls.marker_y)
            wait(lambda: capture.has_seek(15), "exact bookmark wire command")
            wait(lambda: query(endpoint, "time-pos") == expected_positions[15], "bookmark seek")
            wait(lambda: controls.axis_value_color((69, 90, 100)), "axis value follows bookmark seek")
            controls.screenshot().save(args.output / "axis-values-bookmark.png")
            controls.click(577, controls.axis_y + 92)
            wait(lambda: not controls.axis_value_color((69, 90, 100)), "collapsed Axis Values")
            wait(lambda: controls.seeked(expected_positions[15], 30), "painted seek cursor")
            controls.screenshot().save(args.output / "mpv-seek.png")
            if serial:
                extra_commands = serial.exercise(controls, wait, endpoint)
            exercise_repository(controls, wait, endpoint, media, script, args.output)
            exercise_local_library(controls, wait, endpoint, media, library, args.output, serial)
            exercise_script_groups(controls, wait, endpoint, media, args.output, serial)
            expected = [
                f'{{ "command": ["observe_property_string", {index}, "{name}"] }}\n'.encode()
                for index, name in enumerate(("pause", "duration", "time-pos", "path", "speed"), start=1)
            ]
            for property_name, value in (
                ("pause", "no"),
                ("pause", "yes"),
                ("time-pos", f"{heatmap_seek:.4f}"),
                ("time-pos", "5.0000"),
                ("pause", "no"),
                ("pause", "yes"),
                ("time-pos", "10.0000"),
                ("time-pos", "15.0000"),
            ):
                expected.append(f'{{ "command": ["set_property", "{property_name}", "{value}"] }}\n'.encode())
            for property_name, value in extra_commands:
                expected.append(f'{{ "command": ["set_property", "{property_name}", "{value}"] }}\n'.encode())
            if args.plugin_media:
                expected.extend(
                    exercise_plugin_media(
                        wait, endpoint, media, configuration, serial, args.output / "app.log"
                    )
                )
                exercise_plugin_axis(wait, endpoint, configuration, serial, args.output / "app.log")
            assert all(process.poll() is None for process in processes), "A native peer exited unexpectedly"
            controls.screenshot().save(args.output / "last-state.png")
            controls.open_mpv_menu()
            controls.click(500, 95)
            wait(controls.source_hidden, "source removal after disconnect")
            wait(capture.finished.is_set, "source removal IPC EOF")
            assert all(process.poll() is None for process in processes), (
                "Source removal stopped a native peer"
            )
            assert query(endpoint, "pause") is True, "Source removal changed the external player"
            controls.screenshot().save(args.output / "source-removed.png")
            controls.open_mpv_menu()
            controls.click(500, 95)
            wait(controls.source_selected, "re-added disconnected source")
            controls.screenshot().save(args.output / "source-readded.png")
            controls.close()
            wait(lambda: processes[-1].poll() is not None, "normal application shutdown")
            assert processes[-1].returncode == 0, "Application shutdown failed"
            saved = json.loads((configuration / "rustyfunplayer/settings.json").read_text())
            assert saved["motion"]["L0"]["lock_script"] is True, "Script lock did not persist"
            assert saved["script_repository"]["libraries"] == [
                {"directory": str(library), "recursive": True}
            ], "Local library settings did not persist"
            if serial:
                serial.finish(wait, configuration)
                serial.restart(
                    lambda: Controls(existing_windows, args.timeout),
                    args.binary,
                    environment,
                    wait,
                    processes,
                    logs,
                )
            wait(capture.finished.is_set, "GUI IPC EOF")
            capture.verify_complete(expected)
            (args.output / "gui-wire.jsonl").write_bytes(capture.raw_bytes())
            print(
                "PASS native X11 GPUI smoke: rendering, connect, play, pause, heatmap, "
                "file drop, grouped scripts and marker seeks"
            )
    finally:
        if controls and not controls.closed:
            try:
                last_state = controls.screenshot()
                last_state.save(args.output / "last-state.png")
                if sys.exc_info()[0] is not None:
                    samples = [(200, 10), (23, 139), (200, 140), (576, 200)]
                    print(
                        f"Native GUI failure pixels: {[last_state.getpixel(p) for p in samples]}",
                        file=sys.stderr,
                    )
            except (OSError, XError, AssertionError) as error:
                print(f"Cannot capture final native window: {error}", file=sys.stderr)
        try:
            if capture:
                try:
                    (args.output / "gui-wire.jsonl").write_bytes(capture.raw_bytes())
                finally:
                    capture.close()
        finally:
            for process in reversed(processes):
                # Each peer has its own group; cleanup never targets the caller.
                with suppress(ProcessLookupError):
                    os.killpg(process.pid, signal.SIGTERM)
                try:
                    process.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    with suppress(ProcessLookupError):
                        os.killpg(process.pid, signal.SIGKILL)
                    process.wait()
            for log in logs:
                log.close()
            if controls:
                controls.display.close()
            if serial:
                serial.close()


if __name__ == "__main__":
    main()
