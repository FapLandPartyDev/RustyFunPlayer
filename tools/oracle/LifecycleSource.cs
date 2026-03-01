// Generated unchanged from MIT upstream source (Yoooi); do not edit.
using MultiFunPlayer.Common;
using MultiFunPlayer.Script;
using MultiFunPlayer.MediaSource.MediaResource;

namespace MultiFunPlayer.UI.Controls.ViewModels;

internal sealed partial class EngineOracle
{
    public void Handle(MediaPathChangedMessage message)
    {
        var builder = new MediaResourceInfoBuilder(message.Path);
        builder.WithModifiers(MediaPathModifiers);
        builder.WithContext(message.Context);

        var resource = builder.Build();
        if (resource == null)
        {
            Logger.Info("Received {0} [Path: \"{1}\"]", nameof(MediaPathChangedMessage), message?.Path);
        }
        else if (!resource.IsModified)
        {
            Logger.Info("Received {0} [Source: \"{1}\", Name: \"{2}\", Path: \"{3}\", Type: \"{4}\"]",
                nameof(MediaPathChangedMessage), resource?.Source, resource?.Name, resource?.OriginalPath, resource?.PathType);
        }
        else
        {
            Logger.Info("Received {0} [Source: \"{1}\", Name: \"{2}\", OriginalPath: \"{3}\", ModifiedPath: \"{4}\", Type: \"{5}\"]",
                nameof(MediaPathChangedMessage), resource?.Source, resource?.Name, resource?.OriginalPath, resource?.ModifiedPath, resource?.PathType);
        }

        if (MediaResource == resource)
            return;

        MediaResource = resource;
        if (SyncSettings.SyncOnMediaResourceChanged)
            ResetSync(true);

        SetSyncBypass(true);
        ResetAxes(null);
        if (message.ReloadScripts)
            ReloadAxes(null);

        if (MediaResource == null)
            InvalidateMediaState();

        InvalidateAxisState(null);
        SetSyncBypass(false);
    }


    public void Handle(MediaPlayingChangedMessage message)
    {
        if (IsPlaying == message.IsPlaying)
            return;

        Logger.Info("Received {0} [IsPlaying: {1}]", nameof(MediaPlayingChangedMessage), message.IsPlaying);

        if (SyncSettings.SyncOnMediaPlayPause)
            ResetSync();

        IsPlaying = message.IsPlaying;
    }


    public void Handle(MediaSpeedChangedMessage message)
    {
        if (PlaybackSpeed == message.Speed)
            return;

        Logger.Info("Received {0} [Speed: {1}]", nameof(MediaSpeedChangedMessage), message.Speed);
        PlaybackSpeed = message.Speed;
    }

    public void Handle(MediaPositionChangedMessage message)
    {
        void UpdateCurrentPosition(double newPosition)
        {
            foreach (var (_, state) in AxisStates)
                state.BeginUpdate();

            SetMediaPositionInternal(newPosition);

            foreach (var (_, state) in AxisStates)
                state.EndUpdate();
        }

        var newPosition = message.Position.TotalSeconds;
        Logger.Trace("Received {0} [Position: {1}]", nameof(MediaPositionChangedMessage), message.Position.ToString());

        if (!double.IsFinite(MediaPosition))
        {
            ResetSync();
            UpdateCurrentPosition(newPosition);
            return;
        }

        var error = double.IsFinite(_internalMediaPosition) ? newPosition - _internalMediaPosition : 0;
        var wasSeek = Math.Abs(error) > 1.0 || message.ForceSeek;
        if (wasSeek)
        {
            Logger.Debug("Detected seek: {0}", error);
            if (SyncSettings.SyncOnSeek)
                ResetSync();

            if (newPosition <= MediaLoopSegment.StartPosition - 1 || newPosition >= MediaLoopSegment.EndPosition + 1)
                ClearMediaLoop();
            UpdateCurrentPosition(newPosition);
        }
        else
        {
            _internalMediaPosition += 0.33 * (newPosition - _internalMediaPosition);
        }
    }


    public void Handle(MediaResetMessage message)
    {
        Logger.Debug("Received {0}", nameof(MediaResetMessage));
        if (MediaResource == null)
            return;

        if (SyncSettings.SyncOnMediaResourceChanged)
            ResetSync(true);

        SetSyncBypass(true);
        ResetAxes(null);
        InvalidateMediaState();
        InvalidateAxisState(null);
        SetSyncBypass(false);
    }


    private void InvalidateAxisState(params DeviceAxis[] axes) => InvalidateAxisState(axes?.AsEnumerable());
    private void InvalidateAxisState(IEnumerable<DeviceAxis> axes = null)
    {
        axes ??= DeviceAxis.All;
        if (!axes.Any())
            return;

        Logger.Debug("Invalidating axes [Axes: {list}]", axes);
        foreach (var axis in axes)
        {
            var state = AxisStates[axis];
            using (state.BeginUpdateScope())
                state.Index = AxisState.InvalidIndex;
        }
    }


