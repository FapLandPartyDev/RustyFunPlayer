using MultiFunPlayer.Script;

#pragma warning disable IDE0130 // Existing plugin sources bind this namespace.
namespace MultiFunPlayer.Common;

/// <summary>Reports an assigned axis script, including a cleared assignment.</summary>
public sealed record ScriptChangedMessage(DeviceAxis Axis, IScriptResource? Script);
