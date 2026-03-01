#!/usr/bin/env python3
"""Exercise the pinned, unmodified ManagerBridge plugin through mpv and Serial."""

import argparse
import hashlib
import json
import os
import socket
import tempfile
from contextlib import ExitStack
from pathlib import Path
from urllib.error import URLError
from urllib.request import Request, urlopen

from mpv import execute, query
from serial_probe import SerialProbe
from smoke_media_shortcuts_x11 import binding
from smoke_shortcut_x11 import connect, press_button, process, wait_for_plugin
from smoke_vlc_x11 import create_media
from smoke_x11 import Controls, media_ready, wait_for_window_manager

SOURCE_HASH = "c8053b02a2a6ca87e0c5f8f48e871362b3321d51800957e13d79be8da85274e8"


def write_script(file, position, *, encoding="utf-8"):
    actions = [{"at": 0, "pos": position}, {"at": 120_000, "pos": position}]
    file.write_text(json.dumps({"actions": actions}), encoding=encoding)


def drive(ui, serial, endpoint, port, media, root, output):
    calls = []

    def call(route, body=None):
        data = None if body is None else json.dumps(body).encode("utf-8")
        request = Request(f"http://127.0.0.1:{port}/{route}", data, {"Content-Type": "application/json"})
        with urlopen(request, timeout=3) as response:
            result = json.load(response)
            calls.append({"route": route, "request": body, "response": result, "status": response.status})
            return result

    def ping():
        try:
            return call("ping") == {"name": "ManagerBridge", "version": "1"}
        except URLError:
            return False

    def expect(start, left, right, description):
        ui.wait(lambda: serial.has_codes(start, {"L0": left, "L1": right}), description)

    capture = output / "manager-bridge-running.png"
    try:
        ui.wait(lambda: media_ready(endpoint, duration=120), "real mpv is paused")
        execute(endpoint, ["set_property", "time-pos", "5.0000"])
        start = serial.count()
        connect(ui, endpoint, serial, output / "serial-connect-failure.png")
        execute(endpoint, ["set_property", "pause", False])
        ui.wait(lambda: query(endpoint, "pause") is False, "real mpv is playing")
        expect(start, 6199, 6499, "adjacent scripts reach both exact TCode values")
        wait_for_plugin(ui, capture)
        ui.wait(ping, "unchanged ManagerBridge listener")

        alternate = root / "manager version λ.funscript"
        write_script(alternate, 80, encoding="utf-16")
        load = {"mediaPath": str(media), "scripts": {"L0": str(alternate)}}
        start = serial.count()
        assert call("load", load) == {"ok": True}
        expect(start, 6799, 6499, "manager version replaces only L0 through the native parser")
        ui.screenshot().save(output / "manager-version-assigned.png")

        invalid = root / "invalid.funscript"
        invalid.write_text("{bad json", encoding="utf-8")
        start = serial.count()
        assert call("load", {"scripts": {"L0": str(invalid), "L1": str(root / "missing.funscript")}}) == {
            "ok": True
        }
        assert call("clear", {}) == {"ok": True}
        ui.wait(lambda: serial.count() >= start + 15, "empty and invalid requests leave playback alive")
        assert set(serial.stroke_codes(start, "L0")) == {6799}
        assert set(serial.stroke_codes(start, "L1")) == {6499}

        start = serial.count()
        assert call("clear", {"axes": ["L0", "Z9"]}) == {"ok": True}
        expect(start, 5000, 6499, "only the requested known axis returns to its configured home")
        ui.screenshot().save(output / "manager-axis-cleared.png")

        start = serial.count()
        assert call("load", load) == {"ok": True}
        expect(start, 6799, 6499, "the plugin can reassign a cleared axis")

        start = serial.count()
        press_button(serial, "RELOAD_L0")
        expect(start, 6199, 6499, "original repository assignment runs before the post-search callback")
        ui.wait(
            lambda: (
                "re-applied manager assignment after script search (2 set, 0 cleared)"
                in (output / "app.log").read_text()
            ),
            "unchanged plugin received the completed search for its scoped media",
        )
        ui.screenshot().save(output / "manager-repository-search.png")
    finally:
        (output / "manager-http.json").write_text(json.dumps(calls, indent=2) + "\n")


def exercise(args):
    source = args.plugin.read_bytes()
    assert hashlib.sha256(source).hexdigest() == SOURCE_HASH, "Expected the unmodified pinned ManagerBridge"
    with tempfile.TemporaryDirectory(prefix="rfp-manager-bridge-") as directory, ExitStack() as stack:
        root = Path(directory)
        config = root / "config"
        runtime = root / "runtime"
        runtime.mkdir(mode=0o700)
        profile = config / "rustyfunplayer"
        serial = SerialProbe(config, args.output)
        stack.callback(serial.close)
        plugins = profile / "Plugins"
        plugins.mkdir()
        installed = plugins / "ManagerBridge.cs"
        installed.write_bytes(source)
        with socket.socket() as reserve:
            reserve.bind(("127.0.0.1", 0))
            port = reserve.getsockname()[1]
        (plugins / "managerbridge.json").write_text(json.dumps({"port": port}) + "\n")
        endpoint = root / "mpv.sock"
        media = create_media(root, "manager bridge media.wav", duration=120)
        write_script(media.with_suffix(".funscript"), 70)
        write_script(media.with_suffix(".surge.funscript"), 75)
        settings_path = profile / "settings.json"
        settings = json.loads(settings_path.read_text())
        settings.update(
            source_visible=True,
            mpv_endpoint=str(endpoint),
            mpv_auto_start=False,
            auto_skip={"enabled": False},
            shortcuts={"buttons": [binding("RELOAD_L0", "Axis::ReloadScript", "L0")]},
            motion={
                "L0": {"auto_home_enabled": True, "home_delay": 0, "home_duration": 0.1},
                "L1": {"auto_home_enabled": False},
            },
        )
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
        app = stack.enter_context(process([args.binary.resolve()], env, args.output / "app.log"))
        ui = Controls(set(), args.timeout)
        stack.callback(ui.display.close)
        try:
            drive(ui, serial, endpoint, port, media, root, args.output)
            ui.close()
            ui.wait(lambda: app.poll() is not None, "normal application shutdown")
            ui.wait(lambda: serial.closed_sessions == 1, "the serial connection was closed")
            assert app.returncode == 0
            assert installed.read_bytes() == source
            with socket.socket() as probe:
                assert probe.connect_ex(("127.0.0.1", port)) != 0, "plugin listener survived shutdown"
        finally:
            if not ui.closed:
                ui.screenshot().save(args.output / "manager-last-state.png")
    print(f"PASS unchanged ManagerBridge {SOURCE_HASH}, native script read/assign/clear, Serial and shutdown")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--plugin", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=45)
    arguments = parser.parse_args()
    arguments.output.mkdir(parents=True, exist_ok=True)
    exercise(arguments)
