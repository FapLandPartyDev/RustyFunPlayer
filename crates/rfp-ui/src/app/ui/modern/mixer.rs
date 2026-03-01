//! Channel strips: each axis's output limits as a two-handle fader, with
//! the live position and speed inside those limits, beside the device view.

use gpui::{
    App, Context, DragMoveEvent, ElementId, FocusHandle, Hsla, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, ParentElement, ScrollEvent, SharedString,
    StatefulInteractiveElement, Styled, Window, div, point, prelude::FluentBuilder, px,
};
use gpui_component::{Disableable, Icon, IconName, button::Button, menu::DropdownMenu};
use rfp_core::{axis::AxisId, playback::AxisState};

use super::{
    super::{
        material::{self, ButtonKind, Type, shape},
        style::Style,
    },
    Page, Sheet, Target, device, glyph,
    live::{self, Slot},
    nothing, output_label, reveal_shift,
};
use crate::app::{
    Player,
    output::RangeAdjustment,
    settings::{OutputAxis, OutputId},
};
use crate::i18n::tr;

pub(super) const STRIP_WIDTH: f32 = 88.0;
const FADER_HEIGHT: f32 = 220.0;
const TRACK_WIDTH: f32 = 28.0;
const HANDLE_HEIGHT: f32 = 16.0;
/// Speed at which the meter is full, in travels per second.
const SPEED_SCALE: f64 = 4.0;
const METER_SEGMENTS: usize = 12;

/// The part of a fader a drag moves.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::app::ui) enum Grip {
    Minimum,
    Maximum,
    Band,
}

#[derive(Clone, Copy, Debug)]
struct FaderDrag {
    axis: AxisId,
    grip: Grip,
}

impl Player {
    /// Outputs whose limits the mixer shows and edits.
    fn mixer_targets(&self) -> Vec<OutputId> {
        match self.modern.target {
            Target::Output(id) if self.output_order.contains(&id) => vec![id],
            _ => self.output_order.clone(),
        }
    }

    /// The limits shown for an axis: the selected output's, or the first
    /// output's that drives the axis when all outputs are linked.
    pub(in crate::app::ui) fn mixer_limits(&self, axis: AxisId) -> Option<OutputAxis> {
        self.mixer_targets()
            .into_iter()
            .find_map(|id| self.output_axis_limits(id, axis))
    }

    /// The outputs the mixer edits, as its segmented selector names them.
    pub(in crate::app::ui) fn mixer_target_label(&self) -> SharedString {
        match self.modern.target {
            Target::Output(id) if self.output_order.contains(&id) => output_label(id),
            _ => tr().msg_ui_mixer_all_outputs().into(),
        }
    }

    /// Every target's limits for an axis, in output order.
    pub(in crate::app::ui) fn mixer_spread(&self, axis: AxisId) -> Vec<(OutputId, OutputAxis)> {
        self.mixer_targets()
            .into_iter()
            .filter_map(|id| Some((id, self.output_axis_limits(id, axis)?)))
            .collect()
    }

    /// Whether linked outputs disagree on an axis's limits. A mixed fader
    /// cannot be dragged: one shown range would hide the others.
    pub(in crate::app::ui) fn mixer_mixed(&self, axis: AxisId) -> bool {
        let spread = self.mixer_spread(axis);
        spread.split_first().is_some_and(|((_, first), rest)| {
            rest.iter().any(|(_, limits)| {
                (limits.minimum - first.minimum).abs() > 1e-6
                    || (limits.maximum - first.maximum).abs() > 1e-6
            })
        })
    }

    /// Gives every target the first target's limits for an axis.
    pub(in crate::app::ui) fn match_mixer_limits(
        &mut self,
        axis: AxisId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(&(_, first)) = self.mixer_spread(axis).first() else {
            return;
        };
        for (id, limits) in self.mixer_spread(axis).into_iter().skip(1) {
            // Widen first so the minimum span never blocks the move.
            let order = if first.minimum < limits.minimum {
                [
                    RangeAdjustment::minimum(first.minimum),
                    RangeAdjustment::maximum(first.maximum),
                ]
            } else {
                [
                    RangeAdjustment::maximum(first.maximum),
                    RangeAdjustment::minimum(first.minimum),
                ]
            };
            for adjustment in order {
                self.set_output_range(id, axis, adjustment, window, cx);
            }
        }
    }

    fn adjust_limits(
        &mut self,
        axis: AxisId,
        adjustment: RangeAdjustment,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.mixer_mixed(axis) {
            return;
        }
        for id in self.mixer_targets() {
            if self.output_axis_limits(id, axis).is_some() {
                self.set_output_range(id, axis, adjustment, window, cx);
            }
        }
    }

    /// Whether every target, some of them, or none sends an axis.
    pub(in crate::app::ui) fn mixer_sending(&self, axis: AxisId) -> Option<bool> {
        let spread = self.mixer_spread(axis);
        let sending = spread.iter().filter(|(_, limits)| limits.enabled).count();
        match sending {
            0 => Some(false),
            count if count == spread.len() => Some(true),
            _ => None,
        }
    }

