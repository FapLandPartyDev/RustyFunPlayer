import sys
sys.path.insert(0,"/home/node/.t3/projects/multifunplayer-linux/tools/gui")
"""Show and update both front-panel filenames in the compact desktop."""

import json
import os
import sys
import tempfile
from contextlib import ExitStack
from pathlib import Path

from mpv import execute
from serial_probe import SerialProbe
from smoke_shortcut_x11 import process
from smoke_vlc_x11 import create_media
from smoke_x11 import Controls, media_ready, wait_for_window_manager

application, output = map(Path, sys.argv[1:])
with tempfile.TemporaryDirectory(prefix="mfp-front-labels-") as directory, ExitStack() as stack:
    folder = Path(directory)
    config = folder / "config"
    endpoint = folder / "mpv.sock"
    serial = SerialProbe(config, output)
    stack.callback(serial.close)
    first = create_media(folder, "Original_AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA_END.wav", 30)
    later = create_media(folder, "Replacement_BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB_FIN.wav", 30)
    first.with_suffix(".funscript").write_text(json.dumps({
        "actions": [{"at": 0, "pos": 20}, {"at": 30000, "pos": 20}],
    }))
    later.with_suffix(".funscript").write_text(json.dumps({
        "actions": [{"at": 0, "pos": 80}, {"at": 30000, "pos": 80}],
    }))
    settings_file = config / "multifunplayer/settings.json"
    settings = json.loads(settings_file.read_text())
    settings.update(source_visible=True, source_expanded=False, mpv_endpoint=str(endpoint),
                    mpv_auto_start=False, auto_skip={"enabled":False},
                    sync={"duration":0.5}, motion={"L0":{"auto_home_enabled":False}})
    settings["serial"].update(visible=True, dirty_only=False)
    settings_file.write_text(json.dumps(settings))
    context = dict(os.environ, XDG_CONFIG_HOME=str(config), XDG_CACHE_HOME=str(folder / "cache"))
    stack.enter_context(process(["openbox", "--sm-disable"], context, output / "openbox.log"))
    wait_for_window_manager(70)
    stack.enter_context(process(["mpv", "--no-config", "--vo=null", "--ao=null", "--pause",
                                 f"--input-ipc-server={endpoint}", str(first)],
                                context, output / "mpv.log"))
    app = stack.enter_context(process([str(application)], context, output / "app.log"))
    ui = Controls(set(), 70)
    stack.callback(ui.display.close)
    try:
        ui.wait(ui.painted, "compact GPUI painted")
        ui.wait(lambda: media_ready(endpoint), "real mpv is ready")
        bounds = (222, 138, 455, 169)
        initial = ui.screenshot()
        initial.save(output / "idle.png")
        ui.click(26, 97)
        ui.wait(ui.connected, "real mpv connected")
        header = ui.window.get_geometry().height - 65
        ui.wait(lambda: serial.status(ui, header, False), "painted Serial footer")
        ui.click(27, header + 36)
        ui.wait(lambda: serial.has_codes(0, {"L0":3200}), "first script drives the real PTY")
        ui.wait(lambda: ui.changed_region(initial, bounds), "front filenames painted after auto-load")
        first_screen = ui.screenshot()
        first_screen.save(output / "first.png")
        ui.move(300,143)
        import time
        time.sleep(1.6)
        ui.screenshot().save(output / "media-tooltip.png")
        ui.move(300,157)
        time.sleep(1.6)
        ui.screenshot().save(output / "script-tooltip.png")
        ui.move(300,350)
        start = serial.count()
        execute(endpoint, ["loadfile", str(later)])
        ui.wait(lambda: serial.has_codes(start, {"L0":6799}), "replacement script drives the PTY")
        ui.wait(lambda: ui.changed_region(first_screen, bounds), "same region updates on media replacement")
        ui.screenshot().save(output / "replacement.png")
        ui.click(27,97)
        import time
        time.sleep(1.5)
        ui.screenshot().save(output / "disconnected.png")
        ui.close()
        ui.wait(lambda: app.poll() is not None, "app exits normally")
        assert app.returncode == 0
        ui.wait(lambda: serial.closed_sessions == 1, "Serial descriptor released")
    finally:
        if not ui.closed:
            ui.screenshot().save(output / "last.png")
        serial.save()
print("PASS native MPV media and script changes paint front-panel details and drive real Serial")
