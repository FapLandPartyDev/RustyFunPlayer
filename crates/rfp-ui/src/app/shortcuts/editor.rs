use crate::app::{theme::colors, widgets::choice::choice_items};
use crate::logging::LogLevel;
use gpui::{
    App, Bounds, ClipboardItem, Context, DragMoveEvent, Entity, FocusHandle, FontWeight,
    IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, Pixels, Render, SharedString,
    StyleRefinement, WeakEntity, Window, WindowBounds, WindowKind, WindowOptions, div, prelude::*,
    px, rgb, size,
};
use gpui_base::{Checkbox, CheckboxState};
use gpui_component::{
    Disableable, Icon, IconName, Root, Sizable,
    button::{Button, ButtonVariants},
    input::{
        Input, InputContentType, InputEvent, InputState, MaskPattern, NumberInput,
        NumberInputEvent, StepAction,
    },
    menu::{DropdownMenu, PopupMenuItem},
    text::TextView,
    tooltip::Tooltip,
};
use rfp_adapters::{playback::LoopEndpoint, plugin_host::NumericActionSetting};
use rfp_core::playback::providers::CurveParameters;
use std::{cell::RefCell, rc::Rc};

use super::{
    ActionBinding, ActionValue, AxisChoiceValue, AxisCurvePoints, AxisFlagValue, AxisLimitPoints,
    AxisNumberValue, AxisTextValue, CAPTURE_TIME, CapturedGesture, CatalogKey, DriveMode, HoldMode,
    InputKind, OffsetMode, OutputCommand, ShortcutBinding, Shortcuts, ThresholdMode, Trigger,
    choices::{self, ChoiceSetting},
    descriptor,
    input_editor::InputEditor,
    native, shortcut_key_label,
};
use crate::app::{
    Player,
    device_catalog::Devices,
    device_editor::DeviceEditor,
    errors::ErrorDisplay,
    motion::{CurvePlot, render_curve},
    output::{RangeField, RangeOperation, RangeShortcut},
    settings::AppOrientation,
    theme::{Palette, ThemeEditor, foreground},
    widgets::{
        all_small_caps, help_badge, material_checkbox, motion::Disclosure, toggle_switch,
        toolbar_button,
    },
};
use crate::i18n::{L10n, tr};

mod actions;
mod capture;
mod compact;
mod configure;
mod funlink;
mod general;
mod timing;
mod trigger;
use timing::TimingField;

use configure::{ActionEditor, format_value};
use general::{DiagnosticLogging, log_level_label, material_card};

fn redact_shortcut_keys(actions: &mut [ActionBinding]) {
    for action in actions {
        if shortcut_key_label(&action.name).is_some() {
            action.value = None;
        }
    }
}

pub(in crate::app) fn settings_button(
    shortcuts: Entity<Shortcuts>,
    devices: Entity<Devices>,
    player: WeakEntity<Player>,
) -> impl IntoElement {
    toolbar_button(
        "settings",
        Icon::default()
            .path("rfp/cog.svg")
            .text_color(rgb(colors::BLUE_GREY_100)),
        24.0,
    )
    .w(px(40.0))
    .h(px(32.0))
    .accessibility_label(tr().msg_common_settings())
    .tooltip(tr().msg_common_settings())
    .on_click(move |_, window, cx| {
        open_settings(
            shortcuts.clone(),
            devices.clone(),
            player.clone(),
            window,
            cx,
        );
    })
}

/// The title bar of the settings window where the platform draws one.
#[cfg(target_os = "macos")]
fn title_bar(cx: &App) -> gpui::TitlebarOptions {
    // The settings header shares its row with the traffic lights.
    gpui::TitlebarOptions {
        title: Some(tr().msg_common_settings().into()),
        appears_transparent: true,
        traffic_light_position: Some(crate::app::macos::traffic_lights(
            crate::app::ui::Interface::modern(cx),
        )),
    }
}

/// The title bar of the settings window where the platform draws one.
#[cfg(not(target_os = "macos"))]
fn title_bar(_: &App) -> gpui::TitlebarOptions {
    gpui::TitlebarOptions {
        title: Some(tr().msg_common_settings().into()),
        ..Default::default()
    }
}