    private void ResetSync(bool isSyncing = true, params DeviceAxis[] axes) => ResetSync(isSyncing, axes?.AsEnumerable());
    private void ResetSync(bool isSyncing = true, IEnumerable<DeviceAxis> axes = null)
    {
        axes ??= DeviceAxis.All;
        if (!axes.Any())
            return;

        Logger.Debug("Resetting sync [Axes: {list}]", axes);

        foreach (var axis in axes)
        {
            var state = AxisStates[axis];
            using (state.BeginUpdateScope())
                ResetSyncNoLock(state, isSyncing);
        }

        NotifyOfPropertyChange(nameof(IsSyncing));
        NotifyOfPropertyChange(nameof(SyncProgress));
    }


    private void SetSyncBypass(bool value) => _syncBypass = value;


    private void UpdateLinkedScriptsTo(DeviceAxis axis) => UpdateLinkScriptFor(DeviceAxis.All.Where(a => a != axis && AxisSettings[a].LinkAxis == axis));
    private void UpdateLinkScriptFor(IEnumerable<DeviceAxis> axes = null)
    {
        axes ??= DeviceAxis.All;
        if (!axes.Any())
            return;

        Logger.Debug("Trying to link axes [Axes: {list}]", axes);
        foreach (var axis in axes)
        {
            var model = AxisModels[axis];
            if (model.Settings.LinkAxisHasPriority || model.Script == null || model.Script is LinkedScriptResource)
            {
                if (model.Settings.LinkAxis == null)
                {
                    ResetAxes(axis);
                }
                else
                {
                    Logger.Debug("Linked {0} to {1}", axis, model.Settings.LinkAxis);
                    SetScript(axis, ScriptResource.LinkTo(AxisModels[model.Settings.LinkAxis].Script));
                }
            }
        }
    }

    private void ResetAxes(params DeviceAxis[] axes) => ResetAxes(axes?.AsEnumerable());
    private void ResetAxes(IEnumerable<DeviceAxis> axes = null)
    {
        axes ??= DeviceAxis.All;
        if (!axes.Any())
            return;

        Logger.Debug("Resetting axes [Axes: {list}]", axes);
        foreach (var axis in axes)
            SetScript(axis, null);
    }

    private void SetScripts(IEnumerable<KeyValuePair<DeviceAxis, IScriptResource>> resources)
    {
        foreach(var (axis, resource) in resources)
            SetScript(axis, resource);
    }

    private void SetScript(DeviceAxis axis, IScriptResource script)
    {
        var model = AxisModels[axis];
        var settings = AxisSettings[axis];
        if (settings.LockScript && model.Script != null)
        {
            Logger.Debug("Ignoring {0} script [Name: \"{1}\", Source: \"{2}\"] because it is locked to [Name: \"{3}\", Source: \"{4}\"]",
                axis, script?.Name, script?.Source, model.Script?.Name, model.Script?.Source);
            return;
        }

        if (model.Script == null && script == null)
            return;
        if (model.Script == script)
            return;

        var state = AxisStates[axis];
        using(state.BeginUpdateScope())
        {
            if (SyncSettings.SyncOnScriptResourceChanged)
                ResetSyncNoLock(state, true);
            state.Index = AxisState.InvalidIndex;
            model.Script = script;
        }

        if (script != null)
            Logger.Info("Set {0} script to [Name: \"{1}\", Source: \"{2}\"]", axis, script.Name, script.Source);
        else
            Logger.Debug("Reset {0} script", axis);

        _eventAggregator.Publish(new ScriptChangedMessage(axis, script));

        UpdateLinkedScriptsTo(axis);
    }

    private void SetScriptFromReader(ScriptReaderResult result, DeviceAxis desiredAxis)
    {
        if (!result.IsSuccess)
            return;

        if (result.IsMultiAxis)
            SetScripts(result.Resources);
        else
            SetScript(desiredAxis, result.Resource);
    }


    private void InvalidateMediaState()
    {
        Logger.Debug("Invalidating media state");

        IsPlaying = false;
        MediaResource = null;
        MediaDuration = double.NaN;
        PlaybackSpeed = 1;
        SetMediaPositionInternal(double.NaN);
        ClearMediaLoop();
    }

    private void SetMediaPositionInternal(double position)
    {
        MediaPosition = position;
        _internalMediaPosition = position;

        NotifyOfPropertyChange(nameof(MediaPosition));
    }


    private void ReloadAxes(params DeviceAxis[] axes) => ReloadAxes(axes?.AsEnumerable());
    private void ReloadAxes(IEnumerable<DeviceAxis> axes = null)
    {
        axes ??= DeviceAxis.All;
        if (!axes.Any())
            return;

        ResetSync(true, axes);

        Logger.Debug("Reloading axes [Axes: {list}]", axes);
        var axesWithLinkPriority = axes.Where(a => AxisSettings[a].LinkAxisHasPriority);
        var axesWithoutLinkPriority = axes.Where(a => !AxisSettings[a].LinkAxisHasPriority);

        ReloadBoundary?.Invoke(this);
    }
}
