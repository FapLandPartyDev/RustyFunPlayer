#!/usr/bin/env python3
"""Exercise the actual native helper from an independent framed TCP peer."""

import contextlib
import hashlib
import json
import os
import secrets
import select
import socket
import struct
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
ASSEMBLY = os.environ.get(
    "RFP_PLUGIN_HOST_DLL", ROOT / "native/plugin-host/bin/Release/net10.0/Rfp.PluginHost.dll"
)


def start_process():
    return subprocess.Popen(
        [
            os.environ.get("RFP_DOTNET", "dotnet"),
            "--fx-version",
            "10.0.15",
            "--roll-forward",
            "LatestPatch",
            str(ASSEMBLY),
        ],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )


def receive_exact(peer, length):
    result = bytearray()
    while len(result) < length:
        fragment = peer.recv(length - len(result))
        if not fragment:
            raise EOFError("helper closed a partial frame")
        result.extend(fragment)
    return bytes(result)


def receive(peer):
    length = struct.unpack("<I", receive_exact(peer, 4))[0]
    if not 0 < length <= 16 * 1024 * 1024:
        raise ValueError("invalid helper response length")
    return json.loads(receive_exact(peer, length))


def send(peer, value):
    data = json.dumps(value, ensure_ascii=False).encode()
    # Force header and UTF-8 boundaries through independent one-byte writes.
    for byte in struct.pack("<I", len(data)) + data:
        peer.sendall(bytes([byte]))


def lifecycle_request(peer, request_id, method, params):
    send(peer, {"kind": "request", "id": request_id, "method": method, "params": params})
    if method != "plugin.load":
        return receive(peer)
    previous = peer.gettimeout()
    try:
        peer.settimeout(30)
        return receive(peer)
    finally:
        peer.settimeout(previous)


@contextlib.contextmanager
def helper(application=None):
    token = secrets.token_bytes(32)
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        listener.listen(1)
        listener.settimeout(30)
        process = start_process()
        try:
            configuration = {"port": listener.getsockname()[1], "token": token.hex()}
            if application is not None:
                configuration.update(application=application, axisAccess=True)
            process.stdin.write(json.dumps(configuration).encode() + b"\n")
            process.stdin.close()
            process.stdin = None
            peer, _ = listener.accept()
            with peer:
                peer.settimeout(10)
                if receive_exact(peer, 32) != token:
                    raise ValueError("helper authentication failed")
                yield peer, process
        finally:
            if process.poll() is None:
                process.kill()
            process.communicate(timeout=10)


def check_bootstrap():
    for payload, error in (
        (b"x" * 1025 + b"\n", b"exceeds size limit"),
        (b"\xff\n", b"DecoderFallbackException"),
    ):
        process = start_process()
        try:
            stdout, stderr = process.communicate(payload, timeout=10)
            assert process.returncode != 0 and error in stderr, (stdout, stderr)
        finally:
            if process.poll() is None:
                process.kill()
            process.communicate(timeout=10)

    process = start_process()
    try:
        # Keep stdin open: communicate() would close it and mask a broken
        # bootstrap deadline behind the ordinary EOF error path.
        process.stdin.write(b"{")
        process.stdin.flush()
        status = process.wait(timeout=40)
        stdout, stderr = process.communicate(timeout=10)
        assert status != 0 and b"TaskCanceledException" in stderr, (stdout, stderr)
    finally:
        if process.poll() is None:
            process.kill()
        process.communicate(timeout=10)


