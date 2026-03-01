#!/usr/bin/env python3
"""Serial polkit access against a real USB CDC-ACM port backed by an SR6 emulator.

dummy_hcd + g_serial create /dev/ttyACM* (root:dialout, sysfs hardware link)
whose gadget side /dev/ttyGS0 a root socat bridges to rfp-sr6-emu over TCP.
Each phase starts a fresh app, so its declined set starts empty:
  A  as `nobody`, which has no polkit agent at all: "no polkit
     authentication agent", and a manual Connect asks again.
  B  a process agent answers a wrong password: "was not granted", no ACL.
     Auto-connect does not ask again; a manual Connect does.
  C  a process agent answers the right password: ACL u:<uid>:rw, connects, D1.
  D  the ACL stays, so a fresh app auto-connects without asking.
  E  replugging recreates the node without the ACL.
A process agent takes precedence over the desktop session's agent, and
nothing asks without one, so no dialog reaches the desktop. Phase C runs the
app with a SHELL missing from /etc/shells, which pkexec would refuse.

It needs sudo for the kernel modules and socat, so it reads the user's
password from PASSWORD_FILE, and it must run outside any no-new-privileges
sandbox, for example through `systemd-run --user --pipe --wait`, on an X
display such as Xvfb. Build target/release first.

    python3 tools/gui/serial_polkit_access.py PASSWORD_FILE OUT

Phase A needs a machine without a desktop polkit agent and runs only with
RFP_POLKIT_NO_AGENT=1. Internally it reruns this script as `nobody`.
"""

import base64
import json
import os
import pty
import re
import select
import shutil
import subprocess
import sys
import tempfile
import threading
import time
from contextlib import ExitStack
from pathlib import Path

TOOLS = Path(os.environ.get("RFP_GUI_TOOLS", Path(__file__).resolve().parent))
sys.path.insert(0, str(TOOLS))
from smoke_mcp import Client  # noqa: E402
from smoke_mcp import process as bridge_process  # noqa: E402
from smoke_shortcut_x11 import process  # noqa: E402
from smoke_tcode_v04_x11 import Emulator, wait_for  # noqa: E402

REPO = Path(__file__).resolve().parents[2]
PKTTYAGENT = shutil.which("pkttyagent") or "/run/current-system/sw/bin/pkttyagent"
# An agent answer that dismisses the prompt: the agent goes away, so polkit
# cancels the session, as a dialog's Cancel button does.
DISMISS = object()


def log(*parts):
    print(*parts, flush=True)


class Agent:
    """pkttyagent on its own pty, registered for one process."""

    def __init__(self, pid, answer, path):
        self.path = path
        self.answers = 0
        self.answer = answer
        read, write = os.pipe()
        os.set_inheritable(write, True)
        self.pid, self.fd = pty.fork()
        if self.pid == 0:
            os.execv(PKTTYAGENT, [PKTTYAGENT, "--process", str(pid), "--notify-fd", str(write)])
        os.close(write)
        # The agent closes the notify fd once it is registered.
        ready, _, _ = select.select([read], [], [], 10)
        assert ready, "pkttyagent did not register"
        os.read(read, 1)
        os.close(read)
        threading.Thread(target=self.pump, daemon=True).start()

    def pump(self):
        buffer = b""
        with open(self.path, "ab") as transcript:
            while True:
                try:
                    data = os.read(self.fd, 4096)
                except OSError:
                    return
                if not data:
                    return
                transcript.write(data)
                transcript.flush()
                buffer += data
                if b"assword:" in buffer:
                    buffer = b""
                    self.answers += 1
                    if self.answer is DISMISS:
                        os.kill(self.pid, 9)
                        return
                    os.write(self.fd, (self.answer + "\n").encode())

    def alive(self):
        return os.waitpid(self.pid, os.WNOHANG) == (0, 0)

    def stop(self):
        try:
            os.kill(self.pid, 15)
            os.waitpid(self.pid, 0)
        except OSError:
            pass


def error_message(client, window, needle):
    """The error text, opened from the snackbar into its details dialog."""
    details = client.node(window, "Error details")
    if details is not None:
        value = details["aria"].get("value", "")
        client.input(window, {"type": "key", "key": "escape"})
        return value
    show = client.node(window, "Show error details")
    if show is not None:
        client.input(window, {"type": "accessible", "node_id": show["accesskit_id"], "action": "Click"})
    return None


def connected(client, window):
    switch = client.node(window, "Connect Serial")
    return switch is not None and str(switch["aria"].get("toggled")).lower() == "true"


