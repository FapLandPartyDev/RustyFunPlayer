#!/usr/bin/env python3
"""Exercise two published Intiface engines with separate native output tabs."""

import argparse
import json
import os
import tempfile
from contextlib import ExitStack
from pathlib import Path

from mpv import execute
from serial_probe import add_output, output_tab_selected, select_output
from smoke_buttplug_x11 import positions
from smoke_indexed_serial_x11 import connected
from smoke_media_shortcuts_x11 import SEEK_TIME, chain
from smoke_shortcut_x11 import process
from smoke_vlc_x11 import create_media
from smoke_x11 import Controls, media_ready, wait_for_window_manager
from Xlib import XK

SHORTCUT = "F7"


def configured(endpoint, minimum, maximum, interval):
    return {
        "visible": True,
        "expanded": True,
        "map_expanded": True,
        "endpoint": endpoint,
        "interval_ms": interval,
        "axes": {"L0": {"minimum": minimum, "maximum": maximum}},
        "mappings": [
            {
                "device_name": "TCode v0.3 (Single Linear Axis)",
                "destination": {"device_index": 0, "actuator": {"index": 0, "kind": "linear"}},
                "mode": "fixed",
                "axis": "L0",
            }
        ],
    }


def drive(ui, endpoint, primary, secondary, output, *, restart):
    wait = ui.wait
    wait(ui.painted, "native dashboard paints")
    wait(lambda: media_ready(endpoint), "real paused mpv loads")
    execute(endpoint, ["set_property", "time-pos", "20" if restart else "5"])
    ui.click(25, 99)
    wait(ui.connected, "native mpv connects")
    wait(ui.locate_strips, "native output row")
    wait(
        lambda: ui.screenshot().getpixel((150, ui.marker_y)) == (217, 68, 82),
        "the repository has assigned the test script",
    )
    header = ui.output_y

    def expect(wire, first, target):
        # Fixed updates can suppress the last change when it is below 0.005
        # of the full actuator travel. The TCode position grid spans 0..999.
        tolerance = 4
        wait(
            lambda: any(abs(code - target) <= tolerance for code, _ in positions(wire, first)),
            f"{wire.parent.name} approaches L0 {target}",
        )

    def connect(position, wire, target):
        first = len(positions(wire))
        select_output(ui, header, position)
        ui.click(28, header + 36)
        wait(lambda: connected(ui, header, position), f"Intiface tab {position} is connected")
        expect(wire, first, target)

    def seek(seconds, pairs, shortcut=None):
        pending = [(wire, len(positions(wire)), target) for wire, target in pairs]
        if shortcut is None:
            execute(endpoint, ["set_property", "time-pos", str(seconds)])
        else:
            ui.press(shortcut)
        for wire, first, target in pending:
            expect(wire, first, target)

    if restart:
        wait(lambda: output_tab_selected(ui, header, 0), "saved second owner selected in the first slot")
        connect(0, secondary, 569)
        seek(5, [(secondary, 329)])
        ui.screenshot().save(output / "restored-second-peer.png")
        return

    connect(0, primary, 319)
    connect(1, secondary, 349)
    seek(20, [(primary, 679), (secondary, 649)])
    ui.screenshot().save(output / "both-intiface-peers.png")
    seek(5, [(primary, 319), (secondary, 329)], shortcut=SHORTCUT)
    seek(20, [(primary, 679), (secondary, 569)])
    ui.screenshot().save(output / "updated-secondary.png")

    select_output(ui, header, 0)
    ui.click(101, header - 9)
    wait(lambda: connected(ui, header, 0) and not connected(ui, header, 1), "only the second target survives")
    first = len(positions(primary))
    seek(5, [(secondary, 329)])
    assert len(positions(primary)) == first, "retired peer still received position commands"
    ui.screenshot().save(output / "retired-first-peer.png")

    add_output(ui, header, "Buttplug.io", keyboard=True)
    wait(lambda: output_tab_selected(ui, header, 1), "fresh index appended after the live target")
    ui.screenshot().save(output / "fresh-intiface-zero.png")
    select_output(ui, header, 0)


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-indexed-intiface-") as directory, ExitStack() as stack:
        root = Path(directory)
        config = root / "config"
        profile = config / "rustyfunplayer/settings.json"
        profile.parent.mkdir(parents=True)
        endpoint = root / "mpv.sock"
        runtime = root / "runtime"
        runtime.mkdir(mode=0o700)
        media = create_media(root, "independent Intiface peers.wav")
        first = configured(os.environ["RFP_PRIMARY_INTIFACE"], 0.2, 0.8, 50)
        second = configured(os.environ["RFP_INTIFACE_ENDPOINT"], 0.25, 0.75, 75)
        profile.write_text(
            json.dumps(
                {
                    "source_visible": True,
                    "mpv_endpoint": str(endpoint),
                    "mpv_auto_start": False,
                    "selected_output": "buttplug",
                    "selected_output_index": 1,
                    "auto_skip": {"enabled": False},
                    "motion": {"L0": {"auto_home_enabled": False, "interpolation": "step"}},
                    "sync": {
                        "duration": 0.5,
                        "ignored_reasons": [
                            "Media::Event::Seek",
                            "Media::Event::PositionInitialized",
                            "Media::Event::ResourceChanged",
                            "Axis::Event::Script::ResourceChanged",
                            "Axis::Event::Script::Reload",
                            "Axis::Event::Script::Start",
                        ],
                    },
                    "buttplug": first,
                    "buttplug_instances": {"1": second},
                    "shortcuts": {
                        "buttons": [
                            dict(
                                chain(
                                    str(XK.string_to_keysym(SHORTCUT)),
                                    (
                                        "Buttplug.io/1::Axis::Range::Maximum::Set",
                                        {"axis": "L0", "value": 0.65},
                                    ),
                                    (SEEK_TIME, 5),
                                ),
                                input_kind="keyboard",
                            )
                        ],
                    },
                }
            )
        )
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
        for restart, label in ((False, "first"), (True, "restart")):
            with process([args.binary], env, args.output / f"{label}.log") as app:
                ui = Controls(set(), args.timeout)
                try:
                    drive(ui, endpoint, args.primary, args.secondary, args.output, restart=restart)
                    ui.close()
                    ui.wait(lambda: app.poll() is not None, "normal window shutdown")
                    assert app.returncode == 0
                    saved = json.loads(profile.read_text())
                    assert saved["selected_output"] == "buttplug" and saved["selected_output_index"] == 1
                    assert saved["buttplug"]["mappings"] == []
                    assert saved["buttplug"]["endpoint"] != first["endpoint"]
                    assert saved["buttplug_instances"]["1"]["mappings"] == second["mappings"]
                    assert saved["buttplug_instances"]["1"]["endpoint"] == second["endpoint"]
                    assert saved["buttplug_instances"]["1"]["interval_ms"] == 75
                    assert saved["buttplug_instances"]["1"]["axes"]["L0"] == {
                        "enabled": True,
                        "minimum": 0.25,
                        "maximum": 0.65,
                    }
                    assert saved["output_order"] == [
                        {"kind": "buttplug", "index": 1},
                        {"kind": "buttplug", "index": 0},
                    ]
                    (args.output / f"{label}-profile.json").write_text(json.dumps(saved, indent=2) + "\n")
                finally:
                    if not ui.closed:
                        ui.screenshot().save(args.output / f"{label}-last.png")
                    ui.display.close()
    for wire, limits in ((args.primary, (200, 799)), (args.secondary, (250, 749))):
        frames = positions(wire)
        assert frames, f"no motion captured on {wire}"
        assert all(limits[0] <= value <= limits[1] and 16 <= duration <= 200 for value, duration in frames), (
            wire,
            frames,
        )
    print("PASS indexed Intiface shortcut ranges, real mpv motion, live removal and restart")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=lambda path: Path(path).resolve(), required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--primary", type=Path, required=True)
    parser.add_argument("--secondary", type=Path, required=True)
    parser.add_argument("--timeout", default=45.0, type=float)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    exercise(args)
