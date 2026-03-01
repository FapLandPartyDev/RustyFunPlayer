# Axis values: pinned palette and converter research

Research complete; **no production implementation or WPF/GPUI rendering approval**. Native bars, small caps, full GUI/product acceptance and first-commit approval remain open/FAIL. No production/root-oracle edits or builds, VM startup or delegation were performed.

Reviewer `/root/parity_gate`, 2026-11-18. Evidence here is explicitly a **recompiled pure-helper probe on native .NET9.0.0 (SDK9.0.100)**, not execution of unchanged WPF controls. The original converter class and pinned ColorAssist/Lab/Xyz/helper files are compiled byte-unchanged. The boundary supplies only the IValueConverter interface, the original one-line MathUtils.Clamp01 implementation, and a byte-RGB Color carrier implementing FromRgb/Black/White/equality. Those helpers read only R/G/B; no WPF color rendering, resource dictionary or animation implementation is emulated.

## Exact default palette

MFP ThemeSettingsViewModel and the authenticated initial config set PrimaryColor **#FF718792**, EnableColorAdjustment=false and IsDarkTheme=false. ApplyTheme calls SetPrimaryColor and SetSecondaryColor with that same color. Pinned toolkit4.7.0 SetPrimaryColor assigns Lighten/base/Darken; ColorAssist uses CIELAB L shifted by **±18**, through its exact Lab/Xyz conversions and nearest-even byte rounding. It is not a lookup into a standard BlueGrey swatch.

| Brush family | ARGB | RGB |
|---|---|---|
| PrimaryHueLight / SecondaryHueLight | **#FFA0B7C2** |160,183,194|
| PrimaryHueMid / SecondaryHueMid | **#FF718792** |113,135,146|
| PrimaryHueDark / SecondaryHueDark | **#FF455A64** |69,90,100|

The light color is **A0B7C2**, not the plausible guessed A0B6C2. Native helper output and intermediate Lab values are in palette.json. The known unchanged-WPF light title capture independently corroborates455A64 only; there is no fresh unchanged-WPF observation of the light progress track in this task. [Pinned ThemeExtensions](https://github.com/MaterialDesignInXAML/MaterialDesignInXamlToolkit/blob/11b6757ab0d8a385b150544030cccee74a56599d/MaterialDesignThemes.Wpf/ThemeExtensions.cs), [pinned ColorAssist](https://github.com/MaterialDesignInXAML/MaterialDesignInXamlToolkit/blob/11b6757ab0d8a385b150544030cccee74a56599d/MaterialDesignColors.Wpf/ColorManipulation/ColorAssist.cs).

With default color adjustment disabled, changing base mode does **not** swap the primary/secondary light/mid/dark brushes. ResourceDictionaryExtensions uses those colors directly. MFP's separate custom InvertedPrimaryHueLight/Dark swap: light mode inverted-light=A0B7C2 / inverted-dark=455A64; dark mode inverted-light=455A64 / inverted-dark=A0B7C2. Do not apply that inversion to the ordinary progress-bar brush names.

Relevant base-mode ARGB colors, from the pinned base-theme definitions:

| Role | Light | Dark |
|---|---|---|
| Background |#FFFFFFFF|#FF000000|
| Paper |#FFFAFAFA|#FF303030|
| Card background |#FFFFFFFF|#FF424242|
| Toolbar background |#FFF5F5F5|#FF212121|
| Body |#DD000000|#DDFFFFFF|
| Divider |#1F000000|#1FFFFFFF|

Preserve the alpha in body/divider colors; do not turn these into opaque approximations. default-palette.json retains all base-theme color constants and mode mapping. These defaults do not approve arbitrary custom colors, enabled contrast adjustment or live theme discovery.

## Progress bar source constraints

Original AxisValues supplies155×10, range0..100, TransitionAssist.DisableTransitions=true. MaterialDesignLinearProgressBar defaults Background and BorderBrush to PrimaryHueLight, Foreground to PrimaryHueDark. AxisValues overrides **Foreground to PrimaryHueMid when InsideScript=false**. Thus track/border=A0B7C2; inside-script indicator=455A64; outside-script indicator=718792, in both base modes by default.

The template's1px Background/Border element is a **sibling** of PART_Track and PART_Indicator. It does not impose a1px padding on the indicator. Do not automatically subtract2px from155×10. The indicator's foreground rectangles occupy their grid; determine exact WPF layout width and raster in a future native matched-state test. The disabled-transition trigger selects an immediate opacity/scale-to1 storyboard. The custom MFP expander content is CardBackground with a1px top PrimaryMid separator. None of these source findings constitutes a native raster pass.

## Exact converter behavior

The actual original Convert expression is:

```csharp
value is double x && double.IsFinite(x)
    ? Math.Clamp(Math.Round(x, 2) * 100, 0, 100)
    : 0
```

Only boxed Double is accepted. Integers, Single, strings and null return boxed Double positive zero; targetType/parameter/culture do not alter it. Nonfinite Doubles also return positive zero. Math.Round uses its default nearest-even midpoint rule, then the separately rounded binary64 result is multiplied by100, then clamped. Preserve this evaluation order. Simplifying to rounding x*100 or clamping x before rounding changes observable output bits.

| Input | Forward output | Output bits |
|---|---|---|
|+0|+0|0000000000000000|
|-0|-0|8000000000000000|
|0.005|+0|0000000000000000|
|-0.005|-0|8000000000000000|
|0.015 /0.025|2|4000000000000000|
|0.145|14.000000000000002|402c000000000001|
|0.285|28.000000000000004|403c000000000001|
|0.565|56.00000000000001|404c000000000001|
|1e308|100|4059000000000000|
|-1e308|+0|0000000000000000|
|NaN /±Infinity|+0|0000000000000000|

For±1e308 the intermediate product overflows to±Infinity, but clamp still returns100/+0; this is not an exception. A small negative finite input can round to negative zero and retain it through multiplication/clamp. Although zero signs do not visibly change a bar, this is part of the exact converter boundary.

ConvertBack is also captured: only finite boxed Double takes MathUtils.Clamp01(x/100), without rounding. Other/nonfinite inputs return the original .NET double.NaN constant, observed bits **fff8000000000000**. Negative zero survives the finite backward path.

## Native golden evidence

**147,280 source-driven cases** were run with actual original converter class code on native .NET9 Release/default runtime tiering. Corpus: named witnesses25; decimal grid20,182; midpoint/rounding neighbors6,615; binary exponent/mantissa/sign boundaries20,453; random raw bits50,000; random unit-range values50,000; non-Double type controls5. The corpus contains finite extrema, infinities, signed zero, subnormals and NaN payloads.

- golden-axis-percent.jsonl combines each input and exact forward/back/rounded/product bits; it is ready for the future Rust component's differential tests.
- minimized-witnesses.json keeps the short named/type-control subset.
- cases.jsonl, original.jsonl, generator, native sources/binary and build log preserve raw observations and reproducibility.
- source-hashes.json binds every original/pinned source file; evidence-summary.json verifies copied native helper/class source bytes are unchanged and records case counts.

These are expected results from original code, not values learned from a Rust candidate. No production values component was implemented, repaired or passed by this research. No Windows runtime, complete WPF bar, alpha blending, typography/small-caps, cadence/application wiring or full GUI equivalence is certified.

**Whole product gate remains FAIL/open.**
