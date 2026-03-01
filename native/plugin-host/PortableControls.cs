using System.Collections.ObjectModel;
using System.Windows;
using System.Windows.Controls;

#pragma warning disable IDE0130, CS1591, CA1711 // Public compatibility types use the original WPF vocabulary.
namespace System.Windows
{
    public readonly record struct Thickness(double Left, double Top, double Right, double Bottom)
    {
        public Thickness(double uniform) : this(uniform, uniform, uniform, uniform) { }
    }

    public enum HorizontalAlignment { Left, Center, Right, Stretch }

    public class RoutedEventArgs : EventArgs
    {
        public object? Source { get; internal init; }
    }

    public class RoutedPropertyChangedEventArgs<T>(T oldValue, T newValue) : RoutedEventArgs
    {
        public T OldValue { get; } = oldValue;
        public T NewValue { get; } = newValue;
    }

    public delegate void RoutedEventHandler(object sender, RoutedEventArgs e);
    public delegate void RoutedPropertyChangedEventHandler<T>(object sender, RoutedPropertyChangedEventArgs<T> e);

    public class UIElement
    {
        public Threading.Dispatcher Dispatcher { get; } = Application.Current.Dispatcher;
        public bool IsEnabled { get; set; } = true;
    }

    public class FrameworkElement : UIElement
    {
        public Thickness Margin { get; set; }
        public HorizontalAlignment HorizontalAlignment { get; set; } = HorizontalAlignment.Stretch;
        public double Width { get; set; } = double.NaN;
        public double Height { get; set; } = double.NaN;
        public object? ToolTip { get; set; }
        public object? DataContext { get; set; }
        internal event Action? Changed;

        internal bool SetValue<T>(ref T field, T value)
        {
            if (EqualityComparer<T>.Default.Equals(field, value))
            {
                return false;
            }
            field = value;
            NotifyChanged();
            return true;
        }

        internal void NotifyChanged() => Changed?.Invoke();
    }
}

namespace System.Windows.Controls
{
    public enum Orientation { Horizontal, Vertical }

    public class Panel : FrameworkElement
    {
        public Collection<UIElement> Children { get; } = [];
    }

    public class StackPanel : Panel
    {
        public Orientation Orientation { get; set; } = Orientation.Vertical;
    }

    public class TextBlock : FrameworkElement
    {
        private string _text = "";
        public string Text { get => _text; set => SetValue(ref _text, value); }
        public double FontSize { get; set; } = 12;
    }

    public class ContentControl : FrameworkElement
    {
        public object? Content { get; set; }
    }

    public class Button : ContentControl
    {
        public event RoutedEventHandler? Click;

        internal void RaiseClick() => Click?.Invoke(this, new RoutedEventArgs { Source = this });
    }

    public class CheckBox : ContentControl
    {
        private bool? _isChecked = false;

        public bool IsThreeState { get; set; }
        public bool? IsChecked
        {
            get => _isChecked;
            set
            {
                if (SetValue(ref _isChecked, value))
                {
                    var handler = value switch { true => Checked, false => Unchecked, null => Indeterminate };
                    handler?.Invoke(this, new RoutedEventArgs { Source = this });
                }
            }
        }
        public event RoutedEventHandler? Checked;
        public event RoutedEventHandler? Unchecked;
        public event RoutedEventHandler? Indeterminate;

        internal void Toggle() => IsChecked = IsChecked switch
        {
            false => true,
            true when IsThreeState => null,
            _ => false,
        };
    }

    public class Slider : FrameworkElement
    {
        private double _minimum;
        private double _maximum = 10;
        private double _requestedMaximum = 10;
        private double _requestedValue;
        private double _value;

        public double Minimum
        {
            get => _minimum;
            set
            {
                ArgumentOutOfRangeException.ThrowIfEqual(double.IsFinite(value), false);
                _minimum = value;
                UpdateRange();
            }
        }

        public double Maximum
        {
            get => _maximum;
            set
            {
                ArgumentOutOfRangeException.ThrowIfEqual(double.IsFinite(value), false);
                _requestedMaximum = value;
                UpdateRange();
            }
        }

        public double Value
        {
            get => _value;
            set
            {
                ArgumentOutOfRangeException.ThrowIfEqual(double.IsFinite(value), false);
                _requestedValue = value;
                UpdateValue();
            }
        }

        public double TickFrequency { get; set; } = 1;
        public bool IsSnapToTickEnabled { get; set; }
        public event RoutedPropertyChangedEventHandler<double>? ValueChanged;

        internal void MoveTo(double value)
        {
            var clamped = Math.Clamp(value, Minimum, Maximum);
            if (IsSnapToTickEnabled && double.IsFinite(TickFrequency) && TickFrequency > 0)
            {
                var lower = Minimum + Math.Floor((clamped - Minimum) / TickFrequency) * TickFrequency;
                var upper = Math.Min(Maximum, lower + TickFrequency);
                clamped = clamped >= (lower + upper) / 2 ? upper : lower;
            }
            Value = clamped;
        }

        private void UpdateRange()
        {
            _maximum = Math.Max(_requestedMaximum, Minimum);
            UpdateValue();
        }

        private void UpdateValue()
        {
            var oldValue = _value;
            if (SetValue(ref _value, Math.Clamp(_requestedValue, Minimum, Maximum)))
            {
                ValueChanged?.Invoke(this, new RoutedPropertyChangedEventArgs<double>(oldValue, _value) { Source = this });
            }
            else
            {
                NotifyChanged();
            }
        }
    }

    public class SelectionChangedEventArgs(IReadOnlyList<object?> removedItems, IReadOnlyList<object?> addedItems) : RoutedEventArgs
    {
        public IReadOnlyList<object?> RemovedItems { get; } = removedItems;
        public IReadOnlyList<object?> AddedItems { get; } = addedItems;
    }

    public delegate void SelectionChangedEventHandler(object sender, SelectionChangedEventArgs e);

    public class ComboBox : FrameworkElement
    {
        private int _selectedIndex = -1;
        private object? _selectedItem;

        public ComboBox() => Items.CollectionChanged += (_, _) =>
        {
            Select(_selectedItem is null ? -1 : Items.IndexOf(_selectedItem));
            NotifyChanged();
        };

        public ObservableCollection<object?> Items { get; } = [];

        public int SelectedIndex
        {
            get => _selectedIndex;
            set
            {
                ArgumentOutOfRangeException.ThrowIfLessThan(value, -1);
                if (value < Items.Count)
                {
                    Select(value);
                }
            }
        }

        public object? SelectedItem
        {
            get => _selectedItem;
            set
            {
                var index = value is null ? -1 : Items.IndexOf(value);
                if (value is null || index >= 0)
                {
                    Select(index);
                }
            }
        }

        public event SelectionChangedEventHandler? SelectionChanged;

        private void Select(int index)
        {
            var previous = _selectedItem;
            var hadSelection = _selectedIndex >= 0;
            _selectedItem = index >= 0 ? Items[index] : null;
            if (SetValue(ref _selectedIndex, index) || !ReferenceEquals(previous, _selectedItem))
            {
                SelectionChanged?.Invoke(this, new SelectionChangedEventArgs(
                    hadSelection ? [previous] : [], index >= 0 ? [_selectedItem] : [])
                { Source = this });
            }
        }
    }
}

namespace MultiFunPlayer.Plugin
{
    public class PluginViewBase : ContentControl
    {
        public object? ToolBarContent { get; set; }
        public object? StatusContent { get; set; }
    }
}
