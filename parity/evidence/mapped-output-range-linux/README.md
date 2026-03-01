# Indexed Handy and Buttplug range shortcuts

MultiFunPlayer 1.32.1 registers the twelve common range shortcuts for each Handy and Buttplug output. The native port routes those shortcuts to the indexed output and selected target axis, using the same calculation and one-percent minimum span as Serial and the other outputs.

The Handy card now exposes per-axis controls in a three-column grid. An existing native profile's single range migrates to the selected source axis and remains available until an axis is selected. Only changes to the active Handy axis update the live motion channel.

The native X11 test used real mpv and two isolated Handy HTTPS peers with a private Secret Service session. Changing Handy/1 narrowed its script responses from approximately 0.35 and 0.65 to 0.41 and 0.59. Handy/0 kept its prior results. The test also verified an inactive R0 range edit, profile persistence, removal and restart.

A separate native X11 test used two published Intiface 5.0.4 engines and two local TCode actuators. The shortcut changed the indexed secondary output's observed positions from 349 and 649 to 329 and 569. The primary continued to emit 319 and 679. The secondary resumed using the saved range after restart. The Intiface runner verified all four listener addresses were loopback.

Both workflows ran on the same candidate executable linked with Nix's Rust compiler against frozen dependency artifacts from identical dependency sources. The archive includes its SHA-256, both wire traces, screenshots, profiles, source hashes and runner configuration. Rust formatting, production Clippy with warnings denied, Python linting, and isolated migration and invalid-range tests passed. Installed NixOS, physical devices, and matched original Windows imagery for these controls remain open. [Native evidence](native.tar.gz)

## Follow-up checks and Handy motion policy

The follow-up keeps the legacy Handy bounds after an enable toggle made before source-axis selection, including when the profile is saved and reopened in between. An explicit edit that changes the axis's bounds takes precedence. Buttplug now publishes a motion update only when its timing, mappings, an enabled mapped range, or a mapped axis's enabled state changes. Edits to unmapped axes and bounds edits while a mapped axis is disabled still persist in the profile. They leave queued polled movements on other axes intact.

The original 1.32.1 Handy HDSP worker sends the finite polled target as a percentage clamped to 0–100 and uses the axis's enabled flag. Its HDSP calculation uses that 0–100% window independently of the axis's configured endpoints. The native worker applies the configured range after normalizing the speed-scaled target. With a 20–80% configured range, 20% and 80% script targets at nominal speed are sent as 32% and 68%. The native worker also restricts timed moves to safe reachable targets when a speed cap is active and can suppress a move when there is no safe target. These bounds remain in force. [Native HDSP planner](../../../crates/mfp-adapters/src/handy/hdsp.rs)

The default remains range remapping. A future option for original-style raw targets could use the raw value only where it fits the configured bounds and the active motion policies. Out-of-bounds targets would still require clamping or suppression, so exact raw-target behavior would remain unavailable outside the permitted range. An existing full configured range leaves otherwise eligible nominal-speed targets unchanged by the range transform.

HSSP still keeps an uploaded script when its baked range lies inside a newly widened range. Playback can therefore continue using the older narrower range until another change causes an upload. This cache behavior remains a deferred gap. [HSSP cache predicate](../../../crates/mfp-adapters/src/handy/script.rs)

The focused follow-up tests reproduce the legacy 25–75% range widening to 0–100% and the spurious Buttplug watch update on the preceding commit. The updated cases cover reloading a pending toggle, explicit bounds edits, no-op edits, the one-percent floor, and positive motion notifications. Production UI and adapter Clippy passed using the frozen dependencies. Consolidated Cargo and native end-to-end verification of this follow-up are pending. [Focused regression evidence](follow-up.tar.gz)
