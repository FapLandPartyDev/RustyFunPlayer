//! File output settings, native folder selection and recording controls.

use crate::app::widgets::modal::Modal;
use crate::app::{theme::colors, widgets::choice::choice_items};
use std::{path::PathBuf, sync::Arc};

use gpui::{
    Context, Entity, EntityId, FontWeight, IntoElement, PathPromptOptions, Window, div, prelude::*,
    px, rgb,
};
use gpui_component::{
    Disableable, Icon, Sizable,
    button::{Button, ButtonVariants},
    dialog::DialogEntrance,
    input::{Input, InputState},
    menu::DropdownMenu,
    popover::Popover,
    slider::{SliderEvent, SliderState, SliderValue},
};
use rfp_adapters::outputs::tcode_worker::OutputWorker;
use rfp_core::{axis::AxisId, script::ScriptFormat};
use tokio::runtime::Handle;

use super::{LiveOutput, OutputState, toolbar};
use crate::app::{
    Connection, DesktopPlayback, Player,
    settings::{OutputId, OutputKind, RecordingFormat, RecordingSettings},
    shortcuts::ShortcutInput,
    widgets::range::{self, move_range, range_values},
    widgets::{all_small_caps, motion::Disclosure, timing, toolbar_button},
};
use crate::i18n::tr;

const MIN_INTERVAL: u32 = 3;
const MAX_INTERVAL: u32 = 33;
const REVERSED_INTERVAL: u32 = MIN_INTERVAL + MAX_INTERVAL;

impl RecordingFormat {
    const ALL: [Self; 2] = [Self::Funscript, Self::Csv];

    pub(in crate::app) fn label(self) -> &'static str {
        match self {
            Self::Funscript => "Funscript",
            Self::Csv => "Csv",
        }
    }

    fn encoder(self) -> ScriptFormat {
        match self {
            Self::Funscript => ScriptFormat::Funscript,
            Self::Csv => ScriptFormat::Csv,
        }
    }
}

#[derive(Debug)]
pub(in crate::app) struct RecordingOutput {
    state: Arc<OutputState<RecordingSettings>>,
    pub(in crate::app) live: LiveOutput,
    pub(in crate::app) visible: bool,
    directory: Entity<InputState>,
    interval: Entity<SliderState>,
    ranges: range::Sliders,
    _subscriptions: Vec<gpui::Subscription>,
    _range_subscriptions: Vec<gpui::Subscription>,
}

impl RecordingOutput {
    pub(in crate::app) fn new(
        index: usize,
        settings: RecordingSettings,
        playback: &DesktopPlayback,
        runtime: Handle,
        buttons: ShortcutInput,
        window: &mut Window,
        cx: &mut Context<Player>,
    ) -> Self {
        let directory = cx.new(|cx| {
            InputState::new(window, cx).default_value(settings.directory.to_string_lossy().as_ref())
        });
        let interval = cx.new(|_| {
            SliderState::new()
                .min(MIN_INTERVAL as f32)
                .max(MAX_INTERVAL as f32)
                .step(1.0)
                .default_value(
                    (REVERSED_INTERVAL
                        - settings.fixed.interval_ms.clamp(MIN_INTERVAL, MAX_INTERVAL))
                        as f32,
                )
        });
        let visible = settings.visible;
        let id = OutputId {
            kind: OutputKind::File,
            index,
        };
        let state = OutputState::new(id, settings, playback, runtime, buttons);
        let timing = state.clone();
        let subscriptions = vec![
            cx.subscribe(&interval, move |_, _, event: &SliderEvent, cx| {
                if let SliderEvent::Change(SliderValue::Single(value)) = event {
                    let mut settings = timing.settings();
                    settings.fixed.interval_ms =
                        REVERSED_INTERVAL - (*value as u32).clamp(MIN_INTERVAL, MAX_INTERVAL);
                    timing.set_settings(settings);
                    cx.notify();
                }
            }),
        ];
        let (ranges, range_subscriptions) =
            Self::range_sliders(&state, &playback.axis_ids(), window, cx);
        Self {
            visible,
            state,
            live: LiveOutput::default(),
            directory,
            interval,
            ranges,
            _subscriptions: subscriptions,
            _range_subscriptions: range_subscriptions,
        }
    }