class App:
    def __init__(
        self, stack, out, binary, name, device, auto_connect, agent_answer=None, root=None, shell=None
    ):
        directory = Path(tempfile.mkdtemp(prefix=f"rfp-polkit-{name}-", dir=root))
        profile = directory / "config/rustyfunplayer"
        profile.mkdir(parents=True)
        (profile / "settings.json").write_text(
            json.dumps(
                {
                    "interface": {"style": "modern"},
                    "window_height": 1000.0,
                    "output_expanded": True,
                    "selected_output": "serial",
                    "serial": {
                        "visible": True,
                        "auto_connect": auto_connect,
                        "path": device,
                        "preserve_pins": True,
                        "update_mode": "polled",
                        "cubic_moves": True,
                    },
                }
            )
        )
        runtime = directory / "runtime"
        runtime.mkdir(mode=0o700)
        environment = dict(
            os.environ,
            HOME=str(directory),
            XDG_CONFIG_HOME=str(directory / "config"),
            XDG_RUNTIME_DIR=str(runtime),
            XDG_STATE_HOME=str(directory / "state"),
            XDG_DATA_HOME=str(directory / "data"),
        )
        environment.pop("WAYLAND_DISPLAY", None)
        if shell is not None:
            environment["SHELL"] = shell
        self.out, self.name = out, name
        # Held stopped until its agent is registered, so even the first
        # automatic connect finds the agent. exec keeps the pid.
        self.app = stack.enter_context(
            process(
                ["sh", "-c", 'kill -STOP $$; exec "$0"', str(binary)], environment, out / f"{name}-app.log"
            )
        )
        wait_for(lambda: Path(f"/proc/{self.app.pid}/stat").read_text().split()[2] == "T", "app held", 10)
        self.agent = None
        if agent_answer is not None:
            self.agent = Agent(self.app.pid, agent_answer, out / f"{name}-agent.log")
            stack.callback(self.agent.stop)
        os.kill(self.app.pid, 18)
        wait_for(lambda: list(runtime.glob("rustyfunplayer/*.sock")), f"{name} MCP socket", 40)
        bridge = stack.enter_context(bridge_process(binary, environment, out / f"{name}-bridge.log", "--mcp"))
        self.client = Client(bridge)
        self.client.initialize()
        self.window = wait_for(
            lambda: next(iter(self.client.value("ui_list_windows")["windows"]), {}).get("window_id"),
            "window",
            40,
        )
        self.client.action(self.window, "Outputs")

    def error(self, needle, timeout):
        try:
            return wait_for(
                lambda: error_message(self.client, self.window, needle), f"{self.name} error", timeout
            )
        finally:
            self.snapshot("error")

    def snapshot(self, label):
        info, image = self.client.tool("ui_inspect", window_id=self.window, screenshot=True)
        (self.out / f"{self.name}-{label}.png").write_bytes(base64.b64decode(image["data"]))

    def connect(self, agent=True):
        # Without a live process agent, polkit would ask the desktop session.
        assert not agent or (self.agent is not None and self.agent.alive()), f"{self.name} has no live agent"
        self.client.action(self.window, "Connect Serial")

    def close(self):
        self.client.tool("ui_window", window_id=self.window, operation={"type": "close"})
        wait_for(lambda: self.app.poll() is not None, "app closed", 30)


def nobody_phase(out, device, binary):
    """Phase A, run as `nobody`, which has no authentication agent."""
    result = {"user": subprocess.run(["id"], capture_output=True, text=True).stdout.strip()}
    with ExitStack() as stack:
        app = App(stack, out, binary, "A", device, True, root=out)
        # Automatic connects keep errors before the port opens to themselves.
        time.sleep(8.0)
        app.snapshot("after-auto")
        result["auto_error"] = error_message(app.client, app.window, "")
        app.connect(agent=False)
        result["manual"] = app.error("", 30)
        app.close()
    (out / "A.json").write_text(json.dumps(result, indent=2))


