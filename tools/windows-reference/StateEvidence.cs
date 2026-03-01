using System.IO;
using System.Security.Cryptography;
using System.Text.Json;

internal sealed record StateEvidence(
    string Description, string WorkingDirectory, string? InitialConfiguration,
    string[] Fixtures, string[] Plugins, string[] Steps)
{
    internal static object Load(string path)
    {
        var source = File.ReadAllBytes(path);
        var state = JsonSerializer.Deserialize<StateEvidence>(source)
            ?? throw new InvalidDataException("Missing state evidence");
        if (string.IsNullOrWhiteSpace(state.Description) || !Path.IsPathFullyQualified(state.WorkingDirectory) ||
            !Directory.Exists(state.WorkingDirectory) ||
            state.Fixtures is null || state.Plugins is null || state.Steps is null ||
            state.Steps.Length == 0 || state.Steps.Any(string.IsNullOrWhiteSpace))
            throw new InvalidDataException("State evidence needs description, working directory, fixture/plugin lists and steps");
        return new
        {
            state.Description,
            DeclaredWorkingDirectory = Path.GetFullPath(state.WorkingDirectory),
            InitialConfiguration = state.InitialConfiguration is null ? null : Bind(state.InitialConfiguration),
            Fixtures = state.Fixtures.Select(Bind).ToArray(),
            Plugins = state.Plugins.Select(Bind).ToArray(),
            state.Steps,
            Source = new
            {
                Path = Path.GetFullPath(path),
                Sha256 = Convert.ToHexStringLower(SHA256.HashData(source)),
                BytesBase64 = Convert.ToBase64String(source)
            },
            Verification = "Caller-declared interaction/working-directory state; file hashes alone do not prove loaded process state"
        };
    }

    private static object Bind(string path)
    {
        if (!Path.IsPathFullyQualified(path)) throw new InvalidDataException("Evidence file path must be absolute");
        return new { Path = path, Sha256 = Provenance.Hash(path) };
    }
}
