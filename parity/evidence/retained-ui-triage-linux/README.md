# Linux 1.32.1 visual evidence triage

All 14 required states have authenticated Windows reference pixels
and a newly captured Linux counterpart. The exact integrated and
packaged release review remains open. This pass finds two material
layout blockers and three small surface-size discrepancies. The
screenshots, scope notes, state receipts and both fixture corrections
are in this archive.

## Provenance

The isolated visual worktree is `5bc03c08ab44894c81a2eb1d1090f4e45d952fb7`.
Local captures used GPUI ELF
`0d419b2c3c89d98f0e24fccf492bf789d6fa9b5f1289e097aa89487679668bcc`
and launcher
`cfc798248aebf943eb69028ac379537072a7edc1b4a626dd7d6a611d12a1eccf`
on Xvfb/Openbox at 96 DPI. The native tracked Rust, assets, Cargo,
toolchain and vendor inputs agree with `2ce8089`, the sealed ELF's
source checkpoint. They predate the parallel integration changes.
No plugin panels were selected. Main and all acceptance data stayed
read-only.

The original capture selector checked the archived bytes against
the pinned transfer hashes, individual capture pixel and automation
hashes, the public source commit, unchanged 1.32.1 executable and
pinned native .NET/WPF modules. The separate Serial bundle has its
own authenticated version, crop and automation records. The exact
normal Funscript is also hashed and loaded through genuine native
XDND for the Linux loaded state.

Use `original-verified/references.json` for the original records and
`matched-state-index.json` for the Linux file hashes, original
inventory views and existing workflow IDs touched by each state.

## State judgments

These are provisional surface judgments for the pinned developer
executable. Independent functional review and any explicit decision
about minor departures still have to bind to the exact release subject.

| Required state | Original and Linux content geometry | Judgment |
|---|---|---|
| Main idle | 600×408 each | Close content. Cards, axis strip, controls and gaps line up. Viewport captures need a review of platform chrome because X11's system controls are outside the app client. |
| Main horizontal | 1200×410 each | Close content with MPV visible and disconnected and L0 expanded. Native same-state setup and restart passed. Real live mpv and Serial separately survived switching orientation. |
| MPV expanded | 600×545 each | Close. Executable and Arguments align within a few pixels. Linux uses the reviewed IPC gear for native socket setup where Windows used its downloader. Prior independent compact MPV acceptance is scoped to its own ELF. |
| Loaded script | 600×601 versus 600×603 | Exact fixture and disconnected configuration captured. Natural window height fails the equal-size gate by two pixels. Native additionally displays the selected script in the media toolbar, implemented before this review in `91e291a`. Original only shows the file row. |
| L0 controls expanded | 600×538 each | Close. File, Offset, Scale, labels and control groups are present. Small differences are visible in underline weights, text and shadow. |
| Smart Limit | 215×413 versus 215×412 opaque body | Close body with a one-pixel size mismatch for the literal image gate. The original curve preview has a different hover position and readout. Match the 37% hover state before recording the final pair. |
| Speed Limit | 220×113 versus 220×112 opaque body | Close. Both show disabled, 10.00 units/s, 0.100 s/unit, steppers and Help. The published equal-size gate still needs the one-pixel difference resolved. |
| Auto Home | 220×176 each opaque body | Close. Both show enabled, inside script off, 5 s delay, 3 s duration and 50% target. Native opening and Escape dismissal passed. |
| Axis Values | 600×601 versus 600×603 | Same selected L0, disconnected MPV and two six-axis bar rows. Natural height is two pixels above the original. |
| Serial settings | 175×318 versus 175×276 | Retained panel is close and has scoped prior visual approval. Both X11 workflows use 9600 and Even in this comparison. The original has two excluded Windows buffer fields, and Linux adds Preserve DTR/RTS. A scoped common-fields crop can be compared alongside the full retained app surfaces. Native ownership, edits, Escape, gear and outside dismissal passed. |
| Settings General | 500×275 each opaque body | Close. All eight fields are in order. Text, checkbox, arrow and underline treatment differ slightly. |
| Settings Device | 627×730 versus 590×496 opaque body | **Material layout blocker.** Windows has separate notice and precision cards and shows ten rows initially. Native combines warnings, changes toolbar placement and shows seven rows initially. V1 Pump, A0 Valve, A1 Suction and A2 Lube all appear after native scroll. The issue is default layout and visibility. |
| Settings Input | 500×280 versus 500×306 opaque body | Original two tabs and first five input rows line up closely. The native logging control adds a 26-pixel row. Review this existing diagnostic feature as an explicit deviation and capture an admissible comparison for the required original controls. |
| Settings Shortcuts | 590×496 each opaque body | **Material layout blocker.** The original gesture capture control is beside Gesture and Add is beside Shortcut. Native uses a separate five-icon toolbar above both fields with additional clipboard actions. Restore primary control grouping while retaining the extra actions. |

All raw images remain untouched. `original-opaque` removes the
35-pixel black padding of the Windows Settings owned-window capture.
The script verified that each padded band contains no drawn pixels.
The three separate motion popup crops use measured panel edges.
`popup-content/measurements.json` gives exact bounds and derived
hashes and retains the source PNGs. No resize, resampling or
height adjustment was applied to a reference image.

The original `l0-popup-speed-limit` contains Smart Limit and stays
excluded. The real Speed Limit is `l0-popup-speed`. The attempted
Copy-only original file drop failed. The successful original state
is `normal-script-loaded-link-drop`. The unoccluded Device Settings
capture uses the owned popup moved without resizing.

## Maintained smoke corrections

The isolated patch changes only two test fixtures.

- The compact test expected the old Linux MPV expansion height of
  581 px. The earlier exact run failed and captured the actual 545 px
  state. X473 passes the stricter original height and exercises add,
  expand, collapse and normal close.
- The orientation test sent Down regardless of menu position.
  Horizontal placement opens above the pointer and initially hovers
  MPV, so Down selects OFS. The old generic selected-source check
  admitted that wrong source. X474 preserved the two wrong selections.
  The fixture now selects the visible MPV row in its actual placement
  and checks persisted MPV and OFS membership on both orientations.
  X475 passes the clean workflow, and X479 verifies actual mpv
  playback, exact Serial output and a native horizontal seek after
  switching orientation. Native preset viewport and popup dimensions
  remain assertions. Ruff and Git whitespace checks passed.

## Review streams ready to run

1. Regenerate the main window, Settings and motion popup captures on
   the final frozen candidate. Reuse the provided fixtures. Compact,
   orientation, Serial Advanced and MPV socket settings need no
   product changes to run. Use `smoke_media_shortcuts_x11.py` and
   `smoke_shortcut_clipboard_x11.py` for built-in shortcut workflow
   review and retained clipboard operations.
2. Review and fix Device and Shortcut layout before sealing the final
   comparison. First reproduce the two retained default states with
   the current source. Compare original `DeviceSettingsView.xaml`
   and `ShortcutSettingsView.xaml` and preserve scrolling, edit
   persistence and all tested extra clipboard operations.
3. Recheck the two-pixel Axis Values extent once for both affected
   states. Reuse the exact fixture and record actual source identity
   and native drag/drop. For the remaining one-pixel popup differences,
   retain measured native and original surfaces and choose the
   applicable geometry fix before passing the strict equal-size check.
4. Capture exact integrated packages on installed NixOS and complete
   independent visual and functional assessment. Store the final raw
   paired records and review-bound checksums where CI can read them.
   Use these interim captures only as reproducible state guides.
