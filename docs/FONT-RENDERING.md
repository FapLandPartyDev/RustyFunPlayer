# Font rendering contract

The desktop embeds the original upright Roboto faces under the private `MFP Roboto`
family. Namespace changes preserve glyphs and layout tables; the font provenance
checker verifies those changes. A minimal Linux installation need not provide
a system UI font. Detached render roots, including native tooltips, must set
this family explicitly because they do not inherit the main view's text style.
The initial axis status tooltip violated this rule and panicked while resolving
`.SystemUIFont`; the failed capture remains in the independent review evidence.

Original `Typography.Capitals="AllSmallCaps"` is a shaping instruction. Keep the
original string and enable both `smcp=1` and `c2sc=1`; do not uppercase the string
or approximate the glyphs with a smaller font. AllSmallCaps uses exactly these
two features in [WPF 9 LineServicesRun.cs](https://github.com/dotnet/wpf/blob/v9.0.0/src/Microsoft.DotNet.Wpf/src/PresentationCore/MS/internal/TextFormatting/LineServicesRun.cs#L809).
The source SHA256 is
`b76d1c42606a53bd64bcd59fc6f41addf0d5325d3c7d999e20acbfc00b17791d`.
The [WPF feature tags](https://github.com/dotnet/wpf/blob/v9.0.0/src/Microsoft.DotNet.Wpf/src/DirectWriteForwarder/CPP/DWriteWrapper/DWriteFontFeatureTag.h)
map SmallCapitals to `smcp` and SmallCapitalsFromCapitals to `c2sc`. Both features
are present in the embedded Roboto GSUB tables.

The Axis Values header uses the original `Axis values` text, bold 14px and both
features. Axis friendly names use the same features and original 14px bold style.
Axis tabs inherit 14px from the original TabControl template; their script state
changes weight and color independently of selection. Earlier scoped visual
notes suggesting 13px tabs or a 12px uppercase values header are superseded by
these original-source rules, while their failed captures remain unchanged.

Matching source, fonts and feature tags does not establish raster parity.
The [independent shaping review](../parity/reviews/smallcaps-shaping-linux.md)
matched all 12 original/namespaced faces and 1,056 shaping runs, including the
actual Harfrust implementation used by the production shaper. Native captured
labels still sit one pixel higher within their rows than the Windows reference.
These observations remain historical evidence. The revised UI contract requires
the original appearance to be matched as closely as possible. Font, baseline,
spacing, shadow and animation differences require matched-state visual review
and may be accepted only when minor, including their combined effect. Preserve
readability, working fallback/tooltips, compact density, themes and every control
workflow. Actual rendering failures and materially different typography fail.
