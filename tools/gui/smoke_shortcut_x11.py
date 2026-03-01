#!/usr/bin/env python3
"""Bind the author's unchanged plugin to a real serial button in GPUI."""

import argparse
import hashlib
import json
import os
import subprocess
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack, contextmanager
from functools import partial
from pathlib import Path
from threading import Event

from mpv import WireCapture, execute, query
from PIL import Image
from serial_probe import SerialProbe
from smoke_plugin_x11 import RUNNING
from smoke_x11 import Controls
from Xlib import X
from Xlib.error import BadMatch, BadWindow

FIXTURE_HASH = "7900991e3179e37e522a913dd8afba3b28f0a28cd244e4ae0fb30c85ef482e45"
ACTION = "HelloWorld::ResetAfter::Set"
HEADER = (113, 135, 146)
DIVIDER = (220, 225, 228)
CAPTURE_BUTTON = (549, 112)
ADD_SHORTCUT = (549, 147)
GESTURE_FIELD = (310, 112)
TRIGGER_FIELD = (310, 147)


def capture_in_progress(panel):
    band = panel.screenshot().crop((536, 123, 562, 130))
    return any(color in (HEADER, (226, 230, 232)) for _, color in band.getcolors(5000))


def gesture_selector_enabled(panel):
    arrow = panel.screenshot().crop((514, 105, 524, 120))
    return any(max(color) < 150 for _, color in arrow.getcolors(200))


class SettingsControls(Controls):
    def find_window(self):
        clients = self.root.get_full_property(self.display.intern_atom("_NET_CLIENT_LIST"), X.AnyPropertyType)
        for identifier in clients.value if clients else []:
            window = self.display.create_resource_object("window", int(identifier))
            try:
                if window.get_wm_name() == "Settings":
                    return window
            except BadWindow:
                # The window manager can still list an XID after its window closes.
                continue
        return None

    def screenshot(self):
        def capture():
            geometry = self.window.get_geometry()
            try:
                raw = self.window.get_image(0, 0, geometry.width, geometry.height, X.ZPixmap, 0xFFFFFFFF)
            except BadMatch:
                return None  # Settings can resize or move between these requests.
            return Image.frombytes("RGB", (geometry.width, geometry.height), raw.data, "raw", "BGRX")

        return self.wait(capture, "stable Settings capture")

    def select_shortcut_tab(self):
        self.click(450, 52)
        self.wait(
            lambda: (
                self.window.get_geometry().width == 590
                and self.screenshot().getpixel((410, 61)) == (231, 235, 237)
            ),
            "Shortcut tab paints at its full width",
        )

    def select_binding(self, index, output, name):
        # The list stays anchored below the capture form when details expand.
        top = 188 + index * 38
        click_and_paint(self, output, (128, top + 15), (28, top, 540, top + 30), name)

    def detail_dialog_open(self):
        # Action dialogs dim the Settings margin independently of the selected row.
        return self.screenshot().getpixel((10, 117)) != (248, 248, 248)

    def popup_changed(self, before):
        # Both General popups extend past their trigger's text and focus ring.
        return self.changed_region(before, (206, 70, 277, 272))

    def dismiss(self):
        self.click(self.window.get_geometry().width - 23, 16)


@contextmanager
def process(command, environment, log_file):
    with log_file.open("w") as log:
        peer = subprocess.Popen(command, env=environment, stdout=log, stderr=log)
        try:
            yield peer
        finally:
            if peer.poll() is None:
                peer.terminate()
                try:
                    peer.wait(timeout=15)
                except subprocess.TimeoutExpired:
                    peer.kill()
                    peer.wait(timeout=15)


def set_mpv_property(endpoint, name, value):
    execute(endpoint, ["set_property", name, value], timeout=10)


def click_and_paint(panel, output, point, region, name):
    before = panel.screenshot()
    panel.click(*point)
    panel.wait(lambda: panel.changed_region(before, region), name)
    panel.screenshot().save(output / f"{name}.png")