    /// Sends an axis to every target, or stops sending it to all of them.
    /// From a mixed state it sends to all.
    pub(in crate::app::ui) fn toggle_mixer_axis(&mut self, axis: AxisId, cx: &mut Context<Self>) {
        let send = self.mixer_sending(axis) != Some(true);
        for (id, limits) in self.mixer_spread(axis) {
            if limits.enabled != send {
                self.toggle_output_axis(id, axis, cx);
            }
        }
    }

    fn drag_fader(
        &mut self,
        event: &DragMoveEvent<FaderDrag>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let drag = *event.drag(cx);
        self.drag_limits(
            drag.axis,
            drag.grip,
            event.bounds,
            event.event.position,
            window,
            cx,
        );
    }

    /// Moves a limit or the whole band to the pointer within a fader track.
    /// Every interface's faders use this, so they behave the same.
    pub(in crate::app::ui) fn drag_limits(
        &mut self,
        axis: AxisId,
        grip: Grip,
        track: gpui::Bounds<gpui::Pixels>,
        pointer: gpui::Point<gpui::Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let height = f32::from(track.size.height).max(1.0);
        let Some(limits) = self.mixer_limits(axis) else {
            return;
        };
        let start = match grip {
            Grip::Maximum => limits.maximum,
            Grip::Minimum => limits.minimum,
            Grip::Band => (limits.minimum + limits.maximum) / 2.0,
        };
        // Every grip follows the pointer from where it was grabbed, so a
        // handle drawn apart from its value never jumps to the pointer.
        let (origin, start) = *self.modern.drag_origin.get_or_insert((pointer, start));
        let moved = f64::from(f32::from(origin.y - pointer.y) / height);
        let value = (start + moved).clamp(0.0, 1.0);
        let adjustment = match grip {
            Grip::Maximum => RangeAdjustment::maximum(value),
            Grip::Minimum => RangeAdjustment::minimum(value),
            Grip::Band => {
                let current = (limits.minimum + limits.maximum) / 2.0;
                RangeAdjustment::shift(start + moved - current)
            }
        };
        self.adjust_limits(axis, adjustment, window, cx);
    }

    /// Ends a drag so the next band drag measures from its own start.
    pub(in crate::app::ui) fn end_fader_drag(&mut self) {
        self.modern.drag_origin = None;
    }

    /// The wheel moves the whole range; with Shift it widens or narrows it.
    pub(in crate::app::ui) fn scroll_fader(
        &mut self,
        axis: AxisId,
        event: &ScrollEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(limits) = self.mixer_limits(axis) else {
            return;
        };
        // X11 reports Shift+wheel as horizontal scrolling. Other horizontal
        // scrolling belongs to the strip row, so it passes through.
        let delta = event.delta.pixel_delta(px(20.0));
        // A gesture is horizontal when its horizontal part dominates.
        let horizontal = delta.x.abs() > delta.y.abs();
        let delta = f32::from(match (horizontal, event.modifiers.shift) {
            (false, _) => delta.y,
            (true, true) => -delta.x,
            (true, false) => return,
        });
        if delta == 0.0 {
            return;
        }
        let step = if delta > 0.0 { 0.01 } else { -0.01 };
        if event.modifiers.shift {
            self.adjust_limits(
                axis,
                RangeAdjustment::maximum(limits.maximum + step),
                window,
                cx,
            );
            self.adjust_limits(
                axis,
                RangeAdjustment::minimum(limits.minimum - step),
                window,
                cx,
            );
        } else {
            self.adjust_limits(axis, RangeAdjustment::shift(step), window, cx);
        }
        cx.stop_propagation();
    }

    /// Up and Down move the upper limit, with Shift the lower limit; Page
    /// keys take larger steps.
    fn fader_key(
        &mut self,
        axis: AxisId,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(limits) = self.mixer_limits(axis) else {
            return;
        };
        let step = match event.keystroke.key.as_str() {
            "up" => 0.01,
            "down" => -0.01,
            "pageup" => 0.1,
            "pagedown" => -0.1,
            _ => return,
        };
        // A limit never changes out of sight: a key on a fader that is not
        // fully visible scrolls it into view instead.
        let moving = if event.keystroke.modifiers.shift {
            limits.minimum
        } else {
            limits.maximum
        };
        if let Some(index) = self.axes.iter().position(|item| item.id == axis) {
            // After pointer input the fader may have scrolled away since it
            // was last revealed: the first key only brings it back.
            let unrevealed = self.modern.revealed.get() != Some(index);
            if self.reveal_fader(index, Some(moving)) || unrevealed {
                self.modern.revealed.set(Some(index));
                cx.stop_propagation();
                cx.notify();
                return;
            }
        }
        let adjustment = if event.keystroke.modifiers.shift {
            RangeAdjustment::minimum(limits.minimum + step)
        } else {
            RangeAdjustment::maximum(limits.maximum + step)
        };
        self.adjust_limits(axis, adjustment, window, cx);
        cx.stop_propagation();
    }

