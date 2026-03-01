#!/usr/bin/env python3
"""Exercise native VLC playback, TCode and the OS credential store in GPUI."""

import argparse
import base64
import json
import os
import socket
import tempfile
import urllib.error
import urllib.parse
import urllib.request
import wave
from contextlib import ExitStack
from pathlib import Path

from serial_probe import SerialProbe
from smoke_shortcut_x11 import connect_serial, press_button, process
from smoke_x11 import Controls, wait_for_window_manager

PASSWORD = "vlc-native-fixture"
VLC_DURATION_SECONDS = 300


def status(endpoint, **command):
    query = f"?{urllib.parse.urlencode(command)}" if command else ""
    request = urllib.request.Request(f"http://{endpoint}/requests/status.json{query}")
    request.add_header("Authorization", "Basic " + base64.b64encode(f":{PASSWORD}".encode()).decode())
    try:
        with urllib.request.urlopen(request, timeout=2) as response:
            return json.load(response)
    except (OSError, urllib.error.URLError):
        return {}


def create_media(directory, name="VLC & café.wav", duration=30):
    audio = directory / name
    with wave.open(str(audio), "wb") as clip:
        clip.setparams((1, 2, 8_000, 0, "NONE", "not compressed"))
        clip.writeframes(bytes(2 * 8_000 * duration))
    audio.with_suffix(".funscript").write_text(
        json.dumps(
            {
                "actions": [
                    {"at": 0, "pos": 20},
                    {"at": 10_000, "pos": 20},
                    {"at": 15_000, "pos": 80},
                    {"at": duration * 1_000, "pos": 80},
                ],
                "metadata": {"chapters": [{"name": "VLC", "startTime": "00:00:05", "endTime": "00:00:10"}]},
            }
        )
    )
    return audio


def masked_password(controls):
    region = controls.screenshot().crop((323, 145, 485, 154))
    return sum(count for count, color in region.getcolors(1500) if max(color) < 190) > 8


def fit_test_viewport(controls):
    controls.window.configure(height=760)
    controls.display.sync()
    controls.wait(lambda: controls.window.get_geometry().height == 760, "native test viewport")
    controls.wait(lambda: min(controls.screenshot().getpixel((500, 720))) > 225, "resized viewport painted")


def click_connect(controls):
    # Wait for the enabled button to paint its hover before pressing it.
    controls.move(450, 191)
    before = controls.screenshot().getpixel((17, 97))
    controls.move(28, 97)
    controls.wait(lambda: controls.screenshot().getpixel((17, 97)) != before, "painted Connect hover")
    controls.pointer_button(True)
    controls.pointer_button(False)
    controls.move(450, 191)


def drive_desktop(controls, endpoint, serial, output):
    wait = controls.wait
    wait(controls.painted, "native application painted")
    wait(lambda: status(endpoint).get("length") == VLC_DURATION_SECONDS, "real VLC opened the test media")
    fit_test_viewport(controls)
    wait(controls.locate_strips, "VLC controls and initial strips")
    assert not controls.connected()
    controls.screenshot().save(output / "vlc-empty-password.png")
    controls.click(372, 149)
    controls.replace_text(PASSWORD, focus_point=(440, 137))
    wait(lambda: masked_password(controls), "painted VLC password")
    click_connect(controls)
    wait(controls.connected, "VLC authenticated through native controls")
    chapter_pixel = 10 + round(580 * 7.5 / VLC_DURATION_SECONDS)
    wait(
        lambda: controls.screenshot().getpixel((chapter_pixel, controls.marker_y)) == (217, 68, 82),
        "adjacent VLC script populated the chapter strip",
    )
    controls.screenshot().save(output / "vlc-connected.png")
    serial_header = controls.output_y
    wait(lambda: serial.status(controls, serial_header, False), "disconnected serial output")
    start = serial.count()
    controls.click(25, serial_header + 36)
    wait(lambda: serial.status(controls, serial_header, True), "serial output connected")
    wait(lambda: serial.count() > start, "real serial frames")
    controls.click(controls.play_x, controls.play_y)
    wait(lambda: status(endpoint).get("state") == "playing", "GPUI resumed real VLC")
    wait(lambda: controls.paused(False), "painted VLC pause control")
    wait(lambda: serial.has_codes(start, {"L0": 3200}), "exact low TCode target")
    start = serial.count()
    # A long silent tail keeps the peer playing while guest rendering and
    # the motion owner catch up. Seek past the same low-to-high boundary.
    seek_pixel = 10 + round(580 * 25 / VLC_DURATION_SECONDS)
    controls.click(seek_pixel, controls.heatmap_y)
    wait(lambda: status(endpoint).get("time", 0) >= 20, "GPUI heatmap sought real VLC")
    wait(lambda: serial.has_codes(start, {"L0": 6799}), "exact high TCode target")
    controls.screenshot().save(output / "vlc-playing-serial.png")
    wait(lambda: controls.paused(False), "painted VLC pause control after seeking")
    controls.click(controls.play_x, controls.play_y)
    wait(lambda: status(endpoint).get("state") == "paused", "GPUI paused real VLC")
    controls.click(64, 99)


