#pragma warning disable IDE0130 // Existing plugin sources bind this namespace.
namespace MultiFunPlayer.Common;

/// <summary>Identifies commands addressed to a media source.</summary>
public interface IMediaSourceControlMessage
{
}

/// <summary>Direct the media source to open a path.</summary>
/// <param name="Path">Path as supplied by the plugin.</param>
public sealed record MediaChangePathMessage(string? Path) : IMediaSourceControlMessage;
