#!/usr/bin/env python3
"""Exercise automatic attach and launch with real mpv and native Serial."""

import argparse
import json
import os
import tempfile
import time
from contextlib import ExitStack, suppress
from pathlib import Path

from mpv import execute, query
from serial_probe import SerialProbe
from smoke_error_display_x11 import error_dialog
from smoke_media_shortcuts_x11 import binding
from smoke_shortcut_x11 import connect_serial, press_button, process
from smoke_vlc_x11 import create_media
from smoke_x11 import Controls, media_ready, wait_for_window_manager


def start_mpv(media, endpoint, environment, log):
    return process(
        [
            "mpv",
            "--no-config",
            "--vo=null",
            "--ao=null",
            "--pause",
            f"--input-ipc-server={endpoint}",
            str(media),
        ],
        environment,
        log,
    )


def assert_disconnected(ui):
    deadline = time.monotonic() + 0.8

    def scans_elapsed():
        assert not ui.connected(), "MPV attached while Auto-connect was off"
        assert not error_dialog(ui.screenshot()), "MPV transport exit opened an error dialog"
        return time.monotonic() >= deadline

    ui.wait(scans_elapsed, "several disconnected MPV scans")


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-mpv-auto-") as temporary, ExitStack() as stack:
        root = Path(temporary)
        config = root / "config"
        serial = SerialProbe(config, args.output)
        stack.callback(serial.close)
        profile = config / "rustyfunplayer/settings.json"
        runtime = root / "runtime"
        runtime.mkdir(mode=0o700)
        environment = dict(os.environ, XDG_CONFIG_HOME=str(config), XDG_RUNTIME_DIR=str(runtime))
        endpoint = root / "external.sock"
        media = create_media(root, "MPV automatic connection café.wav")
        launch_options = "--no-config --vo=null --ao=null --idle=yes --pause"
        launch_arguments = f"{launch_options} {json.dumps(str(media), ensure_ascii=False)}"
        settings = json.loads(profile.read_text())
        settings["serial"].update(visible=True, dirty_only=False)
        settings.update(
            source_visible=True,
            error_display="dialog",
            mpv_endpoint=str(endpoint),
            mpv_auto_start=False,
            source_scan={"delay_ms": 20, "interval_ms": 130},
            motion={"L0": {"auto_home_enabled": False}},
            shortcuts={
                "buttons": [
                    binding("MPVAUTO", "MPV::AutoConnectEnabled::Set", True),
                    binding("MPVDISARM", "MPV::AutoConnectEnabled::Set", False),
                    binding("MPVTOGGLE", "MPV::AutoConnectEnabled::Toggle"),
                ]
            },
        )
        if args.arguments_shortcut:
            settings["mpv_arguments"] = "--no-config"
            settings["shortcuts"]["buttons"].append(
                binding("MPVARGUMENTS", "MPV::Arguments::Set", launch_arguments)
            )
        profile.write_text(json.dumps(settings))
        stack.enter_context(process(["openbox", "--sm-disable"], environment, args.output / "openbox.log"))
        wait_for_window_manager(args.timeout)
        app = stack.enter_context(process([str(args.binary)], environment, args.output / "app.log"))
        ui = Controls(set(), args.timeout)
        stack.callback(ui.display.close)
        ui.wait(ui.painted, "native MPV toolbar")
        connect_serial(ui, serial, args.output / "serial-failure.png")
        with start_mpv(media, endpoint, environment, args.output / "external-first.log"):
            ui.wait(lambda: media_ready(endpoint), "first external mpv ready")
            assert_disconnected(ui)
            ui.screenshot().save(args.output / "disabled.png")
            press_button(serial, "MPVAUTO")
            ui.wait(ui.connected, "Set enables automatic MPV attachment")
            start = serial.count()
            execute(endpoint, ["set_property", "time-pos", 20])
            ui.wait(lambda: serial.has_codes(start, {"L0": 6799}), "automatically attached MPV drives Serial")
            ui.screenshot().save(args.output / "attached.png")
            if args.arguments_shortcut:
                press_button(serial, "MPVARGUMENTS")
            enabled = ui.screenshot()
            press_button(serial, "MPVDISARM")
            ui.wait(
                lambda: ui.changed_region(enabled, (53, 86, 75, 108)), "Set disables automatic attachment"
            )
            assert ui.connected(), "changing the preference disconnected the running session"
        ui.wait(lambda: not ui.connected(), "external mpv exit disconnects the session")
        with start_mpv(media, endpoint, environment, args.output / "external-second.log"):
            ui.wait(lambda: media_ready(endpoint), "replacement external mpv ready")
            assert_disconnected(ui)
            press_button(serial, "MPVTOGGLE")
            ui.wait(ui.connected, "Toggle re-enables automatic attachment")
            ui.close()
            ui.wait(lambda: app.poll() is not None, "first desktop exits normally")
            assert app.returncode == 0
            saved = json.loads(profile.read_text())
            assert saved["mpv_auto_connect"] and not saved["mpv_auto_start"]

            with process([str(args.binary)], environment, args.output / "restart.log") as reopened:
                restored = Controls(set(), args.timeout)
                stack.callback(restored.display.close)
                restored.wait(restored.connected, "saved Auto-connect automatically attaches after restart")
                restored.screenshot().save(args.output / "restart-attached.png")
                restored.close()
                restored.wait(lambda: reopened.poll() is not None, "reopened desktop exits normally")
                assert reopened.returncode == 0
        ui.wait(lambda: serial.closed_sessions == 1, "first Serial session closes")

        launch_endpoint = root / "launched.sock"
        saved.update(mpv_auto_start=True, mpv_endpoint=str(launch_endpoint))
        if args.arguments_shortcut:
            assert saved["mpv_arguments"] == launch_arguments
        else:
            saved["mpv_arguments"] = launch_arguments
        profile.write_text(json.dumps(saved))
        try:
            with process([str(args.binary)], environment, args.output / "autostart.log") as launching:
                launched = Controls(set(), args.timeout)
                stack.callback(launched.display.close)
                launched.wait(
                    lambda: media_ready(launch_endpoint), "automatic scan launches mpv with saved options"
                )
                launched.wait(launched.connected, "automatically launched native mpv attaches")
                launched.screenshot().save(args.output / "launched.png")
                if args.arguments_shortcut:
                    connect_serial(launched, serial, args.output / "autostart-serial-failure.png")
                    start = serial.count()
                    execute(launch_endpoint, ["set_property", "time-pos", 20])
                    launched.wait(
                        lambda: serial.has_codes(start, {"L0": 6799}),
                        "mpv launched through the typed arguments drives exact TCode",
                    )
                launched.close()
                launched.wait(lambda: launching.poll() is not None, "launching desktop exits normally")
                assert launching.returncode == 0
                if args.arguments_shortcut:
                    launched.wait(lambda: serial.closed_sessions == 2, "launched Serial listener closes")
                assert query(launch_endpoint, "path") == str(media), (
                    "desktop close stopped the independent player"
                )
        finally:
            with suppress(FileNotFoundError, ConnectionError, TimeoutError, AssertionError):
                execute(launch_endpoint, ["quit"])
    if args.arguments_shortcut:
        print("PASS native MPV argument shortcut persists and launches the exact Unicode media")
    print("PASS native MPV Auto-connect, controlled Auto-start and real Serial playback")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=55)
    parser.add_argument("--arguments-shortcut", action="store_true")
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)
    exercise(options)
