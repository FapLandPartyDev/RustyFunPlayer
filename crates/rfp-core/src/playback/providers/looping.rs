use std::{path::PathBuf, sync::Arc};

use crate::{
    axis::AxisId,
    math::Interpolation,
    playback::UNDEFINED,
    script::{Resource, Script},
};

use super::ProviderSettings;

#[derive(Debug, thiserror::Error)]
pub enum ScriptLoadError {
    #[error("looping script has no keyframe collection")]
    MissingKeyframes,
    #[error("looping script has an empty keyframe collection")]
    EmptyKeyframes,
}

#[derive(Debug)]
pub struct LoopingScript {
    pub settings: ProviderSettings,
    pub interpolation: Interpolation,
    pub(super) script: Option<Arc<Resource>>,
    source_file: Option<Arc<PathBuf>>,
    pub(super) time: f64,
    start: f64,
    end: f64,
    pub(super) index: isize,
    value: Option<f64>,
}

impl Default for LoopingScript {
    fn default() -> Self {
        Self {
            settings: ProviderSettings::default(),
            interpolation: Interpolation::Pchip,
            script: None,
            source_file: None,
            time: 0.0,
            start: 0.0,
            end: 0.0,
            index: 0,
            value: None,
        }
    }
}

impl LoopingScript {
    pub fn value(&self) -> f64 {
        self.value.unwrap_or(0.0)
    }
    pub(super) fn has_sample(&self) -> bool {
        self.value.is_some()
    }
    pub fn script(&self) -> Option<&Arc<Resource>> {
        self.script.as_ref()
    }

    pub fn source_file(&self) -> Option<&Arc<PathBuf>> {
        self.source_file.as_ref()
    }

    pub fn remember_source_file(&mut self, source: Arc<PathBuf>) {
        self.source_file = Some(source);
    }

    /// Accept only prepared resources before replacing live motion.
    pub fn replace_file(
        &mut self,
        source: Arc<PathBuf>,
        resource: Resource,
    ) -> Result<(), ScriptLoadError> {
        let frames = resource
            .keyframes
            .as_ref()
            .ok_or(ScriptLoadError::MissingKeyframes)?;
        if frames.is_empty() {
            return Err(ScriptLoadError::EmptyKeyframes);
        }
        self.load(Some(Script::Single(resource)))?;
        self.remember_source_file(source);
        Ok(())
    }

    /// File I/O and decoding belong to the adapter. Selection uses the original L0-first rule.
    pub fn load(&mut self, result: Option<Script>) -> Result<(), ScriptLoadError> {
        let resource = result.and_then(Self::preferred_resource);
        self.script = resource.map(Arc::new);
        self.index = -1;
        // Preserve partial state if the original collection access throws.
        if let Some(script) = &self.script {
            let frames = script
                .keyframes
                .as_ref()
                .ok_or(ScriptLoadError::MissingKeyframes)?;
            self.start = frames
                .first()
                .ok_or(ScriptLoadError::EmptyKeyframes)?
                .position;
            self.end = frames
                .last()
                .ok_or(ScriptLoadError::EmptyKeyframes)?
                .position;
        } else {
            self.start = UNDEFINED;
            self.end = UNDEFINED;
        }
        self.time = self.start;
        Ok(())
    }

    pub fn preferred_resource(script: Script) -> Option<Resource> {
        match script {
            Script::Single(resource) => Some(resource),
            Script::Multi { resources, .. } => {
                let index = resources
                    .iter()
                    .position(|(id, _)| *id == AxisId::STROKE)
                    .unwrap_or(0);
                resources
                    .into_iter()
                    .nth(index)
                    .map(|(_, resource)| resource)
            }
        }
    }

    pub fn update(&mut self, elapsed: f64) {
        let Some(frames) = self
            .script
            .as_ref()
            .and_then(|script| script.keyframes.as_ref())
            .filter(|frames| !frames.is_empty())
        else {
            return;
        };
        if self.time >= self.end || self.index + 1 >= frames.len() as isize {
            self.index = -1;
            self.time = self.start;
        }
        self.index = frames.advance_index(self.index, self.time);
        if let Some(value) = usize::try_from(self.index)
            .ok()
            .and_then(|index| frames.interpolate(index, self.time, self.interpolation))
        {
            self.value = Some(self.settings.map(value.clamp(0.0, 1.0)));
            self.time += self.settings.speed * elapsed;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keyframes::{Keyframe, Keyframes};

    #[test]
    fn invalid_replacement_keeps_the_loaded_file_and_playhead() -> Result<(), ScriptLoadError> {
        let mut looping = LoopingScript::default();
        let original = Arc::new(PathBuf::from("working.funscript"));
        let frames = Arc::new(Keyframes::from_frames([
            Keyframe::new(0.0, 0.2),
            Keyframe::new(2.0, 0.8),
        ]));
        looping.replace_file(
            original.clone(),
            Resource {
                keyframes: Some(frames.clone()),
                ..Resource::default()
            },
        )?;
        looping.update(0.5);
        assert!(matches!(
            looping.replace_file(
                Arc::new(PathBuf::from("broken.funscript")),
                Resource::default()
            ),
            Err(ScriptLoadError::MissingKeyframes)
        ));
        assert_eq!(looping.time, 0.5);
        assert_eq!(looping.source_file(), Some(&original));
        assert_eq!(
            looping
                .script()
                .and_then(|script| script.keyframes.as_ref()),
            Some(&frames)
        );
        Ok(())
    }
}
