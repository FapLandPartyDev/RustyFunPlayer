# Rendering slice review v1: vertical idle and expanded MPV

**Verdict: FAIL for visual/feature parity.** The current frames are clearly different. The concrete next slice is the vertical window shell, source membership/expansion, fixed toolbar geometry and existing controls in their original containers. This report is an implementation specification and preserved failure evidence, not full GUI or product approval.

Reviewer `/root/parity_gate`, 2026-11-18. No production files or root oracle were edited/built; no agents were delegated. The authenticated original runtime images were inspected directly. A private native X11/Openbox/Mesa25 session independently captured the existing GPUI binary before and after expanding MPV, without media, fixtures, plugins or connection.

## Frozen/versioned evidence

Captured v1: app.rs SHA `0a53799180f2400e98682949847390020e814934733f9a91b59fa56fa7ed15e4`, main.rs `b93014a6f7fde7992c93ffd7fe39e02578c7696c6b408d860eb17d1dd703e1d5`; executable `04a1d2f578846eba6df37b9d67bff1b92fc109f18e59832dc11a722c383ec49f` (preserved). The parent attested that this existing build matched its app source; this reviewer did not independently reconstruct a whole-build source manifest.

While review continued, owner wiring changed app.rs to `2a42105ae249c7f734df64952ea2b1bf8b3d5c090ba34d813a51c28c178370ad` and main.rs to `25687482e0ee01ae445c9ee089521e92f88986c225049577e2339d19df0d1b6e`. Their source template and window geometry remain byte-identical; the Render block changes only the Play/Pause callback, as preserved in `render-source-diff.patch`. New owner behavior was not runtime-reviewed here. `version-scope.json` records this distinction; later changes require a new review version.

Original source is untouched public 1.32.1 XAML, copied under frozen/original. Native references are the matched 96-DPI Windows/.NET9.0.0 captures in reference/windows-1.32.1/native-initial, with their provenance copied here. **Original idle has no selected media source (Items=[]); current startup always has MPV. They are not equivalent states.** Expanded MPV does provide the corresponding selected-source comparison, with remaining differing controls and geometry.

The first private launch failed to find a managed window when app and Openbox started together. A retry allowing Openbox to initialize succeeded, including the actual expansion click. Both attempts/logs are preserved. The no-scroll-device XInput warning also occurs in the successful run; it is not evidence that pointer input failed. There is no new app startup defect conclusion from this harness failure.

## Exact vertical layout target

Coordinates below are in the full 600px-wide image at 96 DPI. Bounds are layout bounds, excluding card shadows. Idle bounds come from actual original UI Automation, converted relative to its window. Expanded positions are the idle bounds plus the actual 137px source-height increase, independently visible in the expanded raster and explained by XAML; expanded UIA was not included in the transferred subset.

| Element | x / width | Idle y / height | MPV expanded y / height |
|---|---|---|---|
| Outer border | 0 / 600 | 0 / 408 | 0 / 545 |
| Inner title bar | 1 / 598 | 1 / 32 | 1 / 32 |
| Source tab header | 11 / 578 | 43 / 36 | 43 / 36 |
| MPV connection toolbar | 11 / 578 | absent | 79 / 36 |
| MPV settings body | 11 / 578 | absent | 115 / 101 |
| Media toolbar, collapsed | 11 / 578 | 99 / 36 | 236 / 36 |
| Heatmap | 11 / 578 | 145 / 36 | 282 / 36 |
| Marker strip | 11 / 578 | 185 / 18 | 322 / 18 |
| Axis tabs | 11 / 578 | 223 / 36 | 360 / 36 |
| Axis toolbar, collapsed | 11 / 578 | 259 / 36 | 396 / 36 |
| Axis values, collapsed | 11 / 578 | 305 / 36 | 442 / 36 |
| Empty output tab header | 11 / 578 | 361 / 36 | 498 / 36 |

The body begins at y33, with 10px content margin inside the 1px border. The actual gaps are **source→media 20; media→heatmap 10; heatmap→markers 4; markers→axis 20; axis→values 10; values→output 20**. Bottom margin is 10, then the 1px border. The axis tab+toolbar card is 72px. There is no extra generic gap between its rows.

