//! The script file selector: catalog candidates per axis and their menu.

use std::sync::Arc;

use gpui::{Context, IntoElement, StyleRefinement, WeakEntity, div, prelude::*, px, rgb};
use gpui_component::{
    Icon, IconName,
    button::{Button, ButtonVariants},
    menu::{DropdownMenu, PopupMenuItem},
};
use rfp_adapters::script_directory::LocalScriptGroup;
use rfp_core::{axis::AxisId, script::Resource};

use super::{CatalogExtended, describes, group_color};
use crate::app::{Player, display_text, theme::colors};
use crate::i18n::tr;

fn script_label(resource: Option<&Resource>, color: Option<u32>) -> impl IntoElement + use<> {
    let origin = resource.map(|resource| &resource.origin);
    let directory = origin
        .and_then(|origin| origin.source.as_ref())
        .map(display_text);
    let name = origin
        .and_then(|origin| origin.name.as_ref())
        .map(display_text);
    div()
        .flex()
        .flex_1()
        .min_w_0()
        .items_center()
        .gap(px(6.0))
        .when_some(color, |row, color| {
            row.child(
                div()
                    .w(px(5.0))
                    .h(px(27.0))
                    .flex_shrink_0()
                    .rounded(px(2.0))
                    .bg(rgb(color)),
            )
        })
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .justify_center()
                .when_some(directory, |row, directory| {
                    row.child(
                        div()
                            .text_size(px(10.0))
                            .line_height(px(11.0))
                            .text_color(rgb(colors::INACTIVE))
                            .truncate()
                            .child(directory),
                    )
                })
                .when_some(name, |row, name| {
                    row.child(
                        div()
                            .text_size(px(13.0))
                            .line_height(px(16.0))
                            .text_color(rgb(0x383838))
                            .truncate()
                            .child(name),
                    )
                }),
        )
}

#[derive(Clone)]
struct CandidateMenu {
    owner: WeakEntity<Player>,
    revision: u64,
    axis_index: usize,
    axis: AxisId,
}

impl CandidateMenu {
    fn items(
        &self,
        groups: &[LocalScriptGroup],
        start: usize,
        selected: Option<&Resource>,
    ) -> Vec<PopupMenuItem> {
        let mut items = Vec::new();
        for (group_index, group) in groups.iter().enumerate().skip(start) {
            let Some(scripts) = group.scripts.get(&self.axis) else {
                continue;
            };
            let color = group_color(group, group_index);
            let axes: gpui::SharedString = group
                .scripts
                .keys()
                .map(AxisId::to_string)
                .collect::<Vec<_>>()
                .join(" ")
                .into();
            for script in scripts {
                let chosen = describes(selected, script);
                let label = script
                    .origin
                    .name
                    .as_ref()
                    .map(display_text)
                    .unwrap_or_default();
                let script = Arc::clone(script);
                let displayed = script.clone();
                let key = group.key.clone();
                let element_axes = axes.clone();
                let menu = self.clone();
                items.push(
                    PopupMenuItem::element(move |_, _| {
                        div()
                            .h(px(34.0))
                            .mx(px(-5.0))
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .when(chosen, |row| row.bg(rgb(0xd1d1d1)))
                            .child(script_label(Some(&displayed), color))
                            .child(
                                div()
                                    .pl(px(5.0))
                                    .max_w(px(112.0))
                                    .flex_shrink_0()
                                    .text_size(px(10.0))
                                    .text_color(rgb(0x555555))
                                    .truncate()
                                    .child(element_axes.clone()),
                            )
                    })
                    .element_accessibility_label(tr().msg_library_script_choice(label, &axes))
                    .on_click(move |_, _, cx| {
                        let _ = menu.owner.update(cx, |player, cx| {
                            player.choose_catalog_script(
                                menu.revision,
                                menu.axis_index,
                                &key,
                                &script,
                                cx,
                            );
                        });
                    }),
                );
            }
        }
        items
    }
}

impl Player {
    /// Whether a library search found script files for an axis.
    pub(in crate::app) fn has_script_candidates(&self, axis: AxisId) -> bool {
        self.script_catalog.as_ref().is_some_and(|catalog| {
            catalog
                .groups
                .iter()
                .any(|group| group.scripts.contains_key(&axis))
        })
    }

