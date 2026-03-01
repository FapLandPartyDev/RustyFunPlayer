using System.Reflection;
using MultiFunPlayer.MediaSource.MediaResource;
using MultiFunPlayer.MediaSource.MediaResource.Modifier;

internal static class MediaBuilderFixtures
{
    private static int[] Units(string value) => value?.Select(unit => (int)unit).ToArray();
    private sealed record Context(int Id);
    // Modifier outputs are controlled inputs to this builder-state fixture.
    // Actual Decode/FindReplace processing remains a separate required boundary.
    private sealed class Modifier(Func<string, string> process) : IMediaPathModifier
    {
        public string Name => "Fixture modifier";
        public string Process(string path) => process(path);
    }

    private static object Snapshot(MediaResourceInfo value) => value == null ? null : new {
        Type = (int)value.PathType, OriginalPath = Units(value.OriginalPath), ModifiedPath = Units(value.ModifiedPath),
        Source = Units(value.Source), Name = Units(value.Name), Context = (value.Context as Context)?.Id,
        StringAliases = StringAliases(value)
    };

    private static bool[] StringAliases(MediaResourceInfo value)
    {
        string[] fields = [value.OriginalPath, value.ModifiedPath, value.Source, value.Name, value.Path];
        return fields.SelectMany(left => fields.Select(right => ReferenceEquals(left, right))).ToArray();
    }

    private static object UriParts(string path)
    {
        if (path == null || !Uri.TryCreate(path, UriKind.RelativeOrAbsolute, out var uri) || !uri.IsAbsoluteUri) return null;
        return new { uri.IsFile, Scheme = Units(uri.Scheme), Host = Units(uri.Host), uri.Port, LocalPath = Units(uri.LocalPath) };
    }

    internal static object Generate()
    {
        string[] originals = [null, "", "mfp-oracle-793821.ext", "\uD800.mfp-oracle-793821", "http://host/a.ext", "http://host/", "https://host/b.ext", "custom:abc/file",
            "file:///mfp-oracle-folder-793821/file.ext", "file:///mfp-oracle-folder-793821/?query"];
        var cases = new List<object>();
        foreach (var original in originals)
        {
            var builder = new MediaResourceInfoBuilder(original);
            var steps = new List<object>();
            var modifiedField = typeof(MediaResourceInfoBuilder).GetField("_modifiedPath", BindingFlags.NonPublic | BindingFlags.Instance);
            void ContextStep(int? id)
            {
                builder.WithContext(id is int value ? new Context(value) : null);
                var path = (string)modifiedField.GetValue(builder) ?? original;
                steps.Add(new { Kind = "context", Context = id, Count = 0, Calls = Array.Empty<object>(), Error = (string)null,
                    Effective = Units(path), Uri = UriParts(path), Result = Snapshot(builder.Build()) });
            }
            void Modify(params string[] modes)
            {
                var calls = new List<object>();
                string error = null;
                var modifiers = modes.Select(mode => new Modifier(input => {
                    if (mode == "throw")
                    {
                        calls.Add(new { Input = Units(input), Output = (int[])null, SameInput = false, SameOriginal = false, Throws = true });
                        throw new InvalidOperationException("Fixture modifier failure");
                    }
                    var output = mode switch {
                        "identity" => input,
                        "original" => original,
                        "clone" => input == null ? null : new string(input.ToCharArray()),
                        "null" => null,
                        "file" => "mfp-oracle-changed-793821.ext",
                        "url" => "https://host/new.ext",
                        _ => throw new InvalidOperationException("Unknown fixture modifier")
                    };
                    calls.Add(new { Input = Units(input), Output = Units(output), SameInput = ReferenceEquals(input, output),
                        SameOriginal = ReferenceEquals(original, output), Throws = false });
                    return output;
                })).ToArray();
                try { builder.WithModifiers(modifiers); } catch (Exception exception) { error = exception.GetType().Name; }
                var path = (string)modifiedField.GetValue(builder) ?? original;
                steps.Add(new { Kind = "modifiers", Context = (int?)null, Count = modes.Length, Calls = calls.ToArray(), Error = error,
                    Effective = Units(path), Uri = UriParts(path), Result = Snapshot(builder.Build()) });
            }
            ContextStep(1);
            Modify("file"); Modify(); Modify("identity"); Modify("clone");
            Modify("url"); Modify("file", "throw"); Modify("null", "identity");
            Modify("null", "url"); Modify("original"); ContextStep(null);
            cases.Add(new { Original = Units(original), Steps = steps });
        }
        return cases;
    }
}
