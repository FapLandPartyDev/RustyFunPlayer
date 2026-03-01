#!/usr/bin/env python3
"""Edit a native Custom Curve shortcut and verify its exact live Serial targets."""

import argparse
import json
import math
import os
import tempfile
from contextlib import ExitStack
from pathlib import Path

from mpv import execute
from serial_probe import SerialProbe
from smoke_axis_bypass_set_x11 import chain
from smoke_axis_script_shortcuts_x11 import HIGH, LOW, expect
from smoke_shortcut_x11 import (
    HEADER,
    SettingsControls,
    action_divider,
    click_and_paint,
    connect,
    press_button,
    process,
)
from smoke_smart_limit_shortcut_x11 import double_click
from smoke_sync_x11 import REASONS, SEEK, wait_for_sync_to_settle
from smoke_vlc_x11 import create_media
from smoke_x11 import Controls, media_ready, wait_for_window_manager

PROVIDER = "MotionProvider::Custom Curve::"
ACTION = PROVIDER + "Points::Set"
OTHER_AXES = ("L0", "L1", "L2", "R0", "R1", "R2")
GRAPH_COLOR = (248, 248, 248)


def graph_bounds(panel):
    image = panel.screenshot()
    rows = [
        y
        for y in range(124, 375)
        if sum(image.getpixel((x, y)) == GRAPH_COLOR for x in range(146, 444)) >= 110
    ]
    if len(rows) >= 145 and rows[-1] - rows[0] == 149:
        return rows[0]


def configure(ui, output):
    ui.open_settings()
    panel = SettingsControls(set(), ui.wait.keywords["timeout"])
    try:
        panel.wait(lambda: panel.screenshot().getpixel((200, 16)) == HEADER, "Settings paints")
        panel.wait(panel.active, "Settings becomes active")
        panel.select_shortcut_tab()
        panel.select_binding(0, output, "curve-binding")
        click_and_paint(panel, output, (58, 457), (25, 300, 550, 410), "curve-actions")
        panel.click(474, action_divider(panel) - 43)
        top = panel.wait(lambda: graph_bounds(panel), "300 by 150 Custom Curve graph")
        panel.screenshot().save(output / "curve-default.png")
        click_and_paint(
            panel, output, (439, top - 50), (283, top - 31, 440, top + 50), "interpolation-options"
        )
        click_and_paint(panel, output, (319, top + 53), (265, top - 59, 435, top - 40), "step-selected")

        before = panel.screenshot()
        panel.click(327, top - 20)
        panel.replace_text("2")
        panel.press("Return")
        panel.wait(
            lambda: panel.changed_region(before, (210, top + 68, 230, top + 82)),
            "duration redraw moves the default handle",
        )
        before = panel.screenshot()

        middle = (220, top + 75)
        low = (190, top + 120)
        high = (355, top + 30)
        panel.move(*middle)
        panel.pointer_button(True)
        try:
            panel.move(*low)
            panel.wait(
                lambda: panel.changed_region(before, (150, top + 79, 426, top + 130)),
                "the first point drags within the graph",
            )
        finally:
            panel.pointer_button(False)
        old = panel.screenshot()
        double_click(panel, high)
        panel.move(437, top + 126)
        panel.wait(
            lambda: panel.changed_region(old, (337, top + 19, 425, top + 40)),
            "the second point enters the graph",
        )
        click_and_paint(panel, output, (439, top - 74), (275, top - 52, 431, top + 40), "target-options")
        click_and_paint(panel, output, (305, top + 26), (224, top - 83, 432, top - 64), "r0-selected")
        panel.screenshot().save(output / "curve-configured.png")
        panel.press("Escape")
        panel.wait(lambda: graph_bounds(panel) is None, "shortcut dialog closes")
        panel.dismiss()
        panel.wait(lambda: panel.find_window() is None, "Settings closes")
    finally:
        if panel.find_window() is not None:
            panel.screenshot().save(output / "settings-last.png")
        panel.display.close()


