# Tested milestones and remaining scope

Revised 2026-11-21. The current pass targets the retained public 1.32.1 workflows on native Linux and NixOS. Later additions and third-party plugin compatibility are deferred. The user authorizes tested milestone commits before full parity. The UI must reproduce the original as closely as possible, with only minor deviations accepted after matched-state visual review. Compact density, control placement and grouping, labels, icons, styling, details and workflows remain required. The independent full-release verdict remains FAIL. [Current review](../parity/evidence/linux-e2546df-readiness/README.md)

| Milestone | Current state | Required before scoped acceptance |
| --- | --- | --- |
| Native playback foundation | Committed as `6b03410`; independently reviewed booted NixOS prototype receipt retained; complete workflow gate remains open | Engine and limits, real mpv IPC, native serial/TCode fixtures and emulator, native NixOS checkpoint, applicable formatting/lint/tests and dependency notices. State remaining advisory/platform limitations explicitly. |
| mpv → script → serial/TCode | Installed `e2546df` passed real mpv with media changes, eight settings-popup cycles and exact PTY output as UID 1000. Additional control interactions and hardware timing remain open. | Matched visuals and control workflows, independently observed wire values, sync, speed and range limits, pause and auto-home, errors, reconnect, unplug, clean shutdown, settings restoration, independent replay and booted NixOS review. |
| OpenFunScripter → serial/TCode | Unchanged OFS 3.2.0 passed original profile import, playback, reconnect, restart and exact PTY output on installed `e2546df`. Broader control and lifecycle coverage remains open. | Closely matched original controls and layout, native playback, limits, output, persistence and reliability, and independent review against real OFS on NixOS. |
| Retained Linux baseline | Incomplete | Implement and verify the retained public controls and integrations in tested commits. |
| Unfinished Patreon additions | Deferred | Preserve the feature inventory and existing implementations for a later pass. |
| Existing C# plugins | Deferred | Keep existing implementation and scoped evidence for a later pass. |
| Final release | FAIL | Complete close visual and functional UI/workflow coverage, installed Linux and NixOS validation, cross-platform quality CI, dependency maintenance, packaging/notices and independent release review. |

The executable scopes are in `parity/milestones.json`. Evidence must identify the tested source, commands, environment and artifacts; scoped acceptance does not clear unrelated inventory rows. Baseline and final-feature requirements remain missing until their application workflows are verified, even where a component has passing tests.

## Current verification queue

