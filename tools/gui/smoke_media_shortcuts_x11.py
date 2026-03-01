#!/usr/bin/env python3
"""Verify built-in media shortcuts through native mpv and TCode without plugins."""

import argparse
import json
import os
import tempfile
import time
from contextlib import ExitStack
from pathlib import Path

from mpv import WireCapture, query
from serial_probe import SerialProbe
from smoke_shortcut_x11 import (
    HEADER,
    SettingsControls,
    action_divider,
    click_and_paint,
    connect,
    numeric_field_y,
    press_button,
    process,
)
from smoke_vlc_x11 import create_media
from smoke_x11 import Controls, media_ready, wait_for_window_manager

SEEK_TIME = "Media::Position::Time::Set"
SEEK_PERCENT = "Media::Position::Percent::Set"
PLAY_PAUSE = "Media::PlayPause::Toggle"
SET_PLAY_PAUSE = "Media::PlayPause::Set"
SET_PATH = "Media::Path::Set"
SET_AUTO_SKIP = "Media::AutoSkipToScriptStartEnabled::Set"
TOGGLE_AUTO_SKIP = "Media::AutoSkipToScriptStartEnabled::Toggle"
SET_AUTO_SKIP_OFFSET = "Media::AutoSkipToScriptStartOffset::Set"
AUTO_SKIP_OFFSET = 1.253
SET_SCRIPT_OFFSET = "Media::ScriptOffset::Set"
ADD_SCRIPT_OFFSET = "Media::ScriptOffset::Offset"
SET_LOOP_START = "Media::Loop::Start::Set"
SET_LOOP_END = "Media::Loop::End::Set"
SET_SPEED = "Media::Speed::Set"
ADD_SPEED = "Media::Speed::Offset"

CONFIGURED_BINDINGS = (
    ("OFFSET_SET", SET_SCRIPT_OFFSET, -15.0),
    ("OFFSET_ADD", ADD_SCRIPT_OFFSET, 15.0),
    ("LOOP_START", SET_LOOP_START, 7.5),
    ("LOOP_END", SET_LOOP_END, 9.0),
    ("LOOP_BOUNDS", "Media::Loop::Set", {"start": 3.5, "end": 12.75}),
    ("LOOP_RELATIVE", "Media::Loop::Set::FromMediaPositionOffset", {"start": 1.25, "end": 4.5}),
    ("SPEED_SET", SET_SPEED, 1.25),
    ("SPEED_ADD", ADD_SPEED, 0.25),
    ("SPEED_FLOOR", ADD_SPEED, -4.0),
    ("SPEED_SNAP", SET_SPEED, 1.005),
    ("PLAY", SET_PLAY_PAUSE, True),
    ("PAUSE", SET_PLAY_PAUSE, False),
    ("AUTO_ON", SET_AUTO_SKIP, True),
    ("AUTO_TOGGLE", TOGGLE_AUTO_SKIP, None),
    ("AUTO_OFFSET", SET_AUTO_SKIP_OFFSET, AUTO_SKIP_OFFSET),
    ("LOOP_CLEAR", "Media::Loop::Clear", None),
    ("LOAD_UNSET", SET_PATH, None),
    ("LOAD_CLEARED", SET_PATH, ""),
)


def binding(button, action, value=None):
    return {
        "button": button,
        "handle_repeating": False,
        "actions": [{"name": action, "value": value, "enabled": True}],
    }


def chain(button, *actions):
    return dict(
        binding(button, actions[0][0]),
        actions=[binding("", name, value)["actions"][0] for name, value in actions],
    )


def configure_percent(ui, output):
    ui.open_settings()
    panel = SettingsControls(set(), ui.wait.keywords["timeout"])
    try:
        wait = panel.wait
        wait(lambda: panel.screenshot().getpixel((200, 16)) == HEADER, "Settings paints")
        wait(panel.active, "Settings is focused")
        panel.select_shortcut_tab()
        panel.select_binding(1, output, "percent-binding-selected")
        click_and_paint(panel, output, (58, 457), (25, 305, 550, 410), "media-shortcut-actions")
        divider = action_divider(panel)
        assigned_y = divider - 43
        assigned = (28, assigned_y - 10, 430, assigned_y + 10)
        available = (40, divider + 34, 440, divider + 61)
        before = panel.screenshot()
        panel.click(197, divider + 18)
        panel.replace_text(SEEK_PERCENT)
        wait(lambda: panel.changed_region(before, available), "one filtered media action paints")
        click_and_paint(panel, output, (546, divider + 45), assigned, "media-percent-assigned")
        panel.click(474, assigned_y)
        field_y = numeric_field_y(panel)
        panel.click(286, field_y)
        wait(lambda: panel.screenshot().getpixel((202, field_y)) == (37, 99, 235), "number focused")
        panel.replace_text("75%")
        panel.press("Return")
        panel.press("Escape")
        wait(lambda: panel.screenshot().getpixel((10, 117)) == (248, 248, 248), "numeric dialog closes")
        panel.screenshot().save(output / "media-percent-configured.png")
        panel.dismiss()
        wait(lambda: panel.find_window() is None, "Settings closes")
    finally:
        if panel.find_window() is not None:
            panel.screenshot().save(output / "settings-last.png")
        panel.display.close()