/// Opens the settings window, or activates it when it is already open.
pub(in crate::app) fn open_settings(
    shortcuts: Entity<Shortcuts>,
    devices: Entity<Devices>,
    player: WeakEntity<Player>,
    window: &mut Window,
    cx: &mut App,
) {
    if let Some(existing) = shortcuts.read(cx).editor {
        let _ = existing.update(cx, |_, window, _| window.activate_window());
        return;
    }
    let state = shortcuts.clone();
    let devices = devices.clone();
    let player = player.clone();
    let wayland = crate::app::window_resize::is_wayland(window);
    // AppKit, like Wayland, draws the dialog's title bar only when asked to.
    let titled = wayland || cfg!(target_os = "macos");
    #[cfg(target_os = "linux")]
    let parent = crate::app::x11::window_id(window);
    let display = window.display(cx).or_else(|| cx.primary_display());
    // The modern frame adds a navigation drawer beside the page.
    let mut panel = if crate::app::ui::Interface::modern(cx) {
        size(px(860.0), px(640.0))
    } else {
        size(px(590.0), px(496.0))
    };
    if let Some(display) = &display {
        let available = display.visible_bounds().size;
        // Leave room for the window manager's frame on short displays.
        panel.width = panel.width.min(available.width);
        panel.height = panel.height.min((available.height - px(32.0)).max(px(1.0)));
    }
    let bounds = Bounds::centered(display.map(|display| display.id()), panel, cx);
    match cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            // AppKit attaches a dialog as a sheet, which blocks the main
            // window and quitting; Settings stays open beside the player.
            kind: if cfg!(target_os = "macos") {
                WindowKind::Normal
            } else {
                WindowKind::Dialog
            },
            app_id: wayland.then(|| crate::APP_ID.into()),
            titlebar: titled.then(|| title_bar(cx)),
            is_resizable: true,
            is_minimizable: false,
            ..WindowOptions::default()
        },
        move |window, cx| {
            let outer = crate::app::window_resize::outer_size(window, panel);
            if outer != panel {
                window.resize(outer);
            }
            // Keep the dialog associated with the actual opener even when
            // the window manager has not reported the focus change yet.
            #[cfg(target_os = "linux")]
            if let (Some(dialog), Some(parent)) = (crate::app::x11::window_id(window), parent)
                && let Err(error) = crate::app::x11::set_transient_parent(dialog, parent)
            {
                eprintln!("Cannot associate Settings with its main window: {error}");
            }
            if !titled {
                window.set_window_title(&tr().msg_common_settings());
            }
            let editor = cx.new(|cx| ShortcutEditor::new(state, devices, player, window, cx));
            cx.new(|cx| Root::new(editor, window, cx))
        },
    ) {
        Ok(window) => shortcuts.update(cx, |state, cx| {
            log::info!(target: crate::logging::UI, "Settings opened");
            state.editor = Some(window);
            state.editor_changed();
            cx.notify();
        }),
        Err(error) => eprintln!("Cannot open Settings: {error}"),
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::app) enum SettingsPage {
    General,
    Interface,
    Device,
    Theme,
    Input,
    Shortcut,
    Funlink,
    Doctor,
    WhatsNew,
}

impl SettingsPage {
    /// Pages in navigation order. Both settings frames list these.
    pub(in crate::app) const ALL: [Self; 9] = [
        Self::General,
        Self::Interface,
        Self::Device,
        Self::Theme,
        Self::Input,
        Self::Shortcut,
        Self::Funlink,
        Self::Doctor,
        Self::WhatsNew,
    ];

    pub(in crate::app) fn label(self) -> String {
        let tr = tr();
        match self {
            Self::General => tr.msg_settings_page_general(),
            Self::Interface => tr.msg_settings_page_interface(),
            Self::Device => tr.msg_settings_page_device(),
            Self::Theme => tr.msg_settings_page_theme(),
            Self::Input => tr.msg_settings_page_input(),
            Self::Shortcut => tr.msg_settings_page_shortcut(),
            Self::Funlink => tr.msg_settings_page_funlink(),
            Self::Doctor => tr.msg_settings_page_doctor(),
            Self::WhatsNew => tr.msg_settings_page_whats_new(),
        }
    }
}

// Reserve room in the compact dialog for the filter, the assignment controls
// and the shortcut list even when either action list is fully expanded.
const ACTION_LIST_SPACE: Pixels = px(104.0);
const MIN_ACTION_LIST_HEIGHT: Pixels = px(24.0);
const ACTION_DIVIDER_HEIGHT: Pixels = px(6.0);
// Keep room for a usable axis table and shortcut editor when the page scrolls.
const MIN_DEVICE_PAGE_HEIGHT: Pixels = px(380.0);
const MIN_SHORTCUT_PAGE_HEIGHT: Pixels = px(425.0);