def capture_shortcut(panel, serial, output, button, prefix):
    wait = panel.wait

    def send_gesture(stop):
        while not stop.wait(0.15):
            press_button(serial, button)

    # The device may send gestures while the GUI is still painting the
    # countdown. Waiting for that paint can miss the capture window in QEMU.
    with ThreadPoolExecutor(max_workers=1) as worker:
        stop = Event()
        sender = worker.submit(send_gesture, stop)
        try:
            panel.click(*CAPTURE_BUTTON)
            wait(lambda: capture_in_progress(panel), "gesture capture starts")
            press_button(serial, button)
        finally:
            stop.set()
            sender.result()
    panel.screenshot().save(output / f"{prefix}-capture-started.png")
    wait(lambda: not capture_in_progress(panel), "gesture capture finishes")
    panel.move(280, 400)

    wait(lambda: gesture_selector_enabled(panel), "captured serial gesture enables the selector")
    panel.screenshot().save(output / f"{prefix}-capture-finished.png")

    click_and_paint(panel, output, GESTURE_FIELD, (96, 130, 440, 154), f"{prefix}-gesture-menu")
    click_and_paint(panel, output, (145, 144), (93, 99, 310, 126), f"{prefix}-gesture-selected")
    click_and_paint(panel, output, TRIGGER_FIELD, (96, 168, 440, 191), f"{prefix}-type-menu")
    click_and_paint(panel, output, (145, 177), (93, 134, 310, 159), f"{prefix}-type-selected")


