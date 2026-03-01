// Settings-model adapters so DeviceSettings compiles without WPF, Stylet or Fody.
// The measured algorithms are linked unchanged from reference/upstream.
namespace Stylet
{
    internal abstract class PropertyChangedBase;
}
namespace PropertyChanged
{
    [AttributeUsage(AttributeTargets.Class)]
    internal sealed class AddINotifyPropertyChangedInterfaceAttribute : Attribute;
    [AttributeUsage(AttributeTargets.Property)]
    internal sealed class DoNotNotifyAttribute : Attribute;
    [AttributeUsage(AttributeTargets.Property)]
    internal sealed class DependsOnAttribute(params string[] propertyNames) : Attribute
    {
        public string[] PropertyNames { get; } = propertyNames;
    }
}
namespace MultiFunPlayer.Common
{
    internal sealed class ObservableConcurrentCollection<T> : System.Collections.ObjectModel.ObservableCollection<T>
    {
        public ObservableConcurrentCollection() { }
        public ObservableConcurrentCollection(IEnumerable<T> elements) : base(elements) { }
    }
}
