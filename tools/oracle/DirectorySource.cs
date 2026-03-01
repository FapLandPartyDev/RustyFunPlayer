// Generated unchanged from MIT upstream (Yoooi); do not edit.
namespace MultiFunPlayer.Common;

public static class IOExtensions
{
    public static T AsRefreshed<T>(this T info) where T : FileSystemInfo
    {
        info.Refresh();
        return info;
    }

    private static IEnumerable<T> GuardEnumerate<T>(DirectoryInfo directory, Func<DirectoryInfo, IEnumerable<T>> action) where T : FileSystemInfo
    {
        try
        {
            directory.Refresh();
            if (directory.Exists)
                return action.Invoke(directory);
        } catch { }

        return [];
    }

    public static IEnumerable<DirectoryInfo> SafeEnumerateDirectories(this DirectoryInfo directory) => directory.SafeEnumerateDirectories("*");
    public static IEnumerable<DirectoryInfo> SafeEnumerateDirectories(this DirectoryInfo directory, string searchPattern) => directory.SafeEnumerateDirectories(searchPattern, IOUtils.CreateEnumerationOptions());
    public static IEnumerable<DirectoryInfo> SafeEnumerateDirectories(this DirectoryInfo directory, string searchPattern, EnumerationOptions enumerationOptions) => GuardEnumerate(directory, d => d.EnumerateDirectories(searchPattern, enumerationOptions));

    public static IEnumerable<FileInfo> SafeEnumerateFiles(this DirectoryInfo directory) => directory.SafeEnumerateFiles("*.*");
    public static IEnumerable<FileInfo> SafeEnumerateFiles(this DirectoryInfo directory, string searchPattern) => directory.SafeEnumerateFiles(searchPattern, IOUtils.CreateEnumerationOptions());
    public static IEnumerable<FileInfo> SafeEnumerateFiles(this DirectoryInfo directory, string searchPattern, EnumerationOptions enumerationOptions) => GuardEnumerate(directory, d => d.EnumerateFiles(searchPattern, enumerationOptions));

    public static IEnumerable<FileSystemInfo> SafeEnumerateFileSystemInfos(this DirectoryInfo directory) => directory.SafeEnumerateFileSystemInfos("*.*");
    public static IEnumerable<FileSystemInfo> SafeEnumerateFileSystemInfos(this DirectoryInfo directory, string searchPattern) => directory.SafeEnumerateFileSystemInfos(searchPattern, IOUtils.CreateEnumerationOptions());
    public static IEnumerable<FileSystemInfo> SafeEnumerateFileSystemInfos(this DirectoryInfo directory, string searchPattern, EnumerationOptions enumerationOptions) => GuardEnumerate(directory, d => d.EnumerateFileSystemInfos(searchPattern, enumerationOptions));
}