struct ActionDividerDrag;

impl Render for ActionDividerDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

struct ShortcutEditor {
    shortcuts: Entity<Shortcuts>,
    player: WeakEntity<Player>,
    page: SettingsPage,
    focus: FocusHandle,
    orientation_focus: FocusHandle,
    language_focus: FocusHandle,
    regional_format_focus: FocusHandle,
    error_display_focus: FocusHandle,
    update_channel_focus: FocusHandle,
    log_level_focus: FocusHandle,
    device: Entity<DeviceEditor>,
    theme: Entity<ThemeEditor>,
    interface: Entity<crate::app::ui::InterfaceEditor>,
    input: Entity<InputEditor>,
    compatibility: Entity<crate::app::ui::compatibility::CompatibilityPanel>,
    filter: Entity<InputState>,
    binding_name: Entity<InputState>,
    axis_percentage: Entity<InputState>,
    timing_fields: [Entity<InputState>; TimingField::ALL.len()],
    /// The addresses Funlink also asks on the local network.
    funlink_lan_hosts: Entity<InputState>,
    selected_gesture: Option<CapturedGesture>,
    selected_trigger: Option<Trigger>,
    selected: Option<usize>,
    expanded: bool,
    show_settings: bool,
    assigned_height: Pixels,
    action_divider_focus: FocusHandle,
    /// Assignable actions and their filter text. Capture refreshes the editor
    /// ten times per second, so rebuild only when the catalog changes.
    catalog: RefCell<Option<(CatalogKey, Rc<ActionCatalog>)>>,
}

/// The available actions for one gesture kind and the plugin actions that
/// assigned actions resolve against, rebuilt only when their inputs change.
struct ActionCatalog {
    entries: Vec<CatalogEntry>,
    plugin_actions:
        std::collections::BTreeMap<String, rfp_adapters::plugin_host::ShortcutActionInfo>,
}

struct CatalogEntry {
    name: SharedString,
    lowercase: String,
    default: Option<f64>,
}

