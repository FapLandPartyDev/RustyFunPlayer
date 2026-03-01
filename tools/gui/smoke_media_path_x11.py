#!/usr/bin/env python3
"""Exercise media path rules and URL-to-file mapping over native mpv and serial."""

import argparse
import functools
import json
import os
import re
import tempfile
from contextlib import ExitStack, suppress
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from threading import Thread

from mpv import query
from serial_probe import SerialProbe
from smoke_shortcut_x11 import process
from smoke_sync_x11 import marked_rows, seek
from smoke_vlc_x11 import create_media
from smoke_websocket_x11 import prepare_view
from smoke_x11 import Controls, wait_for_window_manager

LOW, HIGH = 3200, 6799
MAP_X, MODIFIERS_X = 136, 100


def replace_rule(find, replace):
    return {
        "kind": "find_replace",
        "find": str(find),
        "replace": str(replace),
        "match_case": True,
        "use_regular_expressions": False,
    }


def first_motion(controls, serial, after, target):
    controls.wait(lambda: target in serial.stroke_codes(after), f"first script target {target}")


def open_modifiers(controls):
    before = controls.screenshot()
    controls.click(MODIFIERS_X, controls.play_y)
    controls.wait(
        lambda: controls.changed_region(before, (20, 360, 40, 400)),
        "media path modifiers dialog opened",
    )


def close_modifiers(controls, before):
    controls.press("Escape")
    controls.wait(
        lambda: controls.screenshot().getpixel((20, 380)) == before.getpixel((20, 380)),
        "media path modifiers dialog closed",
    )


def drive(controls, endpoint, serial, remote, primary, alternate, output):
    wait = controls.wait
    header = prepare_view(controls)

    def remote_ready():
        try:
            return (query(endpoint, "duration") or 0) > 29 and query(endpoint, "pause") is True
        except (FileNotFoundError, ConnectionRefusedError, TimeoutError):
            return False

    wait(remote_ready, "real paused HTTP mpv ready")
    controls.click(25, 99)
    wait(controls.connected, "real mpv connected")
    controls.click(25, header + 36)
    wait(lambda: SerialProbe.status(controls, header, True), "serial output connected")
    seek(controls, endpoint, serial, 5, 5000)
    assert query(endpoint, "path") == remote
    controls.click(MAP_X, controls.play_y)
    wait(
        lambda: controls.screenshot().getpixel((500, 343)) == (255, 255, 255),
        "map media file dialog surface",
    )
    controls.screenshot().save(output / "map-file.png")
    controls.click(200, 370)
    controls.replace_text(str(primary), focus_point=(97, 370))
    start = serial.count()
    controls.click(470, 413)
    first_motion(controls, serial, start, LOW)
    assert query(endpoint, "path") == remote
    seek(controls, endpoint, serial, 20, HIGH)
    seek(controls, endpoint, serial, 5, LOW)
    controls.move(590, 500)
    controls.screenshot().save(output / "mapped.png")

    background = controls.screenshot()
    open_modifiers(controls)

    def rows():
        return marked_rows(controls, 530, 550, (198, 40, 40), 200)

    wait(lambda: len(rows()) == 1, "one existing mapping rule")
    controls.screenshot().save(output / "modifiers-first-rule.png")
    add_y = rows()[0] + 115
    controls.click(300, add_y)
    wait(
        lambda: controls.screenshot().getpixel((299, add_y + 28)) == (255, 255, 255),
        "add modifier menu opened",
    )
    controls.move(327, add_y + 34)
    wait(
        lambda: controls.screenshot().getpixel((378, add_y + 34)) == (229, 229, 229),
        "Find/Replace add action",
    )
    controls.click(326, add_y + 34)
    wait(lambda: len(rows()) == 2, "two Find/Replace cards")
    _, second = rows()
    controls.click(175, second + 22)
    controls.replace_text(str(primary), focus_point=(62, second + 22))
    controls.click(175, second + 48)
    controls.replace_text(str(alternate), focus_point=(62, second + 48))
    controls.press("Tab")
    controls.screenshot().save(output / "modifiers-ordered.png")
    start = serial.count()
    close_modifiers(controls, background)
    first_motion(controls, serial, start, HIGH)
    assert query(endpoint, "path") == remote

    background = controls.screenshot()
    open_modifiers(controls)
    wait(lambda: len(rows()) == 2, "ordered rules reopened")
    first, second = rows()
    first_field = (75, first + 16, 355, first + 30)
    before = controls.screenshot()
    controls.move(496, second)
    wait(
        lambda: controls.changed_region(before, (488, second - 8, 504, second + 8)),
        "Move up hovered",
    )
    controls.click(496, second)
    wait(lambda: controls.changed_region(before, first_field), "rule order changed before dialog close")
    start = serial.count()
    close_modifiers(controls, background)
    first_motion(controls, serial, start, LOW)

    background = controls.screenshot()
    open_modifiers(controls)
    wait(lambda: len(rows()) == 2, "reordered rules reopened")
    controls.click(536, rows()[0])
    wait(lambda: len(rows()) == 1, "removed the inert leading rule")
    close_modifiers(controls, background)
    seek(controls, endpoint, serial, 20, HIGH)
    assert query(endpoint, "path") == remote


