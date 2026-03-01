use std::sync::Arc;

use crate::{
    keyframes::{Keyframe, Keyframes},
    math::Interpolation,
    playback::UNDEFINED,
};

use super::ProviderSettings;

#[derive(Debug, thiserror::Error)]
#[error("curve duration cannot be negative")]
pub struct InvalidCurveDuration;

#[derive(Debug, thiserror::Error)]
pub enum CurveUpdateError<E> {
    #[error(transparent)]
    InvalidDuration(#[from] InvalidCurveDuration),
    #[error("synchronization observer failed: {0}")]
    Sync(E),
}

#[derive(Debug)]
pub struct CustomCurve {
    pub settings: ProviderSettings,
    pub interpolation: Interpolation,
    pub sync_on_end: bool,
    points: Option<Arc<[Keyframe]>>,
    duration: f64,
    looping: bool,
    pub(super) time: f64,
    value: f64,
    pub(super) index: isize,
    pub(super) keyframes: Option<Keyframes>,
    pub(super) playing: bool,
    pub(super) pending_refresh: bool,
}

impl Default for CustomCurve {
    fn default() -> Self {
        Self {
            settings: ProviderSettings::default(),
            interpolation: Interpolation::Linear,
            sync_on_end: true,
            points: Some(Arc::from([Keyframe::new(0.0, 0.0)])),
            duration: 10.0,
            looping: true,
            time: 0.0,
            value: 0.0,
            index: -1,
            keyframes: None,
            playing: true,
            pending_refresh: true,
        }
    }
}

impl CustomCurve {
    pub fn valid_points(points: &[Keyframe], duration: f64) -> bool {
        points.iter().all(|point| {
            (0.0..=duration).contains(&point.position) && (0.0..=1.0).contains(&point.value)
        }) && points
            .windows(2)
            .all(|pair| pair[0].position <= pair[1].position)
    }

    pub fn value(&self) -> f64 {
        self.value
    }
    pub fn time(&self) -> f64 {
        self.time
    }
    pub fn duration(&self) -> f64 {
        self.duration
    }
    pub fn is_looping(&self) -> bool {
        self.looping
    }
    pub fn points(&self) -> Option<&[Keyframe]> {
        self.points.as_deref()
    }

    pub fn set_points(&mut self, points: Option<Vec<Keyframe>>) {
        self.set_shared_points(points.map(Arc::from));
    }

    pub fn shared_points(&self) -> Option<&Arc<[Keyframe]>> {
        self.points.as_ref()
    }

    pub fn set_shared_points(&mut self, points: Option<Arc<[Keyframe]>>) {
        self.points = points;
        self.pending_refresh = true;
    }

    pub fn set_duration(&mut self, duration: f64) {
        // Fody emits numeric equality here: equal zeroes are ignored; NaN is a change.
        if self.duration == duration {
            return;
        }
        self.duration = duration;
        self.pending_refresh = true;
    }

    pub fn set_looping(&mut self, looping: bool) {
        if self.looping == looping {
            return;
        }
        self.looping = looping;
        if looping {
            self.playing = true;
        }
        // Upstream does not refresh its tiled keyframes on this property change.
    }

    pub fn reset(&mut self) {
        self.reset_state(true);
    }

    fn reset_state(&mut self, playing: bool) {
        self.time = 0.0;
        self.index = -1;
        self.playing = playing;
    }

    /// The observer runs synchronously before clearing Value. It may change provider
    /// configuration or fail; either outcome preserves the original call ordering.
    pub fn update<E>(
        &mut self,
        elapsed: f64,
        mut request_sync: impl FnMut(&mut Self) -> Result<(), E>,
    ) -> Result<(), CurveUpdateError<E>> {
        let Some(points) = self.points.as_deref().filter(|points| !points.is_empty()) else {
            return Ok(());
        };
        let refresh = std::mem::take(&mut self.pending_refresh);
        if refresh {
            if self.duration < 0.0 {
                return Err(InvalidCurveDuration.into());
            }
            self.keyframes =
                build_curve_frames(points, self.duration, self.interpolation, self.looping);
        }
        if self.keyframes.is_none() || !self.playing {
            return Ok(());
        }
        if let Some(frames) = &self.keyframes {
            if refresh {
                self.index = frames.index_before(self.time);
            }
            if self.time >= self.duration || self.index + 1 >= frames.len() as isize {
                self.reset_state(self.looping);
                if !self.looping {
                    if self.sync_on_end {
                        request_sync(self).map_err(CurveUpdateError::Sync)?;
                    }
                    self.value = UNDEFINED;
                    return Ok(());
                }
            }
        }
        if let Some(frames) = &self.keyframes {
            self.index = frames.advance_index(self.index, self.time);
            let value = usize::try_from(self.index)
                .ok()
                .and_then(|index| frames.interpolate(index, self.time, self.interpolation));
            if let Some(value) = value {
                self.value = self.settings.map(value.clamp(0.0, 1.0));
                self.time += self.settings.speed * elapsed;
            }
        }
        Ok(())
    }
}

/// Build the same tiled or bounded curve used for playback and the GPUI preview.
pub fn build_curve_frames(
    points: &[Keyframe],
    duration: f64,
    interpolation: Interpolation,
    looping: bool,
) -> Option<Keyframes> {
    if points.is_empty() {
        return None;
    }
    let mut frames;
    if looping && points.len() != 1 {
        let minimum: usize = match interpolation {
            Interpolation::Makima => 3,
            Interpolation::Pchip => 2,
            _ => 1,
        };
        let tiles = ((minimum as f64 - points.len() as f64) / points.len() as f64)
            .max(0.0)
            .ceil() as usize
            + 1;
        let take = minimum.min(points.len());
        frames = Keyframes::with_capacity(points.len() + 2 * take * tiles);
        for tile in (1..=tiles).rev() {
            for point in &points[points.len() - take..] {
                frames.insert(Keyframe::new(
                    point.position - tile as f64 * duration,
                    point.value,
                ));
            }
        }
        for point in points {
            frames.insert(*point);
        }
        for tile in 1..=tiles {
            for point in &points[..take] {
                frames.insert(Keyframe::new(
                    point.position + tile as f64 * duration,
                    point.value,
                ));
            }
        }
    } else {
        frames = Keyframes::with_capacity(points.len() + 2);
        frames.insert(Keyframe::new(0.0, points[0].value));
        for point in points {
            frames.insert(*point);
        }
        frames.insert(Keyframe::new(duration, points[points.len() - 1].value));
    }
    Some(frames)
}
