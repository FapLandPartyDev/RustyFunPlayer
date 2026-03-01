// Test-only value/configuration adapters. Numeric and reader algorithms are linked unchanged.
namespace System.Windows
{
    public readonly record struct Point(double X, double Y);
    // Numeric provider kernels use only these Rect members, without a visual tree.
    public readonly struct Rect
    {
        public double Left { get; }
        public double Width { get; }
        public double Right => Left + Width;
        public Rect(double x, double y, double width, double height)
        {
            if (width < 0 || height < 0) throw new ArgumentException("Negative rectangle dimensions");
            Left = x; Width = width;
        }
    }
}
namespace MultiFunPlayer.Common
{
    internal static class OracleCollectionExtensions
    {
        public static bool ValidateIndex<T>(this IReadOnlyCollection<T> collection, int index)
            => index >= 0 && index < collection.Count;
    }
}
