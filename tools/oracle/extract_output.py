"""Extract original output mapping, lazy filtering and write/commit order verbatim."""

import argparse
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SOURCE = ROOT / "reference/upstream/Source/MultiFunPlayer"
DESTINATION = ROOT / "tools/oracle/OutputSource.cs"


def extract():
    base = (SOURCE / "OutputTarget/AbstractOutputTarget.cs").read_text(encoding="utf-8-sig")
    mapping = base[
        base.index("    protected double GetValue(") : base.index("    protected void BeginEventPolling")
    ]
    serial = (SOURCE / "OutputTarget/ViewModels/SerialOutputTarget.cs").read_text(encoding="utf-8-sig")
    fixed = serial[
        serial.index("                    var values = context.SendDirtyValuesOnly") : serial.index(
            "                });",
            serial.index("                    var values = context.SendDirtyValuesOnly"),
        )
    ]
    polled = serial[
        serial.index("                    var settings = AxisSettings[axis];") : serial.index(
            "                }, token);",
            serial.index("                    var settings = AxisSettings[axis];"),
        )
    ]
    extensions = (SOURCE / "Common/Extensions.cs").read_text(encoding="utf-8-sig")
    merge = extensions[
        extensions.index("    public static void Merge<TKey, TValue>") : extensions.index(
            "    public static int IndexOf<T>(this IReadOnlyObservableCollection"
        )
    ]
    return (
        "// Generated from unchanged MIT upstream source (Yoooi); do not edit.\n"
        "using MultiFunPlayer.Common;\nusing NLog;\n"
        "using MultiFunPlayer.UI.Controls.ViewModels;\n\n"
        "namespace MultiFunPlayer.OutputTarget\n{\ninternal partial class OutputOracle\n{\n"
        + mapping
        + "internal void Fixed(OutputSerialBoundary serialPort, "
        "TCodeThreadFixedUpdateContext context, double elapsed)\n{\n"
        + fixed
        + "}\ninternal void Polled(OutputSerialBoundary serialPort, "
        "DeviceAxis axis, DeviceAxisValueEvent axisEvent)\n{\n"
        + polled
        + "}\n}\n}\nnamespace MultiFunPlayer.Common\n{\ninternal static class OutputMergeOracle\n{\n"
        + merge
        + "}\n}\n"
    )


def check():
    if DESTINATION.read_text() != extract():
        raise SystemExit("Output extraction differs from untouched upstream source")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    if parser.parse_args().check:
        check()
    else:
        DESTINATION.write_text(extract())
