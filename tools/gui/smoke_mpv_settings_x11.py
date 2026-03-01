#!/usr/bin/env python3
"""Check the compact MPV card and configure a real Unix IPC endpoint."""

import argparse
import json
import os
import tempfile
from contextlib import ExitStack
from pathlib import Path

from mpv import query
from smoke_mpv_auto_x11 import start_mpv
from smoke_shortcut_x11 import process
from smoke_vlc_x11 import create_media
from smoke_x11 import Controls, media_ready, wait_for_window_manager


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-mpv-settings-") as temporary, ExitStack() as stack:
        root = Path(temporary)
        config = root / "config/rustyfunplayer"
        config.mkdir(parents=True)
        profile = config / "settings.json"
        runtime = root / "runtime"
        runtime.mkdir(mode=0o700)
        endpoint = root / "new mpv.sock"
        profile.write_text(json.dumps({"source_visible": True, "mpv_endpoint": str(root / "unused.sock")}))
        environment = dict(os.environ, XDG_CONFIG_HOME=str(config.parent), XDG_RUNTIME_DIR=str(runtime))
        media = create_media(root, "mpv settings fixture.wav")
        stack.enter_context(process(["openbox", "--sm-disable"], environment, args.output / "openbox.log"))
        wait_for_window_manager(args.timeout)
        stack.enter_context(start_mpv(media, endpoint, environment, args.output / "mpv.log"))

        def launch(name):
            app = stack.enter_context(process([str(args.binary)], environment, args.output / f"{name}.log"))
            ui = Controls(set(), args.timeout)
            stack.callback(ui.display.close)
            ui.wait(ui.painted, "MPV card painted")
            return app, ui

        def close(app, ui):
            ui.close()
            ui.wait(lambda: app.poll() is not None, "desktop closes normally")
            assert app.returncode == 0

        app, ui = launch("app")
        try:
            ui.click(571, 97)
            ui.wait(lambda: ui.window.get_geometry().height == 545, "expanded 96-DPI MPV card height")
            ui.wait(ui.locate_strips, "expanded card and following controls painted")
            ui.wait(lambda: min(ui.screenshot().getpixel((300, 522))) > 210, "entire desktop repainted")
            expanded = ui.screenshot()
            expanded.save(args.output / "expanded.png")

            # Turn off Auto-start so a successful connection proves that the
            # configured endpoint reached the independently launched peer.
            ui.click(101, 97)
            ui.click(528, 148)

            def ipc_dialog_painted():
                image = ui.screenshot()
                return min(image.getpixel((300, 301))) >= 248 and max(image.getpixel((130, 220))) < 240

            ui.wait(ipc_dialog_painted, "IPC endpoint dialog content painted")
            ui.screenshot().save(args.output / "ipc-dialog.png")
            ui.click(300, 282)
            before_text = ui.screenshot()
            ui.replace_text(str(endpoint), focus_point=(138, 282))
            ui.wait(
                lambda: ui.changed_region(before_text, (143, 276, 460, 289)), "IPC endpoint text repainted"
            )
            ui.press("Escape")
            ui.wait(
                lambda: ui.screenshot().getpixel((12, 200)) == expanded.getpixel((12, 200)), "dialog closed"
            )
            ui.wait(lambda: media_ready(endpoint), "external mpv ready")
            ui.click(27, 97)
            ui.wait(ui.connected, "MPV attaches using the edited endpoint")
            assert query(endpoint, "path") == str(media)
            ui.screenshot().save(args.output / "connected.png")
            close(app, ui)
            settings = json.loads(profile.read_bytes())
            assert settings["mpv_endpoint"] == str(endpoint) and not settings["mpv_auto_start"]
        finally:
            if not ui.closed:
                ui.screenshot().save(args.output / "last.png")

        reopened, restored = launch("restart")
        try:
            restored.wait(lambda: restored.window.get_geometry().height == 545, "expanded layout restored")
            restored.click(27, 97)
            restored.wait(restored.connected, "restored IPC endpoint attaches to the same real mpv")
            close(reopened, restored)
        finally:
            if not restored.closed:
                restored.screenshot().save(args.output / "restart-last.png")
    print("PASS compact native MPV settings and edited Unix socket across restart")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=45)
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)
    exercise(options)