    fn range_sliders(
        state: &Arc<OutputState<RecordingSettings>>,
        axes: &[AxisId],
        window: &mut Window,
        cx: &mut Context<Player>,
    ) -> (range::Sliders, Vec<gpui::Subscription>) {
        let output = state.clone();
        range::sliders(
            axes,
            |axis| state.axis_limits(axis),
            move |_, axis, (lower, upper), cx| {
                let mut settings = output.settings();
                let range = settings.fixed.axes.entry(axis).or_default();
                *range = move_range(*range, lower, upper);
                let accepted = range_values(*range);
                output.set_settings(settings);
                cx.notify();
                Some(accepted)
            },
            window,
            cx,
        )
    }

    /// Rebuilds the range sliders after a live device change.
    pub(in crate::app) fn sync_ranges(
        &mut self,
        axes: &[AxisId],
        window: &mut Window,
        cx: &mut Context<Player>,
    ) {
        if !range::follows(&self.ranges, axes) {
            (self.ranges, self._range_subscriptions) =
                Self::range_sliders(&self.state, axes, window, cx);
        }
    }

    pub(in crate::app) fn settings(&self, expanded: bool) -> RecordingSettings {
        if self.live.removed {
            return RecordingSettings::default();
        }
        let mut settings = self.state.settings();
        settings.visible = self.visible;
        settings.expanded = expanded;
        settings
    }

    fn locked(&self) -> bool {
        self.live.connection != Connection::Disconnected || self.live.worker.is_some()
    }

    fn set_directory(&self, path: PathBuf, window: &mut Window, cx: &mut Context<Player>) {
        if self.locked() {
            return;
        }
        self.directory.update(cx, |field, cx| {
            field.set_value(path.to_string_lossy().as_ref(), window, cx)
        });
        let mut settings = self.state.settings();
        settings.directory = path;
        self.state.set_settings(settings);
        cx.notify();
    }
}

