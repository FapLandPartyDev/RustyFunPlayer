#!/usr/bin/env python3
"""Open the native Information dialog and exercise its three browser actions."""

import argparse
import os
import tempfile
from contextlib import ExitStack
from pathlib import Path

from smoke_shortcut_x11 import process
from smoke_x11 import Controls, wait_for_window_manager

LINKS = (
    "https://patreon.com/Yoooi",
    "https://yoooi0.github.io/MultiFunPlayer",
    "https://github.com/Yoooi0/MultiFunPlayer",
)


def check(args):
    args.output.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="rfp-information-") as temporary, ExitStack() as stack:
        root = Path(temporary)
        runtime = root / "runtime"
        runtime.mkdir(mode=0o700)
        rendered = args.output / "browser-requests.txt"
        opener = root / "xdg-open"
        opener.write_text('#!/bin/sh\nprintf "%s\\n" "$1" >> "$RFP_TEST_BROWSER_RECEIPT"\n')
        opener.chmod(0o700)
        env = dict(
            os.environ,
            PATH=f"{root}:{os.environ['PATH']}",
            BROWSER=str(opener),
            XDG_CONFIG_HOME=str(root / "config"),
            XDG_RUNTIME_DIR=str(runtime),
            RFP_TEST_BROWSER_RECEIPT=str(rendered.resolve()),
        )
        stack.enter_context(process(["openbox", "--sm-disable"], env, args.output / "wm.log"))
        wait_for_window_manager(args.timeout)
        app = stack.enter_context(process([str(args.binary)], env, args.output / "app.log"))
        controls = Controls(set(), args.timeout)
        stack.callback(controls.display.close)
        wait = controls.wait
        wait(controls.painted, "workspace painted")
        normal = controls.screenshot()
        normal.save(args.output / "idle.png")

        def dialog_top():
            view = controls.screenshot()
            if max(view.getpixel((20, 110))) >= max(normal.getpixel((20, 110))) - 6:
                return None
            return next((y for y in range(1, 130) if view.getpixel((75, y)) == (255, 255, 255)), None)

        controls.click(563, 16)
        top = wait(dialog_top, "native Information dialog painted")
        controls.screenshot().save(args.output / "information.png")
        for index, x in enumerate((150, 300, 450), 1):
            controls.click(x, top + 159)
            wait(
                lambda index=index: rendered.is_file() and len(rendered.read_text().splitlines()) == index,
                "exact system browser invocation",
            )
        assert rendered.read_text().splitlines() == list(LINKS)
        controls.click(527, top + 17)
        wait(lambda: not dialog_top(), "Information closed by its close button")
        controls.click(563, 16)
        wait(dialog_top, "Information reopened")
        controls.press("Escape")
        wait(lambda: not dialog_top(), "Information closed by Escape")
        controls.close()
        assert app.wait(timeout=args.timeout) == 0
    print("PASS native Information dialog, browser actions and dismissal")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=lambda path: Path(path).resolve())
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--timeout", type=float, default=35.0)
    check(parser.parse_args())
