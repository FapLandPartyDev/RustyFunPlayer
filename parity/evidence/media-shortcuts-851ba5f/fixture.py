"""Independent X11 test with loopback HTTP and an isolated real Secret Service."""
import argparse
import hashlib
import json
import os
from contextlib import ExitStack, contextmanager
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import re
import subprocess
import sys
import tempfile
from threading import Event, Thread
import time
from urllib.parse import parse_qs, urlsplit

from Xlib import XK

from smoke_media_shortcuts_x11 import chain
from smoke_shortcut_x11 import HEADER, SettingsControls, action_divider, process
from smoke_x11 import Controls, wait_for_window_manager
from stale import SECRET_TOOL, SERVICE, check, start_bus, start_vault

REF = bytes(range(16))
MISSING = bytes(range(16, 32))
NAME = "Living Room"
EDIT = "synthetic-edited-server-key"
RELAY = Path("/tmp/handy-shortcut-private/fixture-relay.py")


def names(kind):
    if kind == "plex":
        return "Plex::", "PlexToken::Set", "Client::SetByName", "RefreshClients"
    return kind.capitalize() + "::", "ApiKey::Set", "Device::SetByName", "RefreshDevices"


def endpoint_key(kind):
    return "synthetic-initial-" + kind


def action_slot(profile, action, reference):
    return slot(profile, "server-shortcut", f"{action}:{reference.hex()}")


def slot(profile, namespace, value):
    digest = hashlib.sha256(os.fsencode(profile.with_name("Plugins")) + b"\0" + value.encode())
    return ["service", SERVICE, "username", f"{namespace}:{digest.hexdigest()}"]


def store(env, attrs, value):
    check([SECRET_TOOL, "store", "--label=Private loopback media fixture", *attrs], env, input=value)


def lookup(env, attrs, expected):
    actual = check([SECRET_TOOL, "lookup", *attrs], env).stdout.rstrip("\n")
    assert actual == expected, "credential in wrong vault slot"


def pressed(key, *actions):
    return dict(chain(str(XK.string_to_keysym(key)), *actions), input_kind="keyboard")