def action_divider(panel):
    def locate():
        image = panel.screenshot()
        band = [
            y for y in range(260, 466) if all(image.getpixel((x, y)) == DIVIDER for x in (95, 155, 300, 450))
        ]
        return band[len(band) // 2] if band else None

    return panel.wait(locate, "action splitter painted")


def resize_action_lists(panel, output, default):
    def visible_action_rows(assigned_y, available_y):
        image = panel.screenshot()
        for center in (assigned_y, available_y):
            assert 10 < center < image.height - 10
            label = image.crop((79, center - 8, 215, center + 8))
            colors = label.getcolors(label.width * label.height)
            assert any(max(color) < 125 for _, color in colors), center

    def drag(target):
        start = action_divider(panel)
        panel.move(300, start)
        panel.pointer_button(True)
        try:
            for step in (0.25, 0.5, 0.75, 1.0):
                panel.move(300, round(start + (target - start) * step))
                time.sleep(0.05)
        finally:
            panel.pointer_button(False)
        panel.move(210, 270)

    drag(default + 200)
    panel.wait(lambda: abs(action_divider(panel) - default - 28) <= 1, "assigned list stops at maximum")
    maximum = action_divider(panel)
    visible_action_rows(maximum - 71, maximum + 45)
    panel.screenshot().save(output / "actions-divider-maximum.png")
    drag(default - 200)
    panel.wait(lambda: abs(action_divider(panel) - default + 28) <= 1, "assigned list stops at minimum")
    minimum = action_divider(panel)
    visible_action_rows(minimum - 15, minimum + 45)
    panel.screenshot().save(output / "actions-divider-minimum.png")
    panel.press("Home")
    panel.wait(lambda: abs(action_divider(panel) - default) <= 1, "keyboard restores equal lists")
    panel.press("Down")
    panel.wait(lambda: abs(action_divider(panel) - default - 8) <= 1, "Down expands assigned list")
    panel.press("Up")
    panel.wait(lambda: abs(action_divider(panel) - default) <= 1, "Up expands search results")


def numeric_field_y(panel):
    previous = None
    unchanged_since = 0.0

    def settled():
        nonlocal previous, unchanged_since
        image = panel.screenshot()
        if image.getpixel((10, 117)) == (248, 248, 248):
            return None
        border = [
            y
            for y in range(224, 278)
            if all(image.getpixel((x, y)) == (229, 229, 229) for x in (202, 387))
            and image.getpixel((235, y)) == (255, 255, 255)
        ]
        field = border[len(border) // 2] if len(border) >= 12 else None
        now = time.monotonic()
        if field != previous:
            previous, unchanged_since = field, now
        return field if now - unchanged_since >= 0.25 else None

    return panel.wait(settled, "numeric dialog position settled")


def drive_settings(controls, serial, endpoint, output, timeout, replacement=None, resize_actions=False):
    controls.open_settings()
    panel = SettingsControls(set(), timeout)
    try:
        wait = panel.wait
        wait(lambda: panel.screenshot().getpixel((200, 16)) == HEADER, "painted Settings window")
        panel.select_shortcut_tab()
        panel.screenshot().save(output / "shortcut-idle.png")

        click = partial(click_and_paint, panel, output)

        capture_shortcut(panel, serial, output, "RESET", "shortcut")
        click(ADD_SHORTCUT, (28, 188, 430, 218), "shortcut-added")
        click((50, 458), (22, 306, 550, 410), "shortcut-actions")
        divider = action_divider(panel)
        assigned_y = divider - 43
        assigned_row = (28, assigned_y - 12, 440, assigned_y + 12)
        available = (28, divider + 32, 440, divider + 60)
        before = panel.screenshot()
        panel.click(197, divider + 15)
        panel.replace_text(ACTION)
        wait(lambda: panel.changed_region(before, available), "managed action found by name")
        click((546, divider + 45), assigned_row, "shortcut-assigned")
        if resize_actions:
            resize_action_lists(panel, output, divider)
        assigned = panel.screenshot()
        click((474, assigned_y), (188, 185, 400, 310), "shortcut-configure")
        field_y = numeric_field_y(panel)
        panel.screenshot().save(output / "shortcut-numeric-field.png")
        panel.click(286, field_y)
        wait(lambda: panel.screenshot().getpixel((202, field_y)) == (37, 99, 235), "numeric field focused")
        panel.replace_text("5.25")
        panel.press("Escape")
        wait(
            lambda: panel.screenshot().getpixel((10, 117)) == (248, 248, 248),
            "numeric dialog closed",
        )
        value_bounds = (74, assigned_y - 10, 282, assigned_y + 10)
        wait(lambda: panel.changed_region(assigned, value_bounds), "configured value shown")
        panel.screenshot().save(output / "shortcut-configured.png")
        panel.click(474, assigned_y)
        field_y = numeric_field_y(panel)
        # The field displays 5.2, but applying a step must use the stored 5.25.
        field = (260, field_y - 8, 330, field_y + 8)
        click((377, field_y), field, "shortcut-value-stepped")
        panel.press("Escape")
        wait(lambda: panel.screenshot().getpixel((10, 117)) == (248, 248, 248), "numeric dialog close button")
        # A bound action cannot fire while its editor is active.
        os.write(serial.master, b"#RESET:0\n#RESET:1\n")
        set_mpv_property(endpoint, "time-pos", "6.5000")
        wait(lambda: query(endpoint, "time-pos") == 6.5, "paused position inside the original threshold")
        time.sleep(0.3)
        assert query(endpoint, "time-pos") == 6.5, "Normal dispatch continued in shortcut settings"
        if replacement:
            capture_shortcut(panel, serial, output, replacement, "replacement")
            click((474, divider - 83), (28, 188, 430, 218), "shortcut-replaced")
        panel.dismiss()
        wait(lambda: panel.find_window() is None, "Settings window closed")
    finally:
        if panel.find_window() is not None:
            panel.screenshot().save(output / "shortcut-settings-last.png")
        panel.display.close()


def connect(controls, endpoint, serial, failure_capture):
    wait = controls.wait
    wait(controls.painted, "native app has painted")
    wait(endpoint.exists, "real mpv IPC")
    controls.click(25, 99)
    wait(controls.connected, "connected real mpv")
    connect_serial(controls, serial, failure_capture)


def connect_serial(controls, serial, failure_capture):
    wait = controls.wait
    wait(controls.locate_strips, "painted playback layout")
    header = controls.output_y
    wait(lambda: serial.status(controls, header, False), "painted disconnected serial tab")
    button_y = header + 36

    def serial_button_painted():
        icon = controls.screenshot().crop((20, button_y - 8, 37, button_y + 8))
        return any(max(color) < 30 for _, color in icon.getcolors(400))

    wait(serial_button_painted, "painted serial connect button")
    start = serial.count()
    controls.click(25, button_y)
    try:
        wait(lambda: serial.status(controls, header, True), "serial tab Connected")
        wait(lambda: serial.count() > start, "opened native serial PTY")
    except AssertionError:
        controls.screenshot().save(failure_capture)
        raise


def set_assigned_action(controls, output, timeout, enabled):
    controls.open_settings()
    panel = SettingsControls(set(), timeout)
    try:
        panel.wait(lambda: panel.screenshot().getpixel((200, 16)) == HEADER, "painted Settings window")
        panel.select_shortcut_tab()
        panel.click(170, 203)
        panel.click(50, 458)
        assigned_y = action_divider(panel) - 43
        switch = (28, assigned_y - 10, 61, assigned_y + 10)

        def active():
            return panel.screenshot().crop(switch).getcolors(700)

        def colored():
            return any(color == HEADER for _, color in active())

        def painted():
            return colored() if not enabled else any(color == (189, 189, 189) for _, color in active())

        panel.wait(painted, "assigned action switch shows the persisted state")
        panel.click(44, assigned_y)
        panel.wait(lambda: colored() == enabled, "assigned action changed independently")
        panel.screenshot().save(output)
        panel.dismiss()
        panel.wait(lambda: panel.find_window() is None, "Settings window closed")
    finally:
        panel.display.close()


def press_button(serial, button):
    frame = f"#{button}:0\n#{button}:1\n#{button}:0\n".encode()
    assert os.write(serial.master, frame) == len(frame)


def press_reset(serial):
    press_button(serial, "RESET")


def activate_bound_action(wait, endpoint, capture, serial, button):
    start = serial.count()
    press_button(serial, button)
    set_mpv_property(endpoint, "time-pos", "6.7000")
    set_mpv_property(endpoint, "speed", "0.0100")
    set_mpv_property(endpoint, "pause", "no")

    def seek_sent():
        try:
            position = query(endpoint, "time-pos")
        except TimeoutError:
            return False
        assert position is None or position < 10, "The player reached the unchanged default threshold"
        return capture.has_seek(0)

    wait(seek_sent, "assigned C# action changed the real mpv reset threshold")
    set_mpv_property(endpoint, "pause", "yes")
    wait(lambda: serial.has_codes(start, {"L0": 3200}), "exact TCode after the plugin seek")


def wait_for_plugin(controls, screenshot):
    def plugin_running():
        band = controls.screenshot().crop((90, 80, 155, 410))
        return any(color == RUNNING for _, color in band.getcolors(band.width * band.height))

    controls.open_plugins()
    try:
        controls.wait(plugin_running, "author plugin launched")
    finally:
        controls.screenshot().save(screenshot)
    controls.press("Escape")
    controls.wait(lambda: not plugin_running(), "closed plugin manager")


def restart(args, stack, environment, endpoint, gui_endpoint, serial, script, button):
    gui_endpoint.unlink()
    capture = WireCapture(gui_endpoint, endpoint)
    stack.callback(capture.close)
    app = stack.enter_context(process([str(args.binary)], environment, args.output / "app-restarted.log"))
    controls = Controls(set(), args.timeout)
    stack.callback(controls.display.close)
    connect(controls, endpoint, serial, args.output / "serial-restart-connect-failure.png")
    wait = controls.wait
    wait_for_plugin(controls, args.output / "plugin-after-restart.png")
    controls.drop_files([script], 200, controls.axis_y + 36)
    set_mpv_property(endpoint, "time-pos", "6.5000")
    wait(lambda: query(endpoint, "time-pos") == 6.5, "plugin threshold reset on process restart")
    time.sleep(0.3)
    assert not capture.has_seek(0), "Loading shortcut settings invoked the action"
    press_button(serial, button)
    set_mpv_property(endpoint, "time-pos", "6.7000")
    set_mpv_property(endpoint, "speed", "0.1000")
    set_mpv_property(endpoint, "pause", "no")

    def disabled_action_stays_idle():
        assert not capture.has_seek(0), "The disabled action fired after restart"
        try:
            position = query(endpoint, "time-pos")
        except TimeoutError:
            return False
        return position is not None and 6.82 <= position < 9.0

    wait(disabled_action_stays_idle, "real mpv played beyond the saved threshold without a plugin seek")
    set_mpv_property(endpoint, "pause", "yes")
    set_assigned_action(controls, args.output / "shortcut-action-reenabled.png", args.timeout, enabled=True)
    activate_bound_action(wait, endpoint, capture, serial, button)
    controls.screenshot().save(args.output / "shortcut-after-restart.png")
    controls.close()
    wait(lambda: app.poll() is not None, "restarted desktop shutdown")
    assert app.returncode == 0
    wait(lambda: serial.closed_sessions == 2, "restarted serial connection joined on close")
    (args.output / "gui-restarted-wire.jsonl").write_bytes(capture.raw_bytes())


def exercise(args):
    assert hashlib.sha256(args.fixture.read_bytes()).hexdigest() == FIXTURE_HASH, "External plugin changed"
    with tempfile.TemporaryDirectory(prefix="rfp-shortcut-") as temporary, ExitStack() as stack:
        directory = Path(temporary)
        configuration = directory / "config"
        endpoint = directory / "mpv.sock"
        gui_endpoint = directory / "gui.sock"
        serial = SerialProbe(configuration, args.output, args.serial_max_bytes)
        stack.callback(serial.close)
        settings_path = configuration / "rustyfunplayer/settings.json"
        settings = json.loads(settings_path.read_text())
        settings.update(source_visible=True, mpv_endpoint=str(gui_endpoint), mpv_auto_start=False)
        settings["serial"]["visible"] = True
        settings["serial"]["dirty_only"] = False
        settings_path.write_text(json.dumps(settings))
        plugins = settings_path.parent / "Plugins"
        plugins.mkdir()
        (plugins / "SimplePlugin.cs").write_bytes(args.fixture.read_bytes())
        runtime = directory / "runtime"
        runtime.mkdir(mode=0o700)
        environment = dict(os.environ, XDG_RUNTIME_DIR=str(runtime), XDG_CONFIG_HOME=str(configuration))
        media = directory / "shortcut.y4m"
        frame = bytes([16]) * 256 + bytes([128]) * 128
        media.write_bytes(b"YUV4MPEG2 W16 H16 F10:1 Ip A1:1 C420jpeg\n" + (b"FRAME\n" + frame) * 300)
        script = directory / "manual.funscript"
        script.write_text(json.dumps({"actions": [{"at": 0, "pos": 20}, {"at": 30_000, "pos": 80}]}))
        stack.enter_context(process(["openbox", "--sm-disable"], environment, args.output / "openbox.log"))
        stack.enter_context(
            process(
                [
                    "mpv",
                    "--no-config",
                    "--idle=yes",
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
        controls = Controls(set(), args.timeout)
        stack.callback(controls.display.close)
        wait = controls.wait
        wait(controls.painted, "native app has painted")
        controls.screenshot().save(args.output / "main-window.png")
        connect(controls, endpoint, serial, args.output / "serial-connect-failure.png")
        wait_for_plugin(controls, args.output / "plugin-before-capture.png")
        controls.drop_files([script], 200, controls.axis_y + 36)
        button = "REBOUND" if args.replace else "RESET"
        drive_settings(
            controls,
            serial,
            endpoint,
            args.output,
            args.timeout,
            button if args.replace else None,
            args.resize_actions,
        )
        if args.replace:
            press_reset(serial)
            set_mpv_property(endpoint, "time-pos", "6.7")
            set_mpv_property(endpoint, "speed", "0.10")
            set_mpv_property(endpoint, "pause", "no")
            wait(lambda: 6.82 <= (query(endpoint, "time-pos") or 0.0) < 9.0, "replaced gesture has no action")
            assert not capture.has_seek(0)
            set_mpv_property(endpoint, "pause", "yes")
        activate_bound_action(wait, endpoint, capture, serial, button)
        set_assigned_action(
            controls, args.output / "shortcut-action-disabled.png", args.timeout, enabled=False
        )
        controls.close()
        wait(lambda: app.poll() is not None, "desktop shutdown")
        assert app.returncode == 0
        saved = json.loads(settings_path.read_text())["shortcuts"]["buttons"]
        assert len(saved) == 1 and saved[0]["button"] == button
        assert saved[0]["actions"] == [{"name": ACTION, "value": 6.25, "enabled": False}]
        wait(lambda: serial.closed_sessions == 1, "serial connection joined on close")
        (args.output / "shortcuts-saved.json").write_text(json.dumps(saved, indent=2) + "\n")
        (args.output / "gui-wire.jsonl").write_bytes(capture.raw_bytes())
        capture.close()
        restart(args, stack, environment, endpoint, gui_endpoint, serial, script, button)
        restored = json.loads(settings_path.read_text())["shortcuts"]["buttons"]
        assert restored[0]["actions"] == [{"name": ACTION, "value": 6.25, "enabled": True}]
        serial.save()
        replacement = " with native gesture replacement" if args.replace else ""
        print(
            "PASS native GPUI shortcut → serial button → unchanged C# action "
            f"→ mpv → TCode L0=3200{replacement}, including disabled state across restart"
        )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=lambda name: Path(name).resolve(), required=True)
    parser.add_argument("--fixture", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=30)
    parser.add_argument("--replace", action="store_true")
    parser.add_argument("--resize-actions", action="store_true")
    parser.add_argument("--serial-max-bytes", type=int, default=4_000_000)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    exercise(args)
