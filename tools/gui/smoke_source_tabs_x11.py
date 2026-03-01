#!/usr/bin/env python3
"""Exercise native source tab insertion, close selection, overflow, and restart."""

import argparse
import json
import os
import tempfile
from contextlib import suppress
from pathlib import Path

from smoke_shortcut_x11 import process
from smoke_x11 import Controls, wait_for_window_manager
from Xlib.error import BadMatch

HEIGHT = 790
UNDERLINE = (113, 135, 146)


def select_membership(ui, row):
    before = ui.screenshot()
    ui.click(535, 61)
    ui.move(320, 197)
    ui.wait(
        lambda: ui.changed_region(before, (490, 90, 584, 338)),
        "source membership menu paints",
    )
    menu = ui.screenshot()
    for _ in range(row + 1):
        ui.press("Down")
    ui.press("Return")
    ui.wait(
        lambda: ui.changed_region(menu, (490, 300, 584, 338)),
        f"source membership menu closes after row {row}",
    )


def selected_at(ui, index):
    ui.wait(
        lambda: ui.screenshot().getpixel((35 + 95 * index, 78)) == UNDERLINE,
        f"source tab {index} is active",
    )


def active_center(ui):
    image = ui.screenshot()
    pixels = [column for column in range(20, 520) if image.getpixel((column, 78)) == UNDERLINE]
    if len(pixels) >= 40:
        return (pixels[0] + pixels[-1]) // 2


def fit(ui):
    ui.wait(ui.painted, "main paints")
    ui.window.configure(x=40, y=36, height=HEIGHT)
    ui.display.sync()

    def ready():
        if ui.window.get_geometry().height == HEIGHT:
            with suppress(BadMatch):
                return ui.screenshot()
        return None

    ui.wait(ready, "source menu fits inside the root")


def scenario(args):
    with tempfile.TemporaryDirectory(prefix="rfp-source-tabs-") as temporary:
        root = Path(temporary)
        profile = root / "config/rustyfunplayer/settings.json"
        profile.parent.mkdir(parents=True)
        profile.write_text(
            json.dumps(
                {
                    "source_expanded": True,
                    "allow_window_resize": True,
                    "selected_source": "internal",
                    "internal": {"visible": True},
                }
            )
        )
        environment = dict(
            os.environ, XDG_CONFIG_HOME=str(root / "config"), XDG_STATE_HOME=str(root / "state")
        )
        with process(["openbox", "--sm-disable"], environment, args.output / "openbox.log"):
            wait_for_window_manager(args.timeout)
            with process([str(args.binary)], environment, args.output / "first.log") as app:
                ui = Controls(set(), args.timeout)
                try:
                    fit(ui)
                    selected_at(ui, 0)
                    select_membership(ui, 0)  # MPV after Internal
                    selected_at(ui, 1)
                    select_membership(ui, 1)  # OFS after MPV
                    selected_at(ui, 2)
                    select_membership(ui, 1)  # Remove active OFS, taking the tab on its left
                    selected_at(ui, 1)
                    select_membership(ui, 1)
                    selected_at(ui, 2)
                    select_membership(ui, 0)  # Remove inactive middle MPV
                    selected_at(ui, 1)
                    select_membership(ui, 0)  # MPV returns on the far right
                    selected_at(ui, 2)
                    ui.screenshot().save(args.output / "creation-order.png")
                    ui.close()
                    ui.wait(lambda: app.poll() is not None, "window closes")
                    assert app.returncode == 0
                finally:
                    ui.display.close()
            assert json.loads(profile.read_text())["selected_source"] == "mpv"
            with process([str(args.binary)], environment, args.output / "restart.log") as app:
                ui = Controls(set(), args.timeout)
                try:
                    fit(ui)
                    selected_at(ui, 0)  # Restart sorts restored membership in available-source order.
                    ui.screenshot().save(args.output / "restored-order.png")
                    for row in (2, 3, 5, 6):  # VLC, Whirligig, Emby, Jellyfin
                        select_membership(ui, row)
                    center = ui.wait(lambda: active_center(ui), "appended overflow tab remains visible")
                    assert center > 380, center
                    ui.screenshot().save(args.output / "overflow-right.png")
                    ui.click(center - 95, 55)
                    ui.wait(
                        lambda: (left := active_center(ui)) and abs(left - (center - 95)) < 20,
                        "click focuses the penultimate source tab",
                    )
                    ui.press("Home")
                    selected_at(ui, 0)
                    ui.press("End")
                    center = ui.wait(
                        lambda: center if (center := active_center(ui)) and center > 380 else None,
                        "End reveals the rightmost source tab",
                    )
                    select_membership(ui, 6)  # The add/remove control stays reachable while scrolled.
                    ui.close()
                    ui.wait(lambda: app.poll() is not None, "window closes")
                    assert app.returncode == 0
                finally:
                    ui.display.close()
            saved = json.loads(profile.read_text())
            assert saved["selected_source"] == "whirligig"
            assert not saved["emby"]["visible"]
    print("PASS source insertion, selected neighbor, one-row overflow, navigation and restart")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=65)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    scenario(args)
