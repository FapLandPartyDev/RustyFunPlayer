using System.Diagnostics;
using System.Drawing;
using System.Drawing.Imaging;
using System.Globalization;
using System.IO;
using System.Security.Cryptography;
using System.Text.Json;
using System.Text.RegularExpressions;
using System.Windows.Automation;

internal static class Program
{
    private static readonly JsonSerializerOptions Json = new()
    {
        WriteIndented = true,
        Converters = { new DoubleBitsConverter() }
    };

    [STAThread]
    private static int Main(string[] args)
    {
        try
        {
            if (args.Length is < 5 or > 6 || !int.TryParse(args[0], out var id) || id <= 0 ||
                !Regex.IsMatch(args[1], "\\A[a-z][a-z0-9-]*\\z"))
                throw new ArgumentException("Usage: WindowReference <process-id> <state-id> <new-output-directory> <original-release.zip> <state.json> [hex-hwnd]");
            using var process = Process.GetProcessById(id);
            process.Refresh();
            var executable = process.MainModule?.FileName ?? throw new InvalidOperationException("No executable path");
            var version = FileVersionInfo.GetVersionInfo(executable);
            if (version.ProductVersion is not string product || !Regex.IsMatch(product, @"\A1\.32\.1(?:\D|$)"))
                throw new InvalidOperationException($"Expected original MFP1.32.1; got {version.ProductVersion}");
            var installation = Provenance.VerifyInstallation(args[3], executable);
            var targetClr = Provenance.TargetRuntime(process);
            var stateEvidence = StateEvidence.Load(args[4]);
            var window = args.Length == 6
                ? checked((nint)long.Parse(args[5], NumberStyles.AllowHexSpecifier, CultureInfo.InvariantCulture))
                : process.MainWindowHandle;
            Native.Check(Native.GetWindowThreadProcessId(window, out var owner) != 0);
            if (owner != id) throw new InvalidOperationException("Selected window does not belong to the specified process");
            if (window == 0 || Native.IsIconic(window) || !Native.IsWindowVisible(window))
                throw new InvalidOperationException("The specified process needs a visible, restored main window");
            var output = Path.GetFullPath(args[2]);
            if (Directory.Exists(output) || File.Exists(output))
                throw new IOException("Capture output already exists; preserve earlier evidence");
            Directory.CreateDirectory(Path.GetDirectoryName(output)!);
            Native.Check(Native.CreateDirectory(output, 0));
            Capture(process, window, executable, version, args[1], output, installation, targetClr, stateEvidence);
            return 0;
        }
        catch (Exception error) { Console.Error.WriteLine(error); return 1; }
    }

    private static void Capture(Process process, nint window, string executable,
        FileVersionInfo version, string state, string output, Dictionary<string, string> installation, object targetClr, object stateEvidence)
    {
        var previousDpi = Native.SetThreadDpiAwarenessContext(-4 /* PER_MONITOR_AWARE_V2 */);
        Native.Check(previousDpi != 0);
        object manifest;
        try
        {
            var dpi = Native.GetDpiForWindow(window);
            if (dpi == 0) throw new InvalidOperationException("No DPI for selected window");
            Native.Check(Native.GetWindowRect(window, out var bounds));
            Native.Check(Native.GetClientRect(window, out var client));
            var origin = new Native.Point();
            Native.Check(Native.ClientToScreen(window, ref origin));
            var clientBounds = new Rectangle(origin.X - bounds.Left, origin.Y - bounds.Top,
                client.Right - client.Left, client.Bottom - client.Top);
            using (var image = Native.Capture(window, bounds))
            {
                if (!new Rectangle(0, 0, image.Width, image.Height).Contains(clientBounds))
                    throw new InvalidOperationException("Client rectangle outside window image");
                image.Save(Path.Combine(output, "window.png"), ImageFormat.Png);
                using var cropped = image.Clone(clientBounds, PixelFormat.Format32bppArgb);
                cropped.Save(Path.Combine(output, "client.png"), ImageFormat.Png);
            }
            var tree = new List<object>();
            var root = AutomationElement.FromHandle(window);
            var rootId = root.GetRuntimeId();
            ReadTree(root, null, process.Id, tree, 0);
            Write(output, "automation.json", tree);
            Write(output, "state.json", stateEvidence);
            Native.Check(Native.GetWindowRect(window, out var after));
            Native.Check(Native.GetClientRect(window, out var clientAfter));
            var originAfter = new Native.Point();
            Native.Check(Native.ClientToScreen(window, ref originAfter));
            Native.Check(Native.GetWindowThreadProcessId(window, out var ownerAfter) != 0);
            if (!bounds.Equals(after) || !client.Equals(clientAfter) || !origin.Equals(originAfter) || process.HasExited ||
                ownerAfter != process.Id || Native.IsIconic(window) || !Native.IsWindowVisible(window) ||
                Native.GetDpiForWindow(window) != dpi ||
                !rootId.SequenceEqual(AutomationElement.FromHandle(window).GetRuntimeId()))
                throw new InvalidOperationException("Window identity, bounds, visibility or DPI changed during capture");
            manifest = new
            {
                Schema = 1,
                State = state,
                CapturedUtc = DateTimeOffset.UtcNow,
                BaselineCommit = "36c08fbb99ac9398a63ff1cca1bbf68cd2228a94",
                ProcessId = process.Id,
                ProcessStartedUtc = process.StartTime.ToUniversalTime(),
                Executable = executable,
                ExecutableSha256 = Hash(executable),
                version.ProductVersion,
                version.FileVersion,
                CaptureToolRuntime = Environment.Version.ToString(),
                CaptureToolAssemblySha256 = Provenance.Hash(typeof(Program).Assembly.Location),
                TargetClr = targetClr,
                ReleaseArchiveSha256 = Provenance.ArchiveSha256,
                InstalledReleaseFiles = installation,
                SelectedHwnd = window.ToInt64().ToString("x", CultureInfo.InvariantCulture),
                ProcessTopLevelWindows = Native.WindowsFor(process.Id).Select(handle => new
                {
                    Hwnd = handle.ToInt64().ToString("x", CultureInfo.InvariantCulture),
                    Visible = Native.IsWindowVisible(handle),
                    Minimized = Native.IsIconic(handle)
                }).ToArray(),
                OS = Environment.OSVersion.ToString(),
                Dpi = dpi,
                Window = new { bounds.Left, bounds.Top, bounds.Right, bounds.Bottom },
                Client = new { clientBounds.X, clientBounds.Y, clientBounds.Width, clientBounds.Height },
                CaptureMethod = "PrintWindow(PW_RENDERFULLCONTENT), client cropped from window",
                Files = new[] { "window.png", "client.png", "automation.json", "state.json" }
                    .ToDictionary(name => name, name => Hash(Path.Combine(output, name))),
                Acceptance = "UNREVIEWED: inspect for blank/stale rendering and match runtime/configuration state"
            };
        }
        finally { Native.Check(Native.SetThreadDpiAwarenessContext(previousDpi) != 0); }
        Write(output, "manifest.json", manifest);
    }

