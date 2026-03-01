#pragma warning disable IDE0130 // Existing plugin sources bind this namespace.
namespace MultiFunPlayer.Common;

/// <summary>Direct the media source to seek.</summary>
/// <param name="Position">Requested position.</param>
public sealed record MediaSeekMessage(TimeSpan Position) : IMediaSourceControlMessage;

/// <summary>Direct the media source to play or pause.</summary>
/// <param name="ShouldBePlaying">Whether the source should play.</param>
public sealed record MediaPlayPauseMessage(bool ShouldBePlaying) : IMediaSourceControlMessage;

/// <summary>Direct the media source to set its playback speed.</summary>
/// <param name="Speed">Requested speed multiplier.</param>
public sealed record MediaChangeSpeedMessage(double Speed) : IMediaSourceControlMessage;

/// <summary>An observed media position supplied by the active source.</summary>
/// <param name="Position">The sampled position.</param>
/// <param name="ForceSeek">Whether the source reported a seek.</param>
public sealed record MediaPositionChangedMessage(TimeSpan Position, bool ForceSeek = false);

/// <summary>Supplies the playback clock's play state.</summary>
public sealed record MediaPlayingChangedMessage(bool IsPlaying);

/// <summary>Supplies the playback clock's duration.</summary>
public sealed record MediaDurationChangedMessage(TimeSpan Duration);

/// <summary>Supplies the playback clock's speed.</summary>
public sealed record MediaSpeedChangedMessage(double Speed);
