//! Timed shortcut execution: button sequences, scheduled actions and offset ticks.

use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use gpui::{Context, Task};
use rfp_adapters::plugin_host::{ShortcutActionInfo, ShortcutGesture, ShortcutGestureKind};
use tokio::sync::mpsc;

use super::{
    OFFSET_PERIOD, Shortcuts,
    axis_offset::OffsetRepeat,
    binding::{ActionBinding, ShortcutBinding, Trigger},
    click::ClickSequence,
    gesture::InputOwner,
    hold::{HoldMode, HoldSequence},
};
use crate::app::{output::OutputConnectionAction, settings::OutputId};

pub(super) struct ScheduledShortcut {
    pub(super) actions: Vec<ScheduledAction>,
    pub(super) gesture: ShortcutGesture,
    pub(super) scheduled: Arc<AtomicBool>,
}

pub(super) struct ScheduledAction {
    pub(super) binding: ActionBinding,
    pub(super) output: Option<OutputConnectionAction>,
}

impl ScheduledAction {
    pub(super) fn new(
        binding: ActionBinding,
        outputs: &OutputConnections,
        gesture: ShortcutGesture,
    ) -> Self {
        let output = outputs
            .get(&binding.name)
            .filter(|(action, info)| {
                action.accepts(binding.value.as_ref()) && info.accepts(gesture.kind())
            })
            .map(|&(action, _)| action);
        Self { binding, output }
    }
}

pub(super) type OutputConnections = BTreeMap<String, (OutputConnectionAction, ShortcutActionInfo)>;

/// Cache key for text derived from the full action catalog. The native
/// catalog is static; output connections and plugin declarations are
/// identified by revisions, so the comparison is constant time.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct CatalogKey {
    pub(super) kind: ShortcutGestureKind,
    pub(super) outputs: u64,
    pub(super) plugins: u64,
}

pub(super) enum TimerChange {
    Unchanged,
    Cancel,
    Arm(Instant),
}

pub(super) enum ButtonSequence {
    Click {
        state: ClickSequence,
        count: u32,
        interval: Duration,
    },
    Hold {
        state: HoldSequence,
        minimum_ms: u32,
        maximum_ms: i32,
        mode: HoldMode,
    },
}

impl ButtonSequence {
    pub(super) fn for_trigger(trigger: Trigger) -> Option<Self> {
        match trigger {
            Trigger::ButtonClick {
                count,
                maximum_interval_ms,
            } => Some(Self::Click {
                state: ClickSequence::default(),
                count,
                interval: Duration::from_millis(u64::from(maximum_interval_ms)),
            }),
            Trigger::ButtonHold {
                minimum_duration_ms,
                maximum_duration_ms,
                mode,
            } => Some(Self::Hold {
                state: HoldSequence::default(),
                minimum_ms: minimum_duration_ms,
                maximum_ms: maximum_duration_ms,
                mode,
            }),
            _ => None,
        }
    }

    fn reset(&mut self) {
        match self {
            Self::Click { state, .. } => *state = ClickSequence::default(),
            Self::Hold { state, .. } => *state = HoldSequence::default(),
        }
    }

    pub(super) fn is_pressed(&self) -> bool {
        match self {
            Self::Click { state, .. } => state.is_pressed(),
            Self::Hold { state, .. } => state.is_pressed(),
        }
    }

    pub(super) fn deadline(&self) -> Option<Instant> {
        match self {
            Self::Click { state, .. } => state.deadline(),
            Self::Hold { state, .. } => state.deadline(),
        }
    }

    pub(super) fn complete(&mut self, now: Instant) -> bool {
        match self {
            Self::Click { state, count, .. } => state.complete(now, *count),
            Self::Hold { state, .. } => state.complete(now),
        }
    }

    pub(super) fn update(&mut self, pressed: bool, time: Instant) -> (TimerChange, bool) {
        match self {
            Self::Click {
                state, interval, ..
            } => (state.update(pressed, time, *interval), false),
            Self::Hold {
                state,
                minimum_ms,
                maximum_ms,
                mode,
            } => {
                let result = state.update(pressed, time, *minimum_ms, *maximum_ms, *mode);
                (result.timer, result.invoke)
            }
        }
    }
}

pub(super) struct PendingButton {
    pub(super) sequence: ButtonSequence,
    pub(super) timer: Option<Task<()>>,
    generations: BTreeMap<OutputId, u64>,
    pub(super) press_owner: Option<InputOwner>,
}

impl PendingButton {
    pub(super) fn new(sequence: ButtonSequence) -> Self {
        Self {
            sequence,
            timer: None,
            generations: Default::default(),
            press_owner: None,
        }
    }

    pub(super) fn observe_source(&mut self, owner: InputOwner) {
        let (id, generation) = match owner {
            InputOwner::Output(id, generation) => (id, generation),
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            InputOwner::Keyboard
            | InputOwner::WaylandGlobal
            | InputOwner::Mouse
            | InputOwner::Gamepad(_) => return,
        };
        if !self.sequence.is_pressed() && self.sequence.deadline().is_none() {
            self.generations.clear();
        }
        if self
            .generations
            .insert(id, generation)
            .is_some_and(|last| last != generation)
        {
            self.sequence.reset();
            self.timer = None;
            self.press_owner = None;
            self.generations.clear();
            self.generations.insert(id, generation);
        }
    }
}

impl Drop for ScheduledShortcut {
    fn drop(&mut self) {
        self.scheduled.store(false, Ordering::Relaxed);
    }
}

pub(super) fn schedule(
    dispatch: &mpsc::UnboundedSender<ScheduledShortcut>,
    output_connections: &OutputConnections,
    shortcut: &ShortcutBinding,
    gesture: ShortcutGesture,
) -> Result<(), String> {
    let mut actions = shortcut
        .actions
        .iter()
        .filter(|action| action.enabled)
        .peekable();
    if actions.peek().is_some() && !shortcut.scheduled.swap(true, Ordering::Relaxed) {
        dispatch
            .send(ScheduledShortcut {
                actions: actions
                    .map(|binding| {
                        ScheduledAction::new(binding.clone(), output_connections, gesture)
                    })
                    .collect(),
                gesture,
                scheduled: shortcut.scheduled.clone(),
            })
            .map_err(|_| crate::i18n::tr().msg_shortcut_runner_stopped())?;
    }
    Ok(())
}

pub(super) fn update_offset(
    offsets: &mut BTreeMap<usize, OffsetRepeat>,
    index: usize,
    amount: f64,
    owner: InputOwner,
    cx: &mut Context<Shortcuts>,
) {
    if amount == 0.0 {
        offsets.remove(&index);
        return;
    }
    if let Some(repeat) = offsets.get_mut(&index) {
        repeat.amount = amount;
        repeat.owner = owner;
        return;
    }

    let executor = cx.background_executor().clone();
    let task = cx.spawn(async move |this, cx| {
        let mut next = Instant::now() + OFFSET_PERIOD;
        loop {
            executor
                .timer(next.saturating_duration_since(Instant::now()))
                .await;
            if !this
                .update(cx, |state, _| state.tick_offset(index))
                .unwrap_or(false)
            {
                break;
            }
            next += OFFSET_PERIOD;
            let now = Instant::now();
            if next < now {
                next = now + OFFSET_PERIOD;
            }
        }
    });
    offsets.insert(
        index,
        OffsetRepeat {
            amount,
            owner,
            _task: task,
        },
    );
}
