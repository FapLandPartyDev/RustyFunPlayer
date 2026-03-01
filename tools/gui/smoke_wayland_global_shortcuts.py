#!/usr/bin/env python3
"""Exercise the native Wayland app against an independent GlobalShortcuts D-Bus peer."""

import argparse
import asyncio
import json
import queue
import threading
import time
from contextlib import ExitStack
from pathlib import Path

from dbus_next import Message, MessageType, Variant
from dbus_next.aio import MessageBus
from dbus_next.constants import NameFlag, RequestNameReply
from mpv import execute, query
from serial_probe import SerialProbe
from smoke_keyboard_wayland import TITLE, Settings, compositor, frame_origin, keyboard_events
from smoke_media_shortcuts_x11 import SEEK_TIME
from smoke_shortcut_x11 import process
from smoke_vlc_x11 import create_media
from smoke_x11 import media_ready

DESKTOP = "org.freedesktop.portal.Desktop"
PATH = "/org/freedesktop/portal/desktop"
SHORTCUTS = "org.freedesktop.portal.GlobalShortcuts"
REQUEST = "org.freedesktop.portal.Request"
SESSION = "org.freedesktop.portal.Session"
REGISTRY = "org.freedesktop.host.portal.Registry"
APP = "io.github.faplandpartydev.RustyFunPlayer"
SHORTCUT_ID = "key-CTRL-F9"


