#!/usr/bin/env python3
"""Exercise per-axis heatmap display and persistence against real mpv."""

import argparse
import json
import os
import tempfile
from contextlib import ExitStack
from pathlib import Path

from mpv import WireCapture, execute, query
from smoke_shortcut_x11 import process
from smoke_x11 import Controls, media_ready

CHAPTER = (217, 68, 82)
PEAK = (245, 62, 46)


def marker_top(controls):
    image = controls.screenshot()
    return next((y for y in range(205, min(445, image.height)) if image.getpixel((160, y)) == CHAPTER), None)


def heated(controls):
    band = controls.screenshot().crop((11, 180, 100, 215))
    return any(color == PEAK for _, color in band.getcolors(band.width * band.height))


def quality_slider_y(controls):
    image = controls.screenshot()
    return next(
        (
            y
            for y in range(245, min(402, image.height))
            if sum(image.getpixel((x, y)) == (113, 135, 146) for x in range(220, 250)) >= 25
        ),
        None,
    )


def menu_visible(controls):
    return quality_slider_y(controls) is not None


def menu_body(controls):
    slider_y = controls.wait(lambda: quality_slider_y(controls), "quality slider painted")
    return controls.screenshot().crop((174, 195, 384, slider_y - 10)).tobytes()


def open_menu(controls):
    controls.move(165, 192)
    controls.pointer_button(True, button=3)
    controls.pointer_button(False, button=3)
    controls.wait(lambda: menu_visible(controls), "painted heatmap context menu")


def select_menu(controls, index):
    open_menu(controls)
    for _ in range(index + 1):
        controls.press("Down")
    controls.press("Return")
    controls.wait(lambda: not menu_visible(controls), "selected heatmap option applied")


def dismiss_menu(controls):
    controls.click(455, 346)
    controls.wait(lambda: not menu_visible(controls), "closed heatmap menu")


def hover_chart(controls, x, y):
    chart = (x - 99, y - 94, x + 99, y - 46)
    controls.move(x, y)

    def painted():
        # The lower edge must also move. Most of a previously painted chart
        # can overlap the new crop when the pointer crosses into the next lane.
        region = controls.screenshot().crop((chart[0], chart[3] - 5, chart[2], chart[3]))
        colors = {color: count for count, color in region.getcolors(region.width * region.height)}
        return colors.get((248, 248, 248), 0) > 280 and colors.get((255, 255, 255), 0) > 280

    controls.wait(painted, "bounded 200 × 50 native preview chart")
    return chart


def play(controls, endpoint, wire, scripts, output):
    wait = controls.wait
    wait(controls.painted, "native GPUI has painted")
    wait(lambda: media_ready(endpoint), "real mpv first paused frame")
    controls.click(25, 99)
    wait(controls.connected, "real mpv connected")
    wait(controls.locate_strips, "single heatmap strip")
    controls.window.configure(height=720)
    controls.display.sync()
    wait(lambda: controls.window.get_geometry().height == 720, "viewport for all six heatmaps")
    wait(controls.locate_strips, "resized native timeline")
    controls.drop_files([scripts[0]], 200, controls.axis_y + 36)
    anchor = wait(lambda: marker_top(controls), "script metadata painted")
    controls.drop_files([scripts[1]], 170, controls.axis_y)
    execute(endpoint, ["set_property", "time-pos", "0.5000"])
    wait(lambda: query(endpoint, "time-pos") == 0.5, "paused real media at a known position")
    wait(lambda: heated(controls), "peak movement paints red with an old absolute-scale profile")
    controls.screenshot().save(output / "peak-colored.png")
    before_axis = controls.screenshot().getpixel((500, 185))
    controls.click(170, controls.axis_y)
    wait(lambda: controls.selected_axis(3), "separate R0 script tab selected")
    assert controls.screenshot().getpixel((500, 185)) == before_axis, (
        "Script tab changed the independent heatmap axis"
    )
    controls.move(325, 192)
    controls.pointer_button(True, button=5)
    controls.pointer_button(False, button=5)
    wait(
        lambda: controls.screenshot().getpixel((500, 185)) == (0, 0, 0),
        "wheel selects unused heatmap axis independently",
    )
    assert controls.selected_axis(3), "Heatmap wheel changed the separate script tab"
    controls.pointer_button(True, button=4)
    controls.pointer_button(False, button=4)
    wait(lambda: controls.screenshot().getpixel((500, 185)) == before_axis, "wheel restores L0 heatmap range")
    controls.click(32, controls.axis_y)
    wait(lambda: controls.selected_axis(0), "original script tab restored")
    open_menu(controls)
    controls.screenshot().save(output / "heatmap-menu.png")
    dismiss_menu(controls)

    open_menu(controls)
    slider_y = wait(lambda: quality_slider_y(controls), "quality slider painted")
    before = controls.screenshot()
    controls.click(344, slider_y)
    wait(
        lambda: controls.changed_region(before, (182, slider_y - 8, 364, slider_y + 9)),
        "heatmap quality changes through the slider",
    )
    dismiss_menu(controls)

    select_menu(controls, 0)
    wait(lambda: marker_top(controls) == anchor + 123, "six independent heat lanes")
    controls.screenshot().save(output / "all-axes.png")
    select_menu(controls, 1)
    wait(lambda: marker_top(controls) == anchor + 15, "one lane per loaded axis")
    controls.screenshot().save(output / "active-axes.png")

    upper = hover_chart(controls, 130, 192)
    upper_curve = controls.screenshot().crop(upper)
    controls.screenshot().save(output / "preview-l0.png")
    lower = hover_chart(controls, 130, 219)
    lower_curve = controls.screenshot().crop(lower)
    assert upper_curve.tobytes() != lower_curve.tobytes(), "Split previews showed the same axis"
    for curve in (upper_curve, lower_curve):
        assert any(color == (52, 52, 52) for _, color in curve.getcolors(curve.width * curve.height))
    controls.screenshot().save(output / "preview-r0.png")
    execute(endpoint, ["set_property", "time-pos", "8.7500"])
    wait(
        lambda: controls.screenshot().crop(lower).tobytes() != lower_curve.tobytes(), "live preview scrubber"
    )
    controls.screenshot().save(output / "preview-live-position.png")
    select_menu(controls, 3)
    controls.move(215, 219)
    preview_time_region = (175, 179, 255, 204)
    before_time = controls.screenshot()
    controls.move(230, 219)
    wait(
        lambda: controls.changed_region(before_time, preview_time_region), "time-only tooltip follows pointer"
    )
    controls.screenshot().save(output / "preview-time-only.png")
    controls.move(435, 350)

    controls.click(155, 220)
    wait(lambda: wire.has_seek(7.474), "lower heatmap lane seeks real mpv exactly")
    assert query(endpoint, "pause") is True, "Heatmap seek changed the play state"
    select_menu(controls, 3)
    hover_region = hover_chart(controls, 130, 219)
    preview = controls.screenshot()
    execute(endpoint, ["stop"])
    wait(
        lambda: marker_top(controls) is None and controls.changed_region(preview, hover_region),
        "media reset clears the stationary hover and script markers",
    )
    controls.screenshot().save(output / "preview-reset.png")
    select_menu(controls, 3)
    open_menu(controls)
    menu = controls.screenshot()
    menu.save(output / "before-restart.png")
    return menu_body(controls)


