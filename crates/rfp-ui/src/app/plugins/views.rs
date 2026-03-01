//! Native plugin tabs and controls projected from managed views.

use crate::app::{
    theme::{Palette, colors},
    widgets::{choice::choice_items, material_checkbox_state, motion::Disclosure},
};
use std::{
    ops::ControlFlow,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use gpui::{
    AnyElement, App, Context, Entity, FontWeight, IntoElement, Render, RenderOnce, SharedString,
    Subscription, TextAlign, Window, div, prelude::*, px, rgb,
};
use gpui_base::CheckboxState;
use gpui_component::{
    button::{Button, ButtonVariants},
    menu::DropdownMenu,
    slider::{Slider, SliderEvent, SliderState},
    tooltip::Tooltip,
};
use rfp_adapters::plugin_host::{
    ViewBinding, ViewBindings, ViewElement, ViewKind, ViewRange, ViewValue,
};
use tokio::sync::{mpsc, oneshot, watch};

use super::{BoundView, PluginCommand, Plugins, State, toolbar_button};

#[derive(Clone, Debug)]
struct SelectedView {
    path: PathBuf,
    commands: mpsc::Sender<PluginCommand>,
    retired: watch::Receiver<()>,
}

impl SelectedView {
    async fn set_active(&self, active: bool) -> bool {
        let (completed, receipt) = oneshot::channel();
        self.commands
            .send(PluginCommand::Activate(active, completed))
            .await
            .is_ok()
            && receipt.await.is_ok()
    }
}

#[derive(Debug)]
enum Interaction {
    Select(Option<SelectedView>),
    Input {
        commands: mpsc::Sender<PluginCommand>,
        command: PluginCommand,
    },
}

async fn coordinate(mut updates: mpsc::UnboundedReceiver<Interaction>) {
    let mut active: Option<SelectedView> = None;
    while let Some(update) = updates.recv().await {
        match update {
            Interaction::Select(next) => {
                if let Some(mut previous) = active.take()
                    && !previous.set_active(false).await
                {
                    let _ = previous.retired.changed().await;
                }
                if let Some(next) = next
                    && next.set_active(true).await
                {
                    active = Some(next);
                }
            }
            Interaction::Input { commands, command } => {
                if active
                    .as_ref()
                    .is_some_and(|view| view.commands.same_channel(&commands))
                {
                    let _ = commands.send(command).await;
                }
            }
        }
    }
}

#[derive(Debug)]
pub(super) struct Selection {
    current: Option<SelectedView>,
    changes: mpsc::UnboundedSender<Interaction>,
    _activation: gpui::Task<()>,
}

impl Selection {
    pub(super) fn new(cx: &mut Context<Plugins>) -> Self {
        let (changes, updates) = mpsc::unbounded_channel();
        Self {
            current: None,
            changes,
            _activation: cx.background_spawn(coordinate(updates)),
        }
    }

    fn set(&mut self, next: Option<SelectedView>) -> bool {
        if let (Some(old), Some(next)) = (&self.current, &next)
            && old.path == next.path
            && old.commands.same_channel(&next.commands)
        {
            return false;
        }
        let visibility_changed = self.current.is_some() != next.is_some();
        if self.current.is_some() || next.is_some() {
            let _ = self.changes.send(Interaction::Select(next.clone()));
        }
        self.current = next;
        visibility_changed
    }
}

pub(in crate::app) struct PluginVisibilityChanged;

impl gpui::EventEmitter<PluginVisibilityChanged> for Plugins {}

impl Plugins {
    pub(in crate::app) fn has_views(&self) -> bool {
        self.views.current.is_some()
    }

    fn bound_views(
        &self,
    ) -> impl Iterator<Item = (&Path, &BoundView, &mpsc::Sender<PluginCommand>)> {
        self.rows.iter().filter_map(|(path, row)| match &row.state {
            State::Running {
                view: Some(view),
                invoke,
                ..
            } => Some((path.as_path(), view, invoke)),
            _ => None,
        })
    }

    pub(super) fn refresh_view_selection(&mut self, cx: &mut Context<Self>) {
        let preferred = self.views.current.as_ref().map(|view| view.path.as_path());
        let next = self
            .bound_views()
            .find(|(path, _, _)| Some(*path) == preferred)
            .or_else(|| self.bound_views().next())
            .map(|(path, view, commands)| SelectedView {
                path: path.to_owned(),
                commands: commands.clone(),
                retired: view.retired.clone(),
            });
        if self.views.set(next) {
            cx.emit(PluginVisibilityChanged);
        }
    }

    fn select_view(&mut self, path: &Path, cx: &mut Context<Self>) {
        let next = self
            .bound_views()
            .find(|(candidate, _, _)| *candidate == path)
            .map(|(path, view, commands)| SelectedView {
                path: path.to_owned(),
                commands: commands.clone(),
                retired: view.retired.clone(),
            });
        if next.is_some() {
            self.views.set(next);
            cx.notify();
        }
    }
}

pub(in crate::app) struct PluginStrip {
    plugins: Entity<Plugins>,
    pub(in crate::app) expanded: bool,
}

impl PluginStrip {
    pub(in crate::app) fn new(
        plugins: Entity<Plugins>,
        expanded: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&plugins, |_, _, cx| cx.notify()).detach();
        Self { plugins, expanded }
    }
}