class MediaFile(BaseHTTPRequestHandler):
    def __init__(self, *args, content, **kwargs):
        self.content = content
        super().__init__(*args, **kwargs)

    def log_message(self, *_):
        pass

    def do_GET(self):
        if self.path != "/remote.wav":
            self.send_error(404)
            return
        total = len(self.content)
        offset, end = 0, total - 1
        header = self.headers.get("Range")
        if header is not None:
            match = re.fullmatch(r"bytes=(\d+)-(\d*)", header)
            if match is None or int(match[1]) > end:
                self.send_error(416)
                return
            offset = int(match[1])
            if match[2]:
                end = min(end, int(match[2]))
            if end < offset:
                self.send_error(416)
                return
        self.send_response(206 if header else 200)
        self.send_header("Content-Type", "audio/wav")
        self.send_header("Accept-Ranges", "bytes")
        self.send_header("Content-Length", str(end - offset + 1))
        if header:
            self.send_header("Content-Range", f"bytes {offset}-{end}/{total}")
        self.end_headers()
        with suppress(BrokenPipeError, ConnectionResetError):
            self.wfile.write(self.content[offset : end + 1])


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-media-path-") as temporary, ExitStack() as stack:
        directory = Path(temporary)
        endpoint = directory / "mpv.sock"
        serve = directory / "http"
        serve.mkdir()
        content = create_media(serve, "remote.wav").read_bytes()
        primary = create_media(directory, "mapped.wav")
        alternate = create_media(directory, "alternate.wav")
        script = alternate.with_suffix(".funscript")
        inverted = json.loads(script.read_text())
        for action in inverted["actions"]:
            action["pos"] = 100 - action["pos"]
        script.write_text(json.dumps(inverted))
        http = stack.enter_context(
            ThreadingHTTPServer(("127.0.0.1", 0), functools.partial(MediaFile, content=content))
        )
        server = Thread(target=http.serve_forever, name="mpv-http-fixture")
        server.start()
        stack.callback(server.join)
        stack.callback(http.shutdown)
        remote = f"http://127.0.0.1:{http.server_address[1]}/remote.wav"

        configuration = directory / "config"
        serial = SerialProbe(configuration, args.output)
        stack.callback(serial.close)
        settings_file = configuration / "rustyfunplayer" / "settings.json"
        settings = json.loads(settings_file.read_text())
        settings.update(
            source_visible=True,
            mpv_endpoint=str(endpoint),
            mpv_auto_start=False,
            motion={"L0": {"auto_home_enabled": False, "interpolation": "step"}},
        )
        settings["serial"].update(visible=True, dirty_only=False)
        settings_file.write_text(json.dumps(settings))
        runtime = directory / "runtime"
        runtime.mkdir(mode=0o700)
        env = dict(
            os.environ,
            XDG_CONFIG_HOME=str(configuration),
            XDG_RUNTIME_DIR=str(runtime),
            DBUS_SESSION_BUS_ADDRESS=f"unix:path={directory}/no-desktop-portal",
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
                    remote,
                ],
                env,
                args.output / "mpv.log",
            )
        )
        try:
            for phase in ("app", "restart"):
                with ExitStack() as lifetime:
                    app = lifetime.enter_context(
                        process([str(args.binary)], env, args.output / f"{phase}.log")
                    )
                    controls = Controls(set(), args.timeout)
                    lifetime.callback(controls.display.close)
                    try:
                        if phase == "app":
                            drive(controls, endpoint, serial, remote, primary, alternate, args.output)
                        else:
                            # Reconnection uses the saved rule, with the HTTP source untouched.
                            header = prepare_view(controls)
                            controls.click(25, 99)
                            controls.wait(controls.connected, "real mpv reconnected")
                            if not SerialProbe.status(controls, header, True):
                                controls.click(25, header + 36)
                            controls.wait(
                                lambda controls=controls, header=header: SerialProbe.status(
                                    controls, header, True
                                ),
                                "serial reconnected",
                            )
                            seek(controls, endpoint, serial, 5, LOW)
                            seek(controls, endpoint, serial, 20, HIGH)
                            assert query(endpoint, "path") == remote
                            controls.screenshot().save(args.output / "restored.png")
                        controls.close()
                        controls.wait(lambda app=app: app.poll() is not None, "application closed")
                        assert app.returncode == 0
                        saved = json.loads(settings_file.read_text())
                        assert saved["media_path_modifiers"] == [replace_rule(remote, primary)]
                    finally:
                        if not controls.closed:
                            controls.screenshot().save(args.output / f"{phase}-last-state.png")
        finally:
            serial.save()
    print("PASS native media path mapping and rule ordering with real HTTP mpv and exact serial output")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=lambda path: Path(path).resolve())
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--timeout", default=45.0, type=float)
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)
    exercise(options)
