//! Axis tabs retain independent script and four live status indicators.
//! Colors follow the original trigger order, including bypass and active states.

use crate::{app::theme::colors, i18n::tr};
use std::time::{Duration, Instant};

use gpui::{
    App, AppContext, Context, Entity, FontWeight, Interactivity, KeyDownEvent, Render, RenderOnce,
    Rgba, Subscription, WeakEntity, Window, canvas, div, point, prelude::*, px, rgb,
};
use gpui_component::{
    FocusableExt, Selectable, Sizable,
    button::{Button, ButtonVariants},
};

use super::{AxisScript, Player, theme::Palette, widgets::all_small_caps};

/// `name` in the interface language when it is the name of an axis in the
/// built-in device definitions, else as the user wrote it.
pub(in crate::app) fn friendly_name(name: &str) -> String {
    let tr = tr();
    match name {
        "Up/Down" => tr.msg_axis_name_up_down(),
        "Forward/Backward" => tr.msg_axis_name_forward_backward(),
        "Left/Right" => tr.msg_axis_name_left_right(),
        "Twist" => tr.msg_axis_name_twist(),
        "Roll" => tr.msg_axis_name_roll(),
        "Pitch" => tr.msg_axis_name_pitch(),
        "Vibrate" => tr.msg_axis_name_vibrate(),
        "Pump" => tr.msg_axis_name_pump(),
        "Suction" => tr.msg_axis_name_suction(),
        "Valve" => tr.msg_axis_name_valve(),
        "Lube" => tr.msg_axis_name_lube(),
        name => name.to_owned(),
    }
}

const DISABLED: u32 = 0x0000001f;
const SUCCESS: u32 = colors::ACTIVE;
const ERROR: u32 = 0xf00018;

/// Original TabControl Selected storyboard: 200 ms SineEase/EaseOut ScaleX
/// about the center. The selection background stays transparent until the
/// storyboard's final instant; deselection removes the highlight immediately.
#[derive(Clone, Copy, Debug)]
pub(super) struct Selection {
    scale: f32,
    complete: bool,
}

impl Selection {
    pub fn settled() -> Self {
        Self {
            scale: 1.0,
            complete: true,
        }
    }

    pub fn at(elapsed: Duration) -> Self {
        let complete = elapsed >= Duration::from_millis(200);
        let scale = if complete {
            1.0
        } else {
            (elapsed.as_secs_f64() / 0.2 * std::f64::consts::FRAC_PI_2).sin() as f32
        };
        Self { scale, complete }
    }

    pub fn complete(self) -> bool {
        self.complete
    }
}

/// The component's Button exposes styling selection but omits GPUI's
/// stateful ARIA builders. Delegate its existing interactivity unchanged so
/// the tab can publish semantic selection on the same accessible node.
#[derive(IntoElement)]
pub(super) struct AxisTab(Button);

impl std::fmt::Debug for AxisTab {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("AxisTab").finish_non_exhaustive()
    }
}

impl InteractiveElement for AxisTab {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.0.interactivity()
    }
}

impl StatefulInteractiveElement for AxisTab {}

impl RenderOnce for AxisTab {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.0
    }
}

