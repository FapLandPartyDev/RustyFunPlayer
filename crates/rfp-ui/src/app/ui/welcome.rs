//! The first start page: a profile without a layout chooses between the
//! classic and the mixer interface, each shown as a small drawn preview.

use gpui::{
    AnyElement, BoxShadow, ClickEvent, Context, Div, ElementId, Entity, FontWeight, Hsla,
    InteractiveElement, IntoElement, ParentElement, Rgba, SharedString, StatefulInteractiveElement,
    Styled, Window, div, point, prelude::FluentBuilder, px, rgb,
};
use gpui_base::motion::transition;
use gpui_component::{
    ActiveTheme, TitleBar,
    button::{Button, ButtonCustomVariant, ButtonVariants},
};

use super::{InterfaceStyle, material::motion, style::Style};
use crate::app::{Player, TITLE_HEIGHT, theme, theme::colors};
use crate::i18n::tr;

/// Below this width the two choices stack instead of sitting side by side.
const SIDE_BY_SIDE_WIDTH: f32 = 820.0;
const PREVIEW_HEIGHT: f32 = 300.0;
/// Heatmap colors from slow to fast motion.
const HEAT: [u32; 5] = [0x1e88e5, 0x43a047, 0xfdd835, 0xfb8c00, 0xe53935];
const HEATMAP: [usize; 18] = [0, 1, 1, 2, 3, 2, 1, 0, 0, 1, 2, 3, 4, 4, 3, 2, 1, 1];
const AXES: [&str; 6] = ["L0", "L1", "L2", "R0", "R1", "R2"];

impl Player {
    /// Applies the layout chosen on the first start page.
    fn choose_layout(
        &mut self,
        style: InterfaceStyle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut settings = super::Interface::get(cx).settings.clone();
        settings.style = style;
        self.set_interface(settings, window, cx);
    }

    pub(in crate::app) fn welcome(
        &mut self,
        root: Div,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tr = tr();
        let palette = theme::Palette::get(cx);
        let side_by_side = window.viewport_size().width >= px(SIDE_BY_SIDE_WIDTH);
        let classic = hover(InterfaceStyle::Classic, window, cx);
        let mixer = hover(InterfaceStyle::Modern, window, cx);
        let choices = div()
            .flex()
            .gap(px(20.0))
            .when(!side_by_side, Div::flex_col)
            .child(Self::choice(
                InterfaceStyle::Classic,
                tr.msg_ui_welcome_classic_tagline(),
                vec![
                    tr.msg_ui_welcome_classic_point_panels(),
                    tr.msg_ui_welcome_classic_point_window(),
                    tr.msg_ui_welcome_classic_point_axes(),
                    tr.msg_ui_welcome_classic_point_settings(),
                    tr.msg_ui_welcome_classic_point_theme(),
                ],
                classic_preview(palette, classic.1),
                tr.msg_ui_welcome_use_classic(),
                classic,
                cx,
            ))
            .child(Self::choice(
                InterfaceStyle::Modern,
                tr.msg_ui_welcome_mixer_tagline(),
                vec![
                    tr.msg_ui_welcome_mixer_point_window(),
                    tr.msg_ui_welcome_mixer_point_transport(),
                    tr.msg_ui_welcome_mixer_point_strips(),
                    tr.msg_ui_welcome_mixer_point_device(),
                    tr.msg_ui_welcome_mixer_point_pages(),
                    tr.msg_ui_welcome_mixer_point_theme(),
                ],
                mixer_preview(super::Interface::get(cx).style, mixer.1),
                tr.msg_ui_welcome_use_mixer(),
                mixer,
                cx,
            ));
        root.size_full()
            .flex()
            .flex_col()
            .bg(palette.workspace())
            .text_color(cx.theme().foreground)
            .text_size(px(13.0))
            .child(
                TitleBar::new()
                    .h(TITLE_HEIGHT)
                    .when(!cfg!(target_os = "macos"), |bar| bar.pl(px(9.0)))
                    .border_b_0()
                    .bg(palette.dark)
                    .text_color(palette.title_foreground())
                    .child(
                        div()
                            .flex()
                            .h_full()
                            .items_center()
                            .gap(px(8.0))
                            .text_size(px(14.0))
                            .child(
                                gpui::svg()
                                    .path("rfp/play.svg")
                                    .size(px(30.0))
                                    .text_color(palette.title_foreground()),
                            )
                            .child(crate::APP_NAME),
                    ),
            )
            .child(
                div()
                    .id("first-start")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .px(px(28.0))
                            .pt(px(22.0))
                            .pb(px(28.0))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(palette.mid)
                                    .child(tr.msg_ui_welcome_kicker()),
                            )
                            .child(
                                div()
                                    .text_size(px(22.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(tr.msg_ui_welcome_heading()),
                            )
                            .child(
                                div()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(tr.msg_ui_welcome_intro()),
                            )
                            .child(div().pt(px(14.0)).child(choices)),
                    ),
            )
            .into_any_element()
    }

