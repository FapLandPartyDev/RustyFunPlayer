# Independent marker-strip review: model/content PASS; rendering FAIL/open

The scoped numerical model and tooltip-content factories PASS against the original source on the frozen inputs below. Marker-strip rendering, pointer/popup equivalence and the full UI/product remain FAIL/open. This is not feature/visual parity acceptance and does not authorize a first commit. No production files, root oracle files or dependency sources were modified by this reviewer; no subagents were used.

## Frozen subject

Final parent-declared freeze, independently verified before private rebuild:

| Source | SHA-256 |
|---|---|
| crates/rfp-ui/src/app/markers.rs | 8f47cf6843a6efcb80ab5a5ab3762c692ee0b86126893f86426bf5b86bd994ec |
| crates/rfp-ui/src/app/timeline.rs | 1d0df6e695d51139542b27b474c0767160c403d43419662988bd4ca5c7e729c9 |
| crates/rfp-ui/src/app.rs | 10e66bd6e8d8d346be764f6b24ef60ad9f7f1301d211f85b17b9022af9f8d213 |

The original is MIT MultiFunPlayer1.32.1, commit36c08fbb99ac9398a63ff1cca1bbf68cd2228a94. `frozen/MarkersPreview.xaml.cs` SHA-256 d03b3978aaef4aca9fd0f0ce3894c824e5162bb8ee89db53963dfe8867ffa3d6; XAML c25a3c33cd65b9a896873b59873ea2f8af7c741e5b3b6615b1de6196a8bdba11. Initial and intermediate Rust snapshots and failures are retained; later source edits are not silently rebound to this freeze.

## Executed model/content evidence

The private net9.0/SDK9.0.100 helper runs on actual native .NET9.0.0. It compiles unchanged extracted original RefreshChapters/RefreshBookmarks bodies and ChapterModel/BookmarkModel getter bodies, the actual original Chapter/Bookmark collection and comparer source, and verbatim original tooltip-constructor lambdas. WPF properties/layout/events are explicit boundary inputs, not a substituted WPF implementation. The Color carrier is a uint source-palette projection; the helper does not execute WPF ColorConverter or WPF drawing. The dictionaries supply a declared axis enumeration order.

The private Rust helper compiles the actual frozen production refresh(), content() and time() bodies against a copied mfp-core, with minimal carriers for GPUI SharedString/context-free fields. It does not instantiate GPUI, simulate its event dispatch or render a screenshot. `extract.py`, `content_setup.py`, final extracted source and all source snapshots are included. `comparison-final.json` reports, independently for debug and thin-LTO Release:

- 4,968 cases and zero model/content differences.
- 16,272 original tooltip-content constructions, including804 expected conversion errors, and zero differences in kind/name, ticks, formatted time or error category.
- Duration/width/height boundaries, finite/nonfinite positions and endpoints, negative/outside clipping, empty/null and first-non-null source selection, filtered color cycling, narrow/zero-length chapters and pixel-floor boundaries, timestamp neighbors, multiple axes,4096 seeded random collection cases.

Expected values were produced by original code, never learned from Rust outputs. Raw input double bits, native outputs and both Rust outputs are preserved. The comparison normalizes a null rendered name to empty text and absent model lists to an empty rendered list; original null/list status remains recorded in native results. This is a render-model comparison, not approval of CLR collection/property identity, plugin view compatibility or the original private WPF ABI. Ill-formed UTF16 names are not represented by the current Rust String carrier and are not approved here.

The initial snapshot had three model mismatches for ActualHeight below1 and432 cases in which the old UI time helper substituted an error string for original fallible conversion. The height guard and typed content factory resolve those model/content paths in the final freeze. The native original creates tooltip content with TimeSpan.FromSeconds; first conversion precedes last conversion. Final production content() has the same ordering and retains its fallible Result rather than printing an error as tooltip text. Seek actions still convert the clipped start/end/bookmark seconds through TimeSpan before parent seek handling; source handlers and the tests support those target/tick values. UI error presentation/exception routing is not certified by this pure content test.

## Source-aligned behavior and original native checker evidence

Parent marker resource selection independently searches all axes for the first non-null chapter collection and first non-null bookmark collection. Some(empty collection) stops that search; it does not fall through to a later nonempty collection. It is independent of the selected axis tab. This matches the original two FirstOrDefault(value!=null) selectors for a supplied matching enumeration order. Original DeviceAxis IDs are sequential and the view wraps ConcurrentDictionary; arbitrary future device/configuration/order changes are not covered by a hardcoded SR6 vector.

Original chapter filtering/clipping is asymmetric and preserved: discard end<0/start>duration, then clamp only negative start and end above duration. Floor each endpoint separately. Middle width is max(0,right-left-12), so an otherwise narrower chapter still occupies12px with two6px endpoint controls. Bookmark hit width is7px, translated−3 from floor(position*width/duration), with two2px transparent side borders and a3px visible body. Chapters are painted before bookmarks. Only endpoint/bookmark click handlers seek; no marker background or chapter-middle free seeking handler was added. The scrubber canvas adds no hitbox. These are source findings, not actual hit-region interaction evidence.

`check_reference.py` uses the original native Windows96DPI `idle-default/client.png` and its actual UIAutomation bounds. MarkersPreview is client[11,185,578,18], KeyframesHeatmap[11,145,578,36]. White/#F8F8F8,10px squares and viewport origin(4,0)/(4,8) match all8,036 marker and18,368 heatmap interior pixels exactly, excluding a2px edge where rounded clipping/shadow/antialiasing apply. `reference-checkerboard.json` binds the screenshot and automation hashes and records zero interior mismatches. This verifies sampled ORIGINAL pixels against source checker math, not a GPUI pixel comparison. The supplied native state has no loaded media, chapters/bookmarks or marker hover; it is not an equivalent marker-content state.

