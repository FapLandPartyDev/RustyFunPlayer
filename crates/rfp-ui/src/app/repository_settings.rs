//! Native editor for the local script repository and its directory libraries.

use super::{
    theme::Palette,
    ui::{material::ButtonKind, style::Style},
};
use crate::app::theme::colors;
use crate::app::widgets::modal::Modal;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use gpui::{
    App, Context, FontWeight, Hsla, IntoElement, PathPromptOptions, Render, SharedString,
    Subscription, WeakEntity, Window, div, prelude::*, px, rgb,
};
use gpui_base::CheckboxState;
use gpui_component::{
    Disableable, Icon, Sizable,
    button::{Button, ButtonVariants},
    menu::{DropdownMenu, PopupMenuItem},
};
use rfp_adapters::{
    script_directory::{LibraryIndexes, LocalRepositorySettings, ScriptLibrary},
    storage::SettingsFile,
};
use tokio::runtime::Handle;

use crate::i18n::tr;

use super::{
    Player,
    library_settings::{LibraryEditor, RepositoryTab},
    widgets::{all_small_caps, help_badge, material_checkbox, toolbar_button},
};

#[derive(Debug)]
pub(super) struct LocalRepositoryEditor {
    pub(super) settings: LocalRepositorySettings,
    pub(super) remote: LibraryEditor,
    _subscriptions: [Subscription; 3],
    owner: WeakEntity<Player>,
    pub(super) indexes: LibraryIndexes,
    index_file: SettingsFile,
    runtime: Handle,
    index_busy: bool,
    indexing_library: Option<std::path::PathBuf>,
    cancelled: Arc<AtomicBool>,
    pub(super) error: Option<String>,
}

impl LocalRepositoryEditor {
    pub(super) fn new(
        settings: LocalRepositorySettings,
        owner: WeakEntity<Player>,
        index_file: SettingsFile,
        runtime: Handle,
        remote: LibraryEditor,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let file = index_file.clone();
        let load = runtime.spawn_blocking(move || LibraryIndexes::load(&file));
        cx.spawn(async move |this, cx| {
            let result = super::task_result(load.await);
            let _ = this.update(cx, |this, cx| {
                this.index_busy = false;
                match result {
                    Ok(indexes) => {
                        this.indexes = indexes;
                        if this
                            .settings
                            .libraries
                            .iter()
                            .any(|library| library.static_index)
                        {
                            this.changed(cx);
                        } else {
                            cx.notify();
                        }
                    }
                    Err(error) => {
                        this.error = Some(error);
                        cx.notify();
                    }
                }
            });
        })
        .detach();
        let subscriptions = remote.subscribe(window, cx);
        remote.restore(window, cx);
        Self {
            remote,
            _subscriptions: subscriptions,
            settings,
            owner,
            indexes: LibraryIndexes::default(),
            index_file,
            runtime,
            index_busy: true,
            indexing_library: None,
            cancelled: Arc::new(AtomicBool::new(false)),
            error: None,
        }
    }