    fn choice(
        style: InterfaceStyle,
        tagline: String,
        points: Vec<String>,
        preview: Div,
        action: String,
        (hovered, progress): (Entity<bool>, f32),
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let palette = theme::Palette::get(cx);
        let scheme = super::Interface::get(cx).style.scheme;
        // Each choice wears the accent of its own layout.
        let (key, accent, on_accent) = match style {
            InterfaceStyle::Modern => ("modern", scheme.primary.hsla(), scheme.on_primary.hsla()),
            InterfaceStyle::Classic | InterfaceStyle::Unset => {
                ("classic", palette.dark, palette.title_foreground())
            }
        };
        let pick = cx.listener(move |player, _: &ClickEvent, window, cx| {
            player.choose_layout(style, window, cx);
        });
        // A hovered card lifts, casts a deeper shadow and takes its accent.
        div()
            .id(SharedString::from(format!("first-start-card-{key}")))
            .flex_1()
            .min_w_0()
            .relative()
            .top(px(-4.0 * progress))
            .flex()
            .flex_col()
            .bg(palette.panel())
            .border_1()
            .border_color(mix(cx.theme().border, accent, progress))
            .rounded(px(8.0))
            .shadow(vec![BoxShadow {
                color: gpui::black().opacity(0.06 + 0.2 * progress),
                offset: point(px(0.0), px(1.0 + 9.0 * progress)),
                blur_radius: px(3.0 + 21.0 * progress),
                spread_radius: px(0.0),
                inset: false,
            }])
            .overflow_hidden()
            .cursor_pointer()
            .on_hover(cx.listener(move |_, entered: &bool, _, cx| {
                hovered.update(cx, |hovered, _| *hovered = *entered);
                cx.notify();
            }))
            .on_click(cx.listener(move |player, _: &ClickEvent, window, cx| {
                player.choose_layout(style, window, cx);
            }))
            .child(
                preview
                    .h(px(PREVIEW_HEIGHT))
                    .border_b_1()
                    .border_color(cx.theme().border),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .gap(px(10.0))
                    .p(px(16.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(17.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(style.label()),
                            )
                            .child(div().text_color(cx.theme().muted_foreground).child(tagline)),
                    )
                    .child(div().flex().flex_col().flex_1().gap(px(5.0)).children(
                        points.into_iter().map(|point| {
                            div()
                                .flex()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .mt(px(6.0))
                                        .flex_none()
                                        .size(px(5.0))
                                        .rounded_full()
                                        .bg(palette.mid),
                                )
                                .child(div().min_w_0().child(point))
                        }),
                    ))
                    .child(
                        div().pt(px(4.0)).child(
                            Button::new(SharedString::from(format!("first-start-{key}")))
                                .custom(
                                    ButtonCustomVariant::new(cx)
                                        .color(accent)
                                        .foreground(on_accent)
                                        .hover(accent.opacity(0.88))
                                        .active(accent.opacity(0.76)),
                                )
                                .bg(accent)
                                .text_color(on_accent)
                                .h(px(34.0))
                                .rounded(px(6.0))
                                .w_full()
                                .label(action)
                                .on_click(pick),
                        ),
                    ),
            )
    }
}

/// Whether the pointer is over a choice, and its eased hover progress.
fn hover(
    style: InterfaceStyle,
    window: &mut Window,
    cx: &mut Context<Player>,
) -> (Entity<bool>, f32) {
    let id = ElementId::from(SharedString::from(format!("first-start-hover-{style:?}")));
    let hovered = window.use_keyed_state(id.clone(), cx, |_, _| false);
    let target = if *hovered.read(cx) { 1.0_f32 } else { 0.0 };
    let progress = transition(
        (id, "progress"),
        target,
        motion::tween(motion::MEDIUM2, motion::emphasized()),
        window,
        cx,
    );
    (hovered, progress)
}

