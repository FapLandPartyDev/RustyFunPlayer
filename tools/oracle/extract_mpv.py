"""Extract the original mpv property decoder without transport or desktop dependencies."""

from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SOURCE = ROOT / "reference/upstream/Source/MultiFunPlayer"
DESTINATION = ROOT / "tools/oracle/MpvSource.cs"


def extract():
    source = (SOURCE / "MediaSource/ViewModels/MpvMediaSource.cs").read_text(encoding="utf-8-sig")
    start = source.index("                try\n                {\n                    var document")
    end = source.index("                catch (JsonException) { }", start)
    decoder = source[start : end + len("                catch (JsonException) { }")]
    start = source.index("        static string CreateMessage(params string[] arguments)")
    end = source.index("        try\n        {", start)
    create_message = source[start:end]
    start = source.index("                var messageString = message switch")
    end = source.index("\n\n                if (string.IsNullOrWhiteSpace(messageString))", start)
    # The original switch is unchanged except for returning its value directly.
    command = source[start:end].replace("var messageString =", "return", 1)
    extensions = (SOURCE / "Common/Extensions.cs").read_text(encoding="utf-8-sig")
    start = extensions.index("    public static bool TryToObject<T>")
    end = extensions.index("    public static bool EnsureContainsObjects", start)
    return (
        "// Generated from unchanged MIT upstream source (Yoooi); do not edit.\n"
        "using MultiFunPlayer.Common;\nusing Newtonsoft.Json;\nusing Newtonsoft.Json.Linq;\n\n"
        "internal sealed partial class MpvOracle\n{\n"
        "    private bool nextPositionChangedIsSeek;\n"
        "    internal void ReadLine(string message)\n    {\n        do\n        {\n"
        + decoder
        + "\n        } while (false);\n    }\n}\n"
        + "internal static class MpvWireOracle\n{\n    internal static string Format(object message)\n    {\n"
        + create_message
        + command
        + "\n    }\n}\n"
        "namespace MultiFunPlayer.Common\n{\ninternal static class MpvJsonExtensions\n{\n"
        + extensions[start:end]
        + "}\n}\n"
    )


def check():
    if DESTINATION.read_text() != extract():
        raise SystemExit("Mpv decoder extraction differs from untouched upstream source")


if __name__ == "__main__":
    DESTINATION.write_text(extract())
