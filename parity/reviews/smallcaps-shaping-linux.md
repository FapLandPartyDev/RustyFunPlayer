# Independent small-capitals typography review

Verdict: PASS for the reviewed feature selection, preserved font tables and shaping corpus. FAIL/open for baseline/raster parity and the complete view, GUI and product. This report does not approve a commit or the Linux/NixOS port.

This read-only review freezes the evidence listed in scope-hashes.json and archive-manifest.json. No production edits, root oracle builds, Windows VM executions or subagents were used. The Linux image was supplied by the parent, not independently generated in this review. It is the existing gui-smoke-markers-axis-invert/initial.png, rather than a new keyboard-build capture. Its image hash is 4d852e01a085bbccf85e00906543e70488c7c0c985bd6c76b1b9ea20e49be22d. The original authenticated 96-DPI idle client image hash is a7f59a71531ff366a157312191d13a609627553ee69ce05053fbce0921ec081f. These images show different container positions; their whole-window states are not geometrically equivalent.

## Feature and font result

The pinned WPF v9.0.0 LineServicesRun.cs maps FontCapitals.AllSmallCaps to SmallCapitals and SmallCapitalsFromCapitals, both value 1, at lines 809–810. DWriteFontFeatureTag.h maps these to smcp and c2sc. The copied mapping source SHA256 is b76d1c42606a53bd64bcd59fc6f41addf0d5325d3c7d999e20acbfc00b17791d. Typography defaults enable kerning and standard ligatures. The current all_small_caps helper selects the same two tags without uppercasing or shrinking the input text.

The frozen helper body SHA256 is 4e930565bc1467fa662c7e5727b7f4ed170d656ac3d802fb667d995d00851f9f. Whole widgets.rs is f7e76a54c4babb60e52ee10a1110fefb6cd840fc6ee880687d5ffa608b392e64; values.rs is a5abf7ef05c6272ba0e4408004b7d4ab819102d1f18b0bf223f589b5410c32fe. The whole-widget hash moved during review for a separate focus-ring change; the small-caps body did not change. This is not an approval of the new focus policy or other concurrent UI changes.

The AxisValues label explicitly uses 14px Bold with its original raw text “Axis values”; the friendly-name label inherits 14px Bold and uses raw metadata such as “Up/Down”. Both receive these features. The source reviewed does not substitute ordinary uppercase for true small capitals.

All twelve original embedded Roboto faces and current namespaced MFP Roboto faces have byte-identical GSUB, GPOS, glyf, loca, hmtx and cmap tables, and contain both features. Original/current font provenance and licenses are retained under fonts/. Namespacing changes name records and SFNT bookkeeping, not the compared glyph data.

The independent HarfBuzz 6 probe covered 528 cases: twelve faces, eleven strings and four feature settings (none, smcp, c2sc, both). Each case shaped both original and namespaced fonts, yielding 1,056 font runs. Glyph IDs, advances, offsets, extents and union bounding boxes match original/current. The case families AXIS VALUES/Axis values/axis values and UP/DOWN/Up/Down/up/down converge with both features; single-feature and no-feature controls distinguish the intended behavior.

Actual pinned Linux GPUI uses gpui-pre-wgpu 0.3.12 CosmicTextSystem, cosmic-text 0.19.0 and harfrust 0.5.2. The source passes font features through the font key, cosmic attributes and shape-plan cache. A separate private executable using exactly harfrust 0.5.2 matched the independent HarfBuzz glyph IDs/advances/offsets for all 1,056 runs. An additional rustybuzz 0.20.1 comparison also matched, but rustybuzz is not the production Cosmic shaper and is only corroboration. This establishes no actual DirectWrite glyph-ID runtime comparison or GPUI fallback/font-selection proof.

For the original Bold face at 14px, both features produce these unhinted design-space-scaled metrics (y up):

| Text | Advance | Ink bounds (left,bottom,right,top) |
| --- | ---: | --- |
| Axis values | 75.1611328125 | -0.0068359375,-0.109375,74.6689453125,8.0732421875 |
| Up/Down | 56.08203125 | 0.6357421875,-0.8544921875,55.3984375,9.953125 |

For comparison, ordinary uppercase without these features advances 85.6611328125 and 64.3671875 respectively. The intended result is not merely uppercase at the same size.