def drive(ui, endpoint, serial, capture, output):
    wait = ui.wait
    wait(endpoint.exists, "real mpv IPC socket")
    wait(lambda: media_ready(endpoint), "real paused mpv media")
    connect(ui, endpoint, serial, output / "serial-connect-failure.png")
    wait(lambda: serial.has_codes(0, {"L0": 3200}), "initial assigned script uses the lower plateau")

    configure_percent(ui, output)

    # mpv can report the nearest decoded audio packet as its playback time.
    # Assert exact outbound command bytes independently via the wire capture.
    def at(target):
        actual = query(endpoint, "time-pos")
        return actual is not None and abs(actual - target) < 0.1

    def reported_positions(since):
        for row in capture.timeline_records():
            message = row["data"]
            if row["direction"] == "from_mpv" and row["time"] >= since and message.get("name") == "time-pos":
                position = message.get("data")
                if position is not None:
                    yield position

    def seek_to_early_plateau():
        previous = len(capture.frames())
        start = serial.count()
        requested_at = time.monotonic()
        press_button(serial, "TIME")
        expected = b'{ "command": ["set_property", "time-pos", "6.2500"] }\n'
        wait(lambda: expected in capture.frames()[previous:], "new exact time seek reached mpv")
        wait(
            lambda: "6.250000" in reported_positions(requested_at),
            "mpv reports the requested time before the decoded packet snap",
        )
        wait(lambda: serial.has_codes(start, {"L0": 3200}), "time seek returned to the lower plateau")

    start = serial.count()
    press_button(serial, "PERCENT")
    wait(lambda: capture.has_seek(22.5), "built-in percent seek reached the mpv wire")
    wait(lambda: at(22.5), "mpv is paused at 75%")
    wait(lambda: serial.has_codes(start, {"L0": 6799}), "percent seek uses the upper script plateau")

    seek_to_early_plateau()

    resumed_at = time.monotonic()
    press_button(serial, "TOGGLE")
    wait(lambda: query(endpoint, "pause") is False, "built-in toggle resumes playback")
    wait(
        lambda: any(float(position) > 6.4 for position in reported_positions(resumed_at)),
        "real mpv playback clock advances",
    )
    press_button(serial, "TOGGLE")
    wait(lambda: query(endpoint, "pause") is True, "built-in toggle pauses playback")
    ui.screenshot().save(output / "media-shortcuts.png")

    # A slow host can advance past the lower plateau before the pause arrives.
    # Time the offset assertions from a fresh, fixed playhead position.
    seek_to_early_plateau()

    start = serial.count()
    press_button(serial, "OFFSET_SET")
    wait(lambda: serial.has_codes(start, {"L0": 6799}), "negative script offset samples the later plateau")
    start = serial.count()
    press_button(serial, "OFFSET_ADD")
    wait(lambda: serial.has_codes(start, {"L0": 3200}), "relative script offset restores the earlier plateau")

    press_button(serial, "LOOP_START")
    press_button(serial, "LOOP_END")
    wait(lambda: capture.has_seek(7.5), "completing an absolute loop seeks to its start")

    def loop_start():
        # mpv can report a decoded audio timestamp from before the requested
        # frame after the earlier play/pause sequence. Wire checks stay exact.
        actual = query(endpoint, "time-pos")
        return actual if actual is not None and abs(actual - 7.5) < 0.3 else None

    decoded = wait(loop_start, "mpv settles near the absolute loop start")
    press_button(serial, "TOGGLE")
    end_of_loop = b'{ "command": ["set_property", "time-pos", "7.5000"] }\n'
    wait(lambda: capture.frames().count(end_of_loop) >= 2, "playing past the end seeks back to start")
    press_button(serial, "TOGGLE")
    wait(lambda: query(endpoint, "pause") is True, "playback pauses after looping")
    (output / "media-loop.json").write_text(json.dumps({"mpv_decoded_start": decoded}) + "\n")

    start = serial.count()
    press_button(serial, "OFFSET_SET")
    wait(lambda: serial.has_codes(start, {"L0": 6799}), "offset still applies after setting the loop")

    for button, rate in (("SPEED_SET", 1.25), ("SPEED_ADD", 1.5), ("SPEED_FLOOR", 0.01), ("SPEED_SNAP", 1.0)):
        press_button(serial, button)
        expected = f'{{ "command": ["set_property", "speed", "{rate:.4f}"] }}\n'.encode()
        wait(
            lambda expected=expected: expected in capture.frames(), f"exact speed {rate} reached the mpv wire"
        )
        wait(lambda rate=rate: query(endpoint, "speed") == rate, f"mpv reports speed {rate}")


