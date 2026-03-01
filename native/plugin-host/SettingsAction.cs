#pragma warning disable IDE0130 // Existing plugin sources bind these namespaces.
namespace MultiFunPlayer.Common;

/// <summary>Direction of a plugin settings operation.</summary>
public enum SettingsAction
{
    /// <summary>Update the stored settings.</summary>
    Saving,

    /// <summary>Apply the stored settings.</summary>
    Loading,
}