def stage_settings(settings, endpoint):
    motion = {axis: {"auto_home_enabled": False} for axis in OTHER_AXES}
    motion["R0"].update(
        provider={
            "name": "Custom Curve",
            "blend": 1,
            "fill_gaps": False,
            "minimum_gap": 0.0,
            "match_speed": False,
            "when_paused": True,
            "without_script": True,
            "input": None,
        },
        provider_configuration={
            "curve_shape": {"duration": 10.0, "sync_on_end": False, "looping": False},
        },
        curve_points=[{"position": 0.0, "value": 0.2}],
    )
    settings.update(
        source_visible=True,
        mpv_endpoint=str(endpoint),
        mpv_auto_start=False,
        auto_skip={"enabled": False},
        motion=motion,
        sync={"duration": 0.50, "ignored_reasons": [*REASONS, SEEK]},
        shortcuts={
            "buttons": [
                chain(
                    "CURVE",
                    (ACTION, None),
                    (PROVIDER + "Reset", {"axis": "R0", "enabled": False}),
                )
            ],
        },
    )
    settings["serial"].update(visible=True, dirty_only=False)


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-curve-shortcut-") as directory, ExitStack() as stack:
        root = Path(directory)
        config = root / "config"
        runtime = root / "runtime"
        runtime.mkdir(mode=0o700)
        media = create_media(root, "native curve shortcut.wav")
        media.with_suffix(".surge.funscript").write_bytes(media.with_suffix(".funscript").read_bytes())
        serial = SerialProbe(config, args.output)
        stack.callback(serial.close)
        endpoint = root / "mpv.sock"
        settings_path = config / "rustyfunplayer/settings.json"
        settings = json.loads(settings_path.read_text())
        stage_settings(settings, endpoint)
        settings_path.write_text(json.dumps(settings))
        env = dict(
            os.environ,
            XDG_CONFIG_HOME=str(config),
            XDG_STATE_HOME=str(root / "state"),
            XDG_RUNTIME_DIR=str(runtime),
        )
        stack.enter_context(process(["openbox", "--sm-disable"], env, args.output / "openbox.log"))
        wait_for_window_manager(args.timeout)
        stack.enter_context(
            process(
                [
                    "mpv",
                    "--no-config",
                    "--ao=null",
                    "--vo=null",
                    "--pause",
                    f"--input-ipc-server={endpoint}",
                    str(media),
                ],
                env,
                args.output / "mpv.log",
            )
        )
        for stage in ("configure", "restart"):
            with process([args.binary], env, args.output / f"{stage}.log") as app:
                ui = Controls(set(), args.timeout)
                try:
                    ui.wait(lambda: media_ready(endpoint), "paused real mpv")
                    execute(endpoint, ["set_property", "time-pos", "5.0000"])
                    start = serial.count()
                    connect(ui, endpoint, serial, args.output / "serial-connect-failure.png")
                    expect(ui, serial, start, LOW, LOW, "independent scripts begin at baseline")
                    wait_for_sync_to_settle(ui)
                    start = serial.count()
                    if stage == "configure":
                        configure(ui, args.output)
                        assert set(serial.stroke_codes(start, "R0")) == {LOW}, (
                            "editing a draft changed live motion"
                        )
                        start = serial.count()
                        press_button(serial, "CURVE")
                    ui.wait(
                        lambda start=start: serial.has_codes(start, {"L0": LOW, "L1": LOW, "R0": HIGH}),
                        "applied curve reaches its exact high plateau without changing other axes",
                    )
                    ui.close()
                    ui.wait(lambda: app.poll() is not None, "normal shutdown")
                    assert app.returncode == 0
                    check_settings(json.loads(settings_path.read_text()), args.output / f"{stage}-curve.json")
                finally:
                    if not ui.closed:
                        ui.screenshot().save(args.output / f"{stage}-last.png")
                    ui.display.close()
                    serial.save()
    print("PASS native Custom Curve draft, exact scoped motion, and restart")


def check_settings(saved, output):
    draft = saved["shortcuts"]["buttons"][0]["actions"][0]["value"]
    assert draft["axis"] == "R0"
    assert draft["duration"] == 2.0
    assert draft["interpolation"] == "step"
    points = draft["points"]
    assert len(points) == 2
    for point, (position, value) in zip(points, ((0.3, 0.2), (1.4, 0.8)), strict=True):
        assert math.isclose(point["position"], position, abs_tol=0.015), points
        assert math.isclose(point["value"], value, abs_tol=0.007), points
    live = saved["motion"]["R0"]
    assert live["curve_points"] == points
    assert live["provider_configuration"]["curve_shape"] == {
        "interpolation": "step",
        "duration": 2.0,
        "looping": False,
        "sync_on_end": False,
    }
    output.write_text(json.dumps(draft, indent=2))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=45)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    exercise(args)