impl Render for PluginStrip {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let disclosure = Disclosure::new("plugin-view-disclosure", self.expanded, window, cx);
        let plugins = self.plugins.read(cx);
        let active = plugins.views.current.as_ref();
        let tabs = plugins
            .bound_views()
            .enumerate()
            .map(|(index, (path, view, _))| {
                let selected = active.is_some_and(|active| active.path == path);
                let status = view
                    .markup
                    .status
                    .as_ref()
                    .and_then(|name| view.bindings.get(name)?.as_ref()?.as_text());
                let foreground = status
                    .and_then(|status| view.markup.status_foregrounds.get(status))
                    .or(view.markup.default_foreground.as_ref());
                let path = path.to_owned();
                Button::new(("plugin-view-tab", index))
                    .text()
                    .h(px(36.0))
                    .min_w(px(95.0))
                    .px(px(10.0))
                    .rounded(px(0.0))
                    .border_b_2()
                    .border_color(rgb(if selected {
                        colors::BLUE_GREY_400
                    } else {
                        0xf5f5f5
                    }))
                    .bg(rgb(if selected { 0xe4eaed } else { 0xf5f5f5 }))
                    .accessibility_label(view.title.clone())
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font_weight(FontWeight::BOLD)
                                    .child(view.title.clone()),
                            )
                            .when_some(status.map(str::to_owned), |tab, status| {
                                tab.child(
                                    div()
                                        .text_size(px(10.0))
                                        .text_color(status_color(foreground.map(String::as_str)))
                                        .child(status),
                                )
                            }),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.plugins
                            .update(cx, |plugins, cx| plugins.select_view(&path, cx));
                    }))
            });
        let current = active.and_then(|active| {
            plugins
                .bound_views()
                .find(|(path, _, _)| *path == active.path)
        });
        let expanded = self.expanded;
        let interactions = &plugins.views.changes;
        div()
            .rounded(px(2.0))
            .shadow_sm()
            .bg(Palette::get(cx).toolbar())
            .child(
                div()
                    .id("plugin-view-tabs")
                    .flex()
                    .overflow_x_scroll()
                    .children(tabs),
            )
            .when_some(current, |card, (_, view, commands)| {
                card.child(
                    div()
                        .flex()
                        .h(px(36.0))
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .children(view.markup.toolbar.iter().enumerate().map(
                                    |(index, item)| {
                                        element(
                                            item,
                                            &view.bindings,
                                            commands,
                                            interactions,
                                            format!("view-{}-tool-{index}", view.id).into(),
                                            cx,
                                        )
                                    },
                                )),
                        )
                        .child(
                            toolbar_button("toggle-plugin-view", disclosure.icon(), 19.0)
                                .tooltip(if expanded {
                                    crate::i18n::tr().msg_common_close()
                                } else {
                                    crate::i18n::tr().msg_common_open()
                                })
                                .accessibility_label(if expanded {
                                    crate::i18n::tr().msg_plugin_view_collapse()
                                } else {
                                    crate::i18n::tr().msg_plugin_view_expand()
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.expanded = !this.expanded;
                                    cx.notify();
                                })),
                        ),
                )
                .children(disclosure.body(|| {
                    div().p(px(20.0)).flex().flex_col().children(
                        view.markup.content.iter().enumerate().map(|(index, item)| {
                            element(
                                item,
                                &view.bindings,
                                commands,
                                interactions,
                                format!("view-{}-body-{index}", view.id).into(),
                                cx,
                            )
                        }),
                    )
                }))
            })
    }
}