class Peer:
    def __init__(self, stack, kind, path, *, decoy=False):
        self.kind = kind
        self.events = []
        self.errors = []
        self.held = Event()
        self.release = Event()
        self.delay = not decoy
        self.decoy = decoy
        self.path = str(path)
        self.target = "2" if kind == "plex" else kind + "-two"
        owner = self

        class Handler(BaseHTTPRequestHandler):
            def log_message(self, *_message):
                pass

            def do_GET(self):
                request = urlsplit(self.path)
                try:
                    payload = owner.route(request, self.headers)
                    body = json.dumps(payload).encode()
                    self.send_response(200)
                    self.send_header("Content-Type", "application/json")
                    self.send_header("Content-Length", str(len(body)))
                    self.end_headers()
                    self.wfile.write(body)
                except (ConnectionError, BrokenPipeError):
                    return
                except Exception as error:
                    owner.errors.append(f"{request.path}: {error}")
                    self.send_error(400)

        self.server = stack.enter_context(ThreadingHTTPServer(("127.0.0.1", 0), Handler))
        thread = Thread(target=self.server.serve_forever, daemon=True)
        thread.start()
        stack.callback(thread.join)
        stack.callback(self.server.shutdown)
        stack.callback(self.release.set)
        self.endpoint = f"http://127.0.0.1:{self.server.server_port}/fixture/"

    def route(self, request, headers):
        path = request.path.removeprefix("/fixture")
        assert not self.decoy, "unexpected request to replacement endpoint"
        assert path != request.path, "base path was ignored"
        if self.kind == "jellyfin":
            match = re.search(r'Token="([^"]+)"', headers.get("Authorization", ""))
            key = match[1] if match else None
        else:
            key = headers.get("X-Plex-Token" if self.kind == "plex" else "X-Emby-Token")
        label = {endpoint_key(self.kind): "initial", EDIT: "edited"}.get(key)
        assert label is not None, "wrong authentication header"
        assert endpoint_key(self.kind) not in request.query and EDIT not in request.query, "credential in URL"
        query = parse_qs(request.query)
        self.events.append((label, path, query))
        if path == ("/accounts" if self.kind == "plex" else "/Devices/Options") and self.delay:
            self.delay = False
            self.held.set()
            assert self.release.wait(9), "refresh fixture was not released"
        if self.kind == "plex":
            if path == "/accounts":
                data = {"Account": [{"id": 1, "name": NAME.lower()}, {"id": 2, "name": NAME}]}
            elif path == "/clients":
                data = {"Server": []}
            else:
                assert path == "/status/sessions", "unexpected Plex route"
                data = {"Metadata": [{
                    "sessionKey": "7", "ratingKey": "10", "type": "movie",
                    "duration": 25000, "viewOffset": 1000,
                    "User": {"id": self.target, "title": NAME},
                    "Player": {"machineIdentifier": "fixture-machine", "state": "paused"},
                    "Media": [{"Part": [{"file": self.path}]}],
                }]}
            return {"MediaContainer": data}
        if path == "/Devices":
            def device(index, name):
                identity = self.kind + ("-one" if index == 1 else "-two")
                return {"Id": f"record-{index}" if self.kind == "emby" else identity,
                        "ReportedDeviceId": identity, "Name": name,
                        "AppName": "Loopback", "AppVersion": "1"}
            return {"Items": [device(1, NAME.lower()), device(2, "Server display name")]}
        if path == "/Devices/Options":
            return {"CustomName": NAME} if query["id"][0].endswith(("two", "-2")) else {}
        assert path == "/Sessions", "unexpected device server route"
        assert query["DeviceId"] == [self.target], "incorrect device selected"
        return [{
            "Id": "selected-session", "DeviceId": self.target, "SupportsRemoteControl": True,
            "NowPlayingItem": {"Id": "fixture", "Path": self.path, "RunTimeTicks": 250000000},
            "PlayState": {"PositionTicks": 10000000, "IsPaused": True, "CanSeek": True},
        }]

    def sessions(self, label):
        return any(peer == label and path == ("/status/sessions" if self.kind == "plex" else "/Sessions")
                   for peer, path, _ in self.events)


@contextmanager
def laboratory():
    with tempfile.TemporaryDirectory(prefix="mfp-test-media-vault-") as temporary, ExitStack() as stack:
        root = Path(temporary)
        for name in ("runtime", "data", "state", "cache"):
            (root / name).mkdir(mode=0o700)
        bus = start_bus(stack, root)
        env = dict(os.environ, DBUS_SESSION_BUS_ADDRESS=bus,
                   XDG_CONFIG_HOME=str(root / "config"), XDG_RUNTIME_DIR=str(root / "runtime"),
                   XDG_DATA_HOME=str(root / "data"), XDG_STATE_HOME=str(root / "state"),
                   XDG_CACHE_HOME=str(root / "cache"), GNOME_KEYRING_CONTROL=str(root / "runtime/keyring"))
        start_vault(stack, env)
        profile = root / "config/multifunplayer/settings.json"
        profile.parent.mkdir(parents=True)
        yield stack, root, env, profile


def configuration(profile, kind, bindings, *, selected="internal"):
    profile.write_text(json.dumps({
        "source_visible": False,
        "mpv_auto_start": False,
        "source_expanded": True,
        "selected_source": selected,
        "internal": {"visible": True, "auto_connect": False},
        kind: {"visible": True, "auto_connect": False},
        "shortcuts": {"buttons": bindings},
    }))


@contextmanager
def desktop(stack, launcher, env, log):
    with process([launcher], env, log) as app:
        ui = Controls(set(), 20)
        try:
            ui.wait(ui.painted, "native dashboard painted")
            yield ui
            ui.close()
            ui.wait(lambda: app.poll() is not None, "native application exits")
            assert app.returncode == 0
        finally:
            if not ui.closed:
                ui.screenshot().save(log.with_suffix(".png"))
            ui.display.close()


def verify_private(profile, logs, *secrets):
    public = profile.read_text() + "".join(log.read_text() for log in logs)
    assert not any(secret in public for secret in secrets), "credential in persisted text"


