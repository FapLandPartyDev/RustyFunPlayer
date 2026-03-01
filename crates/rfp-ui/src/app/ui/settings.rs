//! The Material 3 frame of the settings window. The pages are the classic
//! frame's pages; only the chrome around them differs, so both interfaces
//! offer the same settings.

use gpui::{
    Animation, AnimationExt, AnyElement, App, Div, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};
use gpui_component::{Icon, IconName};

use super::{
    material::{self, Type, motion, shape},
    style::Style,
};
use crate::app::shortcuts::SettingsPage;
use crate::i18n::tr;

/// The drawer icon of each page.
fn icon(page: SettingsPage) -> Icon {
    match page {
        SettingsPage::General => IconName::Settings.into(),
        SettingsPage::Interface => IconName::LayoutDashboard.into(),
        SettingsPage::Device => IconName::Cpu.into(),
        SettingsPage::Theme => IconName::Palette.into(),
        SettingsPage::Input => Icon::default().path("rfp/microsoft-xbox-controller.svg"),
        SettingsPage::Shortcut => Icon::default().path("rfp/keyboard-outline.svg"),
        SettingsPage::Funlink => Icon::default().path("rfp/link-variant.svg"),
        SettingsPage::Doctor => Icon::default().path("rfp/stethoscope.svg"),
        SettingsPage::WhatsNew => IconName::BookOpen.into(),
    }
}

type Select = std::rc::Rc<dyn Fn(SettingsPage, &mut Window, &mut App)>;

/// The classic theme only styles the classic interface; in the mixer every
/// color, the font and dark mode live on one Appearance page.
pub(in crate::app) const fn page(page: SettingsPage) -> SettingsPage {
    match page {
        SettingsPage::Theme => SettingsPage::Interface,
        page => page,
    }
}

fn label(page: SettingsPage) -> String {
    match page {
        SettingsPage::Interface => tr().msg_ui_settings_appearance(),
        page => page.label(),
    }
}

/// The window with a top app bar, a navigation drawer and the page.
pub(in crate::app) fn frame(
    selected: SettingsPage,
    body: AnyElement,
    managed: bool,
    on_select: impl Fn(SettingsPage, &mut Window, &mut App) + 'static,
    on_close: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let style = Style::get(cx);
    let scheme = style.scheme;
    let on_select: Select = std::rc::Rc::new(on_select);
    let drawer = SettingsPage::ALL
        .into_iter()
        .filter(|&page| self::page(page) == page)
        .map(|page| {
            let active = page == selected;
            let on_select = on_select.clone();
            let content = if active {
                scheme.on_secondary_container.hsla()
            } else {
                scheme.on_surface_variant.hsla()
            };
            div()
                .id(("settings-drawer", page as usize))
                .role(gpui::Role::Tab)
                .aria_selected(active)
                .aria_label(label(page))
                .flex()
                .items_center()
                .gap(px(8.0))
                .h(px(30.0))
                .px(px(8.0))
                .rounded(shape::SMALL)
                .cursor_pointer()
                .when(active, |item| item.bg(scheme.secondary_container.hsla()))
                .hover(|item| item.bg(scheme.on_surface.hsla().opacity(0.08)))
                .on_click(move |_, window, cx| on_select(page, window, cx))
                .child(icon(page).size(px(16.0)).text_color(content))
                .child(
                    Type::LabelLarge
                        .apply(div())
                        .text_color(if active {
                            scheme.on_secondary_container.hsla()
                        } else {
                            scheme.on_surface_variant.hsla()
                        })
                        .child(label(page)),
                )
        });
    let page = div()
        .id(("settings-page", selected as usize))
        .flex_1()
        .min_w_0()
        .h_full()
        .p(px(8.0))
        .overflow_scroll()
        .child(material::card(1, cx).w_full().overflow_hidden().child(body));
    let page = if cx.reduce_motion() {
        page.into_any_element()
    } else {
        page.with_animation(
            ("settings-page-enter", selected as usize),
            Animation::new(motion::MEDIUM2).with_easing(motion::emphasized_decelerate()),
            |page, progress| page.opacity(progress).mt(px(8.0 * (1.0 - progress))),
        )
        .into_any_element()
    };
    div()
        .size_full()
        .flex()
        .flex_col()
        .bg(style.background())
        .text_color(scheme.on_surface.hsla())
        .font_family(super::style::Interface::get(cx).font.clone())
        .text_size(px(13.0))
        .child(crate::app::window_header(
            px(44.0),
            style.background(),
            div()
                .flex()
                .flex_1()
                .items_center()
                .gap(px(12.0))
                .h(px(44.0))
                .flex_shrink_0()
                .pl(px(if cfg!(target_os = "macos") { 0.0 } else { 16.0 }))
                .pr(px(8.0))
                .child(
                    Type::TitleLarge
                        .apply(div())
                        .child(tr().msg_common_settings()),
                )
                .child(div().flex_1())
                .when(managed, |bar| {
                    bar.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .h(px(28.0))
                            .px(px(10.0))
                            .rounded(shape::SMALL)
                            .bg(scheme.error_container.hsla())
                            .text_color(scheme.on_error_container.hsla())
                            .child(Icon::new(IconName::TriangleAlert).size(px(16.0)))
                            .child(
                                Type::LabelLarge
                                    .apply(div())
                                    .truncate()
                                    .child(tr().msg_ui_settings_managed()),
                            ),
                    )
                })
                // macOS closes the window with its own red button.
                .when(!cfg!(target_os = "macos"), |bar| {
                    bar.child(
                        material::icon_button(
                            "settings-close",
                            IconName::Close,
                            tr().msg_ui_settings_close(),
                            false,
                            cx,
                        )
                        .on_click(move |_, window, cx| on_close(window, cx)),
                    )
                }),
        ))
        .child(
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .child(
                    div()
                        .id("settings-drawer")
                        .role(gpui::Role::TabList)
                        .aria_orientation(gpui::Orientation::Vertical)
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .w(px(180.0))
                        .flex_shrink_0()
                        .px(px(8.0))
                        .children(drawer),
                )
                .child(page),
        )
}
