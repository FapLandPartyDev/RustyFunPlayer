#!/usr/bin/env python3
"""Run awaited managed axis actions through native mpv and a Linux serial PTY."""

import argparse
import json
import os
import tempfile
from contextlib import ExitStack
from pathlib import Path

from mpv import execute
from serial_probe import SerialProbe
from smoke_media_shortcuts_x11 import binding
from smoke_mpv_auto_x11 import start_mpv
from smoke_shortcut_x11 import connect_serial, press_button, process
from smoke_vlc_x11 import create_media
from smoke_x11 import Controls, media_ready, wait_for_window_manager

PLUGIN = """\
#:plugin
public sealed class AwaitedAxisFixture : PluginBase
{
    protected override void OnLaunch()
    {
        RegisterAction("AwaitedAxis::Move", RunAsync);
        LogManager.GetCurrentClassLogger().Info("awaited axis fixture registered");
    }

    private async ValueTask RunAsync()
    {
        // Keep both moves active through the default four-second seek sync.
        var first = InvokeActionAsync("Axis::Value::Set", DeviceAxis.Parse("L1"), 0.8, 5.0);
        var second = InvokeActionAsync("Axis::Value::Set", DeviceAxis.Parse("L2"), 0.2, 5.0);
        await first;
        await second;
        LogManager.GetCurrentClassLogger().Info("awaited axis fixture acknowledged");
    }
}
"""


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-awaited-axis-") as temporary, ExitStack() as stack:
        root = Path(temporary)
        config = root / "config"
        runtime = root / "runtime"
        runtime.mkdir(mode=0o700)
        serial = SerialProbe(config, args.output)
        stack.callback(serial.close)
        profile = config / "rustyfunplayer/settings.json"
        plugins = profile.with_name("Plugins")
        plugins.mkdir()
        (plugins / "AwaitedAxisFixture.cs").write_text(PLUGIN)
        media = create_media(root, "Awaited C# motion.wav")
        endpoint = root / "mpv.sock"
        settings = json.loads(profile.read_text())
        settings["serial"].update(visible=True, offload_elapsed_time=True, dirty_only=False)
        settings.update(
            source_visible=True,
            mpv_endpoint=str(endpoint),
            mpv_auto_connect=True,
            source_scan={"delay_ms": 20, "interval_ms": 130},
            motion={axis: {"auto_home_enabled": False} for axis in ("L0", "L1", "L2")},
            shortcuts={"buttons": [binding("AWAITED", "AwaitedAxis::Move")]},
        )
        profile.write_text(json.dumps(settings))
        environment = dict(
            os.environ,
            XDG_CONFIG_HOME=str(config),
            XDG_RUNTIME_DIR=str(runtime),
            XDG_STATE_HOME=str(root / "state"),
        )
        stack.enter_context(start_mpv(media, endpoint, environment, args.output / "mpv.log"))
        stack.enter_context(process(["openbox", "--sm-disable"], environment, args.output / "openbox.log"))
        wait_for_window_manager(args.timeout)
        log = args.output / "app.log"
        app = stack.enter_context(process([str(args.binary)], environment, log))
        ui = Controls(set(), args.timeout)
        stack.callback(ui.display.close)
        ui.wait(lambda: media_ready(endpoint), "actual mpv ready")
        ui.wait(ui.connected, "native mpv attached")
        ui.wait(lambda: "awaited axis fixture registered" in log.read_text(), "compiled managed action")
        connect_serial(ui, serial, args.output / "serial-failure.png")
        execute(endpoint, ["set_property", "time-pos", 20])
        ui.wait(lambda: serial.has_codes(0, {"L0": 6799}), "existing media script produces exact stroke")
        start = serial.count()
        press_button(serial, "AWAITED")
        ui.wait(
            lambda: "awaited axis fixture acknowledged" in log.read_text(), "C# awaited both native receipts"
        )
        ui.wait(
            lambda: serial.has_codes(start, {"L0": 6799, "L1": 6799, "L2": 3200}),
            "both managed moves reached exact TCode while mpv stayed connected",
        )
        ui.screenshot().save(args.output / "applied.png")
        ui.close()
        ui.wait(lambda: app.poll() is not None, "application exits normally")
        assert app.returncode == 0
        ui.wait(lambda: serial.closed_sessions == 1, "native Serial closed")
    print("PASS native awaited C# axis actions through mpv and exact Serial TCode")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=lambda value: Path(value).resolve(), required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=65)
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)
    exercise(options)
