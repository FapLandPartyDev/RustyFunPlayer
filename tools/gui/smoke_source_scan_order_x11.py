#!/usr/bin/env python3
"""Exercise automatic fallback and the rescan interval through live native controls."""

import argparse
import json
import os
import tempfile
import time
from contextlib import ExitStack
from datetime import datetime
from pathlib import Path

from PIL import Image
from serial_probe import SerialProbe
from smoke_internal_x11 import scripts
from smoke_shortcut_x11 import connect_serial, process
from smoke_x11 import Controls, wait_for_window_manager
from Xlib import X
from Xlib.error import BadMatch

SCAN_INTERVAL = 6.0


def source_status(controls, index, connected):
    left = 10 + index * 95
    width, height = 94, 18
    # Poll the tab's status pixels without transferring the whole window.
    try:
        raw = controls.window.get_image(left, 60, width, height, X.ZPixmap, 0xFFFFFFFF)
    except BadMatch:
        return False
    colors = Image.frombytes("RGB", (width, height), raw.data, "raw", "BGRX").getcolors(4096)
    if connected:
        return sum(n for n, (r, g, b) in colors if g > r + 40 and g > b + 30) > 5
    return sum(n for n, (r, g, b) in colors if r > 190 and g < 110 and b < 155) > 5


def wait_mpv_failure(controls, log, index, wall_clock_offset):
    def observed():
        if not log.is_file():
            return None
        attempts = [
            line
            for line in log.read_text().splitlines()
            if "MPV automatic connection did not succeed:" in line
        ]
        if len(attempts) <= index:
            return None
        line = attempts[index]
        return {
            "log": line,
            "monotonic": datetime.fromisoformat(line.split(maxsplit=1)[0]).timestamp() - wall_clock_offset,
        }

    return controls.wait(observed, f"MPV failed to attach on pass {index + 1}")


def click_internal_stop(controls, output):
    stop = (25, 97)
    before = controls.screenshot()
    controls.move(*stop)
    controls.wait(
        lambda: controls.changed_region(before, (11, 79, 47, 115)),
        "Internal Stop button hover painted",
    )
    controls.screenshot().save(output / "internal-stop-hovered.png")
    controls.pointer_button(True)
    try:
        pointer = controls.window.query_pointer()
        assert (pointer.win_x, pointer.win_y) == stop and pointer.mask & X.Button1Mask
        controls.screenshot().save(output / "internal-stop-pressed.png")
    finally:
        controls.pointer_button(False)
    pointer = controls.window.query_pointer()
    assert (pointer.win_x, pointer.win_y) == stop and not pointer.mask & X.Button1Mask


