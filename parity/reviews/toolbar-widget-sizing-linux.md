# Toolbar widget sizing fix: independent recheck

**Scoped PASS for the original icon-size override fix. Full GUI/raster/product parity remains FAIL/open.** A separate real R-axis label wrapping defect was found in the supplied native frame and corrected in later source/frame evidence. This report does not approve the complete AxisValues view, original WPF layout or new axis-tab implementation.

Reviewer `/root/parity_gate`, 2026-11-18. Read-only production: no workspace files or root oracle were edited/built, no VM or delegates were used. Prior failed icon report and147,275-case numeric review remain unchanged.

## Frozen scope and evidence limits

Reviewed app/widgets.rs SHA **1b262378832cc0b830d9b1111e750d90fcdaad116db7fc59e0d7c46c44722563**. Pinned gpui-component0.10.0 Button/ButtonIcon/Icon/Root sources are copied with hashes. Source/capture snapshots are listed in frozen-hashes.json; scope.json binds the unchanged percent function.

Native evidence was supplied by the parent in gui-smoke-markers-live-axis-values and subsequently gui-smoke-markers-device-metadata-nowrap. This reviewer independently inspected and measured their actual pixels, but did not run a new native session or authenticate a full build-input manifest. Parent provided these as successful native X11/Openbox/Mesa25 runs. Source widgets.rs stayed unchanged through review.

The mutable target binary was rebuilt while a private copy was being taken. An explicit expected-hash assertion caught this. The later copied executable has SHA **ccbed88284e5b433023e99c0edbd5ccaeff12b138775cea7efd13ff618b20a4f**, not the earlier observed434350f0… executable. It is preserved but **not used to bind the earlier PNG run**. binary-version-limit.json records the distinction. No pass over artifact/source/runtime freshness is inferred from a moving target path.

## Actual pinned style order

The helper intentionally uses `.with_size(px(icon_pixels /0.75))`, then explicit styled width/height36, then the original Icon via Button.icon.

1. Button's Sizable implementation sets its logical size to Size::Size(custom pixels).
2. Button::render computes its icon size as custom pixels×0.75. ButtonIcon passes that custom pixel size through to Icon, replacing the earlier one-rem default.
3. Root Button geometry initially receives the custom logical size, **then** `.refine_style(instance_style)` applies the independent36×36 styled dimensions. Selected/disabled semantic layers also replay that instance style, retaining36×36.
4. Icon.into_svg receives Size::Size(exact icon pixels), so it does not use rem-based size_4. The global13px rem no longer changes the requested glyph viewport.

A standalone Rust f32 arithmetic check confirms exact requested-size recovery for6/16/18/19/20/21/22/24/28/30px. size-math.log retains results. This checks the inverse-factor arithmetic, not a substitute handwritten implementation of the Button renderer; the actual renderer order above was read from the pinned dependency.

The workaround is coupled to that pinned0.75 rule, but it is centralized and documented. Recheck it when upgrading the component. Current helper callers are icon-only; adding a text label would also inherit the custom logical button font/content metrics and would need separate review.

## Native glyph measurements

The native current down chevron and original authenticated WPF idle down chevron use the same selected glyph after translating to their24×24 viewport origins. Both have **12×8 outer ink bounds** and **10×6 darkest-core bounds**, consistent with the intended24px viewport and distinct from the previous one-rem/current13px failure. Expanded current up chevron also has12×8 outer bounds. Pixel measurements additionally retain source-plus, cog, connected-stop and media-play regions.

Geometry agreement is **not pixel equality**: the normalized24×24 down-chevron patches have532/576 exactly equal pixels;44 differ, with maximum channel difference36. Their dark-core dimensions match, but the current core colors include10/14 gray while original core/AA includes33/36/42/48/50. Remaining tint/coverage/raster differences are not waived. `native-pixel-measurements.json` and `chevron-normalized-pixel-comparison.json` contain exact thresholds, regions and counts. The glyphs are in different overall window layouts/states; normalization is an isolated glyph-size check, not a matched full-frame comparison.

The supplied expanded frame also has a hovered36×36 chevron target. This is consistent with the source style ordering; no independent exhaustive hitbox or keyboard navigation test was performed.

## Tooltip, focus and loading implications

The helper retains a real Button and its original ID, ghost variant and icon path. It does not replace the element with a mouse-only container or raw icon child. The pinned implementation still uses the keyed FocusHandle, track_focus, tab_index/tab_stop, event handlers, selected/disabled state handling, managed tooltip builder and trigger bounds. Tooltip anchoring remains attached to the final36px button, and tooltip text is built separately from the custom-sized icon content.

Loading still passes through ButtonIcon's existing spinner/loading-icon path at the selected icon pixel size; loading click suppression and button opacity remain intact. This avoids introducing a second always-visible raw child glyph during loading. These are source checks preserving the prototype's existing behavior, **not original WPF focus/ripple/loading-animation equivalence**. Stock ghost cursor/focus/tint and tooltip timing are still separate visual/interaction work.

The values chevron's conditional Open/Close tooltip fix remains present. New native tooltip hover/focus screenshots were not produced here.

## Additional concrete failure and correction

The earlier supplied axis-values-expanded.png visibly wraps **R0/R1/R2 into two lines**, overflowing17px rows, while L0/L1/L2 happen to fit. The fixed15px label div had normal wrapping; original WPF TextBlock defaults to NoWrap. This was a real native rendering failure, not a speculative width warning.

The parent added `.whitespace_nowrap()` while retaining the15px label and5px margin. The later metadata-nowrap expanded native frame, independently viewed here, shows all six labels on one line. Both failure and corrected frames are retained. This fixes the concrete wrapping defect; it does not prove WPF clipping, exact baseline positions or all custom axis-name behavior. New device-definition metadata and axis-tab UI are outside this report.

## Axis bars and remaining gate

The percentage function body is still SHA **c2c649878980540aece3b80ebb7efb683e4047664a2963e7feae38adcb12c592**, byte-identical to the independent147,275-case debug/thin-LTO numerical PASS. No broad numeric rerun is necessary for an unchanged body. Current source still preserves f64 ratio/multiplication before the final f32 paint width, and uses the previously derived default palette.

The supplied live bar frames contain exact A0B7C2 background and455A64 foreground pixels, changing across the parent's seek sequence. They demonstrate native drawing/data activity, **not exact percentage/raster correspondence with unchanged WPF**, and no exact engine state is inferred from asynchronously captured fill widths.

Remaining open items include original UniformGrid/DockPanel overflow/layout rounding, native bar fill widths, small caps/header typography, theme configuration/persistence, full focus/accessibility/hover behavior, cached/fresh reopen timing, complete application wiring and matched loaded/hovered WPF references. Overall frame remains600×480 with other known missing baseline controls and geometry.

**Icon-size override finding is resolved at the scoped source/native-glyph-size boundary. Whole GUI/product gate remains FAIL. No commit approval.**
