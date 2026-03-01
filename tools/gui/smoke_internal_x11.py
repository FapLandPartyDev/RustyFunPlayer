#!/usr/bin/env python3
"""Drive the native Internal playlist, repository matching and serial output."""

import argparse
import json
import os
import tempfile
from contextlib import ExitStack
from pathlib import Path

from serial_probe import SerialProbe
from smoke_media_shortcuts_x11 import binding
from smoke_shortcut_x11 import connect_serial, press_button, process
from smoke_x11 import Controls, wait_for_window_manager


def scripts(directory, name, start, end, duration=20000):
    path = directory / name
    path.write_text(json.dumps({"actions": [{"at": 0, "pos": start}, {"at": duration, "pos": end}]}))
    return path


def toggle_active(controls, x):
    glyph = controls.screenshot().crop((x - 11, 86, x + 11, 108))
    return sum(count for count, color in glyph.getcolors(484) if max(color) < 80) > 8


def manual_duration_painted(controls):
    image = controls.screenshot()
    top, bottom = controls.heatmap_bounds

    def plotted_row(left):
        return next(
            (
                y
                for y in range(top + 3, bottom - 3)
                if any(max(image.getpixel((x, y))) < 210 for x in range(left, left + 8))
            ),
            None,
        )

    # With the old twenty-second duration, the eight-second script has
    # already ended at both samples. The updated plot slopes across them.
    earlier, later = plotted_row(320), plotted_row(541)
    return earlier is not None and later is not None and earlier - later >= 5


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-internal-playlist-") as temporary, ExitStack() as stack:
        directory = Path(temporary)
        config = directory / "config"
        serial = SerialProbe(config, args.output)
        stack.callback(serial.close)
        settings_file = config / "rustyfunplayer/settings.json"
        playlist = directory / "playlist.txt"
        library = directory / "Scripts"
        library.mkdir()
        scripts(directory, "One.funscript", 20, 40)
        scripts(library, "One.surge.funscript", 75, 54)
        # The second entry needs the configured library.
        (directory / "Two.funscript").write_text("not a script")
        scripts(library, "Two.funscript", 80, 62)
        scripts(library, "Two.surge.funscript", 30, 45, duration=8000)
        playlist.write_text("One.funscript\nmissing.funscript\nTwo.funscript\n")
        settings = json.loads(settings_file.read_text())
        settings.update(
            selected_source="internal",
            source_visible=False,
            source_expanded=False,
            internal={"visible": True},
            script_repository={"libraries": [{"directory": str(library), "recursive": False}]},
            sync={"duration": 0.5},
            motion={
                "L0": {"auto_home_enabled": False, "interpolation": "linear"},
                "L1": {"auto_home_enabled": False, "interpolation": "linear"},
            },
        )
        if args.shortcuts:
            settings["shortcuts"] = {
                "buttons": [
                    binding("LOOP", "Internal::Looping::Set", True),
                    binding("LOOPTOGGLE", "Internal::Looping::Toggle"),
                    binding("SHUFFLE", "Internal::Shuffle::Set", True),
                    binding("SHUFFLETOGGLE", "Internal::Shuffle::Toggle"),
                    binding("SCRIPTS", "Internal::LoadAdditionalScripts::Set", True),
                    binding("SCRIPTSTOGGLE", "Internal::LoadAdditionalScripts::Toggle"),
                    binding("PREV", "Internal::Playlist::Prev"),
                    binding("NEXT", "Internal::Playlist::Next"),
                    binding("INDEX", "Internal::Playlist::PlayByIndex", 2),
                    binding("NAME", "Internal::Playlist::PlayByName", "ONE.FUNSCRIPT"),
                    binding("CLEAR", "Internal::Playlist::Clear"),
                ]
            }
        settings["serial"].update(visible=True, dirty_only=False)
        settings_file.write_text(json.dumps(settings))
        runtime = directory / "runtime"
        runtime.mkdir(mode=0o700)
        environment = dict(
            os.environ,
            XDG_CONFIG_HOME=str(config),
            XDG_STATE_HOME=str(directory / "state"),
            XDG_RUNTIME_DIR=str(runtime),
        )
        stack.enter_context(process(["openbox", "--sm-disable"], environment, args.output / "openbox.log"))
        wait_for_window_manager(args.timeout)
        app = stack.enter_context(process([str(args.binary)], environment, args.output / "app.log"))
        controls = Controls(set(), args.timeout)
        stack.callback(controls.display.close)
        wait = controls.wait
        restored = None
        try:
            wait(controls.painted, "internal source painted")
            controls.click(26, 97)
            wait(controls.connected, "native internal source connected")
            controls.click(571, 97)
            wait(lambda: controls.locate_strips() and controls.heatmap_y > 255, "expanded internal playlist")
            wait(
                lambda: min(controls.screenshot().getpixel((300, controls.output_y + 36))) > 140,
                "empty playlist and output footer fully painted",
            )
            controls.screenshot().save(args.output / "empty-playlist.png")
            empty_heatmap_y = controls.heatmap_y
            controls.drop_files([playlist], 200, 152)
            controls.move(510, 94)
            wait(
                lambda: controls.locate_strips() and controls.heatmap_y != empty_heatmap_y,
                "repository-backed playlist and output position",
            )
            header = controls.output_y
            wait(lambda: serial.status(controls, header, False), "native Serial disconnected")
            controls.click(27, header + 36)
            wait(lambda: serial.status(controls, header, True), "native Serial connected")

            def use(button, x):
                if args.shortcuts:
                    press_button(serial, button)
                else:
                    before = controls.screenshot()
                    controls.move(x, 97)
                    wait(
                        lambda: controls.changed_region(before, (x - 14, 80, x + 14, 112)),
                        f"{button} toolbar hover",
                    )
                    controls.pointer_button(True)
                    controls.pointer_button(False)
                controls.move(510, 94)

            assert not toggle_active(controls, 136)
            assert not toggle_active(controls, 172)
            wait(lambda: serial.has_codes(0, {"L0": 3200, "L1": 5000}), "default loads only selected file")
            controls.screenshot().save(args.output / "selected-file-only.png")
            start = serial.count()
            use("SCRIPTS", 100)
            wait(lambda: serial.has_codes(start, {"L0": 3200, "L1": 6499}), "enabled adds the sidecar")
            controls.screenshot().save(args.output / "first-playlist-item.png")
            if args.shortcuts:
                use("SCRIPTSTOGGLE", 100)
                wait(lambda: not toggle_active(controls, 100), "shortcut disables additional scripts")
                start = serial.count()
                use("SCRIPTSTOGGLE", 100)
                wait(
                    lambda: serial.has_codes(start, {"L0": 3200, "L1": 6499}), "shortcut reloads the sidecar"
                )

            use("LOOP", 136)
            wait(lambda: toggle_active(controls, 136), "Loop paints selected")
            if args.shortcuts:
                use("LOOPTOGGLE", 136)
                wait(lambda: not toggle_active(controls, 136), "Loop toggles off")
                use("LOOPTOGGLE", 136)
                wait(lambda: toggle_active(controls, 136), "Loop toggles back on")
            use("SHUFFLE", 172)
            wait(
                lambda: toggle_active(controls, 172) and not toggle_active(controls, 136),
                "Shuffle paints selected and clears Loop",
            )
            # Shuffle can repeat the current row. Turn it off for deterministic
            # Next and Prev checks against the gap in this playlist.
            use("SHUFFLETOGGLE", 172)
            wait(lambda: not toggle_active(controls, 172), "Shuffle toggles off")
            start = serial.count()
            use("NEXT", 244)
            wait(lambda: serial.has_codes(start, {"L0": 6799, "L1": 3800}), "Next skips the missing row")
            start = serial.count()
            use("PREV", 208)
            wait(lambda: serial.has_codes(start, {"L0": 3200, "L1": 6499}), "Prev skips the missing row")
            if args.shortcuts:
                start = serial.count()
                press_button(serial, "INDEX")
                wait(lambda: serial.has_codes(start, {"L0": 6799, "L1": 3800}), "index includes the gap")
                start = serial.count()
                press_button(serial, "NAME")
                wait(lambda: serial.has_codes(start, {"L0": 3200, "L1": 6499}), "name ignores case")
            use("SHUFFLETOGGLE", 172)
            wait(lambda: toggle_active(controls, 172), "Shuffle toggles on")

            wait(controls.locate_strips, "timeline layout with first script")
            start = serial.count()
            controls.click(controls.play_x, controls.play_y)
            wait(lambda: controls.paused(False), "internal playlist plays")
            wait(lambda: len(set(serial.stroke_codes(start))) >= 3, "internal clock advances native motion")
            controls.click(controls.play_x, controls.play_y)
            wait(lambda: controls.paused(True), "internal playlist pauses")
            controls.screenshot().save(args.output / "paused-playlist.png")
            start = serial.count()
            controls.click(92, 223)
            wait(
                lambda: serial.has_codes(start, {"L0": 6799, "L1": 3800}),
                "clicking the second playable row replaces both repository scripts",
            )
            manual = scripts(directory, "manual.funscript", 20, 80, duration=8000)
            start = serial.count()
            controls.drop_files([manual], 200, controls.axis_y + 36)
            wait(
                lambda: serial.has_codes(start, {"L0": 3200, "L1": 3800}),
                "manual eight-second L0 replaces the twenty-second L0 and preserves the eight-second L1",
            )
            wait(controls.locate_strips, "manual duration timeline")
            wait(lambda: manual_duration_painted(controls), "painted eight-second timeline")
            controls.move(510, 94)
            before_hover = controls.screenshot()
            y = controls.heatmap_y
            controls.move(300, y)
            wait(
                lambda: controls.changed_region(before_hover, (260, y - 100, 340, y - 14)),
                "painted hover over the manual duration timeline",
            )
            controls.screenshot().save(args.output / "manual-script-hover.png")
            start = serial.count()
            controls.pointer_button(True)
            controls.pointer_button(False)
            wait(
                lambda: any(4980 <= position <= 5020 for position in serial.stroke_codes(start)),
                "halfway seek uses the active eight-second script duration",
            )
            wait(lambda: controls.seeked(4, 8), "painted halfway scrubber")
            controls.screenshot().save(args.output / "manual-script-halfway.png")

            controls.move(510, 94)
            controls.click(497, 97)
            with_missing = controls.heatmap_y
            wait(
                lambda: controls.locate_strips() and controls.heatmap_y < with_missing,
                "cleanup removes the missing playlist row",
            )
            controls.close()
            wait(lambda: app.poll() is not None, "internal source and output close normally")
            assert app.returncode == 0
            wait(lambda: serial.closed_sessions == 1, "native serial descriptor closed")
            saved = json.loads(settings_file.read_text())["internal"]
            assert saved["playlist"] == str(playlist)
            assert "missing.funscript" in playlist.read_text()
            assert saved["shuffle"] and not saved["looping"]
            assert "load_additional_scripts" not in saved
            (args.output / "saved-internal.json").write_text(json.dumps(saved, indent=2) + "\n")

            reopened = stack.enter_context(
                process([str(args.binary)], environment, args.output / "reopened.log")
            )
            restored = Controls(set(), args.timeout)
            stack.callback(restored.display.close)
            restored.wait(restored.painted, "reopened app painted")
            restored.click(26, 97)
            restored.wait(restored.connected, "saved playlist reconnects")
            restored.wait(lambda: toggle_active(restored, 172), "saved Shuffle remains selected")
            assert not toggle_active(restored, 100), "additional loading resets on cold launch"
            restored.wait(
                lambda: restored.locate_strips() and serial.status(restored, restored.output_y, False),
                "saved playlist and native Serial disconnected",
            )
            restored.screenshot().save(args.output / "reopened-before-serial.png")
            start = serial.count()
            connect_serial(restored, serial, args.output / "reopened-serial-failure.png")
            if args.shortcuts:
                press_button(serial, "SCRIPTS")
            else:
                restored.click(100, 97)
            restored.wait(
                lambda: toggle_active(restored, 100), "additional script mode toggles after restart"
            )
            restored.wait(
                lambda: serial.has_codes(start, {"L0": 3200}) or serial.has_codes(start, {"L0": 6799}),
                "reopened playlist assigns a repository script",
            )
            if args.shortcuts:
                press_button(serial, "CLEAR")
                restored.wait(
                    lambda: restored.locate_strips() and restored.heatmap_y == empty_heatmap_y,
                    "Clear restores the empty playlist and timeline",
                )
                restored.screenshot().save(args.output / "cleared-by-shortcut.png")
            restored.close()
            restored.wait(lambda: reopened.poll() is not None, "reopened app exits")
            assert reopened.returncode == 0
            restored.wait(lambda: serial.closed_sessions == 2, "reopened Serial descriptor closed")
            if args.shortcuts:
                saved = json.loads(settings_file.read_text())["internal"]
                assert saved["playlist"] is None and saved["shuffle"] and not saved["looping"]
        finally:
            if not controls.closed:
                controls.screenshot().save(args.output / "last.png")
            if restored is not None and not restored.closed:
                restored.screenshot().save(args.output / "reopened-last.png")
            serial.save()
    print("PASS native Internal playlist, repository and manual selection, cleanup, restart and Serial TCode")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=lambda path: Path(path).resolve())
    parser.add_argument("--output", required=True, type=Path)
    parser.add_argument("--shortcuts", action="store_true")
    parser.add_argument("--timeout", type=float, default=45.0)
    arguments = parser.parse_args()
    arguments.output.mkdir(parents=True, exist_ok=True)
    exercise(arguments)