MaterialDesignThemes4.7.0 primary source confirms the default light Body brush is alpha-DD black, Card background white, Card radius4; the app theme supplies the checker colors and implicitly sets Card ClipContent=true. The final Rust snapshot uses rgba(0x000000dd) instead of initial opaque424242, fixed5px tooltip gaps instead of font-dependent spaces, centered two-row content with requested bold name, immediate explicit hover state instead of the stock delayed/animated tooltip, a4px card style, and a separate marker content layer. Its explicit hover state now preserves chapter subregion-leave open/content behavior and permits an open blank content card after a failed first factory. These corrections are source-aligned; actual rendering/event ordering still requires validation.

The final timeline helper has separate marker-clipped and heatmap-unclipped scrubbers. It stores Canvas.Left, rejects infinite incoming property values while retaining the old value, treats NaN as automatic left0 and tests visibility from finite positive duration. Original XAML and .NET9 Canvas source support that rule: marker Canvas ClipToBounds=true, heatmap Card explicitly ClipContent=false, Canvas allows NaN and rejects infinity. Original WPF binding invalidation/layout/notification and snapping behavior have not been executed here; this is a source-based inference, not actual WPF runtime proof for the new stateful helper.

## Must remain FAIL/open

1. **Rounded child-content clipping is missing in the GPUI framework path.** GPUI ContentMask stores rectangular bounds only; Style::overflow_mask does not include radii. A rounded parent with overflow_hidden therefore does not round-clip the checker canvas, colored chapters/bookmarks or scrubber. The checker canvas fills a full square rectangle; original Card ContentClip is a rounded RectangleGeometry(radius4). Rectangular overflow clipping improves endpoint containment but does not establish original corner pixels or rounded hit regions. Preserve this concrete gap until implemented and visually checked.

2. **The popup is an in-window deferred/snap overlay.** Original AutoClosingPopup is a native WPF popup centered on the hovered target with vertical offset−40, can extend outside the parent, and closes/handles MouseEnter/Leave/Move/PreviewMove. The final GPUI snapshot uses anchored().snap_to_window() and closes from mouse move. Parent explicitly reports cross-platform native popup lifecycle is not implemented. Boundary placement, stationary-pointer entry/exit, movement propagation, native-window lifecycle, DPI and cross-platform behavior remain unapproved.

3. **Keyboard changes can synthesize GPUI hover leave.** At this frozen hash, targets use default on_hover. GPUI documents/tests default keyboard-modality filtering, including default_hover_listener_ends_after_key_press. WPF marker MouseEnter/Leave follows pointer crossings. A key press with stationary pointer can close the GPUI ChapterRoot/Bookmark popup. Use InputModalityIndependent or prove equivalent behavior; this source finding was sent after freeze and is still open in this snapshot.

4. **Layout rounding/snapping is not validated.** Original RootView DialogHost sets UseLayoutRounding=true, inherited by the controls, and bookmark/scrubber explicitly set SnapsToDevicePixels=true. GPUI uses f32 layout and raw quad positions. Fractional endpoint/position widths, stroke0.5 rasterization,6px targets, marker overlap, minimum12px chapter shapes,4px scrubber borders and rounded shadows need native loaded-state screenshots and interaction evidence. The pure double-floor model test does not establish these pixels.

5. **Fonts require their own actual render review.** Initial startup registered only regular Roboto(weight400), while the Linux GPUI backend chooses an available face's actual weight rather than guaranteeing synthetic bold. This was reported; parent now reports twelve exact original Roboto faces registered and a separate font review pending. That later font change is outside this marker source/probe freeze and is not approved here.

6. **Equivalent loaded/hovered native state is absent from this evidence.** No native GPUI application was run by this review, no WPF control was instantiated, and no equivalent chapter/bookmark/hover screenshot pair exists here. Parent's upcoming native GPUI integration smoke is separate evidence. No blanket feature/visual parity claim follows from source checks or passing headless data probes.

Global UI/product/plugin compatibility, parser/reader acceptance, settings/device workflows, source adapter completeness, NixOS acceptance and commit approval remain outside this scope and open.

## Reproduction and preservation

`generate.py` deterministically generates cases(seed0x128321). Native build/run uses private cwd/global.json, `/tmp/mfp-dotnet/dotnet`, explicit runtime9.0.0 with roll-forward disabled and local ICU library path. Rust uses1.100.0; private workspace members are core and the probe only; `[profile.release] lto="thin"` is retained. Final logs are `build-*-final.log`; raw outputs are `native-content.jsonl`, `debug-final.jsonl`, `release-final.jsonl`. Initial/intermediate observations remain under their original names.

Early private harness/environment mistakes (missing local ICU search path, an incorrect cwd-relative command, initial harness files not yet created) are preserved in logs and were corrected only in the private harness. They are not production defects. No original-root oracle assembly was rebuilt.

Primary retrieved sources and exact hashes/URLs are in `primary/provenance.json`: MaterialDesignInXAML tagv4.7.0 MaterialDesignLightTheme.cs, ResourceDictionaryExtensions.cs, Card.cs and card/light XAML; dotnet/wpf tagv9.0.0 Canvas.cs. GPUI dependency source excerpts/files, frozen app/reference source, probe sources, exact executed binaries and evidence hashes accompany the archive. Source alignment does not substitute for the missing native visual evidence.