impl Player {
    pub(super) fn add_recording(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = (0..).find(|index| {
            self.recordings
                .get(index)
                .is_none_or(|output| !output.visible && !output.live.connection.busy())
        }) else {
            return;
        };
        if self
            .recordings
            .get(&index)
            .is_none_or(|output| output.live.removed)
        {
            let generation = self
                .recordings
                .get(&index)
                .map_or(0, |output| output.live.generation);
            let mut output = RecordingOutput::new(
                index,
                RecordingSettings::default(),
                &self.playback,
                self.runtime.clone(),
                self.shortcuts.read(cx).input_channel(),
                window,
                cx,
            );
            output.live.generation = generation;
            self.recordings.insert(index, output);
        }
        if let Some(output) = self.recordings.get_mut(&index) {
            output.visible = true;
        }
        self.activate_added_output(
            OutputId {
                kind: OutputKind::File,
                index,
            },
            cx,
        );
        cx.notify();
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    /// Rebuilds the idle recording output `index` from `settings`.
    pub(super) fn replace_recording(
        &mut self,
        index: usize,
        settings: RecordingSettings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut output = RecordingOutput::new(
            index,
            settings,
            &self.playback,
            self.runtime.clone(),
            self.shortcuts.read(cx).input_channel(),
            window,
            cx,
        );
        if let Some(previous) = self.recordings.get_mut(&index) {
            output.live.carry_from(&mut previous.live);
        }
        self.recordings.insert(index, output);
    }

    fn recording_at(&self, id: OutputId, owner: EntityId) -> Option<&RecordingOutput> {
        self.recordings
            .get(&id.index)
            .filter(|output| output.visible && output.directory.entity_id() == owner)
    }

    pub(super) fn toggle_recording(&mut self, id: OutputId, cx: &mut Context<Self>) {
        let Some(file) = self
            .recordings
            .get(&id.index)
            .filter(|output| output.visible)
        else {
            return;
        };
        if file.live.connection.busy() {
            return;
        }
        if file.live.worker.is_some() {
            self.begin_output_disconnect(id, cx);
            return;
        }
        if !self.motion_output_allowed(false, cx) {
            return;
        }
        // A recording started by hand is not one Resume should start again.
        self.forget_stopped_output(id);
        let axes = self.output_axes();
        let Some(file) = self.recordings.get_mut(&id.index) else {
            return;
        };
        let settings = file.state.settings();
        let generation = file.live.begin_connect(false);
        let worker = OutputWorker::start_recording(
            settings.directory,
            settings.format.encoder(),
            axes,
            file.state.clone(),
        );
        self.install_output(id, generation, worker, cx);
    }

    fn choose_recording_directory(
        &self,
        id: OutputId,
        owner: EntityId,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(tr().msg_output_file_set_directory().into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = prompt.await;
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok(Ok(Some(paths))) => {
                    if let Some(output) = this
                        .recording_at(id, owner)
                        .filter(|output| !output.locked())
                        && let Some(path) = paths.into_iter().next()
                    {
                        if path.to_str().is_some() {
                            output.set_directory(path, window, cx);
                        } else {
                            this.errors
                                .report(tr().msg_output_file_directory_not_utf8().into());
                            cx.notify();
                        }
                    }
                }
                Ok(Ok(None)) => {}
                Ok(Err(_)) => this.enter_recording_directory(id, owner, window, cx),
                Err(_) => {}
            });
        })
        .detach();
    }

    fn enter_recording_directory(
        &self,
        id: OutputId,
        owner: EntityId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(output) = self
            .recording_at(id, owner)
            .filter(|output| !output.locked())
        else {
            return;
        };
        // A standalone desktop session may lack a system folder picker.
        let directory = output.state.settings().directory;
        let field =
            cx.new(|cx| InputState::new(window, cx).default_value(directory.to_string_lossy()));
        let player = cx.entity().downgrade();
        window.open_alert_modal(cx, move |dialog, _, _| {
            let field = field.clone();
            let player = player.clone();
            dialog
                .centered()
                .width(px(440.0))
                .entrance(DialogEntrance::None)
                .title(tr().msg_output_file_set_directory())
                .child(
                    Input::new(&field)
                        .w_full()
                        .aria_label(tr().msg_output_file_folder_path()),
                )
                .confirm()
                .ok_text(tr().msg_output_file_select_folder())
                .ok_variant(Default::default())
                .on_ok(move |_, window, cx| {
                    let directory = PathBuf::from(field.read(cx).value().as_str());
                    if !directory.is_absolute() {
                        return false;
                    }
                    let _ = player.update(cx, |player, cx| {
                        if let Some(output) = player.recording_at(id, owner) {
                            output.set_directory(directory, window, cx);
                        }
                    });
                    true
                })
        });
    }

    pub(super) fn recording_controls(
        &self,
        id: OutputId,
        file: &RecordingOutput,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let connected = file.live.connection == Connection::Connected;
        let disclosure = Disclosure::new(
            ("file-disclosure", id.index),
            self.output_expanded,
            window,
            cx,
        );
        div()
            .id(("file-output", id.index))
            .child(toolbar::output_toolbar(
                [toolbar::connect_button("file-connect", connected)
                    .loading(file.live.connection.busy())
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_recording(id, cx)))
                    .into_any_element()],
                self.recording_timing(id, file.directory.entity_id(), cx),
                toolbar_button("file-expand", disclosure.icon(), 24.0)
                    .tooltip(tr().msg_output_file_settings())
                    .on_click(cx.listener(Self::toggle_output_expansion)),
                cx,
            ))
            .children(disclosure.body(|| self.recording_settings_body(id, file, window, cx)))
    }

    fn recording_timing(
        &self,
        id: OutputId,
        owner: EntityId,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let player = cx.entity().downgrade();
        Popover::new("file-update-settings")
            .trigger(toolbar::update_settings_button(
                "file-update-trigger",
                "rfp/timer-cog-outline.svg",
                20.0,
            ))
            .content(move |_, _, cx| {
                let panel = toolbar::update_settings_panel(3.0).text_size(px(12.0));
                let Some(view) = player.upgrade() else {
                    return panel;
                };
                let Some(file) = view.read(cx).recording_at(id, owner) else {
                    return panel;
                };
                let (rate, jitter) = toolbar::worker_rate(&file.live.status);
                let panel = panel.child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .font_features(all_small_caps())
                        .child(tr().msg_output_file_fixed_update()),
                );
                file.state.with_settings(|settings| {
                    panel
                        .children(timing::update_rate(
                            &file.interval,
                            tr().msg_output_update_rate_accessible(OutputKind::File.display_name()),
                            rgb(colors::BLUE_GREY_400).into(),
                            settings.fixed.interval_ms,
                            (rate, jitter),
                        ))
                        .children(timing::fixed_options(
                            cx,
                            timing::FixedOptions::File,
                            &settings.fixed,
                            move |set, enabled, cx| {
                                view.update(cx, |this, cx| {
                                    let Some(file) = this.recording_at(id, owner) else {
                                        return;
                                    };
                                    let mut settings = file.state.settings();
                                    set(&mut settings.fixed, enabled);
                                    file.state.set_settings(settings);
                                    cx.notify();
                                });
                            },
                        ))
                })
            })
    }

    fn recording_settings_body(
        &self,
        id: OutputId,
        file: &RecordingOutput,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let inline_ranges = !crate::app::ui::Interface::modern(cx);
        let owner = file.directory.entity_id();
        let (format, has_directory) = file.state.with_settings(|settings| {
            (settings.format, !settings.directory.as_os_str().is_empty())
        });
        let locked = file.locked();
        let player = cx.entity().downgrade();
        div()
            .p(px(20.0))
            .flex()
            .flex_col()
            .gap(px(5.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(crate::app::widgets::field_label(
                        tr().msg_output_file_format_label(),
                        cx,
                    ))
                    .child(
                        Button::new("file-format")
                            .ghost()
                            .w(px(150.0))
                            .small()
                            .justify_between()
                            .label(format.label())
                            .icon(Icon::default().path("rfp/chevron-down.svg"))
                            .accessibility_label(tr().msg_output_file_format())
                            .disabled(locked)
                            .dropdown_menu(move |menu, _, _| {
                                let player = player.clone();
                                choice_items(
                                    menu,
                                    RecordingFormat::ALL.map(|format| (format, format.label())),
                                    |&choice| choice == format,
                                    move |format, _, cx| {
                                        let _ = player.update(cx, |this, cx| {
                                            let Some(file) = this
                                                .recording_at(id, owner)
                                                .filter(|file| !file.locked())
                                            else {
                                                return;
                                            };
                                            let mut settings = file.state.settings();
                                            settings.format = format;
                                            file.state.set_settings(settings);
                                            cx.notify();
                                        });
                                    },
                                )
                            }),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .mb(px(15.0))
                    .child(crate::app::widgets::field_label(
                        tr().msg_output_file_directory_label(),
                        cx,
                    ))
                    .child(
                        div().flex_1().min_w_0().child(
                            Input::new(&file.directory)
                                .small()
                                .readonly(true)
                                .disabled(locked)
                                .aria_label(tr().msg_output_file_directory()),
                        ),
                    )
                    .when(has_directory, |row| {
                        row.child(
                            toolbar_button(
                                "file-clear-directory",
                                Icon::default().path("rfp/close.svg"),
                                14.0,
                            )
                            .size(px(20.0))
                            .tooltip(tr().msg_output_file_clear_directory())
                            .disabled(locked)
                            .on_click(cx.listener(
                                move |this, _, window, cx| {
                                    if let Some(file) = this.recording_at(id, owner) {
                                        file.set_directory(PathBuf::new(), window, cx);
                                    }
                                },
                            )),
                        )
                    })
                    .child(
                        toolbar_button(
                            "file-choose-directory",
                            Icon::default().path("rfp/folder.svg"),
                            14.0,
                        )
                        .size(px(20.0))
                        .tooltip(tr().msg_output_file_set_directory())
                        .disabled(locked)
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                this.choose_recording_directory(id, owner, window, cx);
                            },
                        )),
                    ),
            )
            .when(inline_ranges, |panel| {
                let axes = file
                    .state
                    .with_settings(|settings| settings.fixed.axes.clone());
                panel.children(range::axis_grid(
                    &OutputKind::File.display_name(),
                    self.axis_columns(window),
                    &file.ranges,
                    |axis| axes.get(&axis).copied().unwrap_or_default().enabled,
                    locked,
                    move |this, axis, cx| {
                        let Some(file) = this.recording_at(id, owner).filter(|file| !file.locked())
                        else {
                            return;
                        };
                        file.state.toggle_axis(axis);
                        cx.notify();
                    },
                    window,
                    cx,
                ))
            })
    }
}

impl super::OutputDetail for RecordingOutput {
    output_detail_fields!(tcode);

    fn set_visible(&mut self, visible: bool) {
        self.visible = visible;
    }

    fn detail(&self, _: &gpui::App) -> Option<gpui::SharedString> {
        self.state.with_settings(|settings| {
            (!settings.directory.as_os_str().is_empty())
                .then(|| settings.directory.display().to_string().into())
        })
    }

    fn toggle_axis(&mut self, axis: AxisId) -> bool {
        // A running recording keeps its axis columns.
        if self.locked() {
            return false;
        }
        self.state.toggle_axis(axis);
        true
    }
}
