//! Playback state machines, independent of clocks, rendering and I/O.

mod cadence;
mod engine;
mod media_loop;
mod noise;
pub mod providers;
mod settings;
mod state;
mod sync;
mod transition;
mod values;

pub use cadence::{ACTIVE_SLEEP_MS, CadenceError, CadenceEvent, IDLE_SLEEP_MS, UpdateCadence};
pub use engine::{
    Axis, AxisControl, BypassTarget, Engine, EngineError, MarkerKind, MarkerSeek, MediaSeekError,
    MotionProviders, PolledMove, PolledSegment, PositionUpdate, ScriptChange, ScriptChangeError,
    ScriptLinkChange,
};
pub use media_loop::MediaLoop;
pub use noise::{NoiseError, OpenSimplex};
pub use settings::{AxisSettings, LimitPoint, SmartLimitMode, SyncSettings};
pub use state::{
    AFTER_SCRIPT_INDEX, AxisEvent, AxisState, BEFORE_SCRIPT_INDEX, EventKind, INVALID_INDEX,
};
pub use sync::{SyncFilter, SyncReason, sync_progress};
pub use transition::Transition;
pub use values::AxisValues;

// Match the original .NET sentinel, including its NaN sign bit.
const UNDEFINED: f64 = f64::from_bits(0xfff8_0000_0000_0000);
