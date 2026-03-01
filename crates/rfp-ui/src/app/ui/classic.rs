//! The interface of the original application: stacked cards that switch to
//! two columns in a wide horizontal window.

use crate::app::theme::colors;
use gpui::{AnyElement, Context, IntoElement, Window, div, prelude::*, px, rgb};
use gpui_component::{ActiveTheme, TitleBar};

use super::{Placement, Shell, Surface};
use crate::app::{Player, TITLE_HEIGHT, information, plugins, shortcuts, theme, window_resize};

pub(in crate::app) struct Classic;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::app) enum Region {
    Title,
    Primary,
    Media,
    Axis,
    Output,
    Overlay,
}

impl Shell for Classic {
    type Region = Region;

    const REGIONS: &'static [Region] = &[
        Region::Title,
        Region::Primary,
        Region::Media,
        Region::Axis,
        Region::Output,
        Region::Overlay,
    ];

    fn place(surface: Surface) -> Placement<Region> {
        Placement::In(match surface {
            Surface::Commands => Region::Title,
            Surface::PluginViews | Surface::Source => Region::Primary,
            Surface::Media | Surface::Timeline | Surface::Markers => Region::Media,
            Surface::Axes | Surface::Values => Region::Axis,
            Surface::Outputs => Region::Output,
            Surface::Errors | Surface::Connect => Region::Overlay,
        })
    }
}

impl Player {
    fn classic_surface(
        &mut self,
        surface: Surface,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        Some(match surface {
            Surface::Commands => div()
                .flex()
                .items_center()
                .child(plugins::status_button(self.plugins.clone()))
                .child(shortcuts::settings_button(
                    self.shortcuts.clone(),
                    self.devices.clone(),
                    cx.entity().downgrade(),
                ))
                .child(information::button())
                .child(div().mx(px(8.0)).child(title_divider()))
                .into_any_element(),
            Surface::PluginViews => {
                if !self.plugins.read(cx).has_views() {
                    return None;
                }
                self.plugin_strip.clone().into_any_element()
            }
            Surface::Source => self.source(window, cx).into_any_element(),
            Surface::Media => self.media_controls(window, cx).into_any_element(),
            Surface::Timeline => div()
                .mt(px(6.0))
                .child(self.heatmap(true, cx))
                .into_any_element(),
            Surface::Markers => self.markers.clone().into_any_element(),
            Surface::Axes => self.axis_editor(window, cx).into_any_element(),
            Surface::Values => self.values(window, cx).into_any_element(),
            Surface::Outputs => self.outputs(window, cx).into_any_element(),
            Surface::Errors => return self.error_snackbar(cx).map(IntoElement::into_any_element),
            Surface::Connect => return self.connect_prompt(cx),
        })
    }

    fn classic_region(
        &mut self,
        region: Region,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        Classic::surfaces(region)
            .filter_map(|surface| self.classic_surface(surface, window, cx))
            .collect()
    }

    fn classic_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let script = div()
            .flex()
            .flex_col()
            .gap(px(20.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .children(self.classic_region(Region::Media, window, cx)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .children(self.classic_region(Region::Axis, window, cx)),
            );
        let primary = workspace_column().children(self.classic_region(Region::Primary, window, cx));
        let output = self.classic_region(Region::Output, window, cx);
        let content = if self.side_by_side(window_resize::content_width(window)) {
            div()
                .flex()
                .items_start()
                .child(primary.flex_1().min_w_0().pr(px(9.0)).children(output))
                .child(
                    workspace_column()
                        .flex_1()
                        .min_w_0()
                        .pr(px(9.0))
                        .pb(px(31.0))
                        .child(script),
                )
        } else {
            primary.child(script).children(output)
        };
        div()
            .id("workspace")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(
                div()
                    .relative()
                    .w_full()
                    .flex_shrink_0()
                    .child(content)
                    .child(self.workspace_size(cx)),
            )
            .into_any_element()
    }

    pub(in crate::app) fn classic(
        &mut self,
        root: gpui::Div,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let palette = theme::Palette::get(cx);
        let compact_title = window_resize::content_width(window) < px(480.0);
        let commands = self.classic_region(Region::Title, window, cx);
        let workspace = self.classic_workspace(window, cx);
        let overlay = self.classic_region(Region::Overlay, window, cx);
        root.size_full()
            .relative()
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
                            .min_w_0()
                            .text_size(px(14.0))
                            .when(!compact_title, |title| {
                                title.child(
                                    gpui::svg()
                                        .path("rfp/play.svg")
                                        .size(px(30.0))
                                        .text_color(palette.title_foreground()),
                                )
                            })
                            .child(div().truncate().child(crate::APP_NAME))
                            .when(!compact_title, |title| {
                                title.child(title_divider()).child(information::VERSION)
                            }),
                    )
                    .children(commands),
            )
            .child(workspace)
            .children(overlay)
            .into_any_element()
    }
}

fn workspace_column() -> gpui::Div {
    div()
        .pt(px(10.0))
        .px(px(11.0))
        .pb(px(11.0))
        .flex()
        .flex_col()
        .gap(px(20.0))
}

fn title_divider() -> gpui::Div {
    div().w(px(1.0)).h(px(24.0)).bg(rgb(colors::BLUE_GREY_100))
}