def verify_endpoint_round_trip(controls, port, output, serial=None):
    def password_glyphs():
        return controls.screenshot().crop((330, 145, 490, 154)).tobytes()

    def edit_port(value):
        if serial is None:
            controls.click(179, 149)
            controls.replace_text(str(value), focus_point=(115, 159), focus_color=(113, 135, 146))
        else:
            press_button(serial, "VLCORIGINAL" if value == port else "VLCALTERNATE")

    controls.move(470, 98)
    controls.wait(controls.source_auto_connect, "saved Auto-connect control painted")
    controls.click(64, 99)
    controls.move(470, 98)
    controls.wait(lambda: not controls.source_auto_connect(), "Auto-connect visibly disabled")
    controls.screenshot().save(output / "vlc-auto-connect-disabled.png")
    if serial is not None:
        fit_test_viewport(controls)
        controls.click(28, 97)
        controls.wait(controls.source_selected, "cleared playback before attaching the Serial shortcut input")
        connect_serial(controls, serial, output / "serial-restart-failure.png")
        controls.wait(lambda: masked_password(controls), "restarted peer has its own credential")
        click_connect(controls)
        controls.wait(controls.connected, "reconnected to the original peer")
        edit_port(1)
        controls.wait(lambda: not masked_password(controls), "different endpoint has no credential")
        assert controls.connected(), "editing the future endpoint interrupted the active VLC session"
    controls.click(28, 97)
    controls.wait(controls.source_selected, "manual disconnect before editing the peer")
    if serial is not None:
        edit_port(port)
    controls.wait(lambda: masked_password(controls), "existing credential remains masked")
    original_glyphs = password_glyphs()
    edit_port(1)
    controls.wait(lambda: not masked_password(controls), "new peer does not inherit the saved password")
    controls.click(372, 149)
    controls.wait(
        lambda: any(
            color == (37, 99, 235)
            for _, color in controls.screenshot().crop((284, 137, 570, 160)).getcolors(7000)
        ),
        "password field has keyboard focus",
    )
    controls.replace_text("second-peer-fixture")
    controls.wait(lambda: masked_password(controls), "second peer has its own entered password")
    edit_port(port)
    controls.click(450, 190)
    controls.wait(
        lambda: masked_password(controls) and password_glyphs() == original_glyphs,
        "returning to the saved peer restores its own credential",
    )
    try:
        click_connect(controls)
        controls.wait(controls.connected, "original peer accepts only its restored credential")
    except AssertionError:
        controls.screenshot().save(output / "vlc-endpoint-failed.png")
        raise
    controls.screenshot().save(output / "vlc-endpoint-round-trip.png")


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-vlc-desktop-") as temporary, ExitStack() as stack:
        directory = Path(temporary)
        with socket.socket() as listener:
            listener.bind(("127.0.0.1", 0))
            port = listener.getsockname()[1]
        endpoint = f"127.0.0.1:{port}"
        media = create_media(directory, duration=VLC_DURATION_SECONDS)
        configuration = directory / "config"
        runtime = directory / "runtime"
        runtime.mkdir(mode=0o700)
        serial = SerialProbe(configuration, args.output)
        stack.callback(serial.close)
        settings_file = configuration / "rustyfunplayer/settings.json"
        settings = json.loads(settings_file.read_text())
        settings.update(
            selected_source="vlc",
            source_expanded=True,
            source_scan={"delay_ms": 150, "interval_ms": 200},
            vlc={"visible": True, "endpoint": endpoint},
        )
        settings["serial"].update(visible=True, dirty_only=False)
        if args.endpoint_shortcut:
            from smoke_media_shortcuts_x11 import binding, chain

            action = "VLC::Endpoint::Set"
            settings["shortcuts"] = {
                "buttons": [
                    binding("VLCALTERNATE", action, "InterNetwork/127.0.0.1:1"),
                    chain("VLCORIGINAL", (action, f"Unspecified/{endpoint}"), (action, "[invalid]:12")),
                ]
            }
        settings_file.write_text(json.dumps(settings))
        environment = dict(os.environ, XDG_CONFIG_HOME=str(configuration), XDG_RUNTIME_DIR=str(runtime))
        peer_setup = dict(os.environ, XDG_CONFIG_HOME=str(directory / "vlc-config"))
        stack.enter_context(process(["openbox", "--sm-disable"], environment, args.output / "openbox.log"))
        wait_for_window_manager(args.timeout)
        stack.enter_context(
            process(
                [
                    args.vlc,
                    "--intf=dummy",
                    "--extraintf=http",
                    "--http-host=127.0.0.1",
                    f"--http-port={port}",
                    f"--http-password={PASSWORD}",
                    "--aout=dummy",
                    "--vout=dummy",
                    "--start-paused",
                    str(media),
                ],
                peer_setup,
                args.output / "vlc.log",
            )
        )
        app = stack.enter_context(process([str(args.binary)], environment, args.output / "app.log"))
        controls = Controls(set(), args.timeout)
        stack.callback(controls.display.close)
        try:
            drive_desktop(controls, endpoint, serial, args.output)
            controls.close()
            controls.wait(lambda: app.poll() is not None, "normal native desktop shutdown")
            assert app.returncode == 0
            controls.wait(lambda: serial.closed_sessions == 1, "serial output flushed and closed")
            contents = settings_file.read_text()
            assert PASSWORD not in contents
            saved = json.loads(contents)["vlc"]
            assert saved["saved_password"] and saved["auto_connect"] and saved["endpoint"] == endpoint
            restarted = stack.enter_context(
                process([str(args.binary)], environment, args.output / "restarted.log")
            )
            restored = Controls({controls.window.id}, args.timeout)
            stack.callback(restored.display.close)
            restored.wait(restored.connected, "VLC auto-connect with restored native credential")
            restored.screenshot().save(args.output / "vlc-restored.png")
            try:
                verify_endpoint_round_trip(
                    restored, port, args.output, serial if args.endpoint_shortcut else None
                )
            except AssertionError:
                restored.screenshot().save(args.output / "vlc-endpoint-failed.png")
                raise
            restored.close()
            restored.wait(lambda: restarted.poll() is not None, "restarted application closed normally")
            assert restarted.returncode == 0
            assert json.loads(settings_file.read_text())["vlc"]["saved_password"]
            if args.endpoint_shortcut:
                restored.wait(lambda: serial.closed_sessions == 2, "restored Serial closes normally")
                print("PASS native VLC endpoint shortcuts preserve live playback and separate credentials")
            print("PASS real native VLC → local script → serial TCode with credential restoration")
        finally:
            if not controls.closed:
                controls.screenshot().save(args.output / "vlc-last.png")
            serial.save()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=lambda path: Path(path).resolve(), required=True)
    parser.add_argument("--vlc", default="cvlc")
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=25.0)
    parser.add_argument("--endpoint-shortcut", action="store_true")
    arguments = parser.parse_args()
    arguments.output.mkdir(parents=True, exist_ok=True)
    exercise(arguments)