def run_chain(args, kind):
    prefix, key, select, refresh = names(kind)
    with laboratory() as (stack, root, env, profile):
        media = root / "Selected Item.mkv"
        media.touch()
        peer = Peer(stack, kind, media)
        decoy = Peer(stack, kind, media, decoy=True)
        key_action = prefix + key
        value = {"server_key": list(REF)}
        configuration(profile, kind, [
            pressed("F6", (prefix + "ServerBaseUri::Set", peer.endpoint),
                    (key_action, value), (prefix + refresh, None), (prefix + select, NAME),
                    (prefix + "Connection::Connect", None)),
            pressed("F7", (prefix + "Connection::Connect", None)),
            pressed("F8", (key_action, {"server_key": list(MISSING)}),
                    (prefix + "Connection::Connect", None)),
            pressed("F9", (prefix + "Connection::Disconnect", None),
                    (prefix + "ServerBaseUri::Set", decoy.endpoint), (prefix + refresh, None)),
        ])
        store(env, action_slot(profile, key_action, REF), endpoint_key(kind))
        log = args.output / f"{kind}-first.log"
        with desktop(stack, args.launcher, env, log) as ui:
            ui.press("F6")
            ui.wait(peer.held.is_set, "discovery reached controlled loopback response")
            time.sleep(0.35)
            assert not peer.sessions("initial"), "connection started while refresh was held"
            peer.release.set()
            ui.wait(lambda: peer.sessions("initial"), "queued selection and connection completed")
            ui.screenshot().save(args.output / f"{kind}-sibling-selected.png")
        result = json.loads(profile.read_text())
        assert result["selected_source"] == "internal", "target action changed the selected sibling"
        assert result[kind]["device_id"] == peer.target and result[kind]["saved_key"], "selection not saved"
        assert result[kind]["endpoint"] == peer.endpoint
        lookup(env, action_slot(profile, key_action, REF), endpoint_key(kind))
        lookup(env, slot(profile, kind, peer.endpoint), endpoint_key(kind))

        restarted = args.output / f"{kind}-restart.log"
        with desktop(stack, args.launcher, env, restarted) as ui:
            ui.wait(lambda: len(peer.events) > 0, "peer evidence exists")
            count = sum(path in ("/Sessions", "/status/sessions") for _, path, _ in peer.events)
            ui.press("F8")
            ui.wait(lambda: "shortcut key is missing" in restarted.read_text(), "missing key stops action group")
            assert sum(path in ("/Sessions", "/status/sessions") for _, path, _ in peer.events) == count
            ui.press("F7")
            ui.wait(lambda: sum(path in ("/Sessions", "/status/sessions") for _, path, _ in peer.events) > count,
                    "endpoint-scoped key restored and used to connect")
            ui.press("F9")
            time.sleep(0.5)
            assert not decoy.errors, decoy.errors
        result = json.loads(profile.read_text())
        assert result["selected_source"] == "internal"
        assert result[kind]["endpoint"] == decoy.endpoint and not result[kind]["saved_key"]
        assert result[kind]["device_id"] is None
        assert not peer.errors and not decoy.errors, peer.errors + decoy.errors
        lookup(env, slot(profile, kind, peer.endpoint), endpoint_key(kind))
        verify_private(profile, [log, restarted], endpoint_key(kind))
        (args.output / f"{kind}-profile.json").write_text(json.dumps(result, indent=2) + "\n")
        (args.output / f"{kind}-requests.json").write_text(json.dumps(peer.events, indent=2) + "\n")
    print(f"PASS {kind}: awaited discovery, exact selection, preserved sibling, private restart, missing key, endpoint isolation", flush=True)


