use crate::{
    math,
    playback::{NoiseError, OpenSimplex},
};

use super::ProviderSettings;

#[derive(Debug)]
pub struct Random {
    pub settings: ProviderSettings,
    pub octaves: i32,
    pub persistence: f64,
    pub lacunarity: f64,
    noise: OpenSimplex,
    pub(super) time: f64,
    value: f64,
}

impl Random {
    /// Bound the worst-case work admitted to the real-time playback loop.
    pub const MAX_REALTIME_OCTAVES: i32 = 256;

    /// The owner supplies entropy; replay and compatibility tests supply a recorded seed.
    pub fn new(seed: i64) -> Self {
        Self {
            settings: ProviderSettings {
                speed: 0.3,
                ..ProviderSettings::default()
            },
            octaves: 1,
            persistence: 1.0,
            lacunarity: 1.0,
            noise: OpenSimplex::new(seed),
            time: 0.0,
            value: 0.0,
        }
    }

    pub fn value(&self) -> f64 {
        self.value
    }

    pub fn update(&mut self, elapsed: f64) -> Result<(), NoiseError> {
        let noise = self.noise.calculate_fractal(
            self.time,
            self.time,
            self.octaves,
            self.persistence,
            self.lacunarity,
        )?;
        self.value = math::lerp(
            self.settings.minimum,
            self.settings.maximum,
            math::unlerp(-1.0, 1.0, noise),
        );
        self.time += self.settings.speed * elapsed;
        Ok(())
    }
}
