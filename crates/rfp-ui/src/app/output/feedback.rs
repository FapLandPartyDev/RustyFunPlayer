//! Redraw pacing for live output feedback.

use std::time::{Duration, Instant};

use gpui::BackgroundExecutor;
use tokio::sync::watch;

/// Command counters and timing statistics are shown only as text in settings
/// popups. A redraw for every device command would repaint the whole window.
const STATISTICS_REDRAW: Duration = Duration::from_millis(250);

/// Tracks the last presented feedback so statistics-only changes can wait.
pub(super) struct FeedbackPacer<T> {
    presented: Option<T>,
    redrawn: Option<Instant>,
}

impl<T: Clone> FeedbackPacer<T> {
    pub(super) fn new() -> Self {
        Self {
            presented: None,
            redrawn: None,
        }
    }

    /// Return the next feedback to present, or None once the sender closes.
    /// Any change outside the statistics returns at once; changes that only
    /// update statistics are coalesced and presented within one interval.
    pub(super) async fn next(
        &mut self,
        receiver: &mut watch::Receiver<T>,
        statistics_only: impl Fn(&T, &T) -> bool,
        executor: &BackgroundExecutor,
    ) -> Option<T> {
        self.next_with(receiver, statistics_only, |delay| executor.timer(delay))
            .await
    }

    /// [`Self::next`] with an explicit timer.
    async fn next_with<F: Future<Output = ()>>(
        &mut self,
        receiver: &mut watch::Receiver<T>,
        statistics_only: impl Fn(&T, &T) -> bool,
        timer: impl Fn(Duration) -> F,
    ) -> Option<T> {
        receiver.changed().await.ok()?;
        loop {
            let latest = receiver.borrow_and_update().clone();
            let now = Instant::now();
            let due = self
                .redrawn
                .map(|redrawn| redrawn + STATISTICS_REDRAW)
                .filter(|due| {
                    *due > now
                        && self
                            .presented
                            .as_ref()
                            .is_some_and(|presented| statistics_only(presented, &latest))
                });
            let Some(due) = due else {
                return Some(self.present(latest));
            };
            tokio::select! {
                biased;
                changed = receiver.changed() => {
                    if changed.is_err() {
                        return Some(self.present(latest));
                    }
                }
                () = timer(due - now) => {
                    let latest = receiver.borrow_and_update().clone();
                    return Some(self.present(latest));
                }
            }
        }
    }

    /// Record feedback that the caller presents outside `next`.
    pub(super) fn presented(&mut self, state: &T) {
        self.presented = Some(state.clone());
        self.redrawn = Some(Instant::now());
    }

    fn present(&mut self, state: T) -> T {
        self.presented(&state);
        state
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (connected, command count): only the count is a statistic.
    type Feedback = (bool, u32);

    fn statistics_only(presented: &Feedback, next: &Feedback) -> bool {
        presented.0 == next.0
    }

    fn block_on<F: Future>(future: F) -> std::io::Result<F::Output> {
        Ok(tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()?
            .block_on(future))
    }

    async fn next(
        pacer: &mut FeedbackPacer<Feedback>,
        receiver: &mut watch::Receiver<Feedback>,
    ) -> Option<Feedback> {
        pacer
            .next_with(receiver, statistics_only, tokio::time::sleep)
            .await
    }

    #[test]
    fn state_changes_present_at_once_and_statistics_are_coalesced() -> std::io::Result<()> {
        block_on(async {
            let (sender, mut receiver) = watch::channel((false, 0));
            let mut pacer = FeedbackPacer::new();
            sender.send_replace((true, 0));
            assert_eq!(next(&mut pacer, &mut receiver).await, Some((true, 0)));

            // A state change inside the interval is not delayed.
            let started = Instant::now();
            sender.send_replace((false, 0));
            assert_eq!(next(&mut pacer, &mut receiver).await, Some((false, 0)));
            assert!(started.elapsed() < STATISTICS_REDRAW);

            // Statistics wait for the interval and present only the latest.
            let redrawn = Instant::now();
            sender.send_replace((false, 1));
            let waiting = next(&mut pacer, &mut receiver);
            let sending = async {
                tokio::time::sleep(STATISTICS_REDRAW / 5).await;
                sender.send_replace((false, 2));
                sender.send_replace((false, 3));
            };
            let (presented, ()) = tokio::join!(waiting, sending);
            assert_eq!(presented, Some((false, 3)));
            assert!(redrawn.elapsed() >= STATISTICS_REDRAW);

            // A state change ends a pending statistics wait at once.
            let redrawn = Instant::now();
            sender.send_replace((false, 4));
            let waiting = next(&mut pacer, &mut receiver);
            let sending = async {
                tokio::time::sleep(STATISTICS_REDRAW / 5).await;
                sender.send_replace((true, 5));
            };
            let (presented, ()) = tokio::join!(waiting, sending);
            assert_eq!(presented, Some((true, 5)));
            assert!(redrawn.elapsed() < STATISTICS_REDRAW);
        })
    }

    #[test]
    fn statistics_after_an_interval_and_closing_present_at_once() -> std::io::Result<()> {
        block_on(async {
            let (sender, mut receiver) = watch::channel((true, 0));
            let mut pacer = FeedbackPacer::new();
            pacer.presented(&(true, 0));
            sender.send_replace((true, 1));
            tokio::time::sleep(STATISTICS_REDRAW).await;
            let started = Instant::now();
            assert_eq!(next(&mut pacer, &mut receiver).await, Some((true, 1)));
            assert!(started.elapsed() < STATISTICS_REDRAW);

            // Held statistics are presented when the sender closes.
            sender.send_replace((true, 2));
            let waiting = next(&mut pacer, &mut receiver);
            let closing = async {
                tokio::time::sleep(STATISTICS_REDRAW / 5).await;
                drop(sender);
            };
            let started = Instant::now();
            let (presented, ()) = tokio::join!(waiting, closing);
            assert_eq!(presented, Some((true, 2)));
            assert!(started.elapsed() < STATISTICS_REDRAW);
            assert_eq!(next(&mut pacer, &mut receiver).await, None);
        })
    }
}
