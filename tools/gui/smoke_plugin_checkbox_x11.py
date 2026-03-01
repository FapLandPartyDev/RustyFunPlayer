#!/usr/bin/env python3
"""Exercise a managed two-way CheckBox binding in the native plugin view."""

import argparse
import json
import os
import tempfile
from contextlib import ExitStack
from pathlib import Path

from smoke_shortcut_x11 import process
from smoke_x11 import Controls, wait_for_window_manager

SOURCE = """#:plugin
#:name Binding probe

public class CheckBoxProbe : PluginBase
{
    private bool apply;
    private bool? optional;
    private static readonly Logger Log = LogManager.GetCurrentClassLogger();

    public bool Apply
    {
        get => apply;
        set
        {
            if (SetAndNotify(ref apply, value))
                Log.Info($"fixture:apply={value}");
        }
    }

    public bool? Optional
    {
        get => optional;
        set
        {
            if (SetAndNotify(ref optional, value))
                Log.Info($"fixture:optional={value?.ToString() ?? "null"}");
        }
    }

    public void Clear() => Apply = false;
}
"""

MARKUP = """<plugin:PluginViewBase xmlns:plugin="clr-namespace:MultiFunPlayer.Plugin"
    xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation"
    xmlns:s="https://github.com/canton7/Stylet">
    <plugin:PluginViewBase.ToolBarContent>
        <Button Click="{s:Action Clear}"><PackIcon Kind="Stop" Width="19" Height="19" /></Button>
    </plugin:PluginViewBase.ToolBarContent>
    <StackPanel>
        <CheckBox Content="Apply motion" IsChecked="{Binding Apply, Mode=TwoWay}" />
        <TextBlock Text="{Binding Apply}" />
        <CheckBox Content="Optional" IsChecked="{Binding Mode = TwoWay, Path = Optional}" />
        <CheckBox Content="Additional state" IsThreeState="True" IsChecked="{Binding Optional}" />
    </StackPanel>
</plugin:PluginViewBase>
"""


def exercise(args):
    with tempfile.TemporaryDirectory(prefix="rfp-plugin-checkbox-") as tmp, ExitStack() as stack:
        root = Path(tmp)
        configuration = root / "config"
        plugin_directory = configuration / "rustyfunplayer/Plugins"
        plugin_directory.mkdir(parents=True)
        (plugin_directory / "CheckBoxProbe.cs").write_text(SOURCE)
        (plugin_directory / "CheckBoxProbe.xaml").write_text(MARKUP)
        profile = plugin_directory.parent / "settings.json"
        profile.write_text(json.dumps({"allow_window_resize": True}))
        runtime = root / "runtime"
        runtime.mkdir(mode=0o700)
        env = dict(
            os.environ,
            XDG_CONFIG_HOME=str(configuration),
            XDG_RUNTIME_DIR=str(runtime),
            XDG_STATE_HOME=str(root / "state"),
        )
        stack.enter_context(process(["openbox", "--sm-disable"], env, args.output / "openbox.log"))
        wait_for_window_manager(args.timeout)
        log = args.output / "app.log"
        app = stack.enter_context(process([str(args.binary)], env, log))
        ui = Controls(set(), args.timeout)
        stack.callback(ui.display.close)

        def reports(value, count):
            return log.read_text().count(f"fixture:apply={value}") == count

        try:
            ui.wait(ui.painted, "painted desktop")
            ui.window.configure(height=740)
            ui.display.sync()
            ui.wait(lambda: ui.window.get_geometry().height == 740, "native plugin viewport")
            ui.wait(
                lambda: any(
                    max(color) < 120 for _, color in ui.screenshot().crop((25, 47, 91, 61)).getcolors()
                ),
                "discovered plugin view tab",
            )
            collapsed = ui.screenshot()
            ui.click(571, 100)
            ui.wait(lambda: ui.changed_region(collapsed, (22, 128, 170, 153)), "plugin checkbox painted")
            paint = (34, 138, 41, 148)

            def filled():
                return (
                    sum(
                        count
                        for count, color in ui.screenshot().crop(paint).getcolors()
                        if color == (96, 125, 139)
                    )
                    >= 16
                )

            ui.wait(lambda: not filled(), "initial unchecked state")
            initial = ui.screenshot()
            initial.save(args.output / "unchecked.png")
            optional_mark = (31, 171, 45, 185)
            ui.click(38, 141)
            ui.wait(lambda: reports("True", 1), "mouse activation reaches managed setter")
            ui.wait(filled, "checked state drawn")
            ui.screenshot().save(args.output / "checked.png")
            ui.move(221, 185)
            with_focus = ui.screenshot()
            focus_point = (150, 139)
            if with_focus.getpixel(focus_point) == collapsed.getpixel((150, 48)):
                for _ in range(20):
                    ui.press("Tab")
                    if ui.screenshot().getpixel(focus_point) != with_focus.getpixel(focus_point):
                        break
            ui.press("space")
            ui.wait(lambda: reports("False", 1), "keyboard activation reaches managed setter")
            ui.wait(lambda: not filled(), "unchecked state drawn")
            ui.click(38, 141)
            ui.wait(lambda: reports("True", 2), "checkbox remains writable")
            ui.click(24, 100)
            ui.wait(lambda: reports("False", 2), "toolbar C# action changed the bound property")
            ui.wait(lambda: not filled(), "C# change repaints the checkbox")
            ui.screenshot().save(args.output / "cleared-by-managed-action.png")
            ui.click(38, 178)
            ui.wait(lambda: "fixture:optional=False" in log.read_text(), "null transitions to false")
            ui.click(38, 178)
            ui.wait(lambda: "fixture:optional=True" in log.read_text(), "false transitions to true")
            ui.click(38, 193)
            ui.wait(lambda: "fixture:optional=null" in log.read_text(), "three-state control sets null")
            ui.wait(
                lambda: (
                    ui.screenshot().crop(optional_mark).tobytes() == initial.crop(optional_mark).tobytes()
                ),
                "the other control repaints the shared mixed mark",
            )
            ui.screenshot().save(args.output / "indeterminate.png")
            ui.click(38, 193)
            ui.wait(lambda: log.read_text().count("fixture:optional=False") == 2, "null returns to false")
            ui.click(38, 193)
            ui.wait(lambda: log.read_text().count("fixture:optional=True") == 2, "false returns to true")
            ui.click(38, 178)
            ui.wait(
                lambda: log.read_text().count("fixture:optional=False") == 3,
                "two-state control on the same property still skips null",
            )
            ui.close()
            ui.wait(lambda: app.poll() is not None, "normal native close")
            assert app.returncode == 0
        finally:
            if not ui.closed:
                ui.screenshot().save(args.output / "last.png")
    print("PASS native two-way companion checkbox uses mouse, keyboard and managed notifications")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=lambda path: Path(path).resolve(), required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=45)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    exercise(args)
