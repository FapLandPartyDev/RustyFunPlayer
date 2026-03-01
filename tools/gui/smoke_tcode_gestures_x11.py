#!/usr/bin/env python3
"""Check native TCode shortcut dispatch through the C# helper."""

import argparse
import json
import os
import re
import socket
import struct
import tempfile
import time
from contextlib import ExitStack
from pathlib import Path

from serial_probe import SerialProbe
from smoke_shortcut_x11 import SettingsControls, process
from smoke_x11 import Controls, wait_for_window_manager

MARKERS = ["rising", "falling", "both", "release", "barrier"]
BARRIERS = tuple(f"BARRIER{index:02d}" for index in range(64))
RETIRE_HOLD_MS = 8000
PLUGIN = """#:plugin
public class TCodeProbe : PluginBase
{
    protected override void OnLaunch()
    {
        foreach (var marker in new[] {
            "rising", "falling", "both", "release", "probe", "barrier", "click", "held", "released", "retired"
        })
            RegisterAction($"TCodeProbe::{marker}",
                () => LogManager.GetCurrentClassLogger().Info($"[TCodeProbe:{marker}]"));
        // Add axis actions here
        LogManager.GetCurrentClassLogger().Info("[TCodeProbe:ready]");
    }
}
"""


AXIS_ACTION = """        RegisterAction<IAxisInputGestureData, double>("TCodeProbe::Axis",
            builder => builder.WithDefaultValue(0.25).AsNumericUpDown(),
            (data, factor) =>
            {
                LogManager.GetCurrentClassLogger().Info(
                    $"[TCodeAxis:{BitConverter.DoubleToUInt64Bits(data.ValueOrDelta):X16}:"
                    + $"{BitConverter.DoubleToUInt64Bits(data.DeltaTime):X16}:"
                    + $"{data.IsAbsolute}:{data.IsRelative}:"
                    + $"{BitConverter.DoubleToUInt64Bits(data.ApplyTo(0.5, factor)):X16}]");
                LogManager.GetCurrentClassLogger().Info("[TCodeProbe:drive]");
            });
"""


def bits(value):
    return struct.pack(">d", value).hex().upper()


