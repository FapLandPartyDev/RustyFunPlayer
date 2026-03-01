#!/usr/bin/env python3
"""Exercise independently indexed TCP or Pipe outputs using real mpv."""

import argparse
import json
import os
import socket
import tempfile
from contextlib import ExitStack
from pathlib import Path

from mpv import execute
from serial_probe import add_output, output_tab_selected, select_output
from smoke_indexed_serial_x11 import connected
from smoke_shortcut_x11 import process
from smoke_tcp_x11 import StreamPeer
from smoke_vlc_x11 import create_media
from smoke_x11 import Controls, media_ready, wait_for_window_manager


def drive(ui, endpoint, primary, secondary, primary_address, output, *, transport, restart):
    wait = ui.wait
    wait(ui.painted, "native dashboard paints")
    wait(endpoint.exists, "mpv IPC exists")
    wait(lambda: media_ready(endpoint), "real mpv is paused")
    ui.click(25, 99)
    wait(ui.connected, "native mpv connects")
    wait(ui.locate_strips, "output strip paints")
    header = ui.output_y

    def connect(index):
        select_output(ui, header, index)
        ui.click(28, header + 36)
        wait(lambda: connected(ui, header, index), f"{transport} output at tab {index} connects")

    def seek(seconds, expected):
        waits = [(peer, peer.frame_count(), target) for peer, target in expected]
        execute(endpoint, ["set_property", "time-pos", str(seconds)])
        for peer, first, target in waits:
            wait(
                lambda peer=peer, first=first, target=target: peer.reached(first, target),
                f"{transport} emits exact L0 {target}",
            )

    if restart:
        ui.screenshot().save(output / "saved-second-tab.png")
    primary_tab, secondary_tab = (1, 0) if restart else (0, 1)
    connect(primary_tab)
    connect(secondary_tab)
    seek(5, [(primary, 2000 if restart else 3200), (secondary, 3500)])
    seek(20, [(primary, 7999 if restart else 6799), (secondary, 6499)])
    if restart:
        ui.screenshot().save(output / "both-restored.png")
        return

    select_output(ui, header, 0)
    ui.click(102, header - 9)
    wait(lambda: primary.closed == 1 and connected(ui, header, 0), "remove only the first active target")
    stopped = primary.frame_count()
    seek(5, [(secondary, 3500)])
    assert primary.frame_count() == stopped and secondary.sessions == 1
    ui.screenshot().save(output / f"remaining-{transport}-live.png")

    add_output(ui, header, "TCP" if transport == "tcp" else "Pipe", keyboard=True)
    wait(
        lambda: (
            output_tab_selected(ui, header, 1) and not connected(ui, header, 1) and connected(ui, header, 0)
        ),
        "new entry reuses the retired index with a fresh disconnected worker",
    )
    ui.screenshot().save(output / f"fresh-{transport}-zero.png")

    # A fresh output sends only dirty axes. Switch to complete frames so the
    # exact settled endpoints remain observable even after a gradual update.
    baseline = ui.screenshot()
    timing = (370, header + 110, 580, header + 137)
    ui.click(536, header + 36)
    wait(lambda: ui.changed_region(baseline, timing), "timing popup paints")
    switch = (482, header + 203)
    on_thumb = (113, 135, 146)
    wait(lambda: ui.screenshot().getpixel(switch) == on_thumb, "fresh target sends dirty axes")
    ui.click(*switch)
    wait(lambda: ui.screenshot().getpixel(switch) != on_thumb, "full frames are selected")
    ui.screenshot().save(output / f"fresh-{transport}-full-frames.png")
    ui.press("Escape")
    wait(lambda: not ui.changed_region(baseline, timing), "timing popup closes")

    x, focus = (269, 254) if transport == "tcp" else (165, 105)
    ui.click(x, header + 84)
    ui.replace_text(str(primary_address), focus_point=(focus, header + 84))
    ui.press("Tab")
    connect(1)
    seek(20, [(primary, 7999), (secondary, 6499)])
    seek(5, [(primary, 2000), (secondary, 3500)])
    assert primary.sessions == 2 and secondary.sessions == 1
    select_output(ui, header, 0)
    ui.screenshot().save(output / f"reused-{transport}-zero.png")


