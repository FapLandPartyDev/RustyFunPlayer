#!/usr/bin/env python3
"""Drive the native desktop through a real MCP stdio connection."""

import argparse
import base64
import json
import os
import select
import struct
import subprocess
import tempfile
import time
from contextlib import contextmanager
from pathlib import Path


def wait_for(check, description):
    deadline = time.monotonic() + 15
    while time.monotonic() < deadline:
        if result := check():
            return result
        time.sleep(0.05)
    raise AssertionError(f"Timed out waiting for {description}")


@contextmanager
def process(binary, env, log, *args):
    with (
        log.open("w") as stderr,
        subprocess.Popen(
            [binary, *args],
            env=env,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=stderr,
        ) as child,
    ):
        try:
            yield child
        finally:
            if child.poll() is None:
                child.terminate()
                try:
                    child.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    child.kill()


class Client:
    def __init__(self, bridge):
        self.bridge = bridge
        self.request_id = 0

    def send(self, method, params, *, notification=False):
        message = {"jsonrpc": "2.0", "method": method, "params": params}
        if not notification:
            self.request_id += 1
            message["id"] = self.request_id
        self.bridge.stdin.write(json.dumps(message).encode() + b"\n")
        self.bridge.stdin.flush()

    def request(self, method, params, *, error=None):
        self.send(method, params)
        assert select.select([self.bridge.stdout], [], [], 15)[0], f"No response to {method}"
        line = self.bridge.stdout.readline()
        assert line, f"MCP disconnected during {method} {params}"
        reply = json.loads(line)
        assert reply["id"] == self.request_id, reply
        if error:
            assert reply["error"]["code"] == error, reply
            return reply["error"]
        return reply["result"]

    def tool(self, name, /, *, failure=False, **kwargs):
        response = self.request("tools/call", {"name": name, "arguments": kwargs})
        if failure:
            assert response["isError"], response
        else:
            assert not response.get("isError"), response
        return response["content"]

    def value(self, name, /, **kwargs):
        return json.loads(self.tool(name, **kwargs)[0]["text"])

    def initialize(self):
        self.request("tools/list", {}, error=-32002)
        result = self.request(
            "initialize",
            {
                "protocolVersion": "2025-11-25",
                "capabilities": {},
                "clientInfo": {"name": "rfp-smoke", "version": "1"},
            },
        )
        assert result["protocolVersion"] == "2025-11-25"
        self.send("notifications/initialized", {}, notification=True)
        assert self.request("ping", {}) == {}
        catalog = self.request("tools/list", {})["tools"]
        assert all(tool["inputSchema"]["type"] == "object" for tool in catalog)
        assert {tool["name"] for tool in catalog} == {
            "ui_list_windows",
            "ui_inspect",
            "ui_input",
            "ui_window",
            "ui_wait",
            "ui_clipboard",
            "player_state",
            "app_log",
            "shortcut_actions",
            "shortcut_invoke",
            "shortcut_capture",
            "settings_read",
            "settings_write",
        }

    def window(self, title):
        return next(
            (w["window_id"] for w in self.value("ui_list_windows")["windows"] if w["title"] == title), None
        )

    def inspect(self, window):
        return self.value("ui_inspect", window_id=window)

    def node(self, window, label):
        return next(
            (
                node
                for node in self.inspect(window)["tree"]["nodes"].values()
                if label
                in (
                    node["aria"].get("label"),
                    node["aria"].get("placeholder"),
                    node["aria"].get("description"),
                )
                and not node["aria"].get("disabled", False)
            ),
            None,
        )

    def input(self, window, event, **kwargs):
        return self.tool("ui_input", window_id=window, event=event, **kwargs)

    def action(self, window, label, action="Click", **kwargs):
        node = wait_for(lambda: self.node(window, label), label)
        assert action in node["aria"].get("on_action", []), node
        return self.input(
            window,
            {
                "type": "accessible",
                "node_id": node["accesskit_id"],
                "action": action,
            },
            **kwargs,
        )


