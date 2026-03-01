#!/usr/bin/env python3
"""Extract unchanged clock and script lifecycle methods, with UI/I/O outside the boundary."""

from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SOURCE = ROOT / "reference/upstream/Source/MultiFunPlayer/UI/Controls/ViewModels/ScriptViewModel.cs"
DESTINATION = ROOT / "tools/oracle/LifecycleSource.cs"


def extract():
    source = SOURCE.read_text(encoding="utf-8-sig")
    ranges = [
        (
            "    public void Handle(MediaPathChangedMessage",
            "    public void Handle(MediaPlayingChangedMessage",
        ),
        (
            "    public void Handle(MediaPlayingChangedMessage",
            "    public void Handle(MediaDurationChangedMessage",
        ),
        ("    public void Handle(MediaSpeedChangedMessage", "    public void Handle(MediaResetMessage"),
        ("    public void Handle(MediaResetMessage", "    public void Handle(SettingsMessage"),
        ("    private void InvalidateAxisState(params", "    private double GetAxisPosition("),
        ("    private void ResetSync(bool isSyncing", "    private bool _syncBypass;"),
        ("    private void SetSyncBypass(bool value)", "    private void ResetSyncNoLock("),
        ("    private void UpdateLinkedScriptsTo(", "    private void ReloadAxes(params"),
        ("    private void InvalidateMediaState()", "    private void SeekMediaToPercent("),
    ]
    methods = "\n".join(source[source.index(start) : source.index(end)] for start, end in ranges)
    # Retain the real synchronous reload work. Search dispatch and asynchronous
    # result application are explicit boundaries, not no-op engine algorithms.
    reload = source[
        source.index("    private void ReloadAxes(params") : source.index(
            "        ScriptRepositoryManager.BeginSearchForScripts(MediaResource"
        )
    ]
    methods += "\n" + reload + "        ReloadBoundary?.Invoke(this);\n    }\n"
    return (
        """// Generated unchanged from MIT upstream source (Yoooi); do not edit.
using MultiFunPlayer.Common;
using MultiFunPlayer.Script;
using MultiFunPlayer.MediaSource.MediaResource;

namespace MultiFunPlayer.UI.Controls.ViewModels;

internal sealed partial class EngineOracle
{
"""
        + methods
        + "}\n"
    )


def check():
    if DESTINATION.read_text() != extract():
        raise SystemExit("Lifecycle extraction differs from untouched upstream")


if __name__ == "__main__":
    DESTINATION.write_text(extract())