fn status_color(resource: Option<&str>) -> gpui::Rgba {
    rgb(match resource {
        Some("MaterialDesignErrorBrush") => 0xf00018,
        Some("MaterialDesignPendingBrush") => 0xd6810b,
        Some("MaterialDesignSuccessBrush") => colors::ACTIVE,
        _ => 0x343434,
    })
}

fn element(
    item: &ViewElement,
    bindings: &ViewBindings,
    commands: &mpsc::Sender<PluginCommand>,
    interactions: &mpsc::UnboundedSender<Interaction>,
    id: SharedString,
    cx: &App,
) -> AnyElement {
    if item
        .visibility_binding
        .as_ref()
        .is_some_and(|key| bindings.get(key).is_none_or(Option::is_none))
    {
        return div().invisible().into_any_element();
    }
    let control = match control(item, bindings, commands, interactions, id, cx) {
        ControlFlow::Continue(control) => control,
        ControlFlow::Break(element) => return element,
    };
    if item.margin.is_none()
        && (item.width.is_none() && item.height.is_none() || matches!(item.kind, ViewKind::Icon))
        && !matches!(item.alignment.as_deref(), Some("Left" | "Right"))
    {
        return control;
    }
    div()
        .when_some(item.margin, |wrapper, [left, top, right, bottom]| {
            wrapper
                .ml(px(left as f32))
                .mt(px(top as f32))
                .mr(px(right as f32))
                .mb(px(bottom as f32))
        })
        .when(item.alignment.as_deref() == Some("Left"), |wrapper| {
            wrapper.self_start()
        })
        .when(item.alignment.as_deref() == Some("Right"), |wrapper| {
            wrapper.self_end()
        })
        .when_some(item.width, |wrapper, width| wrapper.w(px(width as f32)))
        .when_some(item.height, |wrapper, height| wrapper.h(px(height as f32)))
        .child(control)
        .into_any_element()
}

/// One element's control. `Break` ends the element without its layout wrapper.
fn control(
    item: &ViewElement,
    bindings: &ViewBindings,
    commands: &mpsc::Sender<PluginCommand>,
    interactions: &mpsc::UnboundedSender<Interaction>,
    id: SharedString,
    cx: &App,
) -> ControlFlow<AnyElement, AnyElement> {
    let children = || {
        item.children.iter().enumerate().map(|(index, child)| {
            element(
                child,
                bindings,
                commands,
                interactions,
                format!("{id}-{index}").into(),
                cx,
            )
        })
    };
    ControlFlow::Continue(match item.kind {
        ViewKind::Stack => div()
            .flex()
            .when(item.orientation.as_deref() != Some("Horizontal"), |stack| {
                stack.flex_col()
            })
            .when(item.alignment.as_deref() == Some("Center"), |stack| {
                stack.items_center()
            })
            .children(children())
            .into_any_element(),
        ViewKind::Text => {
            let text = item
                .binding
                .as_ref()
                .and_then(|key| bindings.get(key)?.as_ref()?.as_text())
                .or(item.text.as_deref())
                .unwrap_or_default();
            div()
                .when_some(item.font_size, |text, size| text.text_size(px(size as f32)))
                .when(item.bold, |text| text.font_weight(FontWeight::BOLD))
                .when(item.alignment.as_deref() == Some("Center"), |text| {
                    text.text_align(TextAlign::Center)
                })
                .child(text.to_owned())
                .into_any_element()
        }
        ViewKind::Button => button_control(item, commands, interactions, &id, children()),
        ViewKind::Checkbox => {
            checkbox_control(item, bindings, commands, interactions, &id, children(), cx)?
        }
        ViewKind::Slider => {
            let Some(binding) = item.binding.as_ref() else {
                return ControlFlow::Break(div().into_any_element());
            };
            let Some(Some(ViewBinding::Range(range))) = bindings.get(binding) else {
                return ControlFlow::Break(div().into_any_element());
            };
            PluginSlider {
                id,
                range: *range,
                input: ValueInput {
                    commands: commands.clone(),
                    interactions: interactions.clone(),
                    binding: binding.clone(),
                },
            }
            .into_any_element()
        }
        ViewKind::Select => select_control(item, bindings, commands, interactions, id)?,
        ViewKind::Icon => icon_control(item)?,
    })
}

