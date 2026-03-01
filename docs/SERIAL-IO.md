# Native serial I/O boundaries

`BlockingSerialConnection` is the connection-owned primitive for the original
fixed-update loop. It belongs on an I/O worker. Opening it does not start output,
publish synchronization, parse gestures, or implement target lifecycle.

Its reference is System.IO.Ports **9.0.14**, shipped with MultiFunPlayer 1.32.1.
The authenticated Windows assembly has SHA256
`3c44f1d11ffbba88c3dbcc4d87002a03df52a07b185efc9c289a6c08e19b10a7`.
Native Linux comparisons use that package's Unix assembly and native library;
they do not execute the Windows assembly on Linux.

- Unix opening applies DTR explicitly. Native pin errors are tolerated only
  when setting false in the constructor. RTS is queried before it is set, and
  hardware handshaking takes precedence over manual RTS. `None` is an explicit
  virtual-port preservation extension, distinct from the original false value.
- `bytes_to_read` exposes a negative Unix query result. A fixed loop must perform
  its own `> 0` guard; `read_existing_ascii` queries again, reads exactly that
  bounded count, and decodes ASCII once. High bytes individually become `?`.
  An empty count performs no native read. This connection has no other character
  reader and therefore no internal character-buffer residue.
- Each positive partial read starts the next original `ReadExactly` read with a
  fresh timeout. A Unix zero-byte read retains the pending read's deadline.
  Finite Unix reads and writes have the original 30 ms minimum.
- One deadline covers the complete write. The Unix descriptor uses nonblocking
  syscalls after timed readiness waits: polling before a blocking syscall cannot
  enforce this deadline. A failed frame makes the connection unusable until it
  is dropped and reopened. No frame cache may be acknowledged on failure.
- The vendored binding accepts requested readiness accompanied by hangup while
  retaining ERR/NVAL precedence. Explicit nonblocking mode preserves unrelated
  descriptor flags. Both corrections and the native RTS query are checked
  against all 50 files of the original package archive.

Finite timeouts reject zero writes and values above signed 32-bit milliseconds
before opening a device. Infinite timeouts, combined RTS/XON/XOFF, buffer-size
settings, complete Windows behavior and the actual application-owned target
remain required. The earlier async split connection was test-only and has been
removed; its native PTY frame, fragmented-input and ASCII-decoding tests now
run against `BlockingSerialConnection`.

The output formatter now supports live range and enabled lookups. It samples
each provider before reading that axis's range, then performs dirty filtering
before querying enabled state. Successful writes repeat that same captured
dirty branch with live enabled lookups. Both local and external settings paths
run the unchanged original output fixtures, including changes after sampling,
changes during writes, provider failure and unacknowledged frames.

`FixedSerialSession` composes these operations into the original body. It owns
fresh dirty caches and parser state, and rejects reuse after any failed stage.
It does not own scheduling or connection status. The native PTY regression
replays 768 unchanged original trace bodies and 256 input-phase mutations.

Outgoing serial text uses live `NumberSymbols` obtained after synchronous input
observers return, followed by the original default ASCII encoding. This is
distinct from the invariant formatting API. For example, a Finnish minus sign
becomes `?` on the wire. Default .NET ASCII encoding replaces each non-ASCII
UTF-16 unit, including both halves of a valid supplementary pair. Converting
symbols to Unicode scalars before replacement changes bytes. The additional
3,276 original-source fixtures cover explicit numeric symbols, signed zero,
special values, controls and malformed UTF-16 at four output precisions.
Their explicit NumberFormatInfo settings are independent of the host locale
database; native ambient-culture acquisition remains required. The old 20
fixture files retain their previous hashes.

Input conversion is also live. `FixedSerialState::parse_input_integer` is called
for each matched button or axis token, after earlier synchronous observers have
returned. The standalone parser's stable `InputNumberFormat` policy is not used
by this session. Original-source counterexamples change a negative sign or turn
`1` into a positive-sign prefix between tokens; they also preserve retry behavior
after a conversion error. The tests supply controlled conversion boundaries for
those witnesses. Native culture acquisition and the complete ambient CLR integer
grammar are still application integration requirements.

The playback owner's `Sync` action implements the original script handler's
`ResetSync(true, axes)` and provides an awaited barrier. Complete event-aggregator
observer ordering is still required before claiming the entire original message
contract. See [the output ownership plan](SERIAL-OWNER-PLAN.md) for the remaining
connection, loop, input, cancellation and UI work.