class PortalPeer:
    def __init__(self, timeout):
        self.timeout = timeout
        self.loop = asyncio.new_event_loop()
        self.thread = threading.Thread(target=self.loop.run_forever, daemon=True)
        self.history = queue.Queue()
        self.clients = set()
        self.sessions = {}
        self.assignments = {}
        self.cancel = False
        self.manual_assignment = False
        self.has_registry = True

    def call(self, operation, *args):
        async def invoke():
            return await operation(*args)

        return asyncio.run_coroutine_threadsafe(invoke(), self.loop).result(self.timeout)

    def __enter__(self):
        self.thread.start()
        self.call(self.start)
        return self

    def __exit__(self, *_):
        self.loop.call_soon_threadsafe(self.bus.disconnect)
        self.loop.call_soon_threadsafe(self.loop.stop)
        self.thread.join(self.timeout)
        self.loop.close()

    async def start(self):
        self.bus = await MessageBus().connect()
        result = await self.bus.request_name(DESKTOP, NameFlag.DO_NOT_QUEUE)
        assert result == RequestNameReply.PRIMARY_OWNER, "Run the peer under dbus-run-session"
        self.bus.add_message_handler(self.handle)
        result = await self.bus.call(
            Message(
                destination="org.freedesktop.DBus",
                path="/org/freedesktop/DBus",
                interface="org.freedesktop.DBus",
                member="AddMatch",
                signature="s",
                body=["type='signal',interface='org.freedesktop.DBus',member='NameOwnerChanged'"],
            )
        )
        assert result.message_type == MessageType.METHOD_RETURN

    def handle(self, message):
        if message.message_type == MessageType.SIGNAL and message.member == "NameOwnerChanged":
            name, old, new = message.body
            if name == old and not new and name in self.clients:
                self.clients.remove(name)
                for session, owner in list(self.sessions.items()):
                    if owner == name:
                        del self.sessions[session]
                self.history.put(("disconnect", name))
            return None
        if message.message_type != MessageType.METHOD_CALL:
            return None
        interface, member = message.interface, message.member
        if interface == REGISTRY and member == "Register":
            assert message.signature == "sa{sv}" and message.body == [APP, {}]
            assert message.sender not in self.clients
            self.clients.add(message.sender)
            if not self.has_registry:
                return Message.new_error(
                    message, "org.freedesktop.DBus.Error.UnknownMethod", "Registry unavailable"
                )
            return Message.new_method_return(message)
        if interface == "org.freedesktop.DBus.Properties":
            if message.body == [SHORTCUTS, "version"]:
                assert message.sender in self.clients
                return Message.new_method_return(
                    message, "v", [Variant("u", 1 if self.manual_assignment else 2)]
                )
            return Message.new_error(message, "org.freedesktop.DBus.Error.UnknownInterface", "Unavailable")
        if interface == SHORTCUTS:
            assert message.sender in self.clients
            if member == "CreateSession":
                assert message.signature == "a{sv}"
                options = message.body[0]
                name = message.sender.removeprefix(":").replace(".", "_")
                session = f"{PATH}/session/{name}/{options['session_handle_token'].value}"
                assert session not in self.sessions
                self.sessions[session] = message.sender
                return self.respond(message, options, 0, {"session_handle": Variant("s", session)})
            if member == "BindShortcuts":
                assert message.signature == "oa(sa{sv})sa{sv}"
                session, shortcuts, _, options = message.body
                assert self.sessions[session] == message.sender
                assert [shortcut for shortcut, _ in shortcuts] == [SHORTCUT_ID]
                description = shortcuts[0][1]
                assert description["preferred_trigger"].value == "CTRL+F9"
                assert description["description"].value
                code = 1 if self.cancel else 0
                results = {}
                if code == 0:
                    self.assignments.setdefault(SHORTCUT_ID, "" if self.manual_assignment else "Ctrl+F9")
                    results["shortcuts"] = Variant("a(sa{sv})", self.shortcuts())
                self.history.put(("bind", session, code, self.assignments.get(SHORTCUT_ID)))
                return self.respond(message, options, code, results)
            if member == "ConfigureShortcuts":
                assert message.signature == "osa{sv}"
                session, _, options = message.body
                assert self.sessions[session] == message.sender and not options
                self.history.put(("configure", session))
                return Message.new_method_return(message)
        if interface == SESSION and member == "Close":
            if message.path not in self.sessions:
                return Message.new_error(
                    message, "org.freedesktop.DBus.Error.UnknownObject", "Session closed"
                )
            assert self.sessions[message.path] == message.sender
            del self.sessions[message.path]
            self.history.put(("close", message.path))
            return Message.new_method_return(message)
        return None

    def respond(self, message, options, code, results):
        sender = message.sender.removeprefix(":").replace(".", "_")
        path = f"{PATH}/request/{sender}/{options['handle_token'].value}"
        # A fast portal may emit the response before the method return.
        self.bus.send(Message.new_signal(path, REQUEST, "Response", "ua{sv}", [code, results]))
        return Message.new_method_return(message, "o", [path])

    def shortcuts(self):
        return [
            [identifier, {"trigger_description": Variant("s", description)}]
            for identifier, description in self.assignments.items()
        ]

    async def edge(self, session, member, identifier=SHORTCUT_ID):
        await self.bus.send(
            Message.new_signal(PATH, SHORTCUTS, member, "osta{sv}", [session, identifier, 0, {}])
        )

    async def reassign(self, session, description):
        if description is None:
            self.assignments.pop(SHORTCUT_ID)
        else:
            self.assignments[SHORTCUT_ID] = description
        await self.bus.send(
            Message.new_signal(PATH, SHORTCUTS, "ShortcutsChanged", "oa(sa{sv})", [session, self.shortcuts()])
        )

    async def close_session(self, session):
        del self.sessions[session]
        await self.bus.send(Message.new_signal(session, SESSION, "Closed", "a{sv}", [{}]))

    def next_event(self, name):
        deadline = time.monotonic() + self.timeout
        while True:
            event = self.history.get(timeout=max(0, deadline - time.monotonic()))
            if event[0] == name:
                return event[1:]


def binding(chord, source, trigger, amount):
    return {
        "button": chord,
        "input_kind": source,
        "handle_repeating": True,
        "trigger": {"kind": trigger},
        "actions": [{"name": "Media::ScriptOffset::Offset", "value": amount}],
    }