    fn rebuild_index(&mut self, library: ScriptLibrary, cx: &mut Context<Self>) {
        if self.index_busy {
            return;
        }
        self.index_busy = true;
        self.indexing_library = Some(library.directory.clone());
        self.error = None;
        let mut indexes = self.indexes.clone();
        let file = self.index_file.clone();
        let cancelled = Arc::clone(&self.cancelled);
        let indexed = library.clone();
        let operation = self.runtime.spawn_blocking(move || {
            indexes.rebuild(&indexed, &cancelled)?;
            if cancelled.load(Ordering::Acquire) {
                return Err(std::io::Error::from(std::io::ErrorKind::Interrupted));
            }
            indexes.save(&file)?;
            Ok::<_, std::io::Error>(indexes)
        });
        cx.spawn(async move |this, cx| {
            let result = super::task_result(operation.await);
            let _ = this.update(cx, |this, cx| {
                this.index_busy = false;
                let row_is_current = this.indexing_library.take().is_some();
                match result {
                    Ok(indexes) => {
                        this.indexes = indexes;
                        if row_is_current
                            && let Some(current) = this
                                .settings
                                .libraries
                                .iter_mut()
                                .find(|item| **item == library)
                        {
                            current.static_index = true;
                            this.changed(cx);
                        } else {
                            cx.notify();
                        }
                    }
                    Err(error) => {
                        this.error = Some(error);
                        cx.notify();
                    }
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn index_button(
        &self,
        index: usize,
        library: &ScriptLibrary,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let count = self.indexes.count(library);
        let enabled = library.static_index;
        let tooltip = if self.index_busy {
            tr().msg_library_index_preparing()
        } else if let Some(count) = count.filter(|_| enabled) {
            tr().msg_library_index_files(count)
        } else if enabled {
            tr().msg_library_index_unavailable()
        } else {
            tr().msg_library_index_create()
        };
        let source = library.clone();
        let button = toolbar_button(
            ("static-index", index),
            Icon::default()
                .path("rfp/database-outline.svg")
                .text_color(rgb(if enabled {
                    colors::ACTIVE
                } else {
                    colors::BLUE_GREY_400
                })),
            16.0,
        )
        .size(px(26.0))
        .disabled(self.index_busy)
        .tooltip(tooltip);
        if enabled {
            let editor = cx.entity().downgrade();
            button
                .dropdown_menu(move |menu, _, _| {
                    let rebuild = editor.clone();
                    let source = source.clone();
                    let live_source = source.clone();
                    let live = editor.clone();
                    menu.item(
                        PopupMenuItem::new(tr().msg_library_index_rebuild()).on_click(
                            move |_, _, cx| {
                                let _ = rebuild
                                    .update(cx, |this, cx| this.rebuild_index(source.clone(), cx));
                            },
                        ),
                    )
                    .item(
                        PopupMenuItem::new(tr().msg_library_index_live()).on_click(
                            move |_, _, cx| {
                                let _ = live.update(cx, |this, cx| {
                                    if let Some(library) = this
                                        .settings
                                        .libraries
                                        .iter_mut()
                                        .find(|library| **library == live_source)
                                    {
                                        library.static_index = false;
                                        this.changed(cx);
                                    }
                                });
                            },
                        ),
                    )
                })
                .into_any_element()
        } else {
            button
                .on_click(cx.listener(move |this, _, _, cx| this.rebuild_index(source.clone(), cx)))
                .into_any_element()
        }
    }

    pub(super) fn changed(&self, cx: &mut Context<Self>) {
        let owner = self.owner.clone();
        cx.defer(move |cx| {
            let _ = owner.update(cx, |player, cx| player.repository_settings_changed(cx));
        });
        cx.notify();
    }

    fn add_library(&mut self, cx: &mut Context<Self>) {
        let choice = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(tr().msg_library_add_prompt().into()),
        });
        cx.spawn(async move |this, cx| {
            let choice = choice.await;
            let _ = this.update(cx, |this, cx| match choice {
                Ok(Ok(Some(paths))) => {
                    if let Some(directory) = paths.into_iter().next()
                        && !this
                            .settings
                            .libraries
                            .iter()
                            .any(|library| library.directory == directory)
                    {
                        this.settings.libraries.push(ScriptLibrary {
                            directory,
                            recursive: false,
                            static_index: false,
                        });
                        this.error = None;
                        this.changed(cx);
                    }
                }
                Ok(Ok(None)) => {}
                Ok(Err(error)) => {
                    this.error = Some(error.to_string());
                    cx.notify();
                }
                Err(error) => {
                    this.error = Some(error.to_string());
                    cx.notify();
                }
            });
        })
        .detach();
    }
}

impl Drop for LocalRepositoryEditor {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
    }
}

type GroupingSetting = (
    &'static str,
    String,
    bool,
    fn(&mut LocalRepositorySettings, bool),
);

/// The dialog's height on every tab, so switching tabs never resizes it.
const HEIGHT: f32 = 420.0;
const WIDTH: f32 = 560.0;

/// The colors of the dialog in the active interface.
#[derive(Clone, Copy)]
pub(super) struct Look {
    pub modern: bool,
    pub accent: Hsla,
    pub muted: Hsla,
    pub divider: Hsla,
    /// The fill behind a dropdown; the classic interface underlines it instead.
    pub field: Hsla,
}

impl Look {
    pub fn get(cx: &App) -> Self {
        if crate::app::ui::Interface::modern(cx) {
            let scheme = Style::get(cx).scheme;
            return Self {
                modern: true,
                accent: scheme.primary.hsla(),
                muted: scheme.on_surface_variant.hsla(),
                divider: scheme.outline_variant.hsla(),
                field: scheme.surface_container_highest.hsla(),
            };
        }
        let palette = Palette::get(cx);
        Self {
            modern: false,
            accent: palette.mid,
            muted: palette.tone(0x6b7a83, 0xa0aab0).into(),
            divider: palette.tone(0xe2e2e2, 0x4a4a4a).into(),
            field: palette.tone(0x888888, 0xa0a0a0).into(),
        }
    }

    pub fn heading(self, label: impl Into<SharedString>) -> gpui::AnyElement {
        let label = label.into();
        if self.modern {
            div()
                .text_size(px(12.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(self.accent)
                .child(label)
                .into_any_element()
        } else {
            section_label(label).into_any_element()
        }
    }
}

impl LocalRepositoryEditor {
    fn enabled(&self, tab: RepositoryTab) -> bool {
        match tab {
            RepositoryTab::Local => self.settings.enabled,
            RepositoryTab::Stash => self.remote.stash.enabled,
            RepositoryTab::Xbvr => self.remote.xbvr.enabled,
            RepositoryTab::FapTap => self.remote.faptap.enabled,
        }
    }

    fn repository_tabs(&self, look: Look, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("repository-tabs")
            .role(gpui::Role::TabList)
            .flex()
            .flex_shrink_0()
            .border_b_1()
            .border_color(look.divider)
            .children(RepositoryTab::ALL.map(|tab| {
                let active = self.remote.tab == tab;
                let enabled = self.enabled(tab);
                let label = tab.label();
                let accessible = if enabled {
                    tr().msg_library_tab_enabled(&label)
                } else {
                    tr().msg_library_tab_disabled(&label)
                };
                let color = if active { look.accent } else { look.muted };
                div()
                    .flex_1()
                    .relative()
                    .child(
                        Button::new(("repository-tab", tab as usize))
                            .ghost()
                            .w_full()
                            .h(px(40.0))
                            .rounded_none()
                            .when(look.modern, |tab| tab.rounded_t(px(8.0)))
                            .accessibility_label(accessible)
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .text_color(color)
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(label)
                                    .child(status_dot(enabled, look)),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.remote.tab = tab;
                                cx.notify();
                            })),
                    )
                    .when(active, |tab| {
                        tab.child(
                            div()
                                .absolute()
                                .bottom_0()
                                .left(px(16.0))
                                .right(px(16.0))
                                .h(px(3.0))
                                .rounded_t(px(3.0))
                                .bg(look.accent),
                        )
                    })
            }))
    }

    /// The tab's name, what it does and the switch that turns it on.
    fn enable_header(&self, look: Look, cx: &mut Context<Self>) -> impl IntoElement {
        let tab = self.remote.tab;
        let editor = cx.entity().downgrade();
        div()
            .flex()
            .items_center()
            .gap(px(16.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(div().font_weight(FontWeight::MEDIUM).child(tab.title()))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(look.muted)
                            .child(tab.description()),
                    ),
            )
            .child(
                super::widgets::toggle_switch(
                    cx,
                    ("repository-enabled", tab as usize),
                    tab.toggle_label(),
                    self.enabled(tab),
                )
                .on_change(move |enabled, _, _, cx| {
                    let _ = editor.update(cx, |this, cx| {
                        match tab {
                            RepositoryTab::Local => this.settings.enabled = enabled,
                            RepositoryTab::Stash => this.remote.stash.enabled = enabled,
                            RepositoryTab::Xbvr => this.remote.xbvr.enabled = enabled,
                            RepositoryTab::FapTap => this.remote.faptap.enabled = enabled,
                        }
                        this.changed(cx);
                    });
                }),
            )
    }

    fn local_settings(
        &self,
        editor: &WeakEntity<Self>,
        look: Look,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let choices: [GroupingSetting; 3] = [
            (
                "separate-multi-axis",
                tr().msg_library_separate_multi_axis(),
                self.settings.separate_multi_axis,
                |settings, enabled| settings.separate_multi_axis = enabled,
            ),
            (
                "group-by-basename",
                tr().msg_library_group_by_basename(),
                self.settings.group_by_basename,
                |settings, enabled| settings.group_by_basename = enabled,
            ),
            (
                "ignore-single-item-groups",
                tr().msg_library_ignore_single_groups(),
                self.settings.ignore_single_item_groups,
                |settings, enabled| settings.ignore_single_item_groups = enabled,
            ),
        ];
        let libraries = &self.settings.libraries;
        div()
            .flex_1()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(look.heading(tr().msg_library_grouping()))
                    .children(choices.map(|(id, label, checked, update)| {
                        let nested = id == "ignore-single-item-groups";
                        let disabled = nested && !self.settings.group_by_basename;
                        div().when(nested, |row| row.pl(px(28.0))).child(
                            material_checkbox(cx, id, checked)
                                .accessibility_label(label.clone())
                                .child(label)
                                .disabled(disabled)
                                .when(disabled, |control| control.opacity(0.5))
                                .on_change({
                                    let editor = editor.clone();
                                    move |state, _, _, cx| {
                                        let _ = editor.update(cx, |this, cx| {
                                            update(
                                                &mut this.settings,
                                                state == CheckboxState::Checked,
                                            );
                                            this.changed(cx);
                                        });
                                    }
                                }),
                        )
                    })),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(look.heading(tr().msg_library_libraries()))
                            .child(help_badge(
                                cx,
                                "library-help",
                                tr().msg_library_libraries_help(),
                            ))
                            .child(div().flex_1())
                            .child(
                                add_button(look, cx)
                                    .on_click(cx.listener(|this, _, _, cx| this.add_library(cx))),
                            ),
                    )
                    .child(
                        div()
                            .id("script-libraries")
                            .flex_1()
                            .min_h(px(96.0))
                            .overflow_y_scroll()
                            .rounded(px(if look.modern { 8.0 } else { 2.0 }))
                            .border_1()
                            .border_color(look.divider)
                            .when(libraries.is_empty(), |list| {
                                list.flex()
                                    .items_center()
                                    .justify_center()
                                    .px(px(16.0))
                                    .text_size(px(12.0))
                                    .text_color(look.muted)
                                    .child(tr().msg_library_libraries_empty())
                            })
                            .children(libraries.iter().enumerate().map(|(index, library)| {
                                self.library_row(editor, index, library, cx)
                                    .when(index + 1 < libraries.len(), |row| {
                                        row.border_b_1().border_color(look.divider)
                                    })
                            })),
                    ),
            )
    }