def check_plugin_inspection(peer):
    def request(path):
        send(peer, {"kind": "request", "id": 7, "method": "plugin.inspect", "params": {"path": path}})
        return receive(peer)

    with tempfile.TemporaryDirectory(prefix="rfp-plugin-inspect-") as temporary:
        plugin = Path(temporary) / "Metadata.cs"
        view = plugin.with_suffix(".xaml")
        view.write_text("view discovery fixture", encoding="utf-8")
        source = (
            "#:plugin\r\n"
            "#:name プラグイン\r\n"
            "#:author Author\r\n"
            "#:version 1.2.3\r\n"
            "#:description Description\r\n"
            "#:url https://example.invalid\r\n"
            "#:reference System.Net.Http\r\n"
            "#:reference dll path/companion.dll\r\n"
            "class Preview {}\r\n"
            "#:author Not part of the header"
        )
        for encoding in ("utf-8-sig", "utf-16", "utf-32"):
            plugin.write_text(source, encoding=encoding)
            assert request(str(plugin)) == {
                "kind": "result",
                "id": 7,
                "value": {
                    "name": "プラグイン",
                    "version": "1.2.3",
                    "author": "Author",
                    "description": "Description",
                    "url": "https://example.invalid",
                    "references": ["System.Net.Http", "dll path/companion.dll"],
                    "viewPath": str(view),
                },
            }
        plugin.write_text("class Legacy {}\n#:plugin", encoding="utf-8")
        assert request(str(plugin)) == {"kind": "result", "id": 7, "value": None}
        mixed_case = plugin.with_name("Companion.CS")
        mixed_view = plugin.with_name("COMPANION.XAML")
        mixed_case.write_text("#:plugin\nclass Companion {}", encoding="utf-8")
        mixed_view.write_text("case-insensitive companion fixture", encoding="utf-8")
        assert Path(request(str(mixed_case))["value"]["viewPath"]).samefile(mixed_view)
        assert request(123)["code"] == -32602
        assert request(str(plugin.with_name("Missing.cs")))["code"] == -32001


