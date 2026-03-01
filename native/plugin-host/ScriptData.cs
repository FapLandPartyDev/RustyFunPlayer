using MultiFunPlayer.Common;
using MultiFunPlayer.Script;

namespace Rfp.PluginHost;

internal sealed record ScriptData(ushort[]? Name, ushort[]? Source, ulong[][]? Keyframes,
    ScriptChapter[]? Chapters, ScriptBookmark[]? Bookmarks)
{
    internal static ScriptData FromResource(IScriptResource resource) => new(
        ToUnits(resource.Name), ToUnits(resource.Source),
        resource.Keyframes?.Select(frame => new[] { Bits(frame.Position), Bits(frame.Value) }).ToArray(),
        resource.Chapters?.Select(chapter => new ScriptChapter(ToUnits(chapter.Name),
            Bits(chapter.StartPosition), Bits(chapter.EndPosition))).ToArray(),
        resource.Bookmarks?.Select(bookmark => new ScriptBookmark(ToUnits(bookmark.Name), Bits(bookmark.Position))).ToArray());

    internal ScriptResource ToResource() => new(RuntimeControl.FromUnits(Name), RuntimeControl.FromUnits(Source),
        Keyframes is null ? null : [.. Keyframes.Select(frame => new Keyframe(Number(frame[0]), Number(frame[1])))],
        Chapters is null ? null : [.. Chapters.Select(chapter => new Chapter(RuntimeControl.FromUnits(chapter.Name),
            Number(chapter.Start), Number(chapter.End)))],
        Bookmarks is null ? null : new BookmarkCollection(Bookmarks.Select(bookmark => new Bookmark(RuntimeControl.FromUnits(bookmark.Name),
            Number(bookmark.Position)))));

    private static ushort[]? ToUnits(string? value) => value?.Select(character => (ushort)character).ToArray();
    private static ulong Bits(double value) => BitConverter.DoubleToUInt64Bits(value);
    private static double Number(ulong bits) => BitConverter.UInt64BitsToDouble(bits);
}

internal sealed record ScriptChapter(ushort[]? Name, ulong Start, ulong End);
internal sealed record ScriptBookmark(ushort[]? Name, ulong Position);