fn button_control(
    item: &ViewElement,
    commands: &mpsc::Sender<PluginCommand>,
    interactions: &mpsc::UnboundedSender<Interaction>,
    id: &SharedString,
    children: impl IntoIterator<Item = AnyElement>,
) -> AnyElement {
    let action = item.action.clone().unwrap_or_default();
    let commands = commands.clone();
    let interactions = interactions.clone();
    Button::new(id.clone())
        .ghost()
        .h(px(36.0))
        .px(px(item.padding.unwrap_or(8.0) as f32))
        .when_some(item.tool_tip.clone(), |button, title| {
            button.accessibility_label(title.clone()).tooltip(title)
        })
        .child(div().flex().items_center().children(children))
        .on_click(move |_, _, _| {
            if let Err(error) = interactions.send(Interaction::Input {
                commands: commands.clone(),
                command: PluginCommand::ViewClick(action.clone()),
            }) {
                eprintln!("Cannot invoke plugin view action {action}: {error}");
            }
        })
        .into_any_element()
}

fn checkbox_control(
    item: &ViewElement,
    bindings: &ViewBindings,
    commands: &mpsc::Sender<PluginCommand>,
    interactions: &mpsc::UnboundedSender<Interaction>,
    id: &SharedString,
    children: impl IntoIterator<Item = AnyElement>,
    cx: &App,
) -> ControlFlow<AnyElement, AnyElement> {
    let Some(binding) = item.binding.clone() else {
        return ControlFlow::Break(div().into_any_element());
    };
    let checked = bindings.get(&binding);
    let three_state = item.three_state;
    let commands = commands.clone();
    let interactions = interactions.clone();
    let state = match checked {
        Some(Some(ViewBinding::Text(value))) if value == "True" => CheckboxState::Checked,
        Some(None) => CheckboxState::Indeterminate,
        _ => CheckboxState::Unchecked,
    };
    ControlFlow::Continue(
        material_checkbox_state(cx, id.clone(), state)
            .disabled(checked.is_none())
            .when_some(item.text.clone(), |checkbox, label| {
                checkbox.accessibility_label(label.clone()).child(label)
            })
            .when_some(item.tool_tip.clone(), |checkbox, tooltip| {
                checkbox.tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
            })
            .children(children)
            .on_change(move |_, _, _, _| {
                if let Err(error) = interactions.send(Interaction::Input {
                    commands: commands.clone(),
                    command: PluginCommand::ToggleViewCheckbox {
                        binding: binding.clone(),
                        three_state,
                    },
                }) {
                    eprintln!("Cannot toggle plugin view binding {binding}: {error}");
                }
            })
            .into_any_element(),
    )
}

fn select_control(
    item: &ViewElement,
    bindings: &ViewBindings,
    commands: &mpsc::Sender<PluginCommand>,
    interactions: &mpsc::UnboundedSender<Interaction>,
    id: SharedString,
) -> ControlFlow<AnyElement, AnyElement> {
    let Some(binding) = item.binding.as_ref() else {
        return ControlFlow::Break(div().into_any_element());
    };
    let Some(Some(ViewBinding::Selection(selection))) = bindings.get(binding) else {
        return ControlFlow::Break(div().into_any_element());
    };
    let selection = selection.clone();
    let input = ValueInput {
        commands: commands.clone(),
        interactions: interactions.clone(),
        binding: binding.clone(),
    };
    let title = usize::try_from(selection.index)
        .ok()
        .and_then(|index| selection.items.get(index))
        .cloned()
        .unwrap_or_default();
    ControlFlow::Continue(
        Button::new(id)
            .outline()
            .label(title)
            .icon(gpui_component::IconName::ChevronDown)
            .dropdown_menu(move |menu, _, _| {
                let input = input.clone();
                choice_items(
                    menu,
                    selection.items.iter().cloned().enumerate(),
                    |&index| usize::try_from(selection.index).ok() == Some(index),
                    move |index, _, _| input.send(ViewValue::Index(index)),
                )
            })
            .into_any_element(),
    )
}

fn icon_control(item: &ViewElement) -> ControlFlow<AnyElement, AnyElement> {
    let path = match item.icon.as_deref() {
        Some("Play") => "rfp/play.svg",
        Some("Pause") => "rfp/pause.svg",
        Some("Stop") => "rfp/stop.svg",
        Some(icon) => return ControlFlow::Break(div().child(icon.to_owned()).into_any_element()),
        None => return ControlFlow::Break(div().into_any_element()),
    };
    ControlFlow::Continue(
        gpui::svg()
            .path(path)
            .w(px(item.width.unwrap_or(19.0) as f32))
            .h(px(item.height.unwrap_or(19.0) as f32))
            .text_color(rgb(0x212121))
            .into_any_element(),
    )
}

