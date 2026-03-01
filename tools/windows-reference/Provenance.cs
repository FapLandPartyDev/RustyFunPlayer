using System.Diagnostics;
using System.IO;
using System.IO.Compression;
using System.Security.Cryptography;

internal static class Provenance
{
    internal const string ArchiveSha256 = "96018fc98d1c49f9ba6731691c2c05dde789cefe4e2473a5fb77837b4a5e13f2";

    // Native Windows version resources use build numbers, not package SemVer.
    // These are the loaded x64 modules from the verified official9.0.0 install.
    private static readonly Dictionary<string, string> RuntimeModules = new(StringComparer.OrdinalIgnoreCase)
    {
        ["coreclr.dll"] = "8324c9324006bd22f33ad109f8d30d677c349942ae322a5612599908d2ed8663",
        ["clrjit.dll"] = "fd1a7c2382d7e9184c8eccecd3b40222875303ec23c7555cc4bfba869602862f",
        ["PresentationNative_cor3.dll"] = "55795fe646eb3fcd6388ae50fdab844f51ed44df286289d320e1976b3ef70653",
        ["wpfgfx_cor3.dll"] = "8742dabb23d84d79c08013a04a52904e8157278c7257e61ecc5689ff462abe10",
    };

    internal static string Hash(string path)
    {
        using var stream = File.OpenRead(path);
        return Convert.ToHexStringLower(SHA256.HashData(stream));
    }

    internal static Dictionary<string, string> VerifyInstallation(string archivePath, string executable)
    {
        using var input = File.OpenRead(archivePath);
        if (Convert.ToHexStringLower(SHA256.HashData(input)) != ArchiveSha256)
            throw new InvalidDataException("Expected the pinned original framework-dependent release archive");
        input.Position = 0;
        using var archive = new ZipArchive(input, ZipArchiveMode.Read);
        var root = Path.GetDirectoryName(executable)! + Path.DirectorySeparatorChar;
        var files = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        foreach (var entry in archive.Entries)
        {
            if (entry.FullName.EndsWith('/')) continue;
            var path = Path.GetFullPath(Path.Combine(root, entry.FullName));
            if (!path.StartsWith(root, StringComparison.OrdinalIgnoreCase))
                throw new InvalidDataException("Archive entry outside the application directory");
            using var original = entry.Open();
            var expected = Convert.ToHexStringLower(SHA256.HashData(original));
            if (Hash(path) != expected) throw new InvalidDataException($"Modified release file: {entry.FullName}");
            files.Add(entry.FullName, expected);
        }
        if (!files.ContainsKey("MultiFunPlayer.exe") || !files.ContainsKey("MultiFunPlayer.dll") ||
            !Path.GetFileName(executable).Equals("MultiFunPlayer.exe", StringComparison.OrdinalIgnoreCase))
            throw new InvalidDataException("Unexpected release entry point");
        return files;
    }

    internal static object TargetRuntime(Process process)
    {
        var loaded = process.Modules.Cast<ProcessModule>()
            .Where(module => RuntimeModules.ContainsKey(module.ModuleName))
            .ToDictionary(module => module.ModuleName, StringComparer.OrdinalIgnoreCase);
        var modules = RuntimeModules.Select(expected =>
        {
            if (!loaded.TryGetValue(expected.Key, out var module))
                throw new InvalidDataException($"Missing original runtime module: {expected.Key}");
            var sha = Hash(module.FileName);
            if (sha != expected.Value)
                throw new InvalidDataException($"Expected pinned9.0.0 module: {expected.Key}; got SHA256 {sha}");
            var version = module.FileVersionInfo;
            return new { Module = expected.Key, Path = module.FileName, Sha256 = sha, version.ProductVersion, version.FileVersion };
        }).ToArray();
        return new { PackageVersion = "9.0.0", NativeModules = modules };
    }
}
