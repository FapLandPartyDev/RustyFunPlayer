#!/usr/bin/env python3
"""Check the main window's natural size and expansion on X11."""

import argparse
import os
import tempfile
from contextlib import ExitStack, suppress
from pathlib import Path

from smoke_shortcut_x11 import process
from smoke_x11 import Controls, wait_for_window_manager
from Xlib.error import BadMatch


def snapshot(controls, output, name, height):
    def painted_size():
        try:
            picture = controls.screenshot()
        except BadMatch:
            # The X11 window can resize between GetGeometry and GetImage.
            return None
        if (
            picture.size == (600, height)
            and picture.getpixel((250, 12)) == (69, 90, 100)
            and picture.getpixel((250, height - 16)) == (245, 245, 245)
        ):
            return picture
        return None

    picture = controls.wait(painted_size, f"{name} painted at its natural size of 600×{height}")
    picture.save(output / f"{name}.png")
    return picture


def check(args):
    args.output.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="rfp-compact-") as temporary, ExitStack() as stack:
        root = Path(temporary)
        runtime = root / "runtime"
        runtime.mkdir(mode=0o700)
        environment = dict(os.environ, XDG_CONFIG_HOME=str(root / "config"), XDG_RUNTIME_DIR=str(runtime))
        stack.enter_context(process(["openbox", "--sm-disable"], environment, args.output / "wm.log"))
        wait_for_window_manager(args.timeout)
        app = stack.enter_context(process([str(args.binary)], environment, args.output / "app.log"))
        controls = Controls(set(), args.timeout)
        stack.callback(controls.display.close)
        try:
            idle = snapshot(controls, args.output, "idle", 408)
            assert idle.getpixel((250, 90)) == (250, 250, 250)
            for y in (43, 99, 223, 259, 305, 361):
                assert idle.getpixel((250, y + 1)) == (245, 245, 245), y

            controls.open_mpv_menu()
            controls.click(520, 97)
            snapshot(controls, args.output, "mpv-collapsed", 444)

            controls.click(571, 97)
            snapshot(controls, args.output, "mpv-expanded", 545)
            controls.click(571, 97)
            snapshot(controls, args.output, "mpv-recollapsed", 444)

            controls.click(571, 313)
            snapshot(controls, args.output, "l0-expanded", 538)
            controls.click(571, 453)
            values = snapshot(controls, args.output, "axis-values-expanded", 601)
            bar_rows = [row for row in range(478, 526) if values.getpixel((105, row)) == (160, 183, 194)]
            assert bar_rows == [*range(490, 500), *range(506, 516)], bar_rows
            controls.click(571, 453)
            snapshot(controls, args.output, "axis-values-recollapsed", 538)
            controls.click(571, 313)
            snapshot(controls, args.output, "l0-recollapsed", 444)

            controls.close()
            controls.wait(lambda: app.poll() is not None, "native window closed")
            assert app.returncode == 0
        finally:
            if not controls.closed:
                with suppress(BadMatch):
                    controls.screenshot().save(args.output / "last-state.png")
    print("PASS native compact desktop, natural expansion and collapse")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=lambda path: Path(path).resolve())
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--timeout", type=float, default=20.0)
    check(parser.parse_args())