pub(super) fn next_view_id() -> u64 {
    static NEXT_ID: AtomicU64 = AtomicU64::new(0);
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

#[derive(Clone)]
struct ValueInput {
    commands: mpsc::Sender<PluginCommand>,
    interactions: mpsc::UnboundedSender<Interaction>,
    binding: String,
}

impl ValueInput {
    fn send(&self, value: ViewValue) {
        let _ = self.interactions.send(Interaction::Input {
            commands: self.commands.clone(),
            command: PluginCommand::SetViewValue(self.binding.clone(), value),
        });
    }
}

#[derive(IntoElement)]
struct PluginSlider {
    id: SharedString,
    range: ViewRange,
    input: ValueInput,
}

struct SliderViewState {
    slider: Entity<SliderState>,
    last_managed: f32,
    _subscription: Subscription,
}

impl RenderOnce for PluginSlider {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { id, range, input } = self;
        let key = format!("{id}-{}-{}-{}", range.minimum, range.maximum, range.step);
        let state = window.use_keyed_state(SharedString::from(key), cx, |_, cx| {
            let slider = cx.new(|_| {
                SliderState::new()
                    .max(range.maximum)
                    .min(range.minimum)
                    .step(range.step)
                    .default_value(range.value)
            });
            let subscription = cx.subscribe(&slider, move |_, _, event, _| {
                if let SliderEvent::Change(value) = event {
                    input.send(ViewValue::Position(value.start()));
                }
            });
            SliderViewState {
                slider,
                last_managed: range.value,
                _subscription: subscription,
            }
        });
        let slider = state.read(cx).slider.clone();
        if state.read(cx).last_managed != range.value {
            state.update(cx, |state, _| state.last_managed = range.value);
            slider.update(cx, |slider, cx| slider.set_value(range.value, window, cx));
        }
        Slider::new(&slider)
            .w_full()
            .disabled(range.minimum == range.maximum)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn clicks_wait_for_activation_and_fallback_waits_for_reload_retirement()
    -> Result<(), Box<dyn std::error::Error>> {
        let (interactions, updates) = mpsc::unbounded_channel();
        let coordinator = tokio::spawn(coordinate(updates));
        let (first_commands, mut first) = mpsc::channel(4);
        let (second_commands, mut second) = mpsc::channel(4);
        let (retire_first, first_lifetime) = watch::channel(());
        let (_retire_second, second_lifetime) = watch::channel(());

        interactions.send(Interaction::Select(Some(SelectedView {
            path: "first".into(),
            commands: first_commands.clone(),
            retired: first_lifetime,
        })))?;
        interactions.send(Interaction::Input {
            commands: first_commands,
            command: PluginCommand::ViewClick("First".into()),
        })?;
        let Some(PluginCommand::Activate(true, first_active)) = first.recv().await else {
            return Err("first view was not activated before its click".into());
        };
        tokio::task::yield_now().await;
        assert!(matches!(
            first.try_recv(),
            Err(mpsc::error::TryRecvError::Empty)
        ));
        first_active.send(()).map_err(|_| "first activation lost")?;
        assert!(
            matches!(first.recv().await, Some(PluginCommand::ViewClick(action)) if action == "First")
        );

        // Reload cancels command admission before OnClose has finished.
        drop(first);
        interactions.send(Interaction::Select(Some(SelectedView {
            path: "second".into(),
            commands: second_commands.clone(),
            retired: second_lifetime,
        })))?;
        interactions.send(Interaction::Input {
            commands: second_commands,
            command: PluginCommand::ViewClick("Second".into()),
        })?;
        tokio::task::yield_now().await;
        assert!(matches!(
            second.try_recv(),
            Err(mpsc::error::TryRecvError::Empty)
        ));
        drop(retire_first);
        let Some(PluginCommand::Activate(true, second_active)) = second.recv().await else {
            return Err("replacement view did not activate".into());
        };
        second_active
            .send(())
            .map_err(|_| "replacement activation lost")?;
        assert!(
            matches!(second.recv().await, Some(PluginCommand::ViewClick(action)) if action == "Second")
        );
        drop(interactions);
        coordinator.await?;
        Ok(())
    }
}