    /// Scrolls the strip row and page until a fader is visible.
    /// Returns whether the caller must wait before editing it.
    /// With `value`, only the handle at that limit needs to be in view.
    fn reveal_fader(&self, index: usize, value: Option<f64>) -> bool {
        let Some((track, painted)) = self.modern.fader_bounds.borrow().get(&index).copied() else {
            return true;
        };
        let strips = &self.modern.strips_scroll;
        let mut strip_offset = strips.offset();
        let strip_view = strips.bounds();
        let moved_x = strip_offset.x - painted.x;
        let grip_overhang = px(8.0);
        let shift_x = reveal_shift(
            track.left() + moved_x - grip_overhang,
            track.right() + moved_x + grip_overhang,
            strip_view.left(),
            strip_view.right(),
        );
        if shift_x != px(0.0) {
            strip_offset.x = (strip_offset.x + shift_x).clamp(-strips.max_offset().x, px(0.0));
            strips.set_offset(strip_offset);
        }

        let page = &self.modern.page_scroll;
        let mut page_offset = page.offset();
        let view = page.bounds();
        let moved_y = page_offset.y - painted.y;
        let (track_top, track_bottom) = (track.top() + moved_y, track.bottom() + moved_y);
        let margin = px(HANDLE_HEIGHT);
        let (top, bottom) = match value {
            Some(value) => {
                let y =
                    track_top + (track_bottom - track_top) * (1.0 - value.clamp(0.0, 1.0)) as f32;
                (y - margin, y + margin)
            }
            None => (track_top - margin, track_bottom + margin),
        };
        let shift_y = reveal_shift(top, bottom, view.top(), view.bottom());
        if shift_y != px(0.0) {
            page_offset.y = (page_offset.y + shift_y).clamp(-page.max_offset().y, px(0.0));
            page.set_offset(page_offset);
        }
        shift_x != px(0.0) || shift_y != px(0.0)
    }