fn mix(from: Hsla, to: Hsla, amount: f32) -> Hsla {
    let (from, to) = (Rgba::from(from), Rgba::from(to));
    let at = |a: f32, b: f32| a + (b - a) * amount;
    Rgba {
        r: at(from.r, to.r),
        g: at(from.g, to.g),
        b: at(from.b, to.b),
        a: at(from.a, to.a),
    }
    .into()
}

fn block(width: f32, height: f32, color: impl Into<Hsla>) -> Div {
    div()
        .flex_none()
        .w(px(width))
        .h(px(height))
        .rounded(px(height.min(4.0) / 2.0))
        .bg(color.into())
}

fn dot(size: f32, color: impl Into<Hsla>) -> Div {
    block(size, size, color).rounded_full()
}

fn tiny(text: &'static str, color: impl Into<Hsla>) -> Div {
    div()
        .text_size(px(7.0))
        .line_height(px(9.0))
        .text_color(color.into())
        .child(text)
}

fn heatmap(height: f32) -> Div {
    div()
        .flex()
        .h(px(height))
        .rounded(px(2.0))
        .overflow_hidden()
        .children(
            HEATMAP
                .iter()
                .map(|&heat| div().flex_1().h_full().bg(rgb(HEAT[heat]))),
        )
}

/// A preview window's shadow, deeper as it lifts.
fn lifted_shadow(lift: f32) -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: gpui::black().opacity(0.25 + 0.2 * lift),
        offset: point(px(0.0), px(3.0 + 9.0 * lift)),
        blur_radius: px(6.0 + 18.0 * lift),
        spread_radius: px(0.0),
        inset: false,
    }]
}

/// A stage that both previews draw their windows on.
fn stage() -> Div {
    div()
        .w_full()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(18.0))
        .bg(rgb(0x5d6d75))
}

fn caption(text: String) -> Div {
    div()
        .text_size(px(11.0))
        .text_color(rgb(colors::WHITE))
        .child(text)
}

/// The original layout: stacked cards in a narrow window, two columns in
/// a horizontal one.
fn classic_preview(palette: theme::Palette, lift: f32) -> Div {
    let tr = tr();
    let ink = palette.ink();
    let muted = rgb(colors::GREY_500);
    let window = |columns: bool, width: f32| {
        let card = || {
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .px(px(5.0))
                .py(px(4.0))
                .bg(palette.panel())
                .rounded(px(2.0))
                .shadow_sm()
        };
        let add_and_settings = || {
            div()
                .flex()
                .justify_end()
                .gap(px(4.0))
                .child(dot(6.0, ink))
                .child(dot(6.0, ink))
        };
        let source = card().child(add_and_settings());
        let media = card()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .children((0..5).map(|_| block(6.0, 6.0, ink)))
                    .child(div().flex_1())
                    .child(dot(7.0, rgb(colors::ACTIVE)))
                    .child(dot(7.0, muted)),
            )
            .child(heatmap(10.0));
        let axes = card()
            .child(
                div()
                    .flex()
                    .gap(px(5.0))
                    .children(AXES.iter().enumerate().map(|(index, code)| {
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(1.0))
                            .child(tiny(code, if index == 0 { ink } else { muted }))
                            .child(block(
                                10.0,
                                1.5,
                                if index == 0 {
                                    palette.mid
                                } else {
                                    rgb(colors::RULE).into()
                                },
                            ))
                    })),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .children((0..6).map(|_| block(6.0, 6.0, ink)))
                    .child(dot(6.0, rgb(colors::ACTIVE)))
                    .child(div().flex_1())
                    .child(block(18.0, 3.0, muted)),
            );
        let values = card().child(
            div()
                .flex()
                .items_center()
                .child(block(30.0, 3.0, ink))
                .child(div().flex_1())
                .child(block(5.0, 3.0, ink)),
        );
        let outputs = card().child(add_and_settings());
        let column = || div().flex_1().min_w_0().flex().flex_col().gap(px(5.0));
        let body = div().flex().gap(px(5.0)).p(px(5.0)).bg(palette.workspace());
        let body = if columns {
            body.child(column().child(source).child(media))
                .child(column().child(axes).child(values).child(outputs))
        } else {
            body.child(
                column()
                    .child(source)
                    .child(media)
                    .child(axes)
                    .child(values)
                    .child(outputs),
            )
        };
        div()
            .w(px(width))
            .relative()
            .top(px(-6.0 * lift))
            .flex()
            .flex_col()
            .rounded(px(3.0))
            .overflow_hidden()
            .shadow(lifted_shadow(lift))
            .child(
                div()
                    .h(px(14.0))
                    .px(px(5.0))
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .bg(palette.dark)
                    .child(block(6.0, 6.0, palette.title_foreground()))
                    .child(block(30.0, 3.0, palette.title_foreground()))
                    .child(div().flex_1())
                    .children((0..3).map(|_| dot(5.0, palette.title_foreground()))),
            )
            .child(body)
    };
    let labeled = |window: Div, label: String| {
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6.0))
            .child(window)
            .child(caption(label))
    };
    stage()
        .gap(px(18.0 + 14.0 * lift))
        .child(labeled(
            window(false, 170.0),
            tr.msg_ui_welcome_preview_vertical(),
        ))
        .child(labeled(
            window(true, 330.0),
            tr.msg_ui_welcome_preview_horizontal(),
        ))
}