def main():
    password = Path(sys.argv[1]).read_text().rstrip("\n")
    out = Path(sys.argv[2]).resolve()
    out.mkdir(parents=True, exist_ok=True)
    binary = REPO / "target/release/rustyfunplayer"
    results = {}

    def sudo(*command, check=True):
        return subprocess.run(
            ["sudo", "-S", "-p", "", *command],
            input=password + "\n",
            text=True,
            capture_output=True,
            check=check,
        )

    def acm_devices():
        return {
            entry.name: os.path.realpath(entry / "device") for entry in Path("/sys/class/tty").glob("ttyACM*")
        }

    def gadget_acm():
        return next((f"/dev/{name}" for name, link in acm_devices().items() if "dummy_hcd" in link), None)

    def acl(device):
        return subprocess.run(["getfacl", "-p", device], capture_output=True, text=True).stdout

    def settled(device):
        # udev applies the dialout group shortly after the node appears.
        group = subprocess.run(["stat", "-c", "%G", device], capture_output=True, text=True).stdout
        return group.strip() == "dialout"

    user = os.environ["USER"]
    loaded = []
    socat_pid = out / "socat.pid"
    nobody_root = Path("/tmp/rfp-polkit-nobody")
    with ExitStack() as cleanup:

        def teardown():
            if socat_pid.exists():
                sudo("kill", socat_pid.read_text().strip(), check=False)
            for module in reversed(loaded):
                sudo("modprobe", "-r", module, check=False)
            sudo("rm", "-rf", str(nobody_root), check=False)

        cleanup.callback(teardown)
        for module in ("dummy_hcd", "g_serial"):
            assert not Path(f"/sys/module/{module}").exists(), f"{module} already loaded"
            sudo("modprobe", module)
            loaded.append(module)
        device = wait_for(lambda: Path("/dev/ttyGS0").exists() and gadget_acm(), "USB ACM device", 15)
        wait_for(lambda: Path(device).exists() and settled(device), "device node with udev rules", 15)
        stat = subprocess.run(
            ["stat", "-c", "%U:%G %a", device], capture_output=True, text=True
        ).stdout.strip()
        sysfs = os.path.realpath(f"/sys/class/tty/{Path(device).name}/device")
        results["device"] = {"path": device, "owner_mode": stat, "sysfs": sysfs}
        log("device", results["device"])
        assert not os.access(device, os.R_OK | os.W_OK), "user can already open the device"

        emulator = Emulator(cleanup, REPO / "target/release/rfp-sr6-emu", out, "sr6", "tcp", "127.0.0.1:0")
        address = emulator.endpoint("tcp")
        socat_log = cleanup.enter_context((out / "socat.log").open("w"))
        bridge = subprocess.Popen(
            [
                "sudo",
                "-S",
                "-p",
                "",
                "sh",
                "-c",
                f'echo $$ > "{socat_pid}"; exec socat -d /dev/ttyGS0,raw,echo=0 TCP:{address}',
            ],
            stdin=subprocess.PIPE,
            stdout=socat_log,
            stderr=subprocess.STDOUT,
            text=True,
        )
        bridge.stdin.write(password + "\n")
        bridge.stdin.close()
        wait_for(lambda: socat_pid.exists(), "socat started", 10)
        time.sleep(0.5)

        # polkit hands a request without a process agent to the desktop session's
        # agent, even for `nobody`, so this needs a machine without a desktop agent.
        if os.environ.get("RFP_POLKIT_NO_AGENT"):
            # A: `nobody` has no agent, neither for its process nor a session.
            if nobody_root.exists():
                sudo("rm", "-rf", str(nobody_root))
            nobody_root.mkdir()
            shutil.copytree(TOOLS, nobody_root / "gui", ignore=shutil.ignore_patterns("__pycache__"))
            shutil.copy2(binary, nobody_root / "rustyfunplayer")
            shutil.copy2(__file__, nobody_root / "polkit_serial.py")
            out_a = nobody_root / "out"
            out_a.mkdir()
            for path in [nobody_root, *nobody_root.rglob("*")]:
                path.chmod(0o777 if path.is_dir() else path.stat().st_mode | 0o644)
            env = {
                "PATH": os.environ["PATH"],
                "LD_LIBRARY_PATH": os.environ.get("LD_LIBRARY_PATH", ""),
                "DISPLAY": os.environ["DISPLAY"],
                "GPUI_X11_SCALE_FACTOR": "1",
                # sudo sets nobody's nologin, which pkexec refuses as not in /etc/shells.
                "SHELL": "/run/current-system/sw/bin/sh",
                "RFP_GUI_TOOLS": str(nobody_root / "gui"),
            }
            run = sudo(
                "-u",
                "nobody",
                "env",
                *[f"{key}={value}" for key, value in env.items()],
                "python3",
                str(nobody_root / "polkit_serial.py"),
                "-",
                str(out_a),
                "nobody-phase",
                device,
                str(nobody_root / "rustyfunplayer"),
                check=False,
            )
            (out / "A.log").write_text(run.stdout + run.stderr)
            for item in out_a.iterdir():
                if item.is_file():
                    shutil.copy2(item, out / item.name)
            assert run.returncode == 0, run.stderr[-3000:]
            results["A"] = json.loads((out / "A.json").read_text())
            log("A", results["A"])
            assert results["A"]["auto_error"] is None
            assert "no polkit authentication agent" in results["A"]["manual"], results["A"]
            assert emulator.lines() == []

        # B: wrong password; auto-connect asks once, a manual Connect again.
        with ExitStack() as stack:
            app = App(stack, out, binary, "B", device, True, agent_answer="definitely-wrong-password")
            assert app.agent.alive()
            wait_for(lambda: app.agent.answers >= 1, "automatic connect asks", 30)
            time.sleep(1.0)
            asked = app.agent.answers
            time.sleep(6.0)
            after_wait = app.agent.answers
            app.connect()
            second = app.error("was not granted", 60)
            results["B"] = {
                "auto_error": error_message(app.client, app.window, ""),
                "answers_after_auto": asked,
                "answers_after_6s": after_wait,
                "manual": second,
                "answers_after_manual": app.agent.answers,
                "acl": acl(device),
            }
            log("B", results["B"])
            assert asked >= 1 and after_wait == asked and app.agent.answers > asked
            assert "was not granted" in second, second
            assert f"user:{user}:" not in results["B"]["acl"]
            assert emulator.lines() == []
            app.close()

        # B2: dismissing the prompt.
        with ExitStack() as stack:
            app = App(stack, out, binary, "B2", device, False, agent_answer=DISMISS)
            app.connect()
            message = app.error("was not granted", 60)
            results["B2"] = {"message": message, "prompts": app.agent.answers, "acl": acl(device)}
            log("B2", results["B2"])
            # pkttyagent cannot send polkit's Cancelled reply, so this is a failed
            # authentication (pkexec 127) rather than a dismissal (126). Both
            # are refusals.
            assert app.agent.answers == 1 and "was not granted" in message, results["B2"]
            assert f"user:{user}:" not in results["B2"]["acl"]
            app.close()

        # C: right password.
        with ExitStack() as stack:
            app = App(
                stack,
                out,
                binary,
                "C",
                device,
                False,
                agent_answer=password,
                shell="/nix/store/unlisted/bin/sh",
            )
            app.connect()
            wait_for(lambda: "D1" in emulator.commands(), "D1 over the granted port", 60)
            wait_for(lambda: connected(app.client, app.window), "Serial connected", 20)
            app.snapshot("connected")
            results["C"] = {
                "answers": app.agent.answers,
                "acl": acl(device),
                "emulator": emulator.lines()[:4],
            }
            log("C", results["C"])
            assert app.agent.answers == 1
            assert re.search(rf"user:{user}:rw-", results["C"]["acl"])
            app.close()

        # D: the ACL stays, so a fresh app connects without asking.
        with ExitStack() as stack:
            d1 = emulator.commands().count("D1")
            app = App(stack, out, binary, "D", device, True, agent_answer=DISMISS)
            assert app.agent.alive()
            wait_for(lambda: emulator.commands().count("D1") > d1, "D1 without asking", 30)
            results["D"] = {"answers": app.agent.answers}
            log("D", results["D"])
            assert app.agent.answers == 0
            app.close()

        # E: replugging recreates the node without the ACL.
        sudo("kill", socat_pid.read_text().strip(), check=False)
        socat_pid.unlink()
        sudo("modprobe", "-r", "g_serial")
        wait_for(lambda: not Path(device).exists(), "device removed", 10)
        sudo("modprobe", "g_serial")
        replugged = wait_for(gadget_acm, "device replugged", 15)
        wait_for(lambda: Path(replugged).exists() and settled(replugged), "replugged node", 15)
        results["E"] = {
            "device": replugged,
            "acl": acl(replugged),
            "accessible": os.access(replugged, os.R_OK | os.W_OK),
        }
        log("E", results["E"])
        assert not results["E"]["accessible"]
        emulator.stop()
    (out / "summary.json").write_text(json.dumps(results, indent=2) + "\n")
    log("PASS serial polkit access on an emulated USB CDC-ACM port")


if len(sys.argv) > 3 and sys.argv[3] == "nobody-phase":
    nobody_phase(Path(sys.argv[2]), sys.argv[4], Path(sys.argv[5]))
else:
    main()