    fn library_row(
        &self,
        editor: &WeakEntity<Self>,
        index: usize,
        library: &ScriptLibrary,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let directory = library.directory.clone();
        div()
            .flex()
            .h(px(36.0))
            .items_center()
            .pl(px(10.0))
            .pr(px(2.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(directory.to_string_lossy().into_owned()),
            )
            .child(
                material_checkbox(cx, ("recursive-library", index), library.recursive)
                    .accessibility_label(tr().msg_library_recursive())
                    .tooltip(|window, cx| {
                        gpui_component::tooltip::Tooltip::new(tr().msg_library_recursive())
                            .build(window, cx)
                    })
                    .on_change({
                        let editor = editor.clone();
                        move |state, _, _, cx| {
                            let _ = editor.update(cx, |this, cx| {
                                if let Some(library) = this.settings.libraries.get_mut(index) {
                                    if this.indexing_library.as_ref() == Some(&library.directory) {
                                        this.indexing_library = None;
                                    }
                                    library.recursive = state == CheckboxState::Checked;
                                    library.static_index &= this.indexes.count(library).is_some();
                                    this.changed(cx);
                                }
                            });
                        }
                    }),
            )
            .child(self.index_button(index, library, cx))
            .child(
                toolbar_button(
                    ("open-library", index),
                    Icon::default().path("rfp/folder-open.svg"),
                    16.0,
                )
                .size(px(28.0))
                .tooltip(tr().msg_library_open_location())
                .on_click(move |_, _, cx| cx.open_with_system(&directory)),
            )
            .child(
                toolbar_button(
                    ("remove-library", index),
                    Icon::default()
                        .path("rfp/close.svg")
                        .text_color(rgb(colors::ERROR)),
                    16.0,
                )
                .size(px(28.0))
                .tooltip(tr().msg_common_remove())
                .on_click(cx.listener(move |this, _, _, cx| {
                    if index < this.settings.libraries.len() {
                        let removed = this.settings.libraries.remove(index);
                        if this.indexing_library.as_ref() == Some(&removed.directory) {
                            this.indexing_library = None;
                        }
                        this.changed(cx);
                    }
                })),
            )
    }
}

impl Render for LocalRepositoryEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = Look::get(cx);
        let editor = cx.entity().downgrade();
        let tab = self.remote.tab;
        // Room for the dialog's title and padding in short windows.
        let height = px(HEIGHT).min(crate::app::ui::plugins::max_height(window) - px(96.0));
        let page = if tab == RepositoryTab::Local {
            self.local_settings(&editor, look, cx).into_any_element()
        } else {
            self.remote.render(look, cx)
        };
        div()
            .flex()
            .flex_col()
            .h(height)
            .when(!look.modern, |body| {
                body.rounded(px(2.0))
                    .bg(Palette::get(cx).panel())
                    .shadow_sm()
            })
            .child(self.repository_tabs(look, cx))
            .child(
                div()
                    .id(("repository-page", tab as usize))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(
                        div()
                            .min_h(gpui::relative(1.0))
                            .flex()
                            .flex_col()
                            .gap(px(14.0))
                            .px(px(if look.modern { 4.0 } else { 20.0 }))
                            .pt(px(16.0))
                            .pb(px(if look.modern { 4.0 } else { 16.0 }))
                            .child(self.enable_header(look, cx))
                            .child(div().h(px(1.0)).flex_shrink_0().bg(look.divider))
                            .child(page),
                    ),
            )
            .when_some(self.error.clone(), |body, error| {
                body.child(
                    div()
                        .flex_shrink_0()
                        .px(px(if look.modern { 4.0 } else { 20.0 }))
                        .py(px(8.0))
                        .text_size(px(12.0))
                        .text_color(rgb(colors::ERROR))
                        .child(error),
                )
            })
    }
}

