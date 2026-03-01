#pragma warning disable IDE0130 // Existing plugin sources bind this namespace.
namespace MultiFunPlayer.Common;

/// <summary>Connection state displayed by a media source, output, or plugin.</summary>
public enum ConnectionStatus
{
    /// <summary>No active connection.</summary>
    Disconnected,
    /// <summary>The current connection is closing.</summary>
    Disconnecting,
    /// <summary>A connection is opening.</summary>
    Connecting,
    /// <summary>The connection is active.</summary>
    Connected,
}