def binding(name, action, trigger=None):
    value = {
        "button": name,
        "name": None,
        "handle_repeating": False,
        "actions": [{"name": f"TCodeProbe::{action}", "value": None, "enabled": True}],
    }
    if trigger is not None:
        value["trigger"] = trigger
    return value


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-tcode-input-") as temporary, ExitStack() as stack:
        root = Path(temporary)
        config = root / "configuration"
        settings_path = config / "rustyfunplayer/settings.json"
        profile = config / "rustyfunplayer/Plugins"
        serial = SerialProbe(config, args.output)
        stack.callback(serial.close)
        peer = stack.enter_context(socket.socket(socket.AF_INET, socket.SOCK_DGRAM))
        peer.bind(("127.0.0.1", 0))
        peer.settimeout(args.timeout)
        settings = json.loads(settings_path.read_text())
        settings.update(source_visible=False, selected_output=args.transport)
        settings["serial"].update(visible=args.transport == "serial", dirty_only=False)
        settings["udp"] = {
            "visible": args.transport == "udp",
            "host": "127.0.0.1",
            "port": peer.getsockname()[1],
            "dirty_only": False,
        }
        settings["shortcuts"] = {
            "buttons": [
                *(
                    binding("KNOB", mode, {"kind": "axis_threshold", "threshold": 0.5, "mode": mode})
                    for mode in MARKERS[:3]
                ),
                binding("KNOB", "release", {"kind": "button_release"}),
                binding("PROBE", "probe"),
            ]
        }
        if args.click:
            settings["shortcuts"]["buttons"].append(
                binding(
                    "CLICK",
                    "click",
                    {"kind": "button_click", "count": 2, "maximum_interval_ms": 400},
                )
            )
        hold_triggers = {
            "HOLD": {
                "kind": "button_hold",
                "minimum_duration_ms": 300,
                "maximum_duration_ms": 5000,
                "mode": "on_release",
            },
            "TIMED": {
                "kind": "button_hold",
                "minimum_duration_ms": 400,
                "maximum_duration_ms": 500,
                "mode": "while_holding",
            },
            "RETIRING": {
                "kind": "button_hold",
                "minimum_duration_ms": RETIRE_HOLD_MS,
                "maximum_duration_ms": -1,
                "mode": "while_holding",
            },
        }
        if args.hold:
            settings["shortcuts"]["buttons"].extend(
                (
                    binding("HOLD", "released", hold_triggers["HOLD"]),
                    binding("TIMED", "held", hold_triggers["TIMED"]),
                    binding("RETIRING", "retired", hold_triggers["RETIRING"]),
                )
            )
        drive_triggers = {
            "ABSOLUTE": {"kind": "axis_drive", "mode": "absolute", "invert": True},
            "POSITIVE": {"kind": "axis_drive", "mode": "relative_positive_only", "invert": True},
            "NEGATIVE": {"kind": "axis_drive", "mode": "relative_negative_only", "invert": False},
            "JOYSTICK": {"kind": "axis_drive", "mode": "relative_joystick", "invert": False},
            "RELATIVE": {"kind": "axis_drive", "mode": "relative", "invert": True},
        }
        if args.drive:
            for name, trigger in drive_triggers.items():
                row = binding(name, "Axis", trigger)
                row["actions"][0]["value"] = 0.125
                # A scalar-only action cannot be invoked for axis data.
                row["actions"].append(binding(name, "release")["actions"][0])
                settings["shortcuts"]["buttons"].append(row)
            # An axis-only plugin must also ignore empty data for a button.
            settings["shortcuts"]["buttons"].append(binding("PLAIN", "Axis"))
        offset_trigger = {"kind": "axis_offset", "mode": "absolute", "speed": 0.25, "invert": True}
        if args.offset:
            row = binding("OFFSET", "Axis", offset_trigger)
            row["actions"][0]["value"] = 0.125
            settings["shortcuts"]["buttons"].append(row)
        settings["shortcuts"]["buttons"].extend(binding(name, "barrier") for name in BARRIERS)
        settings_path.write_text(json.dumps(settings))
        profile.mkdir()
        plugin = PLUGIN.replace(
            "        // Add axis actions here\n", AXIS_ACTION if args.drive or args.offset else ""
        )
        (profile / "TCodeProbe.cs").write_text(plugin)
        environment = dict(os.environ, XDG_CONFIG_HOME=str(config))
        stack.enter_context(process(["openbox", "--sm-disable"], environment, args.output / "openbox.log"))
        wait_for_window_manager(args.timeout)

        def execute(suffix):
            if args.transport == "udp":
                # A new app binds a new local port. Drop datagrams from the
                # previous app before learning the new peer for input.
                peer.setblocking(False)
                try:
                    while True:
                        peer.recvfrom(4096)
                except BlockingIOError:
                    pass
                finally:
                    peer.settimeout(args.timeout)
            app_log = args.output / f"app-{suffix}.log"
            with process([str(args.binary)], environment, app_log) as app:
                ui = Controls(set(), args.timeout)
                wait = ui.wait
                try:
                    wait(ui.painted, "native desktop paints")
                    wait(ui.locate_strips, "native output layout")
                    header = ui.output_y
                    wait(lambda: SerialProbe.status(ui, header, False), "output starts disconnected")
                    before = serial.count()
                    ui.click(25, header + 36)
                    wait(lambda: SerialProbe.status(ui, header, True), "native TCode transport connected")
                    if args.transport == "udp":
                        _, address = peer.recvfrom(4096)
                        receipt = args.output / f"udp-peer-{suffix}.json"
                        receipt.write_text(json.dumps(address) + "\n")

                        def send(frame):
                            return peer.sendto(frame, address)
                    else:
                        wait(lambda: serial.count() > before, "PTY receives native TCode")

                        def send(frame):
                            return os.write(serial.master, frame)

                    def observations():
                        return [
                            marker
                            for marker in re.findall(r"\[TCodeProbe:([a-z]+)\]", app_log.read_text())
                            if marker != "probe"
                        ]

                    wait(lambda: observations() == ["ready"], "native companion registers fixture actions")

                    # OnLaunch logs before the desktop has installed the catalog. A dedicated
                    # probe verifies the complete input-to-action path without consuming a case.
                    def active_probe():
                        if "[TCodeProbe:probe]" in app_log.read_text():
                            return True
                        payload = b"#PROBE:1\n#PROBE:0\n"
                        assert send(payload) == len(payload), "incomplete fixture probe write"
                        return False

                    wait(active_probe, "desktop can dispatch a real TCode shortcut")
                    expected = ["ready"]
                    barriers = iter(BARRIERS)

                    def send_with_barrier(frame):
                        # The plugin logs before the app has acknowledged its completion.
                        # A fresh binding prevents coalescing with a previous invocation.
                        button = next(barriers)
                        payload = frame + f"#{button}:1\n#{button}:0\n".encode()
                        assert send(payload) == len(payload), "incomplete fixture input write"

                    def verify(frame, *markers, delayed=None):
                        send_with_barrier(frame)
                        expected.extend([*markers, "barrier"])
                        wait(
                            lambda: observations().count("barrier") == expected.count("barrier"),
                            f"ordered action barrier after {frame!r}",
                        )
                        observed = observations()
                        # The desktop can finish a timer between painting its barrier and
                        # this test process getting scheduled to inspect it.
                        assert observed == expected or (
                            delayed is not None and observed == [*expected, delayed]
                        ), (frame, observed, expected)

                    send(b"@KNOB:16384")
                    # Complete the fragmented record before the ordered action marker.
                    time.sleep(0.2)
                    assert observations() == expected
                    verify(b"\n", "both")
                    verify(b"@KNOB:49152\n", "rising", "both")
                    verify(b"@KNOB:49152\n")
                    # Pinned TCode normalizes the signed delta into [0, 1], so a falling
                    # unsigned sample reaches Both with zero delta.
                    verify(b"@KNOB:16384\n", "both")
                    verify(b"$KNOB:-32768\n", "both")
                    verify(b"$KNOB:0\n", "rising", "both")
                    verify(b"#KNOB:0\n")
                    verify(b"#KNOB:1\n")
                    verify(b"#KNOB:0\n", "release")
                    verify(b"#KNOB:0\n")

                    if args.click:
                        click = b"#CLICK:1\n#CLICK:0\n"
                        for count in (1, 3):
                            verify(click * count)
                            time.sleep(0.55)
                            assert observations() == expected
                        verify(click * 2, delayed="click")
                        expected.append("click")
                        wait(lambda: observations() == expected, "exact double click dispatch")
                        time.sleep(0.55)
                        assert observations() == expected

                    if args.hold:
                        verify(b"#HOLD:1\n#HOLD:0\n")
                        press = time.monotonic()
                        verify(b"#HOLD:1\n")
                        time.sleep(0.4)
                        assert time.monotonic() - press < 4.5, "test could not release inside the hold window"
                        verify(b"#HOLD:0\n", "released")
                        verify(b"#HOLD:0\n")
                        verify(b"#HOLD:1\n")
                        time.sleep(5.1)
                        verify(b"#HOLD:0\n")
                        verify(b"#TIMED:1\n#TIMED:0\n")
                        time.sleep(0.55)
                        assert observations() == expected
                        press = time.monotonic()
                        verify(b"#TIMED:1\n", delayed="held")
                        expected.append("held")
                        wait(lambda: observations() == expected, "hold fires before release")
                        assert time.monotonic() >= press + 0.4
                        verify(b"#TIMED:1\n")
                        time.sleep(0.55)
                        assert observations() == expected
                        verify(b"#TIMED:0\n")
                    if args.drive:
                        verify(b"@ABSOLUTE:49152\n", "drive")
                        verify(b"@POSITIVE:49152\n", "drive")
                        verify(b"@POSITIVE:16384\n")
                        # The original unsigned normalization clamps negative deltas to +0.
                        verify(b"@RELATIVE:49152\n", "drive")
                        verify(b"@RELATIVE:16384\n", "drive")
                        verify(b"@NEGATIVE:49152\n")
                        verify(b"@NEGATIVE:16384\n")
                        verify(b"@JOYSTICK:49152\n", "drive")
                        verify(b"@JOYSTICK:16384\n")
                        verify(b"#PLAIN:1\n#PLAIN:0\n")

                        def sample(value, absolute):
                            adjusted = value if absolute else 0.5 + value * 0.125
                            return f"{bits(value)}:{bits(0.0)}:{absolute}:{not absolute}:{bits(adjusted)}"

                        level = 49152 / 65535
                        ax = re.findall(r"\[TCodeAxis:([^\]]+)\]", app_log.read_text())
                        assert ax == [
                            sample(1 - level, True),
                            sample(-level, False),
                            sample(-level, False),
                            sample(-0.0, False),
                            sample(level, False),
                        ], ax
                        receipt = args.output / f"axis-values-{suffix}.json"
                        receipt.write_text(json.dumps(ax, indent=2) + "\n")

                    if args.offset:
                        previous = observations().count("drive")
                        start = time.monotonic()
                        send(b"@OFFSET:32768\n")
                        wait(lambda: observations().count("drive") >= previous + 3, "three repeated offsets")
                        assert time.monotonic() >= start + 0.2
                        send_with_barrier(b"@OFFSET:0\n")
                        wait(lambda: observations()[-1:] == ["barrier"], "neutral axis processed")
                        snapshot = observations()
                        amount = -(32768 / 65535) * 0.25
                        data = f"{bits(amount)}:{bits(0.1)}:False:True:{bits(0.5 + amount * 0.125)}"
                        new_markers = snapshot[len(expected) :]
                        repeats = len(new_markers) - 1
                        assert repeats >= 3 and new_markers == ["drive"] * repeats + ["barrier"]
                        samples = re.findall(r"\[TCodeAxis:([^\]]+)\]", app_log.read_text())
                        assert samples[previous:] == [data] * repeats
                        time.sleep(0.35)
                        assert observations() == snapshot, "neutral axis left offset running"
                        expected.extend(new_markers)
                        receipt = args.output / f"axis-offset-values-{suffix}.json"
                        receipt.write_text(json.dumps(samples[previous:], indent=2) + "\n")

                    if args.offset:
                        previous = observations().count("drive")
                        send(b"@OFFSET:32768\n")
                        wait(lambda: observations().count("drive") > previous, "fresh offset starts")

                    ui.open_settings()
                    panel = SettingsControls(set(), args.timeout)
                    try:
                        wait(
                            lambda: panel.screenshot().getpixel((200, 16)) == (113, 135, 146),
                            "Settings paints",
                        )
                        panel.select_shortcut_tab()
                        if args.offset:
                            settled = observations()[len(expected) :]
                            assert settled and set(settled) == {"drive"}
                            expected.extend(settled)
                            send(b"@OFFSET:0\n")
                            time.sleep(0.35)
                            assert observations() == expected, "offset continued during editing"
                        send(b"@KNOB:49152\n#KNOB:1\n#KNOB:0\n")
                        if args.click:
                            send(click * 2)
                            time.sleep(0.55)
                        panel.screenshot().save(args.output / f"settings-{suffix}.png")
                        assert observations() == expected
                        panel.dismiss()
                        wait(lambda: panel.find_window() is None, "editor closed")
                    finally:
                        panel.display.close()
                    # Sending the same axis sample again is a no-op at the parser;
                    # acquiring the prior change during edit must not schedule it.
                    verify(b"@KNOB:49152\n")

                    # Test the two independent retirement paths across the two sessions.
                    # Waiting for a separate live offset consumed the hold's deadline on TCG.
                    retire_hold = args.hold and (not args.offset or suffix == "first")
                    retire_offset = args.offset and (not args.hold or suffix == "restarted")
                    if retire_hold or retire_offset:
                        before = time.monotonic()
                        if retire_hold:
                            verify(b"#RETIRING:1\n")
                        if retire_offset:
                            previous = observations().count("drive")
                            send(b"@OFFSET:32768\n")
                            wait(
                                lambda: observations().count("drive") > previous,
                                "offset arms before disconnect",
                            )
                        ui.click(25, header + 36)
                        wait(lambda: SerialProbe.status(ui, header, False), "retire pressed transport")
                        elapsed = time.monotonic() - before
                        hold_seconds = RETIRE_HOLD_MS / 1000
                        receipt = args.output / f"retirement-{suffix}.json"
                        receipt.write_text(
                            json.dumps(
                                {
                                    "gesture": "hold" if retire_hold else "offset",
                                    "retired_after_seconds": elapsed,
                                    "hold_deadline_seconds": hold_seconds if retire_hold else None,
                                }
                            )
                            + "\n"
                        )
                        if retire_hold:
                            assert elapsed < hold_seconds, "transport retired after the hold deadline"
                        if retire_offset:
                            final_ticks = observations()[len(expected) :]
                            assert final_ticks and set(final_ticks) == {"drive"}
                            expected.extend(final_ticks)
                        time.sleep(hold_seconds + 0.15 if retire_hold else 0.45)
                        assert observations() == expected

                    ui.close()
                    wait(lambda: app.poll() is not None, "normal exit")
                    assert app.returncode == 0
                    receipt = args.output / f"observations-{suffix}.json"
                    receipt.write_text(json.dumps(observations()) + "\n")
                finally:
                    if not ui.closed:
                        ui.screenshot().save(args.output / f"last-{suffix}.png")
                    ui.display.close()

        execute("first")
        persisted = json.loads(settings_path.read_text())["shortcuts"]["buttons"]
        (args.output / "saved-shortcuts.json").write_text(json.dumps(persisted, indent=2) + "\n")
        assert [(row["button"], row["trigger"]["kind"]) for row in persisted[-len(BARRIERS) :]] == [
            (name, "button_press") for name in BARRIERS
        ]
        persisted = persisted[: -len(BARRIERS)]
        expected_kinds = [
            "axis_threshold",
            "axis_threshold",
            "axis_threshold",
            "button_release",
            "button_press",
        ]
        if args.click:
            assert persisted[len(expected_kinds)]["trigger"] == {
                "kind": "button_click",
                "count": 2,
                "maximum_interval_ms": 400,
            }
            expected_kinds.append("button_click")
        if args.hold:
            saved = [row for row in persisted if row["trigger"]["kind"] == "button_hold"]
            assert {row["button"]: row["trigger"] for row in saved} == hold_triggers
            expected_kinds.extend(["button_hold"] * len(hold_triggers))
        if args.drive:
            expected_kinds.extend(["axis_drive"] * len(drive_triggers) + ["button_press"])
            saved = [row for row in persisted if row["trigger"]["kind"] == "axis_drive"]
            assert {row["button"]: row["trigger"] for row in saved} == drive_triggers
        if args.offset:
            assert persisted[-1]["trigger"] == offset_trigger
            expected_kinds.append("axis_offset")
        assert [row["trigger"]["kind"] for row in persisted] == expected_kinds
        assert [row["trigger"]["mode"] for row in persisted[:3]] == MARKERS[:3]
        execute("restarted")
        checks = ["threshold", "release"]
        if args.click:
            checks.append("double click")
        if args.hold:
            checks.append("hold")
        if args.drive:
            checks.append("typed axis drive")
        if args.offset:
            checks.append("typed axis offset")
        checks = ", ".join(checks)
        print(f"PASS native {args.transport} TCode {checks} through the C# helper and restart")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--transport", choices=("serial", "udp"), default="serial")
    parser.add_argument("--click", action="store_true")
    parser.add_argument("--hold", action="store_true")
    parser.add_argument("--drive", action="store_true")
    parser.add_argument("--offset", action="store_true")
    parser.add_argument("--timeout", type=float, default=45)
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)
    exercise(options)
