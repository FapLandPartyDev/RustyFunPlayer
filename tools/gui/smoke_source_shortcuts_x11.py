#!/usr/bin/env python3
"""Switch real media sources from Serial gestures and verify grouped command ordering."""

import argparse
import json
import os
import tempfile
from contextlib import ExitStack
from pathlib import Path

from mpv import query
from serial_probe import SerialProbe
from smoke_media_shortcuts_x11 import SET_PATH, SET_PLAY_PAUSE, SET_SPEED, binding, chain
from smoke_shortcut_x11 import connect_serial, press_button, process
from smoke_vlc_x11 import create_media
from smoke_x11 import Controls, media_ready, wait_for_window_manager


def exercise(ui, endpoint, serial, output):
    wait = ui.wait
    wait(ui.painted, "native dashboard paints")
    wait(endpoint.exists, "mpv socket exists")
    wait(lambda: media_ready(endpoint), "mpv starts paused")
    connect_serial(ui, serial, output / "serial-connect-failure.png")

    press_button(serial, "JOIN")
    wait(ui.connected, "MPV Connect action attaches the selected source")
    wait(lambda: query(endpoint, "pause") is False, "grouped Play runs after the mpv connection")
    wait(lambda: (query(endpoint, "time-pos") or 0) > 0.25, "real mpv starts advancing")
    press_button(serial, "PAUSE")
    wait(lambda: query(endpoint, "pause") is True and ui.paused(True), "explicit Pause reaches mpv")
    press_button(serial, "OTHER")
    wait(lambda: query(endpoint, "speed") == 1.25, "disconnect of an unrelated source leaves mpv active")
    assert ui.connected()
    ui.screenshot().save(output / "mpv-attached.png")

    before = serial.count()
    press_button(serial, "SWAP")
    wait(lambda: not ui.connected(), "MPV tab reports disconnection after ownership moves")
    wait(lambda: serial.has_codes(before, {"L0": 6799}), "group starts the new Internal script clock")
    assert query(endpoint, "pause") is True, "Internal Play reached the replaced mpv source"
    ui.screenshot().save(output / "internal-by-shortcut.png")

    press_button(serial, "JOIN")
    wait(ui.connected, "MPV reconnects after replacing Internal")
    wait(lambda: query(endpoint, "pause") is False, "new source receives the grouped Play")
    press_button(serial, "SAME")
    wait(lambda: query(endpoint, "speed") == 1.5, "repeat Connect preserves and controls the same mpv")
    press_button(serial, "STOP")
    wait(lambda: not ui.connected(), "Disconnect removes the active MPV source")
    assert query(endpoint, "pause") is False, "a later action affected a disconnected source"
    ui.screenshot().save(output / "mpv-disconnected.png")


def run(args):
    with tempfile.TemporaryDirectory(prefix="rfp-source-shortcuts-") as temporary, ExitStack() as stack:
        root = Path(temporary)
        config = root / "config"
        serial = SerialProbe(config, args.output)
        stack.callback(serial.close)
        profile = config / "rustyfunplayer/settings.json"
        runtime = root / "runtime"
        runtime.mkdir(mode=0o700)
        endpoint = root / "mpv.sock"
        media = create_media(root, "source shortcut fixture.wav")
        internal = root / "Internal motion.funscript"
        internal.write_text(
            json.dumps({"actions": [{"at": 0, "pos": 20}, {"at": 800, "pos": 80}, {"at": 12000, "pos": 80}]})
        )
        settings = json.loads(profile.read_text())
        settings.update(
            source_visible=True,
            mpv_endpoint=str(endpoint),
            mpv_auto_start=False,
            internal={"visible": False, "auto_connect": False},
            auto_skip={"enabled": False},
            sync={"duration": 0.5},
            motion={"L0": {"auto_home_enabled": False, "interpolation": "step"}},
            shortcuts={
                "buttons": [
                    chain("JOIN", ("MPV::Connection::Connect", None), (SET_PLAY_PAUSE, True)),
                    binding("PAUSE", SET_PLAY_PAUSE, False),
                    chain("OTHER", ("Internal::Connection::Disconnect", None), (SET_SPEED, 1.25)),
                    chain(
                        "SWAP",
                        ("Internal::Connection::Toggle", None),
                        (SET_PATH, str(internal)),
                        (SET_PLAY_PAUSE, True),
                    ),
                    chain("SAME", ("MPV::Connection::Connect", None), (SET_SPEED, 1.5)),
                    chain("STOP", ("MPV::Connection::Disconnect", None), (SET_PLAY_PAUSE, False)),
                ]
            },
        )
        settings["serial"].update(visible=True, dirty_only=False)
        profile.write_text(json.dumps(settings))
        env = dict(os.environ, XDG_CONFIG_HOME=str(config), XDG_RUNTIME_DIR=str(runtime))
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
        app = stack.enter_context(process([str(args.binary)], env, args.output / "app.log"))
        ui = Controls(set(), args.timeout)
        stack.callback(ui.display.close)
        try:
            exercise(ui, endpoint, serial, args.output)
            ui.close()
            ui.wait(lambda: app.poll() is not None, "application exits normally")
            assert app.returncode == 0
            ui.wait(lambda: serial.closed_sessions == 1, "Serial joins on shutdown")
            saved = json.loads(profile.read_text())
            assert saved["selected_source"] == "mpv" and not saved["internal"]["visible"]
        finally:
            if not ui.closed:
                ui.screenshot().save(args.output / "last-state.png")
    print("PASS native Serial source shortcuts switch real mpv and Internal in grouped action order")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--timeout", default=45.0, type=float)
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)
    run(options)
