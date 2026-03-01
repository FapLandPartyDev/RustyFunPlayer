# Chromium playback on the e2546df Linux archive

The sealed x86-64 Release executable passed the Web playback fixture with Chromium 157.0.8103.78 on an isolated Linux desktop. The browser loaded a synthetic loopback video, accepted the desktop seek and Play commands, paused explicitly near 20 seconds, and crossed to a second hostname to load a replacement script. Serial reached exact L0 positions of 3200, 6799 and 4400 in order. The desktop, browser and test listener closed cleanly. [Independent review and runtime receipts](independent-runtime.tar.gz)

All 345 timestamped frames matched the raw PTY capture byte for byte. The SR6 emulator accepted **2,070 commands** at their recorded cadence and reached all six final targets. [Timed wire replay](wire-replay.json)

The host fixture used the package's Chromium version and a test launcher with the sandbox and GPU disabled. Its deny proxy rejected the browser's non-loopback requests. The shared-store NixOS case separately failed after browser handshake with zero fixture video observations. [Earlier Chromium coverage](../web-linux/README.md)