def show_portal_controls(ui, x, y):
    ui.click(x + 420, y + 16)
    panel = Settings(ui)
    panel.select_tab(450)
    return panel


def configure_and_apply(panel, peer, session):
    panel.click(245, 204)
    assert peer.next_event("configure") == (session,)
    panel.click(90, 204)
    assert peer.next_event("close") == (session,)
    peer.next_event("disconnect")
    replacement, code, assignment = peer.next_event("bind")
    assert replacement != session and code == 0 and assignment == "Alt+F7"


def send_edges(peer, session):
    peer.call(peer.edge, session + "_other", "Activated")
    peer.call(peer.edge, session, "Activated", "unknown_id")
    peer.call(peer.edge, session, "Deactivated")
    peer.call(peer.edge, session, "Activated")
    peer.call(peer.edge, session, "Activated")
    peer.call(peer.edge, session, "Deactivated")
    peer.call(peer.edge, session, "Deactivated")


def exercise(args):
    with PortalPeer(args.timeout) as peer:
        exercise_shortcuts(args, peer)
        exercise_manual_playback(args, peer)
    print(
        "PASS Wayland portal press/release, focus independence, restart, rebind, denial and manual assignment"
    )


def exercise_shortcuts(args, peer):
    bindings = [
        binding("CTRL+F9", "wayland_global", "button_press", 1),
        binding("CTRL+F9", "wayland_global", "button_release", 10),
        binding("65477", "keyboard", "button_press", 100),  # F8
    ]
    with compositor(args, "global", 1200, bindings, "") as (ui, settings, env, output):
        for attempt in ("first", "restart", "canceled", "manual"):
            peer.cancel = attempt == "canceled"
            peer.manual_assignment = attempt == "manual"
            log = output / f"{attempt}.log"
            session_env = dict(env, XDG_CURRENT_DESKTOP="Hyprland" if peer.manual_assignment else "Weston")
            with process([args.binary], session_env, log) as app:
                session, code, assigned = peer.next_event("bind")
                assert session.endswith("/rustyfunplayer")
                assert code == (attempt == "canceled")
                if attempt == "manual":
                    assert assigned == "", "Hyprland registers the ID without reporting a key"
                x, y = ui.window_origin()
                ui.wait(lambda log=log: keyboard_events(log, "enter"), "Wayland keyboard focus")
                ui.press("Control_L", True)
                ui.tap("F9")
                ui.press("Control_L", False)
                ui.tap("F8")

                if attempt == "first":
                    runtime = Path(env["XDG_RUNTIME_DIR"])
                    other_env = dict(
                        env,
                        XDG_CONFIG_HOME=str(runtime / "peer-config"),
                        XDG_STATE_HOME=str(runtime / "peer-state"),
                    )
                    with process([args.binary], other_env, output / "focus-peer.log"):
                        ui.wait(
                            lambda log=log: keyboard_events(log, "leave"),
                            "the separate Wayland app takes keyboard focus",
                        )
                        send_edges(peer, session)
                    peer.call(peer.reassign, session, "Alt+F7")
                else:
                    send_edges(peer, session)
                if attempt == "restart":
                    assert assigned == "Alt+F7"
                    peer.call(peer.reassign, session, None)
                    peer.call(peer.edge, session, "Activated")
                    peer.call(peer.edge, session, "Deactivated")
                    peer.call(peer.close_session, session)
                time.sleep(0.3)
                if attempt != "restart":
                    panel = show_portal_controls(ui, x, y)
                    panel.click(69, 255)
                    panel.screenshot().save(output / f"{attempt}-settings.png")
                    if attempt == "first":
                        configure_and_apply(panel, peer, session)
                    if attempt == "manual":
                        panel.click(245, 204)
                        ui.wait(
                            lambda log=log: ".set_selection(" in log.read_text(errors="replace"),
                            "manual compositor shortcut ID is copied to the Wayland clipboard",
                        )
                    panel.click(567, 16)
                    ui.wait(lambda panel=panel: not panel.geometry(), "Settings closes")
                ui.click(x + 580, y + 16)
                ui.wait(lambda: app.poll() is not None, "normal native shutdown")
                assert app.returncode == 0
                saved = json.loads(settings.read_text())
                expected = {"first": 111, "restart": 222, "canceled": 322, "manual": 433}[attempt]
                assert saved["global_offset"] == expected, (attempt, saved["global_offset"], expected)
                assert [entry["button"] for entry in saved["shortcuts"]["buttons"]] == [
                    "CTRL+F9",
                    "CTRL+F9",
                    "65477",
                ]
                assert peer.next_event("disconnect")[0] not in peer.sessions.values()


