#!/usr/bin/env python3
"""Exercise General's error display modes through malformed script drops."""

import argparse
import errno
import json
import os
import tempfile
import time
from contextlib import ExitStack, contextmanager
from pathlib import Path

from smoke_shortcut_x11 import HEADER, SettingsControls, process
from smoke_x11 import Controls, wait_for_window_manager
from Xlib import X, Xutil
from Xlib.protocol import event


def snackbar_right(image):
    y = image.height - 5
    left, right = 20, image.width - 20
    visible = [x for x in range(left, right) if image.getpixel((x, y)) == (50, 50, 50)]
    return max(visible) if len(visible) > 60 else None


def error_dialog(image):
    details = image.crop((51, 145, 548, 205))
    ink = sum(count for count, color in details.getcolors(4096) if max(color) < 110)
    return max(image.getpixel((4, 175))) < 242 and ink > 60 and snackbar_right(image) is None


def select_mode(ui, output, mode):
    before = ui.screenshot()
    ui.move(before.width - 77, 16)
    ui.wait(lambda: ui.changed_region(before, (465, 34, 600, 72)), "Settings tooltip is visible")
    ui.open_settings()
    panel = SettingsControls(set(), ui.wait.keywords["timeout"])
    try:
        panel.wait(lambda: panel.screenshot().getpixel((200, 16)) == HEADER, "Settings paints")
        panel.click(52, 52)
        panel.wait(
            lambda: (
                sum(
                    count
                    for count, color in panel.screenshot().crop((113, 89, 132, 108)).getcolors()
                    if color == (96, 125, 139)
                )
                >= 30
            ),
            "General checkboxes paint",
        )
        panel.move(300, 156)
        before = panel.screenshot()
        panel.click(160, 180)
        panel.wait(lambda: panel.popup_changed(before), "error modes paint")
        panel.screenshot().save(output / f"{mode}-menu.png")
        for _ in range(("none", "dialog", "snackbar").index(mode) + 1):
            panel.press("Down")
        panel.press("Return")
        panel.wait(lambda: not panel.popup_changed(before), "error mode was selected")
        panel.screenshot().save(output / f"{mode}-setting.png")
        panel.dismiss()
        panel.wait(lambda: panel.find_window() is None, "Settings closes")
    finally:
        if panel.find_window() is not None:
            panel.screenshot().save(output / "last-settings.png")
        panel.display.close()


def drop(ui, script):
    ui.wait(ui.locate_strips, "script axis is available")
    ui.drop_files([script], 33, ui.axis_y)
    ui.move(315, 65)


def pending_script_read(ui, path, x):
    def open_when_reading():
        try:
            return os.open(path, os.O_WRONLY | os.O_NONBLOCK)
        except OSError as error:
            if error.errno != errno.ENXIO:
                raise
            return None

    os.mkfifo(path)
    ui.wait(ui.locate_strips, "script axis is available")
    ui.drop_files([path], x, ui.axis_y)
    return os.fdopen(ui.wait(open_when_reading, "script read is pending"), "wb")


def check_snackbar_queue(ui, root, output):
    first = root / "first-notification.funscript"
    repeated = root / "repeated-notification.funscript"
    first.write_text("{first-notification")

    def signature():
        image = ui.screenshot()
        if not snackbar_right(image):
            return None
        return image.crop((20, image.height - 34, 495, image.height - 9)).tobytes()

    with ExitStack() as stack:
        writers = []
        for x in (79, 125):
            writers.append(stack.enter_context(pending_script_read(ui, repeated, x)))
            # Each pending reader keeps its own inode. Their identical path
            # and invalid contents still produce identical error messages.
            repeated.unlink()
        drop(ui, first)
        first_text = ui.wait(signature, "first queued notification is painted")
        visible_at = time.monotonic()
        y = ui.window.get_geometry().height - 22
        ui.move(100, y)
        pointer = ui.window.query_pointer()
        assert (pointer.win_x, pointer.win_y) == (100, y)
        assert time.monotonic() - visible_at < 2.0, "pointer did not enter before the fixture deadline"
        ui.screenshot().save(output / "queue-first.png")
        for writer in writers:
            writer.write(b"{repeated-notification")
            writer.close()
        time.sleep(5.4)
        assert signature() == first_text, "queued errors displaced a hovered notification"
        ui.screenshot().save(output / "queue-hovered.png")
    ui.move(315, 65)
    left_at = time.monotonic()
    ui.wait(lambda: (text := signature()) is not None and text != first_text, "next queued error appears")
    assert time.monotonic() - left_at >= 1.8, "notification left without its hover grace"
    next_at = time.monotonic()
    ui.screenshot().save(output / "queue-next.png")
    ui.wait(lambda: not signature(), "both copies of the queued error expire")
    assert time.monotonic() - next_at >= 9.5, "a queued duplicate was discarded"


def check_suppressed(ui, script):
    drop(ui, script)
    deadline = time.monotonic() + 1.0
    while time.monotonic() < deadline:
        image = ui.screenshot()
        assert not snackbar_right(image) and not error_dialog(image)
        time.sleep(0.03)


