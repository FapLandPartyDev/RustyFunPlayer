use std::time::Duration;

use tokio::time::Instant;

use super::{Api, HandyError};

/// Round trips sampled per estimate. The API suggests many samples; the
/// shortest of several is the least affected by queueing.
const SAMPLES: usize = 6;

#[derive(Clone, Copy, Debug)]
pub(super) struct Clock {
    measured: Instant,
    server_time: u64,
    round_trip: Duration,
}

impl Clock {
    pub(super) async fn sample(api: &Api) -> Result<Self, HandyError> {
        // These requests are independent of playback. Use the shortest
        // round trip to reduce the effect of queueing on the midpoint.
        let mut best: Option<Self> = None;
        for _ in 0..SAMPLES {
            let sent = Instant::now();
            let server_time = api.server_time().await?;
            let received = Instant::now();
            let round_trip = received - sent;
            if best
                .as_ref()
                .is_none_or(|best| round_trip < best.round_trip)
            {
                best = Some(Self {
                    measured: sent + round_trip / 2,
                    server_time,
                    round_trip,
                });
            }
        }
        best.ok_or(HandyError::Response)
    }

    pub(super) fn at(&self, instant: Instant) -> u64 {
        self.server_time
            .saturating_add(instant.saturating_duration_since(self.measured).as_millis() as u64)
    }

    pub(super) fn age(&self) -> Duration {
        self.measured.elapsed()
    }

    /// The estimated time for a request to reach the device.
    pub(super) fn one_way(&self) -> Duration {
        self.round_trip / 2
    }

    pub(super) fn delivery_margin(&self) -> Duration {
        self.round_trip * 2 + Duration::from_millis(120)
    }

    pub(super) fn lead(&self) -> Duration {
        (self.round_trip * 3 + Duration::from_millis(550))
            .clamp(Duration::from_millis(1200), Duration::from_secs(6))
    }
}
