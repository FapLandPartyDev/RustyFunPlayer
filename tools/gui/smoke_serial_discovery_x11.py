#!/usr/bin/env python3
"""Exercise the native Serial chooser with a controlled USB enumeration and a real PTY."""

import argparse
import errno
import json
import os
import subprocess
import tempfile
import time
from contextlib import ExitStack
from pathlib import Path

from serial_probe import SerialProbe
from smoke_shortcut_x11 import process
from smoke_vlc_x11 import create_media
from smoke_x11 import Controls, media_ready, wait_for_window_manager

PRODUCT = "Fixture USB Controller"
MANUFACTURER = "Test Instruments"
STABLE_PORT = "/dev/serial/by-id/usb-Fixture_Controller_RFP-TEST-0001"


def usb_fixture(testbed):
    tty = testbed / "sys/class/tty/ttyUSB12"
    device = testbed / "sys/devices/usb1/1-1"
    interface = device / "1-1:1.0"
    aliases = testbed / "dev/serial/by-id"
    for directory in (tty, interface, testbed / "sys/bus/usb", aliases):
        directory.mkdir(parents=True)
    (tty / "device").symlink_to("../../../devices/usb1/1-1/1-1:1.0")
    (interface / "subsystem").symlink_to("../../../../bus/usb")
    for attribute, value in (
        ("idVendor", "0403"),
        ("idProduct", "6001"),
        ("serial", "MFP-TEST-0001"),
        ("product", PRODUCT),
        ("manufacturer", MANUFACTURER),
    ):
        (device / attribute).write_text(value + "\n")
    (testbed / "dev/ttyUSB12").touch()
    (aliases / Path(STABLE_PORT).name).symlink_to("../../ttyUSB12")
    return device / "product"


def attach_probe(fifo):
    try:
        return os.open(fifo, os.O_WRONLY | os.O_NONBLOCK)
    except OSError as error:
        if error.errno != errno.ENXIO:
            raise
        return None


def select_port(ui, header, output):
    bounds = (37, header + 98, 195, header + 113)
    before = ui.screenshot()
    ui.click(169, header + 86)
    ui.wait(lambda: ui.changed_region(before, bounds), "USB metadata chooser paints")
    ui.screenshot().save(output / "usb-metadata.png")
    ui.press("Down")
    ui.press("Return")


def run(args):
    with tempfile.TemporaryDirectory(prefix="rfp-serial-discovery-") as temporary, ExitStack() as stack:
        root = Path(temporary)
        mock = root / "mock"
        product = usb_fixture(mock)
        config = root / "config"
        serial = SerialProbe(config, args.output)
        stack.callback(serial.close)
        profile = config / "rustyfunplayer/settings.json"
        settings = json.loads(profile.read_text())
        endpoint = root / "mpv.sock"
        runtime = root / "runtime"
        runtime.mkdir(mode=0o700)
        settings.update(source_visible=True, mpv_endpoint=str(endpoint), mpv_auto_start=False)
        settings["serial"].update(visible=True, expanded=True, dirty_only=False)
        profile.write_text(json.dumps(settings))
        environment = dict(
            os.environ,
            XDG_CONFIG_HOME=str(config),
            XDG_STATE_HOME=str(root / "state"),
            XDG_RUNTIME_DIR=str(runtime),
        )
        mock_environment = dict(environment, UMOCKDEV_DIR=str(mock))
        binary = [str(args.umockdev_wrapper), str(args.binary)]
        probe = subprocess.run(
            [*binary, "--internal-list-serial-ports"],
            env=mock_environment,
            check=True,
            capture_output=True,
            timeout=5,
        )
        discovered = json.loads(probe.stdout)
        assert discovered == [
            {
                "path": {"Unix": list(STABLE_PORT.encode())},
                "name": f"{PRODUCT} (ttyUSB12)",
                "manufacturer": MANUFACTURER,
                "device_id": STABLE_PORT,
            }
        ], discovered
        (args.output / "discovered.json").write_bytes(probe.stdout + b"\n")
        stack.enter_context(process(["openbox", "--sm-disable"], environment, args.output / "openbox.log"))
        wait_for_window_manager(args.timeout)
        media = create_media(root, "serial discovery fixture.wav")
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
        app = stack.enter_context(process(binary, mock_environment, args.output / "app.log"))
        ui = Controls(set(), args.timeout)
        stack.callback(ui.display.close)
        ui.wait(ui.painted, "main window paints")
        ui.wait(endpoint.exists, "real mpv IPC socket")
        ui.wait(lambda: media_ready(endpoint), "mpv paused with the fixture")
        ui.click(25, 99)
        ui.wait(ui.connected, "native mpv connected")
        ui.wait(ui.locate_strips, "main strips paint")
        header = ui.output_y
        ui.wait(lambda: SerialProbe.settings_expanded(ui, header), "Serial settings paint")
        ui.move(300, header + 87)
        time.sleep(0.3)
        idle = ui.screenshot()

        product.unlink()
        os.mkfifo(product)
        ui.click(199, header + 86)
        with os.fdopen(
            ui.wait(lambda: attach_probe(product), "actual discovery child waits on sysfs"), "w"
        ) as fifo:
            region = (16, header + 27, 38, header + 45)
            ui.wait(lambda: ui.changed_region(idle, region), "Connect paints disabled during discovery")
            ui.click(28, header + 36)
            ui.click(169, header + 86)
            time.sleep(0.35)
            assert serial.count() == 0, "manual Connect started a worker during refresh"
            assert not SerialProbe.status(ui, header, True)
            ui.screenshot().save(args.output / "refresh-blocks-connect.png")
            fifo.write(PRODUCT + "\n")

        ui.move(300, header + 87)
        ui.wait(lambda: not ui.changed_region(idle, region), "Connect becomes available after discovery")
        ui.click(28, header + 36)
        ui.wait(lambda: SerialProbe.status(ui, header, True), "manual Connect opens the real PTY")
        ui.wait(lambda: serial.has_codes(0, {"L0": 3200}), "real mpv routes known stroke through the PTY")
        ui.wait(lambda: serial.count() >= 40, "forty complete motion frames")
        ui.click(28, header + 36)
        ui.wait(lambda: serial.closed_sessions == 1, "manual Disconnect joins the output")
        ui.wait(lambda: SerialProbe.status(ui, header, False), "Serial returns to Disconnected")
        select_port(ui, header, args.output)
        ui.close()
        ui.wait(lambda: app.poll() is not None, "normal application exit")
        assert app.returncode == 0
        saved = json.loads(profile.read_text())
        assert saved["serial"]["path"] == STABLE_PORT, saved["serial"]["path"]
        (args.output / "saved-serial.json").write_text(json.dumps(saved["serial"], indent=2) + "\n")
    print("PASS USB name, manufacturer and stable path with real mpv/Serial after a blocked native refresh")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--umockdev-wrapper", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=15)
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)
    run(options)