def check_headless_lifecycle():
    def request(peer, method, params=None):
        return lifecycle_request(peer, 9, method, params)

    def invoke(peer, method, expected, params=None):
        response = request(peer, method, params)
        assert response == {"kind": "result", "id": 9, "value": expected}, response

    with tempfile.TemporaryDirectory(prefix="rfp-plugin-lifecycle-") as temporary:
        plugin = Path(temporary) / "Lifecycle.cs"
        plugin.write_text(
            """
#:plugin
#:reference System.Net.WebSockets.Client
public class Lifecycle : PluginBase
{
    private static readonly Logger Log = LogManager.GetCurrentClassLogger();
    private int _workers;
    private sealed class Nested { public Nested() { } }
    [JsonProperty] public int Value { get; set; } = 42;
    protected override void OnInitialize() => Log.Info("fixture initialize");
    protected override void OnLaunch()
    {
        _ = new Nested();
        Log.Info("fixture launch {0}", Value);
        StartThread(token =>
        {
            token.WaitHandle.WaitOne();
            Interlocked.Increment(ref _workers);
        });
        StartTask(async token =>
        {
            try { await Task.Delay(Timeout.Infinite, token); }
            finally { Interlocked.Increment(ref _workers); }
        });
    }
    protected override void OnInitialActivate() => Log.Info("fixture first activation");
    protected override void OnActivate() => Log.Info("fixture activation");
    protected override void OnDeactivate() => Log.Info("fixture deactivation");
    protected override void OnClose()
    {
        if (CancellationToken.IsCancellationRequested) throw new Exception("cancelled too early");
        Value += 3;
        Log.Info("fixture close");
    }
    protected override void OnDispose()
    {
        if (_workers != 2 || !CancellationToken.IsCancellationRequested)
            throw new Exception("workers were not joined");
        Log.Info("fixture dispose");
    }
    public override void HandleSettings(JObject settings, SettingsAction action)
    {
        Log.Info("fixture settings {0}", action);
        base.HandleSettings(settings, action);
    }
}
""".lstrip(),
            encoding="utf-16",
        )
        config = plugin.with_suffix(".config.json")
        config.write_text('{"Value": 17, "Extra": true}', encoding="utf-8")

        with helper() as (peer, process):
            params = {"path": str(plugin)}
            response = request(peer, "plugin.load", params)
            assert response["kind"] == "result", response
            assert response["value"]["references"] == ["System.Net.WebSockets.Client"]
            assert request(peer, "plugin.load", params)["code"] == -32002
            invoke(peer, "plugin.activate", True)
            invoke(peer, "plugin.activate", False)
            invoke(peer, "plugin.deactivate", True)
            invoke(peer, "plugin.activate", True)
            config.write_text('{"Value": 99, "ExternallyAdded": [3, 4]}', encoding="utf-8")
            if os.name != "nt":
                config.chmod(0o600)
            invoke(peer, "plugin.stop", True)
            assert json.loads(config.read_text(encoding="utf-8")) == {"Value": 20, "ExternallyAdded": [3, 4]}
            if os.name != "nt":
                assert config.stat().st_mode & 0o777 == 0o600
            invoke(peer, "plugin.stop", False)
            # Like the original, damaged settings load as empty and are
            # replaced by the values the plugin saves.
            config.write_text("malformed", encoding="utf-8")
            assert request(peer, "plugin.load", params)["kind"] == "result"
            invoke(peer, "plugin.stop", True)
            assert json.loads(config.read_text(encoding="utf-8")) == {"Value": 45}

            view = plugin.with_suffix(".xaml")
            view.write_text("view fixture", encoding="utf-8")
            response = request(peer, "plugin.load", params)
            assert response["code"] == -32002 and "GPUI plugin view bridge" in response["message"]
            view.unlink()

            failure = plugin.with_name("Failure.cs")
            failure.write_text(
                "#:plugin\npublic class Failure : PluginBase {"
                " private static readonly Logger Log = LogManager.GetCurrentClassLogger();"
                " protected override void OnInitialize() => StartThread(token => token.WaitHandle.WaitOne());"
                ' protected override void OnLaunch() => throw new Exception("cannot launch");'
                ' protected override void OnDispose() => Log.Info("fixture failed launch disposed"); }',
                encoding="utf-8",
            )
            response = request(peer, "plugin.load", {"path": str(failure)})
            assert response["code"] == -32002 and response["message"] == "cannot launch"
            invoke(peer, "plugin.stop", False)
            invoke(peer, "runtime.shutdown", True)
            stdout, stderr = process.communicate(timeout=10)
            assert process.returncode == 0, (stdout, stderr)
            events = [
                line.strip() for line in stderr.decode().splitlines() if line.startswith("Info fixture")
            ]
            assert events == [
                "Info fixture initialize",
                "Info fixture settings Loading",
                "Info fixture launch 17",
                "Info fixture first activation",
                "Info fixture activation",
                "Info fixture deactivation",
                "Info fixture activation",
                "Info fixture deactivation",
                "Info fixture close",
                "Info fixture settings Saving",
                "Info fixture dispose",
                "Info fixture initialize",
                "Info fixture settings Loading",
                "Info fixture launch 42",
                "Info fixture close",
                "Info fixture settings Saving",
                "Info fixture dispose",
                "Info fixture failed launch disposed",
            ], events