/// Filled when the repository is enabled, an outline otherwise.
fn status_dot(enabled: bool, look: Look) -> impl IntoElement {
    div()
        .size(px(6.0))
        .flex_shrink_0()
        .rounded_full()
        .when(enabled, |dot| dot.bg(look.accent))
        .when(!enabled, |dot| dot.border_1().border_color(look.muted))
}

fn add_button(look: Look, cx: &App) -> Button {
    let icon = Icon::default().path("rfp/plus.svg");
    if look.modern {
        return crate::app::ui::material::button(
            "add-script-library",
            ButtonKind::Text,
            tr().msg_library_add_folder(),
            Some(icon),
            cx,
        );
    }
    Button::new("add-script-library")
        .ghost()
        .small()
        .icon(icon)
        .label(tr().msg_library_add_folder())
}

fn section_label(label: impl Into<SharedString>) -> impl IntoElement {
    div()
        .font_features(all_small_caps())
        .font_weight(FontWeight::BOLD)
        .child(label.into())
}

fn title(cx: &App) -> gpui::AnyElement {
    if crate::app::ui::Interface::modern(cx) {
        div()
            .text_size(px(20.0))
            .line_height(px(26.0))
            .child(tr().msg_library_repositories())
            .into_any_element()
    } else {
        section_label(tr().msg_library_repositories()).into_any_element()
    }
}

impl Player {
    pub(super) fn repository_settings_button(&self, cx: &Context<Self>) -> impl IntoElement {
        let repository = self.local_repository.clone();
        toolbar_button(
            "script-repositories",
            Icon::default().path("rfp/database-search.svg"),
            19.0,
        )
        .tooltip(tr().msg_library_repositories())
        .accessibility_label(tr().msg_library_repositories())
        .on_click(cx.listener(move |_, _, window, cx| {
            let repository = repository.clone();
            window.open_modal(cx, move |dialog, _, cx| {
                dialog
                    .title(title(cx))
                    .width(px(WIDTH))
                    .centered()
                    .child(repository.clone())
            });
        }))
    }
}
