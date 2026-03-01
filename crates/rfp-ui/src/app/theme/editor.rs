use crate::app::{theme::colors, widgets::choice::choice_items};
use std::{cell::Cell, rc::Rc};

use gpui::{
    Bounds, Context, FocusHandle, IntoElement, MouseButton, Pixels, Point, Render, Rgba, Window,
    canvas, div, hsla, linear_color_stop, linear_gradient, prelude::*, px, relative, rgb, rgba,
};
use gpui_component::{
    Disableable,
    button::{Button, ButtonVariants},
    menu::DropdownMenu,
    slider::{Slider, SliderEvent, SliderState},
};

use super::{Contrast, Palette, ThemeSettings, apply_theme, foreground};
use crate::app::widgets::toggle_switch;
use crate::i18n::tr;

pub(in crate::app) struct ThemeEditor {
    color: PickerColor,
    focus: FocusHandle,
    picker_bounds: Rc<Cell<Bounds<Pixels>>>,
    dragging: bool,
    hue: gpui::Entity<SliderState>,
    ratio: gpui::Entity<SliderState>,
}

impl ThemeEditor {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let settings = Palette::get(cx).saved;
        let color = PickerColor::from_rgb(settings.primary);
        let hue = cx.new(|_| {
            SliderState::new()
                .max(360.0)
                .step(1.0)
                .default_value(color.hue * 360.0)
        });
        let ratio = cx.new(|_| {
            SliderState::new()
                .min(1.0)
                .max(20.0)
                .step(0.1)
                .default_value(settings.contrast_ratio)
        });
        cx.subscribe(&hue, |this, _, event: &SliderEvent, cx| {
            let SliderEvent::Change(value) = event else {
                return;
            };
            this.color.hue = value.start() / 360.0;
            this.apply_color(cx);
        })
        .detach();
        cx.subscribe(&ratio, |this, _, event: &SliderEvent, cx| {
            let SliderEvent::Change(value) = event else {
                return;
            };
            this.update(cx, |settings| settings.contrast_ratio = value.start());
        })
        .detach();
        Self {
            color,
            focus: cx.focus_handle(),
            picker_bounds: Rc::default(),
            dragging: false,
            hue,
            ratio,
        }
    }

    fn update(&self, cx: &mut Context<Self>, update: impl FnOnce(&mut ThemeSettings)) {
        let mut settings = Palette::get(cx).saved;
        update(&mut settings);
        if settings != Palette::get(cx).saved {
            apply_theme(settings, cx);
        }
        cx.notify();
    }

    fn apply_color(&self, cx: &mut Context<Self>) {
        self.update(cx, |settings| settings.primary = self.color.rgb());
    }

    fn reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let defaults = ThemeSettings::default();
        self.color = PickerColor::from_rgb(defaults.primary);
        self.hue.update(cx, |state, cx| {
            state.set_value(self.color.hue * 360.0, window, cx);
        });
        self.ratio.update(cx, |state, cx| {
            state.set_value(defaults.contrast_ratio, window, cx);
        });
        self.update(cx, |settings| *settings = defaults);
    }

    fn pick_color(&mut self, point: Point<Pixels>, cx: &mut Context<Self>) {
        let bounds = self.picker_bounds.get();
        if bounds.size.width > px(0.0) && bounds.size.height > px(0.0) {
            self.color.saturation = ((point.x - bounds.left()) / bounds.size.width).clamp(0.0, 1.0);
            self.color.value =
                (1.0 - (point.y - bounds.top()) / bounds.size.height).clamp(0.0, 1.0);
            self.apply_color(cx);
        }
    }

    fn spectrum(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let bounds = self.picker_bounds.clone();
        div()
            .id("saturation-brightness")
            .track_focus(&self.focus)
            .role(gpui::Role::ColorWell)
            .aria_label(tr().msg_ui_theme_spectrum())
            .tab_stop(true)
            .focus(|frame| frame.border_1().border_color(rgb(colors::WHITE)))
            .flex_1()
            .min_h_0()
            .relative()
            .overflow_hidden()
            .bg(linear_gradient(
                90.0,
                linear_color_stop(rgb(colors::WHITE), 0.0),
                linear_color_stop(hsla(self.color.hue, 1.0, 0.5, 1.0), 1.0),
            ))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &gpui::MouseDownEvent, window, cx| {
                    this.focus.focus(window, cx);
                    this.dragging = true;
                    this.pick_color(event.position, cx);
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &gpui::MouseMoveEvent, _, cx| {
                if event.pressed_button != Some(MouseButton::Left) {
                    this.dragging = false;
                } else if this.dragging {
                    this.pick_color(event.position, cx);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.dragging = false),
            )
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _, cx| {
                let step = if event.keystroke.modifiers.shift {
                    0.1
                } else {
                    0.01
                };
                match event.keystroke.key.as_str() {
                    "left" => this.color.saturation = (this.color.saturation - step).max(0.0),
                    "right" => this.color.saturation = (this.color.saturation + step).min(1.0),
                    "down" => this.color.value = (this.color.value - step).max(0.0),
                    "up" => this.color.value = (this.color.value + step).min(1.0),
                    _ => return,
                }
                cx.stop_propagation();
                this.apply_color(cx);
            }))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .bg(linear_gradient(
                        180.0,
                        linear_color_stop(rgba(0x00000000), 0.0),
                        linear_color_stop(rgb(0x000000), 1.0),
                    ))
                    .child(
                        canvas(|_, _, _| (), move |area, (), _, _| bounds.set(area)).size_full(),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .left(relative(self.color.saturation))
                    .top(relative(1.0 - self.color.value))
                    .ml(px(-12.0))
                    .mt(px(-12.0))
                    .size(px(24.0))
                    .rounded_full()
                    .border_2()
                    .border_color(rgb(colors::WHITE)),
            )
    }

    fn hue_slider(&self) -> impl IntoElement {
        div()
            .h(px(36.0))
            .mx(px(8.0))
            .relative()
            .flex()
            .items_center()
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .h(px(8.0))
                    .rounded_full()
                    .overflow_hidden()
                    .flex()
                    .children((0..6).map(|sector| {
                        div().flex_1().h_full().bg(linear_gradient(
                            90.0,
                            linear_color_stop(hsla(sector as f32 / 6.0, 1.0, 0.5, 1.0), 0.0),
                            linear_color_stop(hsla((sector + 1) as f32 / 6.0, 1.0, 0.5, 1.0), 1.0),
                        ))
                    })),
            )
            .child(
                Slider::new(&self.hue)
                    .w_full()
                    .bg(rgba(0))
                    .text_color(hsla(self.color.hue, 1.0, 0.5, 1.0))
                    .accessibility_label(tr().msg_ui_theme_hue()),
            )
    }
}