def check_awaited_axis_transitions():
    with tempfile.TemporaryDirectory(prefix="rfp-axis-queue-") as temporary, socket.socket() as listener:
        plugin = Path(temporary) / "AxisQueue.cs"
        plugin.write_text(
            """
#:plugin
public class AxisQueue : PluginBase
{
    protected override void OnLaunch()
    {
        var axis = DeviceAxis.Parse("L1");
        var first = InvokeActionAsync("Axis::Value::Set", axis, 0.2, 0.5);
        var second = InvokeActionAsync("Axis::Value::Set", axis, 0.8, -0.0);
        if (first.IsCompleted || second.IsCompleted)
            throw new Exception("The application has not acknowledged either action");
        var submitting = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
        StartTask(token =>
        {
            submitting.SetResult();
            InvokeAction("Axis::Value::Set", axis, 0.7, 0.25);
            return Task.CompletedTask;
        });
        submitting.Task.GetAwaiter().GetResult();
        StartTask(async token =>
        {
            try { await first; }
            catch (InvalidOperationException error) when (error.Message == "fixture rejected first")
            {
                LogManager.GetCurrentClassLogger().Info("fixture first rejected");
            }
            await second;
            await InvokeActionAsync<object, double, double>("Axis::Value::Set", axis, 0.2, 1.0);
            LogManager.GetCurrentClassLogger().Info("fixture second applied");
        });
    }

    protected override void OnDispose() =>
        InvokeAction("Axis::Value::Set", DeviceAxis.Parse("L1"), 0.5, 0.0);
}
""".lstrip(),
            encoding="utf-8",
        )
        listener.bind(("127.0.0.1", 0))
        listener.listen(1)
        listener.settimeout(12)
        token = secrets.token_bytes(32)
        endpoint = {"port": listener.getsockname()[1], "token": token.hex()}

        def bits(value):
            return struct.unpack("<Q", struct.pack("<d", value))[0]

        def transition(application, target, duration):
            call = receive(application)
            assert call["kind"] == "request" and call["method"] == "axis.transition", call
            assert call["params"]["payload"] == {
                "axis": "L1",
                "targetBits": bits(target),
                "durationBits": bits(duration),
            }
            return call["id"]

        with helper(endpoint) as (peer, process):
            application, _ = listener.accept()
            with application:
                application.settimeout(10)
                assert receive_exact(application, 32) == token
                send(
                    peer,
                    {"kind": "request", "id": 1, "method": "plugin.load", "params": {"path": str(plugin)}},
                )
                catalog = receive(application)
                assert catalog["method"] == "axis.catalog", catalog
                send(
                    application,
                    {
                        "kind": "result",
                        "id": catalog["id"],
                        "value": [
                            {
                                "name": "L1",
                                "friendlyName": None,
                                "defaultValueBits": bits(0.5),
                                "funscriptNames": None,
                            }
                        ],
                    },
                )
                first = transition(application, 0.2, 0.5)
                loaded = receive(peer)
                assert loaded["kind"] == "result" and loaded["id"] == 1, loaded
                assert not select.select([application], [], [], 0.05)[0], (
                    "second action arrived before first reply"
                )
                send(
                    application,
                    {"kind": "error", "id": first, "code": -32002, "message": "fixture rejected first"},
                )
                second = transition(application, 0.8, -0.0)
                send(peer, {"kind": "request", "id": 2, "method": "plugin.stop", "params": None})
                assert not select.select([peer], [], [], 0.05)[0], "stop acknowledged a pending action"
                send(application, {"kind": "result", "id": second, "value": None})
                synchronous = transition(application, 0.7, 0.25)
                send(application, {"kind": "result", "id": synchronous, "value": None})
                cleanup = transition(application, 0.5, 0.0)
                send(application, {"kind": "result", "id": cleanup, "value": None})
                assert receive(peer) == {"kind": "result", "id": 2, "value": True}
                assert lifecycle_request(peer, 3, "runtime.shutdown", {}) == {
                    "kind": "result",
                    "id": 3,
                    "value": True,
                }
                stdout, stderr = process.communicate(timeout=10)
                assert process.returncode == 0, (stdout, stderr)
                assert b"fixture first rejected" in stderr and b"fixture second applied" in stderr, stderr
    print("Native helper: awaited axis actions retain submission order, exact bits and shutdown ownership")


