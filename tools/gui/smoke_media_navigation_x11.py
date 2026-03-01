#!/usr/bin/env python3
"""Exercise Auto-skip and the AB loop through the native media toolbar and real mpv."""

import argparse
import json
import os
import tempfile
from contextlib import ExitStack
from pathlib import Path
from time import sleep

from mpv import WireCapture, execute, query
from smoke_shortcut_x11 import process
from smoke_vlc_x11 import create_media
from smoke_websocket_x11 import prepare_view
from smoke_x11 import Controls, media_ready, wait_for_window_manager

LOOP_X = 208
AUTO_SKIP_X = 172


def seek_count(wire, seconds):
    message = f'{{ "command": ["set_property", "time-pos", "{seconds:.4f}"] }}\n'.encode()
    return wire.frames().count(message)


def positioned(endpoint, seconds):
    actual = query(endpoint, "time-pos")
    # mpv's paused audio position is quantized to a decoder packet.
    # The application's outgoing seek commands are checked byte-for-byte.
    return actual is not None and abs(actual - seconds) < 0.2


def menu_choice(controls, item, *, clear_disabled=False):
    toolbar_y = controls.play_y
    panel = (LOOP_X - 8, toolbar_y + 78, LOOP_X + 80, toolbar_y + 112)
    controls.move(LOOP_X, toolbar_y)
    before = controls.screenshot()
    controls.click(LOOP_X, toolbar_y)
    controls.wait(lambda: controls.changed_region(before, panel), "media loop dropdown opened")

    # Clear is disabled before setting the first endpoint. Navigation skips it.
    for _ in range(item + 1 - clear_disabled):
        controls.press("Down")
    controls.press("Return")
    controls.move(588, 500)
    controls.wait(lambda: not controls.changed_region(before, panel), "media loop dropdown closed")


def active_loop(controls):
    y = controls.play_y
    colors = controls.screenshot().crop((LOOP_X - 16, y - 12, LOOP_X + 16, y + 12)).getcolors(1024)
    return any(color == (0, 140, 26) for _, color in colors)


def drive(controls, endpoint, wire, output):
    wait = controls.wait
    prepare_view(controls)
    wait(lambda: media_ready(endpoint), "real paused mpv ready")
    controls.click(25, 99)
    wait(controls.connected, "native mpv source attached")
    wait(lambda: seek_count(wire, 6.0) == 1, "auto-skip to exact 8s script start minus 2s")
    wait(lambda: positioned(endpoint, 6), "auto-skip reached the backend")
    duration = query(endpoint, "duration")
    wait(lambda: controls.seeked(6.0, duration), "desktop observed the auto-skip")
    wire_before = seek_count(wire, 6.0)

    def seek(seconds):
        execute(endpoint, ["set_property", "time-pos", str(seconds)])
        wait(lambda: positioned(endpoint, seconds), f"real mpv positioned at {seconds}s")
        controls.move(588, 500)
        wait(lambda: controls.seeked(seconds, duration), f"desktop observed {seconds}s")

    menu_choice(controls, 1, clear_disabled=True)
    seek(9)
    menu_choice(controls, 2)
    wait(lambda: seek_count(wire, 6.0) == wire_before + 1, "B immediately returned to exact A")
    wait(lambda: active_loop(controls), "active AB indicator")
    wait(lambda: controls.seeked(6.0, duration), "desktop observed the return to A")
    sleep(0.25)
    assert seek_count(wire, 6.0) == wire_before + 1, "paused playback kept seeking to A"
    controls.screenshot().save(output / "active-loop.png")
    controls.click(controls.play_x, controls.play_y)
    wait(lambda: query(endpoint, "pause") is False, "playback resumed inside AB loop")
    wait(lambda: seek_count(wire, 6.0) >= wire_before + 2, "playing crossed B and returned to A")
    controls.click(controls.play_x, controls.play_y)
    wait(lambda: query(endpoint, "pause") is True, "paused inside repeat")

    seek(8)
    menu_choice(controls, 3, clear_disabled=not active_loop(controls))
    wait(lambda: wire.has_seek(7.0), "Repeat chapter selected the exact start")
    menu_choice(controls, 0)
    wait(lambda: not active_loop(controls), "Clear deactivated AB")
    count = len(wire.frames())
    seek(11)
    assert len(wire.frames()) == count, "clear left a deferred loop seek"

    click = (AUTO_SKIP_X, controls.play_y)
    before = controls.screenshot()
    controls.click(*click)
    wait(
        lambda: controls.changed_region(
            before, (AUTO_SKIP_X - 10, click[1] + 20, AUTO_SKIP_X + 110, click[1] + 100)
        ),
        "Auto-skip popup painted",
    )
    controls.screenshot().save(output / "auto-skip.png")


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-media-nav-") as temporary, ExitStack() as stack:
        directory = Path(temporary)
        endpoint, proxy = directory / "mpv.sock", directory / "gui.sock"
        media = create_media(directory, "navigation fixture.wav")
        media.with_suffix(".funscript").write_text(
            json.dumps(
                {
                    "actions": [{"at": 8000, "pos": 20}, {"at": 10000, "pos": 80}, {"at": 30000, "pos": 20}],
                    "metadata": {
                        "chapters": [{"name": "Loop chapter", "startTime": "00:00:07", "endTime": "00:00:09"}]
                    },
                }
            )
        )
        settings = directory / "config" / "rustyfunplayer" / "settings.json"
        settings.parent.mkdir(parents=True)
        settings.write_text(
            json.dumps(
                {
                    "source_visible": True,
                    "mpv_endpoint": str(proxy),
                    "mpv_auto_start": False,
                    "auto_skip": {"enabled": True, "offset": -2.0},
                }
            )
        )
        runtime = directory / "runtime"
        runtime.mkdir(mode=0o700)
        env = dict(os.environ, XDG_CONFIG_HOME=str(settings.parent.parent), XDG_RUNTIME_DIR=str(runtime))
        stack.enter_context(process(["openbox", "--sm-disable"], env, args.output / "openbox.log"))
        wait_for_window_manager(args.timeout)
        stack.enter_context(
            process(
                [
                    "mpv",
                    "--no-config",
                    "--pause",
                    "--ao=null",
                    "--vo=null",
                    f"--input-ipc-server={endpoint}",
                    str(media),
                ],
                env,
                args.output / "mpv.log",
            )
        )
        wire = WireCapture(proxy, endpoint)
        stack.callback(wire.close)
        app = stack.enter_context(process([str(args.binary)], env, args.output / "app.log"))
        controls = Controls(set(), args.timeout)
        stack.callback(controls.display.close)
        try:
            drive(controls, endpoint, wire, args.output)
            controls.press("Escape")
            controls.close()
            controls.wait(lambda: app.poll() is not None, "native application closed")
            assert app.returncode == 0
            controls.wait(wire.client_eof.is_set, "command stream reached EOF")
            persisted = json.loads(settings.read_text())
            assert persisted["auto_skip"] == {"enabled": True, "offset": -2.0}
        finally:
            if not controls.closed:
                controls.screenshot().save(args.output / "last-state.png")
            (args.output / "gui-wire.jsonl").write_bytes(wire.raw_bytes())
    print("PASS native Auto-skip and AB loop with real mpv and exact IPC seeks")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=lambda path: Path(path).resolve())
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--timeout", type=float, default=45.0)
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)
    exercise(options)