impl ShortcutEditor {
    fn new(
        shortcuts: Entity<Shortcuts>,
        devices: Entity<Devices>,
        player: WeakEntity<Player>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        #[cfg(target_os = "linux")]
        if let Some(mouse) = &shortcuts.read(cx).focused_mouse {
            mouse.observe_activation(window, cx);
        }
        let device = cx.new(|cx| DeviceEditor::new(devices, window, cx));
        let theme = cx.new(ThemeEditor::new);
        let interface =
            cx.new(|cx| crate::app::ui::InterfaceEditor::new(player.clone(), window, cx));
        let input = cx.new(|cx| InputEditor::new(shortcuts.clone(), window, cx));
        let compatibility = cx.new(|_| {
            crate::app::ui::compatibility::CompatibilityPanel::new(player.clone(), window)
        });
        let filter = cx
            .new(|cx| InputState::new(window, cx).placeholder(tr().msg_shortcut_filter_actions()));
        let binding_name = cx.new(|cx| InputState::new(window, cx));
        let axis_percentage = cx.new(|cx| InputState::new(window, cx));
        let timing_fields = TimingField::ALL.map(|field| field.bind(window, cx));
        let funlink_lan_hosts = Self::bind_funlink_lan_hosts(&player, window, cx);
        let mut observed = axis_percentage.read(cx).value();
        cx.observe(&axis_percentage, move |editor, field, cx| {
            let value = field.read(cx).value();
            if value == observed {
                return;
            }
            observed = value.clone();
            let Some(selected) = editor.selected else {
                return;
            };
            editor.shortcuts.update(cx, |shortcuts, cx| {
                if let Some(binding) = shortcuts.settings.buttons.get_mut(selected)
                    && let Some(configured) = binding.trigger.axis_percentage_mut()
                    && value != (*configured * 100.0).to_string()
                    && let Ok(percent) = value.trim().parse::<f64>()
                    && (0.0..=100.0).contains(&percent)
                {
                    *configured = percent / 100.0;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.subscribe_in(
            &axis_percentage,
            window,
            |editor, field, event: &NumberInputEvent, window, cx| {
                let Some(selected) = editor.selected else {
                    return;
                };
                let Some(binding) = editor.shortcuts.read(cx).settings.buttons.get(selected) else {
                    return;
                };
                let Some(configured) = binding.trigger.axis_percentage() else {
                    return;
                };
                let increment = match event {
                    NumberInputEvent::Step(StepAction::Increment) => 1.0,
                    NumberInputEvent::Step(StepAction::Decrement) => -1.0,
                };
                let value = (configured * 100.0 + increment).clamp(0.0, 100.0);
                field.update(cx, |field, cx| {
                    field.set_value(value.to_string(), window, cx)
                });
            },
        )
        .detach();
        cx.subscribe_in(
            &axis_percentage,
            window,
            |editor, field, event: &InputEvent, window, cx| {
                if !matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                    return;
                }
                let Some(selected) = editor.selected else {
                    return;
                };
                let Some(binding) = editor.shortcuts.read(cx).settings.buttons.get(selected) else {
                    return;
                };
                let Some(configured) = binding.trigger.axis_percentage() else {
                    return;
                };
                let value = field.read(cx).value();
                let percent = value
                    .trim()
                    .parse::<f64>()
                    .ok()
                    .filter(|value| value.is_finite())
                    .map_or(configured * 100.0, |value| value.clamp(0.0, 100.0));
                let text = percent.to_string();
                if value != text {
                    field.update(cx, |field, cx| field.set_value(text, window, cx));
                }
            },
        )
        .detach();
        let plugins = shortcuts.read(cx).plugins.clone();
        cx.observe(&plugins, |_, _, cx| cx.notify()).detach();
        cx.observe(&shortcuts, |_, _, cx| cx.notify()).detach();
        // The filter's text changes the action list; its cursor blink does not.
        cx.subscribe(
            &filter,
            |_, _, event: &gpui_component::input::InputEvent, cx| {
                if matches!(event, gpui_component::input::InputEvent::Change) {
                    cx.notify();
                }
            },
        )
        .detach();
        cx.subscribe(
            &binding_name,
            |this, input, event: &gpui_component::input::InputEvent, cx| {
                if matches!(event, gpui_component::input::InputEvent::Change)
                    && let Some(selected) = this.selected
                {
                    let value = input.read(cx).value();
                    this.shortcuts.update(cx, |shortcuts, cx| {
                        shortcuts.settings.buttons[selected].name =
                            (!value.is_empty()).then(|| value.to_string());
                        cx.notify();
                    });
                }
            },
        )
        .detach();
        let id = window.window_handle().window_id();
        let state = shortcuts.downgrade();
        window.on_window_should_close(cx, move |_, cx| {
            let _ = state.update(cx, |shortcuts, cx| shortcuts.close_editor(id, cx));
            true
        });
        cx.on_release(move |this, cx| {
            log::info!(target: crate::logging::UI, "Settings closed");
            this.shortcuts
                .update(cx, |shortcuts, cx| shortcuts.close_editor(id, cx));
        })
        .detach();
        let page = shortcuts.read(cx).page;
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        Self {
            shortcuts,
            player,
            page,
            focus,
            orientation_focus: cx.focus_handle(),
            language_focus: cx.focus_handle(),
            regional_format_focus: cx.focus_handle(),
            error_display_focus: cx.focus_handle(),
            update_channel_focus: cx.focus_handle(),
            log_level_focus: cx.focus_handle(),
            device,
            theme,
            interface,
            input,
            compatibility,
            filter,
            binding_name,
            axis_percentage,
            timing_fields,
            funlink_lan_hosts,
            selected_gesture: None,
            selected_trigger: None,
            selected: None,
            expanded: false,
            show_settings: false,
            assigned_height: ACTION_LIST_SPACE * 0.5,
            action_divider_focus: cx.focus_handle(),
            catalog: RefCell::new(None),
        }
    }

    fn selected_timing_value(&self, field: TimingField, cx: &Context<Self>) -> Option<i32> {
        let binding = self
            .shortcuts
            .read(cx)
            .settings
            .buttons
            .get(self.selected?)?;
        field.value(binding.trigger)
    }

    fn select(&mut self, selected: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.selected = Some(selected);
        let binding = &self.shortcuts.read(cx).settings.buttons[selected];
        let name = binding.name.clone();
        let trigger = binding.trigger;
        let percentage = trigger
            .axis_percentage()
            .map_or_else(String::new, |value| (value * 100.0).to_string());
        self.axis_percentage
            .update(cx, |field, cx| field.set_value(percentage, window, cx));
        for (field, input) in TimingField::ALL.into_iter().zip(&self.timing_fields) {
            let text = field
                .value(trigger)
                .map_or_else(String::new, |number| number.to_string());
            input.update(cx, |input, cx| input.set_value(text, window, cx));
        }
        self.binding_name.update(cx, |input, cx| {
            input.set_value(name.unwrap_or_default(), window, cx);
        });
        cx.notify();
    }

    fn add_shortcut(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((gesture, trigger)) = self.selected_gesture.clone().zip(self.selected_trigger)
        else {
            return;
        };
        let index = self.shortcuts.update(cx, |shortcuts, cx| {
            let index = shortcuts.settings.buttons.len();
            shortcuts.settings.buttons.push(ShortcutBinding {
                input: gesture.name,
                input_kind: gesture.input_kind,
                trigger,
                name: None,
                enabled: true,
                handle_repeating: false,
                actions: Vec::new(),
                scheduled: Default::default(),
                last_press: None,
            });
            cx.notify();
            index
        });
        self.select(index, window, cx);
    }

    fn replace_shortcut(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((selected, (gesture, trigger))) = self
            .selected
            .zip(self.selected_gesture.clone().zip(self.selected_trigger))
        else {
            return;
        };
        self.shortcuts.update(cx, |shortcuts, cx| {
            let Some(existing) = shortcuts.settings.buttons.get_mut(selected) else {
                return;
            };
            existing.input = gesture.name;
            existing.input_kind = gesture.input_kind;
            if std::mem::discriminant(&existing.trigger) != std::mem::discriminant(&trigger) {
                existing.trigger = trigger;
            }
            existing.last_press = None;
            cx.notify();
        });
        self.select(selected, window, cx);
    }

    fn copy_shortcut(&self, cx: &mut Context<Self>) {
        if let Some(binding) = self
            .selected
            .and_then(|index| self.shortcuts.read(cx).settings.buttons.get(index))
        {
            let mut binding = binding.clone();
            redact_shortcut_keys(&mut binding.actions);
            if let Ok(text) = serde_json::to_string_pretty(&binding) {
                cx.write_to_clipboard(ClipboardItem::new_string(text));
            }
        }
    }

    fn paste_shortcut(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let binding = cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .and_then(|text| serde_json::from_str::<ShortcutBinding>(&text).ok())
            .filter(|binding| {
                binding.valid() && binding.actions.iter().all(ActionBinding::valid_clipboard)
            });
        let Some(binding) = binding else {
            self.clipboard_error(tr().msg_shortcut_clipboard_invalid_shortcut(), cx);
            return;
        };
        let index = self.shortcuts.update(cx, |shortcuts, cx| {
            let index = shortcuts.settings.buttons.len();
            shortcuts.settings.buttons.push(binding);
            cx.notify();
            index
        });
        self.select(index, window, cx);
    }

    fn copy_actions(&self, index: usize, cx: &mut Context<Self>) {
        let mut actions = self.shortcuts.read(cx).settings.buttons[index]
            .actions
            .clone();
        redact_shortcut_keys(&mut actions);
        if let Ok(text) = serde_json::to_string_pretty(&actions) {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    fn paste_actions(&self, index: usize, cx: &mut Context<Self>) {
        let actions = cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .and_then(|text| serde_json::from_str::<Vec<ActionBinding>>(&text).ok())
            .filter(|actions| {
                !actions.is_empty() && actions.iter().all(ActionBinding::valid_clipboard)
            });
        let Some(actions) = actions else {
            self.clipboard_error(tr().msg_shortcut_clipboard_invalid_actions(), cx);
            return;
        };
        self.shortcuts.update(cx, |shortcuts, cx| {
            shortcuts.settings.buttons[index].actions.extend(actions);
            cx.notify();
        });
    }

    fn clipboard_error(&self, error: String, cx: &mut Context<Self>) {
        let _ = self.player.update(cx, |player, cx| {
            player.errors.report(error.into());
            cx.notify();
        });
    }

    fn details(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let disclosure = Disclosure::new("shortcut-details-disclosure", self.expanded, window, cx);
        let palette = Palette::get(cx);
        shortcut_card(palette)
            .child(
                div()
                    .flex()
                    .h(px(36.0))
                    .items_center()
                    .child(
                        tab(
                            "shortcut-actions",
                            tr().msg_shortcut_tab_actions(),
                            !self.show_settings,
                            Palette::get(cx),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.show_settings = false;
                            this.expanded = true;
                            cx.notify();
                        })),
                    )
                    .child(
                        tab(
                            "shortcut-settings",
                            tr().msg_common_settings(),
                            self.show_settings,
                            Palette::get(cx),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.show_settings = true;
                            this.expanded = true;
                            cx.notify();
                        })),
                    )
                    .child(div().flex_1())
                    .child(self.shortcut_tools(cx))
                    .child(
                        toolbar_button("shortcut-details", disclosure.icon(), 19.0)
                            .tooltip(tr().msg_shortcut_details())
                            .accessibility_label(tr().msg_shortcut_details())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.expanded = !this.expanded;
                                cx.notify();
                            })),
                    ),
            )
            .when_some(self.selected, |card, index| {
                card.children(disclosure.body(|| {
                    if self.show_settings {
                        div()
                            .p(px(10.0))
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0))
                                    .h(px(35.0))
                                    .text_size(px(12.0))
                                    .child(tr().msg_settings_row_label(tr().msg_shortcut_name()))
                                    .child(
                                        div().flex_1().child(
                                            Input::new(&self.binding_name)
                                                .small()
                                                .appearance(false)
                                                .cleanable(true)
                                                .px_0()
                                                .border_b_1()
                                                .rounded(px(0.0))
                                                .border_color(palette.tone(0xababab, 0x858585))
                                                .aria_label(tr().msg_shortcut_name()),
                                        ),
                                    ),
                            )
                            .child(self.trigger_settings(index, cx))
                            .into_any_element()
                    } else {
                        self.action_panel(index, cx).into_any_element()
                    }
                }))
            })
    }
}

