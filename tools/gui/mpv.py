"""Real mpv queries and a transparent wire recorder for the native GUI smoke."""

import json
import selectors
import socket
import threading
from contextlib import suppress
from time import monotonic


def execute(endpoint, command, *, timeout=2):
    with socket.socket(socket.AF_UNIX) as connection:
        connection.settimeout(timeout)
        connection.connect(str(endpoint))
        request = {"command": command, "request_id": 1}
        connection.sendall((json.dumps(request) + "\n").encode())
        with connection.makefile() as reader:
            for line in reader:
                response = json.loads(line)
                if response.get("request_id") == 1:
                    if response["error"] == "property unavailable":
                        return None
                    assert response["error"] == "success", response
                    return response.get("data")
    raise AssertionError("mpv closed the independent verification connection")


def query(endpoint, property_name):
    return execute(endpoint, ["get_property", property_name])


class WireCapture:
    """Forward one GUI connection unchanged; verification uses mpv directly."""

    def __init__(self, endpoint, upstream, *, record_timeline=False):
        self.upstream = upstream
        self.stop = threading.Event()
        self.finished = threading.Event()
        self.client_eof = threading.Event()
        self.lock = threading.Lock()
        self.received = bytearray()
        self.timeline = [] if record_timeline else None
        self.failure = None
        self.listener = socket.socket(socket.AF_UNIX)
        self.listener.bind(str(endpoint))
        self.listener.listen(1)
        self.listener.settimeout(0.2)
        self.connections = []
        self.worker = threading.Thread(target=self.run, name="mpv-wire-capture")
        self.worker.start()

    def run(self):
        try:
            while not self.stop.is_set():
                try:
                    client, _ = self.listener.accept()
                    break
                except TimeoutError:
                    continue
            else:
                return
            with client, socket.socket(socket.AF_UNIX) as upstream, selectors.DefaultSelector() as selector:
                upstream.connect(str(self.upstream))
                with self.lock:
                    self.connections = [client, upstream]
                selector.register(client, selectors.EVENT_READ, upstream)
                selector.register(upstream, selectors.EVENT_READ, client)
                while not self.stop.is_set():
                    for key, _ in selector.select(timeout=0.2):
                        data = key.fileobj.recv(4096)
                        if not data:
                            if key.fileobj is client and not self.stop.is_set():
                                self.client_eof.set()
                            return
                        from_client = key.fileobj is client
                        with self.lock:
                            if from_client:
                                self.received.extend(data)
                            if self.timeline is not None:
                                self.timeline.append((monotonic(), from_client, data))
                        key.data.sendall(data)
        except OSError as error:
            if not self.stop.is_set():
                self.failure = error
        finally:
            self.finished.set()

    def raw_bytes(self):
        with self.lock:
            return bytes(self.received)

    def frames(self):
        if self.failure:
            raise AssertionError(f"mpv wire capture failed: {self.failure}")
        with self.lock:
            return [line + b"\n" for line in bytes(self.received).split(b"\n")[:-1]]

    def verify_complete(self, expected):
        if self.stop.is_set():
            raise AssertionError("Stopped wire capture cannot certify GUI EOF")
        if not self.finished.is_set() or not self.client_eof.is_set():
            raise AssertionError("GUI IPC connection has not reached EOF")
        if self.failure:
            raise AssertionError(f"mpv wire capture failed: {self.failure}")
        if self.raw_bytes() != b"".join(expected):
            raise AssertionError("GUI emitted different, additional or unterminated original controls")

    def has_seek(self, seconds):
        expected = f'{{ "command": ["set_property", "time-pos", "{seconds:.4f}"] }}\n'.encode()
        return expected in self.frames()

    def timeline_records(self):
        with self.lock:
            assert self.timeline is not None, "Timeline recording was disabled"
            timeline = list(self.timeline)
        remaining = {True: b"", False: b""}
        for timestamp, from_client, chunk in timeline:
            *lines, remaining[from_client] = (remaining[from_client] + chunk).split(b"\n")
            for line in lines:
                yield {
                    "time": timestamp,
                    "direction": "to_mpv" if from_client else "from_mpv",
                    "data": json.loads(line),
                }

    def save_timeline(self, path):
        with path.open("w") as output:
            for record in self.timeline_records():
                output.write(json.dumps(record) + "\n")

    def close(self):
        self.stop.set()
        with self.lock:
            for connection in self.connections:
                with suppress(OSError):
                    connection.shutdown(socket.SHUT_RDWR)
        self.worker.join(timeout=5)
        self.listener.close()
        assert not self.worker.is_alive(), "mpv wire recorder did not shut down"
