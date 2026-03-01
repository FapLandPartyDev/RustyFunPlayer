#!/usr/bin/env python3
"""Extract unchanged provider algorithms while leaving dialogs and registration outside the numeric oracle."""

import argparse
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SOURCE = ROOT / "reference/upstream/Source/MultiFunPlayer/MotionProvider"
HEADER = """// Generated from unchanged MIT upstream source (Yoooi); do not edit.
using System.Collections.Specialized;
using System.ComponentModel;
using System.IO;
using System.Reflection;
using System.Windows;
using MultiFunPlayer.Common;
using MultiFunPlayer.Script;
using Newtonsoft.Json;
using PropertyChanged;
using Stylet;

"""


def outputs():
    base = (SOURCE / "AbstractMotionProvider.cs").read_text(encoding="utf-8-sig")
    base = base[
        base.index("internal abstract class AbstractMotionProvider") : base.index(
            "    protected static void RegisterActions"
        )
    ]
    providers = []
    manager = (SOURCE / "IMotionProviderManager.cs").read_text(encoding="utf-8-sig")
    manager = manager[
        manager.index("    public IMotionProvider GetMotionProvider(") : manager.index(
            "    public void Handle(SettingsMessage"
        )
    ]
    for filename, start, end in (
        ("RandomMotionProvider.cs", '[DisplayName("Random")]', "    public static void RegisterActions"),
        ("PatternMotionProvider.cs", "public enum PatternType", "    public static void RegisterActions"),
        (
            "CustomCurveMotionProvider.cs",
            '[DisplayName("Custom Curve")]',
            "    public static void RegisterActions",
        ),
        ("LoopingScriptMotionProvider.cs", '[DisplayName("Looping Script")]', "    public void SelectScript"),
    ):
        source = (SOURCE / "ViewModels" / filename).read_text(encoding="utf-8-sig")
        providers.append(source[source.index(start) : source.index(end)] + "}\n")
    return {
        ROOT / "tools/oracle/MotionBaseSource.cs": HEADER
        + "namespace MultiFunPlayer.MotionProvider;\n\n"
        + base
        + "}\n",
        ROOT / "tools/oracle/MotionSource.cs": HEADER
        + "namespace MultiFunPlayer.MotionProvider.ViewModels;\n\n"
        + "\n".join(providers),
        ROOT / "tools/oracle/MotionManagerSource.cs": HEADER
        + "namespace MultiFunPlayer.MotionProvider;\n\ninternal sealed partial class MotionManagerOracle\n{\n"
        + manager
        + "}\n",
    }


def check():
    for path, expected in outputs().items():
        if path.read_text() != expected:
            raise SystemExit(f"Provider extraction differs from untouched upstream: {path.name}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    if parser.parse_args().check:
        check()
    else:
        for path, expected in outputs().items():
            path.write_text(expected)


if __name__ == "__main__":
    main()