impl ShortcutEditor {
    fn select_page(&mut self, page: SettingsPage, cx: &mut Context<Self>) {
        if page != self.page {
            self.page = page;
            self.shortcuts.update(cx, |state, _| state.page = page);
            log::info!(target: crate::logging::UI, "Settings opened {page:?} tab");
            // Permissions may have changed while another page was open.
            if page == SettingsPage::Doctor {
                self.compatibility.update(cx, |panel, cx| panel.refresh(cx));
            }
            cx.notify();
        }
    }
}

impl Render for ShortcutEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = Palette::get(cx);
        // The header height follows the interface style, which can change
        // while Settings is open.
        #[cfg(target_os = "macos")]
        window.set_traffic_light_position(crate::app::macos::traffic_lights(
            crate::app::ui::Interface::modern(cx),
        ));
        let root = div();
        #[cfg(target_os = "linux")]
        let root = root.children(
            self.shortcuts
                .read(cx)
                .focused_mouse
                .as_ref()
                .map(|mouse| mouse.listeners()),
        );
        if crate::app::ui::Interface::modern(cx) {
            self.page = crate::app::ui::settings::page(self.page);
            let body = self.page_body(window, cx).into_any_element();
            let select = cx.entity().downgrade();
            let close = self.shortcuts.clone();
            return root
                .id("settings-view")
                .track_focus(&self.focus)
                .tab_stop(false)
                .size_full()
                .child(crate::app::ui::settings::frame(
                    self.page,
                    body,
                    cx.has_global::<crate::ManagedSettings>(),
                    move |page, _, cx| {
                        let _ = select.update(cx, |this, cx| this.select_page(page, cx));
                    },
                    move |window, cx| {
                        let id = window.window_handle().window_id();
                        close.update(cx, |state, cx| state.close_editor(id, cx));
                        window.remove_window();
                    },
                    cx,
                ))
                .into_any_element();
        }
        root.id("settings-view")
            .track_focus(&self.focus)
            .tab_stop(false)
            .size_full()
            .flex()
            .flex_col()
            .text_size(px(13.0))
            .bg(palette.dialog())
            .child(crate::app::window_header(
                px(34.0),
                palette.mid,
                div()
                    .flex()
                    .flex_1()
                    .h(px(34.0))
                    .flex_shrink_0()
                    .items_center()
                    .justify_between()
                    .pl(px(if cfg!(target_os = "macos") { 0.0 } else { 10.0 }))
                    .pr(px(10.0))
                    .bg(palette.mid)
                    .text_color(foreground(palette.mid))
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .font_features(all_small_caps())
                            .child(tr().msg_common_settings()),
                    )
                    .when(cx.has_global::<crate::ManagedSettings>(), |header| {
                        header.child(
                            div()
                                .flex()
                                .min_w_0()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    Icon::new(IconName::TriangleAlert)
                                        .size(px(16.0))
                                        .text_color(palette.tone(0xffd300, 0xffd74a)),
                                )
                                .child(div().truncate().child(tr().msg_settings_managed_notice())),
                        )
                    })
                    // macOS closes the window with its own red button.
                    .when(!cfg!(target_os = "macos"), |header| {
                        header.child(
                            toolbar_button(
                                "close-settings",
                                Icon::default().path("rfp/close.svg"),
                                19.0,
                            )
                            .size(px(24.0))
                            .flex_shrink_0()
                            .tooltip(tr().msg_common_close())
                            .accessibility_label(tr().msg_settings_close())
                            .on_click(cx.listener(
                                |this, _, window, cx| {
                                    let id = window.window_handle().window_id();
                                    this.shortcuts
                                        .update(cx, |state, cx| state.close_editor(id, cx));
                                    window.remove_window();
                                },
                            )),
                        )
                    }),
            ))
            .child(
                div()
                    .flex()
                    .h(px(37.0))
                    .flex_shrink_0()
                    .bg(palette.tone(0xf2f2f2, 0x424242))
                    .shadow_sm()
                    .children(
                        SettingsPage::ALL
                            .map(|page| (page.label(), Some(page)))
                            .into_iter()
                            .enumerate()
                            .map(|(index, (label, page))| {
                                tab(
                                    ("settings-tab", index),
                                    label,
                                    page == Some(self.page),
                                    palette,
                                )
                                .flex_1()
                                .min_w_0()
                                .when(page == Some(SettingsPage::WhatsNew), |tab| {
                                    tab.min_w(px(78.0))
                                })
                                .max_w(px(100.0))
                                .px_0()
                                .disabled(page.is_none())
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        if let Some(page) = page {
                                            this.select_page(page, cx);
                                        }
                                    },
                                ))
                            }),
                    ),
            )
            .child(
                div()
                    .id(("settings-page", self.page as usize))
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .overflow_scroll()
                    .child(self.page_body(window, cx)),
            )
            .into_any_element()
    }
}

