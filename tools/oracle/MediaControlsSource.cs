// Generated unchanged from MIT upstream (Yoooi); do not edit.
using MultiFunPlayer.Common;
using MultiFunPlayer.Script;

namespace MultiFunPlayer.UI.Controls.ViewModels
{
internal sealed partial class EngineOracle
{
    private void SkipGap(double minimumSkip = 0, params DeviceAxis[] axes) => SkipGap(axes?.AsEnumerable(), minimumSkip);
    private void SkipGap(IEnumerable<DeviceAxis> axes = null, double minimumSkip = 0)
    {
        double? GetSkipPosition(DeviceAxis axis)
        {
            var keyframes = AxisKeyframes[axis];
            if (keyframes == null)
                return null;

            var state = AxisStates[axis];
            var startIndex = state.InsideScript ? state.Index : 0;
            var skipIndex = keyframes.SkipGap(startIndex);
            if (skipIndex == startIndex && state.InsideScript)
                return null;

            if (!keyframes.ValidateIndex(skipIndex))
                return null;

            return keyframes[skipIndex].Position;
        }

        axes ??= DeviceAxis.All;
        if (!axes.Any())
            return;

        var maybeSkipPosition = AxisKeyframes.Keys.Select(GetSkipPosition).MinBy(x => x ?? double.PositiveInfinity);
        var currentPosition = MediaPosition;
        if (maybeSkipPosition is not double skipPosition || currentPosition >= skipPosition || (skipPosition - currentPosition) <= minimumSkip)
            return;

        SeekMediaToTime(skipPosition);
    }
    private void SeekMediaToPercent(double percent)
    {
        if (!double.IsFinite(MediaDuration) || !double.IsFinite(percent))
            return;

        _eventAggregator.Publish(new MediaSeekMessage(TimeSpan.FromSeconds(MediaDuration * MathUtils.Clamp01(percent))));
    }

    private void SeekMediaToTime(double time)
    {
        if (!double.IsFinite(MediaDuration) || !double.IsFinite(time))
            return;

        _eventAggregator.Publish(new MediaSeekMessage(TimeSpan.FromSeconds(Math.Clamp(time, 0, MediaDuration))));
    }

    private void SeekMediaToScriptStart(double offset, bool onlyWhenBefore)
    {
        if (!double.IsFinite(MediaDuration) || !double.IsFinite(offset))
            return;

        var startPosition = AxisKeyframes.Select(x => x.Value)
                                         .NotNull()
                                         .Select(ks => ks.TryGet(ks.SkipGap(index: 0), out var k) ? k.Position : default(double?))
                                         .FirstOrDefault();
        if (startPosition == null)
            return;

        var targetMediaTime = Math.Max(Math.Min(startPosition.Value, MediaDuration) + offset, 0);
        if (onlyWhenBefore && targetMediaTime <= MediaPosition)
            return;

        Logger.Info("Skipping to script start at {0}s", targetMediaTime);
        SeekMediaToTime(targetMediaTime);
    }

    public void ClearMediaLoop() => MediaLoopSegment.Clear();
    public void SetMediaLoopStart(double position)
    {
        MediaLoopSegment.StartPosition = position;
        if (MediaLoopSegment.IsValid)
            SeekMediaToTime(MediaLoopSegment.StartPosition.Value);
    }

    public void SetMediaLoopEnd(double position)
    {
        MediaLoopSegment.EndPosition = position;
        if (MediaLoopSegment.IsValid)
            SeekMediaToTime(MediaLoopSegment.StartPosition.Value);
    }

    public void SetMediaLoop(double startPosition, double endPosition)
    {
        ClearMediaLoop();
        SetMediaLoopStart(startPosition);
        SetMediaLoopEnd(endPosition);
    }

    public void SetMediaLoopStartFromMediaPosition() => SetMediaLoopStart(MediaPosition);
    public void SetMediaLoopEndFromMediaPosition() => SetMediaLoopEnd(MediaPosition);
    public void SetMediaLoopFromCurrentChapter()
    {
        var (_, chapters) = AxisChapters.FirstOrDefault(x => x.Value != null);
        if (chapters == null)
            return;

        if (!chapters.TryFindIntersecting(MediaPosition, 1, out var chapter))
            return;

        SetMediaLoop(chapter.StartPosition, chapter.EndPosition);
    }
}
}
namespace MultiFunPlayer.Common
{
internal static class MediaControlEnumerableExtensions
{
    public static bool TryGet<T>(this IReadOnlyList<T> list, int index, out T value)
    {
        value = default;
        if (!list.ValidateIndex(index))
            return false;

        value = list[index];
        return true;
    }

    public static IEnumerable<T> NotNull<T>(this IEnumerable<T> enumerable) where T : class => enumerable.Where(x => x != null);
}
}
