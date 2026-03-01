# Pinned icon provenance, licensing and minimal export plan

Research/review only, 2026-11-18, `/root/parity_gate`. No production assets/code were changed, no root oracle was built and no work was delegated. **The artwork subset has verified source/DLL provenance; GUI/raster/product parity remains FAIL/open.**

## License conclusion

Keep application code MIT, while distributing the icon artwork with its applicable **Apache-2.0** license and notices. Do not label the extracted artwork MIT-only merely because MaterialDesignInXamlToolkit's root license is MIT. The pinned PackIconKind explicitly identifies Material Design Icons as its source and points to that collection's license. That collection's historical license separates icons/fonts (Apache-2.0 or their applicable original license) from non-icon code (MIT). This policy already existed before the toolkit snapshot: MaterialDesign LICENSE commit `6d3df9c74210eb961f2c209e2a458e6bc908dfe3`, 2020-09-09. [Pinned enum](https://github.com/MaterialDesignInXAML/MaterialDesignInXamlToolkit/blob/11b6757ab0d8a385b150544030cccee74a56599d/MaterialDesignThemes.Wpf/PackIconKind.cs), [historical artwork license](https://github.com/Templarian/MaterialDesign/blob/6d3df9c74210eb961f2c209e2a458e6bc908dfe3/LICENSE).

