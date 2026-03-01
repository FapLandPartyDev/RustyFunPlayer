#!/usr/bin/env python3
"""Extract original seek, gap and loop commands without a desktop dependency."""

import argparse
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SOURCE = ROOT / "reference/upstream/Source/MultiFunPlayer/UI/Controls/ViewModels/ScriptViewModel.cs"
DESTINATION = ROOT / "tools/oracle/MediaControlsSource.cs"
EXTENSIONS = ROOT / "reference/upstream/Source/MultiFunPlayer/Common/Extensions.cs"


def extract():
    source = SOURCE.read_text(encoding="utf-8-sig")
    gap_start = source.index("    private void SkipGap(double minimumSkip")
    gap_end = source.index("    #endregion", gap_start)
    methods = source[gap_start:gap_end]
    methods += source[
        source.index("    private void SeekMediaToPercent(") : source.index(
            "    private Task _autoSkipToScriptStartTask"
        )
    ]
    loop_start = source.index("    private void SeekMediaToScriptStart(double offset")
    methods += source[loop_start : source.index("    #endregion", loop_start)]
    extensions = EXTENSIONS.read_text(encoding="utf-8-sig")
    try_get = extensions[
        extensions.index("    public static bool TryGet<T>(this IReadOnlyList<T>") : extensions.index(
            "    public static IEnumerable<T> NotNull<T>"
        )
    ]
    not_null = next(
        line for line in extensions.splitlines() if "public static IEnumerable<T> NotNull<T>" in line
    )
    return (
        "// Generated unchanged from MIT upstream (Yoooi); do not edit.\n"
        "using MultiFunPlayer.Common;\nusing MultiFunPlayer.Script;\n\n"
        "namespace MultiFunPlayer.UI.Controls.ViewModels\n{\n"
        "internal sealed partial class EngineOracle\n{\n" + methods + "}\n}\n"
        "namespace MultiFunPlayer.Common\n{\ninternal static class MediaControlEnumerableExtensions\n{\n"
        + try_get
        + not_null
        + "\n}\n}\n"
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    expected = extract()
    if args.check:
        if DESTINATION.read_text() != expected:
            raise SystemExit("Media control extraction differs from untouched upstream")
    else:
        DESTINATION.write_text(expected)


if __name__ == "__main__":
    main()