These dimensions sum to 408px idle. A selected MPV adds its 36px connection toolbar (natural collapsed-MPV height 444), then expanding its 101px settings yields **545**. Use content measurement and the original resize/orientation policy, rather than globally forcing 480 or making all inter-item gaps 20. Original default has min width600, max width600, minimum height300, ResizeMode.CanMinimize and SizeToContent.Height; AllowWindowResize/orientation changes are separate settings.

Current v1 captures are both600×480. Pixel row measurements place its source at y44, media toolbar138/242, heatmap182/286, marker226/330, axes264/368. These are the current implementation's different states, not matched-coordinate passes. Its workspace begins at x10/width580; the source has a38px tab header, followed unconditionally by36px connection toolbar; strips have8px gaps. Axis values and output are missing.

## Chrome, surfaces and text

Native raster proves: border/title #455A64, paper **#FAFAFA**, toolbar/card-header faces **#F5F5F5**, expanded settings body white, selected source tab #E5E7E9, checker #FFFFFF/#F8F8F8. Current paper is #F5F5F5 and toolbar faces white: these are reversed roles. Native error/success colors are #F00018/#008C1A, not current #FF3344/#008000. `pixel-measurements.json` records exact sampled pixels and dominant colors. Card corners/shadows must be evaluated from the originals, not assumed equivalent to stock rounded/shadow_sm styles.

The stock GPUI TitleBar is34px high and has an extra border line. Restore the original32px interior plus1px outer border without double OS/client decorations. Original title text bounds are x47,y9,w93,h16; version v1.32.1 x157,y9,w45,h16; intervening separator x148 with8px margins. Play icon nominal30×30 at the left with8px margin. The three title action hitboxes are32px tall at x342/382/422, each40px wide: **PowerPlug, Cog, HelpCircleOutline** (24px icons), followed by separator at x470. Minimize/disabled Maximize/Close hitboxes are x479/519/559, each40×32 at y1. Current native client shows neither version/action group nor the system controls. Reuse native minimize/close/drag behavior when implementing the custom chrome; default maximize is visibly disabled in the original idle UIA.

Main text is13px Roboto with appropriate weights; axis labels are13px medium when no script, not the tiny stock compact-button label. Exact face/hinting and hover rendering remain separate unapproved work. Do not inherit generic button paddings/font sizing and assume they match.

## Controls and positions to retain/restore

All toolbar targets below are **36×36**, with icons centered; a compact icon-only button's smaller hit area is not equivalent. X coordinates assume the standard x11 left edge.

**Empty source/output headers:** Plus at x517, gear at x553. Source plus is “Toggle media source”, output plus “Add output”; source/output gear is “Common settings” with its own dialog. Source selected MPV tab is95×36 (75 content +10px each side), with MPV and10px light connection status. The original empty-source header remains visible even when no items exist.

**MPV toolbar (y79 expanded):** Connect/Disconnect at x11 (Play/Stop19px); Auto-connect x47 (MotionPlayOutline20px); Auto-start x83 (AutoStart20px); expansion at x553 (ChevronDown/Up24px). Auto-start is an icon toggle on the left, not a right-aligned checkbox with label. Current gear incorrectly also toggles expansion; that action belongs to the chevron, not common settings.

**MPV body:** only Executable and Arguments, in20px margins with10px between rows. Native executive underline is pixels x112..505 at y160; arguments x108..568 at y195. Download MPV is24×24 at (516,136), icon Download; Set path at (545,136), icon FileDownload. Executable is readonly with a clear action when present; arguments remain editable. Current extra endpoint row, “Path to mpv” placeholder, outlined small-input boxes and FolderOpen picker icon do not match. Keep native endpoint capability in a clearly separate advanced/native-options surface; retain existing configured endpoint/launch behavior while restructuring the baseline panel. Download/clear and downloading-state progress/disable behavior are missing functional work, not icons that can be accepted without actions.

**Media toolbar:** left targets x11/47/83/119/155/191 are Open media location (FolderOpen19), Script repositories (DatabaseSearch19), Media path modifiers (FileReplaceOutline19), Map media path to file (LinkPlus19), Auto-skip (SkipForward22), Media loop (bold AB text). Right: Play/Pause x481 (28px green/red), Sync settings x517 (FastForward16 inside24px circular progress), expand x553. Idle folder/map are disabled; original Play is **enabled** in the actual idle UIA, unlike current client-none guard. The filename/source belong in the expanded File body with global Offset, not in the collapsed toolbar. Those expanded workflows and most toolbar actions are currently absent.

