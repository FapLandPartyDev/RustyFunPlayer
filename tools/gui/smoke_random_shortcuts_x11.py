#!/usr/bin/env python3
"""Exercise native Random settings and preserve Serial motion through a noise-domain failure."""

import argparse
import json
import os
import tempfile
from contextlib import ExitStack
from pathlib import Path

from mpv import execute
from serial_probe import SerialProbe
from smoke_axis_bypass_set_x11 import chain
from smoke_axis_script_shortcuts_x11 import HIGH, LOW, expect
from smoke_media_shortcuts_x11 import SEEK_TIME
from smoke_provider_parameter_x11 import configure_provider_number
from smoke_shortcut_x11 import connect, press_button, process
from smoke_sync_x11 import REASONS, SEEK, wait_for_sync_to_settle
from smoke_vlc_x11 import create_media
from smoke_x11 import Controls, media_ready, wait_for_window_manager

PREFIX = "MotionProvider::Random::"
OCTAVES = PREFIX + "Octaves::Set"
BAND = (3500, 6499)


def number(setting, axis, value):
    return (PREFIX + setting + "::Set", {"axis": axis, "value": value})


def moving(ui, serial, start, description):
    ui.wait(lambda: len(set(serial.stroke_codes(start, "R0"))) >= 5, description)
    assert all(BAND[0] <= code <= BAND[1] for code in serial.stroke_codes(start, "R0"))


def verify(ui, serial):
    start = serial.count()
    press_button(serial, "OCTAVES")
    moving(ui, serial, start, "Random moves with the shortcut's twelve octaves")

    start = serial.count()
    press_button(serial, "PARAMETERS")
    moving(ui, serial, start, "updated persistence and lacunarity keep Random in range")

    start = serial.count()
    press_button(serial, "OVERFLOW")
    expect(ui, serial, start, HIGH, HIGH, "independent scripts still seek during Random failure")
    wait_for_sync_to_settle(ui)
    held = serial.count()
    ui.wait(lambda: len(serial.stroke_codes(held, "R0")) >= 14, "Serial keeps writing held Random values")
    values = serial.stroke_codes(held, "R0")
    assert len(set(values)) == 1 and BAND[0] <= values[0] <= BAND[1]

    start = serial.count()
    press_button(serial, "RECOVER")
    moving(ui, serial, start, "editing valid parameters resumes the same Random generator")


def check_settings(saved, output):
    assert saved["shortcuts"]["buttons"][0]["actions"][0] == {
        "name": OCTAVES,
        "enabled": True,
        "value": {"axis": "R0", "value": 12.0},
    }
    motion = saved["motion"]
    assert motion["R0"]["provider_configuration"]["noise"] == {
        "octaves": 12,
        "persistence": 0.73,
        "lacunarity": 0.83,
    }
    assert motion["R1"]["provider_configuration"]["noise"] == {
        "octaves": 5,
        "persistence": 0.78,
        "lacunarity": 0.88,
    }
    assert motion["L0"]["provider_configuration"]["noise"] == {
        "octaves": 1,
        "persistence": 1.0,
        "lacunarity": 1.0,
    }
    output.write_text(json.dumps(motion, indent=2))


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-random-shortcuts-") as directory, ExitStack() as stack:
        root = Path(directory)
        config = root / "config"
        runtime = root / "runtime"
        runtime.mkdir(mode=0o700)
        media = create_media(root, "native Random settings.wav")
        media.with_suffix(".surge.funscript").write_bytes(media.with_suffix(".funscript").read_bytes())
        serial = SerialProbe(config, args.output)
        stack.callback(serial.close)
        endpoint = root / "mpv.sock"
        settings_path = config / "rustyfunplayer/settings.json"
        settings = json.loads(settings_path.read_text())
        settings.update(
            source_visible=True,
            mpv_endpoint=str(endpoint),
            mpv_auto_start=False,
            auto_skip={"enabled": False},
            motion={axis: {"auto_home_enabled": False} for axis in ("L0", "L1", "L2", "R0", "R1", "R2")},
            sync={"duration": 0.5, "ignored_reasons": [*REASONS, SEEK]},
            shortcuts={
                "buttons": [
                    chain("OCTAVES", (SEEK_TIME, 5.0)),
                    chain(
                        "PARAMETERS",
                        number("Persistence", "R0", 0.73),
                        number("Lacunarity", "R0", 0.83),
                        number("Octaves", "R1", 5),
                        number("Persistence", "R1", 0.78),
                        number("Lacunarity", "R1", 0.88),
                    ),
                    chain(
                        "OVERFLOW",
                        number("Octaves", "R0", 256),
                        number("Lacunarity", "R0", 2.0),
                        (SEEK_TIME, 20.0),
                    ),
                    chain(
                        "RECOVER",
                        number("Octaves", "R0", 12),
                        number("Lacunarity", "R0", 0.83),
                    ),
                ]
            },
        )
        provider = {
            "name": "Random",
            "blend": 1.0,
            "fill_gaps": False,
            "minimum_gap": 0.0,
            "match_speed": False,
            "when_paused": True,
            "without_script": True,
            "input": None,
        }
        settings["motion"]["R0"].update(
            provider=provider,
            provider_configuration={
                "random": {"speed": 0.3, "minimum": 0.25, "maximum": 0.75},
            },
        )
        for axis in ("R1", "R2"):
            settings["motion"][axis]["provider"] = dict(provider, name=None)
        settings["serial"].update(visible=True, dirty_only=False)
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
                    expect(ui, serial, start, LOW, LOW, "independent scripts begin at their baseline")
                    wait_for_sync_to_settle(ui)
                    if stage == "configure":
                        configure_provider_number(ui, args.output, OCTAVES, "12", "octaves")
                        verify(ui, serial)
                    else:
                        moving(ui, serial, serial.count(), "persisted Random settings move after restart")
                    ui.close()
                    ui.wait(lambda: app.poll() is not None, "normal shutdown")
                    assert app.returncode == 0
                    check_settings(
                        json.loads(settings_path.read_text()), args.output / f"{stage}-motion.json"
                    )
                finally:
                    if not ui.closed:
                        ui.screenshot().save(args.output / f"{stage}-last.png")
                    ui.display.close()
                    serial.save()
    print("PASS native Random numeric shortcuts, safe hold, recovery, and restart")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=45)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    exercise(args)
