#!/usr/bin/env python3
"""Exercise native X11 window placement, resizing and stacking in General settings."""

import argparse
import json
import os
import tempfile
import time
from contextlib import ExitStack, contextmanager
from pathlib import Path

from smoke_orientation_x11 import toggle_mpv
from smoke_shortcut_x11 import SettingsControls, process
from smoke_x11 import Controls, wait_for_window_manager
from Xlib import X
from Xlib.protocol import event
from Xlib.XK import string_to_keysym


def origin(ui, window=None):
    translated = ui.root.translate_coords(ui.window if window is None else window, 0, 0)
    return translated.x, translated.y


def move(ui, x, y, window=None):
    flags = X.NorthWestGravity | (1 << 8) | (1 << 9) | (1 << 12)
    ui.root.send_event(
        event.ClientMessage(
            window=ui.window if window is None else window,
            client_type=ui.display.intern_atom("_NET_MOVERESIZE_WINDOW"),
            data=(32, [flags, x, y, 0, 0]),
        ),
        event_mask=X.SubstructureNotifyMask | X.SubstructureRedirectMask,
    )
    ui.display.sync()


def set_preference(ui, output, setting, enabled):
    ui.open_settings()
    panel = SettingsControls(set(), ui.wait.keywords["timeout"])
    try:
        panel.wait(
            lambda: panel.screenshot().getpixel((200, 16)) == (113, 135, 146),
            "Settings painted",
        )
        parent = panel.window.get_wm_transient_for()
        assert parent is not None and parent.id == ui.window.id
        panel.wait(panel.active, "Settings owns keyboard focus")
        panel.click(52, 52)
        x, y = {"location": (200, 135), "resize": (156, 117), "stacking": (122, 99)}[setting]

        def accent_pixels(bounds):
            colors = panel.screenshot().crop(bounds).getcolors()
            return sum(count for count, color in colors if color == (96, 125, 139))

        def checkbox_state():
            return accent_pixels((x - 4, y - 6, x + 6, y + 4)) >= 30

        panel.wait(
            lambda: accent_pixels((x - 8, y - 8, x + 8, y + 8)) >= 30 and checkbox_state() != enabled,
            "General checkbox visibly has its previous value",
        )
        panel.click(x, y)
        panel.wait(lambda: checkbox_state() == enabled, f"{setting} checkbox shows its state")
        panel.move(320, 150)
        state = "enabled" if enabled else "disabled"
        panel.screenshot().save(output / f"{setting}-{state}.png")
        panel.dismiss()
        panel.wait(lambda: panel.find_window() is None, "Settings closed")
    finally:
        if panel.find_window() is not None:
            panel.screenshot().save(output / "general-settings-last.png")
        panel.display.close()


def check_stacking(ui, expected_above):
    above = ui.display.intern_atom("_NET_WM_STATE_ABOVE")
    state = ui.display.intern_atom("_NET_WM_STATE")

    def property_matches():
        current = ui.window.get_full_property(state, X.AnyPropertyType)
        return (current is not None and above in current.value) == expected_above

    ui.wait(property_matches, "window manager applied the stacking preference")
    x, y = origin(ui)
    peer = ui.root.create_window(x + 15, y + 15, 140, 100, 0, X.CopyFromParent, X.InputOutput)
    try:
        peer.set_wm_name("Stacking probe")
        peer.map()
        ui.display.sync()
        stacking = ui.display.intern_atom("_NET_CLIENT_LIST_STACKING")

        def order():
            prop = ui.root.get_full_property(stacking, X.AnyPropertyType)
            if prop is not None and ui.window.id in prop.value and peer.id in prop.value:
                return list(prop.value)
            return None

        ui.wait(order, "window manager adopted the peer window")
        move(ui, x + 15, y + 15, peer)
        main = ui.window.get_geometry()
        other = peer.get_geometry()

        def overlaps():
            peer_x, peer_y = origin(ui, peer)
            return (
                x <= peer_x <= x + main.width - other.width and y <= peer_y <= y + main.height - other.height
            )

        ui.wait(overlaps, "actual peer client overlaps the main client")
        peer.configure(stack_mode=X.Above)
        ui.display.sync()
        ui.wait(
            lambda: (order().index(ui.window.id) > order().index(peer.id)) == expected_above,
            "actual X11 stacking agrees with the preference",
        )
    finally:
        peer.destroy()
        ui.display.sync()


def can_resize(ui):
    allowed = ui.window.get_full_property(
        ui.display.intern_atom("_NET_WM_ALLOWED_ACTIONS"), X.AnyPropertyType
    )
    return allowed is not None and ui.display.intern_atom("_NET_WM_ACTION_RESIZE") in allowed.value


def dimensions(ui):
    geometry = ui.window.get_geometry()
    return geometry.width, geometry.height


