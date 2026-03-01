// Generated unchanged from MIT upstream (Yoooi); do not edit.
using MultiFunPlayer.Common;
using Execute = CadenceDispatcher;

namespace MultiFunPlayer.UI.Controls.ViewModels;

internal sealed partial class CadenceOracle
{
        void UpdateUi()
        {
            uiUpdateTime += deltaTime;
            if (uiUpdateTime < uiUpdateInterval)
                return;

            uiUpdateTime = 0;
            Execute.OnUIThread(() =>
            {
                if (ValuesContentVisible)
                    foreach (var axis in DeviceAxis.All)
                        AxisStates[axis].NotifyValueChanged();

                NotifyOfPropertyChange(nameof(IsSyncing));
                NotifyOfPropertyChange(nameof(SyncProgress));
                NotifyOfPropertyChange(nameof(MediaPosition));
            });
        }

        void UpdateMediaLoop()
        {
            mediaLoopUpdateTime += deltaTime;
            if (mediaLoopUpdateTime < mediaLoopUpdateInterval)
                return;

            mediaLoopUpdateTime = 0;
            if (MediaLoopSegment.TryGetPositions(out var startPosition, out var endPosition))
                if (MediaPosition >= endPosition)
                    SeekMediaToTime(startPosition);
        }
    private void SeekMediaToTime(double time)
    {
        if (!double.IsFinite(MediaDuration) || !double.IsFinite(time))
            return;

        _eventAggregator.Publish(new MediaSeekMessage(TimeSpan.FromSeconds(Math.Clamp(time, 0, MediaDuration))));
    }

}