    pub(super) fn mixer(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let style = Style::get(cx);
        let scheme = style.scheme;
        let outputs = self.output_order.clone();
        let target = self.modern.target;
        let segments: Vec<_> = std::iter::once(Target::All)
            .chain(outputs.iter().map(|&id| Target::Output(id)))
            .collect();
        let last = segments.len().saturating_sub(1);
        let labels: Vec<(Target, SharedString)> = segments
            .iter()
            .map(|&segment| {
                let label = match segment {
                    Target::All => tr().msg_ui_mixer_all_outputs().into(),
                    Target::Output(id) => output_label(id),
                };
                (segment, label)
            })
            .collect();
        // Segments fit a few outputs on a wide window; otherwise a menu
        // offers the same targets so none ends up off screen.
        let segmented = labels.len() <= 3 && f32::from(window.viewport_size().width) >= 1000.0;
        let selector =
            if segmented {
                div()
                    .flex()
                    .children(labels.iter().cloned().enumerate().map(
                        |(position, (segment, label))| {
                            material::segment(
                                ("modern-target", position),
                                label,
                                segment == target,
                                cx,
                            )
                            .when(position == 0, |button| button.rounded_l(shape::SMALL))
                            .when(position == last, |button| button.rounded_r(shape::SMALL))
                            .when(position > 0, |button| button.border_l_0())
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.modern.target = segment;
                                    cx.notify();
                                },
                            ))
                        },
                    ))
                    .into_any_element()
            } else {
                let current = labels
                    .iter()
                    .find(|(segment, _)| *segment == target)
                    .map_or_else(
                        || tr().msg_ui_mixer_all_outputs().into(),
                        |(_, label)| label.clone(),
                    );
                let owner = cx.entity().downgrade();
                // The chevron trails the value, as in every menu field.
                material::button("modern-target-menu", ButtonKind::Text, "", None, cx)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(current.clone())
                            .child(Icon::new(IconName::ChevronDown).size(px(14.0))),
                    )
                    .border_1()
                    .border_color(scheme.outline.hsla())
                    .accessibility_label(tr().msg_ui_mixer_limits_of(current.clone()))
                    .dropdown_menu(move |mut menu, _, _| {
                        for (segment, label) in labels.iter().cloned() {
                            let owner = owner.clone();
                            menu = menu.item(
                                gpui_component::menu::PopupMenuItem::new(label)
                                    .checked(segment == target)
                                    .on_click(move |_, _, cx| {
                                        let _ = owner.update(cx, |this, cx| {
                                            this.modern.target = segment;
                                            cx.notify();
                                        });
                                    }),
                            );
                        }
                        menu
                    })
                    .into_any_element()
            };
        let strips: Vec<_> = (0..self.axes.len())
            .map(|index| self.strip(index, window, cx).into_any_element())
            .collect();
        let view = device::view(
            &self.axes,
            self.modern.hovered,
            &self.modern.live.anchors,
            &style,
            cx,
        );
        material::card(1, cx)
            .flex()
            .flex_col()
            .gap(px(8.0))
            .p(px(8.0))
            .child(
                // A toolbar row: the section name with its hint, and the
                // outputs the limits apply to.
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.0))
                    .min_h(px(28.0))
                    .pl(px(4.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(180.0))
                            .flex()
                            .items_baseline()
                            .gap(px(8.0))
                            .child(
                                Type::TitleSmall
                                    .apply(div())
                                    .flex_shrink_0()
                                    .child(tr().msg_ui_mixer_limits()),
                            )
                            .child(
                                Type::BodySmall
                                    .apply(div())
                                    .min_w_0()
                                    .truncate()
                                    .text_color(scheme.on_surface_variant.hsla())
                                    .child(tr().msg_ui_mixer_limits_hint()),
                            ),
                    )
                    .when(!outputs.is_empty(), |header| header.child(selector))
                    .when(outputs.is_empty(), |header| {
                        header.child(
                            material::button(
                                "modern-mixer-add-output",
                                ButtonKind::Tonal,
                                tr().msg_ui_mixer_add_output(),
                                Some(Icon::new(IconName::Plus)),
                                cx,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.modern.page = Page::Outputs;
                                cx.notify();
                            })),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.0))
                    .child(
                        div()
                            .id("modern-strips")
                            .flex()
                            .gap(px(4.0))
                            .overflow_x_scroll()
                            .track_scroll(&self.modern.strips_scroll)
                            // Horizontal scrolling stays in the strip row.
                            .on_scroll(|event: &ScrollEvent, _, cx| {
                                let delta = event.delta.pixel_delta(px(20.0));
                                if delta.x.abs() > delta.y.abs() {
                                    cx.stop_propagation();
                                }
                            })
                            .max_w_full()
                            .children(strips),
                    )
                    .child(view),
            )
    }

    fn strip(&self, index: usize, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let style = Style::get(cx);
        let scheme = style.scheme;
        let axis = &self.axes[index];
        let id = axis.id;
        let color = style.axis_color(index);
        let limits = self.mixer_limits(id);
        let has_limits = limits.is_some();
        let spread = self.mixer_spread(id);
        let mixed = self.mixer_mixed(id);
        let match_hint: SharedString = spread
            .first()
            .map(|&(output, limits)| {
                let tr = tr();
                tr.msg_ui_mixer_match_hint(
                    output_label(output),
                    tr.number(limits.minimum * 100.0, 0),
                    tr.number(limits.maximum * 100.0, 0),
                )
            })
            .unwrap_or_default()
            .into();
        let ghosts: Vec<_> = if mixed {
            spread.iter().map(|&(_, limits)| limits).collect()
        } else {
            Vec::new()
        };
        let limits = limits.unwrap_or_default();
        let sending = self.mixer_sending(id);
        let enabled = sending == Some(true);
        let anchors = &self.modern.live.anchors;
        let selected = self.modern.sheet == Some(Sheet::Axis(id));
        let hovered = self.modern.hovered == Some(id);
        let invert = axis.settings.invert_script;
        let focus = window
            .use_keyed_state(("modern-fader-focus", index), cx, |_, cx| {
                cx.focus_handle().tab_stop(true)
            })
            .read(cx)
            .clone()
            // The sheet may cover the strip; keyboard focus stays in it.
            .tab_stop(self.modern.sheet.is_none());
        self.modern
            .fader_focus
            .borrow_mut()
            .insert(index, focus.clone());
        // A fader reached by keyboard comes into view before it is edited.
        // Only the arrival of focus reveals it: the first key after a scroll
        // also switches the input mode to keyboard, and must not count.
        let focused = focus.is_focused(window);
        let arrived = focus_arrived(&self.modern.focused_fader, index, focused);
        if focused && arrived && window.last_input_was_keyboard() {
            self.modern.revealed.set(Some(index));
            if self.reveal_fader(index, None) {
                window.refresh();
            }
        } else if !focused && self.modern.revealed.get() == Some(index) {
            self.modern.revealed.set(None);
        }
        div()
            .id(("modern-strip", index))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6.0))
            .w(px(STRIP_WIDTH))
            .flex_shrink_0()
            .px(px(4.0))
            .pt(px(4.0))
            .pb(px(6.0))
            .rounded(shape::MEDIUM)
            .bg(if selected || hovered {
                style.container(3)
            } else {
                style.container(2)
            })
            .border_1()
            .border_color(if selected {
                color
            } else {
                gpui::transparent_black()
            })
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                let next = if *hovered {
                    Some(id)
                } else if this.modern.hovered == Some(id) {
                    None
                } else {
                    this.modern.hovered
                };
                if next != this.modern.hovered {
                    this.modern.hovered = next;
                    cx.notify();
                }
            }))
            .on_drop::<gpui::ExternalPaths>(cx.listener(move |this, paths, _, cx| {
                this.drop_script(paths, index, cx);
            }))
            .child(
                // The axis name opens its settings, like a channel name on a
                // mixing desk.
                div()
                    .id(("modern-strip-header", index))
                    .role(gpui::Role::Button)
                    .aria_label(tr().msg_ui_mixer_axis_settings_label(
                        id.to_string(),
                        crate::app::axis::friendly_name(&axis.friendly_name),
                    ))
                    .flex()
                    .flex_col()
                    .items_center()
                    .w_full()
                    .pt(px(4.0))
                    .pb(px(2.0))
                    .rounded(shape::SMALL)
                    .border_t_2()
                    .border_color(color)
                    .cursor_pointer()
                    .hover(|header| header.bg(scheme.on_surface.hsla().opacity(0.08)))
                    .active(|header| header.bg(scheme.on_surface.hsla().opacity(0.10)))
                    .tooltip(|window, cx| {
                        gpui_component::tooltip::Tooltip::new(tr().msg_ui_mixer_axis_settings())
                            .build(window, cx)
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_sheet(Sheet::Axis(id), window, cx);
                    }))
                    .child(
                        Type::TitleSmall
                            .apply(div())
                            .text_color(color)
                            .child(id.to_string()),
                    )
                    .child(
                        Type::LabelSmall
                            .apply(div())
                            .w_full()
                            .text_center()
                            .truncate()
                            .text_color(scheme.on_surface_variant.hsla())
                            .child(crate::app::axis::friendly_name(&axis.friendly_name)),
                    ),
            )
            .child(self.axis_source_menu(index, true, cx))
            .child(
                div()
                    .flex()
                    .gap(px(4.0))
                    .child(
                        div()
                            .id(("modern-speed", index))
                            .role(gpui::Role::Meter)
                            .aria_label(tr().msg_ui_mixer_speed_label(id.to_string()))
                            .tooltip(|window, cx| {
                                gpui_component::tooltip::Tooltip::new(tr().msg_ui_mixer_speed())
                                    .build(window, cx)
                            })
                            // The live layer draws the meter here.
                            .relative()
                            // Clear the fader handles' 8 px overhang.
                            .left(px(-8.0))
                            .h(px(FADER_HEIGHT))
                            .w(px(4.0))
                            .flex_shrink_0()
                            .child(live::anchor(anchors, Slot::Meter(index))),
                    )
                    .child(self.fader(index, limits, has_limits, color, &focus, &ghosts, cx)),
            )
            .child(
                // One line, so strips keep their height in every state.
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .mt(px(4.0))
                    .h(px(22.0))
                    .map(|readout| {
                        if mixed {
                            // The outlines in the fader show the outputs'
                            // ranges; the button names the state.
                            readout.child(
                                material::button(
                                    ("modern-strip-match", index),
                                    ButtonKind::Text,
                                    tr().msg_ui_mixer_match(),
                                    None,
                                    cx,
                                )
                                .h(px(22.0))
                                .px(px(8.0))
                                .tooltip(tr().msg_ui_mixer_mixed_tooltip(match_hint.clone()))
                                .accessibility_label(tr().msg_ui_mixer_mixed_label())
                                .on_click(cx.listener(
                                    move |this, _, window, cx| {
                                        this.match_mixer_limits(id, window, cx);
                                    },
                                )),
                            )
                        } else if !has_limits {
                            readout.child(
                                Type::LabelMedium
                                    .apply(div())
                                    .text_color(scheme.on_surface_variant.hsla())
                                    .child(tr().msg_ui_mixer_no_output()),
                            )
                        } else {
                            // The live layer writes the position here.
                            readout
                                .relative()
                                .w_full()
                                .child(live::anchor(anchors, Slot::Readout(index)))
                        }
                    }),
            )
            .child(
                div()
                    .flex()
                    .gap(px(1.0))
                    .child(
                        small_toggle(
                            ("modern-strip-send", index),
                            Icon::default().path(if sending.is_none() {
                                "rfp/power-plug-off.svg"
                            } else {
                                "rfp/power-plug.svg"
                            }),
                            match sending {
                                Some(true) => tr().msg_ui_mixer_stop_sending(),
                                Some(false) => tr().msg_ui_mixer_send(),
                                None => tr().msg_ui_mixer_send_to_all(),
                            },
                            has_limits && enabled,
                            cx,
                        )
                        .tab_stop(self.modern.sheet.is_none())
                        .disabled(!has_limits)
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.toggle_mixer_axis(id, cx)),
                        ),
                    )
                    .child(
                        small_toggle(
                            ("modern-strip-invert", index),
                            Icon::default().path("rfp/flip-vertical.svg"),
                            tr().msg_ui_mixer_invert_script(),
                            invert,
                            cx,
                        )
                        .tab_stop(self.modern.sheet.is_none())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.playback_command(
                                rfp_adapters::playback::PlaybackAction::ToggleAxisInvert(id),
                                cx,
                            );
                        })),
                    )
                    .child(
                        small_toggle(
                            ("modern-strip-settings", index),
                            IconName::Settings2,
                            tr().msg_ui_mixer_axis_settings(),
                            selected,
                            cx,
                        )
                        .tab_stop(self.modern.sheet.is_none())
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                this.open_sheet(Sheet::Axis(id), window, cx);
                            },
                        )),
                    ),
            )
    }

    /// A fader's track, its limits and every input it takes. The live layer
    /// draws the level, the glyph, the focus ring and the handles over it.
    #[allow(clippy::too_many_arguments)]
    fn fader(
        &self,
        index: usize,
        limits: OutputAxis,
        has_limits: bool,
        color: Hsla,
        focus: &FocusHandle,
        ghosts: &[OutputAxis],
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        // Mixed limits show every output's range as an outline, without
        // handles, until they are matched or one output is picked.
        let mixed = !ghosts.is_empty();
        let has_limits = has_limits && !mixed;
        let style = Style::get(cx);
        let scheme = style.scheme;
        let axis = self.axes[index].id;
        let tint = fader_tint(has_limits && limits.enabled, color, &style);
        let height = FADER_HEIGHT;
        let y = |value: f64| (1.0 - value.clamp(0.0, 1.0) as f32) * height;
        let (top, bottom) = (y(limits.maximum), y(limits.minimum));
        let (upper, lower) = handle_centers(top, bottom, height, HANDLE_HEIGHT);
        // Pressing a handle, also where it overhangs the track, makes this
        // the fader the arrow keys edit. The live layer paints the handle.
        let owner = cx.entity().downgrade();
        let handle = |grip: Grip, center: f32| {
            let (focus, owner) = (focus.clone(), owner.clone());
            div()
                .id(ElementId::Name(
                    format!("modern-fader-{axis}-{grip:?}").into(),
                ))
                .absolute()
                .left(px(-8.0))
                .w(px(TRACK_WIDTH + 16.0))
                .top(px(center - HANDLE_HEIGHT / 2.0))
                .h(px(HANDLE_HEIGHT))
                .cursor_ns_resize()
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    focus.focus(window, cx);
                    let _ = owner.update(cx, |this, _| {
                        this.modern.focused_fader.set(Some(index));
                        this.modern.revealed.set(Some(index));
                    });
                })
                .on_drag(FaderDrag { axis, grip }, |_, _, _, cx| nothing(cx))
        };
        div()
            .id(("modern-fader", index))
            .on_mouse_down(MouseButton::Left, {
                let focus = focus.clone();
                cx.listener(move |this, _, window, cx| {
                    focus.focus(window, cx);
                    this.modern.focused_fader.set(Some(index));
                    this.modern.revealed.set(Some(index));
                })
            })
            .child({
                let painted = self.modern.fader_bounds.clone();
                let page = self.modern.page_scroll.clone();
                let strips = self.modern.strips_scroll.clone();
                gpui::canvas(
                    move |bounds, _, _| {
                        painted
                            .borrow_mut()
                            .insert(index, (bounds, point(strips.offset().x, page.offset().y)));
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0()
            })
            .child(live::anchor(&self.modern.live.anchors, Slot::Fader(index)))
            .track_focus(focus)
            .role(gpui::Role::Slider)
            .aria_label(tr().msg_ui_mixer_fader_label(
                axis.to_string(),
                tr().number(limits.minimum * 100.0, 0),
                tr().number(limits.maximum * 100.0, 0),
            ))
            .aria_description(tr().msg_ui_mixer_fader_description())
            .relative()
            .w(px(TRACK_WIDTH))
            .h(px(height))
            .flex_shrink_0()
            .rounded(shape::MEDIUM)
            .bg(scheme.surface_container_highest.hsla())
            .on_key_down(
                cx.listener(move |this, event, window, cx| this.fader_key(axis, event, window, cx)),
            )
            .on_scroll(cx.listener(move |this, event, window, cx| {
                this.scroll_fader(axis, event, window, cx)
            }))
            .on_drag_move::<FaderDrag>(cx.listener(
                move |this, event: &DragMoveEvent<FaderDrag>, window, cx| {
                    if event.drag(cx).axis == axis {
                        this.drag_fader(event, window, cx);
                    }
                },
            ))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.modern.drag_origin = None),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.modern.drag_origin = None),
            )
            .children([0.25_f32, 0.5, 0.75].map(|tick| {
                div()
                    .absolute()
                    .left(px(6.0))
                    .right(px(6.0))
                    .top(px((1.0 - tick) * height))
                    .h(px(1.0))
                    .bg(scheme.outline_variant.hsla())
            }))
            .when(has_limits, |fader| {
                fader.child(
                    div()
                        .id(("modern-fader-band", index))
                        .absolute()
                        .left_0()
                        .right_0()
                        .top(px(top))
                        .h(px((bottom - top).max(1.0)))
                        .rounded(shape::SMALL)
                        .bg(tint.opacity(0.22))
                        .cursor_grab()
                        .on_drag(
                            FaderDrag {
                                axis,
                                grip: Grip::Band,
                            },
                            |_, _, _, cx| nothing(cx),
                        ),
                )
            })
            .children(ghosts.iter().enumerate().map(|(index, limits)| {
                let (top, bottom) = (y(limits.maximum), y(limits.minimum));
                let inset = 3.0 + 4.0 * index as f32;
                div()
                    .absolute()
                    .left(px(inset))
                    .right(px(inset))
                    .top(px(top))
                    .h(px((bottom - top).max(2.0)))
                    .rounded(shape::SMALL)
                    .border_2()
                    .border_color(tint.opacity(0.8))
            }))
            .when(has_limits, |fader| {
                fader
                    .child(handle(Grip::Maximum, upper))
                    .child(handle(Grip::Minimum, lower))
            })
    }

    /// What moves in a fader: the level and the glyph, with the focus ring
    /// and the handles that stay above them.
    pub(in crate::app::ui) fn fader_live(
        &self,
        index: usize,
        state: &AxisState,
        heading: glyph::Heading,
        window: &Window,
        cx: &App,
    ) -> impl IntoElement + use<> {
        let style = Style::get(cx);
        let scheme = style.scheme;
        let id = self.axes[index].id;
        let mixed = self.mixer_mixed(id);
        let limits = self.mixer_limits(id);
        let has_limits = limits.is_some() && !mixed;
        let limits = limits.unwrap_or_default();
        let enabled = has_limits && limits.enabled;
        let tint = fader_tint(enabled, style.axis_color(index), &style);
        let height = FADER_HEIGHT;
        let y = |value: f64| (1.0 - value.clamp(0.0, 1.0) as f32) * height;
        let (top, bottom) = (y(limits.maximum), y(limits.minimum));
        let (upper, lower) = handle_centers(top, bottom, height, HANDLE_HEIGHT);
        let position = fader_position(state.value, limits, mixed);
        // A 3D glyph shows how the axis moves: vertical travel rides the
        // level, every other motion stays in the middle of the limits.
        let glyph = glyph::Glyph::for_axis(&id.to_string());
        let rides_level = glyph == Some(glyph::Glyph::Linear(glyph::Direction::Vertical));
        let frame = glyph.zip(position).map(|(glyph, position)| glyph::Frame {
            glyph,
            value: state.value.clamp(0.0, 1.0) as f32,
            heading,
            anchor: if rides_level {
                y(position) / height
            } else {
                (top + bottom) / 2.0 / height
            },
            color: scheme.on_surface.hsla(),
            shadow: scheme.on_surface.hsla().opacity(0.3),
        });
        let focused = window.last_input_was_keyboard()
            && self
                .modern
                .fader_focus
                .borrow()
                .get(&index)
                .is_some_and(|focus| focus.is_focused(window));
        let handle = |grip: Grip, value: f64, center: f32| {
            div()
                .id(ElementId::Name(format!("modern-live-{id}-{grip:?}").into()))
                .absolute()
                .left(px(-8.0))
                .w(px(TRACK_WIDTH + 16.0))
                .top(px(center - HANDLE_HEIGHT / 2.0))
                .h(px(HANDLE_HEIGHT))
                .flex()
                .items_center()
                .justify_center()
                .rounded(shape::SMALL)
                .bg(tint)
                .shadow_sm()
                .hover(|handle| handle.shadow_md())
                .text_color(scheme.surface.hsla())
                .child(
                    Type::LabelSmall
                        .apply(div())
                        .child(tr().number(value * 100.0, 0)),
                )
        };
        div()
            .relative()
            .size_full()
            // Painted as plain quads: this layer redraws every display frame.
            .children(position.map(|position| {
                let level = y(position);
                let fill = tint.opacity(if enabled { 0.75 } else { 0.35 });
                let marker = (!rides_level).then(|| (y(position), scheme.on_surface.hsla()));
                gpui::canvas(
                    |_, _, _| {},
                    move |bounds, (), window, _| {
                        let at = |left: f32, top: f32, right: f32, height: f32| {
                            gpui::Bounds::from_corners(
                                bounds.origin + point(px(left), px(top)),
                                point(bounds.right() - px(right), bounds.top() + px(top + height)),
                            )
                        };
                        // The level rises from the lower limit like a channel meter.
                        window.paint_quad(
                            gpui::fill(
                                at(7.0, level.min(bottom), 7.0, (bottom - level).abs().max(2.0)),
                                fill,
                            )
                            .corner_radii(shape::EXTRA_SMALL),
                        );
                        if let Some((marker, color)) = marker {
                            window.paint_quad(
                                gpui::fill(at(3.0, marker - 1.5, 3.0, 3.0), color)
                                    .corner_radii(px(1.5)),
                            );
                        }
                    },
                )
                .absolute()
                .inset_0()
            }))
            .children(frame.map(glyph::overlay))
            // An element's own border paints over its children, so the focus
            // ring is a layer of its own below the handles.
            .when(focused, |fader| {
                fader.child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(shape::MEDIUM)
                        .border_2()
                        .border_color(scheme.primary.hsla()),
                )
            })
            .when(has_limits, |fader| {
                fader
                    .child(handle(Grip::Maximum, limits.maximum, upper))
                    .child(handle(Grip::Minimum, limits.minimum, lower))
            })
    }

    /// The position under a fader, or Idle while the axis has no value.
    pub(in crate::app::ui) fn readout_live(
        &self,
        index: usize,
        state: &AxisState,
        cx: &App,
    ) -> impl IntoElement + use<> {
        let scheme = Style::get(cx).scheme;
        let limits = self.mixer_limits(self.axes[index].id).unwrap_or_default();
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(match fader_position(state.value, limits, false) {
                Some(position) => Type::LabelLarge
                    .apply(div())
                    .child(tr().percent(position * 100.0, 0)),
                None => Type::LabelMedium
                    .apply(div())
                    .text_color(scheme.on_surface_variant.hsla())
                    .child(tr().msg_ui_mixer_idle()),
            })
    }
}