pub(super) fn tab(
    index: usize,
    axis: &AxisScript,
    selected: bool,
    selection: Selection,
    player: Entity<Player>,
    palette: Palette,
) -> AxisTab {
    let settings = &axis.settings;
    let script_warning =
        settings.bypass_script || (settings.lock_script && axis.resource.is_some());
    let label_color = if script_warning {
        palette.tone(ERROR, 0xff4f52)
    } else if axis.resource.is_some() {
        if palette.is_dark() {
            palette.light.into()
        } else {
            palette.dark.into()
        }
    } else {
        palette.text(0x00000080, 0xffffff99)
    };
    let statuses = statuses(axis);
    let player = player.downgrade();
    let content = div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(14.0))
        .line_height(px(17.0))
        .font_weight(if script_warning || axis.resource.is_some() {
            FontWeight::BLACK
        } else {
            FontWeight::MEDIUM
        })
        .text_color(label_color)
        .opacity(if selected { 1.0 } else { 0.82 })
        .child(axis.label.clone())
        .child(
            div()
                .id(("axis-status", index))
                .absolute()
                .left(px(8.0))
                .right(px(8.0))
                .bottom(px(0.0))
                .h(px(10.0))
                .pb(px(4.0))
                .grid()
                .grid_cols(4)
                .tooltip_show_delay(Duration::from_millis(750))
                .tooltip(move |_, cx| {
                    cx.new(|cx| {
                        let subscription = player
                            .upgrade()
                            .map(|player| cx.observe(&player, |_, _, cx| cx.notify()));
                        StatusTooltip {
                            player: player.clone(),
                            index,
                            _subscription: subscription,
                        }
                    })
                    .into()
                })
                .children(statuses.into_iter().map(|status| {
                    div().flex().justify_center().child(
                        gpui::svg()
                            .path("rfp/circle.svg")
                            .size(px(6.0))
                            .text_color(status.color(palette)),
                    )
                })),
        );
    AxisTab(
        Button::new(("axis", index))
            .ghost()
            .with_size(px(36.0))
            .w(px(46.0))
            .flex_shrink_0()
            .h(px(36.0))
            .p_0()
            .rounded(px(0.0))
            .selected(selected)
            .role(gpui::Role::Tab)
            .track_focus(&axis.focus)
            .tab_stop(selected)
            .focus_ring(false)
            .bg(palette.toolbar())
            .cursor_pointer()
            .accessibility_label(axis.label.clone())
            .child(
                div()
                    .relative()
                    .w(px(46.0))
                    .h(px(36.0))
                    .flex_shrink_0()
                    .child(content)
                    // Selection is painted over the header content. Its border
                    // must not participate in layout and shift the centered label.
                    .when(selected, |tab| {
                        if selection.complete {
                            tab.child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .border_b_2()
                                    .border_color(palette.mid)
                                    .child(div().size_full().bg(palette.mid).opacity(0.12)),
                            )
                        } else {
                            tab.child(
                                canvas(
                                    |_, _, _| (),
                                    move |bounds, (), window, _| {
                                        // Scale the painted underline, not its layout:
                                        // Taffy's rounding would quantize a width animation
                                        // before the original render transform is applied.
                                        let width = bounds.size.width * selection.scale;
                                        let left =
                                            bounds.left() + (bounds.size.width - width) / 2.0;
                                        let right = left + width;
                                        if right <= left {
                                            return;
                                        }
                                        let top = bounds.bottom() - px(2.0);
                                        let mut path = gpui::PathBuilder::fill();
                                        path.move_to(point(left, top));
                                        path.line_to(point(right, top));
                                        path.line_to(point(right, bounds.bottom()));
                                        path.line_to(point(left, bounds.bottom()));
                                        path.close();
                                        match path.build() {
                                            Ok(path) => window.paint_path(path, palette.mid),
                                            Err(error) => {
                                                eprintln!("Cannot paint axis selection: {error}")
                                            }
                                        }
                                    },
                                )
                                .absolute()
                                .inset_0(),
                            )
                        }
                    }),
            ),
    )
    .aria_selected(selected)
}

impl Player {
    pub(super) fn select_axis(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(axis) = self.axes.get(index) {
            if self.selected != index {
                self.selected = index;
                self.selection_started = Some(Instant::now());
            }
            axis.focus.focus(window, cx);
            cx.notify();
        }
    }

    pub(super) fn axis_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(last) = self.axes.len().checked_sub(1) else {
            return;
        };
        // TabControl.OnKeyDown handles these on the whole control, including
        // its selected content, after a focused child has declined the key.
        let next = match event.keystroke.key.as_str() {
            "home" => 0,
            "end" => last,
            "tab" if event.keystroke.modifiers.control => {
                if event.keystroke.modifiers.shift {
                    if self.selected == 0 {
                        last
                    } else {
                        self.selected - 1
                    }
                } else if self.selected == last {
                    0
                } else {
                    self.selected + 1
                }
            }
            // Original directional navigation is contained, rather than
            // cycling at either edge. Content controls handle their own arrows.
            "left" if self.axes[self.selected].focus.is_focused(window) => {
                self.selected.saturating_sub(1)
            }
            "right" if self.axes[self.selected].focus.is_focused(window) => {
                (self.selected + 1).min(last)
            }
            _ => return,
        };
        if next != self.selected {
            self.select_axis(next, window, cx);
            cx.stop_propagation();
        }
    }
}

