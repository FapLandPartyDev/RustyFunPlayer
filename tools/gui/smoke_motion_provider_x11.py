#!/usr/bin/env python3
"""Exercise the native motion provider selector and its saved common settings."""

import argparse
import json
import os
import tempfile
from contextlib import ExitStack
from pathlib import Path

from smoke_shortcut_x11 import process
from smoke_x11 import Controls, wait_for_window_manager


def open_provider(ui, axis):
    ui.wait(ui.locate_strips, "motion toolbar")
    ui.click(32 + 46 * axis, ui.axis_y)
    ui.wait(lambda: ui.selected_axis(axis), "target axis selected")
    ui.click(172, ui.axis_y + 36)
    ui.wait(lambda: provider_top(ui) is not None, "motion provider popup paints")


def provider_top(ui):
    shot = ui.screenshot()
    return next(
        (
            y
            for y in range(2, shot.height - 30)
            if all(shot.getpixel((x, y)) == (255, 255, 255) for x in range(161, 405, 9))
            # Confirm the heading and selector before accepting a white surface.
            and sum(text_ink(shot, (163, y + 16, 253, y + 27))) >= 35
            and sum(text_ink(shot, (390, y + 18, 401, y + 27))) >= 4
        ),
        None,
    )


def provider_ink(ui):
    y = provider_top(ui)
    return text_ink(ui.screenshot(), (270, y + 17, 350, y + 31)) if y is not None else b""


def text_ink(image, bounds):
    value = image.crop(bounds)
    return bytes(level < 127 for level in value.convert("L").tobytes())


def dismiss(ui):
    ui.click(172, ui.axis_y + 36)
    ui.wait(lambda: provider_top(ui) is None, "motion provider popup closes")


def select_pattern(ui, output):
    y = provider_top(ui)
    assert y is not None
    current = provider_ink(ui)
    before = ui.screenshot()
    ui.click(395, y + 22)
    ui.wait(
        lambda: ui.changed_region(before, (269, y + 36, 380, y + 123)),
        "native provider choices paint",
    )
    ui.screenshot().save(output / "choices.png")
    for _ in range(3):
        ui.press("Down")
    ui.press("Return")
    ui.move(457, y + 22)
    ui.wait(
        lambda: not ui.changed_region(before, (350, y + 37, 375, y + 42)),
        "dropdown dismissed after selecting Pattern",
    )
    ui.wait(
        lambda: any(provider_ink(ui)) and provider_ink(ui) != current,
        "Pattern replaces Random",
    )
    return provider_ink(ui)


def configure_pattern(ui, output):
    top = provider_top(ui)
    assert top is not None
    before = ui.screenshot()
    name = (247, top + 93, 355, top + 110)
    ui.click(393, top + 101)
    ui.wait(
        lambda: ui.changed_region(before, (271, top + 117, 390, top + 235)),
        "six Pattern choices paint",
    )
    for _ in range(6):
        ui.press("Down")
    ui.press("Return")
    ui.wait(lambda: ui.changed_region(before, name), "selected waveform paints")
    for _ in range(2):
        previous = ui.screenshot()
        ui.click(369, top + 129)
        ui.wait(
            lambda previous=previous: ui.changed_region(previous, (313, top + 122, 356, top + 136)),
            "provider speed increment paints",
        )
    ui.move(464, top + 98)
    ui.screenshot().save(output / "pattern-profile.png")


