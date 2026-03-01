# C# shortcut, WSS, and initial Pipe execution in booted NixOS

The independent reviewer froze application source at `24c6ddb` and selected
three desktop tests in a disposable VM driver. A test-only X11 window-lifetime
fix from `4ffbeae` was applied in that driver. All 920 package inputs matched
the frozen source byte-for-byte. Tests ran as UID 1000 in booted NixOS under
QEMU. [Package and executable hashes](package-binding.json)

- The unmodified author C# shortcut reached mpv and produced exact TCode,
  including the disabled state after restart. The independent external SR6
  emulator accepted all 190,020 recorded commands.
  [Capture binding](shortcut-artifact-binding.json) · [Replay](emulator-shortcuts.log)
- Trusted WSS reached exact mpv-driven targets and verified Pong, normal Close
  and restoration of the URI. The SR6 emulator accepted all 8,238 commands.
  [Replay](emulator-websocket.log)
- Pipe delivered 278 complete frames at `L03200` and disconnected before the
  first expected post-seek assertion. The application's finite frame deadline
  expired. The fixture read only during GUI polling, and a separate AF_UNIX
  probe found that exactly 278 writes of the captured size fill the socket's
  send queue without a reader. Guest scheduler stalls may have contributed.
  The fixture now reads independently of GUI polling and verifies alternating
  exact targets. A new installed run is required.
  [Failure capture](pipe-first-attempt.png) · [Capture summary](pipe-capture-summary.json) · [Socket probe](owned-unix-socket-capacity.json)

The aggregate run failed because of Pipe. [Selected guest outcomes](guest-outcomes.log)
