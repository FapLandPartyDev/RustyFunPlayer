//! Shared fixed-target output state read by the output workers.

use std::{
    io,
    sync::{
        Arc, Mutex, RwLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

use gpui::{Context, Entity, Window};
use gpui_component::slider::SliderState;
use rfp_adapters::{
    outputs::{
        tcode_device::{DeviceInfo, DeviceRequest},
        tcode_worker::{FixedOutputState, OutputPacing, OutputWorkerState},
    },
    playback::{PlaybackAction, PlaybackClient},
};
use rfp_core::{
    axis::AxisId, number::culture::NumberSymbols, output::FixedOutputSettings,
    tcode::input::Gesture,
};
use tokio::{runtime::Handle, sync::watch};

use super::range_shortcut;
use crate::app::{
    DesktopPlayback, Player,
    settings::{
        FixedTargetSettings, NetworkSettings, OutputAxis, OutputId, RecordingSettings,
        SerialSettings,
    },
    shortcuts::ShortcutInput,
    widgets::range,
};
use crate::i18n::tr;

pub(super) trait TargetSettings: Clone + Send + Sync + 'static {
    fn fixed(&self) -> &FixedTargetSettings;
    fn fixed_mut(&mut self) -> &mut FixedTargetSettings;
    fn auto_connect_mut(&mut self) -> &mut bool;
    /// Send `DSTOP` when playback pauses.
    fn stop_on_pause(&self) -> bool {
        false
    }
}

impl TargetSettings for SerialSettings {
    fn fixed(&self) -> &FixedTargetSettings {
        &self.fixed
    }
    fn fixed_mut(&mut self) -> &mut FixedTargetSettings {
        &mut self.fixed
    }

    fn auto_connect_mut(&mut self) -> &mut bool {
        &mut self.auto_connect
    }

    fn stop_on_pause(&self) -> bool {
        self.stop_on_pause
    }
}

impl TargetSettings for NetworkSettings {
    fn fixed(&self) -> &FixedTargetSettings {
        &self.fixed
    }
    fn fixed_mut(&mut self) -> &mut FixedTargetSettings {
        &mut self.fixed
    }

    fn auto_connect_mut(&mut self) -> &mut bool {
        &mut self.auto_connect
    }

    fn stop_on_pause(&self) -> bool {
        self.stop_on_pause
    }
}

impl TargetSettings for RecordingSettings {
    fn fixed(&self) -> &FixedTargetSettings {
        &self.fixed
    }

    fn fixed_mut(&mut self) -> &mut FixedTargetSettings {
        &mut self.fixed
    }

    fn auto_connect_mut(&mut self) -> &mut bool {
        &mut self.auto_connect
    }
}

#[derive(Debug)]
pub(super) struct OutputState<S> {
    id: OutputId,
    playback: PlaybackClient<io::Error>,
    runtime: Handle,
    pub(super) settings: RwLock<S>,
    symbols: Arc<NumberSymbols>,
    pub(super) input: watch::Sender<Option<String>>,
    buttons: ShortcutInput,
    pub(super) input_generation: AtomicU64,
    /// What the connected device last reported about itself.
    pub(super) device: watch::Sender<DeviceInfo>,
    device_request: Mutex<Option<DeviceRequest>>,
    /// Whether closing the output must stop the device, because the user
    /// stopped everything.
    halt: AtomicBool,
}

impl<S: TargetSettings> OutputState<S> {
    pub(super) fn new(
        id: impl Into<OutputId>,
        settings: S,
        playback: &DesktopPlayback,
        runtime: Handle,
        buttons: ShortcutInput,
    ) -> Arc<Self> {
        let (input, _) = watch::channel(None);
        Arc::new(Self {
            id: id.into(),
            playback: playback.client(),
            runtime,
            settings: RwLock::new(settings),
            symbols: Arc::new(NumberSymbols::default()),
            input,
            buttons,
            input_generation: AtomicU64::new(0),
            device: watch::channel(DeviceInfo::default()).0,
            device_request: Mutex::default(),
            halt: AtomicBool::new(false),
        })
    }

    /// Send `request` once the output is connected; a newer one replaces it.
    pub(super) fn request_device(&self, request: DeviceRequest) {
        *self
            .device_request
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = Some(request);
    }

    /// Stop the device as the output closes, whether or not it stops on
    /// pause.
    pub(super) fn halt_on_close(&self) {
        self.halt.store(true, Ordering::Relaxed);
    }

    /// Forget a halt Stop all asked for. A connection attempt does this as
    /// it begins, so a Stop all that arrives while it connects still stops
    /// the device.
    pub(super) fn clear_halt(&self) {
        self.halt.store(false, Ordering::Relaxed);
    }

    /// Forget the previous device and any request meant for it, since a
    /// reconnect may reach a different device.
    pub(super) fn reset_device(&self) {
        self.device.send_replace(DeviceInfo::default());
        self.device_request
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take();
    }

    /// Redraw whenever the device reports new information.
    pub(super) fn watch_device(&self, cx: &mut Context<Player>) {
        let mut device = self.device.subscribe();
        cx.spawn(async move |this, cx| {
            while device.changed().await.is_ok() {
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    pub(super) fn settings(&self) -> S {
        self.with_settings(S::clone)
    }

    /// Reads the settings without cloning them, for render paths. `read`
    /// runs under the lock and must not call back into this output.
    pub(super) fn with_settings<R>(&self, read: impl FnOnce(&S) -> R) -> R {
        read(&self.settings.read().unwrap_or_else(|e| e.into_inner()))
    }
    pub(super) fn set_settings(&self, settings: S) {
        *self.settings.write().unwrap_or_else(|e| e.into_inner()) = settings;
    }

    pub(super) fn axis_limits(&self, axis: AxisId) -> OutputAxis {
        self.with_settings(|settings| {
            settings
                .fixed()
                .axes
                .get(&axis)
                .copied()
                .unwrap_or_default()
        })
    }

    pub(super) fn toggle_axis(&self, axis: AxisId) {
        let mut settings = self
            .settings
            .write()
            .unwrap_or_else(|error| error.into_inner());
        let axis = settings.fixed_mut().axes.entry(axis).or_default();
        axis.enabled = !axis.enabled;
    }

    pub(super) fn set_range(
        &self,
        axis: AxisId,
        adjustment: range_shortcut::RangeAdjustment,
        sliders: &[(AxisId, Entity<SliderState>)],
        window: &mut Window,
        cx: &mut Context<Player>,
    ) {
        let Some((_, slider)) = sliders.iter().find(|(target, _)| *target == axis) else {
            return;
        };
        let pair = {
            let mut settings = self
                .settings
                .write()
                .unwrap_or_else(|error| error.into_inner());
            let axes = &mut settings.fixed_mut().axes;
            let Some(range) = adjustment.apply(axes.get(&axis).copied().unwrap_or_default()) else {
                return;
            };
            axes.insert(axis, range);
            range::range_values(range)
        };
        slider.update(cx, |slider, cx| slider.set_value(pair, window, cx));
    }

    pub(super) fn set_auto_connect(&self, enabled: Option<bool>) {
        let mut settings = self
            .settings
            .write()
            .unwrap_or_else(|error| error.into_inner());
        let current = settings.auto_connect_mut();
        *current = enabled.unwrap_or(!*current);
    }
}

impl<S: TargetSettings> FixedOutputState for OutputState<S> {
    type Error = io::Error;
    fn value(&self, axis: AxisId) -> io::Result<f64> {
        if let rfp_adapters::playback::PlaybackStatus::Running = self.playback.status() {
            self.playback.axis_value(axis).ok_or_else(|| {
                io::Error::other(tr().msg_output_unknown_playback_axis(axis.to_string()))
            })
        } else {
            Err(io::Error::other(tr().msg_output_playback_stopped()))
        }
    }
    fn range(&self, axis: AxisId) -> (f64, f64) {
        let settings = self.settings.read().unwrap_or_else(|e| e.into_inner());
        let axis = settings
            .fixed()
            .axes
            .get(&axis)
            .copied()
            .unwrap_or_default();
        (axis.minimum, axis.maximum)
    }
    fn enabled(&self, axis: AxisId) -> bool {
        self.settings
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .fixed()
            .axes
            .get(&axis)
            .is_none_or(|a| a.enabled)
    }
    fn publish(&self, gesture: Gesture<'_>) -> io::Result<()> {
        // The watch channel only displays the latest value. Shortcuts also
        // receive every parsed edge and the axis delta in stream order.
        self.buttons.publish(
            self.id,
            self.input_generation.load(Ordering::Relaxed),
            gesture,
        );
        self.input.send_replace(Some(match gesture {
            Gesture::Button {
                name,
                pressed: true,
            } => tr().msg_output_input_pressed(name),
            Gesture::Button {
                name,
                pressed: false,
            } => tr().msg_output_input_released(name),
            Gesture::Axis { name, value, .. } => {
                tr().msg_output_input_axis(name, tr().number(value, 3))
            }
        }));
        Ok(())
    }
    fn parse_input_integer(&self, text: &str) -> io::Result<i32> {
        text.parse()
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
    }
    fn update_settings(&self) -> FixedOutputSettings {
        let settings = self.settings.read().unwrap_or_else(|e| e.into_inner());
        FixedOutputSettings {
            offload_elapsed_time: settings.fixed().offload_elapsed_time,
            send_dirty_values_only: settings.fixed().dirty_only,
            additional_elapsed_ms: settings.fixed().additional_elapsed_ms,
        }
    }
    fn output_symbols(&self) -> Arc<NumberSymbols> {
        self.symbols.clone()
    }
    fn playing(&self) -> bool {
        self.playback.clock().playing
    }
    fn stop_on_pause(&self) -> bool {
        self.with_settings(S::stop_on_pause)
    }
    fn halted(&self) -> bool {
        self.halt.load(Ordering::Relaxed)
    }
    fn homing(&self, axis: AxisId) -> Option<f64> {
        self.playback.axis_homing(axis)
    }
    fn take_device_request(&self) -> Option<DeviceRequest> {
        self.device_request
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take()
    }
    fn publish_device(&self, info: &DeviceInfo) {
        self.device.send_replace(info.clone());
    }
}

impl<S: TargetSettings> OutputWorkerState for OutputState<S> {
    fn synchronize(&self) -> io::Result<()> {
        let completion = self
            .playback
            .queue(PlaybackAction::Sync { axes: None })
            .map_err(io::Error::other)?;
        self.runtime
            .block_on(completion.wait())
            .map_err(io::Error::other)
    }
    fn pacing(&self) -> OutputPacing {
        let settings = self.settings.read().unwrap_or_else(|e| e.into_inner());
        OutputPacing {
            interval: Duration::from_millis(settings.fixed().interval_ms.into()),
            precise: settings.fixed().precise,
        }
    }
}
