use serde::{Deserialize, Serialize};

use super::HandyError;

const REQUEST_POINTS: usize = 100;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct Point {
    pub t: u64,
    pub x: u8,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct StreamState {
    points: usize,
    max_points: usize,
    current_point: usize,
    pub current_time: i64,
    pub stream_id: u32,
    tail_point_stream_index: Option<u64>,
    first_point_time: Option<u64>,
    pub(super) last_point_time: Option<u64>,
    pub play_state: u8,
}

impl StreamState {
    pub fn validate(&self) -> Result<(), HandyError> {
        if self.stream_id == 0
            || self.max_points == 0
            || self.points > self.max_points
            || self.current_point > self.points
            || self.play_state > 4
            || (self.points != 0
                && !matches!(
                    (self.tail_point_stream_index, self.first_point_time, self.last_point_time),
                    (Some(tail), Some(first), Some(last)) if tail >= self.points as u64 - 1 && first <= last
                ))
        {
            return Err(HandyError::Response);
        }
        Ok(())
    }

    pub fn confirm(&self, next: StreamState) -> Result<StreamState, HandyError> {
        next.validate()?;
        if self.stream_id != next.stream_id
            || self.max_points != next.max_points
            || self.tail_point_stream_index != next.tail_point_stream_index
            || self.last_point_time != next.last_point_time
        {
            return Err(HandyError::Response);
        }
        Ok(next)
    }

    fn append_capacity(&self) -> usize {
        // Once a point is consumed it can be replaced. Do not evict the
        // previous point, which can still anchor interpolation to the next.
        let removable = self.current_point.saturating_sub(1);
        (self.max_points - self.points + removable).min(REQUEST_POINTS)
    }
}

#[derive(Debug, Serialize)]
pub struct Append<'a> {
    points: &'a [Point],
    tail_point_stream_index: u64,
}

impl<'a> Append<'a> {
    pub fn plan(state: &StreamState, points: &'a [Point]) -> Result<Option<Self>, HandyError> {
        state.validate()?;
        let available = state.append_capacity().min(points.len());
        if available == 0 {
            return Ok(None);
        }
        let points = &points[..available];
        let invalid_points = points.iter().any(|point| point.x > 100)
            || points.windows(2).any(|pair| pair[0].t >= pair[1].t);
        if invalid_points {
            return Err(HandyError::Movement);
        }
        let tail_point_stream_index = if state.points == 0 {
            available as u64 - 1
        } else {
            state
                .tail_point_stream_index
                .and_then(|tail| tail.checked_add(available as u64))
                .ok_or(HandyError::Response)?
        };
        if state.points != 0
            && state
                .last_point_time
                .is_some_and(|last| points[0].t <= last)
        {
            return Err(HandyError::Movement);
        }
        Ok(Some(Self {
            points,
            tail_point_stream_index,
        }))
    }

    pub fn count(&self) -> usize {
        self.points.len()
    }

    pub fn validate_reply(
        &self,
        previous: &StreamState,
        state: &StreamState,
    ) -> Result<(), HandyError> {
        state.validate()?;
        if state.stream_id != previous.stream_id
            || state.max_points != previous.max_points
            || state.tail_point_stream_index != Some(self.tail_point_stream_index)
            || state.last_point_time != self.points.last().map(|point| point.t)
            || state.points == 0
            || state.points > previous.points + self.points.len()
        {
            return Err(HandyError::Response);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refills_respect_absolute_tail_and_preserve_unplayed_points() -> Result<(), HandyError> {
        let mut device = StreamState {
            points: 4_000,
            max_points: 4_000,
            current_point: 3,
            current_time: 15_000,
            stream_id: 1,
            tail_point_stream_index: Some(5_000),
            first_point_time: Some(0),
            last_point_time: Some(15_000),
            play_state: 1,
        };
        let points: Vec<_> = (1..=102)
            .map(|index| Point {
                t: 15000 + index * 20,
                x: 60,
            })
            .collect();
        let append = Append::plan(&device, &points)?.ok_or(HandyError::Response)?;
        assert_eq!(append.count(), 2);
        assert_eq!(append.tail_point_stream_index, 5002);
        assert!(append.validate_reply(&device, &device).is_err());
        let previous = device;
        device.tail_point_stream_index = Some(5002);
        device.last_point_time = Some(15040);
        assert!(append.validate_reply(&previous, &device).is_ok());
        assert!(previous.confirm(device).is_err());
        assert!(
            append
                .validate_reply(
                    &StreamState {
                        stream_id: 2,
                        ..previous
                    },
                    &device
                )
                .is_err()
        );
        device.current_point = 0;
        assert!(Append::plan(&device, &points)?.is_none());
        device.points = 0;
        device.tail_point_stream_index = Some(0);
        device.first_point_time = None;
        device.last_point_time = None;
        let first = Append::plan(&device, &points)?.ok_or(HandyError::Response)?;
        assert_eq!(first.count(), 100);
        assert_eq!(first.tail_point_stream_index, 99);
        Ok(())
    }
}