fn fader_tint(enabled: bool, color: Hsla, style: &Style) -> Hsla {
    if enabled {
        color
    } else {
        style.scheme.outline.hsla()
    }
}

/// Where the level stands inside the limits. A position inside mixed limits
/// would belong to one output only.
fn fader_position(value: f64, limits: OutputAxis, mixed: bool) -> Option<f64> {
    (value.is_finite() && !mixed)
        .then(|| limits.minimum + value.clamp(0.0, 1.0) * (limits.maximum - limits.minimum))
}

/// Handle centers for limits at `top` and `bottom`. Handles closer than
/// their own height move apart around their midpoint, so both stay legible
/// and grabbable; they stay within half a handle of the track.
pub(in crate::app::ui) fn handle_centers(
    top: f32,
    bottom: f32,
    height: f32,
    handle: f32,
) -> (f32, f32) {
    let span = handle + 2.0;
    if bottom - top >= span {
        return (top, bottom);
    }
    let middle = (top + bottom) / 2.0;
    let (mut upper, mut lower) = (middle - span / 2.0, middle + span / 2.0);
    // Centers stay on the track, as an unmoved handle's would.
    let limit = 0.0;
    let shift = (-limit - upper).max(0.0) - (lower - height - limit).max(0.0);
    upper += shift;
    lower += shift;
    (upper, lower)
}

