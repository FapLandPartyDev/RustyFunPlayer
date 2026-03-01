"""Witness a persisted custom device in the real Settings and Serial playback."""
import argparse
import json
import os
import socket
import time
import tempfile
from contextlib import ExitStack
from pathlib import Path

from mpv import execute
from serial_probe import SerialProbe
from smoke_shortcut_x11 import HEADER, SettingsControls, process
from smoke_vlc_x11 import create_media
from smoke_x11 import Controls, media_ready, wait_for_window_manager


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="mfp-device-wire-") as temporary, ExitStack() as stack:
        folder = Path(temporary)
        endpoint = folder / "mpv.sock"
        config = folder / "config"
        serial = SerialProbe(config, args.output)
        stack.callback(serial.close)
        media = create_media(folder, "Profile alias.wav", 30)
        media.with_suffix(".fixture.funscript").write_text(json.dumps({
            "actions": [
                {"at": 0, "pos": 20}, {"at": 10000, "pos": 20},
                {"at": 15000, "pos": 80}, {"at": 30000, "pos": 80},
            ],
        }))
        settings_file = config / "multifunplayer/settings.json"
        settings = json.loads(settings_file.read_text())
        profile = {
            "Name": "Fixture custom",
            "OutputPrecision": 3,
            "Axes": [{
                "Name": "L0", "FriendlyName": " Fixture stroke ", "Enabled": not args.axisless,
                "DefaultValue": 0.3333333333333333, "FunscriptNames": ["fixture"],
            }],
        }
        settings.update(
            source_visible=True, source_expanded=False, mpv_endpoint=str(endpoint),
            mpv_auto_start=False, auto_skip={"enabled":False},
            devices={"selected":"Fixture custom", "custom":[profile]},
            sync={"duration": 0.5}, motion={"L0": {"auto_home_enabled":False}},
        )
        settings["serial"].update(visible=True, dirty_only=False)
        if args.axisless:
            listener = stack.enter_context(socket.socket())
            listener.bind(("127.0.0.1", 0))
            listener.listen()
            listener.setblocking(False)
            settings["output_scan"] = {"delay_ms":100, "interval_ms":100}
            settings["tcp"] = {"visible":True, "auto_connect":True,
                               "host":"127.0.0.1", "port":listener.getsockname()[1]}
        settings_file.write_text(json.dumps(settings))
        env = dict(os.environ, XDG_CONFIG_HOME=str(config), XDG_CACHE_HOME=str(folder / "cache"))
        stack.enter_context(process(["openbox", "--sm-disable"], env, args.output / "openbox.log"))
        wait_for_window_manager(args.timeout)
        stack.enter_context(process(
            ["mpv", "--no-config", "--vo=null", "--ao=null", "--pause", f"--input-ipc-server={endpoint}", str(media)],
            env, args.output / "mpv.log",
        ))
        app = stack.enter_context(process([str(args.binary)], env, args.output / "app.log"))
        ui = Controls(set(), args.timeout)
        stack.callback(ui.display.close)
        wait = ui.wait

        def took(after, wire):
            with serial.lock:
                return any(
                    frame["data"].split("I", 1)[0].rstrip() == wire
                    for frame in serial.frames[after:]
                )

        try:
            wait(ui.painted, "native compact main window painted")
            wait(lambda: media_ready(endpoint), "real local mpv ready")
            execute(endpoint, ["set_property", "time-pos", "2"])
            ui.click(26, 97)
            wait(ui.connected, "native MPV connected")
            header = 415 if args.axisless else ui.window.get_geometry().height - 65
            wait(lambda: serial.status(ui, header, False), "native Serial footer painted")
            ui.click(27, header + 36)
            if args.axisless:
                time.sleep(1.5)
                assert serial.count() == 0
                assert serial.status(ui, header, False)
                try:
                    connection, _ = listener.accept()
                except BlockingIOError:
                    pass
                else:
                    connection.close()
                    raise AssertionError("Axisless recovery accepted a TCP auto-connect")
            else:
                wait(lambda: serial.status(ui, header, True), "real PTY connected")
                wait(lambda: took(0, "L0320"), "custom extension and configured three-digit precision")
                start = serial.count()
                execute(endpoint, ["set_property", "time-pos", "20"])
                wait(lambda: took(start, "L0679"), "custom axis uses loaded script after seek")
            ui.screenshot().save(args.output / "playing.png")
            ui.open_settings()
            panel = SettingsControls(set(), args.timeout)
            stack.callback(panel.display.close)
            panel.wait(lambda: panel.screenshot().getpixel((200, 16)) == HEADER, "native Settings painted")
            before = panel.screenshot()
            panel.click(150, 52)
            panel.wait(lambda: panel.changed_region(before, (50, 77, 470, 275)), "Device settings painted")
            panel.screenshot().save(args.output / "device.png")
            before_focus = panel.screenshot()
            panel.click(431, 256)
            panel.wait(lambda: panel.changed_region(before_focus, (402, 249, 474, 264)),
                       "default field entered edit mode")
            panel.click(107, 256)
            panel.click(344, 199)
            if not args.axisless:
                panel.click(100, 256)
                panel.replace_text("Updated stroke")
                panel.press("Return")
                panel.click(344, 199)
                profile["Axes"][0]["FriendlyName"] = "Updated stroke"
            panel.screenshot().save(args.output / "device-after-fields.png")
            panel.close()
            panel.wait(lambda: panel.find_window() is None, "Settings dismissed")
            ui.close()
            wait(lambda: app.poll() is not None, "app saved custom profile and closed")
            assert app.returncode == 0
            if args.axisless:
                assert serial.count() == 0 and serial.closed_sessions == 0
            else:
                wait(lambda: serial.closed_sessions == 1, "Serial descriptor released")
            output = json.loads(settings_file.read_text())
            assert output["devices"]["selected"] == profile["Name"]
            assert output["devices"]["custom"][0]["Axes"] == profile["Axes"]
        finally:
            if not ui.closed:
                ui.screenshot().save(args.output / "last.png")
            serial.save()
    if args.axisless:
        print("PASS axisless device preview, recovery settings and zero Serial or TCP motion")
    else:
        print("PASS native custom-axis alias, three-digit TCode, Device settings and profile persistence")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--axisless", action="store_true")
    parser.add_argument("--timeout", type=float, default=45)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    exercise(args)
