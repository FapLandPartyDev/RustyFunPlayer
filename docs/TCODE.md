# TCode v0.4

RustyFunPlayer supports the [TCode v0.4 specification](https://github.com/multiaxis/TCode-Specification) on the Serial, UDP, TCP and WebSocket outputs. The Pipe output cannot read device replies, so it stays on v0.3 commands.

## Smooth moves

PolledUpdate sends one interval move per script segment. With **Cubic moves (TCode 0.4)** on Serial, or **Smooth moves (TCode 0.4)** on a network output, the output sends `D1` after connecting and waits up to 400 ms for `TCode v0.4`. A device that replies with an older version, or stays silent, gets plain interval moves.

The two v0.4 move shapes have different requirements:

- **Gradient** (`L06499I1000G75`) starts at the device's current velocity and arrives at the `G` velocity. Serial knows when a frame reaches the device, so it can bound that velocity and check that every possible curve stays inside the axis range and speed limit. Serial uses gradients for PCHIP and Makima interpolation and falls back to a linear move when no safe gradient exists.
- **Ease** (`<`, `>`, `<>`) starts or ends at zero speed and never leaves the span between the current position and the target. It is safe from an unknown position, so UDP, TCP and WebSocket use it. A segment eases in when it starts at a script reversal, hold or endpoint, and eases out when it ends at one, following the spec's rule for `G0`. Homing moves ease at both ends. Speed limits account for the eased peak speed: 1.5 times the average for `<>`, twice for `<` or `>`.

Linear and Step interpolation keep linear moves.

## Pausing

**Stop device on pause (DSTOP)** sends `DSTOP` when playback pauses or stops, when the option is turned on while paused, and when the output disconnects, including through **Stop**. `DSTOP` freezes every axis at once and silences vibration channels. A `DSTOP` that cannot be sent is sent again on the next update. Firmware answers `STOP`; without that answer, as when a UDP datagram is lost, `DSTOP` is sent up to three times, 100 ms apart, and motion waits meanwhile so a resend never cuts a move short. As they close, network outputs wait for that answer the same way; Serial writes one `DSTOP`, which its connection delivers in order. Until playback resumes, both update modes send only homing moves, so neither a repeated value, a seek nor a motion provider restarts the device, and vibration channels stay silent. With the option on, a motion provider therefore moves the device only while media plays. Serial then plans its next PolledUpdate move from the frozen position, and a vibration channel's from an unknown one. On resume, FixedUpdate sends every axis again, since the device no longer holds the values sent before the stop.

## Device information and saved ranges

Each Serial and network output panel shows the device's name and TCode version and has three buttons:

- **Identify** sends `D1`, `D0` and `D2` and lists the saved range preferences.
- **Use device ranges** applies those preferences to the output's axis ranges.
- **Save ranges to device** sends `$L0-0000-9999` for each axis, then `D2` to confirm.

Tempest firmware keeps one reply buffer and each command replaces the previous reply, so these commands go out one at a time: each waits for its reply, or 500 ms. The first command after connecting starts with an empty line. The SR6 example sketch leaves an unterminated `R2750` in its parser at boot, which would otherwise swallow that command.

## Settings

The keys belong to `serial`, `serial_instances`, `udp`, `tcp`, `websocket`, `pipe` and `network_instances` in `settings.json`, so `programs.rustyfunplayer.settings` sets them for NixOS and Home Manager:

```nix
programs.rustyfunplayer.settings = {
  serial = { update_mode = "polled"; cubic_moves = true; stop_on_pause = true; };
  udp = { update_mode = "polled"; cubic_moves = true; stop_on_pause = true; };
};
```

Both keys default to `false`.

## Testing

[`rfp-sr6-emu`](../crates/rfp-sr6-emu/README.md) runs a faithful port of the Tempest TCode v0.4.5 firmware and SR6 kinematics in real time over a PTY, TCP, UDP, WebSocket or Unix socket. With `--funlink NAME` it announces its network transports on the local network through [Funlink](FUNLINK.md#local-network), like a TCode device with Wi-Fi. Its report counts every command class and checks ranges, speed limits and kinematics. [`smoke_tcode_v04_x11.py`](../tools/gui/smoke_tcode_v04_x11.py) drives real mpv and the desktop into four emulators: negotiated Serial gradients, negotiated UDP eases, unnegotiated TCP, FixedUpdate WebSocket, two pauses and the device buttons through MCP.

[`smoke_tcode_v04_paths_x11.py`](../tools/gui/smoke_tcode_v04_paths_x11.py) covers the remaining paths on six emulators in the modern interface. It plays three axes, with L0 on Makima, and uses negotiated TCP and WebSocket eases, Serial, UDP and Pipe FixedUpdate and Stop device on pause turned on while paused. It also presses every Identify button, then Stop and Resume. [`smoke_tcode_v04_stopped_x11.py`](../tools/gui/smoke_tcode_v04_stopped_x11.py) checks that a stopped device still homes L0 but receives no V0 until playback resumes.

```sh
cargo build --release -p rfp-ui -p rfp-sr6-emu
for test in smoke_tcode_v04_x11 smoke_tcode_v04_paths_x11 smoke_tcode_v04_stopped_x11; do
  xvfb-run -a -s '-screen 0 1600x2400x24' python3 tools/gui/$test.py \
    --binary target/release/rustyfunplayer --emulator target/release/rfp-sr6-emu --output /tmp/$test
done
```

TCode over Bluetooth LE, from the spec's companion document, is not implemented.
