#!/usr/bin/env python3
"""Release an authentic Secret Service lookup after native Handy index reuse."""
import argparse
import hashlib
import json
import os
import re
import signal
import subprocess
import tempfile
import time
from contextlib import ExitStack
from pathlib import Path

from serial_probe import add_output, output_tab_selected, select_output
from smoke_shortcut_x11 import process
from smoke_x11 import Controls, wait_for_window_manager

DBUS = "/nix/store/ylyx1gjlsbvfm1q5xh7f5x1d5bxa1gbd-dbus-1.16.2/bin"
KEYRING = "/nix/store/znbmchghkgwc3wc514kdi7kcc5w7n4h4-gnome-keyring-50.0/bin/gnome-keyring-daemon"
SECRET_TOOL = "/nix/store/8m7dc8jxfsw2b3drl98hh4nj6nda5nyl-libsecret-0.21.8.2/bin/secret-tool"
SERVICE = "io.github.yoooi0.MultiFunPlayer"
CREDENTIALS = [{
    "application": f"synthetic-app-{index}",
    "connection": f"synthetic-connection-{index}",
} for index in range(2)]


def check(command, env, **kwargs):
    return subprocess.run(command, env=env, check=True, timeout=6, text=True, capture_output=True, **kwargs)


def child_exit(child):
    if child.poll() is None:
        child.terminate()
        try:
            child.wait(timeout=5)
        except subprocess.TimeoutExpired:
            child.kill()
            child.wait(timeout=5)
    if child.stdout is not None:
        child.stdout.close()


def start_bus(stack, root):
    err = stack.enter_context((root / "bus.log").open("w"))
    bus = subprocess.Popen([f"{DBUS}/dbus-daemon", f"--config-file={DBUS}/../share/dbus-1/session.conf", "--nofork",
                            "--print-address=1", "--print-pid=1"],
                           text=True, stdout=subprocess.PIPE, stderr=err)
    stack.callback(child_exit, bus)
    address = bus.stdout.readline().strip()
    assert address.startswith("unix:") and int(bus.stdout.readline()) == bus.pid
    return address


def start_vault(stack, environment):
    unlock = check([KEYRING, "--login", "--components=secrets"], environment,
                   input="synthetic-mfp-keyring-password")
    check([KEYRING, "--start", "--components=secrets"], environment)
    result = check([
        f"{DBUS}/dbus-send", "--session", "--print-reply", "--dest=org.freedesktop.DBus",
        "/org/freedesktop/DBus", "org.freedesktop.DBus.GetConnectionUnixProcessID",
        "string:org.freedesktop.secrets",
    ], environment).stdout
    pid = int(re.search(r"uint32 (\d+)", result)[1])
    assert "gnome-keyring-daemon" in Path(f"/proc/{pid}/cmdline").read_bytes().decode()
    def stop():
        for sig in (signal.SIGCONT, signal.SIGTERM):
            try:
                os.kill(pid, sig)
            except ProcessLookupError:
                break
    stack.callback(stop)
    return pid


def attrs(profile, index):
    suffix = b"device" if index == 0 else f"device-{index}".encode()
    name = "handy:" + hashlib.sha256(os.fsencode(profile.with_name("Plugins")) + b"\0" + suffix).hexdigest()
    return ["service", SERVICE, "username", name]


def lookup(profile, index, environment):
    retrieved = subprocess.run([SECRET_TOOL, "lookup", *attrs(profile, index)], env=environment,
                               timeout=5, text=True, capture_output=True)
    assert retrieved.returncode in (0, 1) and not retrieved.stderr
    return json.loads(retrieved.stdout) if retrieved.returncode == 0 else None


