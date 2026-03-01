#!/usr/bin/env python3
"""Drive indexed TCP connection actions through native Serial shortcuts."""

import argparse
import json
import os
import socket
import tempfile
import time
from contextlib import ExitStack
from pathlib import Path

from mpv import execute, query
from serial_probe import SerialProbe, add_output, output_tab_selected, select_output
from smoke_indexed_serial_x11 import connected
from smoke_media_shortcuts_x11 import SET_SPEED, binding, chain
from smoke_shortcut_x11 import connect_serial, press_button, process
from smoke_tcp_x11 import StreamPeer
from smoke_vlc_x11 import create_media
from smoke_x11 import Controls, media_ready, wait_for_window_manager


def configured(port, minimum, maximum):
    return {
        "visible": True,
        "host": "127.0.0.1",
        "port": port,
        "expanded": True,
        "dirty_only": False,
        "axes": {"L0": {"minimum": minimum, "maximum": maximum}},
    }


def range_value(minimum_limit=0.0, maximum_limit=1.0, *, offset=None):
    settings = {"axis": "L0", "minimum_limit": minimum_limit, "maximum_limit": maximum_limit}
    if offset is not None:
        settings["offset"] = offset
    return settings


def range_drive(button, component, mode, settings):
    row = binding(button, f"TCP/1::Axis::Range::{component}::Drive", settings)
    row["trigger"] = {"kind": "axis_drive", "mode": mode, "invert": False}
    return row


def speed_is(endpoint, expected):
    # Each read-only query opens its own socket. The enclosing wait still
    # requires the exact acknowledgement before its deadline.
    try:
        return query(endpoint, "speed") == expected
    except TimeoutError:
        return False


def drive(ui, serial, endpoint, peers, ports, output, *, auto_connect, axis_range):
    wait = ui.wait
    wait(ui.painted, "native dashboard painted")
    wait(lambda: media_ready(endpoint), "real mpv ready")
    ui.click(25, 99)
    wait(ui.connected, "native mpv connects")
    wait(ui.locate_strips, "native output row painted")
    y = ui.output_y
    connect_serial(ui, serial, output / "serial-connect-failure.png")
    first, second = peers
    if auto_connect:
        drive_auto(ui, serial, endpoint, first, second, y, output)
        return
    if axis_range:
        drive_range(ui, serial, endpoint, peers, y, output)
        return

    def seek(seconds, targets):
        starts = [peer.frame_count() for peer in peers]
        execute(endpoint, ["set_property", "time-pos", str(seconds)])
        for index, target in targets:
            wait(
                lambda index=index, target=target: peers[index].reached(starts[index], target),
                f"TCP/{index} emits exact L0 {target}",
            )

    press_button(serial, "JOIN")
    wait(
        lambda: connected(ui, y, 1) and connected(ui, y, 2), "both indexed TCP actions connect their targets"
    )
    wait(lambda: speed_is(endpoint, 1.25), "later action in the connection group executes")
    assert output_tab_selected(ui, y, 0), "connection shortcuts changed the selected Serial tab"
    seek(5, ((0, 3200), (1, 3500)))
    seek(20, ((0, 6799), (1, 6499)))
    ui.screenshot().save(output / "both-joined.png")

    press_button(serial, "DROP")
    wait(lambda: second.closed == 1 and first.closed == 0, "only shortcut TCP/1 disconnects")
    dropped = second.frame_count()
    seek(5, ((0, 3200),))
    assert second.frame_count() == dropped and first.sessions == 1

    press_button(serial, "FLIP")
    wait(lambda: second.sessions == 2 and connected(ui, y, 2), "TCP/1 Toggle reconnects")
    seek(20, ((0, 6799), (1, 6499)))
    ui.screenshot().save(output / "toggled-second.png")

    select_output(ui, y, 2)
    ui.click(301, y - 9)
    wait(lambda: second.closed == 2 and not connected(ui, y, 2), "removing TCP/1 closes its socket")
    press_button(serial, "FLIP")
    press_button(serial, "BARRIER")
    wait(lambda: speed_is(endpoint, 1.5), "runner processed the action for the removed output")
    assert second.sessions == 2 and first.sessions == 1

    add_output(ui, y, "TCP", keyboard=True)
    wait(lambda: output_tab_selected(ui, y, 2), "index 1 can be added again")
    baseline = ui.screenshot()
    ui.click(536, y + 36)
    region = (370, y + 110, 580, y + 137)
    wait(lambda: ui.changed_region(baseline, region), "fresh TCP timing popup paints")
    switch = (482, y + 203)
    wait(lambda: ui.screenshot().getpixel(switch) == (113, 135, 146), "fresh TCP is dirty-only")
    ui.click(*switch)
    wait(lambda: ui.screenshot().getpixel(switch) != (113, 135, 146), "fresh TCP sends full frames")
    ui.press("Escape")
    wait(lambda: not ui.changed_region(baseline, region), "timing popup closes")
    ui.click(269, y + 84)
    ui.replace_text(str(ports[1]), focus_point=(254, y + 84))
    ui.press("Tab")
    select_output(ui, y, 0)
    press_button(serial, "FLIP")
    wait(lambda: second.sessions == 3 and connected(ui, y, 2), "fresh shortcut targets recreated TCP/1")
    seek(5, ((0, 3200), (1, 2000)))
    assert first.sessions == 1 and first.closed == 0
    ui.screenshot().save(output / "reused-slot.png")