def edit_key(ui, output):
    ui.open_settings()
    panel = SettingsControls(set(), 20)
    try:
        panel.wait(lambda: panel.screenshot().getpixel((200, 16)) == HEADER, "Settings painted")
        panel.select_shortcut_tab()
        panel.select_binding(0, output, "key-binding")
        panel.click(50, 458)
        divider = action_divider(panel)
        panel.click(519, divider + 15)
        time.sleep(0.2)
        panel.click(474, divider - 43)

        def dialog_open():
            return panel.screenshot().getpixel((300, 187)) == (255, 255, 255)

        panel.wait(dialog_open, "masked credential dialog painted")
        panel.screenshot().save(output / "credential-dialog.png")

        def glyphs():
            return panel.screenshot().crop((96, 231, 177, 244))

        def changed():
            return any(max(color) < 140 for _, color in glyphs().getcolors(1100))

        panel.click(110, 237)
        panel.replace_text("x" * len(EDIT), focus_point=(94, 225))
        panel.wait(changed, "first masked value painted")
        before = glyphs().tobytes()
        panel.replace_text(EDIT)
        time.sleep(0.3)
        assert before == glyphs().tobytes(), "equal-length credentials rendered differently"
        panel.screenshot().save(output / "credential-masked.png")
        panel.press("a", control=True)
        time.sleep(0.1)
        panel.press("c", control=True)
        time.sleep(0.1)
        panel.click(480, 280)
        panel.wait(lambda: not dialog_open(), "credential saved")
        # The first paste proves Ctrl+C preserved the previous actions clipboard.
        # The second proves copying a configured credential strips its reference.
        panel.click(547, divider + 15)
        time.sleep(0.25)
        panel.screenshot().save(output / "first-clipboard-paste.png")
        panel.click(519, divider + 15)
        time.sleep(0.15)
        panel.click(547, divider + 15)
        time.sleep(0.25)
        panel.screenshot().save(output / "second-clipboard-paste.png")
        panel.dismiss()
        panel.wait(lambda: panel.find_window() is None, "Settings window closes")
        ui.wait(ui.active, "dashboard regains active input")
    finally:
        if panel.find_window() is not None:
            panel.screenshot().save(output / "editor-last.png")
        panel.display.close()


def run_editor(args):
    kind = "emby"
    prefix, key, select, refresh = names(kind)
    key_action = prefix + key
    with laboratory() as (stack, root, env, profile):
        media = root / "Edited Item.mkv"
        media.touch()
        peer = Peer(stack, kind, media)
        peer.release.set()
        configuration(profile, kind, [
            pressed("F6", (key_action, {"server_key": list(REF)})),
            pressed("F7", (prefix + refresh, None), (prefix + select, NAME),
                    (prefix + "Connection::Connect", None)),
        ])
        state = json.loads(profile.read_text())
        state[kind]["endpoint"] = peer.endpoint
        profile.write_text(json.dumps(state))
        store(env, action_slot(profile, key_action, REF), endpoint_key(kind))
        log = args.output / "editor-first.log"
        with desktop(stack, args.launcher, env, log) as ui:
            edit_key(ui, args.output)
            ui.press("F6")
            ui.wait(lambda: "Configure the media server shortcut credential" in log.read_text(),
                    "pasted unconfigured value remains safe")
            ui.press("F7")
            ui.wait(lambda: peer.sessions("edited"), "staged key works before saving")
        settings = json.loads(profile.read_text())
        actions = settings["shortcuts"]["buttons"][0]["actions"]
        assert len(actions) == 4, "masked copy changed the clipboard or paste failed"
        assert all(action == {"name": key_action, "value": None, "enabled": True}
                   for action in actions[1:]), "copied credentials retained vault references"
        reference = bytes(actions[0]["value"]["server_key"])
        assert reference != REF, "credential replacement did not create an independent reference"
        lookup(env, action_slot(profile, key_action, reference), EDIT)
        lookup(env, slot(profile, kind, peer.endpoint), EDIT)
        check([SECRET_TOOL, "clear", *slot(profile, kind, peer.endpoint)], env)
        restarted = args.output / "editor-restart.log"
        with desktop(stack, args.launcher, env, restarted) as ui:
            time.sleep(0.25)
            count = sum(path == "/Sessions" for _, path, _ in peer.events)
            ui.press("F6")
            ui.wait(lambda: "Configure the media server shortcut credential" in restarted.read_text(),
                    "restarted action applied before redacted pasted action")
            ui.press("F7")
            ui.wait(lambda: sum(path == "/Sessions" for _, path, _ in peer.events) > count,
                    "new action slot restores across restart without card slot")
        assert not peer.errors, peer.errors
        verify_private(profile, [log, restarted], endpoint_key(kind), EDIT)
        (args.output / "editor-profile.json").write_text(json.dumps(settings, indent=2) + "\n")
    print("PASS masked editor, protected clipboard, staged apply, and edited action vault restore", flush=True)


