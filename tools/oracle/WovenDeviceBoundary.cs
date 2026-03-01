// The woven curve-only project has no device editor/model dependency.
namespace MultiFunPlayer.Common
{
    internal sealed class DeviceSettings
    {
        public int OutputPrecision { get; init; }
        public IReadOnlyList<DeviceAxisSettings> Axes { get; init; }
    }
    internal sealed class DeviceAxisSettings
    {
        public string Name { get; init; }
        public string FriendlyName { get; init; }
        public IReadOnlyList<string> FunscriptNames { get; init; } = [];
        public double DefaultValue { get; init; }
        public bool Enabled { get; init; } = true;
    }
}
