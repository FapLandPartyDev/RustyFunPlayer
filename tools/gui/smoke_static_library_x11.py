#!/usr/bin/env python3
"""Build and rebuild a local library index while real mpv drives native Serial."""

import argparse
import json
import os
import tempfile
from contextlib import ExitStack
from pathlib import Path

from mpv import execute, query
from serial_probe import SerialProbe
from smoke_shortcut_x11 import connect, process
from smoke_vlc_x11 import create_media
from smoke_x11 import Controls, wait_for_window_manager


def write_script(path, start, end):
    path.write_text(json.dumps({"actions": [{"at": 0, "pos": start}, {"at": 20000, "pos": end}]}))


def local_tab_underline(controls):
    picture = controls.screenshot()
    return next(
        (
            y
            for y in range(70, picture.height - 165)
            if picture.getpixel((150, y)) != (113, 135, 146)
            and all(picture.getpixel((x, y)) == (113, 135, 146) for x in range(67, 122))
        ),
        None,
    )


def index_button(controls):
    controls.wait(controls.locate_strips, "current media toolbar position")
    point = (49, controls.play_y + 11)
    controls.move(450, controls.play_y)
    normal = controls.screenshot().getpixel(point)
    controls.move(64, controls.play_y)
    controls.wait(lambda: controls.screenshot().getpixel(point) != normal, "repository button hover")
    controls.pointer_button(True)
    controls.pointer_button(False)
    y = controls.wait(lambda: local_tab_underline(controls), "local script repository dialog")
    return (465, y + 150)


def index_menu(controls):
    x, y = index_button(controls)
    controls.click(x, y)

    def painted():
        colors = controls.screenshot().crop((455, y + 22, 556, y + 38)).getcolors(2048)
        return sum(count for count, color in colors if max(color) < 90) > 20

    controls.wait(painted, "index actions displayed")
    return x, y


def snapshot_paths(path):
    if path.is_file():
        snapshot = json.loads(path.read_text())
        return [Path(value) for library in snapshot["libraries"] for value in library["paths"]]
    return []


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-static-library-") as temporary, ExitStack() as stack:
        directory = Path(temporary)
        library = directory / "Library"
        library.mkdir()
        first = create_media(directory, "Café première.wav", 22)
        first.with_suffix(".funscript").unlink()
        second = directory / "Café suivante.wav"
        second.write_bytes(first.read_bytes())
        first_script = library / first.with_suffix(".funscript").name
        second_script = library / second.with_suffix(".funscript").name
        write_script(first_script, 20, 38)
        config = directory / "config"
        serial = SerialProbe(config, args.output)
        stack.callback(serial.close)
        settings_file = config / "rustyfunplayer/settings.json"
        index_file = settings_file.with_name("script-library-indexes.json")
        endpoint = directory / "mpv.sock"
        settings = json.loads(settings_file.read_text())
        settings.update(
            source_visible=True,
            mpv_endpoint=str(endpoint),
            mpv_auto_start=False,
            source_expanded=False,
            script_repository={"libraries": [{"directory": str(library)}]},
            sync={"duration": 0.5},
        )
        settings["serial"].update(visible=True, dirty_only=False)
        settings_file.write_text(json.dumps(settings))

        runtime = directory / "runtime"
        runtime.mkdir(mode=0o700)
        environment = dict(os.environ, XDG_CONFIG_HOME=str(config), XDG_RUNTIME_DIR=str(runtime))
        stack.enter_context(process(["openbox", "--sm-disable"], environment, args.output / "openbox.log"))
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
                    str(first),
                ],
                environment,
                args.output / "mpv.log",
            )
        )
        app = stack.enter_context(process([str(args.binary)], environment, args.output / "app.log"))
        controls = Controls(set(), args.timeout)
        stack.callback(controls.display.close)
        wait = controls.wait
        try:
            connect(controls, endpoint, serial, args.output / "serial-connect-failed.png")
            wait(lambda: serial.has_codes(0, {"L0": 3200}), "live search produced the first target")
            controls.click(*index_button(controls))
            wait(
                lambda: snapshot_paths(index_file) == [first_script],
                "native Create static index published the snapshot",
            )
            controls.screenshot().save(args.output / "indexed-library.png")
            controls.press("Escape")
            wait(lambda: local_tab_underline(controls) is None, "repository dialog closed")
            write_script(second_script, 80, 63)
            execute(endpoint, ["loadfile", str(second)])
            wait(lambda: query(endpoint, "path") == str(second), "mpv loaded the file added after indexing")
            start = serial.count()
            wait(lambda: serial.count() >= start + 25, "real motion frames with stale index")
            assert snapshot_paths(index_file) == [first_script]
            assert not serial.has_codes(start, {"L0": 6799}), (
                "Indexed search saw a file added after the snapshot"
            )
            x, y = index_menu(controls)
            controls.screenshot().save(args.output / "index-menu.png")
            controls.click(x + 22, y + 29)
            wait(
                lambda: set(snapshot_paths(index_file)) == {first_script, second_script},
                "rebuild captured the new script",
            )
            controls.press("Escape")
            wait(lambda: serial.has_codes(start, {"L0": 6799}), "rebuild refreshes currently playing media")
            controls.screenshot().save(args.output / "indexed-script-playing.png")
            controls.close()
            wait(lambda: app.poll() is not None, "normal app exit")
            assert app.returncode == 0
            wait(lambda: serial.closed_sessions == 1, "Serial closed")
            saved = json.loads(settings_file.read_text())["script_repository"]["libraries"]
            assert saved[0]["static_index"] is True
            (args.output / "index.json").write_bytes(index_file.read_bytes())

            def restart(previous, number):
                app = stack.enter_context(
                    process([str(args.binary)], environment, args.output / f"restart-{number}.log")
                )
                current = Controls({previous.window.id}, args.timeout)
                stack.callback(current.display.close)
                start = serial.count()
                connect(current, endpoint, serial, args.output / f"restart-{number}-connect.png")
                return app, current, start

            def close_restored(app, controls, sessions):
                controls.close()
                wait(lambda: app.poll() is not None, "restarted app exited normally")
                assert app.returncode == 0
                wait(lambda: serial.closed_sessions == sessions, "restarted app closed Serial")

            restored, current, start = restart(controls, 2)
            wait(lambda: serial.has_codes(start, {"L0": 6799}), "restart loaded the matching index")
            close_restored(restored, current, 2)

            # Losing a cache must leave an explicit route back to live
            # discovery, even when no writable or active index exists.
            index_file.unlink()
            restored, recovered, start = restart(current, 3)
            wait(lambda: serial.count() >= start + 25, "real output with missing index")
            assert not serial.has_codes(start, {"L0": 6799})
            x, y = index_menu(recovered)
            recovered.screenshot().save(args.output / "missing-index-menu.png")
            recovered.click(x + 22, y + 51)
            wait(lambda: serial.has_codes(start, {"L0": 6799}), "live search recovered without an index")
            recovered.press("Escape")
            close_restored(restored, recovered, 3)
            saved = json.loads(settings_file.read_text())["script_repository"]["libraries"]
            assert not saved[0].get("static_index", False)

        finally:
            if not controls.closed:
                controls.screenshot().save(args.output / "last.png")
            serial.save()
    print("PASS static library creation and explicit rebuild with real mpv and Serial")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=lambda path: Path(path).resolve())
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--timeout", type=float, default=50.0)
    arguments = parser.parse_args()
    arguments.output.mkdir(parents=True, exist_ok=True)
    exercise(arguments)
