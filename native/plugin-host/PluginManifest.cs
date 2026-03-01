using System.Text.RegularExpressions;

namespace Rfp.PluginHost;

internal sealed partial record PluginManifest(
    string? Name, string? Version, string? Author, string? Description, string? Url,
    string[] References, string? ViewPath)
{
    internal static PluginManifest? Read(string path) => Read(path, File.ReadAllBytes(path));

    internal static PluginManifest? Read(string path, byte[] bytes, PluginCompiler.ParsedSource? parsed = null)
    {
        using var reader = new StreamReader(new MemoryStream(bytes), detectEncodingFromByteOrderMarks: true);
        if (ReadDirectives(reader, path) is { } current)
        {
            return current;
        }
        var legacy = parsed ?? PluginCompiler.Parse(path, bytes);
        if (!legacy.HasPluginClass)
        {
            return null;
        }
        var references = LegacyReferences().Matches(legacy.Tree.GetText().ToString())
            .Select(match => match.Groups["reference"].Value).ToArray();
        return new PluginManifest(null, null, null, null, null, references, FindCompanion(path));
    }

    private static PluginManifest? ReadDirectives(TextReader source, string path)
    {
        string? first;
        do
        {
            first = source.ReadLine();
        } while (first is not null && string.IsNullOrWhiteSpace(first));

        if (!string.Equals(first?.Trim(), "#:plugin", StringComparison.Ordinal))
        {
            return null;
        }

        var metadata = new Dictionary<string, string>(StringComparer.Ordinal);
        var references = new List<string>();
        while (source.ReadLine() is { } raw)
        {
            var line = raw.AsSpan().Trim();
            if (line.IsEmpty || line.StartsWith("//", StringComparison.Ordinal))
            {
                continue;
            }
            if (!line.StartsWith("#:", StringComparison.Ordinal))
            {
                break;
            }
            var separator = line.IndexOfAny(' ', '\t');
            if (separator < 0)
            {
                continue;
            }
            var key = line[2..separator];
            var value = line[separator..].Trim();
            if (value.IsEmpty)
            {
                continue;
            }
            if (key.SequenceEqual("reference"))
            {
                references.Add(value.ToString());
            }
            else if (key is "name" or "version" or "author" or "description" or "url")
            {
                metadata.TryAdd(key.ToString(), value.ToString());
            }
        }

        return new PluginManifest(
            metadata.GetValueOrDefault("name"), metadata.GetValueOrDefault("version"),
            metadata.GetValueOrDefault("author"), metadata.GetValueOrDefault("description"),
            metadata.GetValueOrDefault("url"), [.. references],
            FindCompanion(path));
    }

    [GeneratedRegex("""^//#r\s+"(?<reference>.+?)"\s*$""", RegexOptions.Multiline)]
    private static partial Regex LegacyReferences();

    private static string? FindCompanion(string path)
    {
        var view = Path.ChangeExtension(path, ".xaml");
        if (File.Exists(view))
        {
            return view;
        }

        // Preserve the Windows companion lookup on case-sensitive volumes.
        var fileName = Path.GetFileName(view);
        var directory = Path.GetDirectoryName(path) is { Length: > 0 } parent ? parent : ".";
        return Directory.EnumerateFiles(directory, "*", new EnumerationOptions { AttributesToSkip = 0 })
            .Where(candidate => string.Equals(Path.GetFileName(candidate), fileName, StringComparison.OrdinalIgnoreCase))
            .Min(StringComparer.Ordinal);
    }
}