fn small_toggle(
    id: impl Into<ElementId>,
    icon: impl Into<Icon>,
    label: impl Into<SharedString>,
    selected: bool,
    cx: &gpui::App,
) -> Button {
    material::icon_button(id, icon, label, selected, cx)
        .size(px(24.0))
        .rounded(shape::SMALL)
}

pub(super) fn speed_meter(speed: f64, style: &Style) -> impl IntoElement {
    let scheme = style.scheme;
    let level = if speed.is_finite() {
        ((speed / SPEED_SCALE).clamp(0.0, 1.0) * METER_SEGMENTS as f64).ceil() as usize
    } else {
        0
    };
    let colors: [Hsla; METER_SEGMENTS] = std::array::from_fn(|segment| {
        if segment >= level {
            scheme.surface_container_highest.hsla()
        } else if segment >= METER_SEGMENTS - 2 {
            scheme.error.hsla()
        } else if segment >= METER_SEGMENTS - 4 {
            scheme.warning.hsla()
        } else {
            scheme.success.hsla()
        }
    });
    // Painted as plain quads, bottom up: the live layer redraws it every
    // display frame.
    gpui::canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let count = METER_SEGMENTS as f32;
            let height = FADER_HEIGHT / count - 2.0;
            let gap = (f32::from(bounds.size.height) - height * count) / (count - 1.0);
            for (segment, color) in colors.into_iter().enumerate() {
                let bottom = bounds.bottom() - px(segment as f32 * (height + gap));
                window.paint_quad(
                    gpui::fill(
                        gpui::Bounds::from_corners(
                            point(bounds.left(), bottom - px(height)),
                            point(bounds.right(), bottom),
                        ),
                        color,
                    )
                    .corner_radii(px(1.0)),
                );
            }
        },
    )
    .h(px(FADER_HEIGHT))
    .w(px(4.0))
    .flex_shrink_0()
}

