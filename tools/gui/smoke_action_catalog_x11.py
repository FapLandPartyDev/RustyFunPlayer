#!/usr/bin/env python3
"""Verify live action availability and dispatch while a real plugin changes its catalog."""

import argparse
import json
import os
import tempfile
from contextlib import ExitStack
from pathlib import Path

from serial_probe import SerialProbe
from smoke_shortcut_x11 import HEADER, SettingsControls, action_divider, process
from smoke_x11 import Controls, wait_for_window_manager

SOURCE = """#:plugin
using System.IO;

public class LiveCatalog : PluginBase
{
    protected override void OnLaunch()
    {
        StartTask(async token =>
        {
            bool registered = false;
            while (true)
            {
                bool desired = File.Exists(GATE);
                if (registered != desired)
                {
                    if (desired)
                        RegisterAction("LiveCatalog::Late", () =>
                            LogManager.GetCurrentClassLogger().Info("fixture:invoked"));
                    else
                        UnregisterAction("LiveCatalog::Late");
                    registered = desired;
                    LogManager.GetCurrentClassLogger().Info(registered ? "fixture:added" : "fixture:removed");
                }
                await Task.Delay(40, token);
            }
        });
        LogManager.GetCurrentClassLogger().Info("fixture:ready");
    }
}
"""


def missing_action(picture, assigned_y):
    # Restrict the search to the assigned row so the filter underline cannot match.
    return any(
        len(picture.crop((190, y, 470, y + 1)).getcolors(2) or ()) == 1
        and max(picture.getpixel((300, y))) < 175
        for y in range(assigned_y - 9, assigned_y + 10)
    )


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-action-catalog-") as temporary, ExitStack() as stack:
        root = Path(temporary)
        config = root / "configuration"
        serial = SerialProbe(config, args.output)
        stack.callback(serial.close)
        settings_path = config / "rustyfunplayer/settings.json"
        profile = settings_path.with_name("Plugins")
        profile.mkdir()
        gate = root / "register-late-action"
        (profile / "LiveCatalog.cs").write_text(SOURCE.replace("GATE", json.dumps(str(gate))))
        data = json.loads(settings_path.read_text())
        data.update(source_visible=False, selected_output="serial")
        data["serial"].update(visible=True, dirty_only=False)
        data["shortcuts"] = {
            "buttons": [
                {
                    "button": "LATE",
                    "name": None,
                    "handle_repeating": False,
                    "actions": [{"name": "LiveCatalog::Late", "value": None, "enabled": True}],
                }
            ]
        }
        settings_path.write_text(json.dumps(data))
        environment = dict(os.environ, XDG_CONFIG_HOME=str(config))
        stack.enter_context(process(["openbox", "--sm-disable"], environment, args.output / "openbox.log"))
        wait_for_window_manager(args.timeout)
        application_log = args.output / "app.log"
        with process([str(args.binary)], environment, application_log) as app:
            ui = Controls(set(), args.timeout)
            try:
                ui.wait(ui.painted, "desktop paints")
                ui.wait(ui.locate_strips, "Serial appears")
                ui.wait(lambda: "fixture:ready" in application_log.read_text(), "fixture ready")
                header = ui.output_y
                ui.wait(lambda: SerialProbe.status(ui, header, False), "Serial disconnected")
                ui.click(25, header + 36)
                ui.wait(lambda: SerialProbe.status(ui, header, True), "Serial connected")
                ui.open_settings()
                panel = SettingsControls(set(), args.timeout)
                try:
                    panel.wait(lambda: panel.screenshot().getpixel((200, 16)) == HEADER, "Settings paints")
                    panel.select_shortcut_tab()
                    panel.click(140, 203)
                    panel.click(66, 458)
                    assigned_y = action_divider(panel) - 43
                    panel.wait(
                        lambda: missing_action(panel.screenshot(), assigned_y),
                        "missing bound action is struck out",
                    )
                    panel.screenshot().save(args.output / "before-add.png")
                    gate.touch()
                    panel.wait(
                        lambda: (
                            "fixture:added" in application_log.read_text()
                            and not missing_action(panel.screenshot(), assigned_y)
                        ),
                        "existing row became available while open",
                    )
                    panel.screenshot().save(args.output / "after-add.png")
                    gate.unlink()
                    panel.wait(
                        lambda: (
                            "fixture:removed" in application_log.read_text()
                            and missing_action(panel.screenshot(), assigned_y)
                        ),
                        "removed action became unavailable while open",
                    )
                    panel.screenshot().save(args.output / "after-remove.png")
                    gate.touch()
                    panel.wait(
                        lambda: (
                            application_log.read_text().count("fixture:added") == 2
                            and not missing_action(panel.screenshot(), assigned_y)
                        ),
                        "existing row revalidated again",
                    )
                    panel.dismiss()
                    panel.wait(lambda: panel.find_window() is None, "Settings closed")
                finally:
                    if panel.find_window() is not None:
                        panel.screenshot().save(args.output / "last-settings.png")
                    panel.display.close()

                os.write(serial.master, b"#LATE:1\n#LATE:0\n")
                ui.wait(
                    lambda: application_log.read_text().count("fixture:invoked") == 1,
                    "late action invoked through actual Serial",
                )
                ui.close()
                ui.wait(lambda: app.poll() is not None, "normal application exit")
                assert app.returncode == 0
            finally:
                if not ui.closed:
                    ui.screenshot().save(args.output / "last-main.png")
                ui.display.close()
        saved = json.loads(settings_path.read_text())["shortcuts"]["buttons"]
        assert saved[0]["actions"] == data["shortcuts"]["buttons"][0]["actions"]
        print("PASS native GPUI action catalog revalidation, live add/remove and exact Serial invocation")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=90)
    options = parser.parse_args()
    options.output.mkdir(parents=True, exist_ok=True)
    exercise(options)