def run(args):
    transport = args.transport
    pipe = transport == "pipe"
    address_key = "pipe_name" if pipe else "port"
    with tempfile.TemporaryDirectory(prefix=f"rfp-indexed-{transport}-") as temporary, ExitStack() as stack:
        root = Path(temporary)
        config = root / "config"
        profile = config / "rustyfunplayer/settings.json"
        profile.parent.mkdir(parents=True)
        endpoint = root / "mpv.sock"
        runtime = root / "runtime"
        runtime.mkdir(mode=0o700)
        media = create_media(root, f"two native {transport} peers.wav")
        peers = []
        addresses = []
        for index in range(2):
            listener = stack.enter_context(socket.socket(socket.AF_UNIX if pipe else socket.AF_INET))
            if pipe:
                name = f"rfp-test-{index}"
                listener.bind(str(root / f"CoreFxPipe_{name}"))
                addresses.append(name)
            else:
                listener.bind(("127.0.0.1", 0))
                addresses.append(listener.getsockname()[1])
            listener.listen(5)
            peer = StreamPeer(listener, read_only=pipe, minimum_duration_ms=0)
            stack.callback(peer.stop)
            peers.append(peer)
        primary, secondary = peers

        def configured(address, minimum, maximum):
            return {
                "visible": True,
                **({} if pipe else {"host": "127.0.0.1"}),
                address_key: address,
                "expanded": True,
                "dirty_only": False,
                "axes": {"L0": {"minimum": minimum, "maximum": maximum}},
            }

        profile.write_text(
            json.dumps(
                {
                    "source_visible": True,
                    "mpv_endpoint": str(endpoint),
                    "mpv_auto_start": False,
                    "selected_output": transport,
                    "selected_output_index": 1,
                    "auto_skip": {"enabled": False},
                    "allow_window_resize": True,
                    "window_height": 760,
                    "motion": {"L0": {"auto_home_enabled": False, "interpolation": "step"}},
                    transport: configured(addresses[0], 0.2, 0.8),
                    "network_instances": {transport: {"1": configured(addresses[1], 0.25, 0.75)}},
                }
            )
        )
        env = dict(os.environ, XDG_CONFIG_HOME=str(config), XDG_RUNTIME_DIR=str(runtime))
        if pipe:
            env["TMPDIR"] = str(root)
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
        try:
            for restart, name in ((False, "first"), (True, "restart")):
                with ExitStack() as lifetime:
                    app = lifetime.enter_context(
                        process([str(args.binary)], env, args.output / f"{name}.log")
                    )
                    ui = Controls(set(), args.timeout)
                    lifetime.callback(ui.display.close)
                    try:
                        drive(
                            ui,
                            endpoint,
                            primary,
                            secondary,
                            addresses[0],
                            args.output,
                            transport=transport,
                            restart=restart,
                        )
                        ui.close()
                        ui.wait(lambda app=app: app.poll() is not None, "normal application exit")
                        ui.wait(
                            lambda: all(peer.closed == peer.sessions for peer in peers), "both peers close"
                        )
                        assert app.returncode == 0
                        saved = json.loads(profile.read_text())
                        assert saved["selected_output"] == transport and saved["selected_output_index"] == 1
                        assert saved[transport][address_key] == addresses[0]
                        assert saved[transport]["dirty_only"] is False
                        assert saved["network_instances"][transport]["1"][address_key] == addresses[1]
                        (args.output / f"{name}-profile.json").write_text(json.dumps(saved, indent=2) + "\n")
                    finally:
                        if not ui.closed:
                            ui.screenshot().save(args.output / f"{name}-last-state.png")
        finally:
            primary.save(args.output, "primary-wire.jsonl")
            secondary.save(args.output, "secondary-wire.jsonl")
    print(f"PASS indexed {'Pipe' if pipe else 'TCP'} peers, isolated removal and reuse, real mpv and restart")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", default=45.0, type=float)
    parser.add_argument("--transport", default="tcp", choices=("tcp", "pipe"))
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)
    run(options)
