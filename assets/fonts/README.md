The twelve Roboto faces recorded here come from the fonts embedded in the unchanged public MFP 1.32.1 release. They match the [MaterialDesignInXamlToolkit v4.7.0 sources](https://github.com/MaterialDesignInXAML/MaterialDesignInXamlToolkit/tree/v4.7.0/MaterialDesignThemes.Wpf/Resources/Roboto) byte for byte before modification. The original files are preserved in [the pinned reference archive](../../reference/fonts/roboto-1.32.1.zip); [provenance.json](provenance.json) records original and distributed hashes.

Only the five upright Light, Regular, Medium, Bold and Black faces are distributed and embedded, because the interface renders no italic or Thin text. The seven omitted faces (Thin and all italics) are marked `"Distributed": false` in the provenance; the check still regenerates them from the pinned archive and verifies their hashes, and rejects a stray copy in this directory.

The distributed fonts use the private family name `MFP Roboto`. This is a modification: only name records and SFNT checksums/offsets change. Glyphs, outlines, hints, character maps, kerning, weights and metrics remain unchanged. The private name prevents an installed Roboto version from shadowing the application's embedded fonts. [namespace.py](../../tools/fonts/namespace.py) reproduces and verifies this transformation without network access:

```sh
python3 tools/fonts/namespace.py --check
```

Roboto font software is Copyright 2011 Google Inc. All Rights Reserved, licensed under [Apache License 2.0](LICENSE.txt). These notices and the original embedded copyright/license records are retained. The application source remains MIT. This font check does not establish rendering, fallback-font, Consolas or full GUI parity.

`smart-limit-output.svg` contains three vertical chart labels drawn from the same Apache-2.0 `Roboto-Bold.ttf` glyph outlines. The labels use the original 9 px percentage and 11 px small-cap title sizes. GPUI uses the outlines for rotated labels on systems without Roboto installed.
