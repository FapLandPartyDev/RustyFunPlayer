//! Shared shell of source and device workers: a cancellable task and an
//! ordered queue of user controls with individual replies.

use std::{fmt, future::Future};

use tokio::{
    runtime::Handle,
    sync::{mpsc, oneshot},
    task::{JoinError, JoinHandle},
};
use tokio_util::sync::{CancellationToken, DropGuard};

/// A worker task. Shutdown and drop both cancel it; only shutdown joins it.
/// Owners declare it first, so dropping them cancels the worker before their
/// other fields close its channels.
#[derive(Debug)]
pub(crate) struct SourceTask<E> {
    stop: DropGuard,
    worker: JoinHandle<Result<(), E>>,
}

impl<E: Send + 'static> SourceTask<E> {
    /// Spawns `run` with the token that [`Self::shutdown`] and drop cancel.
    pub(crate) fn spawn<F>(run: impl FnOnce(CancellationToken) -> F) -> Self
    where
        F: Future<Output = Result<(), E>> + Send + 'static,
    {
        Self::spawn_with(CancellationToken::new(), run)
    }

    /// Like [`Self::spawn`], with a token the caller already shares.
    pub(crate) fn spawn_with<F>(
        stop: CancellationToken,
        run: impl FnOnce(CancellationToken) -> F,
    ) -> Self
    where
        F: Future<Output = Result<(), E>> + Send + 'static,
    {
        let worker = tokio::spawn(run(stop.clone()));
        Self::new(stop, worker)
    }

    /// Like [`Self::spawn`], on `runtime` instead of the current one.
    pub(crate) fn spawn_on<F>(runtime: &Handle, run: impl FnOnce(CancellationToken) -> F) -> Self
    where
        F: Future<Output = Result<(), E>> + Send + 'static,
    {
        let stop = CancellationToken::new();
        let worker = runtime.spawn(run(stop.clone()));
        Self::new(stop, worker)
    }

    fn new(stop: CancellationToken, worker: JoinHandle<Result<(), E>>) -> Self {
        Self {
            stop: stop.drop_guard(),
            worker,
        }
    }

    /// Cancels the worker without joining it.
    pub(crate) fn cancel(&self) {
        self.stop.token().cancel();
    }

    /// Cancels the worker and waits for its result.
    pub(crate) async fn join(self) -> Result<Result<(), E>, JoinError> {
        self.cancel();
        self.worker.await
    }

    pub(crate) async fn shutdown(self) -> Result<(), E>
    where
        E: From<JoinError>,
    {
        self.join().await?
    }
}

/// Runs `work` until `stop` is cancelled. Cancellation wins over ready work.
pub(crate) async fn until_cancelled<E>(
    stop: &CancellationToken,
    work: impl Future<Output = Result<(), E>>,
) -> Result<(), E> {
    tokio::select! {
        biased;
        () = stop.cancelled() => Ok(()),
        result = work => result,
    }
}

/// Runs `work` until `stop` is cancelled or the event consumer goes away.
/// Arms are polled in order, so cancellation wins over ready work.
pub(crate) async fn until_closed<T, E>(
    stop: &CancellationToken,
    events: &mpsc::Sender<T>,
    work: impl Future<Output = Result<(), E>>,
) -> Result<(), E> {
    tokio::select! {
        biased;
        () = stop.cancelled() => Ok(()),
        () = events.closed() => Ok(()),
        result = work => result,
    }
}

#[derive(Debug)]
pub(crate) struct Command<C, E> {
    pub(crate) control: C,
    pub(crate) reply: oneshot::Sender<Result<(), E>>,
}

pub(crate) type Commands<C, E> = mpsc::UnboundedReceiver<Command<C, E>>;
pub(crate) type Reply<E> = oneshot::Receiver<Result<(), E>>;

/// Admission is synchronous and unbounded, so user controls are never dropped
/// or blocked and reach the worker in the order they were queued.
pub(crate) struct CommandSender<C, E>(mpsc::UnboundedSender<Command<C, E>>);

impl<C, E> CommandSender<C, E> {
    pub(crate) fn channel() -> (Self, Commands<C, E>) {
        let (sender, commands) = mpsc::unbounded_channel();
        (Self(sender), commands)
    }

    /// `None` once the worker has stopped.
    pub(crate) fn queue(&self, control: C) -> Option<Reply<E>> {
        let (reply, result) = oneshot::channel();
        self.0.send(Command { control, reply }).ok()?;
        Some(result)
    }
}

impl<C, E> Clone for CommandSender<C, E> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<C, E> fmt::Debug for CommandSender<C, E> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

/// Answers one control. A failure also ends the source: its caller receives
/// the error, and the worker ends with `ended` of the error's message.
pub(crate) fn answer<E: fmt::Display>(
    reply: oneshot::Sender<Result<(), E>>,
    result: Result<(), E>,
    ended: impl FnOnce(String) -> E,
) -> Result<(), E> {
    if let Err(error) = result {
        let message = error.to_string();
        let _ = reply.send(Err(error));
        return Err(ended(message));
    }
    let _ = reply.send(Ok(()));
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::time::timeout;

    use super::*;

    #[derive(Debug, PartialEq)]
    struct Failure(String);

    impl fmt::Display for Failure {
        fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str(&self.0)
        }
    }

    #[tokio::test]
    async fn dropping_the_task_cancels_its_worker() -> Result<(), Box<dyn std::error::Error>> {
        let (cancelled, observed) = oneshot::channel();
        let task = SourceTask::<Failure>::spawn(|stop| async move {
            stop.cancelled().await;
            let _ = cancelled.send(());
            Ok(())
        });
        drop(task);
        timeout(Duration::from_secs(5), observed).await??;
        Ok(())
    }

    #[tokio::test]
    async fn shutdown_returns_the_workers_result() {
        let task = SourceTask::spawn(|stop| async move {
            stop.cancelled().await;
            Err(Failure("ended".into()))
        });
        assert_eq!(task.join().await.ok(), Some(Err(Failure("ended".into()))));
    }

    #[test]
    fn a_failed_control_is_answered_before_the_source_ends() {
        let (reply, mut answered) = oneshot::channel();
        let ended = answer(reply, Err(Failure("refused".into())), |message| {
            Failure(format!("ended: {message}"))
        });
        // The caller's reply is already there when the worker learns its end.
        assert_eq!(answered.try_recv(), Ok(Err(Failure("refused".into()))));
        assert_eq!(ended, Err(Failure("ended: refused".into())));

        let (reply, mut answered) = oneshot::channel();
        assert_eq!(answer(reply, Ok(()), Failure), Ok(()));
        assert_eq!(answered.try_recv(), Ok(Ok(())));
    }

    #[tokio::test]
    async fn controls_keep_their_order_and_stop_after_the_worker() {
        let (sender, mut commands) = CommandSender::<u8, Failure>::channel();
        let first = sender.queue(1);
        let second = sender.queue(2);
        assert!(first.is_some() && second.is_some());
        assert_eq!(
            commands.recv().await.map(|command| command.control),
            Some(1)
        );
        assert_eq!(
            commands.recv().await.map(|command| command.control),
            Some(2)
        );
        drop(commands);
        assert!(sender.queue(3).is_none());
    }
}
