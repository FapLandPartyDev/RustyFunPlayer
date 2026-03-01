using System.Collections.Concurrent;
using NLog;

#pragma warning disable IDE0130 // Existing plugin sources bind these namespaces.
namespace System.Windows
{
    /// <summary>Provides access to the managed application dispatcher.</summary>
    public sealed class Application
    {
        private Application() { }

        /// <summary>The application interface in this helper process.</summary>
        public static Application Current { get; } = new();

        /// <summary>The dispatcher that owns managed plugin views.</summary>
        public Threading.Dispatcher Dispatcher { get; } = new();
    }
}

namespace System.Windows.Threading
{
    /// <summary>Runs managed view callbacks on one thread for the lifetime of the helper process.</summary>
    [System.Diagnostics.CodeAnalysis.SuppressMessage("Design", "CA1001:Types that own disposable fields should be disposable",
        Justification = "The application dispatcher and its queue live for the helper process lifetime.")]
    public sealed class Dispatcher
    {
        private static readonly Logger Logger = LogManager.GetCurrentClassLogger();
        private readonly BlockingCollection<Action> _queue = [];
        private readonly Thread _thread;

        internal Dispatcher()
        {
            _thread = new Thread(() =>
            {
                SynchronizationContext.SetSynchronizationContext(new DispatcherContext(this));
                foreach (var work in _queue.GetConsumingEnumerable())
                {
                    work();
                }
            })
            { IsBackground = true, Name = "Plugin dispatcher" };
            _thread.Start();
        }

        /// <summary>Indicates that the caller is on the managed dispatcher thread.</summary>
        public bool CheckAccess() => Thread.CurrentThread == _thread;

        /// <summary>Runs the action on the dispatcher and waits for it to finish.</summary>
        public void Invoke(Action action)
        {
            ArgumentNullException.ThrowIfNull(action);
            Invoke(() =>
            {
                action();
                return true;
            });
        }

        internal T Invoke<T>(Func<T> action)
        {
            if (CheckAccess())
            {
                return action();
            }
            var completed = new TaskCompletionSource<T>(TaskCreationOptions.RunContinuationsAsynchronously);
            Enqueue(() =>
            {
                try
                {
                    completed.SetResult(action());
                }
                catch (Exception error)
                {
                    completed.SetException(error);
                }
            });
            return completed.Task.GetAwaiter().GetResult();
        }

        /// <summary>Queues an action without waiting for the dispatcher.</summary>
        public DispatcherOperation BeginInvoke(Action action)
        {
            ArgumentNullException.ThrowIfNull(action);
            var completed = new TaskCompletionSource(TaskCreationOptions.RunContinuationsAsynchronously);
            Enqueue(() =>
            {
                try
                {
                    action();
                    completed.SetResult();
                }
                catch (Exception error)
                {
                    Logger.Error(error, "Plugin dispatcher callback failed");
                    completed.SetException(error);
                }
            });
            return new DispatcherOperation(completed.Task);
        }

        private sealed class DispatcherContext(Dispatcher dispatcher) : SynchronizationContext
        {
            public override void Send(SendOrPostCallback callback, object? state) =>
                dispatcher.Invoke(() => callback(state));

            public override void Post(SendOrPostCallback callback, object? state) =>
                dispatcher.BeginInvoke(() => callback(state));

            public override SynchronizationContext CreateCopy() => new DispatcherContext(dispatcher);
        }

        private void Enqueue(Action action)
        {
            var context = ExecutionContext.Capture();
            _queue.Add(context is null ? action : () => ExecutionContext.Run(context, _ => action(), null));
        }
    }

    /// <summary>A callback queued on the managed dispatcher.</summary>
    public sealed class DispatcherOperation
    {
        internal DispatcherOperation(Task task) => Task = task;

        /// <summary>Completes after the callback has finished.</summary>
        public Task Task { get; }
    }
}