    private static void ReadTree(AutomationElement element, int? parent, int process,
        List<object> tree, int depth)
    {
        if (depth > 256 || tree.Count >= 65536)
            throw new InvalidOperationException("Accessibility tree limit reached; capture is incomplete");
        var current = element.Current;
        if (current.ProcessId != process) throw new InvalidOperationException("Unexpected cross-process UI element");
        var index = tree.Count;
        var rect = current.BoundingRectangle;
        var name = current.Name;
        var automationId = current.AutomationId;
        var className = current.ClassName;
        var helpText = current.HelpText;
        var values = new Dictionary<string, object?>();
        if (element.TryGetCurrentPattern(ValuePattern.Pattern, out var value))
        {
            var state = ((ValuePattern)value).Current;
            var text = current.IsPassword ? "[redacted]" : state.Value;
            values["Value"] = text;
            values["ValueUtf16"] = Units(text);
            values["ValueIsReadOnly"] = state.IsReadOnly;
        }
        if (element.TryGetCurrentPattern(RangeValuePattern.Pattern, out var range))
        {
            var r = ((RangeValuePattern)range).Current;
            values["Range"] = new { r.Value, r.Minimum, r.Maximum, r.SmallChange, r.LargeChange, r.IsReadOnly };
        }
        if (element.TryGetCurrentPattern(TogglePattern.Pattern, out var toggle))
            values["Toggle"] = ((TogglePattern)toggle).Current.ToggleState.ToString();
        if (element.TryGetCurrentPattern(SelectionItemPattern.Pattern, out var selected))
            values["Selected"] = ((SelectionItemPattern)selected).Current.IsSelected;
        if (element.TryGetCurrentPattern(ExpandCollapsePattern.Pattern, out var expand))
            values["Expanded"] = ((ExpandCollapsePattern)expand).Current.ExpandCollapseState.ToString();
        tree.Add(new
        {
            Index = index,
            Parent = parent,
            RuntimeId = element.GetRuntimeId(),
            Name = name,
            AutomationId = automationId,
            ClassName = className,
            HelpText = helpText,
            TextUtf16 = new { Name = Units(name), AutomationId = Units(automationId), ClassName = Units(className), HelpText = Units(helpText) },
            Type = current.ControlType.ProgrammaticName,
            current.IsEnabled,
            current.IsOffscreen,
            current.IsKeyboardFocusable,
            current.HasKeyboardFocus,
            Bounds = rect.IsEmpty ? null : new { rect.X, rect.Y, rect.Width, rect.Height },
            Patterns = element.GetSupportedPatterns().Select(pattern => pattern.ProgrammaticName).ToArray(),
            Values = values
        });
        var walker = TreeWalker.RawViewWalker;
        for (var child = walker.GetFirstChild(element); child != null; child = walker.GetNextSibling(child))
            ReadTree(child, index, process, tree, depth + 1);
    }

    private static ushort[]? Units(string? text) => text?.Select(unit => (ushort)unit).ToArray();

    private static string Hash(string path)
    {
        using var stream = File.OpenRead(path);
        return Convert.ToHexStringLower(SHA256.HashData(stream));
    }

    private static void Write(string output, string name, object value) =>
        File.WriteAllText(Path.Combine(output, name), JsonSerializer.Serialize(value, Json));
}
