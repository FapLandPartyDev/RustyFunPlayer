"""Keep original path examples verbatim while invoking the actual native builder."""

from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SOURCE = ROOT / "reference/upstream/Source/MultiFunPlayer.Tests/MediaResourceInfoTests.cs"
DESTINATION = ROOT / "tools/oracle/MediaPathSamples.cs"


def extract():
    source = SOURCE.read_text(encoding="utf-8-sig")
    samples = source[
        source.index("    public static IEnumerable<object[]> ValidSamplePaths") : source.index(
            "    [Theory]"
        )
    ]
    return (
        "// Generated verbatim from MIT upstream tests (Yoooi); do not edit.\n"
        "internal static class MediaPathSamples\n{\n" + samples + "}\n"
    )


def check():
    if DESTINATION.read_text() != extract():
        raise SystemExit("Media path samples differ from untouched upstream tests")


if __name__ == "__main__":
    DESTINATION.write_text(extract())
