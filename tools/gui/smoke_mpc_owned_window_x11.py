"""Verify a delayed local MPC connection survives dismissal of Serial Advanced Settings."""

import argparse
import json
import os
import tempfile
import time
from contextlib import ExitStack
from pathlib import Path
from threading import Event

from serial_advanced import find_popup
from serial_probe import SerialProbe, select_output
from smoke_mpc_x11 import Peer
from smoke_mpv_owned_window_x11 import open_popup
from smoke_shortcut_x11 import connect_serial, process
from smoke_vlc_x11 import create_media
from smoke_x11 import Controls, wait_for_window_manager


class DelayedPeer(Peer):
    def __init__(self, media):
        super().__init__(str(media), str(media))
        self.first_request = Event()
        self.release = Event()
        self.withdrawn = Event()
        self.timeline = []

    def record(self, state):
        self.timeline.append({"state": state, "time": time.monotonic()})

    def reply(self, route):
        if route == "/variables.html":
            if not self.first_request.is_set():
                self.record("initial-request")
                self.first_request.set()
                if not self.release.wait(8):
                    return 503, ""
                self.record("initial-response")
            if self.withdrawn.is_set():
                self.record("withdrawn-response")
                return 503, ""
        return super().reply(route)


def drive(ui, peer, serial, output, close_before_response):
    ui.wait(ui.painted, "native source panel painted")
    ui.window.configure(x=44, y=40, height=920)
    ui.display.sync()
    ui.wait(lambda: ui.window.get_geometry().height == 920 and ui.locate_strips(), "painted resized desktop")
    connect_serial(ui, serial, output / "serial-failure.png")
    select_output(ui, ui.output_y, 1)
    if not SerialProbe.settings_expanded(ui, ui.output_y):
        ui.click(571, ui.output_y + 36)
    ui.wait(lambda: SerialProbe.settings_expanded(ui, ui.output_y), "offline Serial settings")

    ui.click(25, 99)
    ui.wait(peer.first_request.is_set, "first MPC HTTP request is held")
    open_popup(ui, output)
    assert find_popup(ui) is not None
    peer.record("popup-painted")
    if close_before_response:
        ui.press("Escape")
        peer.record("escape")
    peer.release.set()
    ui.wait(ui.connected, "delayed MPC source reaches Connected")
    peer.record("connected")
    if not close_before_response:
        assert find_popup(ui) is not None
        ui.press("Escape")
        peer.record("escape")
    ui.wait(lambda: find_popup(ui) is None, "native popup closes")
    peer.record("popup-closed")
    ui.wait(lambda: ui.seeked(6.25, 30), "initial remote position paints after dismissal")
    ui.wait(lambda: serial.stroke_codes(0)[-5:] == [3200] * 5, "initial low TCode plateau")
    start = serial.count()
    peer.set_state(1, position=20000)
    ui.wait(lambda: ui.seeked(20, 30), "post-popup remote seek paints")
    ui.wait(lambda: serial.stroke_codes(start)[-5:] == [6799] * 5, "post-popup high TCode plateau")
    peer.record("high-plateau")
    ui.screenshot().save(output / "connected-after-popup.png")
    peer.withdrawn.set()
    ui.wait(ui.source_selected, "source errors paint MPC Disconnected after popup dismissal")
    ui.wait(lambda: ui.locate_strips() and not ui.seeked(20, 30), "disconnected source clears the playhead")
    peer.record("disconnected")
    start = serial.count()
    ui.wait(lambda: serial.stroke_codes(start)[-5:] == [6799] * 5, "disabled auto-home keeps exact L06799")
    peer.record("retained-after-disconnect")
    ui.screenshot().save(output / "disconnected-after-popup.png")


def exercise(args):
    output = args.output
    with tempfile.TemporaryDirectory(prefix="rfp-source-lifecycle-") as temporary, ExitStack() as stack:
        root = Path(temporary)
        media = create_media(root, "Delayed MPC.wav")
        peer = stack.enter_context(DelayedPeer(media))
        config = root / "config"
        runtime = root / "runtime"
        runtime.mkdir(mode=0o700)
        serial = SerialProbe(config, output)
        stack.callback(serial.close)
        profile = config / "rustyfunplayer/settings.json"
        settings = json.loads(profile.read_text())
        settings["serial"].update(visible=True, dirty_only=False, offload_elapsed_time=True)
        settings.update(
            allow_window_resize=True,
            source_visible=False,
            source_expanded=True,
            selected_source="mpc",
            mpc={"visible": True, "endpoint": f"127.0.0.1:{peer.server_address[1]}"},
            serial_instances={"1": {"visible": True}},
            script_repository={"enabled": True, "libraries": [{"directory": str(root), "recursive": False}]},
            auto_skip={"enabled": False},
            motion={"L0": {"auto_home_enabled": False}},
        )
        profile.write_text(json.dumps(settings))
        environment = dict(
            os.environ,
            XDG_CONFIG_HOME=str(config),
            XDG_STATE_HOME=str(root / "state"),
            XDG_RUNTIME_DIR=str(runtime),
        )
        stack.enter_context(process(["openbox", "--sm-disable"], environment, output / "openbox.log"))
        wait_for_window_manager(args.timeout)
        app = stack.enter_context(process([str(args.binary)], environment, output / "app.log"))
        ui = Controls(set(), args.timeout)
        stack.callback(ui.display.close)
        try:
            drive(ui, peer, serial, output, args.close_before_response)
            ui.close()
            ui.wait(lambda: app.poll() is not None, "normal desktop exit")
            ui.wait(lambda: serial.closed_sessions == 1, "complete Serial exit")
            assert app.returncode == 0
        finally:
            peer.release.set()
            if not ui.closed:
                ui.screenshot().save(output / "failure.png")
            (output / "peer-timeline.json").write_text(json.dumps(peer.timeline, indent=2) + "\n")
    print("PASS delayed MPC connection, source retirement and exact Serial after native popup dismissal")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=lambda value: Path(value).resolve(), required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=20)
    parser.add_argument("--close-before-response", action="store_true")
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    exercise(args)