Recommended concrete distribution: preserve the full pinned toolkit MIT license, the historical Material Design/Pictogrammers license statement, full Apache-2.0 text, selected-icon author/provenance manifest and an asset README identifying the extraction/conversion. Apache section4 requires a license copy, prominent change notices on modified files and retention of applicable source notices. If a relevant upstream NOTICE exists, retain its relevant attribution content as specified; no NOTICE was present in either inspected historical repository tree (`svg/license.svg` is an icon, not NOTICE). A third-party notices entry is still a sensible place to expose this provenance in source and packaged distributions; it is not a requirement to invent an upstream NOTICE. [Toolkit MIT](https://github.com/MaterialDesignInXAML/MaterialDesignInXamlToolkit/blob/11b6757ab0d8a385b150544030cccee74a56599d/LICENSE), [Apache section4](https://www.apache.org/licenses/LICENSE-2.0).

For each new SVG, label the conversion accurately, e.g. extracted from the pinned factory, SVG container added, original path geometry unchanged; retain applicable copyright/attribution. Do not invent copyright dates or claim the application owns the original artwork. The selected historical metadata attributes artwork to Google, Michael Irigoyen, Michael Richins, Austin Andrews, GreenTurtwig and Simran; preserve those recorded credits rather than a guessed latest icon pack's author list. No corresponding extra per-icon notice/license files or license annotations appeared in the inspected selected historical SVG files.

## Exact provenance, not a guessed MDI version

The original project pins MaterialDesignThemes **4.7.0**. Toolkit tag commit is `11b6757ab0d8a385b150544030cccee74a56599d`; factory SHA256 is **53e74a1ce0b3bff5839eb3c87ed33bee9afe0d06ee3e36a627d238e83913ca6f**. The factory's last update commit is `4c4a7543ff0a6bca8376fe3a03e10324d6a52249` (2023-01-05). Its generator fetched a live materialdesignicons.com package API, not an NPM semantic version. Do not invent a Material Design Icons release number from toolkit4.7.0.

An independently identified historical MDI repository snapshot, `190e9e00f50f98b02fd8bc5fbb78847dd5408bef` (2022-12-29), contains **byte-identical path data for all selected names**, along with author/alias metadata and the same license policy. This proves the selected-artwork correspondence; it does not establish that this Git commit was the live generator's exact source revision. `historical-selected-provenance.json` states that distinction. The initial SVG comparison used an invalid naive attribute regex and was discarded; the corrected comparison uses an XML path attribute parser. Both raw SVGs and the invalid preflight result are preserved transparently.

## Actual unchanged-DLL verification executed

Official NuGet package `materialdesignthemes/4.7.0`, member **lib/net7.0/MaterialDesignThemes.Wpf.dll**, hashes to **117099a3319c9fb0e368e2dbc931a2c0a78c95544b51917c8dfb698f466dc49b**. This is exactly the authenticated original release DLL hash in native-initial/reference-summary.json; other target-framework DLLs do not match and were not substituted.

A private native .NET9.0.0/SDK9.0.100 harness loaded only PackIconKind and private PackIconDataFactory.Create from that unchanged assembly. This uses no WPF control instantiation and needs no Windows runtime. It retrieved actual enum values and dictionary strings: **34 requested names, 33 unique geometries, zero differences against the pinned source**. The original dictionary contains7242 entries; only the selected subset was emitted as research data, not a generated SVG catalog. `package-provenance.json`, `original-dll.json`, `dll-comparison.json`, the package/DLL, source and native harness preserve the complete evidence.

Reproduce with the private project's Release Probe.dll, actual .NET9 with roll-forward disabled, the hash-checked net7.0 DLL and selected-manifest.json. The production export checker should enforce the assembly hash first, then exact requested name→numeric enum→canonical key→path string matches, source hashes, SVG path attributes and an exact allowlist of generated files. A changed/missing alias or fallback icon must fail, not silently use a current catalog entry.

## Minimal subset

`selected-manifest.json` contains exact enum values, canonical keys, raw paths and SHA256 for every requested name.

First-frame/MPV/axis slice: Play, Pause, Stop, PowerPlug, Cog, HelpCircleOutline, Plus, ChevronDown, ChevronUp, MotionPlayOutline, AutoStart, FileDownload, Download, FolderOpen, DatabaseSearch, FileReplaceOutline, LinkPlus, SkipForward, FastForward, File, FlipVertical, MotionPauseOutline, LinkVariant, Motion, ChartSnakeyVariant, CarSpeedLimiter, ChartBellCurve, Home, Circle. These are29 unique geometries. Settings is an additional source spelling of Cog, not a separate asset.

For existing Script menu/clear workflows add only Close, Reload, LockOpenVariantOutline and Lock: **33 total unique assets**. Further dialogs should add their actual required names deliberately rather than exporting the full7242-entry catalog.

Confirmed aliases:

| Original spelling | Canonical factory key | Enum value |
|---|---|---:|
| Settings | Cog |1960|
| AutoStart | RefreshAuto |5451|
| ChartSnakeyVariant | ChartSankeyVariant |1598|

Keep a tiny explicit alias map to one canonical geometry; do not infer aliases from modern kebab-case names. Native window minimize/maximize/close glyphs are defined by the original window theme's own templates and must be reviewed separately, not replaced with arbitrary PackIcon Window* glyphs. AB remains original text, not an invented icon.

The existing manually simplified assets differ from actual source. Exact Play is `M8,5.14V19.14L19,12.14L8,5.14Z`; Pause is `M14,19H18V5H14M6,19H10V5H6V19Z`; Stop is `M18,18H6V6H18V18Z`. Even visually equivalent rewrites should not replace the raw expected strings in the export provenance check.

## Geometry and remaining visual verification

Pinned Generic.xaml uses a **24×24 Canvas in a Viewbox**, with Path.Data bound to the factory and Fill bound to Foreground. Preserve that full viewport; do not crop/recenter to path bounds, simplify coordinates, add strokes or snap the0.14 Play offset away. WPF StreamGeometry's default fill rule is **EvenOdd**; an SVG wrapper should explicitly preserve `fill-rule="evenodd"` rather than rely on SVG's different default. The pinned WPFv9.0.0 generated StreamGeometry source confirms that default and is retained. [Pinned template](https://github.com/MaterialDesignInXAML/MaterialDesignInXamlToolkit/blob/11b6757ab0d8a385b150544030cccee74a56599d/MaterialDesignThemes.Wpf/Themes/Generic.xaml), [WPF default](https://github.com/dotnet/wpf/blob/v9.0.0/src/Microsoft.DotNet.Wpf/src/PresentationCore/System/Windows/Media/Generated/StreamGeometry.cs).

Exact source/DLL strings do not prove equal raster output. Next verification must render the actual unchanged WPF PackIcon at original6/16/18/19/20/21/22/24/28/30px sizes, foreground/opacity states, and compare a GPUI SVG atlas at96DPI with matching bounds and viewport. Include holes/overlap geometries and the Play fractional offset. Preserve native asset mask/tint behavior, inherited disabled opacity, control hitbox size, hover/ripple, progress composition and layout rounding. No such WPF/GPUI raster-pair pass is claimed here.

**Whole GUI/product gate remains FAIL. No commit approval.**