impl ShortcutEditor {
    fn page_body(&self, window: &mut Window, cx: &mut Context<Self>) -> gpui::Div {
        let modern = crate::app::ui::Interface::modern(cx);
        let body = div()
            .min_w(if modern { px(0.0) } else { px(500.0) })
            .w_full()
            .flex()
            .flex_col()
            .p(px(20.0))
            .gap(px(10.0));
        match self.page {
            SettingsPage::General => {
                let wayland = crate::app::window_resize::is_wayland(window);
                let body = form_page(body, cx)
                    .flex_shrink_0()
                    .gap(px(0.0))
                    .when(modern, |body| {
                        body.child(settings_section(tr().msg_language_section(), cx))
                    })
                    .child(self.language_control(cx))
                    .child(self.regional_format_control(cx))
                    .when(modern, |body| {
                        body.child(settings_section(tr().msg_settings_section_window(), cx))
                    })
                    .child(self.stacking_control(wayland, cx))
                    .child(self.integration_range_control(cx))
                    .child(self.resize_control(wayland, cx))
                    .child(self.background_fps_control(cx))
                    .child(self.location_control(wayland, cx))
                    .child(self.orientation_control(cx))
                    .child(self.error_display_control(cx))
                    .when(modern, |body| {
                        body.child(settings_section(
                            tr().msg_settings_section_diagnostics(),
                            cx,
                        ))
                    })
                    .child(self.log_level_control(cx))
                    .child(self.diagnostic_control(cx, DiagnosticLogging::Ui))
                    .child(self.diagnostic_control(cx, DiagnosticLogging::Json))
                    .when(crate::app::updates::available(), |body| {
                        body.when(modern, |body| {
                            body.child(settings_section(tr().msg_settings_section_updates(), cx))
                        })
                        .child(self.update_check_control(cx))
                        .child(self.update_channel_control(cx))
                    });
                #[cfg(any(target_os = "linux", target_os = "macos"))]
                let body = body
                    .when(modern, |body| {
                        body.child(settings_section(
                            tr().msg_settings_section_connections(),
                            cx,
                        ))
                    })
                    .pb(px(2.0))
                    .child(self.mcp_control(cx));
                body
            }
            SettingsPage::Funlink => form_page(body, cx)
                .flex_shrink_0()
                .gap(px(0.0))
                .child(self.funlink_controls(cx)),
            SettingsPage::Doctor => material_card(body, cx)
                .flex_shrink_0()
                .child(self.compatibility.clone()),
            SettingsPage::WhatsNew => {
                let notes = match tr().language() {
                    L10n::En => include_str!("../../../../../CHANGELOG.md"),
                    L10n::ZhHans => include_str!("../../../../../docs/CHANGELOG.zh-Hans.md"),
                };
                body.flex_shrink_0()
                    .child(TextView::markdown("release-notes", notes))
            }
            SettingsPage::Device => material_card(body, cx)
                .flex_1()
                .min_w(if modern { px(0.0) } else { px(560.0) })
                .min_h(MIN_DEVICE_PAGE_HEIGHT)
                .child(self.device.clone()),
            SettingsPage::Interface => body.flex_shrink_0().child(self.interface.clone()),
            SettingsPage::Theme => body.flex_1().min_h_0().child(self.theme.clone()),
            SettingsPage::Input => material_card(body, cx)
                .flex_shrink_0()
                .when(!modern, |body| body.max_w(px(500.0)))
                .child(self.input.clone()),
            SettingsPage::Shortcut => material_card(body, cx)
                .flex_1()
                .min_h(MIN_SHORTCUT_PAGE_HEIGHT)
                .pt(px(19.0))
                .child(self.capture_controls(cx))
                .child(self.entries(cx))
                .child(self.details(window, cx)),
        }
    }
}