impl Render for ThemeEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = Palette::get(cx);
        let settings = palette.saved;
        let editor = cx.entity().downgrade();
        let dark_editor = editor.clone();
        let adjustments_editor = editor.clone();
        let tr = tr();
        div()
            .id("theme-settings")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_shrink_0()
                    .bg(palette.panel())
                    .shadow_sm()
                    .child(
                        div().flex().h(px(36.0)).children(
                            [
                                (tr.msg_ui_theme_light(), palette.light),
                                (tr.msg_ui_theme_mid(), palette.mid),
                                (tr.msg_ui_theme_dark(), palette.dark),
                            ]
                            .map(|(label, color)| {
                                div()
                                    .flex_1()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .bg(color)
                                    .text_color(foreground(color))
                                    .child(label)
                            }),
                        ),
                    )
                    .child(
                        div()
                            .h(px(200.0))
                            .flex()
                            .flex_col()
                            .child(self.spectrum(cx))
                            .child(self.hue_slider()),
                    ),
            )
            .child(
                row(tr.msg_ui_theme_dark_mode_label()).child(
                    toggle_switch(cx, "dark-mode", tr.msg_ui_theme_dark_mode(), settings.dark)
                        .on_change(move |dark, _, _, cx| {
                            let _ = dark_editor.update(cx, |editor, cx| {
                                editor.update(cx, |settings| settings.dark = dark);
                            });
                        }),
                ),
            )
            .child(
                row(tr.msg_ui_theme_adjustments_label()).child(
                    toggle_switch(
                        cx,
                        "color-adjustments",
                        tr.msg_ui_theme_adjustments(),
                        settings.adjust_colors,
                    )
                    .on_change(move |enabled, _, _, cx| {
                        let _ = adjustments_editor.update(cx, |editor, cx| {
                            editor.update(cx, |settings| settings.adjust_colors = enabled);
                        });
                    }),
                ),
            )
            .child(
                row(tr.msg_ui_theme_contrast_label()).child(
                    Button::new("theme-contrast")
                        .text()
                        .flex_1()
                        .h(px(24.0))
                        .justify_start()
                        .border_b_1()
                        .border_color(palette.tone(0xababab, 0x707070))
                        .disabled(!settings.adjust_colors)
                        .label(settings.contrast.label())
                        .dropdown_menu(move |menu, _, _| {
                            let editor = editor.clone();
                            choice_items(
                                menu,
                                Contrast::ALL.map(|contrast| (contrast, contrast.label())),
                                |_| false,
                                move |contrast, _, cx| {
                                    let _ = editor.update(cx, |editor, cx| {
                                        editor.update(cx, |settings| settings.contrast = contrast);
                                    });
                                },
                            )
                        }),
                ),
            )
            .child(
                row(tr.msg_ui_theme_contrast_ratio_label()).child(
                    Slider::new(&self.ratio)
                        .flex_1()
                        .bg(palette.mid)
                        .text_color(palette.mid)
                        .disabled(!settings.adjust_colors)
                        .accessibility_label(tr.msg_ui_theme_contrast_ratio()),
                ),
            )
            .child(
                Button::new("reset-theme")
                    .outline()
                    .mt(px(10.0))
                    .h(px(24.0))
                    .w(px(100.0))
                    .mx_auto()
                    .label(tr.msg_common_reset())
                    .on_click(cx.listener(|this, _, window, cx| this.reset(window, cx))),
            )
    }
}

