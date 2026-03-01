"""Drive real mpv and Serial while opening and dismissing the native Serial popup."""

import argparse
import json
import os
import tempfile
import time
from contextlib import ExitStack
from pathlib import Path

from mpv import WireCapture, execute, query
from serial_advanced import capture_window, find_popup
from serial_probe import SerialProbe, select_output
from smoke_mpv_auto_x11 import start_mpv
from smoke_shortcut_x11 import connect_serial, process
from smoke_vlc_x11 import create_media
from smoke_x11 import Controls, media_ready, wait_for, wait_for_window_manager


def open_popup(ui, output):
    header = ui.output_y
    ui.click(224, header + 86)
    popup = ui.wait(lambda: find_popup(ui), "native Advanced Serial popup")
    ui.wait(
        lambda: getattr(ui.display.get_input_focus().focus, "id", None) == popup.id,
        "native popup's keyboard focus",
    )
    old = ui.wait(lambda: capture_window(popup), "painted native popup").crop((2, 243, 20, 264))
    main = ui.window
    ui.window = popup
    try:
        ui.click(11, 250)
        ui.move(120, 250)
        updated = ui.wait(
            lambda: (
                (paint := capture_window(popup)) is not None
                and paint.crop((2, 243, 20, 264)).tobytes() != old.tobytes()
                and paint
            ),
            "native popup edits the offline serial port",
        )
        updated.save(output / "serial-popup.png")
    finally:
        ui.window = main


