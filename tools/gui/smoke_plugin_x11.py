#!/usr/bin/env python3
"""Drive the desktop plugin manager through real X11 input and a native helper."""

import argparse
import json
import os
import subprocess
import tempfile
from pathlib import Path

from smoke_x11 import Controls

SOURCE = """\
#:plugin
public class Lifecycle : PluginBase
{
    private static readonly Logger Log = LogManager.GetCurrentClassLogger();
    [JsonProperty] public int Value { get; set; }
    protected override void OnLaunch() => Log.Info("desktop fixture start {0}", Value);
    protected override void OnClose() => Value += 1;
}
"""
HEADER = (113, 135, 146)
RUNNING = (0, 140, 26)
FAULTED = (196, 25, 35)


def pixels(image, color, bounds):
    area = image.crop(bounds)
    return next(
        (
            (index % area.width + bounds[0], index // area.width + bounds[1])
            for index, pixel in enumerate(area.get_flattened_data())
            if pixel == color
        ),
        None,
    )


def exercise(binary, output, timeout):
    with tempfile.TemporaryDirectory(prefix="rfp-desktop-plugins-") as directory:
        temporary = Path(directory)
        configuration = temporary / "config"
        plugins = configuration / "rustyfunplayer" / "Plugins"
        nested = plugins / "Nested"
        nested.mkdir(parents=True)
        lifecycle = plugins / "Lifecycle.cs"
        recovering = nested / "Recovery.cs"
        lifecycle.write_text(SOURCE, encoding="utf-8")
        recovering.write_text("#:plugin\npublic class Lifecycle : PluginBase { broken }", encoding="utf-8")
        config = lifecycle.with_suffix(".config.json")
        config.write_text('{"Value":12}', encoding="utf-8")
        runtime = temporary / "runtime"
        runtime.mkdir(mode=0o700)
        alias = temporary / "config-alias"
        alias.symlink_to(configuration, target_is_directory=True)
        environment = dict(os.environ, XDG_CONFIG_HOME=str(alias), XDG_RUNTIME_DIR=str(runtime))

        def saved(path):
            return json.loads(path.read_text(encoding="utf-8"))["Value"] if path.exists() else None

        log_path = output / "app.log"
        with (
            (output / "openbox.log").open("w") as wm_log,
            log_path.open("w") as app_log,
            subprocess.Popen(["openbox", "--sm-disable"], stdout=wm_log, stderr=wm_log) as wm,
        ):
            try:
                app = subprocess.Popen([str(binary)], stdout=app_log, stderr=app_log, env=environment)
                try:
                    controls = Controls(set(), timeout)
                    wait_for = controls.wait
                    wait_for(controls.painted, "initial paint")
                    controls.screenshot().save(output / "plugin-toolbar.png")
                    controls.open_plugins()
                    wait_for(
                        lambda: pixels(controls.screenshot(), HEADER, (90, 50, 510, 430)), "Plugins header"
                    )
                    _, green_y = wait_for(
                        lambda: pixels(controls.screenshot(), RUNNING, (95, 100, 155, 400)), "running plugin"
                    )
                    _, red_y = wait_for(
                        lambda: pixels(controls.screenshot(), FAULTED, (95, 100, 155, 400)), "faulted plugin"
                    )
                    controls.screenshot().save(output / "plugin-status.png")

                    controls.click(482, green_y + 5)
                    wait_for(lambda: saved(config) == 13, "settings saved on recompile")
                    wait_for(
                        lambda: "desktop fixture start 13" in log_path.read_text(), "recompiled plugin starts"
                    )
                    edit = recovering.with_suffix(".new")
                    edit.write_text(SOURCE, encoding="utf-8")
                    edit.replace(recovering)
                    wait_for(
                        lambda: "desktop fixture start 0" in log_path.read_text(),
                        "atomic save recovers plugin",
                    )
                    wait_for(
                        lambda: pixels(controls.screenshot(), RUNNING, (95, red_y - 5, 155, red_y + 18)),
                        "recovered row rendered",
                    )
                    controls.screenshot().save(output / "plugin-recovered.png")

                    transient = plugins / "Transient.CS"
                    transient_source = SOURCE.replace("desktop fixture", "transient fixture").replace(
                        "OnClose() => Value += 1;",
                        'OnClose() { Log.Info("transient fixture closing"); Thread.Sleep(800); Value += 1; }',
                    )
                    transient.write_text(transient_source, encoding="utf-8")
                    wait_for(lambda: "transient fixture start 0" in log_path.read_text(), "new plugin starts")
                    transient_config = transient.with_suffix(".config.json")
                    transient.unlink()
                    wait_for(
                        lambda: "transient fixture closing" in log_path.read_text(), "removed plugin closes"
                    )
                    transient.write_text(transient_source, encoding="utf-8")
                    assert saved(transient_config) is None, (
                        "source restored after previous shutdown completed"
                    )
                    wait_for(lambda: saved(transient_config) == 1, "deleted plugin closes and saves")
                    wait_for(
                        lambda: "transient fixture start 1" in log_path.read_text(), "restored plugin starts"
                    )

                    controls.press("Escape")
                    wait_for(
                        lambda: not pixels(controls.screenshot(), HEADER, (90, 50, 510, 430)),
                        "dialog dismissed",
                    )
                    controls.close()
                    assert app.wait(timeout=12) == 0
                    assert saved(config) == 14
                    assert saved(recovering.with_suffix(".config.json")) == 1
                    assert saved(transient_config) == 2
                finally:
                    if app.poll() is None:
                        app.kill()
                    app.wait(timeout=10)
            finally:
                if wm.poll() is None:
                    wm.terminate()
                wm.wait(timeout=10)
    print("Desktop plugin startup, manual recompile, automatic add/change/remove and shutdown settings pass")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--timeout", type=float, default=30)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    exercise(args.binary.resolve(), args.output, args.timeout)


if __name__ == "__main__":
    main()