    pub(in crate::app) fn script_file_selector(&self, cx: &Context<Self>) -> impl IntoElement {
        let axis = &self.axes[self.selected];
        let axis_index = self.selected;
        let id = axis.id;
        let selected = axis.resource.clone();
        let groups = self
            .script_catalog
            .as_ref()
            .map(|catalog| Arc::clone(&catalog.groups));
        let has_candidates = groups
            .as_ref()
            .is_some_and(|groups| groups.iter().any(|group| group.scripts.contains_key(&id)));
        let color = groups.as_ref().and_then(|groups| {
            groups.iter().enumerate().find_map(|(index, group)| {
                group.scripts.get(&id).filter(|scripts| {
                    scripts
                        .iter()
                        .any(|candidate| describes(selected.as_deref(), candidate))
                })?;
                group_color(group, index)
            })
        });
        let can_clear = selected.is_some() && !axis.settings.lock_script;
        let can_select = self.pending_media.is_none()
            && !self.repository_catalog_needs_search()
            && has_candidates
            && !axis.settings.has_script_link_priority()
            && (!axis.settings.lock_script || selected.is_none());
        let groups = groups.filter(|_| can_select);
        let catalog_state = self
            .script_catalog
            .as_ref()
            .map(|catalog| (catalog.revision, catalog.streaming));
        let owner = cx.entity().downgrade();
        let selection = script_label(selected.as_deref(), color);
        div()
            .flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .relative()
            .items_center()
            .border_b(px(if can_select { 2.0 } else { 1.0 }))
            .border_color(rgb(if can_select {
                colors::BLUE_GREY_400
            } else {
                colors::GREY_600
            }))
            .map(|row| {
                let Some((groups, (revision, streaming))) = groups.zip(catalog_state) else {
                    return row.child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .when(can_clear, |row| row.pr(px(18.0)))
                            .child(selection),
                    );
                };
                let trigger = if selected.is_some() {
                    "script-candidates"
                } else {
                    "empty-script-candidates"
                };
                row.child(
                    Button::new((trigger, axis_index))
                        .text()
                        .px_0()
                        .h_full()
                        .w_full()
                        .min_w_0()
                        .cursor_pointer()
                        .accessibility_label(tr().msg_library_choose_script())
                        .child(selection)
                        .when(can_clear, |button| {
                            button.child(div().w(px(18.0)).flex_shrink_0())
                        })
                        .child(
                            Icon::new(IconName::ChevronDown)
                                .size(px(12.0))
                                .flex_shrink_0(),
                        )
                        .dropdown_menu(move |mut menu, window, cx| {
                            let width = (window.viewport_size().width - px(98.0)).max(px(150.0));
                            menu = menu.min_w(width).max_w(width).scrollable(true);
                            let candidates = CandidateMenu {
                                owner: owner.clone(),
                                revision,
                                axis_index,
                                axis: id,
                            };
                            let player = owner.upgrade();
                            let (groups, streaming) = player
                                .as_ref()
                                .and_then(|player| player.read(cx).script_catalog.as_ref())
                                .filter(|catalog| catalog.revision == revision)
                                .map_or_else(
                                    || (groups.clone(), streaming),
                                    |catalog| (catalog.groups.clone(), catalog.streaming),
                                );
                            for item in candidates.items(&groups, 0, selected.as_deref()) {
                                menu = menu.item(item);
                            }
                            if streaming && let Some(player) = player {
                                let mut shown_groups = groups.len();
                                menu = menu.with_subscription(cx.subscribe_in(
                                    &player,
                                    window,
                                    move |menu, player, change: &CatalogExtended, _, cx| {
                                        let player = player.read(cx);
                                        if change.revision == candidates.revision
                                            && player.selected == candidates.axis_index
                                            && let Some(catalog) = &player.script_catalog
                                            && catalog.revision == candidates.revision
                                            && !catalog.refreshing
                                        {
                                            let selected =
                                                player.axes[player.selected].resource.as_deref();
                                            let items = candidates.items(
                                                &catalog.groups,
                                                shown_groups,
                                                selected,
                                            );
                                            shown_groups = catalog.groups.len();
                                            menu.extend_items(items, cx);
                                        }
                                    },
                                ));
                            }
                            menu
                        })
                        .trigger_style(StyleRefinement::default().w_full().h_full()),
                )
            })
            .when(can_clear, |row| {
                row.child(
                    Button::new("clear-selected-script")
                        .text()
                        .absolute()
                        .right(px(if can_select { 12.0 } else { 0.0 }))
                        .top(px(5.0))
                        .size(px(18.0))
                        .p_0()
                        .accessibility_label(tr().msg_library_clear_script())
                        .tooltip(tr().msg_library_clear_script())
                        .child(
                            div()
                                .size(px(14.0))
                                .rounded_full()
                                .bg(rgb(0x696969))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    Icon::default()
                                        .path("rfp/close.svg")
                                        .size(px(11.0))
                                        .text_color(rgb(colors::WHITE)),
                                ),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.selected == axis_index {
                                this.clear_script(cx);
                            }
                        })),
                )
            })
    }
}
