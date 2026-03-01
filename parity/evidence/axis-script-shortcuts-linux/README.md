# Independent targeted script action review

Scoped PASS for the frozen Linux executable
`bb015d70a8a2c7acc52c179e73de0ebd3d9052987b1a340b989abf8623e0d9ca`.

The public MIT action registration at `ScriptViewModel.cs` lines 1705–1711
uses the same action names and a nullable DeviceAxis target. The original
routes each action through its manual Clear or Reload path. The Rust actions
share the corresponding manual operations, carry the configured axis into
the playback owner or repository rediscovery, and leave the selected tab
untouched. The engine refuses to overwrite or clear a loaded locked script.

The earlier X178 run exposed a fixture ordering race. It pressed Serial Clear
and immediately sought independently through mpv before the asynchronous Clear
was observed. Both axes reached the upper plateau. The corrected maintained
fixture sends Clear and Seek through the same ordered action sequence. Native
X178 reruns passed twice on the unchanged frozen executable. The original
failure and its raw capture remain in the evidence.

A separate native X180 test kept an unlocked L2 selected throughout. Null and
absent targets were inert for both actions, a locked L0 kept its original
script, and explicit L1 Clear preserved independent L0 and L2 motion. Editing
the L1 and L2 sidecars then reloading L1 activated only the new L1 data. A later
explicit L2 Reload activated the changed L2 file. Real paused mpv, a kernel
Serial PTY and the native Settings persistence path were used. The independent
SR6 replay accepted every one of the 1,668 commands from this extended run and
completed at exact targets. Raw and JSONL traces matched byte for byte, with
complete ordered six-axis frames and positions inside configured bounds.

A separate unchanged C# source was run against both the previous integrated
port and the reviewed build. Numeric actions with these names retained the
managed callbacks and exact IEEE negative-zero and 0.5 bit patterns. Both
completed the original action sequence and persisted its values after exit.

Code inspection confirmed that Clear advances only the targeted axis revision
before queuing. A previously started Reload must still match that revision
before assigning a script, and media invalidation cancels the discovery
token and advances every axis revision. The asynchronous tests covered local
sidecars and no-op rules. Delayed remote repositories, fresh Windows visual
comparison, native installed NixOS for this new revision, physical hardware
and full port parity remain outside this verdict.

The integrated build passed the corrected ordered action test.
[Integrated results](integrated-tests.txt) · [Executable digest](integrated-app.sha256) · [Independent traces and fixtures](independent.tar.gz)
