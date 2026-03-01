# Live SR6 emulator with Tempest TCode v0.4

`rfp-sr6-emu` runs a Rust port of the MIT Tempest TCode firmware at revision
`762a469ed0e5eed25d56c5ec5cb269c4ddeae8b1` (v0.4.5). The port covers
`src/TCode.cpp`, `src/Axis.cpp` and the SR6 path of
`examples/SR6_ESP32/SR6_ESP32.ino` (`BLUETOOTH` false). It keeps the ESP32
integer widths, the Q16.16 arithmetic and its truncation, the 47-character
command buffer, and the 63-byte reply buffer that each reply overwrites.
Preferences-style `$` saves, D2 dumps, timeout deceleration, live mode, the
sketch's vibration timeout and the float/double kinematics, NaN cases
included, are ported as well.

The emulator calls `setup()` once, then calls `loop()` in real time at about
4 kHz and whenever input arrives. `millis()` follows a monotonic clock, latched
once per loop. If the host falls behind, the emulator replays one `loop()` for
each missed millisecond, so every millisecond has a sample of L0, L1, L2, R0,
R1 and R2. The `D1` reply is `TCode v0.4`, unlike the osr-emu harness in
`tools/emulator`, which answers `TCode v0.3`.

```sh
cargo run -p rfp-sr6-emu -- --pty /tmp/rfp-sr6/tty --tcp 127.0.0.1:8000 --udp 127.0.0.1:8000 \
  --ws 127.0.0.1:8080 --unix /tmp/rfp-sr6/pipe.sock \
  --wire /tmp/rfp-sr6/wire.jsonl --samples /tmp/rfp-sr6/samples.csv --report /tmp/rfp-sr6/report.json
cargo test -p rfp-sr6-emu
```

`tests/transports.rs` starts the binary once for each transport and runs the
same scenario on each. The scenario covers device and save commands, every
motion style, a mid-move `DSTOP` and multi-axis lines. The tests check the
replies, the sample trajectories, the wire log and the report. They also
cover grammar edge cases, `--flush-boot-line`, `--prefs` and `--initial`.

Fed the same timed command scripts, the port matched a host build of the
unmodified C++ sources exactly. The comparison covered each millisecond's
positions, velocities and servo duties, and every reply. The one exception
is the 64-bit `long` difference described at the end.

## Transports

On start the emulator prints one JSON line on stdout. The line holds the
`ready` event, the boot banner and the bound endpoints. Port `0` selects a
free port.

- `--pty LINK` creates a raw pseudo-terminal at symlink LINK. Use LINK as the
  serial port path in the app. Leave DTR and RTS unset, because a PTY may
  reject modem-line requests. The emulator keeps the slave open and clears
  `TIOCEXCL` once per second, so the app can reconnect.
- `--tcp HOST:PORT` and `--ws HOST:PORT` accept connections from the app,
  which acts as the client. The WebSocket server follows RFC 6455. It accepts
  masked or unmasked text and binary frames and fragmented messages, answers
  pings and echoes close frames. Replies go out as one text frame per line.
- `--udp HOST:PORT` receives datagrams. Replies go back to the sender's
  address, one datagram per line. The app reads its connected UDP socket.
- `--unix PATH` serves the app's Pipe output. PATH is an absolute path, or
  `$TMPDIR/CoreFxPipe_NAME`. The app shuts the read half of its socket, so the
  emulator drops replies to it. It counts them in `dropped_tx_bytes` and
  `unrouted_reply_bytes`.

All transports feed one firmware `Serial` buffer, as one UART would.
Firmware output goes to the source whose byte the firmware read last. If
transports interleave partial lines, the bytes mix in that buffer. `--baud N`
paces PTY input as an N-baud 8N1 UART would, which reproduces the timing
races of real serial input. The boot banner is never sent to a peer. It
appears only in the `ready` line and in the report.

## Funlink on the local network

