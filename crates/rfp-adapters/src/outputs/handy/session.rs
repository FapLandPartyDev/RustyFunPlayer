use std::{io, sync::Arc, time::Duration};

use rfp_core::{axis::AxisId, output::AxisOutputSettings};
use serde::{Deserialize, Serialize};
use tokio::{runtime::Handle, sync::watch};

use crate::{catalog::CatalogReceiver, playback::PlaybackClient, session_task::SourceTask};

use super::{Api, HandyError, fixed, hdsp, script};

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Hdsp,
    /// Streams buffered, timed points, so motion stays smooth and synchronized.
    #[default]
    Hsp,
    Hssp,
}

impl Mode {
    pub const ALL: [Self; 3] = [Self::Hssp, Self::Hdsp, Self::Hsp];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Hdsp => "HDSP",
            Self::Hsp => "HSP",
            Self::Hssp => "HSSP",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct MotionSettings {
    pub axis: AxisId,
    pub range: AxisOutputSettings,
    pub interval: Duration,
}

impl MotionSettings {
    fn validate(self) -> Result<(), HandyError> {
        let range = self.range;
        if !(0.0..=1.0).contains(&range.minimum)
            || !(0.0..=1.0).contains(&range.maximum)
            || range.maximum - range.minimum < 0.01 - f64::EPSILON
            || !(Duration::from_millis(16)..=Duration::from_millis(200)).contains(&self.interval)
        {
            return Err(HandyError::Movement);
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Default)]
pub struct Feedback {
    pub connected: bool,
    pub commands: u64,
    pub error: Option<Arc<str>>,
}

#[derive(Debug)]
pub struct Session {
    task: SourceTask<HandyError>,
    configuration: watch::Sender<MotionSettings>,
    feedback: watch::Receiver<Feedback>,
}

impl Session {
    pub fn start(
        runtime: &Handle,
        api: Api,
        playback: PlaybackClient<io::Error>,
        settings: MotionSettings,
        mode: Mode,
        // Scripts a media source may play next, which HSSP uploads together.
        catalog: CatalogReceiver,
    ) -> Result<Self, HandyError> {
        settings.validate()?;
        let (configuration, updates) = watch::channel(settings);
        let (report, feedback) = watch::channel(Feedback::default());
        let task = SourceTask::spawn_on(runtime, |stop| async move {
            let result = async {
                tokio::select! {
                    biased;
                    () = stop.cancelled() => return Ok(()),
                    checked = api.check_device() => checked?,
                }
                match mode {
                    Mode::Hdsp => hdsp::run(&api, playback, updates, &report, &stop).await,
                    Mode::Hsp => fixed::run(&api, playback, updates, &report, &stop).await,
                    Mode::Hssp => {
                        script::run(&api, playback, updates, catalog, &report, &stop).await
                    }
                }
            }
            .await;
            report.send_modify(|state| {
                state.connected = false;
                state.error = result.as_ref().err().map(|err| Arc::from(err.to_string()));
            });
            result
        });
        Ok(Self {
            task,
            configuration,
            feedback,
        })
    }

    pub fn subscribe(&self) -> watch::Receiver<Feedback> {
        self.feedback.clone()
    }

    pub fn configure(&self, settings: MotionSettings) -> Result<(), HandyError> {
        settings.validate()?;
        self.configuration.send_if_modified(|current| {
            let changed = current.axis != settings.axis
                || current.interval != settings.interval
                || current.range.enabled != settings.range.enabled
                || current.range.minimum != settings.range.minimum
                || current.range.maximum != settings.range.maximum;
            if changed {
                *current = settings;
            }
            changed
        });
        Ok(())
    }

    pub fn stop(&self) {
        self.task.cancel();
    }

    pub async fn shutdown(self) -> Result<(), HandyError> {
        self.task.shutdown().await
    }
}

pub(super) fn cleanup(
    result: Result<(), HandyError>,
    stopped: Result<(), HandyError>,
) -> Result<(), HandyError> {
    match (result, stopped) {
        (Err(run), Err(cleanup)) => Err(HandyError::Cleanup {
            run: Box::new(run),
            cleanup: Box::new(cleanup),
        }),
        (result, cleanup) => result.and(cleanup),
    }
}