- The independent x86-64 review accepted all 14 paired Windows 1.32.1 states on the sealed `e2546df` executable. Thirteen content extents matched exactly, and the nine shared Serial settings matched inside their equal viewports. The exact ARM64 archive passed the managed desktop lifecycle and strict source-scan fixture on Ubuntu under QEMU. Additional control interactions and installed ARM64 NixOS execution remain open. [Portable review](../parity/evidence/portable-e2546df-linux/README.md)
- The current installed priority playback checkpoint passed **370,434 TCode commands** through SR6 at recorded cadence. The separate source-scan test missed its NixOS retry-log bound. The earlier `a73d68a` playback, first OFS failure and ramp reanchor retain their original results. [Current installed playback](../parity/evidence/installed-playback-e2546df/README.md) · [Earlier checkpoint](../parity/evidence/installed-playback-a73d68a/README.md)
- The focused `a73d68a` NixOS retry passed indexed ranges, FixedUpdate TCP reconnect and Serial v0.4 cubic output. Earlier transport-suite failures remain available. Native hosted script playback passed against unchanged Stash and XBVR on sealed `e2546df`. [Installed transport evidence](../parity/evidence/installed-output-transports-a73d68a/README.md) · [Stash](../parity/evidence/stash-e2546df-linux/README.md) · [XBVR](../parity/evidence/xbvr-e2546df-linux/README.md)
- Both reviewed archives contain complete target-specific Cargo notice BOMs and matching Corresponding Source. Artifact acceptance remains open for release promotion. [Current release verdict](../parity/evidence/linux-e2546df-readiness/README.md) · [Installed test groups](NIXOS.md#installed-runtime-test-groups)

## Strict workflow checks

Both priority playback workflows must demonstrate:

- Source connect, play/pause/seek, media change and disconnect/reset; script load/reload/clear/drop without stale asynchronous results.
- Engine interpolation, offsets/inversion, output mapping, configured speed/smart limits, synchronization and pause/auto-home behavior. No UI or blocking I/O on the motion loop.
- Finite serial I/O, complete newline-terminated TCode frames, fresh dirty caches after reconnect, visible failures, responsive cancellation/join and no writes after shutdown completes.
- Input gestures through actual application actions where exposed; do not claim shortcut support from parser-only tests.
- Validated saved settings, atomic replacement, clear errors for invalid/unreadable data, restoration after restart and correct XDG/portable locations.
- Actual native NixOS package execution and independent workflow review. Emulators complement native execution; they do not establish physical-device electrical behavior.
- AGPL-3.0-or-later application code, corresponding source for distributed builds, and preserved upstream and third-party notices. Unresolved dependencies or platform evidence must be recorded; full release cannot waive them.

## Full unfinished inventory

[UPSTREAM-INVENTORY.md](UPSTREAM-INVENTORY.md), `parity/acceptance.json` and `parity/ui-manifest.json` retain the complete public-source feature/control inventory. [PATREON-CHECKLIST.md](PATREON-CHECKLIST.md) and `parity/patreon-acceptance.json` retain every publicly described final feature delta. The active delivery gate applies the scope and upstream replacements in `parity/requirements-policy.json`. Continue automatic matching for Internal through repositories and loose script files.

Outstanding groups include the retained media and output adapters, repositories and script groups, motion and device controls, shortcuts and native input, accessibility and matched visuals, configuration and secrets, service and device evidence, and Linux packaging and dependency maintenance. Component reviews and original Windows captures retain their original verdicts. [Linux release scope](PORT-PLAN.md#completion-contract)

The [native motion controls checkpoint](../parity/evidence/motion-controls-linux/README.md) exercised 4,206 actual TCode commands through the independent SR6 emulator. The same native run restarted the application and reconnected serial using its saved path, pins and ranges.

An earlier `cargo deny` run recorded seven unmaintained dependencies. The composed locked graph subsequently passed advisory, ban, license and source checks. The final release gate still requires the broader workflow and exact artifact evidence. [Dependency checkpoints](DEPENDENCIES.md)

## First reviewed component checkpoint

Independent component and serial-desktop foundation reviews support committing the tested foundation. The workflow reviewer also passed native playback, real-wire inversion/ranges, unplug recovery/reconnect, settings restart and joined shutdown. Current workspace checks, Clippy, formatting, tooling integrity and dependency licenses pass. Seven dependency advisories remain tracked release blockers.

This is component checkpoint acceptance under the user’s tested-milestone policy. It does not set the stricter `mpv-serial` or full release gates to PASS. Script reload/clear/rapid-media-change coverage, speed/smart-limit application controls and pause/home timing remain open. The [independent NixOS supplement](../parity/reviews/nixos-first-commit-prototype.json) binds the booted serial prototype run and its 3,208-command emulator replay to `6b03410`; later application changes require new validation. The `foundation` machine envelope still awaits its consolidated evidence records; it must not manufacture a full current runtime approval from older checkpoint evidence.

## Revised UI gate

Visual closeness is required alongside functionality. Independent UI review compares matched original/port states and checks compact layout, density, placement, grouping, sizing, labels/icons, theme, typography, dialogs/popups and small control details. Only minor deviations may be accepted, with comparison evidence and a rationale; their combined effect must also remain minor. Functional equivalence alone does not approve a redesigned panel or materially different styling. Review the implemented UI subset at each applicable milestone, and the complete UI before final release. Preserve prior prototype reviews with their original scopes and verdicts.

## Motion editor checkpoint

The speed-limit and auto-home popup groups support native motion preferences and drain accepted settings changes before shutdown. The earlier [Rust review](../parity/reviews/motion-editors-resumed-linux.md) preserves precision and persistence checks for the retained executable after the server restart.

The [initial popup review](../parity/reviews/motion-popups-resumed-linux.md) found the default content visually close after correcting font size, input width and unit spacing. The [independent recheck](../parity/reviews/motion-popups-fixes-linux.md) passed focus painting, held repeat, release outside, popup-close cancellation, focused wheel stepping and exact handling of normalized target values on the fresh Linux build. The port uses a fixed 33 ms repeat interval after the original 500 ms delay.

The full workflow still needs the original compact main-window geometry, remaining toolbar controls, and booted NixOS evidence for the complete workflow. The interrupted NixOS attempt produced no completed test output. A subsequent run completed the motion-controls workflow inside an isolated NixOS guest and registered its result. [NixOS evidence](../parity/evidence/motion-controls-5acc145-nixos/README.md)

## Adjacent-script checkpoint

The [native repository run](../parity/evidence/local-repository-linux/README.md) exercised automatic discovery on mpv media changes, Clear, Reload after Clear, and rejection of a delayed manual result after a media change. The independent SR6 emulator accepted all 5,287 recorded commands. The [independent workflow review](../parity/reviews/local-repository-linux.md) identifies its separate native run and the final ordering corrections it reviewed in source.

That checkpoint preceded ordinary-user NixOS validation and the adjacent-group selector. Indexed libraries, locale-specific precedence and the complete linked-axis matrix remain open.

The first 1.34 filename component recognizes adjacent alternative packs with axis suffixes and chooses one initial group. A real mpv transition loaded a spaced name with an uppercase extension. Independent review passed 13 native filesystem scenarios and 350 baseline matcher comparisons. Explicit group selection, persistence and the full final-version search behavior remain open. [Linux evidence](../parity/evidence/alternate-script-names-linux/README.md) · [Independent review](../parity/reviews/alternate-script-names-linux.md)

The native adjacent-group selector now changes one axis within a group and applies other defaults when crossing groups. The native mpv and PTY test verifies the edited-candidate reload, absent-axis home, and mouse and keyboard restoration after Clear. The independent review passed the implemented panel against the public 1.34.6 example with minor visual deviations. Settings for grouping, library-backed choices, shortcuts and the full release gate remain open. [Linux evidence](../parity/evidence/adjacent-script-groups-linux/README.md) · [Independent review](../parity/reviews/adjacent-script-groups-linux.md)

The installed `c301967` package passed the same adjacent-group workflow inside a booted NixOS guest under UID 1000. Independent review matched the complete package inputs and guest driver to Git. The SR6 emulator replay passed all 333,162 captured commands. [NixOS evidence](../parity/evidence/adjacent-groups-c301967-nixos/README.md)

The axis Script menu includes the original per-axis lock operation and glyphs. A booted desktop process preserved the locked L0 script while switching other axes, restored the flag after restart and resumed L0 replacement on unlock. Lock shortcuts and NixOS verification of this revision remain open. [Linux evidence](../parity/evidence/script-lock-linux/README.md)

The Local repository dialog now exposes grouping and directory libraries. The native mpv and serial workflow selected a library group, changed its Recursive setting and selected a nested group at exact output values. The current binary also passed native OFS playback with the unchanged peer. A desktop portal for adding and opening folders, indexed and remote libraries, and platform checks at this revision remain open. [Linux evidence](../parity/evidence/local-script-libraries-linux/README.md)

Superseded local searches now stop cooperatively when media, repository settings or the source change, and when the window closes. A cancelled result cannot publish an incomplete catalog. The library walker checks between directory operations, files and ranking steps. A filesystem call already in progress must return before its worker can stop. [Cancellation evidence](../parity/evidence/local-repository-cancellation-linux/README.md)

## Smart limit checkpoint

The native Smart limit run exercised a separate L1 script, editable limit points, Value and Speed modes, an exact mapped TCode target, clearing the input and a normal restart. The independent emulator accepted 8,316 commands. [Linux evidence](../parity/evidence/smart-limit-linux/README.md)

The independent reviewer compared the default panel with the retained 96 DPI Windows capture and tested graph editing and dismissal. The final hover capture exposed a wrapped tooltip. The reviewer passed the corrected single-line tooltip and confirmed graph editing on a fresh native build. Wider UI and current NixOS validation remain open. [Initial review](../parity/reviews/smart-limit-linux.md) · [Final recheck](../parity/reviews/smart-limit-tooltip-linux.md)

## Interpolation checkpoint

The native test regenerated the preview, applied Step through the popup, observed exact TCode `L03000` and confirmed the selection after restart. The independent review matched the compact popup to the authenticated Windows capture and exercised all four interpolation modes. The SR6 emulator accepted 9,882 commands. [Linux evidence](../parity/evidence/interpolation-linux/README.md) · [Independent review](../parity/reviews/interpolation-linux.md)

## Axis adjustment checkpoint

The compact axis panel displays the selected file and lets the user edit offset and scale, with per-axis state and saved settings. The real OFS flow changed the exact stroke code from 3200 to 4100 at 50% scale and restored 3200 on double-click. Native mpv and OFS regression tests and the independent firmware replays passed. The reviewer passed the implemented panel's matched layout with minor visual differences. The full settings workflow remains open. [Linux evidence](../parity/evidence/axis-adjustments-linux/README.md) · [Independent review](../parity/reviews/axis-adjustments-linux.md)

## OFS transport checkpoint

The native WebSocket adapter connected to the published Linux OFS 3.2.0, read a real project and observed changes after play, seek, speed and pause commands. It preserves the OFS request path after host and port edits. The independent reviewer verified that a saturated event channel leaves outgoing controls responsive. [Linux evidence](../parity/evidence/ofs-transport-linux/README.md) · [Independent review](../parity/reviews/ofs-transport-linux.md)

The headless playback checkpoint assigned the streamed OFS script to L0 using the existing matcher and reader. A real OFS seek changed the six-axis serial frame from stroke code 3200 to 6799. Both phases were observed on one PTY. The independent SR6 emulator replayed all 156 commands and the reviewer confirmed the headless result. [Serial evidence](../parity/evidence/ofs-serial-linux/README.md) · [Independent review](../parity/reviews/ofs-serial-linux.md)

## OFS desktop checkpoint

The Linux GPUI flow exercised the published OFS peer, source tabs, separate host and port controls, Force seek, edited scan timing, restart and a kernel PTY. Exact targets 3200 and 6799 were observed again and the emulator accepted 3,192 commands. The existing mpv desktop/serial test passed on the same Linux build. Review verified the correction for a failed automatic connection canceling a pending manual script read. It also verified the revised endpoint and shared settings controls. The match to original Windows OFS controls, common-dialog styling and full lifecycle coverage still require evidence. [Linux evidence](../parity/evidence/ofs-desktop-linux/README.md) · [Workflow review](../parity/reviews/ofs-desktop-workflow-linux.md) · [UI recheck](../parity/reviews/ofs-desktop-ui-recheck-linux.md)

The `ab7c7f3` package completed that OFS workflow in a booted NixOS guest with the real Linux peer on the host. The independent emulator replay passed all 56,154 guest commands. The full mpv regression on that package timed out after the speed-limit and home observations. [Guest evidence](../parity/evidence/ofs-ab7c7f3-nixos/README.md) · [Independent audit](../parity/reviews/ofs-ab7c7f3-nixos.md)

## Newer NixOS attempt

The guest test for `7b2d645` booted and began the updated GUI workflow. The guest connection broke before completion. A retry stopped before boot with a rootless Nix SQLite open error. These attempts leave NixOS acceptance for later source open. [Retained failure evidence](../parity/evidence/nixos-7b2d645-incomplete/README.md)

The later `e330f1d` package ran the complete existing mpv GUI/serial regression as UID 1000 in booted NixOS. The independent reviewer replayed all 263,382 commands at the recorded timing. The default flake test now uses the ordinary guest user and the three-core configuration used in that passing check. This result remains tied to its tested source. [Guest evidence](../parity/evidence/mpv-e330f1d-nixos/README.md) · [Independent audit](../parity/reviews/mpv-e330f1d-nixos.md)

## Independent release recheck after the local repository checkpoints

The full release gate still fails at `92f08b6`. The independent reviewer reproduced the 2,363 missing or unverified baseline requirements and found 75 open final-version requirements. All three machine-readable milestone envelopes still await consolidated acceptance. The scoped receipts for adjacent selection, script locking, axis-tab drop, library search and NixOS playback remain valid for their tested builds.

The remaining release work includes matched-state UI reviews, C# plugins that use the application API and interactive views, additional adapters and repositories, the full settings and shortcut workflows, current-revision native NixOS and cross-platform testing, physical serial timing and dependency maintenance. [Full inventory](UPSTREAM-INVENTORY.md) · [Final-version checklist](PATREON-CHECKLIST.md)

## Native C# lifecycle checkpoint

The native .NET helper compiled and ran the author's unchanged headless sample, including persisted settings and activation. Separate native checks exercised cancellation of a blocked plugin, failure cleanup and joining tracked workers. The installed helper passed inside an x86-64 NixOS guest as an ordinary user. [Lifecycle evidence](../parity/evidence/plugin-lifecycle-linux/README.md) · [NixOS evidence](../parity/evidence/plugin-host-nixos/README.md)

The native GPUI Plugins dialog passed startup, status, manual recompile, fault recovery and orderly settings persistence. The native Linux watcher also passed atomic-save recovery, live add/remove and reload during a previous instance's shutdown. The installed plugin manager passed as UID 1000 in the booted NixOS `ceb2682` checkpoint. The separate playback subtest reached script-group checks and stopped at the harness's serial trace buffer limit. The EroScripts plugins and WPF views remain open. [Desktop evidence](../parity/evidence/plugin-desktop-linux/README.md) · [Watcher evidence](../parity/evidence/plugin-watcher-linux/README.md) · [NixOS desktop evidence](../parity/evidence/plugin-desktop-nixos/README.md)

A C# fixture published `MediaChangePathMessage` through the actual GPUI app to real mpv. The media change loaded an adjacent script and produced exact TCode `L2=6799` on the serial PTY. The independent emulator passed 38,947 commands. The rest of the application API remains open. [Callback evidence](../parity/evidence/plugin-media-path-linux/README.md)

The next callback checkpoint exercised plugin-driven controls with real mpv and OFS and verified the exact TCode targets with the independent emulator. The managed boundary kept exact position ticks and double bits. The OFS WebSocket check verified original invariant signed-zero and NaN speed text. [Media controls evidence](../parity/evidence/plugin-media-controls-linux/README.md)

The native mpv desktop workflow now also runs an asynchronous C# handler for an observed position. The handler pauses and seeks the actual player. A stale callback cannot affect a replacement source, and a cooperative pending handler can cancel before the plugin saves its settings. The unchanged EroScripts ManagerBridge source reached discovery and was rejected for its missing current directive. Real plugin actions and views remain open. [Position callback evidence](../parity/evidence/plugin-position-linux/README.md)

The unchanged author sample now runs a native numeric plugin action assigned to a captured TCode button. The same configured action changed real mpv playback before and after a full application restart, with exact serial output and independent emulator verification. The app stores the precise configured value and handles stepping from that stored value. Other Settings tabs, input and shortcut types, action groups beyond this scope, interactive plugin views and the current NixOS shortcut run remain open. [Shortcut evidence](../parity/evidence/plugin-shortcut-linux/README.md)

A native C# plugin now reads the live value of a configured axis and invokes a transition through the Rust motion owner. The real mpv and PTY run observed exact L2 and L1 targets, and the independent review checked that a stale source request cannot modify the motion owner. The booted shortcut run on the preceding package timed out before it received its first PTY frame. [Managed axis evidence](../parity/evidence/plugin-axis-linux/README.md)

The author's unchanged C# and companion XAML now render as an inline GPUI tab with live properties and a working Play button. The native Linux workflow passed real mpv motion relay, exact serial TCode, disconnection, recompilation and normal shutdown. The independent review passed the scoped view and replayed the wire trace with the EroScripts SR6 emulator. Broader XAML, unmodified community views, matched Windows screenshots and installed NixOS validation remain open. [Companion view evidence](../parity/evidence/plugin-view-linux/README.md)

The Shortcut editor can disable an individual assignment in place. The enabled flag and exact numeric argument survived restart, the disabled button press let mpv continue, and re-enabling restored the C# seek and exact serial TCode. The independent reviewer passed this workflow and checked compatibility with older configurations. [Action toggle evidence](../parity/evidence/shortcut-action-toggle-linux/README.md)

The native UDP tab now connects for fixed updates, edits and saves its endpoint, and applies per-axis output ranges and switches. The reviewed Linux run drove a kernel datagram peer with real mpv, exact TCode and post-disconnect silence. The unchanged serial shortcut workflow passed on the same build. UDP PolledUpdate, autoconnect, additional target instances, complete visual parity and installed NixOS UDP remain open. [UDP evidence](../parity/evidence/udp-fixed-linux/README.md)

Serial and UDP FixedUpdate now expose configurable additional elapsed time. The native Linux runs verified exact persistence, first-frame timing after serial reconnect and restart, interval omission when offloaded, and unchanged target bounds. Existing settings default to zero additional duration. The separate final-version factory default and PolledUpdate timing remain open. [Duration evidence](../parity/evidence/fixed-duration-linux/README.md)

Manual UDP FixedUpdate also passed as an ordinary user in a booted x86-64 NixOS guest at `1dd4cd1`. The independently reviewed installed package sent exact L0 targets with real mpv and stopped cleanly. The same guest's earlier mpv/serial workflow hit the driver timeout. The later timing-control revision still needs installed NixOS evidence. [NixOS UDP evidence](../parity/evidence/udp-fixed-nixos/README.md)

The native heatmap controls passed independent review on Linux with real mpv. The compact strip now has an independent wheel selector, separate lanes, hide-empty, absolute and normalized heat, and saved ceiling and quality settings. Seeking from a split lane sent exactly `7.5000` without changing paused state. Script previews, conditional menu parity and matched dense-script visual checks remain open. [Heatmap evidence](../parity/evidence/heatmaps-linux/README.md)

Native button capture now respects the output worker's receipt time and rejects gestures queued across Settings lifetimes. The Linux desktop and independent emulator passed with the original C# action, real mpv and a kernel PTY. The earlier NixOS failure determined the receipt-time regression boundary. The installed checkpoint on the revised source remains open. [Shortcut capture evidence](../parity/evidence/shortcut-capture-receipt-linux/README.md)

A frozen predecessor of that fix passed the installed NixOS shortcut workflow as UID 1000. Independent review matched the installed source, replayed all 162,282 commands and verified the persisted action. The separate companion-view test reached Connected and exact low-value forwarding before the driver timed out on a transient paint. Exact-source NixOS verification of the Settings lifetime guard and the full companion workflow continues. [NixOS evidence](../parity/evidence/plugin-shortcut-receipt-nixos/README.md)

The Linux heatmap preview passed independent review with distinct L0 and R0 curves at the same hover time, a live scrubber and time-only mode. Short script peaks survive every interpolation mode, and real mpv `stop` clears the preview and old script markers. Matched Windows visuals and installed NixOS preview testing remain open. [Preview evidence](../parity/evidence/heatmap-preview-linux/README.md)

The VLC transport passed independent review and five native VLC 3.0.24 runs. It supports ordered playback controls, explicit authentication failure and correct reset on stop or connection closure. The VLC 4 playlist and fractional position work through a protocol fixture. Its GPUI controls, a real VLC 4 peer and installed NixOS execution remain separate checks. [VLC transport evidence](../parity/evidence/vlc-transport-linux/README.md)

Both the shortcut workflow and the author's unchanged companion view passed on the installed `9a80973`-based NixOS package with the longer bounded compile deadline. The view forwarded exact low and high targets, stopped forwarding on disconnect and reloaded into Disconnected. The guest recorded both brief status paints as unobserved. [Installed plugin evidence](../parity/evidence/plugin-view-shortcut-nixos/README.md)

The native VLC card passed real VLC 3.0.24 playback through adjacent script selection and serial TCode. The Linux workflow passed normal restart with an OS-vault credential and verified that another endpoint could not inherit it. The independent SR6 emulator accepted 2,658 commands. [Desktop evidence](../parity/evidence/vlc-desktop-linux/README.md)

The installed `f2f4ecc` package also passed the focused workflow as UID 1000 on booted NixOS. The independent replay accepted 23,112 commands, and a fresh process authenticated using its saved Secret Service credential. The full guest suite, later shared endpoint code, actual VLC 4 and matched original VLC visuals remain open. [Native guest evidence](../parity/evidence/vlc-f2f4ecc-nixos/README.md)

The native Zoom Player source passed the Linux desktop workflow against a TCP protocol fixture. It found a script in the configured Linux library using the peer's Windows path and restored the edited endpoint after restart. The independent replay accepted 2,526 TCode commands. The adversarial tests passed the corrected duplicate-pause and buffered-position cases. Real Zoom Player, matched visuals and installed NixOS execution remain open. The user removed the adapter on 2026-11-24. [TCP and desktop evidence](../parity/evidence/zoom-tcp-linux/README.md)

The native X11 drag-and-drop workflow assigned three axes from a single drop alongside real mpv playback. It reported a malformed file, preserved the other members of the batch and kept the clicked-axis behavior for a single supported file. The emulator accepted 2,418 commands. Native Wayland, current NixOS, and matched original conflict precedence remain open. [Multi-file evidence](../parity/evidence/multi-script-drop-linux/README.md)

The native File output recorded real mpv motion in Funscript and CSV while Serial remained connected. Manual stop finalized Funscript, and window close finalized CSV, joined Serial and saved settings. The independent review passed directory selection and four disk-full shutdown paths. The SR6 emulator accepted all 11,490 serial commands. [Recording evidence](../parity/evidence/file-recording-linux/README.md)

The installed `3b90154` package passed the same File workflow as UID 1000 in booted NixOS. Both files finalized and the independent replay accepted 70,416 commands. Matched File visuals and the system folder picker remain open. [Guest evidence](../parity/evidence/file-3b90154-nixos/README.md)

The native TCP FixedUpdate card passed real mpv playback, exact TCode, quiet peer EOF, automatic reconnect and saved endpoint settings. The independent review added the card through the native menu, checked DNS shutdown and partial writes, and replayed all 3,714 captured commands. UDP and File regressions passed on the same executable. [TCP evidence](../parity/evidence/tcp-fixed-linux/README.md)

The installed `01ce3cf` package passed both TCP and UDP FixedUpdate in booted NixOS as UID 1000. Independent SR6 replays accepted 34,567 commands. PolledUpdate, matched original visuals and the full installed suite remain open. [Guest evidence](../parity/evidence/network-01ce3cf-nixos/README.md)

Real mpv retained its pause and rate settings after Stop, exposing a stale paused state in the port after the next load. The corrected source resumes the remembered rate and playing state when the next path arrives, and lets later wire observations take precedence. The corrected native X11 and serial suite passed script-group switching and restart. The SR6 emulator accepted 37,948 commands. A current installed NixOS mpv rerun remains open. [mpv reload evidence](../parity/evidence/mpv-reload-linux/README.md)

The common output settings and selected-tab close control passed native review. Output scan timing persisted independently of source timing and took effect after restart. Removing live or connecting TCP closed its connection path, and a new tab used fresh defaults. Native UDP and serial regressions passed. Multiple instances and current installed UI execution remain open. [Output scan evidence](../parity/evidence/output-scan-linux/README.md)

The native WebSocket FixedUpdate target passed real mpv playback over plain WebSocket and trusted TLS with both DNS and IPv6 endpoints. Independent review reproduced and then verified fixes for peer Close acknowledgment and IPv6 certificate identity. The SR6 emulator accepted 4,800 commands. PolledUpdate, additional target instances and matched original visuals remain open. [WebSocket evidence](../parity/evidence/websocket-fixed-linux/README.md)

The native Pipe FixedUpdate target passed Linux desktop playback, exact TCode, reconnect and settings restart. An independent .NET 10 read-only server detected EOF on active removal, and the SR6 emulator accepted 3,726 commands from the separate desktop test. The Windows adapter and socket tests passed cross-target Clippy. Matched visuals, Windows and macOS runtime, Pipe shortcuts and properties, and PolledUpdate remain open. [Pipe evidence](../parity/evidence/pipe-fixed-linux/README.md)

The installed `d7fb542` package passed the mpv and Serial workflow in booted NixOS, including grouped script changes and settings restart. Independent replay preserved the recorded gaps across all 537,042 TCode commands. Strict auto-home latency remains open because the observed guest transition exceeded the configured duration. [Installed mpv evidence](../parity/evidence/mpv-d7fb542-nixos/README.md)

The Sync Settings dialog passed scoped comparison with the public release image and native Linux workflow review. Live seek opt-outs, output startup sync, copied media filenames, media offset wheel changes and restart all passed. Private reason identifiers beyond the published examples, plugin-supplied reasons and matched final runtime remain open. [Sync Settings evidence](../parity/evidence/sync-settings-linux/README.md)

The installed `24c6ddb` package passed the unchanged C# shortcut and trusted WSS workflows. The external emulator accepted both complete streams. Pipe failed after its test reader filled the socket queue. The continuous-reader fixture passed native desktop Pipe and TCP, with 5,040 Pipe and 3,684 TCP commands accepted by the independent emulator. [Guest evidence](../parity/evidence/shortcut-wss-24c6ddb-nixos/README.md)

The installed `47da416` application passed the continuously drained Pipe workflow and the Sync Settings workflow as UID 1000. The independent emulator replayed 24,390 Pipe and 140,046 Sync commands at their original timing. The aggregate run failed on an older media-navigation fixture. [Installed Pipe and Sync evidence](../parity/evidence/pipe-sync-47da416-nixos/README.md)

The native Auto-skip and AB loop controls passed independent real mpv testing. Auto-skip works across same-duration media replacement, stores its editable offset, and cancels pending work on disable or disconnect. AB looping supports either endpoint order, automatic repeat during playback, chapter repeat and clearing. The final-version refinement and matched visuals remain open. [Media navigation evidence](../parity/evidence/media-navigation-linux/README.md)

The media path toolbar rules and URL-to-file mapping passed real HTTP mpv and serial testing, with 12,444 commands accepted by the independent SR6 emulator. Independent review verified that stale picker results cannot affect new media and that rule changes operate on the original source URL. Full .NET regex parity, system chooser execution and matched Windows visuals remain open. [Media path evidence](../parity/evidence/media-path-linux/README.md)

Serial PolledUpdate passed native real mpv playback with six axes, rate and scale changes, saved additional duration and restart. The independent review verified speed bounds, SmartLimit hold, reconnect and stale-seek behavior. The emulator accepted all 36 interval commands. The other PolledUpdate outputs, cubic motion and physical controller timing remain open. [Serial PolledUpdate evidence](../parity/evidence/serial-polled-linux/README.md)

The installed `7322421` media-path checkpoint passed real HTTP playback, ordered rules and persistence in booted NixOS as UID 1000. The independent SR6 replay accepted all 165,756 commands. The aggregate failed at the AB Set end step. [Installed media-path evidence](../parity/evidence/media-path-7322421-nixos/README.md)

The native Serial TCode v0.4 checkpoint passed real mpv playback with PCHIP and Makima, version negotiation, saved configuration and linear fallback. An independent Tempest firmware replay verified startup from three positions, running motion limits and the low-baud interval boundary. Installed NixOS, hardware timing, other TCode outputs and matched final-version visuals remain open. [Cubic Serial evidence](../parity/evidence/serial-cubic-linux/README.md)

The installed `f599c2e` package passed the six-axis linear Serial PolledUpdate workflow as UID 1000 in booted NixOS. Independent replay accepted all 36 commands at their recorded timing. The aggregate failed on AB looping after 69 requests to seek to A. [Installed Serial evidence](../parity/evidence/serial-polled-f599c2e-nixos/README.md)

The Linux AB restart correction passed real mpv on standard and subsecond loops. Independent controlled tests also passed pending acknowledgment, paused clock correction, delayed B-side progress and clearing. The corrected installed NixOS run and the rest of final-version navigation parity remain open. [AB restart evidence](../parity/evidence/ab-restart-linux/README.md)

The installed `f1f1bf6` package passed Auto-skip and AB with real mpv as UID 1000 in NixOS. The independent trace verified two playing loop returns, one chapter seek and no further requests after Clear. Compact growth reached the expected sizes in the same run, but three captures contain black lower regions. The smoke now waits for the footer to paint. Installed compact rendering and the remaining visual scope stay open. [Installed navigation and paint audit](../parity/evidence/ab-f1f1bf6-nixos/README.md)

Independent review matched idle, expanded L0 and reverse-collapse geometry to the authenticated 1.32.1 captures. The same build passed the real mpv desktop and serial workflow. The MPV body retains a 36-pixel IPC row, and the title bar and other visual differences remain open. [Compact geometry evidence](../parity/evidence/compact-geometry-linux/README.md)

Installed `97cad0c` Serial TCode v0.4 passed negotiated PCHIP output in booted NixOS as UID 1000. The pinned Tempest firmware replay accepted all eight moves and 49,791 samples. The guest capture repeated two tail segments, leaving exact-once timing unverified. [Installed cubic evidence](../parity/evidence/serial-cubic-97cad0c-nixos/README.md)

Serial PolledUpdate now follows observed media segment boundaries. Five real mpv runs sent exactly six moves each, including negotiated cubic, Step, older firmware and silent fallback. Independent tests verified stall recovery, expired write and media replacement handling, and exact SmartLimit holds. The pinned Tempest firmware accepted the wire captures. Installed verification of this correction and physical timing remain open. [Observed clock evidence](../parity/evidence/serial-cubic-clock-linux/observed-clock/README.md)

Native Serial discovery terminates and reaps a blocked helper on tab removal, Connect, application close and the refresh deadline. Independent review verified the actual kernel PTY and process states. The same build passed the mpv and OpenFunscripter regressions. Installed NixOS and other desktop runtime checks remain open. [Serial refresh evidence](../parity/evidence/serial-refresh-linux/README.md)

General Settings now switches between compact vertical and horizontal panes. Independent review matched the authenticated horizontal frame and panel positions. Real mpv and Serial stayed active across the switch, and a horizontal heatmap seek produced exact TCode. Other General controls and installed NixOS verification remain open. [Orientation evidence](../parity/evidence/horizontal-orientation-linux/README.md)

Installed `760104c` passed orientation, restart and real mpv and Serial playback as UID 1000 in booted NixOS. The matched 1200×410 desktop was fully painted. The independent SR6 emulator accepted all 22,722 captured commands at the recorded timing. The installed vertical paint retest and remaining visual scope are open. [Installed orientation evidence](../parity/evidence/horizontal-760104c-nixos/README.md)

Native TCP and Pipe PolledUpdate passed real mpv, duration persistence, reconnect and independent Tempest replay. The independent .NET pipe peer received the exact timed moves and a clean EOF. A blocked TCP frame was withdrawn before its first byte after a seek, disable or range change. Installed NixOS, physical timing and UDP and WebSocket PolledUpdate remain open. [TCP and Pipe timed motion](../parity/evidence/stream-polled-linux/README.md)

The native X11 title and static Information dialog passed independent checks for the version display, all three browser actions, dismissal, Plugins and Settings. Button widths and gaps match the upstream XAML. Native compositor controls, update notifications and a matched original Information capture remain open. [Information evidence](../parity/evidence/information-linux/README.md)

Installed `95c8565` passed the strengthened compact paint gate and six-axis linear Serial PolledUpdate as UID 1000 in NixOS. The independent SR6 emulator accepted all 36 linear commands. Negotiated cubic and v0.3 fallback both missed moves despite complete mpv observations. The aggregate failed, and the independent timing diagnosis and all affected captures remain available. [Installed paint, linear output and cubic failure evidence](../parity/evidence/serial-cubic-95c8565-nixos/README.md)

Native media-clock delivery now reaches the playback owner independently of a GPUI repaint. Independent Linux tests preserved same-interval moves through ordinary corrections and rejected stale Serial writes before the first byte after a seek, disable or range change. Five real mpv cases passed exact source alignment. Installed verification of the correction and physical timing remain open. [Clock delivery and Serial admission](../parity/evidence/media-clock-delivery-linux/README.md)

Native UDP PolledUpdate passed real mpv playback, expiry, quiet gesture input, restart and reconnect. The independent Tempest replay confirmed a tight lower bound and a hard speed limit after a lost datagram. Linear timed encoding uses bounds that apply to both observed TCode receiver scales. Native TCP, Pipe and Serial motion regressions passed on the same build. Installed UDP PolledUpdate, WebSocket PolledUpdate and physical timing remain open. [UDP and receiver scale evidence](../parity/evidence/udp-polled-linux/README.md)

The installed media clock retest passed negotiated Serial v0.4 and v0.3 fallback, plus TCP and named-pipe PolledUpdate, as UID 1000 in booted NixOS. Both Serial captures align all six moves with real mpv observations. Independent Tempest replay passed all eighteen motion commands. The earlier missed-move captures remain available. [Installed retest](../parity/evidence/source-delivery-nixos/README.md)

Native plain and trusted-TLS WebSocket PolledUpdate passed real mpv seek, pause, reconnect, duration persistence, Ping/Pong and close handling. Delayed peer reads proved that send order alone cannot identify receiver position. All network timed outputs now bound hard speed from either endpoint. Queued WebSocket motion revalidates until the socket takes the first byte and closes the connection if an expired unsent frame cannot be removed from the buffer. Independent Tempest replay accepted the corrected motion from both endpoints and an in-range position. A physical controller and the revised NixOS package remain open. [WebSocket and delayed receiver evidence](../parity/evidence/websocket-polled-linux/README.md)

Installed `b88980f` passed UDP PolledUpdate and trusted-TLS WebSocket PolledUpdate and FixedUpdate as UID 1000 in booted NixOS. Independent replay accepted six timed commands and 6,162 fixed commands. The timing screenshots captured the earlier input paint. The exact `I2050` intervals and persisted `50` value establish the edit. Physical-device testing, matched visuals and full release acceptance remain open. [Installed network output audit](../parity/evidence/timed-udp-wss-nixos/README.md)

The Whirligig TimeCodeServer card passed independent ordinary UTF-8 and initial-BOM fixtures through local script selection and Serial. The reviewer verified comma-decimal positions, exact auto-home after a cleared item, live EOF reconnect, restart and no outbound data. The shared endpoint control displays all five digits while connected. Actual Whirligig, native Windows matched visuals and installed NixOS for this revision remain open. [Whirligig evidence](../parity/evidence/whirligig-linux/README.md)


### Axis script links and managed assignment callbacks

The unchanged AutoConfigureL1 source from EroScripts ran with real mpv in the native GPUI application. The reviewer verified linking, priority without a target, clearing a link, direct drag-and-drop and saved settings. Independent SR6 replay accepted all 2,190 recorded commands within the configured ranges. The playback owner rejects late effects for a superseded assignment. Full resource and action APIs and matched current Windows visuals remain open. [Linux evidence](../parity/evidence/script-links-linux/README.md)

The installed `ea8d496` application and .NET helper passed the unchanged EroScripts drop and link control workflows as UID 1000 on NixOS. Independent replay accepted 64,818 commands from the first two runs. A focused rerun with the same installed binaries verified visible 50% scale and a 3.779-second exact linked output plateau. Its separate replay accepted 41,232 commands. [Installed plugin evidence](../parity/evidence/script-links-nixos/README.md)

### Installed VLC, Whirligig and Zoom Player lifecycle

The `ff3259e` application was tested as UID 1000 in a booted NixOS guest. Real VLC passed saved-vault startup and switching between endpoint-specific credentials. Whirligig passed read-only TCP, local script matching, exact Serial output and a fresh connection after restart. The independent emulator accepted 56,886 commands in the two retests and 17,394 from the separate Zoom Player pass. The earlier failed VLC and Whirligig runs remain recorded. [Installed NixOS evidence](../parity/evidence/network-source-restart-nixos/README.md)


### Static script library indexing

The GPUI repository settings now create and rebuild a static index and return to live search when the cache is missing. The Linux workflow restarted with the saved index and independently replayed 3,942 Serial commands from real mpv. Two installed NixOS runs also passed, and the independent review replayed 109,104 commands. Indexed matching preserves the live candidate order. Large or remote library measurements remain open. [Linux index evidence](../parity/evidence/static-library-index-linux/README.md) · [Installed NixOS evidence](../parity/evidence/internal-static-nixos/README.md)

### Internal playlist and repository playback

Native GPUI Internal playback passed playlist drop, automatic repository assignment, single-click track selection, Next and Previous in Shuffle, play and pause, manual script duration, cleanup and restart. Independent SR6 replay accepted 5,076 exact commands. The combined build also passed native real-mpv and real-OpenFunscripter Serial regressions and static-index rebuild. An installed NixOS rerun verified the painted four-second midpoint on the eight-second track and replayed 68,694 commands. Matched Internal visuals and the full source shortcut and property catalog remain open. [Linux evidence](../parity/evidence/internal-playlist-linux/README.md) · [Installed NixOS evidence](../parity/evidence/internal-static-nixos/README.md)

### Shortcut replacement

The GPUI shortcut editor now replaces a Serial Button Press gesture on the selected row. The existing action, exact numeric value, enabled state and settings persist. The old button caused no seek, and the new button triggered the unchanged C# sample through real mpv and Serial. Independent SR6 replay accepted 44,514 commands across replacement and unchanged binding. The review found a minor difference in placement of the clear marks. Installed NixOS for this revision and the remaining gesture families stay open. [Linux evidence](../parity/evidence/shortcut-replacement-linux/README.md)

### Emby and Jellyfin sources

Native GPUI device selection, pause and play, seek, exact Serial output and per-endpoint credential restore passed against unchanged Emby and Jellyfin Linux releases. The independent reviewer verified both command traces and replayed all 4,668 Serial commands. Control requests from the desktop are scoped to the item the user saw. Installed NixOS, matched original UI, Android and TV peers, and item-specific plugin controls remain open. [Reviewed Linux server workflows](../parity/evidence/media-servers-linux/README.md)

### Plex source

Account playback, capability-gated Companion controls, Serial output and token restore passed independent native Linux review. The unchanged Plex server forwarded Play, Seek and Pause to a discovered local test client. Installed NixOS, authenticated production servers, additional client coverage and matched original UI remain open. [Reviewed Plex workflow](../parity/evidence/plex-linux/README.md)

The installed Plex fixture timed out after the account menu opened. Its screenshot still shows the placeholder after the selection attempt. [Installed attempt](../parity/evidence/plex-linux/installed-attempt/README.md)

A separate installed NixOS run passed the stored-account workflow, including read-only and Companion controls, revocation, vault-backed restart and exact Serial output. Independent replay accepted 80,754 commands. Manual account selection and a live Plex server on installed NixOS remain open. [Installed stored-account evidence](../parity/evidence/plex-linux/installed-stored-account/README.md)

The installed manual-account successor passed account refresh and selection, Companion Play, Seek and Pause, read-only motion, and vault-backed restart. Independent SR6 replay accepted 67,140 commands. The unchanged Plex server was exercised separately on the host. [Installed manual-account evidence](../parity/evidence/plex-linux/installed-manual-account/README.md)

### Intiface output

The native GPUI mapping, FixedUpdate and PolledUpdate workflows passed with real mpv and the published Linux Intiface Engine. The review verified exact seek targets, signed output, both zero packets on each close, and disable and re-enable behavior without stale motion. Installed NixOS, physical controllers, broader device coverage and matched original UI remain open. [Reviewed Linux Intiface workflows](../parity/evidence/intiface-linux/README.md)

Independent installed NixOS review passed mapping, FixedUpdate, persistent scalar and rotation, restart and stop for `34d6a23`. The focused PolledUpdate rerun verified Disable, Re-enable, fresh seeks and restart. The independent SR6 replay passed at the original capture timing. [Installed evidence and historical failures](../parity/evidence/intiface-nixos/README.md)

### Handy HTTPS fixture

Native Linux desktop tests drove HDSP, HSP and HSSP from real mpv using the REST and hosting fixture. Independent capped HSP review verified the time-zero anchor and every captured movement slope. Physical firmware, starvation recovery, installed NixOS and matched UI review remain open. [Handy workflow evidence](../parity/evidence/handy-linux/README.md)

### Stash and XBVR repositories

The reviewed Linux build matched hosted scripts from unchanged Stash and XBVR through real mpv and native Serial. Independent SR6 replay accepted all 2,202 commands. The integrated build also passed workspace tests and static-index regression. Local result streaming, broader settings and installed NixOS remain open. [Remote library evidence](../parity/evidence/remote-libraries-linux/README.md)

Unchanged Stash also passed the local Video.js VR workflow in Chromium. GPUI matched the hosted script, controlled playback with 360 Mono active, and sent native Serial commands. Independent SR6 replay accepted all 2,520 commands at recorded timing. Remote authenticated browser playback and installed NixOS remain open. [Stash VR evidence](../parity/evidence/stash-videojs-vr-linux/README.md)

### Device profiles and disarmed recovery

Native Linux ran a persisted custom axis and alias through real mpv and three-digit Serial TCode. An axisless profile retained its settings with Serial and TCP outputs disarmed. The Device settings accepted a friendly-name edit and preserved the saved default after focus and blur. Independent native review also exercised profile cloning, alias and axis edits, clipboard import, and deletion. A follow-up fixed edits lost when closing Device Settings directly and verified immediate exports, cloning and persistence without changing untouched values. Matched original visuals, installed NixOS and hardware remain open. [Device profile evidence](../parity/evidence/device-profiles-linux/README.md) · [Editor follow-up](../parity/evidence/device-edits-linux/README.md)

### Initial script catalog streaming

The initial search now publishes complete directory batches before unrelated libraries finish. The compact candidate popup lists represented axes and can append incoming groups while open. Native real-mpv and Serial smoke passed the grouped and keyboard workflows. The unchanged SR6 emulator replayed 38,288 commands. Single-root traversal, refresh publication, a delayed-result test with the popup held open, and installed NixOS remain open. [Script catalog evidence](../parity/evidence/streamed-catalog-linux/README.md)

### Current media and script labels

The toolbar retains its 36px height while showing both filenames. The independent native review verified real mpv replacement, disconnect and long tooltips that wrap inside the compact window. The unchanged SR6 emulator replayed all 3,336 commands. Matched final-version visuals and installed NixOS remain open. [Front-panel evidence](../parity/evidence/front-media-linux/README.md)

### Native light and dark themes

The reviewed Theme settings restored the compact swatches, color picker, hue, adjustments and Reset workflow. Independent native testing checked dark presentation, saved preferences, Device warnings and aliases, axis indicators, light layout and reset. Earlier dark rendering defects and an unexplained launch timeout remain in the evidence. Installed NixOS, assistive technology and broader matched visual states remain open. [Theme evidence](../parity/evidence/theme-linux/README.md)

### TCode release and threshold shortcuts

Native Serial and UDP passed Button Release and Axis Threshold through the native C# runtime and application restart. Independent GUI review verified capture and assignment, same-name button and axis separation, exact decimal persistence, invalid input recovery and unchanged Button Press behavior. Installed NixOS, Axis Drive and Offset, OS input and matched original settings visuals remain open. [TCode gesture evidence](../parity/evidence/tcode-gestures-linux/README.md)

The focused installed package passed Serial and UDP dispatch and restart persistence as UID 1000. Independent SR6 replay verified 127,374 Serial commands. The package predates Theme integration, and this UDP fixture did not retain outgoing datagrams. [Installed gesture evidence](../parity/evidence/tcode-gestures-linux/installed-nixos/README.md)

### Remember window location

The General setting saves and restores the exact X11 client position across a normal close and restart. Turning it off clears the saved position and centers the next window. The independent review found a low-contrast checkmark in the first build, and the corrected build uses the application’s Material checkbox. Wayland placement is delegated to the compositor. The rest of the General tab and installed NixOS verification remain open. [Native location evidence](../parity/evidence/window-location-linux/README.md)

### Resizable shortcut action lists

The Actions tab now divides its available height between assigned actions and search results. Independent native X11 review passed both pointer limits and keyboard adjustment, with both action rows visible. The same build passed real Serial gesture replacement, original C# action dispatch into mpv and toggle persistence. The unchanged emulator replayed 27,906 commands. Matched final-version visuals and installed NixOS remain open. [Shortcut split evidence](../parity/evidence/shortcut-split-linux/README.md)

### Native Web source

Native Chromium playback reached exact Serial targets after a seek and explicit pause. A cross-site navigation changed the current video and selected a fresh script. Independent SR6 replay accepted all 4,578 commands. The host fixture used sandbox-disabled Chromium on owned loopback content. The default sandboxed browser also passed the installed NixOS test as UID 1000. Independent replay accepted all 47,856 guest commands. Browser responsiveness, multi-tab and provider support, the embedded experience, and matched visual parity remain open. [Browser evidence](../parity/evidence/web-linux/README.md)

### Always on top

Native X11 now applies the General stacking preference immediately and restores it on restart. Independent Openbox review confirmed the actual ordering with a fully overlapping second client. Settings remained above its parent after external focus. The same test disabled both preferences and rechecked default centering. Wayland stacking is controlled by the compositor. Installed NixOS and the complete General layout remain open. [Stacking evidence](../parity/evidence/window-stacking-linux/README.md)

### Native Button Click shortcuts

Independent review edited the count and quiet interval through GPUI, then triggered the expected C# action over both Serial and UDP before and after restart. An interleaved-transport reconnect regression resets stale state. The maintained Serial capture replayed 7,248 commands in the unchanged SR6 emulator. Matched Shortcut visuals and the installed NixOS revision remain open. [Button Click evidence](../parity/evidence/tcode-click-linux/README.md)

### Native Button Hold shortcuts

Both native transports passed OnRelease and WhileHolding, including lower and upper timing limits, duplicate frames and restart. Independent GPUI review confirmed the exact saved durations, the disabled Maximum field in WhileHolding, and cancellation when Serial disconnects mid-press. The unchanged SR6 emulator replayed 10,110 commands. Matched Shortcut visuals and the installed NixOS revision remain open. [Button Hold evidence](../parity/evidence/tcode-hold-linux/README.md)

### Installed Chromium and X11 window preferences

The combined `3b489ff` package passed installed Chromium playback through Serial and the X11 placement and stacking workflow under UID 1000. Independent SR6 replay accepted all 41,910 Web commands. The integrated run remains on hold after a Nix store registration error and an independent mpv query timeout in the C# shortcut retest. [Installed results and failure evidence](../parity/evidence/installed-combined-3b489ff/README.md)

### Axis Drive and typed C# action delivery

The native GPUI editor and helper passed real Serial capture, exact typed Axis Drive data, compatible action filtering, numeric argument editing and restart in independent review. Both maintained native transports carried exact gesture bits, including negative zero. The unchanged SR6 emulator replayed 11,172 Serial commands. The remaining typed contracts, Axis Offset, installed NixOS for this revision, and matched original visuals remain open. [Axis Drive evidence](../parity/evidence/axis-drive-linux/README.md)

### Shortcut Settings close lifecycle

Independent review sent a real Serial gesture immediately after both X11 close routes. The assigned C# action ran once and a newly opened editor retained its own capture. The same native candidate passed persisted shortcut restart with the unchanged C# sample after an injected mpv verification timeout. The earlier installed failure remains open for a guest rerun. [Settings close evidence](../parity/evidence/shortcut-settings-close-linux/README.md)

### Native Axis Offset shortcuts

Both native transports delivered exact typed repeats and stopped them at neutral, on opening Settings, and on disconnect. Independent review captured Serial input through GPUI, edited both modes and the percentage controls, verified callbacks after closing Settings, and checked persisted settings. The clipped card found in the first review was corrected and retested. The unchanged SR6 emulator replayed 17,130 commands. Installed Axis Offset and complete matched Shortcut visuals remain open. [Axis Offset evidence](../parity/evidence/axis-offset-linux/README.md)

### Live C# shortcut action revalidation

Independent review saw the same open Settings window update during plugin registration, removal and re-registration. A real Serial gesture ran the restored action once. Callback loss invalidated the actions, retired the helper, showed its fault and preserved the saved bindings. This covers the revalidation part of the final Settings changes. Installed NixOS for this revision remains open. [Action catalog evidence](../parity/evidence/plugin-action-catalog-linux/README.md)

### Installed C# shortcut playback and store registration

The shared-store NixOS guest registered the exact installed `d8b4f21` package. The unchanged author plugin passed Serial rebinding, disabled state and numeric settings across restart, real mpv seeks and exact TCode playback. Independent replay accepted 263,562 commands. The aggregate run retained separate Serial and UDP Click/Hold failures, and the revised fixture is being retested. [Installed shortcut evidence](../parity/evidence/installed-shortcut-d8b4f21/README.md)

### Native X11 window resizing

General enables interactive height resizing at the original fixed orientation widths. Native tests verified manual height across restart, the return to automatic fitting, prior window preferences and live mpv/Serial through orientation changes. Independent review confirmed that the first three General rows match the original 18 px spacing. Complete General dialog visuals, Wayland and installed NixOS on this revision remain open. [Window resize evidence](../parity/evidence/window-resize-linux/README.md)

### Installed native shortcut and live action catalog at e49e138

Independent installed NixOS review passed the unchanged C# shortcut workflow and live action catalog. The SR6 emulator replayed 244,656 shortcut commands and 27,234 catalog commands. Both other TCode sessions reached post-Settings dispatch and exact typed data, then exceeded the combined retirement fixture's deadline before restart. [Installed e49e138 evidence](../parity/evidence/installed-plugin-e49e138/README.md)

### Installed TCode gesture retirement and restart

The revised fixture passed both Serial and UDP on the exact installed `e49e138` package. Independent review verified that Hold disconnected before its deadline and no retired action ran. It also verified restarted Axis Offset retirement, exact typed values including signed zero, and saved shortcuts. The unchanged SR6 emulator accepted all 216,078 recorded Serial commands at original timing. [Retirement evidence](../parity/evidence/installed-tcode-retirement-e49e138/README.md)

### Native error presentation

General persists all three error display choices. The desktop queues duplicate notifications, retains unseen messages across minimization, and opens a copyable details view. Independent review restored the window after 11 seconds, copied the queued second error and returned to the workspace with one dismissal. The same build passed compact layout and real mpv playback through Serial after a multi-script drop. Complete General and modal visuals, unrelated modal arbitration, and installed NixOS stay open. [Error presentation evidence](../parity/evidence/error-display-linux/README.md)

### Native X11 keyboard shortcuts

The Shortcut editor captures and persists global X11 chords with left and right modifiers. Independent review verified real C# dispatch with another client focused, held Control across the Settings close, live XKB repeat changes, and six ordered release trials without continuing repeats. The integrated binary also passed Serial and UDP gesture regressions and real mpv playback through native script drag and drop. Wayland, alternate active layouts, physical hotplug, matched Shortcut visuals and installed NixOS stay open. [Keyboard evidence](../parity/evidence/keyboard-x11-linux/README.md)

### Native General logging

General changes the log level live and persists its independent UI and settings diagnostics controls. The native fixture verified the UTC log on XDG state, startup rotation, and a single diagnostic for a malformed script with notifications disabled. Installed NixOS, adapter and plugin log coverage, and the whole General visual review remain open. [Logging evidence](../parity/evidence/general-logging-linux/README.md)

### Native X11 mouse shortcuts

The native desktop captures buttons, wheel and pointer motion. Users can edit the mouse and wheel zones and update rate in Input. Independent review exercised real gesture capture, managed action assignment, Settings cancellation and restart. Changing the vertical wheel zone from 20 to 8 changed the measured absolute sample from 0.55 to 0.625 exactly. The exact integrated build passed the maintained typed edit, keyboard, logging and real mpv-to-Serial drag-and-drop workflows. Physical smooth scrolling, hotplug, Wayland, gamepad, whole Input visuals and installed NixOS for this revision stay open. [Mouse evidence](../parity/evidence/mouse-x11-linux/README.md)

### Installed NixOS keyboard and drag-and-drop

The exact `8b363cb` package passed native global X11 shortcuts through C# and real mpv playback with multi-file drag-and-drop to Serial. Independent replay accepted all 16,188 TCode commands. The separate installed error workflow reached its corrected hover and duplicate checks, then failed after minimization. A subsequent fixture held the second read until the window was minimized and passed against the same packaged binary on the host. That run remains in the historical evidence. [Installed evidence](../parity/evidence/installed-keyboard-xdnd-8b363cb/README.md)

The focused installed error retest subsequently passed on the same package. Independent review verified that the queued error appeared after active restore, Show opened its details, a second error reused the dialog, and Dialog and None persisted across restart. The earlier failures remain in the evidence. [Installed error retest](../parity/evidence/installed-keyboard-xdnd-8b363cb/errors-restored/review.txt)

### Compact General Settings panel

The native General page matches the original 500 × 275 content area and dense control grouping at 96 DPI. It opens focused, remembers the active tab within a session, and restores focus to each selector after Escape. Independent review passed settings, keyboard and the default visual match with minor deviations. The exact integrated build also passed real mpv and Serial, portable C# shortcut and catalog, and notification, logging and pointer regressions. Full Settings visuals and installed NixOS on this revision remain open. [General panel evidence](../parity/evidence/general-panel-linux/README.md)

Native Weston now displays the full main and Settings frames. Independent review exercised actual Settings resizing, the restored last General control and dialog ownership. The same build preserved the accepted X11 General screenshot and passed real mpv and Serial orientation changes. [Wayland sizing evidence](../parity/evidence/wayland-window-size-linux/README.md)

### Built-in media shortcuts

Native shortcuts assign and edit play/pause, seek and A–B loop operations using the shared Settings catalog. Independent review verified that typing 75% persists 0.75, the playback owner respects chained clear and cycle actions, and real mpv and bounded Serial output follow the commands. The unchanged C# sample passed the same-build regression after a position-callback timeout in the first run. Other built-in action families, complete Settings visuals and this revision's installed NixOS run remain open. [Media shortcut evidence](../parity/evidence/native-media-shortcuts-linux/README.md)

Absolute and relative script offset actions and numeric loop endpoints passed further native mpv and Serial testing. Independent review verified fractional offset persistence through restart. The maintained test also verifies that playing past the numeric endpoint sends a second exact seek. [Offset and loop evidence](../parity/evidence/media-script-offset-loop-linux/README.md)

Absolute and relative playback speed passed with real mpv and unchanged OpenFunScripter. The relative action used the rate reported by the peer after an external change. Independent SR6 replay accepted both native Serial traces. [Speed evidence](../parity/evidence/media-speed-linux/README.md)

### Installed compact General and mouse workflows

The exact c81cc84 package passed native General orientation during live mpv and Serial, logging, error restoration, and global X11 mouse input through the C# helper. Independent SR6 replay accepted 18,966 commands at recorded timing. After the initial keyboard test failed, an isolated retest on the same package passed global X11 chords, repeat and release ordering, capture and restart. [Installed NixOS audit](../parity/evidence/installed-general-input-c81cc84/README.md)

### Dated settings upgrades and private backups

The native desktop upgrades the earlier Rust schema and imports General settings from the authentic Windows profile while preserving original bytes. Independent testing verified that competing starts produce one exact private archive, a later desktop save survives restart, and malformed input and failed writes preserve the existing profile. Broader original settings import and installed NixOS on this revision remain open. [Settings evidence](../parity/evidence/settings-migration-linux/README.md)

### Compact Input and Linux controllers

The RawInput and XInput settings pages preserve the compact original control placement. Independent review passed the exercised controls, matched default states and saved numeric values. A booted NixOS diagnostic verified two kernel controllers, independent repeat, exact typed C# axis gestures, Hold completion and hot unplug cancellation. [Input and controller evidence](../parity/evidence/compact-input-gamepad-linux/README.md)

The release-built NixOS package passed the installed mpv and Serial shortcut workflow, profile upgrade and a focused controller retest. Independent SR6 replay accepted 58,644 commands. The first aggregate run failed while opening Input settings, and the focused guest screenshots retained stale content. Broader physical-controller mappings and installed visual acceptance remain open. [Installed package evidence](../parity/evidence/installed-media-migration-input-linux/README.md)

The Linux controller backend now emits thumbstick direction buttons and preserves held chord members across direction changes. Kernel uinput and native C# verified both diagonal press and release sequences across restart. The chosen Linux activation threshold and the diagnostic packaging limits are recorded with the results. [Thumbstick evidence](../parity/evidence/controller-thumb-buttons-linux/README.md)

Separate RawInput and XInput settings control Trace records for accepted gestures. Independent X11 and NixOS diagnostic tests verified enable, persistence, disable and continued controller dispatch with logging off. [Input logging evidence](../parity/evidence/input-logging-linux/README.md)

The stock x86_64 NixOS package at `d42f786` passed focused real mpv and Serial playback, private profile migration, and native C# controller input with direction, trace and unplug checks. Independent SR6 replay accepted 81,750 commands at their captured timing. The current XInput panel rendered successfully in the guest. [Stock package evidence](../parity/evidence/installed-stock-d42f786/README.md)

### Shortcut and action clipboard

The shortcut editor can copy and paste whole bindings or their assigned actions. An independent native X11 client verified external clipboard imports, atomic validation, exact round-tripping of disabled and unavailable actions, signed zero and restart persistence. The independent visual review kept the three-card Settings layout and accepted the compact controls for this milestone. [Clipboard evidence](../parity/evidence/shortcut-clipboard-linux/README.md)

The script-load shortcut shares the manual file parser and waits for the playback owner before continuing an assigned action sequence. Independent native review verified the exact mpv seeks and bounded Serial output across restart, rejection without a chained seek, explicit assignment to an initially empty linked and locked axis, and the legacy C# numeric editor. [Script shortcut evidence](../parity/evidence/script-shortcut-linux/README.md)

The stock NixOS package at `dd98921` passed the clipboard persistence and four-session script-load tests. The independent SR6 replay accepted 97,530 commands at their recorded timing. The reviewer kept settled Settings counts and post-load script labels and heatmaps open because the screenshots showed earlier paint states. [Installed shortcut evidence](../parity/evidence/installed-stock-dd98921/README.md)

### MPC HTTP fixture

Native Linux exercised the compact MPC card using the peer's original HTTP variables and commands. Independent review verified safe item replacement, signed C# seeks, Windows Unicode paths, reconnect after a slow response and saved endpoint recovery. The SR6 emulator accepted 14,106 recorded commands. Real peer and matched visual verification remain open. [MPC evidence](../parity/evidence/mpc-http-linux/README.md)

### Chapter and bookmark shortcuts

Native shortcuts seek by name, index, next or previous chapter and bookmark. The playback owner uses the first available collection for each marker type and the original relative boundaries. Independent X11 review verified all eight mpv commands, bounded Serial output, integer editor and clipboard validation, and the legacy C# numeric editor. [Marker shortcut evidence](../parity/evidence/marker-shortcuts-linux/README.md)

### Focused Wayland keyboard shortcuts

The native Wayland stream now captures and dispatches focused chords, including left and right modifiers, held chord members and compositor-timed repeat. Independent Weston review verified focus loss, a pending Hold cancellation and exact capture across restart. The corrected build passed controlled keyboard removal and rebind over a real Weston connection and preserved the X11 global workflow. Background shortcut and installed checks remain open. [Focused Wayland evidence](../parity/evidence/focused-wayland-keyboard-linux/README.md)

### Axis Sync shortcuts

The four Sync and Cancel actions use the playback owner for per-axis and all-axis changes. Independent native X11, mpv and Serial testing confirmed target selection, clearing and restart. Legacy numeric C# actions preserved exact values. An SR6 emulator replay passed all 15,408 commands at their recorded timing. [Independent review and evidence](../parity/evidence/axis-sync-shortcuts-linux/README.md)

### Stock NixOS MPC, marker and Wayland workflows

The installed x86_64 package at `1b19db1` passed all three focused guest tests and 184 package checks. Independent review verified the packaged executable and guest fixture provenance, eight exact chapter and bookmark seeks through real mpv, MPC HTTP fixture control and local script mapping, and Right Ctrl+F8 across a native Weston restart. The SR6 emulator replayed all 150,114 recorded commands at their original timing. Settled MPC and marker visuals and a real MPC-HC/BE peer remain open. [Independent stock review](../parity/evidence/installed-stock-1b19db1/REVIEW.md)

### Axis script Clear and Reload shortcuts

The original Clear and Reload shortcut actions use the same operations as the axis controls and accept an explicit target axis. Independent testing verified that the selected tab and unrelated scripts stay intact, locked scripts are preserved, and Reload reads the updated local script. A real C# helper preserved both legacy numeric actions, including signed zero. Independent SR6 replay passed all 1,668 commands in the extended three-axis test. [Independent review and evidence](../parity/evidence/axis-script-shortcuts-linux/README.md)

### Settled MPC and marker captures

The exact packaged executable passed stronger host fixtures. MPC media replacement retained the reported 21-second clock and showed the new chapter and matching script cursor. The marker test now captures the painted chapter-name field and final bookmark cursor. Both captures passed the SR6 replay. The stronger checks still need a guest run. [Settled captures and traces](../parity/evidence/mpc-marker-settled-linux/README.md)

### Targeted axis toggle shortcuts

Native keyboard and Serial bindings can toggle script lock, inversion, the speed limit, auto-home, and auto-home inside a script for a configured axis. Independent testing verified per-axis settings and inversion motion, exact numeric C# compatibility, and 2,496 TCode commands through the SR6 emulator. The same build passed against the real OpenFunscripter peer and replayed all 11,352 recorded commands. [Axis toggle review and evidence](../parity/evidence/axis-toggle-shortcuts-linux/README.md)

### Per-axis Bypass controls

The compact motion toolbar exposes the original three switches and aggregate controls. An independent native review tested the popup, four Toggle shortcuts and settings persistence with real mpv and Serial. The review found and verified a fix for duplicated Polled motion on unrelated axes. The SR6 emulator accepted all 2,136 captured commands. Paired Windows captures, installed NixOS, physical hardware and the Set shortcut variants remain open. [Bypass review and evidence](../parity/evidence/axis-bypass-linux/README.md)

### Motion provider selection and Common settings

The native Motion popup offers the four original provider choices and the compact common settings card. Independent review verified exact persisted values, paused and scriptless updates, 37% blend, gap thresholds, moving-axis gating, rejected self-input and explicit clearing through real mpv and Serial across restart. The pinned SR6 emulator accepted 10,182 fixed provider commands and 36 Polled Bypass commands. The NixOS fixture is wired into the test suite. Provider-specific editors and shortcuts, paired Windows captures, installed testing and physical hardware remain open for this milestone. [Independent review and evidence](../parity/evidence/motion-provider-common-linux/README.md)

### Pattern and Random motion providers

The native Pattern editor exposes the six waveforms. Both panels use the shared speed and range controls, including interval drag, percentage feedback and keyboard or held numeric steps. Random exposes its three original numeric parameters and an independent click-to-refresh preview. Independent real mpv and Serial testing verified exact settings across restart, one-second Square plateaus at 200% speed, bounded Random output and 11,712 SR6 commands. The Looping Script and Custom Curve editors, provider shortcuts, paired Windows visuals and installed verification for this revision remain open. [Independent review and evidence](../parity/evidence/motion-provider-details-linux/README.md)

### Stock NixOS motion controls and settled playback states

The stock x86-64 package at `b4f1313` passed 187 checks and four focused workflows under an ordinary NixOS user. Independent review verified the exact package and guest artifacts, Common provider preferences across restart, Bypass and script reload through real mpv, MPC HTTP replacement at 21 seconds, and all eight marker seeks with the final painted cursor. Timed SR6 replay accepted all 212,844 captured commands. Paired Windows visuals, a real MPC peer and physical serial hardware remain open. [Independent installed review](../parity/evidence/installed-stock-b4f1313/REVIEW.md)

### Looping Script motion provider

The native panel loads a funscript through the platform file picker, keeps its read-only name and path, and exposes interpolation, speed and range. Independent testing verified L0-first multi-axis selection, supported-axis fallback, Unicode paths, request ordering and exact settings across restart. Invalid or canceled replacements preserved both running waveforms. The guarded missing-file case held the configured default from the first serial frame, and the pinned SR6 emulator accepted all 21,012 recorded commands. The original filename filter, CJK font fallback in the test environment, paired Windows captures, provider shortcuts, installed testing of this revision and physical devices remain open. [Independent review and evidence](../parity/evidence/looping-motion-provider-linux/README.md)

### Custom Curve motion provider

The native panel exposes the compact editable curve and live scrubber, interpolation, duration, speed, range, Loop, Reset and the conditional Sync on end control. Independent native testing verified point edits, protected and clamped endpoints, duration shrink, exact persistence and one-cycle and repeated output through real mpv and Serial. The reviewer measured 38 intermediate TCode positions on each synchronized return and an immediate return with synchronization disabled. The pinned SR6 emulator accepted all 21,354 commands in the final strict and boundary traces. Paired Windows visuals, installed testing of this revision and the provider shortcut registrations remain open. [Independent review and evidence](../parity/evidence/custom-curve-motion-provider-linux/README.md)

### Targeted Bypass Set shortcuts

The four original explicit Bypass actions expose a compact target and checkbox editor. Independent native testing verified editor persistence, mixed external X11 clipboard data, the same-name C# numeric callbacks and fixed and Polled Serial output through real mpv. Repeated assignments kept their existing ramps. The pinned SR6 emulator accepted 6,378 independently recorded commands. Installed verification for this executable, paired Windows views and hardware remain open. [Independent review and evidence](../parity/evidence/axis-bypass-set-linux/README.md)

### Axis boolean and all-axis lock shortcuts

The native editor and playback owner handle the remaining nine targeted boolean setters, provider and link toggles, and both all-axis lock actions. Independent real mpv and Serial testing verified true and false assignments, inversion of mixed lock states, priority link switching, persistence, exact legacy C# arguments, and 2,094 timed SR6 commands. In Polled mode, inversion reissued the affected ramp and lock-only changes preserved ramps. The established targetless-priority behavior still needs comparison with the original runtime. Paired Windows controls, installed results for this revision and hardware remain open. [Independent review and evidence](../parity/evidence/axis-boolean-shortcuts-linux/README.md)

### Targeted axis numbers and offsets

The twenty native numeric actions configure per-axis script offset and scale, smart-limit target, both speed-limit units, auto-home timing and target, and provider blend and gap duration. Independent real mpv and Serial testing covered catalog assignment, original minimums and units, owner-ordered offsets, regenerated in-place text, detailed persistence and exact legacy C# values. Zero seconds per unit persisted as the original unlimited ceiling and survived restart with speed limiting enabled. The pinned SR6 emulator accepted all 4,344 independently recorded commands. A maintained GUI fixture runs through CI and is wired into the NixOS suite. Individual active modifier trajectories, Polled mode and matched Windows and installed evidence for this executable remain open. [Independent review and evidence](../parity/evidence/axis-numeric-shortcuts-linux/README.md)

### Installed NixOS provider and Bypass verification

Independent review verified the stock x86-64 package at `19f584e`, all 190 package checks and four ordinary-user workflows across two native NixOS guests. Bypass Set, Pattern and Common settings, and Looping Script passed in the original run. An isolated Custom Curve retry used the same package after correcting the fixture to distinguish its popup from the Serial card. The pinned SR6 emulator replayed all 247,800 commands from the passing motion workflows. Advanced Random motion, paired Windows views, a production portal and physical hardware remain open. [Installed review and original failure evidence](../parity/evidence/installed-stock-19f584e/README.md)

### Axis value transitions, Drive and Skip Gap

The original transition Set, Offset and Drive, provider blend Drive, and Skip Gap actions now use native shortcuts and the playback owner. Independent testing verified separately persisted settings, relative append, both axis gesture modes, standalone Serial after correcting source routing, exact legacy C# arguments and real mpv gap selection. The pinned SR6 emulator replayed all 4,722 independently recorded commands. Installed results for this executable and matched original Windows states remain open. [Independent review and evidence](../parity/evidence/axis-drive-shortcuts-linux/README.md)

### Axis choice shortcuts

The six original choice actions configure interpolation, smart-limit mode and input, script links, and motion provider selection and input. Independent native verification exercised the two fields across restart and checked real mpv and Serial motion, same-target link reload, unknown provider clearing, exact legacy C# callback values and focused Polled behavior. The pinned SR6 emulator accepted 3,598 independently recorded commands. A live source replacement during the Link handoff, matched Windows dialogs and installed evidence for this revision remain open. [Independent review and evidence](../parity/evidence/axis-choice-shortcuts-linux/README.md)

### Smart-limit curve shortcuts

The original Smart Limit Points action uses the native point editor and preserves the shortcut draft independently of the active axis curve. Independent real mpv and Serial testing verified point editing, clipboard, grouped assignment, persistence, unrelated Polled ramps and the direct editor regression. The pinned SR6 emulator accepted all 4,233 independently recorded commands. Installed testing for the exact revision and matched Windows states remain open. [Independent review and evidence](../parity/evidence/smart-limit-shortcut-linux/README.md)

### Common motion provider shortcuts

All 36 original speed and range endpoint actions retain independent provider settings, absolute and relative TCode gestures, reversed ranges and exact legacy C# scalar dispatch. Changed properties sync the target without restarting the provider phase. Independent native review checked all registrations through real Serial and replayed 5,988 commands with the pinned SR6 emulator. The native CI and NixOS fixture exercises active Pattern motion and persistence across restart. Provider-specific shortcuts and matched Windows, installed NixOS and hardware results for this revision remain open. [Independent review and evidence](../parity/evidence/provider-parameter-shortcuts-linux/README.md)

### Installed numeric, Drive, choice and Polled workflows

The stock x86-64 NixOS package built from `1bd3d76` passed 193 package checks and all four targeted workflows as an ordinary user. The independent review verified the installed binary and replayed 232,776 Serial commands at recorded timing on the pinned SR6 emulator. The Drive fixture reached the exact Serial target with mpv disconnected, and the Polled fixture verified timing and restart. The matched original visuals, physical devices and newer executable revisions remain open. [Installed evidence](../parity/evidence/installed-stock-1bd3d76/README.md)

### Provider-specific choice, file and curve control shortcuts

Eight original actions now configure Pattern waveform, Looping Script file and interpolation, and Custom Curve interpolation, duration, looping and Reset. The path dialog preserves both field edit orders. Independent native review checked target-only sync, exact legacy C# arguments, and 5,466 timed SR6 commands. That checkpoint retained the previous running loop when the replacement file was unavailable. [Independent review and evidence](../parity/evidence/provider-specific-shortcuts-linux/README.md)

The follow-up matches the original missing-file shortcut. It stores the resolved path, clears the loop, holds its last sample, and continues the shortcut group. Native X11 with real mpv and a Serial PTY verified the following seek, the held value across a full former loop cycle, and recovery after restart. Installed testing of this revision remains open. [Regression evidence](../parity/evidence/looping-script-failure-linux/README.md)

### Custom Curve Points shortcut

The native dialog shares the 300×150 curve editor, clips points outside a committed shorter duration and keeps the draft separate from live motion. Independent real mpv and Serial review verified the original defaults, grouped motion, targeted sync, restart and exact C# fallback. The corrected build retained all outstanding Polled ramps. Independent SR6 replay passed 4,752 commands. Matched native Windows visuals, hardware and installation for this revision remain open. [Independent review and evidence](../parity/evidence/custom-curve-shortcut-linux/README.md)

### Random provider shortcuts

The original Octaves, Persistence and Lacunarity shortcut controls configure the targeted Random generator independently. Native playback holds the last value through a lattice-domain failure and resumes when valid parameters return. The direct panel keeps its original 1–8 edit range. The shortcut permits up to 256 octaves to bound work on the real-time loop. Original shortcut counts above that limit are a known difference. The parent and independent tests used real mpv, kernel Serial and the pinned SR6 emulator. Provider configuration and reset actions for dormant or bypassed providers now preserve outstanding Polled ramps. [Independent review and evidence](../parity/evidence/random-provider-shortcuts-linux/README.md)

### Installed provider shortcut workflows

The stock x86-64 NixOS package at `cdfaf0c` passed 194 package checks and three focused native workflows as an ordinary user. Smart Limit and common provider shortcuts passed in the first guest. Provider-specific actions passed on the identical installed package after the fixture was corrected to sample a settled Square cycle. The pinned SR6 emulator accepted 251,802 commands at recorded timing. The original failed test and its wire evidence are preserved. [Installed evidence](../parity/evidence/installed-stock-cdfaf0c/README.md)

### Independently indexed Serial targets

Serial supports multiple simultaneous native targets with separate settings, timing, input ownership and saved selection. Independent real mpv and kernel PTY testing covered two Polled targets, a Fixed and Polled pair, removal and fresh reuse of index 0, an unaffected held shortcut on index 1, restart, legacy single-target settings and an eight-tab overflow. The pinned SR6 emulator accepted 5,106 independently recorded commands. Full output instance coverage and matched Windows visuals remain open. [Independent review and evidence](../parity/evidence/indexed-serial-linux/README.md)

The stock installed x86-64 package from `d5dd19f` passed all 195 package checks and both ordinary-user desktop cases. Independent review verified exact source and package provenance and replayed 68,382 commands at recorded timing across concurrent Fixed and Polled targets and the legacy Polled target. Windows multi-port profile migration, physical devices and newer executable revisions remain open. [Installed evidence](../parity/evidence/installed-stock-d5dd19f/README.md)

### Compact Serial settings and automatic connection

Each Serial target has its own Auto-connect and advanced line settings. The compact port chooser, shared Serial expansion, timing popup, and individual and whole-range drag passed paired review. The expanded Linux window was one pixel taller than the original at 96 DPI. An independent run verified native kernel settings and exact Polled output while the Fixed port was stalled by XOFF. Both connections closed in 76 ms even when the Fixed target used an infinite timeout. The maintained playback workflows, workspace checks and two emulators passed. The Add Output menu, friendly port metadata, Connect admission during refresh, expansion across output types, installed testing of this revision and physical hardware remain open. [Independent and maintained evidence](../parity/evidence/compact-serial-linux/README.md)

### Compact Add Output chooser

Independent native testing verified the eight original choices, pointer and keyboard activation, arrow-key focus containment, Tab and Shift+Tab wrapping, and Escape focus restoration in both layouts. The horizontal Windows and Linux menus are both 87×307 px at 96 DPI. The Linux menu appears 1 px farther right and 8 px lower. Indexed Serial, TCP and UDP completed their retained workflows, and the SR6 emulator accepted 7,738 timed commands from the four recorded streams. Duplicate targets beyond Serial and installed testing of this revision remain open. [Review and original failures](../parity/evidence/add-output-chooser-linux/README.md)

### Native USB Serial discovery

The chooser displays the USB product, manufacturer and device ID. An independent controlled sysfs test selected a by-id alias and used it to reopen a real PTY after restarting GPUI. Manual and automatic connection stayed blocked during enumeration. Removal and shutdown reaped blocked discovery children in 26 ms each, and automatic connection resumed after the discovery timeout. The independent SR6 emulator accepted 2,646 timed commands. USB devices without a by-id alias still save a numeric tty path. Renumbering those devices, physical USB and a paired populated Windows menu remain open. [Review and native captures](../parity/evidence/serial-discovery-linux/README.md)

### Explicit media control and Auto Skip shortcuts

The native editor configures explicit Play/Pause, media path and all three Auto Skip actions. Independent playback verified duplicate Play/Pause suppression, escaped Unix paths, script assignment, grouped Internal load, speed and play, and stable offsets across restart. Direct entry in the Auto Skip popup visibly snapped to tenths. The independent SR6 emulator accepted 25,218 timed commands. The existing managed mpv actions passed their real playback regression. Paired shortcut editor visuals, Web runtime and installed testing of this revision remain open. [Independent review and earlier failures](../parity/evidence/explicit-media-shortcuts-linux/README.md)

### Installed NixOS compact Serial checkpoint

The stock `ba6ecc9` package passed 198 checks and three native desktop workflows under UID 1000. The guest verified real mpv, Serial range and timing edits, indexed Fixed and Polled connections, removal, restart, and the old single-port profile. The pinned SR6 emulator accepted all 755,250 commands at the recorded timings. Nix registered the package. Nix could not register the completed guest test result after a SQLite error, so the outer integration command remains failed. Independent review verified all 82 runtime artifacts and normal guest teardown. [Installed evidence and both build failures](../parity/evidence/installed-stock-ba6ecc9/README.md)

### Shared expansion across output types

All eight output cards now inherit one expanded state, as in the original. Independent native testing verified switching tabs, adding and removing targets, and restoring expanded and folded settings. Profiles written before the change read the selected output's old flag, including indexed Serial. Real TCP playback, reconnection and endpoint persistence passed after switching between TCP and Serial. Duplicate targets beyond Serial, paired Windows mixed states and an installed test of this revision remain open. [Review and negative control](../parity/evidence/shared-output-panel-linux/README.md)

### Loop, Sync, named shortcuts and source connections

The native editor exposes both paired loop actions, Sync duration and reason flags, and named shortcut enable and toggle. Independent review exercised 15 editor cases, including long labels, exact numeric persistence, and clearing Media Path without disconnecting mpv. Real playback verified signed loop offsets, seek blending, and first-match shortcut selection. Source Connect, Disconnect and Toggle use the current ownership transition and preserve the selected source tab. Independent testing held a real MPC-HC status request open, verified the next shortcut stayed queued, and then exercised the replacement source and clean retirement. Paired Windows states, a wider peer matrix and installed testing of this revision remain open. [Independent reports and maintained playback](../parity/evidence/loop-sync-source-shortcuts-linux/README.md)

### Matched provider dialog visuals

The first native 96 DPI comparison identified material differences in provider dialog dimensions, numeric field treatment, the script filename width and Advanced Random density. The corrected executable passed all ten matched Windows 1.32.1 states. The compact numeric fields use the original right-aligned value and adjacent spin buttons. The script input grows from 190 to 340 pixels, and Custom Curve retains its 300×150 plot and original filled handles. The maintained motion workflows and 300 workspace tests passed on the corrected build. Comparative menus, help tooltips, Serial and the full visual gate remain open. [Paired evidence](../parity/evidence/provider-visual-96dpi/README.md)

### Independently indexed network targets

UDP, TCP, WebSocket and Pipe save separate settings and connection state for each instance. The native duplicate TCP workflow used real mpv and separate streams through live removal, index reuse and restart. Independent review verified duplicate UDP input ownership and pending WebSocket retirement. The pinned SR6 emulator accepted 33,451 commands across the eight successful recordings. Duplicate Pipe traffic, original mixed tab order, per-instance actions, matched Windows visuals and the installed NixOS revision remain open. [Native and independent evidence](../parity/evidence/indexed-network-output-linux/README.md)

### Unchanged legacy ManagerBridge

GPUI loads the pinned community C# plugin with the native helper. The independent workflow verified synchronous script assignment and clearing, exact mpv-to-Serial targets, assignment retention after plugin removal, and ordered repository notifications. The maintained fixture uses the regular profile lookup and verifies a separate UTF-16 script. Shared plugin objects, combined video and script switching, thread-affine dispatch, original Windows and installed NixOS comparisons remain open. [Maintained and independent evidence](../parity/evidence/plugin-manager-bridge-linux/README.md)

### Mixed output chronology and selection

New tabs appear in creation order even when they reuse a lower index. Closing the active tab selects its previous neighbor, or the next tab if it was first. Independent native testing verified malformed profile normalization, restoring an offscreen selection, and clicking a clipped header to reveal it fully. The indexed Serial and TCP workflows still preserved separate settings, motion and workers through restart. Paired Windows mixed states and installed testing of this revision remain open. [Chronology evidence](../parity/evidence/ordered-output-tabs-linux/README.md)

### Independently indexed File recording

Two native File outputs captured the same real mpv playback with distinct folders, formats and axis ranges. Removing the first finalized its Funscript while the CSV worker kept recording. Restart restored the remaining settings and selected index. Independent review verified late folder-picker ownership and safe rollback of a filename collision while another recorder stayed live. Paired Windows visuals and installed testing of this revision remain open. [Recording and adversarial evidence](../parity/evidence/indexed-file-output-linux/README.md)

### Independently indexed Buttplug.io targets

Two published Intiface engines received real mpv-driven motion with separate mappings, ranges and intervals. The remaining output kept its settings and session through removal of its sibling, and retained its mapping after restart. Independent review canceled an actual pending WebSocket handshake, reused its index and verified that a normal window close joined both sessions. Per-instance connection shortcuts, paired Windows visuals, installed testing of this revision and physical equipment verification remain open. [Native and independent evidence](../parity/evidence/indexed-buttplug-linux/README.md)

### Installed NixOS playback and plugin checkpoint

All 198 package checks passed on the AGPL `8614a30` build. The ordinary-user guest ran unchanged ManagerBridge with native mpv and Serial, two TCP peers, mixed-tab restoration and two physically separate emulated Serial ports. The independent reviewer verified the registered result and replayed 248,088 timed commands through the pinned SR6 emulator with exact six-axis final targets. The installed run predates indexed File and Buttplug.io. [Stock NixOS evidence](../parity/evidence/installed-stock-8614a30/README.md)

### Independently indexed Handy targets

Two HTTPS device identities received exact HDSP motion with separate ranges and credentials. Native Secret Service lookups verified persistence, removal and restart. Independent review supplied a late credential response after index reuse and used a stalled vault to verify one bounded wait for two credential updates. It also checked legacy hidden-profile restoration. Indexed HSP and HSSP, paired Windows visuals, installed testing and physical devices remain open. [Native and independent evidence](../parity/evidence/indexed-handy-linux/README.md)

### Indexed Pipe playback

Two Unix sockets carried independent mpv-driven motion through removal, reuse and restart. The equivalent TCP workflow still passed. The independent review verified 33,594 timed TCode commands and exact six-axis finals across both pairs. The regression runs in Linux CI and the NixOS suite, with an installed run of the new Pipe case still open. [Pipe and TCP evidence](../parity/evidence/indexed-pipe-linux/README.md)

### Per-output native connection shortcuts

Connect, Disconnect and Toggle target the original numbered output IDs. Serial gesture testing verified queued action order with real mpv and independent TCP workers. During a held WebSocket upgrade, two queued actions stayed scoped away from a reused TCP index. The Shortcut editor removed and restored the available action as the output changed. The maintained real-wire replay covered 12,990 timed TCode commands. Setting and range actions, matched visuals and installed testing of this revision remain open. [Native and independent evidence](../parity/evidence/output-connection-actions-linux/README.md)

### Installed VLC and indexed Pipe

The installed NixOS `b2aa9cb` package passed 198 package checks, the VLC credential and Serial workflow, and independent indexed Pipe playback as an ordinary user. The independent SR6 replay covered 149,850 timed commands. The File fixture reached a startup window-discovery timeout before recording. A separate host run of the same package passed File, and the installed failure and both successful guest workflows are preserved. [Installed evidence](../parity/evidence/installed-stock-b2aa9cb/README.md)

### Matched duplicate Serial and Advanced settings

All six matched 96 DPI Windows states passed the scoped X11 comparison after correcting the selected fill and the width, placement and shared controls of Advanced settings. Independent testing verified native popup dismissal by gear, Escape and outside click, and separate settings edits per tab. The final build closed its popup on main shutdown and preserved settings. Its exact visual comparison, negative controls and real mpv and Serial wire checks are retained. Other scales and compositor placement remain open. The installed X11 popup passed in the later NixOS checkpoint. [Paired and native evidence](../parity/evidence/indexed-serial-visual-linux/README.md)

### Installed indexed File

The isolated retry on the same `b2aa9cb` NixOS package passed both recording formats, live removal, index reuse and restart. The pinned SR6 emulator replayed all 68,112 commands at the observed timing with exact final positions. The evidence retains the earlier window-discovery timeout and a CPU watchdog interruption during the passing run. Real-time and physical-device timing remain open. [Installed File evidence](../parity/evidence/installed-file-b2aa9cb/README.md)

### Per-output Auto-connect and UDP ownership

The original per-output Set and Toggle shortcuts passed through native Serial input and real mpv, and UDP restores each saved Auto-connect setting. The corrected resolver retained its in-flight limit over scan retries and index reuse while an independent hostname target continued playing. UDP fixed and polled timing, TCP manual and automatic connections, and 19,664 timed SR6 commands passed. The installed workflow passed in the later NixOS checkpoint. Matched UDP visual checks remain open. [Native and independent evidence](../parity/evidence/output-auto-connect-linux/README.md)

### Installed Serial ownership and Advanced popup

The stock `c20d683` NixOS guest passed per-output connection shortcuts through Serial, indexed Fixed and Polled playback through real mpv, and the native X11 Advanced popup including parent close while focused. Independent review verified package provenance, all 198 package checks and 296,442 exact timed SR6 commands. Physical Serial and Wayland popup acceptance remain open. [Installed NixOS evidence](../parity/evidence/installed-serial-c20d683/README.md)

### Original device and indexed output migration

Native startup imports the selected device, enabled axes and custom precision together with indexed Serial, TCP, UDP, Pipe and WebSocket settings. Independent tests preserved exact three-digit, single-axis and custom parked motion after explicit Connect. Auto-connect stays off on imported targets while the original motion and source settings remain in the backup. The corrected build rejected invalid settings atomically. The maintained run covered native restart and real mpv with 1,452 exact timed SR6 commands. [Migration evidence](../parity/evidence/original-profile-import-linux/README.md)

### Two-way managed companion checkbox

Native GPUI preserves the unchecked, checked and mixed marks for Boolean and nullable C# bindings. Independent review covered mouse and keyboard input, managed reset, ordered clicks, tab selection and same-path reload. The unchanged author companion passed real mpv and Serial again, with 9,774 exact timed SR6 commands. [Native and independent evidence](../parity/evidence/plugin-checkbox-linux/README.md)

### Indexed output minimum and maximum actions

The original Minimum and Maximum Set actions passed on indexed native outputs. The maintained workflow changed a Serial target and one of two TCP peers during real mpv playback, with 18,642 exact timed SR6 commands. Independent GUI assignment, upper clamp, direct UDP motion and restart preserved the separate ranges. [Native and independent evidence](../parity/evidence/indexed-output-range-linux/README.md)

### Installed Auto-connect, fixed UDP and polled UDP

The stock `388e6ad` NixOS build passed 199 package checks and all three installed workflows as an ordinary user. Independent replay verified 84,331 timed SR6 commands, including the sparse Polled UDP updates. A software-guest clocksource warning and the userspace capture gap are retained. [Installed NixOS evidence](../parity/evidence/installed-output-auto-388e6ad/README.md)

### Internal playlist shortcuts

Nine original Internal shortcuts passed native Serial and independent review for ordinary playlists, including typed selection, Looping, Shuffle flags, Clear, exact motion, and settings across restart. Gated local reads confirmed mode changes during connection and completed disconnection. Both maintained replays produced 5,604 exact timed SR6 commands. Duplicate-basename shuffle and window shutdown during a pending disconnect remain tracked. [Verification evidence](../parity/evidence/internal-playlist-shortcuts-linux/README.md)

### Original File profile import

Native startup restores indexed File recording settings, retains its Auto-connect preference and waits for a manual Connect to record. Independent tests verified one byte-identical private backup across restart, Unicode Linux folders, explicit selection for a Windows UNC path, and exact imported L1 Funscript values from real mpv. The maintained test also finalized CSV and replayed 720 exact timed TCode commands from the imported TCP output. Installed evidence for this revision and matched Windows captures remain open. [Migration and review evidence](../parity/evidence/file-profile-import-linux/README.md)

### Internal duplicate selection and pending disconnect

Shuffle resolves duplicate basenames to the first matching playlist row. Explicit index selection can still choose a later duplicate. Independent review exercised 24 shuffled selections over native Serial and closed the window while a real playlist read held the source disconnect open. Both the worker's replacement playlist and the subsequent mode changes survived shutdown. The maintained cases replayed 5,916 exact timed SR6 commands. Installed and matched visual evidence for this revision remain open. [Native and independent evidence](../parity/evidence/internal-playlist-edges-linux/README.md)

### Internal Load Additional Scripts

The toolbar and both original shortcut actions switch between the selected playlist file and its local companions. The default uses the selected file, including embedded axes. Additional mode combines adjacent and library matches and honors the first embedded pack's axis assignments. Independent review exercised live reconnect, cold-launch reset, saved shortcut assignments, a superseded slow read and recovery from a malformed item without restarting playback. The two maintained Internal runs replayed 8,706 exact timed SR6 commands. Installed evidence for this revision and matched Windows visuals remain open. [Native and independent evidence](../parity/evidence/internal-script-scope-linux/README.md)
