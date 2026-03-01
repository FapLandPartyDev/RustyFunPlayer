# Independent MPV arguments and OFS URI shortcut review

Both native setting shortcuts pass on the scoped developer executable
`0d419b2c3c89d98f0e24fccf492bf789d6fa9b5f1289e097aa89487679668bcc`.
The native launcher is
`cfc798248aebf943eb69028ac379537072a7edc1b4a626dd7d6a611d12a1eccf`.
I rebuilt the six listed source files from `231bc0e0a326dc1d1c7c1b94803a4882fd32a37f`
and the sealed patch inside this archive, then checked every listed source
and runtime hash.

## Public v1.32.1 contracts

- `MpvMediaSource.cs:351` registers the string action
  `MPV::Arguments::Set` with the label “Arguments.” Its setter writes
  to the same property used for the player arguments when starting a
  process (`MpvMediaSource.cs:91–99`) and saved configuration
  (`MpvMediaSource.cs:249–267`). The native action updates the existing
  GPUI arguments field. The connection code reads that field for its launch
  snapshot and persistence reads it on exit. The action sends no command
  to the running player.
- `OfsMediaSource.cs:234–238` registers the string action `OFS::Uri::Set`
  with label “Uri” and description “ofs websocket uri,” changing the
  preference only when the input parses as absolute. The native registry
  uses the same action names, value types and labels. Its editor metadata
  uses the original OFS description. The native endpoint setter applies the
  existing WebSocket constraints and updates the scheme, domain, port,
  path and saved endpoint together after validation.
- OFS snapshots the requested address before connecting. The completion
  applies stored address bookkeeping only while the preferred address still
  equals that snapshot, with the existing source owner generation check.
  This keeps a late successful connection on its original peer while
  preserving an intervening preference for the next attempt. The native
  URI parser supports the existing ws/wss transport, default path and
  custom paths and queries. The original generic .NET absolute URI parser
  has a wider grammar. Port 0 remains syntactically representable under
  the shared native u16 port rule.

## MPV native workflow

Xvfb at 96 DPI with Openbox, native GPUI, external real mpv 0.42.0 over
an owned Unix socket, a real kernel PTY and the issued Serial shortcut
frames. I authored two local aural-silence WAV files and their Funscripts
to provide exact timing witness without physical motion.

- A typed shortcut sets an arguments string with leading/trailing spaces,
  tabs, doubled interior spaces, and the quoted Unicode media path
  `Après  deux espaces 日本語.wav`.
- A subsequent speed action in the same group reaches the original peer
  at 1.125. The initial process and source stay connected on the original
  media and the native launch witness remains absent.
- A typed Disconnect leaves the external process running. Once the
  fixture ends that process, another Connect on the same desktop uses
  Auto-start to launch the real player. The owned launcher witnesses
  exactly the two application-supplied native flags and seven edited
  arguments, including a single full Unicode path. The media and pause
  state match over IPC.
- The original, edited original, newly launched, and reopened app states
  all emit L0 3200 at 5 s and 6799 at 20 s through the kernel PTY. Normal
  app exits preserve the exact arguments text. The second app attaches to
  the existing launched peer without a second process launch.

The timed capture passes the pinned independent EroScripts SR6 emulator
with 10,794 Serial commands and six axes reaching exact targets.

## OFS pending endpoint edit

I used an independent 96-DPI native session with two fixture-only
WebSocket peers at ephemeral private IPv4 loopback ports. They emit OFS
JSON events and distinct Funscripts, leaving the standard OFS port for
the maintained genuine OpenFunscripter test.

- The first connection reaches the old peer and is held before its HTTP
  Upgrade response. An actual Serial gesture changes the displayed port
  while the old peer is held and before either has connected. The string
  uses exterior whitespace and upper-case WS. Invalid values follow it
  in the action group: out-of-range numeric port 65536, user information,
  fragment and missing scheme.
- After release, the original connection completes and its exact L0
  3200/6799 reaches the PTY. The second peer remains untouched until a
  typed Disconnect and Connect. The new peer then emits L0 3800/6199.
- The old request is exactly `GET /old/ofs?a=1 HTTP/1.1`. The new request
  is exactly `GET /proxy/v2/ofs?test=ok%20value HTTP/1.1`. The application
  closes normally and saves the new normalized URI with proxy path and
  encoded query intact.

The timed capture passes independent SR6 replay with 4,956 Serial
commands and six axes reaching exact targets.

## Scope and retained diagnostics

The two initial attempts are retained. X455 failed before app launch
because the test omitted the window-manager waiter timeout argument.
X457 reached the pending OFS edit, then the fixture's frame helper
collided with the OFS script event's own name field. X456 and X458 contain
the complete independent native application workflows after those test
fixes.

The checked-in original version is the source of the shortcut contract.
This review used restored profiles, actual native Serial binding
dispatch, native port controls and runtime state. Shortcut editor
metadata was compared in source. No paired native Windows window
comparison, packaged NixOS, physical output or full release acceptance
was performed in this review. The project's unchanged-editor OFS run
is a separate maintained receipt. Production files were read only.
