#!/usr/bin/env python3
"""Check the native Device Settings layout and preset rows on a 96 DPI X11 desktop."""

import argparse
import os
import shlex
import tempfile
import time
from contextlib import ExitStack
from pathlib import Path

from smoke_shortcut_x11 import HEADER, SettingsControls, process
from smoke_x11 import Controls, wait_for, wait_for_window_manager

SELECTED_TAB = (231, 235, 237)
CHECKBOX = (96, 125, 139)
AXES = ("L0", "L1", "L2", "R0", "R1", "R2", "V0", "V1", "A0", "A1", "A2")
FIRST_ROW = 331
ROW_HEIGHT = 33
BOTTOM_SPACE = 69  # Settings padding and the add-axis footer.


def ink(image, region, threshold):
    return sum(count for count, color in image.crop(region).getcolors(4096) if max(color) <= threshold)


def geometry(panel):
    bounds = panel.window.get_geometry()
    position = panel.root.translate_coords(panel.window, 0, 0)
    return position.x, position.y, bounds.width, bounds.height


def select(panel, x, expected):
    next_click = 0.0

    def painted():
        nonlocal next_click
        image = panel.screenshot()
        if image.getpixel((x - 30, 61)) == SELECTED_TAB:
            return image
        if time.monotonic() >= next_click:
            panel.click(x, 52)
            panel.move(min(485, expected[2] - 15), 25)
            next_click = time.monotonic() + 0.2
        return None

    image = panel.wait(painted, f"selected Settings tab at x={x}")
    assert geometry(panel) == expected, "tab switch changed Settings geometry"
    return image


def checkbox_fill(image, top):
    box = image.crop((image.width - 130, top + 7, image.width - 111, top + 27))
    return sum(count for count, color in box.getcolors() if color == CHECKBOX)


def presets_painted(image):
    # The second menu option paints over the empty margin between the cards.
    return ink(image, (132, 229, 246, 241), 120) > 45


def open_presets(panel):
    panel.click(panel.window.get_geometry().width - 155, 177)

    def painted():
        image = panel.screenshot()
        return image if presets_painted(image) else None

    return panel.wait(painted, "both preset options paint")


def check_row(image, top, name, enabled):
    # Sample the painted text in each column, away from separators and the remove icon.
    for left, right, column in (
        (30, 65, "Name"),
        (97, 218, "Friendly name"),
        (227, 362, "Funscript names"),
        (image.width - 202, image.width - 173, "Default value"),
    ):
        assert ink(image, (left, top + 6, right, top + 26), 205) > 4, f"{name}: blank {column}"
    accent = checkbox_fill(image, top)
    assert accent > 20, f"{name}: missing checkbox"
    assert (accent > 80) == enabled, f"{name}: unexpected enabled state ({accent} accent pixels)"


