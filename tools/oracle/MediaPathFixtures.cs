using MultiFunPlayer.MediaSource.MediaResource;
using MultiFunPlayer.MediaSource.MediaResource.Modifier;

internal static class MediaPathFixtures
{
    private sealed class Modifier(string mode, string replacement) : IMediaPathModifier
    {
        public string Name => "Fixture boundary";
        public string Process(string path) => mode switch
        {
            "identity" => path,
            "clone" => path == null ? null : new string(path.ToCharArray()),
            "replace" => replacement,
            _ => throw new InvalidOperationException("Unknown fixture modifier")
        };
    }

    private static string Normalize(string text) => text?.Replace(Environment.CurrentDirectory, "{cwd}", StringComparison.Ordinal);

    private static object Snapshot(MediaResourceInfo value) => value == null ? null : new
    {
        Type = (int)value.PathType, value.Name, Source = Normalize(value.Source),
        OriginalPath = Normalize(value.OriginalPath), ModifiedPath = Normalize(value.ModifiedPath),
        Path = Normalize(value.Path), value.Context, value.IsFile, value.IsUrl, value.IsModified
    };

    internal static object Generate()
    {
        var samples = MediaPathSamples.ValidSamplePaths.Concat(MediaPathSamples.InvalidSamplePaths).Select(row => (string)row[0]);
        string[] extra = [null, "", " ", ".", "..", "README.md", "Cargo.toml", "does-not-exist.mp4", "https://example.com/a.mp4", "https://example.com:443/a.mp4", "ftp://host/a.mp4", "custom:abc/file", "http://bücher.example/a.mp4", "http://[::1]/a.mp4", "http://host/%2f/file.mp4", "http://host/%FF/file.mp4", "http://host/a%2Fb.mp4", "http://host/a/../b.mp4", "http://host/a/%2e%2e/b.mp4", "file://localhost/tmp/file.mp4", "a\\b.mp4", "C:/folder/file.mp4", "C:\\folder\\file.mp4", "trailing/", "file\0.mp4"];
        var inputs = samples.Concat(extra).Distinct().SelectMany(path => new[] { "identity", "clone" }.Select(mode => (Path: path, Mode: mode, Replacement: (string)null)))
            .Concat(new[] { (Path: "/original/file.mp4", Mode: "replace", Replacement: "http://host/new.mp4"), (Path: "/original/file.mp4", Mode: "replace", Replacement: (string)null) });
        var cases = inputs.Select(input =>
        {
            object result = null;
            string error = null;
            try
            {
                var builder = new MediaResourceInfoBuilder(input.Path);
                builder.WithContext("context-token");
                builder.WithModifiers([new Modifier(input.Mode, input.Replacement)]);
                result = Snapshot(builder.Build());
            }
            catch (Exception exception) { error = exception.GetType().Name; }
            return new { Original = input.Path, input.Mode, input.Replacement, Result = result, Error = error };
        }).ToArray();
        return new { PathFlavor = OperatingSystem.IsWindows() ? "Windows" : "Unix", Cases = cases };
    }
}
