# Provider shortcut visual repair at 96 DPI

**Independent scoped visual pass** on Linux ELF `f60e9e0984f7e094892211c5430af629c567be60e77335f0682d9f18c2e58ee9`. The ten original 96-DPI states came from public, unchanged MFP 1.32.1 running on Windows. Their checksums were revalidated with the [initial review](../provider-visual-review.LcEEzLOT/REVIEW.md) still preserved. The new native screenshots were captured at 96 DPI and compared at their original pixel size. The Linux measurements use the white fill edge and can exclude about one pixel of border on each edge.

| Matched state | Windows | Repaired Linux |
| --- | --- | --- |
| Custom Curve Points, default and edited | 340 × 285 | 340 × 280 |
| Custom Curve Reset, default checked | 190 × 92 | 190 × 93 |
| Looping Script, unset | 190 × 99 | 190 × 95 |
| Looping Script, filled and focused | 340 × 99 | 340 × 95 |
| Pattern Speed, Random Octaves and Random Lacunarity | 190 × 100 | 190 × 96 |
| Random Persistence | 192 × 100 | 190 × 96 |
| Direct L0 Random, Advanced expanded | 256 × 315 | 256 × 317 |

The first label starts at x21 and y36–37 on Linux, within one pixel of Windows. Unset axes are blank, selected target clear precedes the dropdown arrow, and the default numeric labels and values agree. The number rows use an underline with right-aligned values and adjacent plus and minus in the original order. The Reset checkbox remains checked by default. The Curve plots retain their 300 × 150 dimensions and Step point positions, and now render the original 12 px blue-gray filled handles. Linux plot y114 is one pixel above original y115.

The live path fixture typed the same Windows reference string into the open Linux editor. It recorded widths of 190, 340, 190, and 190 px across empty, long, short, and cleared states. Focus at the text end leaves the complete filename visible along with its preceding directory. The underline indicates focus, the inline clear empties the path, and the persisted target remains L0. A separate native Octaves test clicked the two new buttons and confirmed 1 → 2 → 1, with 1 saved on dismissal.

Direct Advanced Random restored the original popup width, 24 px headers, and 28 px number-row cadence. The Octaves and Persistence labels start at the same relative y185 and y213 as the original. The L0 provider, speed, range, defaults, and preview are visible together.

Minor residual differences include the smaller Linux close glyph and chevrons, the outline treatment of the path clear icon, about one character of additional left-side path clipping, slight heading offsets in direct Random, and differences in graph shadow, typography, and focus styling. Curve interpolation was configured via a saved profile, and the original retains focus there. The last edit was focus-matched for the path. The reference set did not cover open menus, help tooltips, Serial, other dialogs or physical output. No production source was edited.

[Curve, Reset and Looping Script pairs](comparison-curve-and-script.png) · [Pattern and Random pairs](comparison-pattern-and-random.png) · [Exact geometry](measurements.json) · [Live path width receipts](live/typing-widths.json) · [Saved live settings](live/profile-receipts.json)
