#!/usr/bin/env python3
"""Verify original output creation order, neighbor selection and overflow in native GPUI."""

import argparse
import json
import os
import tempfile
from contextlib import ExitStack
from pathlib import Path

from serial_probe import add_output, output_tab_selected, select_output
from smoke_shortcut_x11 import process
from smoke_x11 import Controls, wait_for_window_manager

ORDER = (("serial", 0), ("udp", 0), ("file", 0), ("tcp", 1), ("tcp", 0))


def selected(ui, header, position):
    ui.wait(
        lambda: output_tab_selected(ui, header, position),
        f"selected tab {position} exposes its close button",
    )


def drive(ui, header, stage, output):
    if stage == "create":
        for position, kind in enumerate(("Serial", "UDP", "TCP", "File"), start=1):
            add_output(ui, header, kind, keyboard=True)
            selected(ui, header, position)
        ui.screenshot().save(output / "mixed-created.png")

        select_output(ui, header, 3)
        ui.click(401, header - 9)
        selected(ui, header, 2)
        ui.screenshot().save(output / "selected-left-neighbor.png")
        add_output(ui, header, "TCP", keyboard=True)
        selected(ui, header, 4)

        select_output(ui, header, 0)
        ui.click(101, header - 9)
        selected(ui, header, 0)
        ui.screenshot().save(output / "selected-new-first.png")
        add_output(ui, header, "TCP", keyboard=True)
        selected(ui, header, 4)
        ui.screenshot().save(output / "reused-index-appended.png")
        return

    if stage == "add-overflow":
        selected(ui, header, 4)
        add_output(ui, header, "Pipe", keyboard=True)

    def fully_visible():
        screenshot = ui.screenshot()
        accent = (113, 135, 146)
        return any(
            sum(pixel == accent for pixel in screenshot.crop((8, row, 521, row + 1)).get_flattened_data())
            >= 90
            for row in range(header + 14, header + 20)
        )

    ui.wait(fully_visible, "the selected overflowing tab is fully revealed")
    ui.screenshot().save(output / f"{stage}-selected-pipe.png")


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-output-order-") as directory, ExitStack() as stack:
        root = Path(directory)
        profile = root / "config/rustyfunplayer/settings.json"
        profile.parent.mkdir(parents=True)
        profile.write_text(
            json.dumps(
                {
                    "source_visible": True,
                    "selected_output": "tcp",
                    "serial": {"visible": False},
                    "tcp": {"visible": True},
                }
            )
        )
        runtime = root / "runtime"
        runtime.mkdir(mode=0o700)
        env = dict(
            os.environ,
            XDG_CONFIG_HOME=str(root / "config"),
            XDG_STATE_HOME=str(root / "state"),
            XDG_RUNTIME_DIR=str(runtime),
        )
        stack.enter_context(process(["openbox", "--sm-disable"], env, args.output / "openbox.log"))
        wait_for_window_manager(args.timeout)

        for stage in ("create", "add-overflow", "restore-overflow"):
            with process([args.binary.resolve()], env, args.output / f"{stage}.log") as app:
                ui = Controls(set(), args.timeout)
                try:
                    ui.wait(ui.painted, "native dashboard")
                    ui.wait(ui.locate_strips, "native output strip")
                    drive(ui, ui.output_y, stage, args.output)
                    ui.close()
                    ui.wait(lambda: app.poll() is not None, "normal app shutdown")
                    assert app.returncode == 0
                    settings = json.loads(profile.read_text())
                    order = tuple((item["kind"], item["index"]) for item in settings["output_order"])
                    expected = ORDER if stage == "create" else (*ORDER, ("pipe", 0))
                    assert order == expected, (order, expected)
                    assert (settings["selected_output"], settings["selected_output_index"]) == expected[-1]
                    (args.output / f"{stage}-profile.json").write_text(json.dumps(settings, indent=2) + "\n")
                finally:
                    if not ui.closed:
                        ui.screenshot().save(args.output / f"{stage}-last.png")
                    ui.display.close()
    print("PASS mixed native output chronology, neighbor selection and overflow restore")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=45)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    exercise(args)
