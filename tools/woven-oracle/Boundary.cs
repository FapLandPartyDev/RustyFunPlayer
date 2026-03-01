using System.ComponentModel;

namespace Stylet
{
    internal interface IEventAggregator { void Publish(object message); }
    internal abstract class Screen : INotifyPropertyChanged
    {
        public event PropertyChangedEventHandler PropertyChanged;
        protected virtual void OnPropertyChanged(string propertyName)
            => PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(propertyName));
    }
}
namespace MultiFunPlayer.Common
{
    internal sealed class ObservableConcurrentCollection<T> : System.Collections.ObjectModel.ObservableCollection<T>;
    internal sealed record SyncRequestMessage(params DeviceAxis[] Axes);
}
