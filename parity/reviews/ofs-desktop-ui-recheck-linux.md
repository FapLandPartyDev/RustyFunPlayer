# Independent OFS desktop UI recheck

Native interaction/component result: **PASS for the tested corrections below**. Matched original OFS/common-dialog visual parity: **UNVERIFIED / not passed**. Full OFS workflow milestone, full UI and release remain **FAIL / incomplete**.

This is a follow-up to `../REPORT.md`; that historical FAIL remains unchanged. Production was read only. I launched isolated configurations on private owned Xvfb/Openbox displays using the recovered native Linux runtime; I did not launch an OFS peer, edit production or commit. Parent peer/playback tests remain separate execution evidence. Current booted NixOS is not established by these PRoot-hosted runs.

## Frozen inputs

Both successful `native-complete` and `native-tab` runs recorded identical start/end hashes:

| Input | SHA256 |
| --- | --- |
| Native executable | `c5d4335845a4529ccadb9c497915a1f7d13ce9d20a292a4d9431c820c07ddfa3` |
| `app/source.rs` | `ef884da2502d20c4bf4ff24f040e5ca3f62fb6d9fd4797daf8026ce3c594aeb8` |
| `app/ofs.rs` | `0c9668c446feaf81d3ddd32815df978aa33bd960278e1c7974e1b0debc9f41d5` |

`native-complete/result.json` and `native-tab/result.json` bind the settings, binary and sources. Reviewed source copies are under `source/`. Test drivers are `check-frozen-complete.py` and `check.py` respectively.

## Original findings rechecked

1. **Selected source headers:** native persistent selected fill and 2px underline now distinguish the source; labels retain 95×36 header footprint. Home, End, Left, Right and Ctrl+Tab switch MPV/OFS when the header has focus. Screenshots and actual sampled underline colors appear in `native-tab/tabs-*.png` and `tabs-states.json`. Source exposes tab role, selected state and selected-header tab stop. Initial immediate key delivery before painted focus was a harness readiness failure, not an application rejection.
2. **Segmented endpoint:** native locked `ws`, `://`, independent Host/Port inputs and locked `/ofs` appear under a common underline. I changed host to `127.0.0.2`, pressed Home and End inside the focused host, and confirmed OFS remains selected. The host caret visibly reaches beginning/end; those keys no longer change source. Tab from host reaches Port, where entering `45678` leaves the host intact. Normal shutdown persists exactly `ws://127.0.0.2:45678/ofs`. The direct-click run independently exercises both fields as well. Before typing, focused underline is already `(113,135,146)` at `(175,159)`; unfocused is `(160,160,160)`. No speculative visible helper labels were added.
3. **Shared settings:** both selected OFS and selected MPV gears open the actual **Media source settings** modal, with Scan delay, Scan interval, ms suffixes, numeric controls, help affordance and close control. Both labels now occupy one line. Defaults display2500/5000. Independently entering2600/5100, closing with Escape and opening the same modal from MPV retains the edited values. Normal application shutdown serializes them exactly under `source_scan`. This verifies rendering, edit, shared ownership and saved state; it does not independently verify changed live scan timing or restart scheduling. Source reads the configurable values for scanning; parent workflow review must test cadence.

The prior static Home/End concern was corrected before the frozen candidate: its handler now guards them by header focus. The intermediate wrapped Scan interval label is preserved in `native-fourth/common-settings.png`; `native-tab/common-settings.png` shows its correction. No outstanding concrete functional defect was observed in these tested corrections.

## Stabilized native evidence

`native-tab/initial.png`, `host-focused.png`, `host-home.png`, `host-end.png`, `port-edited.png`, `common-settings.png`, `delay-focused.png`, `settings-edited.png`, `common-settings-mpv.png` and `result.json` are the final independent artifacts. Window client was600×920 on the private X11 display; this run did not independently measure display DPI. No original peer or serial output was used in this review.

Numeric coordinates for this frozen state:

| Target | Position/color |
| --- | --- |
| Shared gear | `(572,61)` |
| Host focus underline | `(175,159)`, focused`(113,135,146)` |
| Delay editor center | `(325,457)` |
| Interval editor center | `(325,484)` |
| Delay focused border sample | `(300,448) == (37,99,235)` |
| Dialog card | approximately x162..437, y409..511;276px layout width |

`modal-coordinates.json` records field borders. Earlier failed/diagnostic attempts remain under the other `native*` folders: stale y161 focus coordinate, too-early modal paint, initial unready key delivery, and dialog-edge/number-border detector collisions. Those failed harness attempts do not supersede final evidence. The old `native-fourth` had backend source change during execution; only frozen final runs support the final source binding.

## Close visual gate remains open

The previous exhaustive original archive search remains valid (`../original-capture-search.json`): no authenticated original OFS, Force seek or shared scan dialog capture was located. Candidate images cannot substitute for the unavailable original. No screenshot was synthesized or relabelled. Therefore this review does not grant matched original visual PASS.

Source-derived differences still requiring correction or actual matched-state judgment:

- The original shared modal content Grid is200px with20px margins (240px total); current GPUI modal is276px. Its title is ordinary bold text instead of the original AllSmallCaps treatment.
- Original scan numeric controls use the shared underlined NumericUpDown style, whereas current modal uses a boxed horizontal minus/value/ms/plus component. Main motion popup controls already reproduce the original underline/stacked stepper family more closely. This is a visible design delta, not proven equivalent by successful numeric entry.
- Endpoint fields now have the retained structure and compact grouping; exact text-derived widths, native disabled appearance, hover, tooltips, connected state and combined spacing/font differences need equivalent original capture comparison. The locked scheme/path and separate host/port workflow are established; pixel-level claims are not.

These differences must remain explicit in the visual backlog; a passing control edit must not certify close UI parity. Collect actual original OFS collapsed/expanded/connected/disconnected/help and shared-modal states at equivalent size/DPI. Full window geometry, other sources, motion controls, plugins, real original-peer edge workflows and native NixOS remain independent open requirements.