/// Records which fader holds focus; true when focus has just reached
/// `index`, false while it stays there or is elsewhere.
fn focus_arrived(tracked: &std::cell::Cell<Option<usize>>, index: usize, focused: bool) -> bool {
    if focused {
        tracked.replace(Some(index)) != Some(index)
    } else {
        if tracked.get() == Some(index) {
            tracked.set(None);
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_arrival_of_focus_reveals_a_fader() {
        let tracked = std::cell::Cell::new(None);
        // Tab reaches fader 0.
        assert!(focus_arrived(&tracked, 0, true));
        assert!(!focus_arrived(&tracked, 1, false));
        // A scroll and then a key redraw with focus still on fader 0; the
        // input mode flips, but nothing arrived.
        assert!(!focus_arrived(&tracked, 0, true));
        // Focus moves on and comes back.
        assert!(!focus_arrived(&tracked, 0, false));
        assert!(focus_arrived(&tracked, 1, true));
        assert!(!focus_arrived(&tracked, 0, false));
        assert!(focus_arrived(&tracked, 0, true));
    }

    #[test]
    fn close_handles_move_apart_and_stay_on_the_track() {
        assert_eq!(handle_centers(40.0, 200.0, 264.0, 20.0), (40.0, 200.0));
        let (upper, lower) = handle_centers(100.0, 104.0, 264.0, 20.0);
        assert!(lower - upper >= 22.0 - 1e-4);
        assert!((upper + lower - 204.0).abs() < 1e-4);
        // At the ends the pair shifts inward so neither center leaves the
        // track.
        let (upper, lower) = handle_centers(0.0, 2.0, 264.0, 20.0);
        assert!(upper >= -1e-4 && lower - upper >= 22.0 - 1e-4);
        let (upper, lower) = handle_centers(262.0, 264.0, 264.0, 20.0);
        assert!(lower <= 264.0 + 1e-4 && lower - upper >= 22.0 - 1e-4);
    }
}