def exercise(args):
    receipt = {"scanIntervalSeconds": SCAN_INTERVAL}
    with tempfile.TemporaryDirectory(prefix="rfp-source-scan-") as temporary, ExitStack() as stack:
        directory = Path(temporary)
        config = directory / "config"
        state = directory / "state"
        runtime = directory / "runtime"
        runtime.mkdir(mode=0o700)
        serial = SerialProbe(config, args.output)
        stack.callback(serial.close)
        script = scripts(directory, "Internal standby.funscript", 80, 80, duration=8000)
        profile = config / "rustyfunplayer/settings.json"
        settings = json.loads(profile.read_text())
        missing_mpv = runtime / "missing-mpv.sock"
        settings.update(
            selected_source="internal",
            source_visible=True,
            source_expanded=False,
            source_scan={"delay_ms": 2000, "interval_ms": int(SCAN_INTERVAL * 1000)},
            mpv_endpoint=str(missing_mpv),
            mpv_auto_connect=True,
            mpv_auto_start=False,
            internal={"visible": True, "auto_connect": True, "playlist": [str(script)]},
            script_repository={"enabled": True},
            logging={"level": "debug"},
            sync={"duration": 0.5},
            motion={"L0": {"auto_home_enabled": False}},
        )
        settings["serial"].update(visible=True, dirty_only=False)
        profile.write_text(json.dumps(settings))
        log = state / "rustyfunplayer/application.log"
        environment = dict(
            os.environ,
            XDG_CONFIG_HOME=str(config),
            XDG_STATE_HOME=str(state),
            XDG_RUNTIME_DIR=str(runtime),
        )
        stack.enter_context(process(["openbox", "--sm-disable"], environment, args.output / "openbox.log"))
        wait_for_window_manager(args.timeout)
        wall_clock_offset = time.time() - time.monotonic()
        app = stack.enter_context(process([str(args.binary)], environment, args.output / "app.log"))
        controls = Controls(set(), args.timeout)
        stack.callback(controls.display.close)
        try:
            controls.wait(controls.painted, "painted source tabs")
            controls.screenshot().save(args.output / "started.png")
            connect_serial(controls, serial, args.output / "serial-failure.png")
            receipt["firstMpvFailure"] = wait_mpv_failure(controls, log, 0, wall_clock_offset)
            controls.wait(lambda: source_status(controls, 1, True), "second tab acquired the source")
            connected_at = time.monotonic()
            receipt["firstInternalPainted"] = connected_at
            controls.wait(
                lambda: serial.stroke_codes(0)[-5:] == [6799] * 5,
                "real Internal playlist drives Serial",
            )
            controls.screenshot().save(args.output / "internal-connected.png")

            # Close the live source partway through the old implementation's
            # periodic tick. The fixed delay starts at actual disconnection.
            stable_until = connected_at + SCAN_INTERVAL * 0.6
            controls.wait(lambda: time.monotonic() >= stable_until, "stable first owner")
            click_internal_stop(controls, args.output)
            controls.wait(lambda: source_status(controls, 1, False), "manual Internal disconnect painted")
            receipt["internalDisconnected"] = time.monotonic()
            controls.move(510, 94)
            controls.screenshot().save(args.output / "internal-disconnected.png")
            receipt["retryMpvFailure"] = wait_mpv_failure(controls, log, 1, wall_clock_offset)
            controls.wait(lambda: source_status(controls, 1, True), "Internal reconnected")
            receipt["secondInternalPainted"] = time.monotonic()
            controls.screenshot().save(args.output / "internal-reconnected.png")
            controls.close()
            controls.wait(lambda: app.poll() is not None, "normal desktop shutdown")
            assert app.returncode == 0
            controls.wait(lambda: serial.closed_sessions == 1, "complete Serial close")
        finally:
            if not controls.closed:
                controls.screenshot().save(args.output / "failure.png")
            if log.is_file():
                (args.output / "application.log").write_bytes(log.read_bytes())
            (args.output / "scan.json").write_text(json.dumps(receipt, indent=2) + "\n")

    fallback = receipt["firstInternalPainted"] - receipt["firstMpvFailure"]["monotonic"]
    rescan = receipt["retryMpvFailure"]["monotonic"] - receipt["internalDisconnected"]
    violations = []
    if not 0 <= fallback < SCAN_INTERVAL * 0.7:
        violations.append(f"Internal fallback painted {fallback:.3f}s after the MPV failure log")
    if not SCAN_INTERVAL - 0.25 <= rescan < SCAN_INTERVAL + 3.0:
        violations.append(f"MPV retry failure logged {rescan:.3f}s after Internal disconnect painted")
    timings = {
        "firstFallbackSeconds": fallback,
        "rescanAfterDisconnectSeconds": rescan,
        "violations": violations,
    }
    (args.output / "scan-timings.json").write_text(json.dumps(timings, indent=2) + "\n")
    assert not violations, "\n".join(violations)
    print("PASS same-pass fallback from MPV to Internal and full rescan interval after disconnect")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=30)
    arguments = parser.parse_args()
    arguments.output.mkdir(parents=True, exist_ok=True)
    exercise(arguments)