#[derive(Clone, Copy)]
enum Status {
    Disabled,
    Enabled,
    Override,
    Bypass,
    Active,
}

impl Status {
    fn color(self, palette: Palette) -> Rgba {
        match self {
            Self::Disabled | Self::Bypass => palette.text(DISABLED, 0xffffff60),
            Self::Enabled => palette.tone(SUCCESS, 0x6ecc52),
            Self::Override | Self::Active => palette.tone(ERROR, 0xff4f52),
        }
    }

    fn caption(self) -> String {
        match self {
            Self::Disabled => tr().msg_common_disabled(),
            Self::Enabled => tr().msg_common_enabled(),
            Self::Override => tr().msg_axis_status_override(),
            Self::Bypass => tr().msg_axis_status_bypass(),
            Self::Active => tr().msg_axis_status_active(),
        }
    }

    fn tooltip_color(self) -> Rgba {
        match self {
            Self::Disabled | Self::Bypass => rgb(colors::GREY_50),
            Self::Enabled => rgb(0x6ecc52),
            Self::Override | Self::Active => rgb(0xff4f52),
        }
    }
}

fn statuses(axis: &AxisScript) -> [Status; 4] {
    use Status::{Active, Bypass, Disabled, Enabled, Override};
    let settings = &axis.settings;
    let limit = |enabled, active| {
        if active {
            Active
        } else if enabled {
            Enabled
        } else {
            Disabled
        }
    };
    [
        if settings.link_axis_has_priority {
            Override
        } else if settings.link_axis.is_some() {
            Enabled
        } else {
            Disabled
        },
        if settings.bypass_motion_provider {
            Bypass
        } else if axis.resource.is_some()
            && settings.selected_motion_provider.is_some()
            && settings.motion_provider_blend > 0.5
        {
            Override
        } else if settings
            .selected_motion_provider
            .as_ref()
            .is_some_and(|name| !name.trim().is_empty())
        {
            Enabled
        } else {
            Disabled
        },
        limit(settings.speed_limit_enabled, axis.state.is_speed_limited),
        limit(
            settings.smart_limit_input_axis.is_some(),
            axis.state.is_smart_limited,
        ),
    ]
}

struct StatusTooltip {
    player: WeakEntity<Player>,
    index: usize,
    _subscription: Option<Subscription>,
}

impl Render for StatusTooltip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let statuses = self
            .player
            .upgrade()
            .and_then(|player| player.read(cx).axes.get(self.index).map(statuses));
        div()
            .bg(rgb(colors::GREY_600))
            .font_family(crate::assets::FONT_FAMILY)
            .rounded(px(2.0))
            .p(px(8.0))
            .text_size(px(13.0))
            .line_height(px(15.0))
            .font_features(all_small_caps())
            .text_color(rgb(colors::GREY_50))
            .when_some(statuses, |tooltip, statuses| {
                let text = tr();
                tooltip.children(
                    [
                        text.msg_axis_status_link_axis(),
                        text.msg_axis_status_motion_provider(),
                        text.msg_axis_status_speed_limit(),
                        text.msg_axis_status_smart_limit(),
                    ]
                    .into_iter()
                    .zip(statuses)
                    .enumerate()
                    .map(|(index, (label, status))| {
                        div()
                            .flex()
                            .gap(px(3.0))
                            .when(index != 0, |line| line.mt(px(-5.0)))
                            .child(div().font_weight(FontWeight::BOLD).child(label))
                            .child(
                                div()
                                    .text_color(status.tooltip_color())
                                    .child(status.caption()),
                            )
                    }),
                )
            })
    }
}