def drive_range(ui, serial, endpoint, peers, header, output):
    primary, secondary = peers
    press_button(serial, "JOIN")
    ui.wait(
        lambda: connected(ui, header, 1) and connected(ui, header, 2),
        "both independent TCP targets connect",
    )

    def seek(seconds, first, second):
        initial = [peer.frame_count() for peer in peers]
        execute(endpoint, ["set_property", "time-pos", str(seconds)])
        ui.wait(
            lambda: primary.reached(initial[0], first) and secondary.reached(initial[1], second),
            f"exact targets TCP/0 L0={first}, TCP/1 L0={second}",
        )

    seek(5, 3200, 3500)
    press_button(serial, "RANGE")
    ui.wait(lambda: speed_is(endpoint, 1.625), "range action group completed in order")
    seek(20, 6799, 5599)
    seek(5, 3200, 4400)
    select_output(ui, header, 2)
    ui.screenshot().save(output / "secondary-range.png")
    press_button(serial, "RESIZE")
    ui.wait(lambda: speed_is(endpoint, 1.75), "Size and Middle Set complete in order")
    seek(5, 3200, 4750)
    seek(20, 6799, 7749)
    ui.screenshot().save(output / "secondary-resized.png")
    press_button(serial, "RESTORE")
    ui.wait(lambda: speed_is(endpoint, 1.625), "range restored before endpoint clamp")
    press_button(serial, "CLAMP")
    ui.wait(lambda: speed_is(endpoint, 1.875), "minimum clamp completed")
    seek(20, 6799, 5979)
    ui.screenshot().save(output / "secondary-clamped.png")
    start = serial.count()
    press_button(serial, "SERIALRANGE")
    ui.wait(lambda: speed_is(endpoint, 1.75), "Serial range shortcut completes")
    seek(5, 3200, 5919)
    ui.wait(lambda: serial.has_codes(start, {"L0": 4700}), "Serial itself delivers the new range")
    press_button(serial, "RANGEDELTA")
    ui.wait(lambda: speed_is(endpoint, 1.5), "all four Offset operations complete in order")
    seek(5, 3200, 2875)
    seek(20, 6799, 5874)
    ui.screenshot().save(output / "secondary-offset.png")

    press_button(serial, "IMPOSSIBLE")
    ui.wait(lambda: speed_is(endpoint, 1.25), "incompatible output limit is processed")
    seek(5, 3200, 2875)
    seek(20, 6799, 5874)

    sample = b"@RANGEABS:24576\n"
    assert os.write(serial.master, sample) == len(sample)
    seek(5, 3200, 3250)
    seek(20, 6799, 5499)
    ui.screenshot().save(output / "secondary-driven.png")

    sample = b"@RANGEABS:0\n"
    assert os.write(serial.master, sample) == len(sample)
    press_button(serial, "BARRIER")
    ui.wait(lambda: speed_is(endpoint, 1.5), "unsafe zero-width Drive is processed")
    seek(5, 3200, 3250)
    seek(20, 6799, 5499)

    sample = b"@RANGEREL:0\n@RANGEREL:8192\n"
    assert os.write(serial.master, sample) == len(sample)
    seek(5, 3200, 4250)
    seek(20, 6799, 5749)
    ui.screenshot().save(output / "secondary-relative.png")
    assert primary.sessions == secondary.sessions == 1