def drag_resize(ui, delta, enabled):
    width, height = dimensions(ui)
    x = width // 2
    y = height - 3
    ui.move(x, y)
    alt = string_to_keysym("Alt_L")
    # Openbox binds Alt + right-button drag to interactive resizing.
    ui.key(alt, True)
    ui.pointer_button(True, button=3)
    try:
        ui.move(x + 8, y + 8)
        time.sleep(0.08)
        ui.move(x, y + delta)
        if enabled:
            resize = ui.wait(
                lambda: _drag_size(ui, width, height + delta - 16, height + delta + 16),
                "window manager applies a bottom-edge drag",
            )
        else:
            deadline = time.monotonic() + 0.25
            while time.monotonic() < deadline:
                assert dimensions(ui) == (width, height), "window resized with the preference disabled"
                time.sleep(0.01)
            resize = dimensions(ui)
    finally:
        ui.pointer_button(False, button=3)
        ui.key(alt, False)
        ui.display.sync()
    return resize


def _drag_size(ui, expected_width, minimum_height, maximum_height):
    width, height = dimensions(ui)
    return (width, height) if width == expected_width and minimum_height <= height <= maximum_height else None


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-window-placement-") as temporary, ExitStack() as stack:
        directory = Path(temporary)
        configuration = directory / "config"
        settings_file = configuration / "rustyfunplayer/settings.json"
        environment = dict(os.environ, XDG_CONFIG_HOME=str(configuration))
        stack.enter_context(process(["openbox", "--sm-disable"], environment, args.output / "openbox.log"))
        wait_for_window_manager(args.timeout)

        @contextmanager
        def session(label):
            with process([str(args.binary)], environment, args.output / f"{label}.log") as app:
                ui = Controls(set(), args.timeout)
                try:
                    ui.wait(ui.painted, "compact window painted")
                    yield ui
                    ui.close()
                    ui.wait(lambda: app.poll() is not None, "normal close")
                    assert app.returncode == 0
                finally:
                    if not ui.closed:
                        ui.screenshot().save(args.output / f"{label}-last.png")
                    ui.display.close()

        with session("initial") as ui:
            initial = origin(ui)
            check_stacking(ui, False)
            ui.wait(lambda: not can_resize(ui), "window manager disables interactive resizing by default")
            default_size = drag_resize(ui, 72, False)
            set_preference(ui, args.output, "stacking", True)
            check_stacking(ui, True)
            set_preference(ui, args.output, "location", True)
            move(ui, 120, 155)
            ui.wait(lambda: origin(ui) != initial, "window manager moved the client")
            saved = origin(ui)
            assert abs(saved[0] - initial[0]) + abs(saved[1] - initial[1]) > 150
            set_preference(ui, args.output, "resize", True)
            ui.wait(lambda: can_resize(ui), "window manager enables resizing")
            resized = drag_resize(ui, 96, True)
            ui.window.configure(width=360)
            ui.display.sync()
            ui.wait(lambda: dimensions(ui) == (360, resized[1]), "window shrinks to a narrow layout")
            ui.window.configure(width=resized[0])
            ui.display.sync()
            ui.wait(lambda: dimensions(ui) == resized, "window widens to its earlier size")
            toggle_mpv(ui)
            ui.wait(ui.source_selected, "MPV was added while manual sizing is active")
            assert dimensions(ui) == resized
            toggle_mpv(ui)
            ui.wait(ui.source_hidden, "MPV was removed while manual sizing is active")
            assert dimensions(ui) == resized
        first_config = json.loads(settings_file.read_text())
        assert first_config["always_on_top"] is True
        assert first_config["allow_window_resize"] and first_config["window_height"] == resized[1]
        first = first_config["window_location"]
        assert first["remember"]
        assert first["origin"] == list(saved), (first, saved)

        with session("restored") as ui:
            ui.wait(lambda: origin(ui) == saved, "restored client position")
            ui.wait(lambda: dimensions(ui) == resized and can_resize(ui), "manual size restored")
            check_stacking(ui, True)
            set_preference(ui, args.output, "resize", False)
            ui.wait(
                lambda: dimensions(ui) == default_size and not can_resize(ui),
                "disabling resizing restores compact automatic height",
            )
            set_preference(ui, args.output, "stacking", False)
            check_stacking(ui, False)
            set_preference(ui, args.output, "location", False)
        second_config = json.loads(settings_file.read_text())
        assert second_config["always_on_top"] is False
        assert second_config["allow_window_resize"] is False and second_config["window_height"] is None
        second = second_config["window_location"]
        assert second == {"remember": False, "origin": None}

        with session("centered") as ui:
            ui.wait(lambda: origin(ui) == initial, "location disabled restores centering")
            check_stacking(ui, False)
        (args.output / "positions.json").write_text(
            json.dumps(
                {
                    "initial": initial,
                    "saved": saved,
                    "first_settings": first,
                    "disabled_settings": second,
                    "default_size": default_size,
                    "resized": resized,
                },
                indent=2,
            )
            + "\n"
        )
        print("PASS native X11 placement, stacking and manual resizing across normal restarts")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=60)
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)
    exercise(options)
