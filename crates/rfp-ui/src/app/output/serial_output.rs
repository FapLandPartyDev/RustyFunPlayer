//! The native Serial output: its worker state, port discovery, connection
//! lifecycle and panel.

use super::*;

mod controls;

impl PolledOutputState for OutputState<SerialSettings> {
    fn additional_duration_ms(&self) -> f64 {
        self.settings
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .additional_polled_duration_ms
    }

    fn use_cubic_moves(&self) -> bool {
        self.settings
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .cubic_moves
    }
}

pub(super) const SERIAL_INTERVAL_MIN: u32 = 3;
pub(super) const SERIAL_INTERVAL_MAX: u32 = 33;
pub(super) const SERIAL_INTERVAL_SUM: u32 = SERIAL_INTERVAL_MIN + SERIAL_INTERVAL_MAX;

#[derive(Debug)]
pub(in crate::app) struct SerialOutput {
    pub(super) state: Arc<OutputState<SerialSettings>>,
    pub(in crate::app) live: LiveOutput,
    pub(in crate::app) visible: bool,
    pub(super) port: Entity<InputState>,
    pub(super) baud: Entity<InputState>,
    pub(super) line: SerialLineInputs,
    interval: Entity<SliderState>,
    additional_elapsed: Entity<InputState>,
    polled_duration: Entity<InputState>,
    ranges: range::Sliders,
    ports: Arc<[serial_discovery::Port]>,
    refreshing: Option<serial_discovery::Refresh>,
    _subscriptions: Vec<gpui::Subscription>,
    _range_subscriptions: Vec<gpui::Subscription>,
}

impl OutputDetail for SerialOutput {
    output_detail_fields!(tcode);

    fn set_visible(&mut self, visible: bool) {
        self.visible = visible;
        if !visible {
            self.cancel_refresh();
        }
    }

    fn toggle_axis(&mut self, axis: AxisId) -> bool {
        self.state.toggle_axis(axis);
        true
    }

    fn detail(&self, _: &App) -> Option<SharedString> {
        self.state.with_settings(|settings| {
            settings
                .device_id
                .as_deref()
                .filter(|id| !id.is_empty())
                .map(SharedString::new)
                .or_else(|| {
                    let path = settings.path.display().to_string();
                    (!path.is_empty()).then(|| path.into())
                })
        })
    }
}