def drive_auto(ui, serial, endpoint, primary, secondary, header, output):
    wait = ui.wait
    press_button(serial, "ENABLE")
    wait(lambda: speed_is(endpoint, 1.25), "Auto-connect Set completes in the shortcut group")
    wait(lambda: connected(ui, header, 2) and secondary.sessions == 1, "only TCP/1 connects on the scan")
    after = secondary.frame_count()
    execute(endpoint, ["set_property", "time-pos", 20])
    wait(lambda: secondary.reached(after, 6499), "automatically connected TCP/1 carries real mpv motion")
    assert primary.sessions == 0 and output_tab_selected(ui, header, 0)
    ui.screenshot().save(output / "automatically-connected.png")

    press_button(serial, "FLIP_AUTO")
    wait(lambda: speed_is(endpoint, 1.5), "Auto-connect Toggle completes in the shortcut group")
    assert secondary.closed == 0 and connected(ui, header, 2)
    press_button(serial, "DROP")
    wait(lambda: secondary.closed == 1, "TCP/1 Disconnect closes the peer")
    deadline = time.monotonic() + 0.4
    wait(lambda: time.monotonic() >= deadline, "several automatic scan cycles complete")
    assert primary.sessions == 0 and secondary.sessions == 1, "the disabled scanner reconnected a peer"

    press_button(serial, "FLIP_AUTO")
    wait(lambda: secondary.sessions == 2 and connected(ui, header, 2), "Toggle re-enables auto-connect")
    assert primary.sessions == 0
    ui.screenshot().save(output / "automatically-reconnected.png")


