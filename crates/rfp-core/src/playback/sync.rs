//! Synchronization triggers are named at the event or setting that requests them.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum SyncReason {
    ScriptStart,
    ScriptEnd,
    ScriptResourceChanged,
    ScriptReload,
    MediaResourceChanged,
    MediaPlay,
    MediaPause,
    MediaSeek,
    InitialMediaPosition,
    AutoHomeEnd,
    ProviderGapStart,
    ProviderGapEnd,
    ProviderCycle,
    GlobalOffset,
    ScriptOffset,
    ScriptScale,
    InvertScript,
    SmartLimitInput,
    AutoHomeEnabled,
    AutoHomeTarget,
}

impl SyncReason {
    pub const ALL: [Self; 20] = [
        Self::ScriptStart,
        Self::ScriptEnd,
        Self::ScriptResourceChanged,
        Self::ScriptReload,
        Self::MediaResourceChanged,
        Self::MediaPlay,
        Self::MediaPause,
        Self::MediaSeek,
        Self::InitialMediaPosition,
        Self::AutoHomeEnd,
        Self::ProviderGapStart,
        Self::ProviderGapEnd,
        Self::ProviderCycle,
        Self::GlobalOffset,
        Self::ScriptOffset,
        Self::ScriptScale,
        Self::InvertScript,
        Self::SmartLimitInput,
        Self::AutoHomeEnabled,
        Self::AutoHomeTarget,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::ScriptStart => "Axis::Event::Script::Start",
            Self::ScriptEnd => "Axis::Event::Script::End",
            Self::ScriptResourceChanged => "Axis::Event::Script::ResourceChanged",
            Self::ScriptReload => "Axis::Event::Script::Reload",
            Self::MediaResourceChanged => "Media::Event::ResourceChanged",
            Self::MediaPlay => "Media::Event::Play",
            Self::MediaPause => "Media::Event::Pause",
            Self::MediaSeek => "Media::Event::Seek",
            Self::InitialMediaPosition => "Media::Event::PositionInitialized",
            Self::AutoHomeEnd => "Axis::Event::AutoHome::End",
            Self::ProviderGapStart => "Axis::Event::MotionProvider::GapStart",
            Self::ProviderGapEnd => "Axis::Event::MotionProvider::GapEnd",
            Self::ProviderCycle => "Axis::Event::MotionProvider::Cycle",
            Self::GlobalOffset => "Media::Setting::Offset",
            Self::ScriptOffset => "Axis::Setting::Script::Offset",
            Self::ScriptScale => "Axis::Setting::Script::Scale",
            Self::InvertScript => "Axis::Setting::Script::Invert",
            Self::SmartLimitInput => "Axis::Setting::SmartLimit::Input",
            Self::AutoHomeEnabled => "Axis::Setting::AutoHome::Enabled",
            Self::AutoHomeTarget => "Axis::Setting::AutoHome::Target",
        }
    }

    /// Reasons a scene source such as EDI does not synchronize for: events of
    /// the media and its scripts, which start a scene join or nothing, and
    /// the end of auto-home, which a scene join follows.
    pub(super) fn skipped_by_scenes(self) -> bool {
        matches!(
            self,
            Self::ScriptStart
                | Self::ScriptEnd
                | Self::ScriptResourceChanged
                | Self::ScriptReload
                | Self::MediaResourceChanged
                | Self::MediaPlay
                | Self::MediaPause
                | Self::MediaSeek
                | Self::InitialMediaPosition
                | Self::AutoHomeEnd
        )
    }

    /// Reasons after which a scene source joins the script from the current
    /// value, as EDI starts each scene where the device is.
    pub(super) fn joins_scene(self) -> bool {
        matches!(
            self,
            Self::ScriptResourceChanged
                | Self::ScriptReload
                | Self::MediaPlay
                | Self::MediaSeek
                | Self::InitialMediaPosition
        )
    }

    fn mask(self) -> u32 {
        1 << self as u8
    }
}

/// Compile saved names once so the motion loop can check a reason directly.
#[derive(Clone, Copy, Debug, Default)]
pub struct SyncFilter(u32);

impl SyncFilter {
    pub fn from_ignored<'a>(names: impl IntoIterator<Item = &'a str>) -> Self {
        let ignored = names.into_iter().fold(0, |ignored, name| {
            SyncReason::ALL
                .into_iter()
                .find(|reason| reason.name() == name)
                .map_or(ignored, |reason| ignored | reason.mask())
        });
        Self(ignored)
    }

    pub fn allows(self, reason: SyncReason) -> bool {
        self.0 & reason.mask() == 0
    }
}

pub fn sync_progress(remaining: f64, duration: f64) -> f64 {
    2_f64
        .powf(-10.0 * (remaining / duration).clamp(0.0, 1.0))
        .clamp(0.0, 1.0)
}
