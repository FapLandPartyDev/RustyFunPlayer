using System.Globalization;
using MultiFunPlayer.Common;
using MultiFunPlayer.Script;

internal static class EqualityFixtures
{
    internal static object Generate()
    {
        ulong[] patterns = [0, 0x8000000000000000, 0x3fe0000000000000, 0x3ff0000000000000,
            0x7ff0000000000000, 0xfff0000000000000, 0x7ff8000000000042, 0xfff8000000000100,
            0x7ff0000000000042];
        var numbers = patterns.SelectMany(left => patterns.Select(right => {
            var a = BitConverter.UInt64BitsToDouble(left); var b = BitConverter.UInt64BitsToDouble(right);
            var aFrames = new KeyframeCollection([new Keyframe(0, a)]);
            var bFrames = new KeyframeCollection([new Keyframe(0, b)]);
            return new {
                Left = left.ToString("x16", CultureInfo.InvariantCulture), Right = right.ToString("x16", CultureInfo.InvariantCulture),
                Position = new Keyframe(a, .5) == new Keyframe(b, .5),
                Value = new Keyframe(0, a) == new Keyframe(0, b),
                ChapterStart = new Chapter("x", a, 1) == new Chapter("x", b, 1),
                ChapterEnd = new Chapter("x", 0, a) == new Chapter("x", 0, b),
                Bookmark = new Bookmark("x", a) == new Bookmark("x", b),
                Collection = aFrames.Equals(bFrames),
                Resource = new ScriptResource("x", "source", aFrames, null, null).Equals(new ScriptResource("x", "source", bFrames, null, null))
            };
        })).ToArray();
        (string Name, string Source)[] origins = [(null, null), ("", ""), ("name", "source"), ("Name", "source"), ("name", "Source"), ("日本語", "/tmp/a")];
        var resources = origins.SelectMany(left => origins.Select(right => new {
            LeftName = left.Name, LeftSource = left.Source, RightName = right.Name, RightSource = right.Source,
            Equal = new ScriptResource(left.Name, left.Source, null, null, null).Equals(new ScriptResource(right.Name, right.Source, null, null, null))
        })).ToArray();
        var linkedResources = origins.SelectMany(left => origins.SelectMany(right =>
            new[] { false, true }.SelectMany(leftLinked => new[] { false, true }.Select(rightLinked => {
                ScriptResource a = new(left.Name, left.Source, null, null, null);
                ScriptResource b = new(right.Name, right.Source, null, null, null);
                if (leftLinked) a = ScriptResource.LinkTo(a);
                if (rightLinked) b = ScriptResource.LinkTo(b);
                return new {
                    LeftName = left.Name, LeftSource = left.Source, RightName = right.Name, RightSource = right.Source,
                    LeftLinked = leftLinked, RightLinked = rightLinked, Equal = a.Equals(b),
                    ObjectEqual = ((object)a).Equals(b), BaseOperator = a == b,
                    InterfaceOperator = (IScriptResource)a == (IScriptResource)b,
                    EqualHash = !a.Equals(b) || a.GetHashCode() == b.GetHashCode()
                };
            })))).ToArray();
        return new { Numbers = numbers, Resources = resources, LinkedResources = linkedResources };
    }
}