/// A page of labelled settings rows: one Material card in the mixer, the
/// original form in the classic interface.
fn form_page(body: gpui::Div, cx: &App) -> gpui::Div {
    if crate::app::ui::Interface::modern(cx) {
        let style = crate::app::ui::style::Style::get(cx);
        body.p(px(0.0))
            .py(px(8.0))
            .rounded(px(12.0))
            .bg(style.container(2))
    } else {
        body.pt(px(18.0))
    }
}

fn shortcut_card(palette: Palette) -> gpui::Div {
    div()
        .rounded(px(4.0))
        .flex()
        .flex_col()
        .bg(palette.panel())
        .text_color(palette.ink())
        .shadow_sm()
}

fn form_row(label: String) -> gpui::Div {
    div()
        .flex()
        .h(px(35.0))
        .items_center()
        .gap(px(8.0))
        .px(px(5.0))
        .child(div().w(px(55.0)).flex_shrink_0().child(label))
}

fn restore_selector_focus(focus: FocusHandle) -> impl Fn(&bool, &mut Window, &mut gpui::App) {
    move |open, window, cx| {
        if !open {
            focus.focus(window, cx);
        }
    }
}

fn selector(id: &'static str, label: impl Into<SharedString>, disabled: bool) -> Button {
    Button::new(id)
        .text()
        .w_full()
        .h(px(28.0))
        .justify_between()
        .border_b_1()
        .border_color(rgb(0xababab))
        .disabled(disabled)
        .accessibility_label(if id == "captured-gesture" {
            tr().msg_shortcut_gesture()
        } else {
            tr().msg_shortcut_shortcut()
        })
        .child(
            div()
                .flex()
                .w_full()
                .items_center()
                .justify_between()
                .child(label.into())
                .child(Icon::new(IconName::ChevronDown).size(px(10.0))),
        )
}

pub(super) fn tab(
    id: impl Into<gpui::ElementId>,
    title: impl Into<SharedString>,
    selected: bool,
    palette: Palette,
) -> Button {
    let title = title.into();
    Button::new(id)
        .text()
        .w(px(100.0))
        .h(px(36.0))
        .rounded(px(0.0))
        .font_weight(FontWeight::BOLD)
        .text_color(palette.tone(0x535758, 0xe6e6e6))
        .accessibility_label(title.clone())
        .child(div().text_size(px(14.0)).child(title))
        .when(selected, |tab| {
            tab.bg(palette.tone(0xe7ebed, 0x6b6b6b))
                .border_b_2()
                .border_color(palette.mid)
        })
}

/// Section labels follow the Material color and type scale.
fn settings_section(label: impl Into<SharedString>, cx: &App) -> gpui::Div {
    div()
        .text_size(px(14.0))
        .line_height(px(20.0))
        .font_weight(FontWeight::MEDIUM)
        .px(px(16.0))
        .pt(px(20.0))
        .pb(px(8.0))
        .text_color(crate::app::ui::style::Style::get(cx).scheme.primary.hsla())
        .child(label.into())
}
