# Independent managed Axis::Value::Set review

The corrected native .NET 10.0.15 helper
`6fbd13d2aa919fae74856820e6dc6ead522d7495c76275020e071358327491a0`
passes the scoped three-argument assignment review. The developer GPUI
ELF is `0d419b2c3c89d98f0e24fccf492bf789d6fa9b5f1289e097aa89487679668bcc`
under launcher `cfc798248aebf943eb69028ac379537072a7edc1b4a626dd7d6a611d12a1eccf`.
Both helper source manifests and runtime hashes were checked. The
successor source and fixture closure was reconstructed from the sealed
patch and its Git base.

## Original contract and predecessor failure

Public v1.32.1 `Plugin/PluginBase.cs:49–70` exposes both three-argument
call forms and forwards the direct-invocation flag.
`Shortcut/IShortcutActionRunner.cs:45–55,84–111` serializes both default
forms through the shortcut queue. The synchronous caller waits for
that action and the asynchronous caller receives the pending value task.
`ScriptViewModel.cs:1607–1611` registers the three typed fields and
schedules a timed axis transition.

On helper `e6862c30d80adb44af3feeab2be50069ba7fe4a72fd0b9840fca8361e9a8bb1b`,
the independent dual-socket fixture held the first asynchronous
transition at the owner and queued a second. It entered a later default
synchronous call before releasing the first acknowledgement. After
the first received a controlled rejection, the later synchronous value
0.55 arrived before the already queued asynchronous value 0.77. The
two transitions address the same axis, so this changes final motion.
The strict original-order comparator failed. The first helper did pass
the pure asynchronous FIFO case and the separate native integration.

## Corrected helper ordering and shutdown

The same held-acknowledgement scenario passes on the corrected helper.
The remote owner observes 0.77 and then 0.55 after rejecting the first
command. Managed logging confirms that the first await receives the
intended error and the second completes normally. Exact binary64
`-0.0` in duration reaches the application as
`9223372036854775808`. Supplying an incompatible generic type completes
without sending another transition.

A second independent helper scenario holds a real application reply
while requesting plugin stop. The stop remains pending. After that
reply arrives, the fixture's owned `OnDispose` hook submits a final
default asynchronous transition and discards its value task. Stop
continues to wait for the native owner to acknowledge this cleanup
transition before returning success. Runtime shutdown returns normally.
The raw traces retain monotonically numbered requests, timing, and
managed logs from both tests.

## Corrected native mpv and Serial workflow

The X466 GPUI run loaded the authored C# fixture, connected a real mpv
over a private Unix socket, read the adjacent Funscript and emitted
real kernel PTY frames. A genuine TCode input gesture triggered the
managed action. Rust rejected an infinite duration, and the two
subsequent valid awaiting calls completed. Their acknowledgements
arrived about 76 ms after the gesture while the motion was still
transitioning. Five seconds later, the actual serial stream reached
the original script L0 at 6799, the clamped L1 at 7999, and the
clamped L2 at 2000. MPV retained its session and media. Closing the
desktop then disposed the managed plugin and closed the serial port.
The pinned independent SR6 emulator replayed 4,326 timed commands
and all six axes reached their exact targets.

## Review scope

These are native developer-build and private transport checks of the
awaited three-argument setter. The additional kernel PTY and emulator
evidence uses no physical hardware. Installed NixOS, arbitrary WPF
plugin UI and the remaining unchanged external GggRhythmBridge
workflows retain their separate release gates. Production files and
Git stayed read-only for this review.