def run(args):
    with (
        tempfile.TemporaryDirectory(prefix="rfp-output-connection-shortcuts-") as directory,
        ExitStack() as stack,
    ):
        root = Path(directory)
        config = root / "config"
        serial = SerialProbe(config, args.output)
        stack.callback(serial.close)
        profile = config / "rustyfunplayer/settings.json"
        runtime = root / "runtime"
        runtime.mkdir(mode=0o700)
        endpoint = root / "mpv.sock"
        media = create_media(root, "output shortcut fixture.wav")
        ports = []
        peers = []
        for _ in range(2):
            listener = stack.enter_context(socket.socket())
            listener.bind(("127.0.0.1", 0))
            listener.listen(5)
            ports.append(listener.getsockname()[1])
            peer = StreamPeer(listener, minimum_duration_ms=0)
            stack.callback(peer.stop)
            peers.append(peer)
        data = json.loads(profile.read_text())
        data["serial"].update(visible=True, dirty_only=False)
        data.update(
            source_visible=True,
            mpv_auto_start=False,
            mpv_endpoint=str(endpoint),
            selected_output="serial",
            output_expanded=True,
            allow_window_resize=True,
            window_height=760,
            auto_skip={"enabled": False},
            motion={"L0": {"auto_home_enabled": False, "interpolation": "step"}},
            tcp=configured(ports[0], 0.2, 0.8),
            network_instances={"tcp": {"1": configured(ports[1], 0.25, 0.75)}},
            shortcuts={
                "buttons": [
                    chain(
                        "JOIN",
                        ("TCP/0::Connection::Connect", None),
                        ("TCP/1::Connection::Connect", None),
                        (SET_SPEED, 1.25),
                    ),
                    binding("DROP", "TCP/1::Connection::Disconnect"),
                    binding("FLIP", "TCP/1::Connection::Toggle"),
                    binding("BARRIER", SET_SPEED, 1.5),
                ]
            },
        )
        if args.auto_connect:
            data["output_scan"] = {"delay_ms": 0, "interval_ms": 60}
            data["shortcuts"]["buttons"].extend(
                [
                    chain("ENABLE", ("TCP/1::AutoConnectEnabled::Set", True), (SET_SPEED, 1.25)),
                    chain("FLIP_AUTO", ("TCP/1::AutoConnectEnabled::Toggle", None), (SET_SPEED, 1.5)),
                ]
            )
        if args.axis_range:
            data["shortcuts"]["buttons"].extend(
                [
                    chain(
                        "RANGE",
                        ("TCP/1::Axis::Range::Minimum::Set", {"axis": "L0", "value": 0.4}),
                        ("TCP/1::Axis::Range::Maximum::Set", {"axis": "L0", "value": 0.6}),
                        (SET_SPEED, 1.625),
                    ),
                    chain(
                        "RESIZE",
                        ("TCP/1::Axis::Range::Size::Set", {"axis": "L0", "value": 0.5}),
                        ("TCP/1::Axis::Range::Middle::Set", {"axis": "L0", "value": 0.375}),
                        (SET_SPEED, 1.75),
                    ),
                    chain(
                        "RESTORE",
                        ("TCP/1::Axis::Range::Minimum::Set", {"axis": "L0", "value": 0.4}),
                        ("TCP/1::Axis::Range::Maximum::Set", {"axis": "L0", "value": 0.6}),
                        (SET_SPEED, 1.625),
                    ),
                    chain(
                        "CLAMP",
                        ("TCP/1::Axis::Range::Minimum::Set", {"axis": "L0", "value": 0.9}),
                        (SET_SPEED, 1.875),
                    ),
                    chain(
                        "SERIALRANGE",
                        ("Serial/0::Axis::Range::Minimum::Set", {"axis": "L0", "value": 0.45}),
                        ("Serial/0::Axis::Range::Maximum::Set", {"axis": "L0", "value": 0.55}),
                        (SET_SPEED, 1.75),
                    ),
                    chain(
                        "RANGEDELTA",
                        ("TCP/1::Axis::Range::Minimum::Set", {"axis": "L0", "value": 0.25}),
                        ("TCP/1::Axis::Range::Maximum::Set", {"axis": "L0", "value": 0.75}),
                        ("TCP/1::Axis::Range::Minimum::Offset", range_value(0.125, offset=-0.25)),
                        (
                            "TCP/1::Axis::Range::Maximum::Offset",
                            range_value(maximum_limit=0.875, offset=0.25),
                        ),
                        ("TCP/1::Axis::Range::Middle::Offset", range_value(0.0625, 0.9375, offset=-0.25)),
                        ("TCP/1::Axis::Range::Size::Offset", range_value(0.0625, 0.9375, offset=-0.25)),
                        (SET_SPEED, 1.5),
                    ),
                    chain(
                        "IMPOSSIBLE",
                        ("TCP/1::Axis::Range::Minimum::Offset", range_value(0.875, offset=0.75)),
                        (SET_SPEED, 1.25),
                    ),
                    range_drive("RANGEABS", "Size", "absolute", range_value()),
                    range_drive("RANGEREL", "Minimum", "relative", range_value(0.0625)),
                ]
            )
        profile.write_text(json.dumps(data))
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
            drive(
                ui,
                serial,
                endpoint,
                peers,
                ports,
                args.output,
                auto_connect=args.auto_connect,
                axis_range=args.axis_range,
            )
            ui.close()
            ui.wait(lambda: app.poll() is not None, "application exits normally")
            assert app.returncode == 0
            ui.wait(lambda: all(peer.sessions == peer.closed for peer in peers), "both TCP connections join")
            ui.wait(lambda: serial.closed_sessions == 1, "input Serial session joins")
            saved = profile.read_text()
            if args.auto_connect:
                config = json.loads(saved)
                assert not config["tcp"]["auto_connect"]
                assert config["network_instances"]["tcp"]["1"]["auto_connect"]
            if args.axis_range:
                config = json.loads(saved)
                assert config["tcp"]["axes"]["L0"] == {"enabled": True, "minimum": 0.2, "maximum": 0.8}
                range_settings = config["network_instances"]["tcp"]["1"]["axes"]["L0"]
                width = 24576 / 65535
                assert range_settings["minimum"] == 0.4375 - width / 2 + 8192 / 65535
                assert range_settings["maximum"] == 0.4375 + width / 2
                assert range_settings["enabled"]
                assert config["serial"]["axes"]["L0"] == {"enabled": True, "minimum": 0.45, "maximum": 0.55}
            (args.output / "saved-profile.json").write_text(saved)
        finally:
            if not ui.closed:
                ui.screenshot().save(args.output / "last.png")
            for index, peer in enumerate(peers):
                peer.save(args.output, f"tcp-{index}.jsonl")
    mode = "axis range" if args.axis_range else ("automatic" if args.auto_connect else "manual")
    print(f"PASS native indexed output connection shortcuts, real mpv and ownership changes ({mode})")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=45.0)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--auto-connect", action="store_true")
    mode.add_argument("--axis-range", action="store_true")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    run(args)
