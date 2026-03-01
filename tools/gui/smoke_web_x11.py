#!/usr/bin/env python3
"""Exercise a real browser window and authoritative HTML media events."""

import argparse
import json
import os
import re
import shutil
import subprocess
import tempfile
import threading
from contextlib import ExitStack
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

from serial_probe import SerialProbe
from smoke_shortcut_x11 import process
from smoke_x11 import Controls, wait_for_window_manager

CLIP_SECONDS = 120
SEEK_SECONDS = 20

PAGE = """
<!doctype html>
<title>MFP owned HTML playback</title>
<video controls preload="auto" width="480" height="270" src="/clip.webm"></video>
<script>
const video = document.querySelector('video');
video.addEventListener('loadedmetadata', () => video.currentTime = 2);
let last = '';
setInterval(() => {
  const state = JSON.stringify({time: video.currentTime, rate: video.playbackRate,
      paused: video.paused, ready: video.readyState, host: location.hostname});
  if (state !== last) {
    last = state;
    fetch('/observe', {method: 'POST', body: state}).then(async response => {
      if (response.status === 200) location.href = await response.text();
    });
  }
}, 200);
</script>
"""


class Fixture(SimpleHTTPRequestHandler):
    def do_GET(self):
        if self.path not in ("/clip.webm", "/replacement.webm"):
            return super().do_GET()
        video = self.server.video
        requested = self.headers.get("Range")
        first, last = 0, len(video) - 1
        if requested is not None:
            match = re.fullmatch(r"bytes=(\d+)-(\d*)", requested)
            if match is None:
                self.send_error(416)
                return
            first = int(match[1])
            if match[2]:
                last = min(last, int(match[2]))
            if first > last:
                self.send_error(416)
                return
        self.send_response(206 if requested else 200)
        self.send_header("Content-Type", "video/webm")
        self.send_header("Accept-Ranges", "bytes")
        if requested:
            self.send_header("Content-Range", f"bytes {first}-{last}/{len(video)}")
        self.send_header("Content-Length", str(last - first + 1))
        self.end_headers()
        self.wfile.write(video[first : last + 1])

    def do_POST(self):
        if self.path != "/observe":
            self.send_error(404)
            return
        length = int(self.headers.get("Content-Length", "0"))
        if not 0 < length < 1024:
            self.send_error(413)
            return
        with self.server.guard:
            state = json.loads(self.rfile.read(length))
            self.server.observations.append(state)
            replacement = self.server.replacement
            if replacement:
                self.server.replacement = None
        body = replacement.encode() if replacement else b""
        self.send_response(200 if replacement else 204)
        if body:
            self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        if body:
            self.wfile.write(body)

    def log_message(self, *_):
        pass