## Native ink and baseline finding remains open

Bboxes below are half-open integer image coordinates. Thresholds select darker pixels; they are measurement controls, not a raster-equivalence metric. Full threshold results and pixel counts are in native-bboxes.json. Friendly-name background and rendering coverage differ, so the darkest core is the cleaner comparison.

| Label/image | Row origin y | Dark core threshold | Core bounds | Core size | Wider ink threshold | Ink bounds |
| --- | ---: | ---: | --- | --- | ---: | --- |
| Axis values/original | 305 | 100 | 24,320,97,328 | 73×8 | 200 | 23,320,98,328 |
| Axis values/current | 318 | 100 | 23,332,96,340 | 73×8 | 200 | 22,332,97,340 |
| Up/Down/original | 259 | 160 | 488,273,542,283 | 54×10 | 220 | 487,272,543,283 |
| Up/Down/current | 262 | 160 | 488,275,542,285 | 54×10 | 220 | 488,274,542,285 |

Thus Axis values starts 15px down from the original row and 14px down in the Linux row. The friendly-name dark core starts 14px down originally and 13px down currently. Both current labels sit one pixel higher within their respective rows. Axis values also has a one-pixel horizontal position difference in the captured state. Wider ink/dark-core widths are consistent with the chosen small-cap glyphs, while antialiasing/coverage and positions do not match. No pixel or baseline PASS is justified, and no ad-hoc +1px top offset is approved.

## Source-based line-height guidance

Original UIA records a 17px-high AxisValues TextBlock at 14px font size and 96 DPI. The original Bold font has unitsPerEm 2048, hhea ascent/descent/gap 1900/-500/0, OS/2 typo metrics 1536/-512/102 and Windows metrics 1946/512; USE_TYPO_METRICS is false. Hhea height at 14px is 16.40625; Windows height is 16.802734375. These are compatible with a 17px observed line box. They do not by themselves prove which DirectWrite metric/rounding path produced it: ceil(hhea height) and round(Windows height) both yield 17.

GPUI's default authored line height is phi (approximately 1.618), so this 14px text is measured with a snapped 23px line height. An explicit 17px line height is a source/evidence-supported candidate for these particular 14px Roboto labels at captured 96 DPI. It is not an approved global line-height, general DPI formula or baseline fix.

The alignment rounding also differs. FrameworkElement.ComputeAlignmentOffset centers using half the remaining space, then its layout-rounding path calls UIElement.RoundLayoutValue. At scale 1 this is Math.Round, which uses nearest-even: centering a 17px box in a 36px row yields 9.5→10. GPUI's Taffy snapping rounds a half toward zero, yielding 9 for that offset. The source policies are consistent with the observed one-pixel gap, but this is a source-based explanation rather than a native DirectWrite execution proof.

Merely changing 23 to 17 can leave the glyph baseline unchanged: GPUI line painting adds (line_height−ascent−descent)/2 to its ascent. A centered hhea-based model gives 22.28515625px baseline for both a 23px box at top 6 and a 17px box at top 9. The line-box, alignment snapping and baseline calculation therefore need to be considered together. Use a font/control-aware layout and snapping policy, then compare native captures; do not compensate with a margin or top hack. Actual baseline metrics, other sizes/fonts, fallback scripts, non-96-DPI rendering, Windows/macOS GPUI and full WPF raster parity remain unverified.

## Reproduction and provenance

shape.py generates the independent HarfBuzz corpus and compares font tables; font-shaping.json and shaping-summary.json retain outputs. harfrust/ contains the separate actual-production-shaper probe and Cargo.lock; harfrust.log records its 1,056-run result. rustybuzz/ retains the extra comparison. measure.py and native-bboxes.json retain image extraction. finalize.py freezes sources/fonts/metrics and scope-hashes.json. Private executables are retained in binaries/; build target caches are excluded from the archive.

Copied primary source corresponds to https://github.com/dotnet/wpf/tree/v9.0.0 and the exact pinned GPUI/Cosmic crate versions; original font provenance is in fonts/provenance.json. This review preserves the supplied native-image provenance limitation and does not bind either screenshot to a mutable later target/debug binary. No conclusion here closes full GUI, application wiring, plugin, native cross-platform runtime, NixOS runtime or complete-product acceptance.
