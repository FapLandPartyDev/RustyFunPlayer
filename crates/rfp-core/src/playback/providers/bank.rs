use std::collections::HashMap;

use crate::{
    axis::AxisId,
    playback::{MotionProviders, NoiseError, UNDEFINED},
};

use super::{CurveUpdateError, CustomCurve, InvalidCurveDuration, LoopingScript, Pattern, Random};

#[derive(Debug, thiserror::Error)]
pub enum ProviderError {
    #[error("axis {0} is configured more than once")]
    DuplicateAxis(AxisId),
    #[error("axis {0} is not configured")]
    UnknownAxis(AxisId),
    #[error(transparent)]
    Noise(#[from] NoiseError),
    #[error(transparent)]
    CurveDuration(#[from] InvalidCurveDuration),
    #[error("synchronization observer failed: {0}")]
    Synchronization(String),
}

/// All generators persist independently when the selected provider changes.
#[derive(Debug)]
pub struct AxisProviders {
    pub random: Random,
    pub pattern: Pattern,
    pub curve: CustomCurve,
    pub script: LoopingScript,
    value: f64,
}

#[derive(Debug)]
pub struct ProviderBank {
    axes: Vec<AxisProviders>,
    indices: HashMap<AxisId, usize>,
}

impl ProviderBank {
    pub const NAMES: [&'static str; 4] = ["Custom Curve", "Looping Script", "Pattern", "Random"];

    pub fn recognized_name(name: Option<&str>) -> Option<&str> {
        name.filter(|name| Self::NAMES.contains(name))
    }

    pub fn new(seeds: impl IntoIterator<Item = (AxisId, i64)>) -> Result<Self, ProviderError> {
        let seeds = seeds.into_iter();
        let capacity = seeds.size_hint().0;
        let mut axes = Vec::with_capacity(capacity);
        let mut indices = HashMap::with_capacity(capacity);
        for (axis, seed) in seeds {
            if indices.insert(axis, axes.len()).is_some() {
                return Err(ProviderError::DuplicateAxis(axis));
            }
            axes.push(AxisProviders {
                random: Random::new(seed),
                pattern: Pattern::default(),
                curve: CustomCurve::default(),
                script: LoopingScript::default(),
                value: UNDEFINED,
            });
        }
        Ok(Self { axes, indices })
    }

    /// Keep surviving generators when the active device changes.
    pub fn configure_axes(&mut self, ids: impl IntoIterator<Item = AxisId>) {
        let mut old: HashMap<_, _> = self
            .indices
            .drain()
            .map(|(id, index)| (index, id))
            .collect();
        let mut retained: HashMap<_, _> = self
            .axes
            .drain(..)
            .enumerate()
            .filter_map(|(index, axis)| old.remove(&index).map(|id| (id, axis)))
            .collect();
        for id in ids {
            self.indices.insert(id, self.axes.len());
            self.axes
                .push(retained.remove(&id).unwrap_or_else(|| AxisProviders {
                    random: Random::new(0),
                    pattern: Pattern::default(),
                    curve: CustomCurve::default(),
                    script: LoopingScript::default(),
                    value: UNDEFINED,
                }));
        }
    }

    pub fn axis(&self, id: AxisId) -> Option<&AxisProviders> {
        self.indices.get(&id).map(|&index| &self.axes[index])
    }

    pub fn axis_mut(&mut self, id: AxisId) -> Option<&mut AxisProviders> {
        self.indices.get(&id).map(|&index| &mut self.axes[index])
    }
}

impl MotionProviders for ProviderBank {
    fn update(
        &mut self,
        id: AxisId,
        name: &str,
        elapsed: f64,
        request_sync: &mut dyn FnMut(&mut CustomCurve) -> Result<(), ProviderError>,
    ) -> Result<(), ProviderError> {
        let axis = self.axis_mut(id).ok_or(ProviderError::UnknownAxis(id))?;
        let value = match name {
            "Random" => {
                // Large lacunarity can exceed the noise lattice domain. Keep
                // the last committed motion and let a subsequent edit recover.
                if axis.random.update(elapsed).is_err() {
                    return Ok(());
                }
                axis.random.value()
            }
            "Pattern" => {
                axis.pattern.update(elapsed);
                axis.pattern.value()
            }
            "Custom Curve" => {
                axis.curve
                    .update(elapsed, request_sync)
                    .map_err(|error| match error {
                        CurveUpdateError::InvalidDuration(error) => {
                            ProviderError::CurveDuration(error)
                        }
                        CurveUpdateError::Sync(error) => error,
                    })?;
                axis.curve.value()
            }
            "Looping Script" => {
                if axis.script.source_file().is_some()
                    && axis.script.script().is_none()
                    && !axis.script.has_sample()
                {
                    // A saved file loads off-thread. Leave motion to the
                    // main script or the axis default until the first sample.
                    axis.value = UNDEFINED;
                    return Ok(());
                }
                axis.script.update(elapsed);
                axis.script.value()
            }
            _ => return Ok(()),
        };
        // An exception must preserve the manager's previous cached value.
        axis.value = value;
        Ok(())
    }

    fn value(&self, id: AxisId) -> Result<f64, ProviderError> {
        Ok(self.axis(id).ok_or(ProviderError::UnknownAxis(id))?.value)
    }
}