def run(args):
    args.output.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="mfp-handy-stale-") as directory, ExitStack() as stack:
        root = Path(directory)
        profile = root / "config/multifunplayer/settings.json"
        profile.parent.mkdir(parents=True)
        for path in ("runtime", "data", "state", "cache"):
            (root / path).mkdir(mode=0o700)
        env = dict(
            os.environ, DBUS_SESSION_BUS_ADDRESS=start_bus(stack, args.output),
            XDG_CONFIG_HOME=str(root/"config"), XDG_RUNTIME_DIR=str(root/"runtime"),
            XDG_DATA_HOME=str(root/"data"), XDG_STATE_HOME=str(root/"state"),
            XDG_CACHE_HOME=str(root/"cache"), GNOME_KEYRING_CONTROL=str(root/"runtime/keyring"),
        )
        pid = start_vault(stack, env)
        for index, data in enumerate(CREDENTIALS):
            check([SECRET_TOOL, "store", "--label=MFP synthetic", *attrs(profile, index)],
                  env, input=json.dumps(data))
            assert lookup(profile, index, env) == data
        monitored = args.output / "lookup-methods.log"
        stack.enter_context(process([
            f"{DBUS}/dbus-monitor", "--session", "type='method_call',interface='org.freedesktop.Secret.Service'",
            "type='method_call',interface='org.freedesktop.Secret.Item'",
        ], env, monitored))
        stack.enter_context(process(["openbox", "--sm-disable"], env, args.output / "openbox.log"))
        wait_for_window_manager(args.timeout)
        primary = {"visible": True, "expanded": True, "axis": "L0", "mode": "hdsp", "saved_key": True}
        other = {**primary, "range": {"minimum": 0.25, "maximum": 0.75}}
        profile.write_text(json.dumps({
            "source_visible": False, "mpv_auto_start": False,
            "selected_output": "handy", "selected_output_index": 0,
            "handy": primary, "handy_instances": {"1": other},
        }))
        os.kill(pid, signal.SIGSTOP)
        stack.callback(os.kill, pid, signal.SIGCONT)
        with process([args.binary], env, args.output / "app.log") as app:
            ui = Controls(set(), args.timeout)
            try:
                ui.wait(ui.painted, "native dashboard paints")
                ui.wait(ui.locate_strips, "native output row visible")
                header = ui.output_y

                def ready():
                    colors = ui.screenshot().crop((21, header + 30, 37, header + 43)).getcolors()
                    return sum(count for count, color in colors if max(color) < 90) >= 8

                def password_fields():
                    return ui.screenshot().crop((31, header + 90, 479, header + 113))

                ui.wait(lambda: "member=OpenSession" in monitored.read_text(),
                        "authentic Handy vault restore entered OpenSession")
                assert not ready(), "blocked credential should leave Connect disabled"
                ui.screenshot().save(args.output / "blocked-initial.png")
                ui.click(101, header - 9)
                ui.wait(lambda: output_tab_selected(ui, header, 0) and not output_tab_selected(ui, header, 1),
                        "only the surviving sibling tab exists")
                add_output(ui, header, "The Handy", keyboard=True)
                ui.wait(lambda: output_tab_selected(ui, header, 1),
                        "new primary entity consumes the old index")
                ui.move(490, header + 50)
                before = password_fields().tobytes()
                ui.screenshot().save(args.output / "reused-before-resume.png")
                os.kill(pid, signal.SIGCONT)
                ui.wait(
                    lambda: monitored.read_text().count("member=GetSecret") >= 2 and
                    all(attrs(profile, i)[-1] in monitored.read_text() for i in range(2)),
                    "both original accounts read after the removed index was reused",
                )
                assert password_fields().tobytes() == before
                ui.screenshot().save(args.output / "reused-after-resume.png")
                select_output(ui, header, 0)
                ui.wait(ready, "untouched surviving sibling becomes Connect-ready")
                ui.screenshot().save(args.output / "sibling-restored.png")
                select_output(ui, header, 1)
                time.sleep(0.15)
                ui.move(490, header + 50)
                assert not ready() and password_fields().tobytes() == before, "stale secret populated fresh entity"
                ui.close()
                ui.wait(lambda: app.poll() is not None, "normal shutdown saves accepted updates")
                assert app.returncode == 0
                assert lookup(profile, 0, env) is None
                assert lookup(profile, 1, env) == CREDENTIALS[1]
                text = profile.read_text()
                saved = json.loads(text)
                assert saved["output_order"] == [{"kind": "handy", "index": 1}, {"kind":"handy","index":0}]
                assert saved["selected_output_index"] == 0 and saved["handy"]["axis"] is None
                assert not saved["handy"]["saved_key"] and saved["handy_instances"]["1"]["saved_key"]
                assert all(value not in text for data in CREDENTIALS for value in data.values())
                (args.output / "saved-profile.json").write_text(text)
            finally:
                os.kill(pid, signal.SIGCONT)
                if not ui.closed:
                    ui.screenshot().save(args.output / "last.png")
                ui.display.close()
    print("PASS real pending key lookups finish after index reuse; stale key discarded, sibling retained")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--binary", required=True)
    parser.add_argument("--timeout", type=int, default=12)
    run(parser.parse_args())