def check_author_sample(path):
    source = Path(path).read_bytes()
    assert hashlib.sha256(source).hexdigest() == (
        "d64fbb73f39e15ccf883cfb9ad4ddda83dbc99d9cd0944fd7a3ee53dec272e3a"
    )
    with tempfile.TemporaryDirectory(prefix="rfp-author-plugin-") as temporary:
        plugin = Path(temporary) / "SimplePluginLifecycle.cs"
        plugin.write_bytes(source)
        config = plugin.with_suffix(".config.json")
        config.write_text('{"Value":17}', encoding="utf-8")
        with helper() as (peer, process):
            for request_id, (method, params) in enumerate(
                (
                    ("plugin.load", {"path": str(plugin)}),
                    ("plugin.activate", None),
                    ("plugin.deactivate", None),
                    ("plugin.activate", None),
                    ("runtime.shutdown", None),
                ),
                1,
            ):
                reply = lifecycle_request(peer, request_id, method, params)
                assert reply["kind"] == "result" and reply["id"] == request_id, reply
                if request_id == 1:
                    assert reply["value"]["name"] == "MyPlugin", reply
                else:
                    assert reply["value"] is True, reply
            stdout, stderr = process.communicate(timeout=10)
            assert process.returncode == 0, (stdout, stderr)
            events = [line.removeprefix("Info ").strip() for line in stderr.decode().splitlines()]
            assert events == [
                "OnInitialize",
                "HandleSettings | Loading",
                "OnLaunch",
                "OnInitialActivate",
                "Activate",
                "Deactivate",
                "Activate",
                "Deactivate",
                "OnClose",
                "HandleSettings | Saving",
                "OnDispose",
            ], events
            assert json.loads(config.read_text(encoding="utf-8"))["Value"] == 17
            print("Native helper: unchanged author sample lifecycle and settings pass")


def main():
    with helper() as (peer, process):
        send(peer, {"kind": "request", "id": 2**64 - 1, "method": "未実装🦀", "params": None})
        assert receive(peer) == {
            "kind": "error",
            "id": 2**64 - 1,
            "code": -32601,
            "message": "Unknown runtime control method",
        }
        send(peer, {"kind": "request", "id": 2, "method": "runtime.describe", "params": None})
        response = receive(peer)
        assert response["kind"] == "result" and response["id"] == 2
        version = tuple(map(int, response["value"]["frameworkVersion"].split(".")))
        assert len(version) == 3 and version[:2] == (10, 0) and version[2] >= 15
        assert response["value"]["capabilities"] == [
            "runtime-control",
            "plugin-inspection",
            "plugin-headless-lifecycle",
        ]
        check_plugin_inspection(peer)
        send(peer, {"kind": "request", "id": 3, "method": "runtime.shutdown", "params": {}})
        assert receive(peer) == {"kind": "result", "id": 3, "value": True}
        stdout, stderr = process.communicate(timeout=10)
        assert process.returncode == 0, (stdout, stderr)

    for payload, error in (
        (struct.pack("<I", 0), b"Invalid control frame length"),
        (struct.pack("<I", 16 * 1024 * 1024 + 1), b"Invalid control frame length"),
        (b"\x01\x00", b"EndOfStreamException"),
        (struct.pack("<I", 10) + b"{}", b"EndOfStreamException"),
        (struct.pack("<I", 4) + b"null", b"InvalidDataException"),
    ):
        with helper() as (peer, process):
            peer.sendall(payload)
            peer.shutdown(socket.SHUT_WR)
            stdout, stderr = process.communicate(timeout=10)
            assert process.returncode != 0 and error in stderr, (payload, stdout, stderr)

    with helper() as (peer, process):
        peer.shutdown(socket.SHUT_WR)
        stdout, stderr = process.communicate(timeout=10)
        assert process.returncode == 0, (stdout, stderr)
    check_bootstrap()
    check_headless_lifecycle()
    check_awaited_axis_transitions()
    print("Native helper: UTF-8 fragments, u64 IDs, shutdown and five malformed frames pass")
    print("Native helper: bounded strict UTF-8 bootstrap and open-stdin deadline pass")
    print("Native helper: plugin source header, UTF BOMs and companion discovery pass")
    print("Native helper: source compilation, activation, settings, worker joins and failure cleanup pass")
    if path := os.environ.get("RFP_PLUGIN_LIFECYCLE_SAMPLE"):
        check_author_sample(path)


if __name__ == "__main__":
    main()