def exercise_manual_playback(args, peer):
    peer.has_registry = False
    bindings = [
        {
            **binding("CTRL+F9", "wayland_global", "button_press", 0),
            "actions": [{"name": SEEK_TIME, "value": 20.0}],
        },
        {
            **binding("CTRL+F9", "wayland_global", "button_release", 0),
            "actions": [{"name": SEEK_TIME, "value": 5.0}],
        },
    ]
    with (
        compositor(args, "playback", 1200, bindings, "") as (ui, settings, env, output),
        ExitStack() as stack,
    ):
        root = Path(env["XDG_RUNTIME_DIR"])
        seed = root / "serial-seed"
        serial = SerialProbe(seed, output)
        stack.callback(serial.close)
        profile = json.loads(settings.read_text())
        profile.update(json.loads((seed / "rustyfunplayer" / "settings.json").read_text()))
        profile["serial"].update(visible=True, dirty_only=False, auto_connect=True)
        endpoint = root / "mpv.sock"
        profile.update(
            source_visible=True,
            mpv_endpoint=str(endpoint),
            mpv_auto_connect=True,
            mpv_auto_start=False,
            auto_skip={"enabled": False},
            motion={"L0": {"auto_home_enabled": False}},
        )
        settings.write_text(json.dumps(profile))
        assert "DISPLAY" not in env
        stack.enter_context(
            process(
                [
                    "mpv",
                    "--no-config",
                    "--ao=null",
                    "--vo=null",
                    "--pause",
                    f"--input-ipc-server={endpoint}",
                    create_media(root, "Wayland playback.wav"),
                ],
                env,
                output / "mpv.log",
            )
        )
        ui.wait(lambda: media_ready(endpoint), "paused real mpv")
        execute(endpoint, ["set_property", "time-pos", 5.0])
        with process([args.binary], env, output / "app.log") as app:
            session, code, assigned = peer.next_event("bind")
            assert code == 0 and assigned == ""
            x, y = ui.wait(lambda: frame_origin(ui.screenshot(), TITLE, 600, 480), "native playback window")
            ui.wait(lambda: serial.has_codes(0, {"L0": 3200}), "matched Funscript lower target")
            for edge, position, target in (("Activated", 20, 6799), ("Deactivated", 5, 3200)):
                start = serial.count()
                peer.call(peer.edge, session, edge)
                ui.wait(
                    lambda position=position: query(endpoint, "time-pos") == position,
                    f"{edge} seeks real mpv",
                )
                ui.wait(
                    lambda start=start, target=target: serial.has_codes(start, {"L0": target}),
                    f"{edge} sends exact Serial target",
                )
            ui.screenshot().save(output / "desktop.png")
            ui.click(x + 580, y + 16)
            ui.wait(lambda: app.poll() is not None, "normal Wayland shutdown")
            assert app.returncode == 0
            assert peer.next_event("disconnect")[0] not in peer.sessions.values()
        print("PASS native Wayland mpv and Funscript through exact Serial TCode")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--weston", default="weston")
    parser.add_argument("--timeout", type=float, default=45)
    exercise(parser.parse_args())