def verify_common(ui, output, configure):
    def pixel(x, dy, color):
        top = provider_top(ui)
        return top is not None and ui.screenshot().getpixel((x, top + dy)) == color

    y = provider_top(ui)
    assert y is not None
    ui.click(245, y + 58)
    ui.wait(
        lambda: pixel(245, 110, (196, 205, 210)) or pixel(245, 110, (113, 135, 146)),
        "expanded Common settings paint",
    )
    ui.wait_for_stable_region((160, 300, 405, 730), "Common settings finish expanding")
    y = provider_top(ui)
    assert y is not None
    moving_top = 0 if configure else 29
    if configure:
        ui.screenshot().save(output / "common-defaults.png")
        ui.click(283, y + 110)  # Center of the 0–100% track.
        ui.click(244, y + 165)  # Gap fill.
        ui.click(261, y + 188)  # Minimum gap.
        ui.replace_text("7")
        ui.press("Return")
        for x, dy, enabled, label in (
            (381, 224, False, "Match L0 speed"),
            (365, 278, True, "Media is paused"),
            (381, 300, False, "Axis has no script"),
        ):
            assert pixel(381, dy, (113, 135, 146)) != enabled, label
            ui.click(x, y + dy)
            ui.wait(lambda dy=dy, enabled=enabled: pixel(381, dy, (113, 135, 146)) == enabled, label)
        # Clearing the input removes the Match L0 speed row without
        # opening the axis dropdown or changing the stored switch value.
        ui.click(213, y + 324)
        moving_top = 29
        ui.wait(
            lambda: pixel(381, 278 - moving_top, (113, 135, 146)),
            "input axis is cleared",
        )
    ui.move(464, 190)
    capture = ui.screenshot()
    assert pixel(381, 278 - moving_top, (113, 135, 146)), "paused switch is on"
    assert pixel(365, 300 - moving_top, (250, 250, 250)), "without-script switch is off"
    capture.save(output / f"common-{'changed' if configure else 'restored'}.png")


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-provider-selection-") as directory, ExitStack() as stack:
        root = Path(directory)
        configuration = root / "config"
        profile = configuration / "rustyfunplayer/settings.json"
        profile.parent.mkdir(parents=True)
        profile.write_text(
            json.dumps({"allow_window_resize": True, "window_height": 880, "motion": {"R0": {"offset": 0.0}}})
        )
        runtime = root / "runtime"
        runtime.mkdir(mode=0o700)
        env = dict(
            os.environ,
            XDG_RUNTIME_DIR=str(runtime),
            XDG_CONFIG_HOME=str(configuration),
            XDG_STATE_HOME=str(root / "state"),
        )
        stack.enter_context(process(["openbox", "--sm-disable"], env, args.output / "openbox.log"))
        wait_for_window_manager(args.timeout)
        pattern = None
        for stage in ("configure", "restart"):
            with process([args.binary], env, args.output / f"{stage}.log") as app:
                ui = Controls(set(), args.timeout)
                try:
                    open_provider(ui, 3)
                    current = provider_ink(ui)
                    assert any(current)
                    ui.screenshot().save(args.output / f"R0-{stage}.png")
                    if stage == "configure":
                        pattern = select_pattern(ui, args.output)
                        ui.screenshot().save(args.output / "R0-pattern.png")
                        configure_pattern(ui, args.output)
                    else:
                        assert current == pattern
                    dismiss(ui)

                    open_provider(ui, 4)
                    ui.screenshot().save(args.output / f"R1-{stage}.png")
                    if stage == "configure":
                        assert any(provider_ink(ui))
                        y = provider_top(ui)
                        assert y is not None
                        ui.click(380, y + 22)
                        ui.wait(
                            lambda ui=ui: not any(provider_ink(ui)),
                            "clear removes the provider selection",
                        )
                    else:
                        assert not any(provider_ink(ui))
                    dismiss(ui)

                    open_provider(ui, 3)
                    verify_common(ui, args.output, stage == "configure")
                    ui.close()
                    ui.wait(lambda: app.poll() is not None, "normal shutdown")
                    assert app.returncode == 0
                    settings = json.loads(profile.read_text())["motion"]
                    assert settings["R0"]["provider"] == {
                        "name": "Pattern",
                        "blend": 0.5,
                        "fill_gaps": True,
                        "minimum_gap": 7.0,
                        "match_speed": False,
                        "when_paused": True,
                        "without_script": False,
                        "input": None,
                    }
                    assert settings["R1"]["provider"]["name"] is None
                    assert settings["R2"]["provider"]["name"] == "Random"
                    generators = settings["R0"]["provider_configuration"]
                    assert generators["waveform"] == "square"
                    assert generators["pattern"] == {"speed": 1.02, "minimum": 0.0, "maximum": 1.0}
                finally:
                    if not ui.closed:
                        ui.screenshot().save(args.output / f"last-{stage}.png")
                    ui.display.close()
    print("PASS native motion provider selection, common settings and restart")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=50)
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)
    exercise(options)