def exercise(args):
    output = args.output
    with tempfile.TemporaryDirectory(prefix="rfp-media-owner-") as temporary, ExitStack() as stack:
        root = Path(temporary)
        config = root / "config"
        runtime = root / "runtime"
        runtime.mkdir(mode=0o700)
        environment = dict(
            os.environ,
            XDG_CONFIG_HOME=str(config),
            XDG_RUNTIME_DIR=str(runtime),
            XDG_STATE_HOME=str(root / "state"),
        )
        endpoint = root / "real.sock"
        frontend = root / "frontend.sock"
        serial = SerialProbe(config, output)
        stack.callback(serial.close)
        first = create_media(root, "first.wav")
        second = create_media(root, "second.wav")
        replacement = second.with_suffix(".funscript")
        script = json.loads(replacement.read_text())
        for action in script["actions"]:
            if action["pos"] == 80:
                action["pos"] = 70
        replacement.write_text(json.dumps(script))
        profile = config / "rustyfunplayer/settings.json"
        settings = json.loads(profile.read_text())
        settings["serial"].update(visible=True, dirty_only=False, offload_elapsed_time=True)
        settings.update(
            allow_window_resize=True,
            source_visible=True,
            mpv_endpoint=str(frontend),
            mpv_auto_connect=True,
            mpv_auto_start=False,
            auto_skip={"enabled": False},
            serial_instances={"1": {"visible": True, "expanded": True}},
            motion={"L0": {"interpolation": "step", "auto_home_enabled": False}},
        )
        profile.write_text(json.dumps(settings))
        stack.enter_context(process(["openbox", "--sm-disable"], environment, output / "openbox.log"))
        wait_for_window_manager(args.timeout)
        stack.enter_context(start_mpv(first, endpoint, environment, output / "mpv.log"))
        # This single-client recorder needs a live upstream before the GUI's
        # automatic connection can open its frontend socket.
        wait_for(lambda: media_ready(endpoint), "real mpv audio is ready", timeout=args.timeout)
        capture = WireCapture(frontend, endpoint, record_timeline=True)
        stack.callback(capture.close)
        app = stack.enter_context(process([str(args.binary)], environment, output / "app.log"))
        ui = Controls(set(), args.timeout)
        stack.callback(ui.display.close)
        stages = []
        try:
            ui.wait(lambda: capture.frames() and ui.connected(), "desktop connected and observing real mpv")
            ui.window.configure(x=44, y=40, height=920)
            ui.display.sync()
            ui.wait(lambda: ui.window.get_geometry().height == 920, "desktop viewport resized")
            ui.wait(ui.locate_strips, "painted timeline")
            connect_serial(ui, serial, output / "serial-failure.png")
            execute(endpoint, ["set_property", "time-pos", 2])
            ui.wait(lambda: ui.seeked(2, 30), "painted initial 2-second seek")
            ui.wait(lambda: serial.stroke_codes(0)[-5:] == [3200] * 5, "initial exact Serial plateau")
            ui.screenshot().save(output / "before-popup.png")
            select_output(ui, ui.output_y, 1)
            if not SerialProbe.settings_expanded(ui, ui.output_y):
                ui.click(571, ui.output_y + 36)
            ui.wait(lambda: SerialProbe.settings_expanded(ui, ui.output_y), "offline Serial settings")
            top, _ = ui.heatmap_bounds
            labels = (225, top - 45, 384, top - 12)
            for visit in range(args.visits):
                open_popup(ui, output)
                execute(endpoint, ["set_property", "pause", False])
                assert query(endpoint, "pause") is False
                closed_at = time.monotonic()
                ui.press("Escape")
                execute(endpoint, ["set_property", "pause", True])
                assert query(endpoint, "pause") is True
                ui.wait(lambda: find_popup(ui) is None, "closed native Advanced Serial popup")
                before = ui.screenshot()
                requested_at = time.monotonic()
                target, code = (second, 6199) if visit % 2 == 0 else (first, 6799)
                execute(endpoint, ["loadfile", str(target)])
                ui.wait(
                    lambda target=target: media_ready(endpoint) and query(endpoint, "path") == str(target),
                    "real mpv replaced its media",
                )
                execute(endpoint, ["set_property", "time-pos", 20])
                visit_report = {
                    "visit": visit,
                    "closedAt": closed_at,
                    "requestedAt": requested_at,
                    "media": target.name,
                    "peerPosition": query(endpoint, "time-pos"),
                    "serialCode": code,
                }
                stages.append(visit_report)
                ui.wait(lambda: ui.paused(True), "desktop painted mpv pause after closing the popup")
                ui.wait(
                    lambda before=before: ui.changed_region(before, labels),
                    "desktop painted the replacement media labels",
                )
                ui.wait(lambda: ui.seeked(20, 30), "desktop painted the replacement media time")
                painted_at = time.monotonic()
                marked_at = serial.count()
                ui.wait(
                    lambda marked_at=marked_at, code=code: serial.stroke_codes(marked_at)[-5:] == [code] * 5,
                    "replacement media script drives exact Serial",
                )
                visit_report["paintedAt"] = painted_at
                visit_report["checkedAt"] = time.monotonic()
                ui.screenshot().save(output / f"after-popup-{visit}.png")
                execute(endpoint, ["set_property", "time-pos", 2])
                ui.wait(lambda: ui.seeked(2, 30), "desktop stays responsive to a new seek")
                ui.wait(lambda: serial.stroke_codes(0)[-5:] == [3200] * 5, "Serial returns to low plateau")
            execute(endpoint, ["quit"])
            ui.wait(lambda: not ui.connected(), "real mpv disconnects the desktop")
            select_output(ui, ui.output_y, 0)
            ui.close()
            ui.wait(lambda: app.poll() is not None, "normal desktop close")
            ui.wait(lambda: serial.closed_sessions == 1, "Serial closes with complete wire frames")
            assert app.returncode == 0
        finally:
            if not ui.closed:
                ui.screenshot().save(output / "failure.png")
            report = {
                "stages": stages,
                "observerClosedBeforeDesktop": capture.client_eof.is_set() and not ui.closed,
                "observerFailure": str(capture.failure) if capture.failure is not None else None,
            }
            (output / "stages.json").write_text(json.dumps(report, indent=2) + "\n")
            capture.save_timeline(output / "mpv-wire.jsonl")
    print("PASS real mpv and Serial remain live across native popup dismissal")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=lambda value: Path(value).resolve(), required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=12)
    parser.add_argument("--visits", type=int, default=12)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    exercise(args)
