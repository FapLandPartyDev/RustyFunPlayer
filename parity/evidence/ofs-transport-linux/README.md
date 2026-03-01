# Native Linux OFS transport checkpoint

The adapter passed a real local WebSocket test against the published OpenFunscripter 3.2.0 Linux AppImage. Its executable opened a generated 30-second video with a two-point funscript. The Rust reader recovered the matching media path, duration and exact keyframes, and the peer emitted the expected events after play, seek, speed and pause commands. The release asset and fixture hashes are recorded. [Official release](https://github.com/OpenFunscripter/OFS/releases/tag/v3.2.0)

The adapter retains the default /ofs request path after host or port edits and preserves explicit paths and queries. Independent backpressure testing filled the event queue before asking for Pause and proved the write still completed. The 58 adapter tests, Clippy, dependency licenses and source checks passed. Six peer-specific integration tests were ignored in the default run. The official OFS test ran separately. [Independent review](../../reviews/ofs-transport-linux.md)

Only the test peer used isolated Debian Bullseye libmpv1 and software OpenGL/Xvfb from signed Debian packages. The OFS runtime emitted an OpenGL texture warning. The test establishes native protocol and script interoperability. Desktop OFS controls, settings integration, playback into serial and NixOS validation remain open.