def exercise(args, temporary, stack):
    env = os.environ.copy()
    for kind in ("CONFIG", "RUNTIME", "STATE", "DATA", "CACHE"):
        home = temporary / kind.lower()
        home.mkdir(mode=0o700)
        env[f"XDG_{kind}_HOME"] = str(home)
    ready = temporary / "openbox-ready"
    command = ["openbox", "--sm-disable", "--startup", shlex.join(["touch", str(ready)])]
    stack.enter_context(process(command, env, args.output / "openbox.log"))
    wait_for_window_manager(args.timeout)
    wait_for(ready.is_file, "Openbox startup command", timeout=args.timeout)
    app = stack.enter_context(process([args.binary], env, args.output / "app.log"))
    owner = Controls(set(), args.timeout)
    stack.callback(owner.display.close)
    owner.wait(owner.painted, "main window paint")
    owner.open_settings()
    panel = SettingsControls(set(), args.timeout)
    stack.callback(panel.display.close)
    panel.wait(lambda: panel.screenshot().getpixel((200, 16)) == HEADER, "Settings paint")
    initial = geometry(panel)
    width, height = initial[2:]
    select(panel, 50, initial)
    default = select(panel, 150, initial)
    default.save(args.output / "settings-device.png")

    # The original's two warnings and precision each have their own card.
    assert ink(default, (114, 98, 555, 133), 110) > 300, "restart warning missing"
    assert ink(default, (114, 202, 470, 226), 110) > 130, "clone warning missing"
    assert ink(default, (30, 251, 142, 273), 140) > 60, "precision label missing"
    assert ink(default, (180, 250, 204, 273), 205) > 4, "locked precision value missing"
    assert ink(default, (124, 164, 280, 188), 110) > 100, "preset label missing"
    for index, action in enumerate(("Clone", "Import", "Export", "Rename", "Remove")):
        middle = width - 128 + 24 * index
        icon = default.crop((middle - 9, 167, middle + 9, 187))
        assert sum(count for count, color in icon.getcolors() if min(color) < 224) > 8, action

    # Rows outside the current viewport remain reachable by scrolling.
    visible_rows = (height - BOTTOM_SPACE - FIRST_ROW) // ROW_HEIGHT
    for index, name in enumerate(AXES[:visible_rows]):
        check_row(default, FIRST_ROW + index * ROW_HEIGHT, name, index < 6)
    panel.click(width - 121, FIRST_ROW + 16)
    panel.wait(lambda: checkbox_fill(panel.screenshot(), FIRST_ROW) <= 80, "L0 can be unchecked")
    panel.click(width - 121, FIRST_ROW + 16)
    panel.wait(lambda: checkbox_fill(panel.screenshot(), FIRST_ROW) > 80, "L0 can be restored")
    panel.move(300, FIRST_ROW + 30)
    for _ in AXES:
        panel.pointer_button(True, 5)
        panel.pointer_button(False, 5)
    last_row = height - BOTTOM_SPACE - ROW_HEIGHT
    scrolled = panel.wait(
        lambda: (
            image
            if (image := panel.screenshot()).crop((30, last_row, 210, last_row + 28))
            != default.crop((30, last_row, 210, last_row + 28))
            else None
        ),
        "axis list scrolls with the native wheel",
    )
    check_row(scrolled, last_row, "A2", False)
    scrolled.save(args.output / "settings-device-scrolled.png")

    # Open the preset menu using the right edge of the full-width trigger.
    open_presets(panel).save(args.output / "settings-device-presets.png")
    precision_value = (185, 250, 204, 271)
    original_value = default.crop(precision_value)

    def choose_preset(y, name, changed):
        panel.click(187, y)

        def painted():
            image = panel.screenshot()
            value_changed = image.crop(precision_value) != original_value
            return image if not presets_painted(image) and value_changed == changed else None

        return panel.wait(painted, f"{name} selected and its precision painted")

    choose_preset(210, "TCode-0.2", True).save(args.output / "settings-device-tcode-0.2.png")
    open_presets(panel)
    choose_preset(234, "TCode-0.3", False)

    select(panel, 250, initial)
    select(panel, 350, initial)
    panel.click(70, 143)
    panel.move(312, 104)
    panel.wait(lambda: panel.screenshot().getpixel((70, 162)) == HEADER, "XInput is selected")
    assert geometry(panel) == initial, "Input subtab changed Settings geometry"
    select(panel, 450, initial)
    select(panel, 150, initial)

    panel.window.configure(height=height + 64)
    panel.display.sync()
    panel.wait(lambda: geometry(panel)[3] == height + 64, "Settings can grow")
    enlarged = geometry(panel)
    select(panel, 450, enlarged)
    select(panel, 150, enlarged)
    panel.dismiss()
    panel.wait(lambda: panel.find_window() is None, "Settings closes")
    owner.open_settings()
    reopened = SettingsControls(set(), args.timeout)
    stack.callback(reopened.display.close)
    reopened.wait(lambda: reopened.screenshot().size == (width, height), "Device reopens at the shared size")
    reopened.window.configure(width=430, height=275)
    reopened.display.sync()
    reopened.wait(lambda: geometry(reopened)[2:] == (430, 275), "Settings can shrink")
    reduced = geometry(reopened)
    select(reopened, 387, reduced)
    reopened.move(10, 160)
    for _ in range(12):
        reopened.pointer_button(True, 5)
        reopened.pointer_button(False, 5)
    reopened.wait(
        lambda: reopened.screenshot().getpixel((24, 235)) == SELECTED_TAB,
        "Shortcut details scroll into view in the smaller window",
    )
    assert geometry(reopened) == reduced, "scrolling changed Settings geometry"
    reopened.dismiss()
    owner.close()
    assert app.wait(timeout=args.timeout) == 0


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=30)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="rfp-device-settings-") as temporary, ExitStack() as stack:
        exercise(args, Path(temporary), stack)
    print("PASS native Device Settings geometry, preset selector, visible axis states and scrolling")