def check_minimized_queue(ui, root, output):
    first = root / "visible-before-minimize.funscript"
    queued = root / "queued-while-minimizing.funscript"
    first.write_text("{first")

    def window_state(state):
        return (current := ui.window.get_wm_state()) is not None and current["state"] == state

    with pending_script_read(ui, queued, 79) as writer:
        drop(ui, first)
        ui.wait(lambda: snackbar_right(ui.screenshot()), "first error shows before minimizing")
        ui.screenshot().save(output / "before-minimize.png")
        ui.root.send_event(
            event.ClientMessage(
                window=ui.window,
                client_type=ui.display.intern_atom("WM_CHANGE_STATE"),
                data=(32, [Xutil.IconicState, 0, 0, 0, 0]),
            ),
            event_mask=X.SubstructureRedirectMask | X.SubstructureNotifyMask,
        )
        ui.display.sync()
        ui.wait(lambda: window_state(Xutil.IconicState), "window is minimized")
        writer.write(b"{queued")
    time.sleep(11.0)
    ui.window.map()
    ui.root.send_event(
        event.ClientMessage(
            window=ui.window,
            client_type=ui.display.intern_atom("_NET_ACTIVE_WINDOW"),
            data=(32, [1, X.CurrentTime, 0, 0, 0]),
        ),
        event_mask=X.SubstructureRedirectMask | X.SubstructureNotifyMask,
    )
    ui.display.sync()
    ui.wait(lambda: window_state(Xutil.NormalState) and ui.active(), "window is restored and active")
    right = ui.wait(lambda: snackbar_right(ui.screenshot()), "queued error shows after restoration")
    ui.screenshot().save(output / "after-restoration.png")
    ui.click(right - 24, ui.window.get_geometry().height - 22)
    ui.wait(lambda: error_dialog(ui.screenshot()), "restored notification opens its details")
    ui.screenshot().save(output / "restored-details.png")
    ui.press("Escape")
    ui.wait(lambda: not error_dialog(ui.screenshot()), "restored details close")


def check_details_replacement(ui, root, output, workspace):
    def settled_details(previous=None):
        signature = None
        stable_since = time.monotonic()

        def read():
            nonlocal signature, stable_since
            image = ui.screenshot()
            current = image.crop((60, 165, 540, 197)).tobytes()
            if not error_dialog(image) or current == previous:
                signature = None
                return None
            if signature != current:
                signature = current
                stable_since = time.monotonic()
            elif time.monotonic() - stable_since >= 0.25:
                return image
            return None

        return read

    with ExitStack() as stack:
        writers = []
        for name, axis in (("first-error", 33), ("second-longer-error", 79)):
            path = root / f"{name}.funscript"
            writers.append(stack.enter_context(pending_script_read(ui, path, axis)))
        ui.move(315, 65)
        writers[0].write(b"{first-error")
        writers[0].close()
        before = ui.wait(settled_details(), "first pending error has settled")
        before.save(output / "overlapping-first.png")
        writers[1].write(b"{second-longer-error")
        writers[1].close()
        after = ui.wait(
            settled_details(before.crop((60, 165, 540, 197)).tobytes()),
            "second pending error updates and settles",
        )
        after.save(output / "overlapping-second.png")
        ui.press("Escape")
        ui.wait(lambda: ui.screenshot().tobytes() == workspace, "overlapping errors require one dismissal")


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-error-display-") as temporary, ExitStack() as stack:
        root = Path(temporary)
        config = root / "configuration"
        settings = config / "rustyfunplayer/settings.json"
        script = root / "malformed.funscript"
        script.write_text("{malformed")
        environment = dict(os.environ, XDG_CONFIG_HOME=str(config))
        stack.enter_context(process(["openbox", "--sm-disable"], environment, args.output / "openbox.log"))
        wait_for_window_manager(args.timeout)

        @contextmanager
        def session(label):
            with process([str(args.binary)], environment, args.output / f"{label}.log") as app:
                ui = Controls(set(), args.timeout)
                try:
                    ui.wait(ui.painted, "main window paints")
                    yield ui
                    ui.close()
                    ui.wait(lambda: app.poll() is not None, "normal exit")
                    assert app.returncode == 0
                finally:
                    if not ui.closed:
                        ui.screenshot().save(args.output / f"{label}-last.png")
                    ui.display.close()

        with session("snackbar") as ui:
            ui.move(315, 65)
            workspace = ui.screenshot().tobytes()
            started = time.monotonic()
            drop(ui, script)
            ui.wait(lambda: snackbar_right(ui.screenshot()), "error appears in a snackbar by default")
            ui.screenshot().save(args.output / "snackbar.png")
            ui.wait(lambda: not snackbar_right(ui.screenshot()), "snackbar expires")
            assert time.monotonic() - started >= 4.5
            check_snackbar_queue(ui, root, args.output)
            check_minimized_queue(ui, root, args.output)

            drop(ui, script)
            right = ui.wait(lambda: snackbar_right(ui.screenshot()), "a second snackbar appears")
            ui.click(right - 24, ui.window.get_geometry().height - 22)
            ui.wait(lambda: error_dialog(ui.screenshot()), "Show opens error details")
            ui.screenshot().save(args.output / "snackbar-details.png")
            ui.press("Escape")
            ui.move(315, 65)
            ui.wait(lambda: ui.screenshot().tobytes() == workspace, "one dismissal returns to the workspace")
            select_mode(ui, args.output, "dialog")
        assert json.loads(settings.read_text())["error_display"] == "dialog"

        with session("dialog") as ui:
            ui.move(315, 65)
            workspace = ui.screenshot().tobytes()
            drop(ui, script)
            ui.wait(lambda: error_dialog(ui.screenshot()), "saved dialog mode opens directly")
            ui.screenshot().save(args.output / "dialog.png")
            ui.press("Escape")
            ui.move(315, 65)
            ui.wait(lambda: ui.screenshot().tobytes() == workspace, "direct dialog closes")
            check_details_replacement(ui, root, args.output, workspace)
            select_mode(ui, args.output, "none")
            check_suppressed(ui, script)
        assert json.loads(settings.read_text())["error_display"] == "none"

        with session("none") as ui:
            check_suppressed(ui, script)
            ui.screenshot().save(args.output / "none.png")
        print("PASS native Snackbar, Show details, Dialog and None through script errors and restart")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=60)
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)
    exercise(options)