**Axis tabs:** six46px tabs L0/L1/L2/R0/R1/R2 at x11/57/103/149/195/241. Native label UIA y233 with17px text height in the idle state. Each tab has four6px Circle indicators in a bottom row with8px side margins and4px bottom padding; meanings are link, motion-provider, speed limit, smart limit. Preserve live binding/color precedence, including green link dots for the rotational axes in this default preset. Selected underline and selected background are separate from text/resource state.

**Axis toolbar:** x11/47/83/119/155/191/227/263/299: Script (File19), Invert script (FlipVertical20), Bypass (MotionPauseOutline21), Link script (LinkVariant20), Motion (Motion20), Smart limit (ChartSnakeyVariant18), Speed limit (CarSpeedLimiter22), Interpolation (ChartBellCurve20), Auto-home (Home22). At the right: selected axis FriendlyName in bold small caps **UP/DOWN**, then chevron at553. Current `NaN / 0.00` debug-style numeric text is not that label. Existing Script menu actions should keep their callbacks/drop target during layout changes; the other missing popups/settings cannot be approved as no-op decorations.

**Axis values:** collapsed36px header, text x23/y315 in idle, chevron at553. Expanded content has a three-column grid of axis labels and155×10 progress bars. Preserve an independent expanded state and live values; merely drawing the collapsed row does not establish functionality. Empty output header follows20px later, with its actual add/common-settings workflows pending.

The full original icon/action/attribute map is `original-control-map.json`; original relative UIA is `idle-relative-uia.json`.

## Collapse/state and behavior guardrails

Use independent membership/active-source and expansion states. Empty source/output lists still render their headers. Initial reference has MediaSource.Items=[], all media/axis/values/source expansion false, no output instances or plugins, TCode0.3/light theme. MPV reference adds and selects MPV then expands shared MediaSource.ContentVisible. Its settings survive tab/view changes; actual MediaSourceViewModel.ToggleItem disconnects the active source and awaits idle before removing it. Hiding a connected source cannot simply hide its still-running client.

MediaContentVisible, AxisContentVisible and ValuesContentVisible are independent. Source ContentVisible is shared across source views. The existing timeline seek conversion, no free seeking on the marker background, marker targets, source launch/pause/settings callbacks, selected-axis/drop ownership and asynchronous completion handling must survive container changes. Moving the strips by1px also changes the seek coordinate origin; retain local coordinate conversion and validate target width578.

Do not replace active actions with inert parity-shaped buttons. Current missing semantics include source/output selection/common-settings, auto-connect scan policy, executable download/clear, media repository/modifier/mapping/sync/skip/loop controls, media/axis expansion bodies, most axis setting workflows and status indicators, axis values, actual output UI, title plugin/settings/information actions, persisted appearance/orientation/resize policies and original snackbar/dialog error surfaces. New owner integration is outside this captured version's runtime evidence.

## First implementation slice and acceptance checks

1. Restore the measured outer hierarchy and independent empty/selected-source state, with shared fixed36px toolbar/card templates and proper surfaces; derive natural window height from measured content. Keep every currently working action bound to its existing handler/owner.
2. Place the existing MPV controls into the correct collapsed/expanded rows, separate gear/chevron meanings, preserve native endpoint capability in an advanced surface, and add explicit missing workflows as real work rather than claiming visual completion.
3. Restore the media/axis row geometry, original icons/labels/indicator slots, Axis values and output containers. Match the exact default state and empty data before comparing loaded states. Missing behavior keeps feature approval closed.
4. Capture unchanged-state Linux frames at600×408 and600×545 after content sizing. Compare layout/color/control hitboxes and then glyph/shadow/corner rendering. Update the functional smoke's fixed600×480 assumption and coordinates to explicit state expectations; do not weaken its exact action/seek/wire checks.

The prior marker review's rounded GPU child-mask/native-popup limitations and missing matched loaded/hovered references remain open. Original runtime capture coverage itself is partial; this specification cannot certify unseen settings/plugin/output states. This review makes no DPI-scaling, Windows/macOS, Wayland/native-popup or full accessibility claim.

**Whole GUI/product gate remains FAIL. No first commit approval.**