impl SerialOutput {
    pub(in crate::app) fn new(
        index: usize,
        settings: SerialSettings,
        playback: &DesktopPlayback,
        runtime: Handle,
        buttons: ShortcutInput,
        window: &mut Window,
        cx: &mut Context<Player>,
    ) -> Self {
        let port = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(
                    settings
                        .device_id
                        .as_deref()
                        .unwrap_or(&settings.path.to_string_lossy()),
                )
                .placeholder(if super::super::ui::Interface::modern(cx) {
                    tr().msg_output_serial_choose_port()
                } else {
                    tr().msg_output_serial_port_placeholder()
                })
        });
        let baud =
            cx.new(|cx| InputState::new(window, cx).default_value(settings.baud_rate.to_string()));
        let interval = cx.new(|_| {
            SliderState::new()
                .min(SERIAL_INTERVAL_MIN as f32)
                .max(SERIAL_INTERVAL_MAX as f32)
                .step(1.0)
                .default_value(
                    (SERIAL_INTERVAL_SUM
                        - settings
                            .fixed
                            .interval_ms
                            .clamp(SERIAL_INTERVAL_MIN, SERIAL_INTERVAL_MAX))
                        as f32,
                )
        });
        let additional_elapsed = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(settings.fixed.additional_elapsed_ms.to_string())
        });
        let polled_duration = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(settings.additional_polled_duration_ms.to_string())
        });
        let instance = port.entity_id();
        let mut subscriptions = vec![
            subscribe_duration(
                &additional_elapsed,
                window,
                cx,
                move |player| {
                    player
                        .serial_instance(index, instance)
                        .map(|output| output.state.as_ref())
                },
                |settings| &mut settings.fixed.additional_elapsed_ms,
            ),
            subscribe_duration(
                &polled_duration,
                window,
                cx,
                move |player| {
                    player
                        .serial_instance(index, instance)
                        .map(|output| output.state.as_ref())
                },
                |settings| &mut settings.additional_polled_duration_ms,
            ),
        ];
        let line = SerialLineInputs::new(
            settings.line,
            (index, instance),
            window,
            cx,
            &mut subscriptions,
        );
        subscriptions.push(
            cx.subscribe(&interval, move |player, _, event: &SliderEvent, cx| {
                if let SliderEvent::Change(SliderValue::Single(value)) = event {
                    player.update_serial_settings(index, instance, cx, |settings| {
                        settings.fixed.interval_ms = SERIAL_INTERVAL_SUM
                            - (*value as u32).clamp(SERIAL_INTERVAL_MIN, SERIAL_INTERVAL_MAX);
                    });
                }
            }),
        );
        for input in [&port, &baud] {
            let subscription = cx.subscribe_in(input, window, move |this, _, event, _, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
                if matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. })
                    && let Some(output) = this.serial_instance(index, instance)
                {
                    if let Err(error) = output.apply_inputs(cx) {
                        this.errors.report(error.to_string().into());
                    }
                    cx.notify();
                }
            });
            subscriptions.push(subscription);
        }
        let visible = settings.visible;
        let state = OutputState::new(
            OutputId::serial(index),
            settings,
            playback,
            runtime,
            buttons,
        );
        state.watch_device(cx);
        let (ranges, range_subscriptions) =
            Self::range_sliders(index, instance, &state, &playback.axis_ids(), window, cx);
        Self {
            state,
            live: LiveOutput::default(),
            visible,
            port,
            baud,
            line,
            interval,
            additional_elapsed,
            polled_duration,
            ranges,
            ports: Arc::default(),
            refreshing: None,
            _subscriptions: subscriptions,
            _range_subscriptions: range_subscriptions,
        }
    }

    fn range_sliders(
        index: usize,
        instance: gpui::EntityId,
        state: &OutputState<SerialSettings>,
        axes: &[AxisId],
        window: &mut Window,
        cx: &mut Context<Player>,
    ) -> (range::Sliders, Vec<gpui::Subscription>) {
        range::sliders(
            axes,
            |axis| state.axis_limits(axis),
            move |player, axis, range, cx| {
                player.set_serial_range(index, instance, axis, range, cx)
            },
            window,
            cx,
        )
    }

    /// Rebuilds the range sliders after a live device change.
    pub(in crate::app) fn sync_ranges(
        &mut self,
        index: usize,
        axes: &[AxisId],
        window: &mut Window,
        cx: &mut Context<Player>,
    ) {
        if !range::follows(&self.ranges, axes) {
            (self.ranges, self._range_subscriptions) =
                Self::range_sliders(index, self.port.entity_id(), &self.state, axes, window, cx);
        }
    }

    fn read_inputs(&self, cx: &App) -> io::Result<SerialSettings> {
        let mut settings = self.state.settings();
        settings.visible = self.visible;
        let port = self.port.read(cx).value();
        if settings.device_id.as_deref() == Some(port.as_str()) {
            settings.path.clear();
        } else {
            settings.device_id = None;
            settings.path = PathBuf::from(port.as_str());
        }
        settings.baud_rate = self
            .baud
            .read(cx)
            .value()
            .parse()
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        if !settings.fixed.offload_elapsed_time {
            settings
                .fixed
                .set_additional_elapsed(self.additional_elapsed.read(cx).value().as_str())?;
        }
        settings.validate()?;
        Ok(settings)
    }

    pub(in crate::app) fn cancel_refresh(&mut self) {
        if self.refreshing.take().is_some() && self.live.connection == Connection::Connecting {
            self.live.disconnected();
        }
    }

    fn can_change_port(&self) -> bool {
        self.refreshing.is_none()
            && self.live.connection == Connection::Disconnected
            && self.live.worker.is_none()
    }

    fn apply_inputs(&self, cx: &App) -> io::Result<()> {
        self.state.set_settings(self.read_inputs(cx)?);
        Ok(())
    }
    pub(in crate::app) fn settings(&self, expanded: bool, cx: &App) -> SerialSettings {
        if self.live.removed {
            return SerialSettings::default();
        }
        let mut settings = self
            .read_inputs(cx)
            .unwrap_or_else(|_| self.state.settings());
        settings.visible = self.visible;
        settings.expanded = expanded;
        settings
    }
}