def foreground(ui):
    ui.window.configure(stack_mode=0)
    ui.display.sync()


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-web-test-") as root, ExitStack() as stack:
        root = Path(root)
        web = root / "web"
        web.mkdir()
        (web / "index.html").write_text(PAGE)
        (web / "replacement.html").write_text(PAGE.replace("/clip.webm", "/replacement.webm"))
        clip = web / "clip.webm"
        if args.clip is not None:
            shutil.copyfile(args.clip, clip)
        else:
            subprocess.run(
                [
                    "ffmpeg",
                    "-hide_banner",
                    "-loglevel",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    f"color=size=128x72:rate=5:duration={CLIP_SECONDS}",
                    "-f",
                    "lavfi",
                    "-i",
                    f"anullsrc=r=48000:cl=mono:d={CLIP_SECONDS}",
                    "-c:v",
                    "libvpx",
                    "-c:a",
                    "libopus",
                    "-threads",
                    "1",
                    str(clip),
                ],
                check=True,
                timeout=60,
            )
        script = {
            "actions": [
                {"at": 0, "pos": 20},
                {"at": 10000, "pos": 20},
                {"at": 15000, "pos": 80},
                {"at": CLIP_SECONDS * 1000, "pos": 80},
            ],
        }
        (web / "clip.funscript").write_text(json.dumps(script))
        (web / "replacement.funscript").write_text(
            json.dumps(
                {
                    "actions": [{"at": 0, "pos": 40}, {"at": CLIP_SECONDS * 1000, "pos": 40}],
                }
            )
        )
        listener = ThreadingHTTPServer(("127.0.0.1", 0), partial(Fixture, directory=web))
        stack.callback(listener.server_close)
        listener.video = clip.read_bytes()
        listener.observations = []
        listener.replacement = None
        listener.guard = threading.Lock()
        worker = threading.Thread(target=listener.serve_forever, daemon=True)
        worker.start()
        stack.callback(worker.join, 5)
        stack.callback(listener.shutdown)

        config = root / "config"
        context = dict(os.environ, XDG_CONFIG_HOME=str(config), XDG_CACHE_HOME=str(root / "cache"))
        serial = SerialProbe(config, args.output)
        stack.callback(serial.close)
        settings_file = config / "rustyfunplayer/settings.json"
        settings = json.loads(settings_file.read_text())
        settings.update(
            selected_source="web",
            source_visible=False,
            source_expanded=False,
            web={"visible": True, "start_page": f"http://127.0.0.1:{listener.server_port}", "private": True},
            script_repository={"libraries": [{"directory": str(web)}]},
            auto_skip={"enabled": False},
            motion={"L0": {"auto_home_enabled": False}},
            sync={"duration": 0.5},
        )
        if args.chromium:
            settings["web"]["executable"] = str(args.chromium)
        settings["serial"].update(visible=True, dirty_only=False)
        settings_file.write_text(json.dumps(settings))
        stack.enter_context(process(["openbox", "--sm-disable"], context, args.output / "openbox.log"))
        wait_for_window_manager(args.timeout)
        app = stack.enter_context(process([str(args.binary)], context, args.output / "app.log"))
        ui = Controls(set(), args.timeout)
        stack.callback(ui.display.close)
        wait = ui.wait

        def observed(predicate):
            with listener.guard:
                return bool(listener.observations and predicate(listener.observations[-1]))

        try:
            wait(ui.painted, "native Web source painted")
            wait(ui.locate_strips, "empty Web timeline painted")
            ui.click(26, 97)
            wait(ui.connected, "browser handshake and source connected")
            wait(
                lambda: observed(lambda s: s["paused"] and s["ready"] >= 2 and abs(s["time"] - 2) < 0.02),
                "real browser reached its own paused start position",
            )
            foreground(ui)
            header = ui.window.get_geometry().height - 65
            wait(lambda: serial.status(ui, header, False), "native Serial footer painted")
            ui.click(27, header + 36)
            wait(lambda: serial.status(ui, header, True), "Serial connected to kernel PTY")
            wait(lambda: serial.has_codes(0, {"L0": 3200}), "first scripted Web playback plateau")
            # The motion owner can publish Serial before GPUI has painted the
            # duration and registered the heatmap's seek interaction.
            wait(lambda: ui.seeked(2, CLIP_SECONDS), "initial browser position painted on the heatmap")
            ui.screenshot().save(args.output / "loaded.png")

            start = serial.count()
            width = ui.window.get_geometry().width
            seek_x = 10 + round((width - 20) * SEEK_SECONDS / CLIP_SECONDS)
            ui.click(seek_x, ui.heatmap_y)
            wait(
                lambda: observed(lambda state: abs(state["time"] - SEEK_SECONDS) < 1.5),
                "desktop seek reached HTML video",
            )
            wait(lambda: serial.has_codes(start, {"L0": 6799}), "fresh browser seek drove the second plateau")
            ui.click(501, ui.play_y)
            wait(lambda: observed(lambda s: not s["paused"]), "desktop Play reached the real video")
            wait(
                lambda: any(
                    red > 120 and green < 48 and blue < 48
                    for _, (red, green, blue) in ui.screenshot()
                    .crop((490, ui.play_y - 10, 512, ui.play_y + 10))
                    .getcolors(440)
                ),
                "GPUI shows the Pause control",
            )
            ui.click(501, ui.play_y)
            wait(
                lambda: observed(
                    lambda state: state["paused"] and SEEK_SECONDS - 0.5 < state["time"] < CLIP_SECONDS - 2
                ),
                "desktop Pause reached the real video well before its end",
            )
            wait(
                lambda: any(
                    green > 100 and red < 48 and blue < 64
                    for _, (red, green, blue) in ui.screenshot()
                    .crop((490, ui.play_y - 10, 512, ui.play_y + 10))
                    .getcolors(440)
                ),
                "GPUI shows Play after the explicit pause",
            )
            ui.screenshot().save(args.output / "paused.png")
            start = serial.count()
            with listener.guard:
                listener.replacement = f"http://localhost:{listener.server_port}/replacement.html"
            ui.click(501, ui.play_y)
            wait(
                lambda: observed(
                    lambda s: s["host"] == "localhost" and s["paused"] and abs(s["time"] - 2) < 0.02
                ),
                "browser moved to the other site with a new paused media item",
            )
            wait(
                lambda: serial.has_codes(start, {"L0": 4400}),
                "the replacement item's script reached the kernel PTY",
            )
            ui.screenshot().save(args.output / "navigated.png")
            ui.close()
            wait(lambda: app.poll() is not None, "native GPUI app closed normally")
            assert app.returncode == 0
            wait(lambda: serial.closed_sessions == 1, "Serial descriptor released")
        finally:
            if not ui.closed:
                ui.screenshot().save(args.output / "last.png")
            serial.save()
            with listener.guard:
                receipt = args.output / "browser-observations.json"
                receipt.write_text(json.dumps(listener.observations) + "\n")
    print("PASS real native Chromium play, seek, explicit pause, cross-site navigation and Serial")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--chromium", type=Path)
    parser.add_argument("--clip", type=Path, help="Prebuilt synthetic video fixture")
    parser.add_argument("--timeout", type=float, default=60)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    exercise(args)