fn row(label: String) -> gpui::Div {
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .h(px(20.0))
        .gap(px(10.0))
        .child(label)
}

#[derive(Clone, Copy)]
struct PickerColor {
    hue: f32,
    saturation: f32,
    value: f32,
}

impl PickerColor {
    fn from_rgb(color: u32) -> Self {
        let color = rgb(color);
        let value = color.r.max(color.g).max(color.b);
        let chroma = value - color.r.min(color.g).min(color.b);
        let hsl: gpui::Hsla = color.into();
        Self {
            hue: hsl.h,
            saturation: if value == 0.0 { 0.0 } else { chroma / value },
            value,
        }
    }

    fn rgb(self) -> u32 {
        let light = self.value * (1.0 - self.saturation * 0.5);
        let saturation = if !(0.0..1.0).contains(&light) || light == 0.0 {
            0.0
        } else {
            (self.value - light) / light.min(1.0 - light)
        };
        let color = Rgba::from(hsla(self.hue % 1.0, saturation, light, 1.0));
        let byte = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u32;
        (byte(color.r) << 16) | (byte(color.g) << 8) | byte(color.b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picking_keeps_all_rgb_channels_and_accepts_spectrum_edges() {
        for color in [
            0, 0xffffff, 0xff0000, 0x00ff00, 0x0000ff, 0x718792, 0x123456,
        ] {
            assert_eq!(PickerColor::from_rgb(color).rgb(), color);
        }
        assert_eq!(
            PickerColor {
                hue: 1.0,
                saturation: 1.0,
                value: 1.0
            }
            .rgb(),
            0xff0000
        );
        assert_eq!(
            PickerColor {
                hue: 0.8,
                saturation: 1.0,
                value: 0.0
            }
            .rgb(),
            0
        );
    }
}