impl Player {
    pub(super) fn serial_instance(
        &self,
        index: usize,
        token: gpui::EntityId,
    ) -> Option<&SerialOutput> {
        self.serial
            .get(&index)
            .filter(|output| output.visible && output.port.entity_id() == token)
    }

    fn serial_instance_mut(
        &mut self,
        index: usize,
        token: gpui::EntityId,
    ) -> Option<&mut SerialOutput> {
        self.serial
            .get_mut(&index)
            .filter(|output| output.visible && output.port.entity_id() == token)
    }

    /// Adds a serial output and returns its index.
    pub(super) fn add_serial(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<usize> {
        // Hidden disconnected entries are available for reuse. A retiring
        // entry keeps its index until the worker has released the port.
        let index = (0..).find(|index| {
            self.serial
                .get(index)
                .is_none_or(|output| !output.visible && !output.live.connection.busy())
        })?;
        if self
            .serial
            .get(&index)
            .is_none_or(|output| output.live.removed)
        {
            let generation = self
                .serial
                .get(&index)
                .map_or(0, |output| output.live.generation);
            let mut output = SerialOutput::new(
                index,
                SerialSettings::default(),
                &self.playback,
                self.runtime.clone(),
                self.shortcuts.read(cx).input_channel(),
                window,
                cx,
            );
            output.live.generation = generation;
            self.serial.insert(index, output);
        }
        if let Some(output) = self.serial.get_mut(&index) {
            output.visible = true;
        }
        self.activate_added_output(OutputId::serial(index), cx);
        self.refresh_ports(index, cx);
        cx.notify();
        Some(index)
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    /// Rebuilds the idle serial output `index` from `settings`.
    pub(super) fn replace_serial(
        &mut self,
        index: usize,
        settings: SerialSettings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut output = SerialOutput::new(
            index,
            settings,
            &self.playback,
            self.runtime.clone(),
            self.shortcuts.read(cx).input_channel(),
            window,
            cx,
        );
        if let Some(previous) = self.serial.get_mut(&index) {
            output.live.carry_from(&mut previous.live);
        }
        self.serial.insert(index, output);
        self.refresh_ports(index, cx);
    }

    /// The listed serial output set to the device `device_id`.
    fn serial_output_for(&self, device_id: &str) -> Option<usize> {
        self.serial
            .iter()
            .filter(|(_, output)| output.visible && !output.live.removed)
            .find(|(_, output)| {
                output.state.with_settings(|settings| {
                    settings.device_id.as_deref() == Some(device_id)
                        || (!settings.path.as_os_str().is_empty()
                            && settings.path == std::path::Path::new(device_id))
                })
            })
            .map(|(index, _)| *index)
    }

    /// How the serial output set to the device `device_id` is connected, if
    /// one is.
    pub(in crate::app) fn serial_device_connection(&self, device_id: &str) -> Option<Connection> {
        let index = self.serial_output_for(device_id)?;
        Some(self.serial.get(&index)?.live.connection)
    }

    /// Whether the serial output set to the device `device_id` connects it
    /// by itself.
    pub(in crate::app) fn serial_device_auto_connects(&self, device_id: &str) -> bool {
        self.serial_output_for(device_id).is_some_and(|index| {
            self.serial
                .get(&index)
                .is_some_and(|output| output.state.with_settings(|settings| settings.auto_connect))
                && !self.auto_connect_suspended(OutputId::serial(index))
        })
    }

    /// Connects the device `device_id` in its serial output, adding one set
    /// to it when none is.
    pub(in crate::app) fn connect_serial_device(
        &mut self,
        device_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let index = match self.serial_output_for(device_id) {
            Some(index) => index,
            None => {
                let Some(index) = self.add_serial(window, cx) else {
                    return;
                };
                self.set_serial_device_id(index, device_id, window, cx);
                index
            }
        };
        let Some(output) = self.serial.get(&index) else {
            return;
        };
        if output.live.connection != Connection::Disconnected {
            return;
        }
        let token = output.port.entity_id();
        self.connect_serial(index, token, false, cx);
    }

    pub(in crate::app) fn refresh_ports(&mut self, index: usize, cx: &mut Context<Self>) {
        self.refresh_serial_ports(index, None, cx);
    }

    pub(super) fn set_serial_device_id(
        &mut self,
        index: usize,
        device_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(output) = self.serial.get_mut(&index) else {
            return;
        };
        let mut settings = output.state.settings();
        let selected = (!device_id.is_empty()).then_some(device_id);
        if settings.device_id.as_deref() == selected
            && settings.path.as_os_str().is_empty()
            && output.port.read(cx).value().as_str() == device_id
        {
            return;
        }

        // Replace the destination even when this device is absent or another input is invalid.
        // An open worker owns its original port until it disconnects.
        settings.device_id = selected.map(str::to_owned);
        settings.path.clear();
        output.state.set_settings(settings);
        output.cancel_refresh();
        output.port.update(cx, |input, cx| {
            input.set_value(device_id, window, cx);
        });
        cx.notify();
    }

    fn refresh_serial_ports(
        &mut self,
        index: usize,
        connect: Option<(String, bool)>,
        cx: &mut Context<Self>,
    ) {
        let Some(output) = self.serial.get_mut(&index) else {
            return;
        };
        if !output.visible || !output.can_change_port() {
            return;
        }
        let Some(discovery) = self.serial_discovery.as_mut() else {
            return;
        };
        let (refresh, completed) = discovery.refresh();
        let operation = refresh.id;
        output.refreshing = Some(refresh);
        let pending = connect.map(|(device_id, automatic)| {
            output.live.automatic_open = automatic;
            output.state.clear_halt();
            (output.live.begin_connect(automatic), device_id, automatic)
        });
        cx.spawn(async move |this, cx| {
            let result = completed
                .await
                .map_err(io::Error::other)
                .and_then(|ports| ports);
            let _ = this.update(cx, |this, cx| {
                let Some(output) = this.serial.get_mut(&index) else {
                    return;
                };
                if output
                    .refreshing
                    .as_ref()
                    .is_none_or(|active| active.id != operation)
                {
                    return;
                }
                output.refreshing = None;
                let path = match result {
                    Ok(ports) => {
                        let path = pending
                            .as_ref()
                            .filter(|(generation, device_id, _)| {
                                output.live.generation == *generation
                                    && output.port.read(cx).value().as_str() == device_id
                            })
                            .and_then(|(_, device_id, _)| {
                                serial_discovery::find_device(&ports, device_id)
                            })
                            .map(|port| PathBuf::from(&port.path));
                        output.ports = ports.into();
                        path
                    }
                    Err(error) => {
                        if !pending.as_ref().is_some_and(|(_, _, automatic)| *automatic) {
                            this.errors.report(error.to_string().into());
                        }
                        None
                    }
                };
                if let Some((generation, _, automatic)) = pending {
                    if let Some(path) = path
                        && this.motion_output_allowed(automatic, cx)
                    {
                        this.start_serial_worker(index, generation, path, cx);
                    } else if let Some(output) = this.serial.get_mut(&index) {
                        output.live.disconnected();
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn toggle_serial(&mut self, index: usize, token: gpui::EntityId, cx: &mut Context<Self>) {
        let Some(output) = self.serial_instance(index, token) else {
            return;
        };
        if output.live.connection.busy() {
            return;
        }
        if output.live.worker.is_some() {
            self.begin_output_disconnect(OutputId::serial(index), cx);
            return;
        }
        self.connect_serial(index, token, false, cx);
    }

    pub(super) fn scan_serial_outputs(&mut self, cx: &mut Context<Self>) {
        let eligible: Vec<_> = self
            .serial
            .iter()
            .filter(|(index, output)| {
                output.visible
                    && output.can_change_port()
                    && output.state.with_settings(|settings| settings.auto_connect)
                    && !self.auto_connect_suspended(OutputId::serial(**index))
            })
            .map(|(&index, output)| (index, output.port.entity_id()))
            .collect();
        for (index, token) in eligible {
            self.connect_serial(index, token, true, cx);
        }
    }

    pub(super) fn connect_serial(
        &mut self,
        index: usize,
        token: gpui::EntityId,
        automatic: bool,
        cx: &mut Context<Self>,
    ) {
        if !self
            .serial_instance(index, token)
            .is_some_and(SerialOutput::can_change_port)
            || !self.motion_output_allowed(automatic, cx)
        {
            return;
        }
        if !automatic {
            self.forget_stopped_output(OutputId::serial(index));
        }
        let Some(output) = self.serial_instance(index, token) else {
            return;
        };
        let configured = output.read_inputs(cx).and_then(|settings| {
            if settings.device_id.is_none() && settings.path.as_os_str().is_empty() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    tr().msg_output_serial_select_port(),
                ));
            }
            Ok(settings)
        });
        let settings = match configured {
            Ok(configured) => configured,
            Err(error) => {
                if !automatic {
                    self.errors.report(error.to_string().into());
                    cx.notify();
                }
                return;
            }
        };
        let Some(output) = self.serial_instance_mut(index, token) else {
            return;
        };
        let device_id = settings.device_id.clone();
        let path = settings.path.clone();
        output.state.set_settings(settings);
        if let Some(device_id) = device_id {
            self.refresh_serial_ports(index, Some((device_id, automatic)), cx);
            return;
        }
        output.state.clear_halt();
        let generation = output.live.begin_connect(automatic);
        output.live.automatic_open = automatic;
        self.start_serial_worker(index, generation, path, cx);
    }

    fn start_serial_worker(
        &mut self,
        index: usize,
        generation: u64,
        path: PathBuf,
        cx: &mut Context<Self>,
    ) {
        let Some(output) = self
            .serial
            .get(&index)
            .filter(|output| output.live.generation == generation)
        else {
            return;
        };
        let settings = output.state.settings();
        let mut serial = serial::SerialSettings::new(path);
        serial.baud_rate = settings.baud_rate;
        settings.line.apply(&mut serial, settings.preserve_pins);
        // A periodic scan must not reopen a dialog the user dismissed.
        serial.access_prompt = if output.live.automatic_open {
            serial::AccessPrompt::UnlessDeclined
        } else {
            serial::AccessPrompt::Always
        };
        output
            .state
            .input_generation
            .store(generation, Ordering::Relaxed);
        output.state.reset_device();
        let state = output.state.clone();
        let encoder = match self.output_encoder() {
            Ok(encoder) => encoder,
            Err(error) => {
                self.install_output(OutputId::serial(index), generation, Err(error), cx);
                return;
            }
        };
        let axes = self.output_axes();
        let worker = match settings.update_mode {
            TCodeUpdateMode::Fixed => OutputWorker::start(serial, axes, encoder, state),
            TCodeUpdateMode::Polled => OutputWorker::start_polled_serial(
                serial,
                axes,
                encoder,
                state,
                self.playback.client().subscribe_polled(),
            ),
        };
        self.install_output(OutputId::serial(index), generation, worker, cx);
    }

    pub(super) fn update_serial_settings(
        &self,
        index: usize,
        token: gpui::EntityId,
        cx: &mut Context<Self>,
        update: impl FnOnce(&mut SerialSettings),
    ) {
        if let Some(output) = self.serial_instance(index, token) {
            let mut settings = output.state.settings();
            update(&mut settings);
            output.state.set_settings(settings);
            cx.notify();
        }
    }

    fn set_serial_range(
        &self,
        index: usize,
        instance: gpui::EntityId,
        axis: AxisId,
        (lower, upper): (f32, f32),
        cx: &mut Context<Self>,
    ) -> Option<(f32, f32)> {
        let output = self.serial_instance(index, instance)?;
        let mut settings = output.state.settings();
        let range = settings.fixed.axes.entry(axis).or_default();
        if range.enabled {
            *range = range::move_range(*range, lower, upper);
        }
        let accepted = range::range_values(*range);
        output.state.set_settings(settings);
        cx.notify();
        Some(accepted)
    }

    fn serial_update_settings(
        &self,
        index: usize,
        token: gpui::EntityId,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let view = cx.entity().downgrade();
        Popover::new(("serial-update-settings", index))
            .anchor(gpui::Anchor::TopRight)
            .trigger(toolbar::update_settings_button(
                "serial-update-trigger",
                "rfp/timer-cog-outline.svg",
                20.0,
            ))
            .content(move |_, _, cx| {
                let panel = toolbar::update_settings_panel(6.0);
                let Some(view) = view.upgrade() else {
                    return panel;
                };
                let Some(output) = view.read(cx).serial_instance(index, token) else {
                    return panel;
                };
                let settings = output.state.settings();
                let mode = settings.update_mode;
                let (average, jitter) = toolbar::worker_rate(&output.live.status);
                let error = toolbar::worker_polled_error(&output.live.status);
                let owner = view.downgrade();
                let cubic_owner = owner.clone();
                let stop_owner = owner.clone();
                let has_flow_control = settings.line.handshake != crate::app::settings::SerialHandshake::None;
                let timing_owner = owner.clone();
                let offload = settings.fixed.offload_elapsed_time;
                panel
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(tr().msg_output_update_type())
                            .child(
                                timing::update_mode(
                                    Button::new("serial-update-mode"),
                                    mode,
                                    output.live.connection != Connection::Disconnected,
                                    move |choice, cx| {
                                        let _ = owner.update(cx, |player, cx| {
                                            if let Some(serial) = player.serial_instance(index, token)
                                                && serial.live.connection == Connection::Disconnected
                                            {
                                                let mut settings = serial.state.settings();
                                                settings.update_mode = choice;
                                                serial.state.set_settings(settings);
                                                cx.notify();
                                            }
                                        });
                                    },
                                ),
                            ),
                    )
                    .child(toolbar::update_settings_rule(Palette::get(cx).tone(colors::RULE, 0x484848)))
                    .when(mode == TCodeUpdateMode::Fixed, |panel| {
                        let palette = Palette::get(cx);
                        panel
                            .children(timing::update_rate(
                                &output.interval,
                                tr().msg_output_update_rate_accessible(OutputKind::Serial.display_name()),
                                palette.mid,
                                settings.fixed.interval_ms,
                                (average, jitter),
                            ))
                            .children(timing::fixed_options(
                                cx, timing::FixedOptions::Serial, &settings.fixed,
                                move |set, enabled, cx| {
                                    let _ = timing_owner.update(cx, |player, cx| {
                                        player.update_serial_settings(index, token, cx, |settings| {
                                            set(&mut settings.fixed, enabled);
                                        });
                                    });
                                },
                            ))
                            .child(additional_elapsed_input(cx, &output.additional_elapsed, offload))
                    })
                    .when(mode == TCodeUpdateMode::Polled, |panel| {
                        panel
                            .child(timing::polled_duration(&output.polled_duration))
                            .child(
                                div().flex().items_center().child(tr().msg_output_polled_error_label()).child(
                                    div()
                                        .w(px(80.0))
                                        .text_right()
                                        .child(tr().msg_unit_milliseconds(tr().number(error, 2))),
                                ),
                            )
                            .child(
                                Checkbox::new("serial-cubic-moves")
                                    .label(tr().msg_output_serial_cubic_moves())
                                    .checked(settings.cubic_moves && !has_flow_control)
                                    .disabled(has_flow_control || output.live.connection != Connection::Disconnected)
                                    .tooltip(tr().msg_output_serial_cubic_moves_tooltip())
                                    .on_click(move |checked, _, cx| {
                                        let _ = cubic_owner.update(cx, |player, cx| {
                                            if player.serial_instance(index, token)
                                                .is_some_and(|output| output.live.connection == Connection::Disconnected
                                                    && output.state.settings().line.handshake == crate::app::settings::SerialHandshake::None)
                                            {
                                                player.update_serial_settings(index, token, cx, |settings| {
                                                    settings.cubic_moves = *checked;
                                                });
                                            }
                                        });
                                    }),
                            )
                    })
                    .child(
                        Checkbox::new("serial-stop-on-pause")
                            .label(tr().msg_output_stop_on_pause())
                            .checked(settings.stop_on_pause)
                            .tooltip(tr().msg_output_stop_on_pause_tooltip())
                            .on_click(move |checked, _, cx| {
                                let _ = stop_owner.update(cx, |player, cx| {
                                    player.update_serial_settings(index, token, cx, |settings| {
                                        settings.stop_on_pause = *checked;
                                    });
                                });
                            }),
                    )
            })
    }
}