def center(node):
    bounds = node["aria"]["bounds"]
    return {
        "x": bounds["x"] + bounds["width"] / 2,
        "y": bounds["y"] + bounds["height"] / 2,
    }


def exercise(client, root, app):
    client.initialize()
    main = wait_for(lambda: client.window("RustyFunPlayer"), "player window")
    info, image = client.tool("ui_inspect", window_id=main, screenshot=True)
    window = json.loads(info["text"])["window"]
    png = base64.b64decode(image["data"], validate=True)
    assert image["mimeType"] == "image/png" and png.startswith(b"\x89PNG\r\n\x1a\n")
    assert struct.unpack(">II", png[16:24]) == (
        round(window["width"] * window["scale_factor"]),
        round(window["height"] * window["scale_factor"]),
    )
    assert len(png) > 5_000
    client.tool("ui_input", failure=True, window_id=0, event={"type": "key", "key": "enter"})

    # Filtered inspection, waits and the structured player state.
    buttons = client.value(
        "ui_inspect", window_id=main, filter={"text": "settings", "exact": True, "role": "button"}
    )["nodes"]
    assert [node["aria"]["label"] for node in buttons] == ["Settings"], buttons
    found = client.value("ui_wait", window_title="RustyFunPlayer", filter={"text": "Settings", "exact": True})
    assert found["window"]["window_id"] == main and found["nodes"], found
    assert client.value("ui_wait", window_title="Settings", gone=True)["window"] is None
    client.tool("ui_wait", failure=True, window_title="Settings", timeout_ms=200)
    client.tool("ui_wait", failure=True, filter={"text": "Settings"})
    client.tool("ui_wait", failure=True, window_id=main, timeout_ms=30001)
    state = client.value("player_state")
    assert state["source"]["connection"] == "Disconnected", state
    assert not state["playback"]["playing"], state
    assert any(axis["axis"] == "L0" and axis["script"] is None for axis in state["axes"]), state
    assert state["outputs"] == [] and state["errors"] == [], state
    client.tool("app_log", failure=True, limit=0)
    assert isinstance(client.value("app_log", minimum="info")["records"], list)

    # Exercise shared shortcut actions and the media/source control surface.
    actions = client.value("shortcut_actions")["actions"]
    assert len(actions) > 20
    assert any("Media" in action["name"] for action in actions)
    assert any("Axis" in action["name"] for action in actions)
    client.tool("shortcut_invoke", failure=True, name="mcp:unknown")

    # Select a file and edit text through the same picker and input callbacks as the UI.
    client.action(main, "Set path", picker_paths=[str(root / "mpv")])
    executable = wait_for(lambda: client.node(main, "MPV executable"), "executable field")
    assert str(root / "mpv") in executable["aria"].get("value", "")
    client.action(main, "MPV arguments", "Focus")
    client.input(main, {"type": "key", "key": "ctrl-a"})
    client.input(main, {"type": "text", "text": "--pause --keep-open"})
    arguments = client.node(main, "MPV arguments")
    assert arguments["aria"]["value"] == "--pause --keep-open"

    # Discover the source and output registries, then add a real file output.
    client.action(main, "Media sources")
    for source in (
        "OFS",
        "VLC",
        "Whirligig",
        "Internal",
        "Emby",
        "Jellyfin",
        "Plex",
        "Web",
        "MPC-HC",
    ):
        assert client.node(main, source), source
    client.input(main, {"type": "key", "key": "escape"})
    client.action(main, "Add output")
    for output in ("Buttplug.io", "File", "Pipe", "Serial", "TCP", "The Handy", "UDP", "WebSocket"):
        assert client.node(main, output), output
    client.action(main, "File")
    wait_for(lambda: client.node(main, "File 0"), "new file output")

    client.action(main, "Open axis settings")
    assert client.node(main, "Script scale")
    client.action(main, "Close axis settings")
    axis = client.node(main, "L0")
    client.input(
        main,
        {
            "type": "drop_files",
            "at": {"node_id": axis["accesskit_id"]},
            "paths": [str(root / "mcp.funscript")],
        },
    )
    client.action(main, "Script menu")
    wait_for(lambda: client.node(main, "Clear"), "loaded script can be cleared")
    client.input(main, {"type": "key", "key": "escape"})
    assert client.value("shortcut_invoke", name="Media::ScriptOffset::Set", value=0.25)["queued"]

    # Clipboard participates in device and shortcut import/export.
    client.tool("ui_clipboard", type="write", text="MCP clipboard fixture")
    assert client.value("ui_clipboard", type="read")["text"] == "MCP clipboard fixture"
    client.action(main, "MPV arguments", "Focus")
    client.input(main, {"type": "key", "key": "ctrl-a"})
    client.input(main, {"type": "key", "key": "ctrl-v"})
    assert client.node(main, "MPV arguments")["aria"]["value"] == "MCP clipboard fixture"

    # Load the script into the Internal source and run the native playback clock.
    client.action(main, "Media sources")
    client.action(main, "Internal")
    client.action(main, "Connect Internal")
    wait_for(lambda: client.node(main, "Disconnect Internal"), "Internal source connected")
    if client.node(main, "Open media source details"):
        client.action(main, "Open media source details")
    details = center(client.node(main, "Close media source details"))
    client.input(
        main,
        {
            "type": "drop_files",
            "at": {"x": 200, "y": details["y"] + 52},
            "paths": [str(root / "mcp.funscript")],
        },
    )
    wait_for(lambda: client.node(main, "Open media location"), "Internal playlist media")
    output_dir = root / "recordings"
    output_dir.mkdir()
    client.action(main, "File settings")
    client.action(main, "Set output directory", "Focus")
    client.input(main, {"type": "key", "key": "enter"}, picker_paths=[str(output_dir)])
    assert client.value("shortcut_invoke", name="File/0::Connection::Connect")["queued"]
    wait_for(lambda: list(output_dir.glob("*.L0.funscript")), "File output recording")
    client.action(main, "Play")
    client.value(
        "ui_wait", window_id=main, filter={"text": "Pause", "exact": True, "role": "button", "enabled": True}
    )
    state = client.value("player_state")
    assert state["source"]["current"]["id"] == "internal", state
    assert state["source"]["connection"] == "Connected", state
    assert state["playback"]["playing"] and state["playback"]["media"].endswith("mcp.funscript"), state
    assert any(axis["axis"] == "L0" and axis["script"] for axis in state["axes"]), state
    assert [output["id"] for output in state["outputs"]] == ["file:0"], state
    assert client.value("shortcut_invoke", name="Media::PlayPause::Set", value=False)["queued"]
    wait_for(lambda: client.node(main, "Play"), "Internal source paused by shortcut")
    assert client.value("shortcut_invoke", name="File/0::Connection::Disconnect")["queued"]

    def recording_saved():
        for path in output_dir.glob("*.L0.funscript"):
            try:
                if json.loads(path.read_text())["actions"]:
                    return True
            except (OSError, json.JSONDecodeError):
                continue
        return False

    wait_for(recording_saved, "File output wrote motion samples")

    # A coordinate click and a semantic click use the same Settings button.
    client.input(main, {"type": "click", "at": center(client.node(main, "Settings"))})
    settings = client.value("ui_wait", window_title="Settings")["window"]["window_id"]
    toggle = client.node(settings, "Enable MCP")
    assert toggle["aria"]["toggled"] == "True", toggle
    client.action(settings, "Device")
    client.action(settings, "Theme")
    hue = client.node(settings, "Hue")
    before = hue["aria"]["numeric_value"]
    bounds = hue["aria"]["bounds"]
    y = center(hue)["y"]
    client.input(
        settings,
        {
            "type": "drag",
            "from": {"x": bounds["x"] + 0.2 * bounds["width"], "y": y},
            "to": {"x": bounds["x"] + 0.8 * bounds["width"], "y": y},
        },
    )
    assert client.node(settings, "Hue")["aria"]["numeric_value"] != before
    client.action(settings, "Input")
    client.action(settings, "Shortcut")
    client.action(settings, "Start capturing")
    assert client.value("shortcut_capture", input_kind="keyboard", name="65477")["recorded"]
    client.action(settings, "General")
    client.tool("ui_window", window_id=settings, operation={"type": "close"})
    assert client.window("Settings") is None
    # A node target clicks the center of the node in logical pixels.
    settings_button = client.node(main, "Settings")
    client.input(main, {"type": "click", "at": {"node_id": settings_button["accesskit_id"]}})
    client.value("ui_wait", window_title="Settings")
    client.tool("ui_window", window_id=client.window("Settings"), operation={"type": "close"})
    client.value("ui_wait", window_title="Settings", gone=True)
    client.tool(
        "ui_input",
        failure=True,
        window_id=main,
        event={"type": "click", "at": {"node_id": "1"}},
    )
    client.action(main, "Settings")
    settings = wait_for(lambda: client.window("Settings"), "reopened settings window")

    # Test that disabling the running service revokes even a client already connected.
    toggle = client.node(settings, "Enable MCP")
    client.send(
        "tools/call",
        {
            "name": "ui_input",
            "arguments": {
                "window_id": settings,
                "event": {"type": "accessible", "node_id": toggle["accesskit_id"], "action": "Click"},
            },
        },
    )
    assert client.bridge.wait(timeout=10) == 0
    assert app.poll() is None


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    args = parser.parse_args()
    binary = args.binary.resolve()
    with tempfile.TemporaryDirectory(prefix="rfp-mcp-", dir="/tmp") as directory:
        root = Path(directory)
        run_dir = root / "run"
        run_dir.mkdir(mode=0o700)
        config_home = root / "config"
        profile = config_home / "rustyfunplayer"
        profile.mkdir(parents=True)
        unmanaged = profile / "settings.json"
        unmanaged.write_text(
            json.dumps(
                {
                    "source_visible": True,
                    "source_expanded": True,
                    "allow_window_resize": True,
                    "window_height": 850.0,
                }
            )
        )
        env = dict(
            os.environ,
            XDG_RUNTIME_DIR=str(run_dir),
            XDG_CONFIG_HOME=str(config_home),
            XDG_CONFIG_DIRS=str(root / "system"),
            XDG_STATE_HOME=str(root / "state"),
            XDG_DATA_HOME=str(root / "data"),
        )
        (root / "mpv").touch()
        (root / "mcp.funscript").write_text(
            json.dumps(
                {
                    "version": "1.0",
                    "actions": [{"at": 0, "pos": 0}, {"at": 15000, "pos": 100}],
                }
            )
        )
        logs = root / "app.log", root / "bridge.log"
        try:
            with process(binary, env, logs[0]) as app:
                wait_for(lambda: list(run_dir.glob("rustyfunplayer/*.sock")), "MCP socket")
                with process(binary, env, logs[1], "--mcp") as bridge:
                    exercise(Client(bridge), root, app)
                assert not list(run_dir.glob("rustyfunplayer/*.sock"))
                disabled = subprocess.run(
                    [binary, "--mcp"],
                    env=env,
                    capture_output=True,
                    timeout=10,
                    check=False,
                )
                assert disabled.returncode != 0 and not disabled.stdout
        except Exception:
            for log in logs:
                if log.exists():
                    print(f"--- {log.name} ---\n{log.read_text(errors='replace')}")
            raise
    print("MCP verified windows, sources, playback, recording, motion, file input, clipboard and settings")


if __name__ == "__main__":
    main()