def exercise_explicit_shortcuts(ui, endpoint, serial, capture, late_media, output):
    wait = ui.wait
    speed = b'{ "command": ["set_property", "speed", "1.0000"] }\n'

    def barrier():
        previous = capture.frames().count(speed)
        press_button(serial, "SPEED_SNAP")
        wait(lambda: capture.frames().count(speed) > previous, "later media shortcut reached mpv")

    path = query(endpoint, "path")
    for button in ("LOAD_UNSET", "LOAD_CLEARED"):
        first = len(capture.frames())
        press_button(serial, button)
        barrier()
        assert not any(b'"loadfile"' in frame for frame in capture.frames()[first:]), button
        assert ui.connected() and query(endpoint, "path") == path, button

    press_button(serial, "LOOP_BOUNDS")
    wait(lambda: capture.has_seek(3.5), "setting both absolute endpoints seeks to the start")
    wait(
        lambda: (decoded := query(endpoint, "time-pos")) is not None and abs(decoded - 3.5) < 0.3,
        "mpv reaches the paired loop start",
    )

    def observed_loop_start():
        after_seek = False
        for record in capture.timeline_records():
            message = record["data"]
            if record["direction"] == "to_mpv" and message.get("command") == [
                "set_property",
                "time-pos",
                "3.5000",
            ]:
                after_seek = True
            if after_seek and message.get("name") == "time-pos" and message.get("data") is not None:
                # The first observed jump sets the paused motion position.
                # mpv can then emit a nearby decoded audio timestamp.
                return float(message["data"])
        return None

    position = wait(observed_loop_start, "mpv reports the selected position to the motion owner")
    barrier()
    expected_relative = f'{{ "command": ["set_property", "time-pos", "{position - 1.25:.4f}"] }}\n'.encode()
    press_button(serial, "LOOP_RELATIVE")
    wait(lambda: expected_relative in capture.frames(), "setting both offsets uses observed media position")
    press_button(serial, "LOOP_CLEAR")
    barrier()

    for button, paused, value in (("PLAY", False, "no"), ("PAUSE", True, "yes")):
        frame = f'{{ "command": ["set_property", "pause", "{value}"] }}\n'.encode()
        previous = capture.frames().count(frame)
        press_button(serial, button)
        wait(
            lambda paused=paused: query(endpoint, "pause") is paused and ui.paused(paused),
            f"explicit {button}",
        )
        assert capture.frames().count(frame) == previous + 1
        press_button(serial, button)
        barrier()
        assert capture.frames().count(frame) == previous + 1, f"redundant {button} reached mpv"

    press_button(serial, "LOOP_CLEAR")
    press_button(serial, "OFFSET_ADD")
    press_button(serial, "AUTO_ON")
    press_button(serial, "AUTO_OFFSET")
    barrier()

    def use_delayed_media(button, *, native_escape=False):
        path = late_media[button]
        if native_escape:
            expected = (
                json.dumps(
                    {"command": ["loadfile", str(path)]}, ensure_ascii=False, separators=(",", ":")
                ).encode()
                + b"\n"
            )
        else:
            expected = f'{{ "command": ["loadfile", "{path}"] }}\n'.encode()
        press_button(serial, button)
        wait(lambda: expected in capture.frames(), "shortcut sends the exact media path")
        wait(lambda: query(endpoint, "path") == str(path), "mpv adopts the delayed script media")

    expected = b'{ "command": ["set_property", "time-pos", "9.2530"] }\n'
    use_delayed_media("LOAD_ON")
    wait(lambda: expected in capture.frames(), "Auto-skip uses the exact positive shortcut offset")
    ui.screenshot().save(output / "auto-skip-shortcut.png")

    press_button(serial, "AUTO_TOGGLE")
    barrier()
    previous = len(capture.frames())
    use_delayed_media("LOAD_OFF", native_escape=True)
    time.sleep(1.5)
    assert expected not in capture.frames()[previous:], "disabled Auto-skip sought the new media"

    before = ui.screenshot()
    ui.click(173, 152)
    wait(lambda: ui.changed_region(before, (230, 220, 350, 248)), "Auto-skip popup paints")
    ui.click(290, 235)
    ui.replace_text("-2.34", focus_point=(230, 235))
    ui.press("Return")
    ui.screenshot().save(output / "auto-skip-manual-offset.png")
    ui.press("Escape")
    press_button(serial, "AUTO_ON")
    barrier()
    use_delayed_media("LOAD_TYPED")
    wait(
        lambda: b'{ "command": ["set_property", "time-pos", "5.7000"] }\n' in capture.frames(),
        "Auto-skip uses the manually entered offset snapped to tenths",
    )
    press_button(serial, "AUTO_TOGGLE")
    press_button(serial, "OFFSET_SET")
    barrier()


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-media-shortcut-") as temporary, ExitStack() as stack:
        root = Path(temporary)
        config = root / "config"
        serial = SerialProbe(config, args.output)
        stack.callback(serial.close)
        runtime = root / "runtime"
        runtime.mkdir(mode=0o700)
        endpoint = root / "mpv.sock"
        gui_endpoint = root / "gui.sock"
        media = create_media(root, "media shortcut fixture.wav")
        late_media = {
            "LOAD_ON": media.with_stem("auto skip été enabled"),
            "LOAD_OFF": media.with_stem('auto skip été "disabled" \\ path'),
            "LOAD_TYPED": media.with_stem("auto skip été manually edited"),
        }
        for path in late_media.values():
            path.write_bytes(media.read_bytes())
            path.with_suffix(".funscript").write_text(
                json.dumps({"actions": [{"at": 8000, "pos": 20}, {"at": 28000, "pos": 80}]})
            )
        configured = (
            *CONFIGURED_BINDINGS,
            *((button, SET_PATH, str(path)) for button, path in late_media.items()),
        )
        settings_path = config / "rustyfunplayer/settings.json"
        settings = json.loads(settings_path.read_text())
        settings.update(
            source_visible=True,
            mpv_endpoint=str(gui_endpoint),
            mpv_auto_start=False,
            motion={"L0": {"auto_home_enabled": False}},
            shortcuts={
                "buttons": [
                    binding("TIME", SEEK_TIME, 6.25),
                    dict(binding("PERCENT", SEEK_PERCENT), actions=[]),
                    binding("TOGGLE", PLAY_PAUSE),
                    *(binding(*row) for row in configured),
                ]
            },
        )
        settings["serial"].update(visible=True, dirty_only=False)
        settings_path.write_text(json.dumps(settings))
        environment = dict(
            os.environ,
            XDG_CONFIG_HOME=str(config),
            XDG_STATE_HOME=str(root / "state"),
            XDG_RUNTIME_DIR=str(runtime),
            RFP_DOTNET=str(root / "unused-dotnet"),
            RFP_PLUGIN_HOST_DLL=str(root / "unused-plugin-host.dll"),
        )
        stack.enter_context(process(["openbox", "--sm-disable"], environment, args.output / "openbox.log"))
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
                environment,
                args.output / "mpv.log",
            )
        )
        capture = WireCapture(gui_endpoint, endpoint, record_timeline=True)
        stack.callback(capture.close)
        app = stack.enter_context(process([str(args.binary)], environment, args.output / "app.log"))
        ui = Controls(set(), args.timeout)
        stack.callback(ui.display.close)
        try:
            drive(ui, endpoint, serial, capture, args.output)
            exercise_explicit_shortcuts(ui, endpoint, serial, capture, late_media, args.output)
            ui.close()
            ui.wait(lambda: app.poll() is not None, "application exits normally")
            assert app.returncode == 0
            ui.wait(lambda: serial.closed_sessions == 1, "serial joins on shutdown")
        finally:
            (args.output / "mpv-wire.jsonl").write_bytes(capture.raw_bytes())
            capture.save_timeline(args.output / "mpv-timeline.jsonl")
            if not ui.closed:
                ui.screenshot().save(args.output / "last-screenshot.png")
        profile = json.loads(settings_path.read_text())
        assert profile["global_offset"] == -15.0, profile["global_offset"]
        assert profile["auto_skip"] == {"enabled": False, "offset": -23 * 0.1}
        saved = profile["shortcuts"]["buttons"]
        assert [entry["actions"] for entry in saved] == [
            binding("TIME", SEEK_TIME, 6.25)["actions"],
            binding("PERCENT", SEEK_PERCENT, 0.75)["actions"],
            binding("TOGGLE", PLAY_PAUSE)["actions"],
            *(binding(*row)["actions"] for row in configured),
        ], saved
    print("PASS native media shortcuts through real mpv and bounded Serial TCode without a C# helper")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=45)
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)
    exercise(options)
