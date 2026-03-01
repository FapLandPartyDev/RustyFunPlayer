#!/usr/bin/env python3
"""Retain unchanged notification, loop and seek methods for a virtual-clock oracle."""

import argparse
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SOURCE = ROOT / "reference/upstream/Source/MultiFunPlayer/UI/Controls/ViewModels/ScriptViewModel.cs"
DESTINATION = ROOT / "tools/oracle/CadenceSource.cs"


def extract():
    source = SOURCE.read_text(encoding="utf-8-sig")
    updates = source[
        source.index("        void UpdateUi()") : source.index(
            "\n    public void Handle(MediaPathChangedMessage"
        )
    ]
    # The final brace closes UpdateThread. Keep only its two local functions.
    updates = updates[: updates.rfind("    }")]
    seek = source[
        source.index("    private void SeekMediaToTime(double time)") : source.index(
            "    private Task _autoSkipToScriptStartTask"
        )
    ]
    return (
        "// Generated unchanged from MIT upstream (Yoooi); do not edit.\n"
        "using MultiFunPlayer.Common;\nusing Execute = CadenceDispatcher;\n\n"
        "namespace MultiFunPlayer.UI.Controls.ViewModels;\n\n"
        "internal sealed partial class CadenceOracle\n{\n" + updates + seek + "}\n"
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    expected = extract()
    if args.check:
        if DESTINATION.read_text() != expected:
            raise SystemExit("Cadence extraction differs from untouched upstream")
    else:
        DESTINATION.write_text(expected)


if __name__ == "__main__":
    main()