def verify_restart(args, stack, environment, expected):
    app = stack.enter_context(process([str(args.binary)], environment, args.output / "app-restarted.log"))
    controls = Controls(set(), args.timeout)
    stack.callback(controls.display.close)
    controls.wait(controls.painted, "restarted native window")
    open_menu(controls)
    restored = controls.screenshot()
    restored.save(args.output / "after-restart.png")
    assert menu_body(controls) == expected, "Visible heatmap choices did not restore"
    controls.close()
    controls.wait(lambda: app.poll() is not None, "restarted native app close")
    assert app.returncode == 0


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-heatmap-") as temporary, ExitStack() as stack:
        directory = Path(temporary)
        configuration = directory / "config"
        settings_path = configuration / "rustyfunplayer/settings.json"
        settings_path.parent.mkdir(parents=True)
        endpoint = directory / "mpv.sock"
        desktop_endpoint = directory / "desktop.sock"
        settings_path.write_text(
            json.dumps(
                {
                    "source_visible": True,
                    "mpv_endpoint": str(desktop_endpoint),
                    "mpv_auto_start": False,
                    "heatmap": {"normalize_heat": False, "max_heat": 500},
                }
            )
        )
        runtime = directory / "runtime"
        runtime.mkdir(mode=0o700)
        environment = dict(os.environ, XDG_RUNTIME_DIR=str(runtime), XDG_CONFIG_HOME=str(configuration))
        media = directory / "heatmap.y4m"
        frame = bytes([16]) * 256 + bytes([128]) * 128
        media.write_bytes(b"YUV4MPEG2 W16 H16 F10:1 Ip A1:1 C420jpeg\n" + (b"FRAME\n" + frame) * 300)
        manual = directory / "pulse.funscript"
        twist = directory / "rotation.funscript"
        actions = [{"at": 0, "pos": 20}, {"at": 600, "pos": 90}, {"at": 1400, "pos": 20}]
        manual.write_text(
            json.dumps(
                {
                    "actions": actions,
                    "metadata": {
                        "chapters": [
                            {"name": "Heatmap witness", "startTime": "00:00:05", "endTime": "00:00:10"}
                        ]
                    },
                }
            )
        )
        twist.write_text(
            json.dumps({"actions": [{"at": item["at"] + 8000, "pos": item["pos"]} for item in actions]})
        )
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
        wire = WireCapture(desktop_endpoint, endpoint)
        stack.callback(wire.close)
        app = stack.enter_context(process([str(args.binary)], environment, args.output / "app.log"))
        controls = Controls(set(), args.timeout)
        stack.callback(controls.display.close)
        try:
            visible = play(controls, endpoint, wire, (manual, twist), args.output)
            controls.close()
            controls.wait(lambda: app.poll() is not None, "normal native app close")
            assert app.returncode == 0
            saved = json.loads(settings_path.read_text())["heatmap"]
            assert saved["split_axes"] and saved["hide_unused_axes"]
            assert "normalize_heat" not in saved and "max_heat" not in saved
            assert not saved["enable_preview"]
            assert 400 < saved["quality"] <= 500
            verify_restart(args, stack, environment, visible)
            print(
                "PASS native GPUI heatmaps: separate axes, peak-based colors, "
                "split previews, exact mpv seek, media reset and saved settings"
            )
        finally:
            if not controls.closed:
                controls.screenshot().save(args.output / "heatmap-last.png")
            (args.output / "mpv-wire.jsonl").write_bytes(wire.raw_bytes())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=lambda name: Path(name).resolve(), required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=30)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    exercise(args)