`--funlink NAME` announces the TCP, UDP and WebSocket transports as a TCode
device with Wi-Fi would, through the [Funlink](../../docs/FUNLINK.md#local-network)
beacon and DNS-SD, as `tcode-tcp`, `tcode-udp` and `tcode-ws` services with
the host `0.0.0.0`. RustyFunPlayer, with **Settings > Funlink > Find apps and
devices on the local network** on, then offers to connect it. Bind the
transports to `0.0.0.0` so other machines reach them:

```sh
cargo run -p rfp-sr6-emu -- --udp 0.0.0.0:8000 --tcp 0.0.0.0:8001 --funlink "SR6 emulator" \
  --wire /tmp/rfp-sr6/wire.jsonl --report /tmp/rfp-sr6/report.json
```

- It sends a beacon `announce` every 5 seconds to `239.255.37.20` and the
  broadcast address, and answers a `query` directly to its source.
- It announces its DNS-SD records (PTR, SRV, TXT and A) at start and a second
  later, and answers queries for `_funlink._udp.local`; a query from another
  port than the DNS-SD port gets its answer directly.
- On SIGINT, SIGTERM or the end of `--duration` it says goodbye on both
  transports, and also directly to the hubs that queried in the last 15
  seconds.
- `--funlink-id ID` sets the announced ID (default `rfp-sr6-emu`).
  `--funlink-port PORT` sets the beacon port (default `$FUNLINK_LAN_PORT`,
  else 37420), and `--funlink-mdns-port PORT` the DNS-SD port (default 5353),
  for tests.

On the same machine, the app hears the emulator from `127.0.0.1` when
multicast reaches loopback; otherwise enter `127.0.0.1` under **Also ask
these addresses**. `tests/funlink.rs` runs the emulator on free ports, has
RustyFunPlayer's hub ask its beacon port at `127.0.0.1`, checks the replaced
hosts and ports, plays on it through the real UDP and TCP outputs, and checks
the wire log, the report and the goodbye. It also reads the emulator's DNS-SD
records with the hub.

## Instrumentation

`--wire` writes one JSON object per received line:
`{"time": s, "ms": n, "transport", "peer", "data": "line\n"}`. The `time` and
`data` fields match the capture format of `tools/emulator/tempest/verify.py`.

`--samples` writes CSV columns in this order:

1. `ms`.
2. A position and a `_vel` velocity for each axis.
3. The pulse in µs for each servo: `lower_left`, `upper_left`,
   `lower_right`, `upper_right`, `left_pitch`, `right_pitch`, `twist` and
   `valve`.

Velocity is `getVelocity()` in position units per 100 ms, the same unit as
`S` and `G`. Each sample is taken after the first `loop()` of its
millisecond, so input that arrives later in millisecond t first shows at
t + 1.

The emulator writes `--report` at SIGINT, at SIGTERM or when `--duration`
ends. The report holds:

- `commands`: counts for `short`, `interval`, `speed`, `ease_in`, `ease_out`,
  `ease_both`, `gradient`, `D0`, `D1`, `D2`, `DSTOP`, `save` and `malformed`.
  A strict grammar based on the specification sets these counts,
  independent of the firmware parser.
- `timing`, `channels` and `malformed_examples`.
- `warnings`: input that the firmware handles differently from the
  specification: `lowercase_device_command_ignored`,
  `zero_parameter_treated_as_short`, `modifier_without_interval_or_speed`,
  `ease_ignored_by_gradient`, `magnitude_truncated`,
  `token_truncated_by_firmware`, `parameter_overflow`,
  `save_minimum_above_maximum` and `unregistered_channel`.
- `first_command_ms`, `last_command_ms`, `lines`, `empty_lines`, `replies`,
  `unrouted_reply_bytes` and `dstop: {replies, freezes}`. A freeze is a
  `DSTOP` that arrives while an axis is moving.
- `axes`: `min`, `max` and `max_abs_velocity` for each axis.
- `kinematics`: loops and calls where an arccosine argument in `SetMainServo`
  or `SetPitchServo` fell outside [-1, 1], non-finite results, and loops
  where a servo pulse fell outside 500–2500 µs or its duty overflowed.
- `limits`: the bounds set by `--minimum`, `--maximum` (0–10,000, as
  `AXIS=V` or for all axes) and `--max-velocity`, with counts of samples
  that broke them.
- `loop`: `iterations`, `mean_hz`, `max_gap_us`, `samples` and `catch_up_ms`.
- `vibe_timeout_splices` and the byte counters of each transport.

`--initial` sets six start positions after `setup()`. `--prefs FILE`
persists `$` saves across runs. `--flush-boot-line` is described with the
firmware behavior below.

## Firmware behavior seen through the emulator

- `setup()` sends `"R2750"` without a terminator, before the axes are
  registered. The first line received joins it: `D1` becomes `R2750D1`. As a
  result, R2 moves to 7500 over 100 ms and the first `D1` gets no reply. The
  app's 400 ms `D1` probe on a fresh connection therefore fails the first
  time. `--flush-boot-line` terminates that boot command, which real firmware
  does not do.
- `D0` answers `OSR2 ESP32 Beta1` in SR6 mode, because the sketch's
  `OSR2_MODE` test for `DEVICE_NAME` is inverted.
- `D2` sends one `<channel> <min> <max> <name>` line for each registered
  channel, in this order: L0–L2, R0–R2, V0, V1, A0 and A1. The lines are
  pulled one at a time as the sketch drains its output.
- `$TX-min-max` stores the Preferences keys `tXl` and `tXu` and answers with
  that axis's D2 line. Saves never limit motion.
- Device commands use `strcmp`, so the firmware ignores lower-case `d1` and
  `dstop`. Each response replaces any unread earlier one, so `D0 D1` on one
  line answers only `TCode v0.4`.
- `DSTOP` freezes the axes but leaves their command buffers alone. In
  `L05000I300 DSTOP`, the L0 move still runs at the newline.
- `I0` and `S0` become short commands, which can start live mode.
- The firmware skips a short command that arrives less than 5 ms after the
  previous one. The skipped command stays buffered, and it runs at the next
  line end, including the vibration timeout's own line.
- `<` reaches twice the mean velocity at the end of the move and then stops
  dead. Only `G` moves and live mode decelerate after a move ends.
- `G` arrives at the requested velocity and can overshoot the target before
  arriving. It then rebounds to the target by a cubic that lasts at most 1 s.
  The specification says "approximately two seconds".
- The sketch's vibration timeout feeds `V00I500\n` into the same parser
  roughly every 2.5 s. With UART pacing (`--baud 115200`), this can split a
  serial line that is still arriving, or run the line's earlier tokens early.
  `vibe_timeout_splices` counts the loops where that happened.
- In the twist and valve block, a local `valveCmd` hides the global one and
  is read before it is set. The port models that unset value as 0, which
  gives the valve servo 2000 µs.
- Some extreme combinations of L1, L2, R1 and R2 push the `SetPitchServo`
  arccosine argument past 1, for example L1=0, R2=0, L2=5000 and R1=0. The
  NaN angle converts to the minimum `int`, as x86-64 `cvttsd2si` does.
  `constrain` then clamps the pitch servo to its limit, with the sum
  evaluated as if it did not overflow, as the compiled firmware behaves.
- With every axis at an extreme, the main servo pulses go past ±1000 µs.

The emulator does not reproduce the ESP32 hardware exactly. It assumes
x86-64 behavior for NaN-to-integer conversion, which the ESP32 FPU may handle
differently. The ESP32 `strtol` caps an `I`, `S` or `G` value above
2³¹−1, and the port does the same. A host build of the C++ sources, with its
64-bit `long`, passes such values on instead. The grammar flags them as
`parameter_overflow`. ESP32 timing and physical servos require hardware
tests.