def run_stale(args):
    kind = "emby"
    prefix, key, _, refresh = names(kind)
    key_action = prefix + key
    with laboratory() as (stack, root, env, profile):
        media = root / "Stale Item.mkv"
        media.touch()
        old = Peer(stack, kind, media, decoy=True)
        replacement = Peer(stack, kind, media, decoy=True)
        configuration(profile, kind, [
            pressed("F6", (key_action, {"server_key": list(REF)}), (prefix + refresh, None)),
        ], selected=kind)
        state = json.loads(profile.read_text())
        state[kind]["endpoint"] = old.endpoint
        profile.write_text(json.dumps(state))
        store(env, action_slot(profile, key_action, REF), endpoint_key(kind))
        front = root / "front"
        front.mkdir()
        relay_env = dict(env, DBUS_SESSION_BUS_ADDRESS=start_bus(stack, front))
        gate = root / "gate"
        gate.touch()
        started = root / "relay-ready"
        relay_log = args.output / "stale-relay.log"
        stack.enter_context(process([
            sys.executable, RELAY, "--front", relay_env["DBUS_SESSION_BUS_ADDRESS"],
            "--back", env["DBUS_SESSION_BUS_ADDRESS"], "--release", gate, "--started", started,
        ], relay_env, relay_log))
        until = time.monotonic() + 10
        while not started.exists():
            assert time.monotonic() < until, "Secret Service relay did not start"
            time.sleep(0.05)
        log = args.output / "stale-app.log"
        with desktop(stack, args.launcher, relay_env, log) as ui:
            previous_holds = relay_log.read_text().count('"event": "held"')
            gate.unlink()
            try:
                ui.press("F6")
                ui.wait(lambda: relay_log.read_text().count('"event": "held"') > previous_holds,
                        "genuine shortcut credential read held")
                before = ui.screenshot()
                ui.click(132, 147)
                ui.replace_text(replacement.endpoint, focus_point=(95, 145))
                ui.press("Tab")
                ui.wait(lambda: ui.changed_region(before, (144, 135, 333, 157)),
                        "replacement endpoint painted")
                time.sleep(0.15)
            finally:
                gate.touch()
            ui.wait(lambda: "Media server settings changed during the shortcut" in log.read_text(),
                    "startup read completed but stale application failed")
            ui.screenshot().save(args.output / "stale-endpoint.png")
        state = json.loads(profile.read_text())
        assert state[kind]["endpoint"] == replacement.endpoint, "replacement endpoint did not commit"
        assert not state[kind]["saved_key"] and state[kind]["device_id"] is None
        assert not old.errors and not replacement.errors, old.errors + replacement.errors
        assert '"name": "GetSecret"' in relay_log.read_text(), "real vault payload was not retrieved"
        assert "timed out" not in log.read_text()
        verify_private(profile, [log], endpoint_key(kind))
        (args.output / "stale-profile.json").write_text(json.dumps(state, indent=2) + "\n")
    print("PASS stale real vault reply after endpoint replacement halted the refresh group", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("case", choices=("chain", "editor", "stale", "preflight"))
    parser.add_argument("--launcher", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=True)
    display_env = dict(os.environ, LP_NUM_THREADS="2")
    with process(["openbox", "--sm-disable"], display_env, args.output / f"{args.case}-wm.log"):
        wait_for_window_manager(20)
        if args.case == "preflight":
            with laboratory() as (stack, root, env, profile):
                attributes = slot(profile, "isolated-test", "loopback")
                store(env, attributes, "fixture-only")
                lookup(env, attributes, "fixture-only")
                Peer(stack, "emby", root / "fixture")
            print("PASS disposable X11/Openbox, loopback bind, and genuine Secret Service round trip")
        elif args.case == "chain":
            for kind in ("emby", "jellyfin", "plex"):
                run_chain(args, kind)
        elif args.case == "editor":
            run_editor(args)
        else:
            run_stale(args)


if __name__ == "__main__":
    main()
