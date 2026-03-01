"""Observe the disconnect pointer gesture while preserving scanner assertions."""

import json
import os
import runpy
import shutil
import sys
import time
from pathlib import Path

from Xlib import X
from smoke_source_scan_order_x11 import source_status
from smoke_x11 import Controls

openbox = "/nix/store/qm4dvl0yk1dr8y8hrlb21r11ym8slxys-openbox-3.6.1/bin"
mpv_bin = "/nix/store/l6s3cjaf56sqp5xl6k9wfdja8c0g5i47-mpv-0.42.0/bin"
os.environ["PATH"] = ":".join((openbox, mpv_bin, os.environ["PATH"]))
assert shutil.which("mpv") == mpv_bin + "/mpv"
output = Path(sys.argv[1])
original_click = Controls.click


def stop_click(self, x, y):
    if (x, y) != (25, 97):
        return original_click(self, x, y)

    trace = []

    def snapshot(label):
        pointer = self.window.query_pointer()
        trace.append({
            "stage": label, "monotonic": time.monotonic(),
            "windowXY": [pointer.win_x, pointer.win_y],
            "rootXY": [pointer.root_x, pointer.root_y],
            "button1Down": bool(pointer.mask & X.Button1Mask),
        })
        (output / "pointer-witness.json").write_text(json.dumps(trace, indent=2) + "\n")
        self.screenshot().save(output / f"pointer-{label}.png")
        return trace[-1]

    before = self.screenshot()
    self.move(x, y)
    self.wait(lambda: self.changed_region(before, (11, 79, 47, 115)), "Stop button hover paint")
    hovered = snapshot("hovered")
    assert hovered["windowXY"] == [x, y] and not hovered["button1Down"], hovered

    self.pointer_button(True)
    try:
        pressed = snapshot("pressed")
        assert pressed["windowXY"] == [x, y] and pressed["button1Down"], pressed
    finally:
        self.pointer_button(False)
    released = snapshot("released")
    assert released["windowXY"] == [x, y] and not released["button1Down"], released

    until = time.monotonic() + 1.5
    while time.monotonic() < until:
        if source_status(self, 1, False):
            snapshot("disconnected-at-fixed-pointer")
            return
        time.sleep(0.025)
    snapshot("still-connected-at-fixed-pointer")


Controls.click = stop_click
script = "/sealed-source/tools/gui/smoke_source_scan_order_x11.py"
sys.argv = [script, "--binary", "/review/launcher", "--output", str(output)]
runpy.run_path(script, run_name="__main__")
