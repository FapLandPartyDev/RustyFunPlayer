"""Kernel PTY peer for the actual desktop playback workflow, without a fake port."""

import errno
import json
import os
import re
import select
import subprocess
import threading
import time

from mpv import execute, query


def add_output(controls, header, target, capture=None, *, keyboard=False):
    before = controls.screenshot()
    controls.click(536, header)
    options = ("Buttplug.io", "File", "Pipe", "Serial", "TCP", "The Handy", "UDP", "WebSocket")
    index = options.index(target)
    # The vertical dashboard snaps the right-anchored popup to the window edge.
    left = before.width - 8 - 87
    top = max(8, min(header - 153, before.height - 8 - 307))
    x = left + 43
    y = top + 24 + 37 * index
    row = (x - 22, y - 8, x + 22, y + 8)
    controls.wait(lambda: controls.changed_region(before, row), f"painted {target} option")
    if capture is not None:
        controls.screenshot().save(capture)
    if keyboard:
        controls.press("Down")
        controls.press("Tab", shift=True)
        controls.press("Tab")
        for _ in range(index):
            controls.press("Down")
        controls.press("Return")
    else:
        controls.click(x, y)


def output_tab_selected(controls, header, index):
    offset = 100 * index
    close_icon = controls.screenshot().crop((97 + offset, header - 14, 107 + offset, header - 3))
    return sum(count for count, color in close_icon.getcolors() if max(color) < 108) > 3


def select_output(controls, header, index):
    controls.click(52 + 100 * index, header)
    controls.wait(
        lambda: output_tab_selected(controls, header, index),
        f"output tab {index} paints its selected close control",
    )