/// The mixer console: side navigation, the transport on top, one channel
/// strip per axis beside the 3D device view, in the Material colors it uses.
fn mixer_preview(style: Style, lift: f32) -> Div {
    let scheme = style.scheme;
    let on_surface = scheme.on_surface.hsla();
    let variant = scheme.on_surface_variant.hsla();
    let strip = |index: usize, code: &'static str| {
        let (low, high, live) = [
            (0.1, 0.9, 0.62),
            (0.3, 0.7, 0.45),
            (0.2, 0.8, 0.3),
            (0.35, 0.65, 0.5),
            (0.15, 0.85, 0.7),
            (0.25, 0.75, 0.4),
        ][index];
        // Hovering plays the console: positions and speeds move.
        let live = (live + [0.3, -0.25, 0.35, -0.2, 0.2, -0.3][index] * lift).clamp(0.0, 1.0);
        let color = style.axis_color(index);
        let lit = (([7, 3, 5, 2, 6, 4][index] as f32)
            + [3.0, 4.0, -2.0, 5.0, -3.0, 3.0][index] * lift)
            .round()
            .clamp(0.0, 10.0) as usize;
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(4.0))
            .pb(px(5.0))
            .rounded(px(4.0))
            .border_t_2()
            .border_color(color)
            .bg(scheme.surface_container_high.hsla())
            .child(
                div()
                    .pt(px(3.0))
                    .text_size(px(7.0))
                    .line_height(px(9.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(color)
                    .child(code),
            )
            .child(block(16.0, 3.0, variant))
            .child(
                div()
                    .flex()
                    .gap(px(3.0))
                    .h(px(104.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .h_full()
                            .justify_end()
                            .children((0..10).rev().map(|segment| {
                                block(
                                    3.0,
                                    8.0,
                                    if segment < lit {
                                        color
                                    } else {
                                        scheme.surface_container_highest.hsla()
                                    },
                                )
                            })),
                    )
                    .child(
                        div()
                            .relative()
                            .w(px(12.0))
                            .h_full()
                            .rounded(px(3.0))
                            .bg(scheme.surface_container_highest.hsla())
                            .child(
                                div()
                                    .absolute()
                                    .left_0()
                                    .right_0()
                                    .top(gpui::relative(1.0 - high))
                                    .bottom(gpui::relative(low))
                                    .rounded(px(3.0))
                                    .bg(color.opacity(0.35)),
                            )
                            .children([high, low].map(|edge| {
                                div()
                                    .absolute()
                                    .left(px(-2.0))
                                    .w(px(16.0))
                                    .h(px(3.0))
                                    .top(gpui::relative(1.0 - edge))
                                    .rounded(px(1.0))
                                    .bg(on_surface)
                            }))
                            .child(
                                div()
                                    .absolute()
                                    .left_0()
                                    .right_0()
                                    .h(px(2.0))
                                    .top(gpui::relative(1.0 - (low + (high - low) * live)))
                                    .bg(color),
                            ),
                    ),
            )
            .child(block(18.0, 3.0, variant))
            .child(
                div()
                    .flex()
                    .gap(px(3.0))
                    .children((0..3).map(|_| dot(4.0, variant))),
            )
    };
    let navigation = div()
        .w(px(58.0))
        .flex()
        .flex_col()
        .gap(px(3.0))
        .p(px(4.0))
        .children((0..3).map(|index| {
            let selected = index == 0;
            let content = if selected {
                scheme.on_secondary_container.hsla()
            } else {
                variant
            };
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .h(px(12.0))
                .px(px(4.0))
                .rounded(px(3.0))
                .when(selected, |item| item.bg(scheme.secondary_container.hsla()))
                .child(block(6.0, 6.0, content))
                .child(block([22.0, 18.0, 24.0][index], 3.0, content))
        }));
    let transport = div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .p(px(5.0))
        .rounded(px(5.0))
        .bg(scheme.surface_container.hsla())
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(
                    div()
                        .size(px(14.0))
                        .rounded(px(3.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(scheme.primary_container.hsla())
                        .child(dot(5.0, scheme.on_primary_container.hsla())),
                )
                .child(block(34.0, 4.0, on_surface))
                .child(div().flex_1())
                .child(block(26.0, 7.0, scheme.surface_container_highest.hsla()))
                .children((0..5).map(|_| dot(5.0, variant))),
        )
        .child(heatmap(9.0));
    // A cylinder above a floor grid, as the device view draws the receiver.
    let device =
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                div()
                    .flex_1()
                    .relative()
                    .rounded(px(4.0))
                    .bg(scheme.surface_container_low.hsla())
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .child(div().w(px(1.0)).h(px(14.0)).bg(variant))
                    .child(
                        div()
                            .flex()
                            .w(px(26.0))
                            .h(px(34.0))
                            .rounded(px(5.0))
                            .overflow_hidden()
                            .child(div().flex_1().bg(style.axis_color(0)))
                            .child(div().w(px(8.0)).bg(style.axis_color(3))),
                    )
                    .child(div().w(px(1.0)).h(px(10.0)).bg(variant))
                    .child(
                        div()
                            .w(px(90.0))
                            .h(px(22.0))
                            .flex()
                            .flex_col()
                            .justify_between()
                            .children((0..4).map(|_| {
                                div().h(px(1.0)).w_full().bg(scheme.outline_variant.hsla())
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(4.0))
                    .children((0..AXES.len()).map(|index| {
                        div()
                            .flex()
                            .items_center()
                            .gap(px(2.0))
                            .child(dot(4.0, style.axis_color(index)))
                            .child(block(12.0, 3.0, variant))
                    })),
            );
    let window =
        div()
            .w(px(520.0))
            .flex()
            .flex_col()
            .rounded(px(6.0))
            .overflow_hidden()
            .shadow_md()
            .bg(scheme.surface.hsla())
            .border_1()
            .border_color(scheme.outline_variant.hsla())
            .child(
                div()
                    .h(px(20.0))
                    .px(px(6.0))
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .border_b_1()
                    .border_color(scheme.outline_variant.hsla())
                    .child(block(34.0, 4.0, on_surface))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(3.0))
                            .h(px(11.0))
                            .px(px(4.0))
                            .rounded(px(2.0))
                            .border_1()
                            .border_color(scheme.outline.hsla())
                            .child(dot(3.0, variant))
                            .child(block(26.0, 3.0, on_surface)),
                    )
                    .child(block(34.0, 11.0, scheme.surface_container_high.hsla()))
                    .child(div().flex_1())
                    .child(dot(4.0, variant))
                    .child(block(30.0, 3.0, variant))
                    .children((0..3).map(|_| dot(5.0, variant))),
            )
            .child(
                div().flex().child(navigation).child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(5.0))
                        .p(px(5.0))
                        .child(transport)
                        .child(
                            div()
                                .flex()
                                .gap(px(5.0))
                                .p(px(5.0))
                                .rounded(px(5.0))
                                .bg(scheme.surface_container.hsla())
                                .child(div().w(px(250.0)).flex().gap(px(3.0)).children(
                                    AXES.iter().enumerate().map(|(i, code)| strip(i, code)),
                                ))
                                .child(device),
                        ),
                ),
            );
    stage().child(window)
}
