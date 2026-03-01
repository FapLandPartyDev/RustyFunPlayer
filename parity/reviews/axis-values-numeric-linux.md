# AxisValues implementation review v1

**Scoped numerical PASS. The complete view is NOT approved; visual/runtime/product gates remain open/FAIL.** No production files or root oracle were edited or built, no VM was started and no agents were delegated.

Reviewer `/root/parity_gate`, 2026-11-18. Initial values.rs SHA **3e5285532b78661d91e994e3dbd9f2f529c2ad1e3434cef9fd084f19f6aa176e**. Corrected tooltip-only source SHA **d31147c5ec0b7c3e1ae880d69e60f7df9d902badbb9f46c07819b0d0d9f13fe9**. The exact frozen percentage function SHA is **c2c649878980540aece3b80ebb7efb683e4047664a2963e7feae38adcb12c592**, unchanged between both versions. Parent state wiring and reached dependencies were frozen independently under frozen/; scope-hashes.json records every hash.

## Independent numeric comparison

The production `fn percent` body was extracted **byte-for-byte** into a private standalone Rust probe. The probe contains no alternate converter or GPUI stub. extraction.json records the initial source byte range/hash; final verification asserts both frozen/corrected production bodies equal percent.rs and that the compiled probe starts with that identical function. The private profiles use Rust1.100, ordinary debug and optimized Release with **thin LTO**.

Both profiles pass **147,275 exact original Double cases, zero differing output bits**. Expected values are copied unchanged from the prior independent source-derived .NET9 original-converter corpus, with matching SHA recorded here. The original corpus has147,280 inputs: the five boxed Int32/Int64/Single/String/null controls cannot enter this private f64-only function and are excluded by type, not by a mismatch exception. No expected result was learned from Rust.

Coverage includes the decimal grid, midpoint neighbors, binary exponent/mantissa/sign boundaries, random bits, random values around0..1, signed zero, subnormals, finite extrema, infinities and NaN payloads. It retains original rounding-stage witnesses0.145→14.000000000000002,0.285→28.000000000000004,0.565→56.00000000000001; negative zero; negative tiny values rounding to negative zero; nonfinite→positive zero; finite overflowing products clamped to0/100. There are no tolerances or numeric allowances.

The implementation preserves Math.Round's magnitude guard, rounds nearest-even after multiplication by100, divides by100, then separately multiplies by100 and clamps. The native original result comparison validates this evaluated expression in both Rust profiles. The Rust probe's source, manifests, binaries and build logs are retained with debug.log/release.log and the exact golden corpus.

## Source wiring/invariants checked

These are **source checks, not independent native GUI runtime evidence**:

- AxisScript owns a copied core AxisState rather than a guessed display percentage. Player.apply_playback looks up each snapshot axis by ID, copies state and retains the corresponding script Arc. It does not accidentally use the selected axis for every row.
- The view supplies `axis.state.value` and `axis.state.inside_script()`. Core inside_script is index>=0 and index!=i32::MAX, matching original AxisState.InsideScript exactly; it does not incorrectly exclude gap values or infer script membership from a finite value.
- values_expanded is independent of source expansion and axis selection. It begins false and is changed by the values chevron. App render actually includes self.values(cx).
- Default RGB constants match the pinned pure-helper research: background A0B7C2; inside-script foreground455A64; outside-script foreground718792. These are explicit default colors, not a claim that live theme configuration is implemented.
- The bar paints the full canvas background before the indicator. Its155×10 canvas has no invented1px inset; the source WPF template's Border is a sibling of track/indicator. Nonfinite values cannot poison geometry because percent returns0; indicator width is nonnegative/bounded after conversion, with negative zero producing no foreground quad.
- Percentage remains f64 through division by100 and multiplication by the actual f32-derived canvas width, then converts once to f32 for GPUI painting. This checks the code's conversion order, not WPF pixel equivalence.
- Header36, body15px padding,1px PrimaryMid separator, three columns,5px item margins,15px labels+5px gap and155×10 bars follow the original source structure for the default six-axis preset. Exact cross-framework layout is still unverified.

The snapshot producer copies real engine AxisState into snapshots; a UI notification updates the Player state and calls notify. This source path exists, but the parent is still rebuilding/running its native GUI replay. No fresh live-bar, source reset, collapse/reopen or disposal runtime acceptance is inferred here.

## Finding fixed

Initial values.rs omitted the original chevron's **Open/Close** tooltip. Actual authenticated idle UIA shows inner ExpanderButton.HelpText="Open"; the original style changes it to"Close" on expansion. The corrected d31147c5 source adds that conditional tooltip only. tooltip-correction.patch preserves the initial finding and exact fix. Its content is source-verified; tooltip timing/hover raster is not independently passed.

## Open limits and required native checks

1. **Typography is visibly/source-different and remains open:** current12px bold uppercase AXIS VALUES replaces original14px bold AllSmallCaps of"Axis values". It is not an exact small-caps implementation. Theme configuration/dark-mode binding, persistence of ValuesContentVisible and other device presets are separate missing application work.
2. **Grid/rounding:** at a578px card, the original15px side margins leave548px; equal columns are182.666…px, and5px item margins leave172.666…px versus the nominal20+155px child widths. Original UniformGrid/DockPanel/FrameworkElement arrangement and clipping must be measured, not inferred from CSS flex. The current17px row/label height matches the expected ordinary Roboto line-height model but is not an original runtime measurement of the expanded panel. Fractional cell origins,7px vertical spare space around10px bars, and noninteger indicator widths require a WPF-versus-GPUI pixel comparison. GPUI has its own post-layout snapping; hand-painted fill geometry is another boundary.
3. **Reopen timing is an unverified source-derived watchpoint:** original UpdateUi only calls AxisStates.NotifyValueChanged when ValuesContentVisible is true. WPF previously-realized collapsed content retains bindings; GPUI .when removes/recreates the body while Player continues copying snapshots. Expand at20%, collapse, change worker value to80%, then reopen just before the next UI notification may expose different transient cached/fresh values. First expansion may instead realize bindings fresh. Obtain a matched native previously-open/reopen observation before changing behavior; no blind fix is recommended.
4. **Current axes are fixed SR6:** source mapping is consistent with the current owner, but dynamic DeviceAxis.All ordering, axis addition/removal/custom names and reset of absent axis rows are not approved. Those features cannot be inferred from this default-preset view.
5. No independent unchanged-WPF bar raster, native expanded small-caps/spacing, all theme/opacity states, high DPI, accessibility/navigation, cadence/deferred delivery or complete application wiring proof was produced. The original source-derived color/rounding report remains scoped pure-helper evidence.

The numeric function can be accepted at its stated boundary. **The full AxisValues view, GUI/product and first-commit gates remain closed.**