class SerialProbe:
    def __init__(self, configuration, output, max_bytes=4_000_000, *, firmware=None):
        self.master, slave = os.openpty()
        self.path = os.ttyname(slave)
        os.close(slave)
        os.set_blocking(self.master, False)
        self.output = output
        self.max_bytes = max_bytes
        self.firmware = firmware
        self.frames = []
        self.raw = bytearray()
        self.tail = bytearray()
        self.closed_sessions = 0
        self.seen = False
        self.error = None
        self.interpolation_label = None
        self.lock = threading.Lock()
        self.stop = threading.Event()
        settings = {
            "serial": {
                "path": self.path,
                "preserve_pins": True,
                "axes": {
                    axis: {"minimum": 0.2, "maximum": 0.8} for axis in ("L0", "L1", "L2", "R0", "R1", "R2")
                },
            }
        }
        target = configuration / "rustyfunplayer/settings.json"
        target.parent.mkdir(parents=True)
        target.write_text(json.dumps(settings))
        self.thread = threading.Thread(target=self.read, name="rfp-serial-peer")
        self.thread.start()

    def read(self):
        try:
            while not self.stop.is_set():
                if not select.select([self.master], [], [], 0.1)[0]:
                    continue
                try:
                    data = os.read(self.master, 65536)
                except BlockingIOError:
                    continue
                except OSError as error:
                    if error.errno != errno.EIO:
                        raise
                    if self.seen:
                        with self.lock:
                            assert not self.tail, "A disconnected serial session left an unterminated frame"
                            self.closed_sessions += 1
                        self.seen = False
                    self.stop.wait(0.01)
                    continue
                if not data:
                    continue
                self.seen = True
                with self.lock:
                    self.raw.extend(data)
                    assert len(self.raw) <= self.max_bytes, "Serial trace exceeded the test capture budget"
                    self.tail.extend(data)
                    while b"\n" in self.tail:
                        line, _, self.tail = self.tail.partition(b"\n")
                        text = line.decode("ascii")
                        if not text and self.firmware is not None and not self.frames:
                            # The version query first ends a partial firmware boot command.
                            continue
                        assert text, "Blank TCode frame"
                        if self.firmware is not None and text == "D1":
                            self.frames.append({"time": time.monotonic(), "data": text + "\n"})
                            if self.firmware:
                                reply = (self.firmware + "\r\n").encode("ascii")
                                os.write(self.master, reply[:4])
                                self.stop.wait(0.03)
                                os.write(self.master, reply[4:])
                            continue
                        for command in text.split(" "):
                            syntax = r"([LR][012])(\d{4})(?:I\d+)?"
                            if self.firmware is not None:
                                syntax += r"(?:G-?\d+)?"
                            match = re.fullmatch(syntax, command)
                            assert match, f"Malformed wire command {command!r}"
                            minimum, maximum = (3000, 6999) if match[1] == "L0" else (2000, 7999)
                            assert minimum <= int(match[2]) <= maximum, (
                                f"Output exceeded configured limits: {command}"
                            )
                        self.frames.append({"time": time.monotonic(), "data": text + "\n"})
        except BaseException as error:
            self.error = error

    def count(self):
        if self.error:
            raise self.error
        with self.lock:
            return len(self.frames)

    def stroke(self, after, predicate):
        if self.error:
            raise self.error
        with self.lock:
            return any(
                predicate(int(match[1]) / 9999)
                for frame in self.frames[after:]
                if (match := re.search(r"(?:^| )L0(\d{4})", frame["data"]))
            )

    def full_frame_after(self, after):
        if self.error:
            raise self.error
        with self.lock:
            return any(len(frame["data"].split()) == 6 for frame in self.frames[after:])

    def stroke_codes(self, after, axis="L0"):
        if self.error:
            raise self.error
        with self.lock:
            return [
                int(match[1])
                for frame in self.frames[after:]
                if (match := re.search(rf"(?:^| ){axis}(\d{{4}})", frame["data"]))
            ]

    def has_codes(self, after, expected):
        if self.error:
            raise self.error
        with self.lock:
            return any(
                all(
                    re.search(rf"(?:^| ){axis}{value:04d}(?:I\d+)?(?: |\n)", frame["data"])
                    for axis, value in expected.items()
                )
                for frame in self.frames[after:]
            )

    @staticmethod
    def motion_enabled(controls, x, y):
        colors = controls.screenshot().crop((x - 13, y - 13, x + 13, y + 13)).getcolors(4096)
        return sum(count for count, (r, g, b) in colors if g > r + 40 and g > b + 30) > 3

    @staticmethod
    def motion_field_lines(controls, column, toolbar_y):
        palette = ((117, 117, 117), (113, 135, 146))
        image = controls.screenshot()
        return [
            row
            for row in range(toolbar_y + 65, min(toolbar_y + 200, image.height))
            if all(image.getpixel((x, row)) in palette for x in range(column, column + 10))
        ]

    def open_motion(self, controls, wait, x, column, fields):
        toolbar_y = controls.axis_y + 36
        controls.click(x, toolbar_y)

        def ready():
            lines = self.motion_field_lines(controls, column, toolbar_y)
            return lines if len(lines) == fields else None

        return toolbar_y, wait(ready, "painted motion popover")

    def close_motion(self, controls, wait, column, toolbar_y):
        controls.press("Escape")
        wait(lambda: not self.motion_field_lines(controls, column, toolbar_y), "closed motion popup")

    def speed_limit(self, controls, wait, enabled, value=None):
        y, (line,) = self.open_motion(controls, wait, 244, 300, 1)
        if value is not None:
            controls.click(330, line - 11)
            controls.replace_text(value, focus_point=(300, line), focus_color=(113, 135, 146))
            controls.press("Return")
        controls.click(313, y + 42)
        wait(lambda: self.motion_enabled(controls, 244, y) == enabled, "applied speed-limit toggle")
        controls.screenshot().save(self.output / f"speed-limit-{'on' if enabled else 'off'}.png")
        self.close_motion(controls, wait, 300, y)

    def home_settings(self, controls, wait):
        y, lines = self.open_motion(controls, wait, 316, 400, 3)
        for line in lines[:2]:
            controls.click(410, line - 11)
            controls.replace_text("0.5", focus_point=(400, line), focus_color=(113, 135, 146))
            controls.press("Return")
        controls.screenshot().save(self.output / "auto-home-settings.png")
        self.close_motion(controls, wait, 400, y)

    def stepper_gestures(self, controls, wait):
        y, (line,) = self.open_motion(controls, wait, 244, 300, 1)
        controls.click(330, line - 11)
        wait(lambda: controls.screenshot().getpixel((300, line)) == (113, 135, 146), "numeric focus")
        before = controls.screenshot()
        controls.pointer_button(True, button=4)
        controls.pointer_button(False, button=4)
        # The inverse-speed readout is steady and responds to each actual value
        # change, without noise from the caret or from the animated toolbar.
        readout = (310, line + 5, 430, line + 23)
        wait(lambda: controls.changed_region(before, readout), "focused wheel steps speed")
        before = controls.screenshot()
        controls.move(403, line - 11)
        controls.pointer_button(True)
        try:
            wait(lambda: controls.changed_region(before, readout), "pointer press steps speed")
            first_step = controls.screenshot()
            wait(lambda: controls.changed_region(first_step, readout), "held button repeats")
        finally:
            controls.move(540, line - 11)
            controls.pointer_button(False)
        # Leave enough time for any in-flight frame and a second repeat delay.
        time.sleep(0.15)
        released = controls.screenshot()
        time.sleep(0.6)
        assert not controls.changed_region(released, readout), "Speed continued changing after release"
        released.save(self.output / "speed-stepper-released.png")
        self.close_motion(controls, wait, 300, y)

    def smart_limit(self, controls, wait, endpoint):
        toolbar = controls.axis_y + 36
        primary = (113, 135, 146)

        def dot(x, y):
            return controls.screenshot().getpixel((x, y)) == primary

        def plot_top():
            image = controls.screenshot()
            rows = [y for y in range(toolbar + 78, toolbar + 100) if image.getpixel((266, y)) == primary]
            return rows[len(rows) // 2] if len(rows) >= 8 else None

        # An idle axis can appear centered on the wire due to the output
        # fallback for undefined engine samples. Give L1 its own live script.
        input_script = endpoint.with_name("smart-limit-input.funscript")
        input_script.write_text(json.dumps({"actions": [{"at": 0, "pos": 60}, {"at": 30000, "pos": 60}]}))
        controls.click(78, controls.axis_y)
        wait(lambda: controls.selected_axis(1), "selected independent input axis")
        controls.drop_files([input_script], 79, controls.axis_y)
        execute(endpoint, ["set_property", "time-pos", "5.0000"])
        execute(endpoint, ["set_property", "pause", "no"])
        start = self.count()
        wait(lambda: 5599 in self.stroke_codes(start, "L1"), "scripted smart limit input on serial wire")
        controls.click(32, controls.axis_y)
        wait(lambda: controls.selected_axis(0), "selected limited axis")
        wait(lambda: self.stroke(start, lambda value: value < 0.38), "unlimited stroke before smart limit")
        controls.click(208, toolbar)
        top = wait(plot_top, "smart limit graph with original control points")
        controls.move(440, toolbar + 95)
        controls.screenshot().save(self.output / "smart-limit-default.png")
        controls.click(320, toolbar + 48)
        controls.move(287, toolbar + 98)
        wait(
            lambda: controls.screenshot().getpixel((320, toolbar + 98)) == (229, 229, 229),
            "painted L1 menu hover",
        )
        controls.click(287, toolbar + 98)
        wait(lambda: self.motion_enabled(controls, 208, toolbar), "L1 smart limit input selected")
        controls.click(330, toolbar + 299)
        controls.replace_text("75", focus_point=(305, toolbar + 310), focus_color=primary)
        controls.press("Return")
        top = wait(plot_top, "painted graph after the target edit")

        # Double-click adds and removes a point without disturbing its neighbors.
        for visible in (True, False):
            controls.click(311, top + 63)
            time.sleep(0.04)
            controls.click(311, top + 63)
            # The white preview cursor can briefly cover the point's center.
            controls.move(425, toolbar + 95)
            wait(
                lambda visible=visible: dot(315, top + 63) == visible, f"smart limit point visible={visible}"
            )
            time.sleep(0.55)

        # Move the 90%,0% point left and beyond the plot's bottom edge. The
        # graph clamps output at zero, so the independent L1=60% input drives
        # the limited stroke to the configured target, 75% before output range.
        start = self.count()
        controls.move(347, top + 124)
        controls.pointer_button(True)
        try:
            controls.move(285, top + 145)
            wait(lambda: dot(285, top + 124), "dragged and clamped curve point")
        finally:
            controls.pointer_button(False)
        wait(lambda: self.stroke(start, lambda value: value == 5999 / 9999), "exact limited stroke")
        controls.screenshot().save(self.output / "smart-limit-value.png")

        before = controls.screenshot()
        controls.click(326, toolbar + 271)
        wait(
            lambda: controls.changed_region(before, (247, toolbar + 285, 376, toolbar + 334)),
            "opened smart limit mode menu",
        )
        controls.press("Down")
        controls.press("Down")
        controls.press("Return")

        def speed_painted():
            image = controls.screenshot()
            label = (247, toolbar + 264, 291, toolbar + 279)
            return (
                image.getpixel((301, toolbar + 271)) == (255, 255, 255)
                and image.crop(label).tobytes() != before.crop(label).tobytes()
                and image.getpixel((305, toolbar + 310)) not in ((117, 117, 117), primary)
            )

        wait(
            speed_painted,
            "closed mode menu and painted Speed mode with no target input",
        )
        controls.screenshot().save(self.output / "smart-limit-speed.png")
        start = self.count()
        execute(endpoint, ["set_property", "time-pos", "25.0000"])
        wait(lambda: self.count() >= start + 20, "smart speed limit wire frames")
        frozen = self.stroke_codes(start)
        assert len(frozen) >= 20 and set(frozen) == {5999}, "Zero curve factor allowed speed"

        start = self.count()
        controls.click(375, toolbar + 48)
        wait(lambda: not self.motion_enabled(controls, 208, toolbar), "smart limit input cleared")
        wait(lambda: self.stroke(start, lambda value: value > 0.62), "clearing smart limit resumes motion")
        controls.press("Escape")
        execute(endpoint, ["set_property", "pause", "yes"])
        wait(lambda: controls.paused(True), "paused after smart limit exercise")
        (self.output / "smart-limit-observation.json").write_text(
            json.dumps({"targetCode": 5999, "frozenCodes": frozen}) + "\n"
        )

    def interpolation(self, controls, wait, endpoint):
        toolbar = controls.axis_y + 36
        graph = (273, toolbar + 40, 431, toolbar + 118)
        mode_label = (310, toolbar + 143, 364, toolbar + 158)
        execute(endpoint, ["set_property", "time-pos", "5.0000"])
        execute(endpoint, ["set_property", "pause", "no"])
        start = self.count()
        wait(
            lambda: self.stroke(start, lambda value: 0.35 < value < 0.38),
            "interpolated stroke before selecting Step",
        )
        before = controls.screenshot()
        controls.click(280, toolbar)
        wait(lambda: controls.changed_region(before, graph), "painted interpolation preview")
        before = controls.screenshot()
        before.save(self.output / "interpolation-default.png")
        controls.click(337, toolbar + 78)
        wait(lambda: controls.changed_region(before, graph), "regenerated interpolation preview")
        controls.screenshot().save(self.output / "interpolation-regenerated.png")

        before = controls.screenshot()
        controls.click(355, toolbar + 151)
        wait(
            lambda: controls.changed_region(before, (310, toolbar + 164, 436, toolbar + 186)),
            "painted interpolation type menu",
        )
        for _ in range(4):
            controls.press("Down")
        controls.press("Return")
        wait(
            lambda: (
                controls.screenshot().getpixel((375, toolbar + 151)) == (255, 255, 255)
                and controls.changed_region(before, mode_label)
            ),
            "painted Step mode after menu closes",
        )
        step = controls.screenshot()
        step.save(self.output / "interpolation-step.png")
        self.interpolation_label = step.crop(mode_label).tobytes()
        start = self.count()
        wait(lambda: 3000 in self.stroke_codes(start), "Step holds the first keyframe on the wire")
        controls.press("Escape")
        execute(endpoint, ["set_property", "pause", "yes"])
        wait(lambda: controls.paused(True), "paused after interpolation exercise")

    @staticmethod
    def settings_expanded(controls, header):
        # The Output Range heading only paints in the expanded body.
        colors = controls.screenshot().crop((30, header + 119, 120, header + 134)).getcolors(4096)
        return sum(count for count, color in colors if max(color) < 100) > 5

    @staticmethod
    def set_stroke_range(controls, header, initial=(20, 80)):
        # X11's 96-DPI fixture uses the 140-pixel L0 track starting at x59.
        y = header + 144
        for previous, position, cleared in zip(initial, (101, 157), (86, 167), strict=True):
            start = round(57 + previous * 1.4)
            controls.move(start, y)
            controls.pointer_button(True)
            controls.move((start + position) // 2, y)
            controls.move(position, y)
            cleared_bounds = (cleared, y - 3, cleared + 3, y + 4)
            try:
                controls.wait(
                    lambda bounds=cleared_bounds: (
                        not any(
                            color == (113, 135, 146)
                            for _, color in controls.screenshot().crop(bounds).getcolors()
                        )
                    ),
                    "painted L0 range endpoint",
                )
            finally:
                controls.pointer_button(False)

    @staticmethod
    def open_fixed_timing(controls, header):
        labels = (382, header + 78, 477, header + 98)
        before = controls.screenshot()
        controls.click(535, header + 36)
        controls.wait(lambda: controls.changed_region(before, labels), "painted Fixed update settings")

    @staticmethod
    def status(controls, y, connected):
        colors = controls.screenshot().crop((12, y - 2, 103, y + 15)).getcolors(4096)
        if connected:
            return sum(n for n, (r, g, b) in colors if g > r + 40 and g > b + 30) > 5
        return sum(n for n, (r, g, b) in colors if r > 200 and g < 100 and b < 150) > 5

    def exercise(self, controls, wait, endpoint):
        controls.window.configure(height=920)
        controls.display.sync()
        wait(lambda: controls.window.get_geometry().height == 920, "resized native serial workflow window")
        wait(
            lambda: (
                controls.window.get_geometry().height == 920
                and min(controls.screenshot().getpixel((500, 880))) > 225
            ),
            "resized native serial viewport painted",
        )
        header = controls.output_y
        add_output(controls, header, "Serial")
        wait(lambda: self.status(controls, header, False), "disconnected serial tab")
        controls.click(577, header + 36)
        wait(
            lambda: self.settings_expanded(controls, header),
            "expanded serial controls",
        )
        self.set_stroke_range(controls, header)
        controls.screenshot().save(self.output / "serial-ranges-edited.png")
        controls.click(577, header + 36)
        wait(lambda: not self.settings_expanded(controls, header), "collapsed serial settings")
        self.open_fixed_timing(controls, header)
        controls.click(471, header + 257)
        controls.replace_text("24.375", focus_point=(448, header + 257))
        controls.press("Return")
        controls.screenshot().save(self.output / "serial-timing-edited.png")
        controls.press("Escape")
        controls.click(25, header + 36)
        wait(
            lambda: self.status(controls, header, True) and self.count() > 0,
            "native serial connection and first wire frame",
        )
        with self.lock:
            assert len(self.frames[0]["data"].split()) == 6, "First output must contain every enabled axis"
            duration = re.search(r"L0\d{4}I(\d+)", self.frames[0]["data"])
            assert duration and 25 <= int(duration[1]) < 1000, (
                "The first serial frame omitted the saved stretch"
            )
        controls.screenshot().save(self.output / "serial-connected.png")
        # Continuous frames make a frozen axis and its exact final home target
        # observable; dirty-only can suppress a sub-increment final change.
        self.open_fixed_timing(controls, header)
        start = self.count()
        controls.click(444, header + 230)
        wait(lambda: self.full_frame_after(start), "continuous output enabled through the UI")
        controls.press("Escape")
        controls.click(108, controls.marker_y)
        wait(lambda: query(endpoint, "time-pos") == 5, "serial workflow chapter seek")
        controls.click(controls.play_x, controls.play_y)
        wait(
            lambda: query(endpoint, "pause") is False and controls.paused(False),
            "serial workflow playback",
        )
        start = self.count()
        wait(
            lambda: self.stroke(start, lambda value: value < 0.38),
            "low script position on the real serial wire",
        )
        self.speed_limit(controls, wait, True, "0")
        start = self.count()
        wait(lambda: self.count() >= start + 5, "settled zero speed limit")
        start = self.count()
        controls.click(64, controls.axis_y + 36)
        wait(lambda: self.motion_enabled(controls, 64, controls.axis_y + 36), "painted inversion")
        wait(lambda: self.count() >= start + 20, "continuous frozen-axis frames after inversion")
        codes = self.stroke_codes(start)
        assert len(codes) >= 20 and len(set(codes)) == 1, "Zero speed limit allowed serial motion"
        (self.output / "speed-limit-frozen.json").write_text(json.dumps({"codes": codes}) + "\n")
        self.speed_limit(controls, wait, False)
        start = self.count()
        wait(
            lambda: self.stroke(start, lambda value: value > 0.62), "inverted script on the real serial wire"
        )
        controls.click(64, controls.axis_y + 36)
        start = self.count()
        wait(lambda: self.stroke(start, lambda value: value < 0.38), "restored script direction on the wire")
        self.home_settings(controls, wait)
        paused_at = time.monotonic()
        controls.click(controls.play_x, controls.play_y)
        wait(
            lambda: query(endpoint, "pause") is True and controls.paused(True),
            "serial workflow pause",
        )
        start = self.count()
        wait(
            lambda: self.stroke(start, lambda value: value == 5000 / 9999),
            "paused auto-home target on serial wire",
        )
        (self.output / "serial-home-observation.json").write_text(
            json.dumps(
                {
                    "pauseToObservedHomeSeconds": time.monotonic() - paused_at,
                    "targetCode": 5000,
                    "configuredDelaySeconds": 0.5,
                    "configuredDurationSeconds": 0.5,
                }
            )
            + "\n"
        )
        self.stepper_gestures(controls, wait)
        self.smart_limit(controls, wait, endpoint)
        self.interpolation(controls, wait, endpoint)
        controls.click(25, header + 36)
        wait(lambda: self.status(controls, header, False), "joined serial disconnect")
        count = self.count()
        time.sleep(0.35)
        assert self.count() == count, "Serial writes continued after Disconnected"
        controls.click(25, header + 36)
        wait(
            lambda: self.status(controls, header, True) and self.count() > count,
            "serial reconnect with a fresh frame",
        )
        with self.lock:
            assert len(self.frames[count]["data"].split()) == 6, "Reconnect reused stale dirty caches"
        controls.screenshot().save(self.output / "serial-reconnected.png")
        return [("time-pos", "5.0000"), ("pause", "no"), ("pause", "yes")]

    def finish(self, wait, configuration):
        wait(lambda: self.closed_sessions >= 2, "serial EOF after disconnect and normal application close")
        assert self.error is None, self.error
        count = self.count()
        time.sleep(0.1)
        assert self.count() == count, "Serial writes continued after application shutdown"
        settings = json.loads((configuration / "rustyfunplayer/settings.json").read_text())
        assert settings["serial"]["path"] == self.path
        assert settings["serial"]["visible"] is True
        assert settings["serial"]["preserve_pins"] is True
        assert settings["serial"]["additional_elapsed_ms"] == 24.375
        assert settings["serial"]["axes"]["L0"]["minimum"] == 0.3
        assert settings["serial"]["axes"]["L0"]["maximum"] == 0.7
        motion = settings["motion"]["L0"]
        assert motion["speed_limit"] >= 0.3 and motion["speed_limit_enabled"] is False
        assert motion["home_delay"] == 0.5 and motion["home_duration"] == 0.5
        assert motion["interpolation"] == "step"
        limit = motion["smart_limit"]
        assert limit["input"] is None and limit["mode"] == "speed" and limit["target"] == 0.75
        assert len(limit["points"]) == 2 and limit["points"][0] == {"input": 25.0, "output": 100.0}
        assert 38 <= limit["points"][1]["input"] <= 42 and limit["points"][1]["output"] == 0.0
        (self.output / "serial-settings-saved.json").write_text(json.dumps(settings, indent=2) + "\n")
        self.save()

    def restart(self, factory, binary, environment, wait, processes, logs):
        """Reopen the actual app from its saved file, without reconnecting mpv."""
        log = (self.output / "app-restarted.log").open("w")
        logs.append(log)
        process = subprocess.Popen(
            [str(binary.resolve())], env=environment, stdout=log, stderr=log, start_new_session=True
        )
        processes.append(process)
        controls = factory()
        try:
            wait(controls.painted, "restarted native window")
            wait(controls.source_selected, "restored MPV source membership")
            wait(controls.locate_strips, "restarted timeline layout")
            header = controls.output_y
            wait(
                lambda: self.status(controls, header, False),
                "restored serial membership without an implicit connection",
            )
            start = self.count()
            controls.click(25, header + 36)
            wait(
                lambda: self.status(controls, header, True) and self.count() > start,
                "serial reconnect using restored path, pins and ranges",
            )
            with self.lock:
                assert re.search(r"(?:^| )L05000(?:I\d+)?(?: |\n)", self.frames[start]["data"]), (
                    "Restart did not restore the configured range around the engine default"
                )
                duration = re.search(r"L05000I(\d+)", self.frames[start]["data"])
                assert duration and 25 <= int(duration[1]) < 1000, (
                    "Serial restart lost the configured stretch"
                )
            controls.screenshot().save(self.output / "serial-restarted.png")
            controls.window.configure(height=920)
            controls.display.sync()
            wait(lambda: controls.window.get_geometry().height == 920, "resized restarted window")
            toolbar = controls.axis_y + 36
            controls.click(208, toolbar)
            wait(
                lambda: controls.screenshot().getpixel((285, toolbar + 213)) == (113, 135, 146),
                "restored smart limit curve",
            )
            assert controls.screenshot().getpixel((305, toolbar + 310)) != (117, 117, 117), (
                "Restart did not restore smart limit Speed mode"
            )
            controls.screenshot().save(self.output / "smart-limit-restored.png")
            controls.press("Escape")
            controls.click(280, toolbar)
            mode_label = (310, toolbar + 143, 364, toolbar + 158)
            wait(
                lambda: controls.screenshot().crop(mode_label).tobytes() == self.interpolation_label,
                "restored Step mode in the interpolation popup",
            )
            controls.screenshot().save(self.output / "interpolation-restored.png")
            controls.press("Escape")
            controls.click(25, toolbar)

            def has_unlock():
                image = controls.screenshot().crop((10, toolbar + 20, 172, toolbar + 170))
                return any(color == (198, 40, 40) for _, color in image.getcolors(4096) or [])

            wait(has_unlock, "restored red Unlock item on the active axis")
            controls.screenshot().save(self.output / "script-lock-restored.png")
            controls.press("Escape")
            controls.close()
            wait(lambda: process.poll() is not None, "restarted application shutdown")
            assert process.returncode == 0, "Restarted application failed to close"
            wait(lambda: self.closed_sessions >= 3, "serial EOF after the restarted application closed")
        finally:
            controls.display.close()

    def save(self):
        with self.lock:
            (self.output / "serial-wire.bin").write_bytes(self.raw)
            (self.output / "serial-wire.jsonl").write_text(
                "".join(json.dumps(frame) + "\n" for frame in self.frames)
            )

    def close(self):
        self.stop.set()
        self.thread.join(timeout=2)
        assert not self.thread.is_alive(), "Serial capture did not stop"
        self.save()
        os.close(self.master)
