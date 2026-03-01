//! The ordered media path modifier dialog and the native file mapping action.

use crate::app::theme::Palette;
use crate::app::theme::colors;
use crate::app::widgets::modal::Modal;
use std::{path::PathBuf, sync::Arc};

use gpui::{
    App, Context, Entity, FontWeight, IntoElement, PathPromptOptions, Render, Window, div,
    prelude::*, px, rgb,
};
use gpui_base::CheckboxState;
use gpui_component::{
    ActiveTheme, Disableable, Icon, Sizable,
    button::Button,
    input::{Input, InputState},
    menu::DropdownMenu,
};
use rfp_core::{
    media::{
        MediaContext, ResourceInfo,
        modifier::{DecodeType, MediaPathModifier},
        path::PathFlavor,
    },
    text::ClrString,
};
use tokio::{runtime::Handle, sync::watch};

use super::{
    Player,
    widgets::{all_small_caps, choice::choice_items, material_checkbox, toolbar_button},
};
use crate::i18n::tr;

pub(super) async fn resolve_latest_resource(
    original: ClrString,
    remote_paths: bool,
    runtime: &Handle,
    modifiers: &mut watch::Receiver<Arc<[MediaPathModifier]>>,
) -> Result<Option<Arc<ResourceInfo<MediaContext>>>, String> {
    loop {
        let rules = modifiers.borrow_and_update().clone();
        let original = original.clone();
        let task = runtime.spawn_blocking(move || {
            rfp_adapters::sources::media::resolve_resource(original, &rules, |effective| {
                if remote_paths && let Some(path) = effective.as_str() {
                    rfp_adapters::sources::media::remote_path_flavor(path)
                } else {
                    PathFlavor::native()
                }
            })
            .map_err(|error| error.to_string())
        });
        let result = super::task_result(task.await);
        if !modifiers.has_changed().unwrap_or(false) {
            return result;
        }
    }
}

#[derive(Debug)]
enum RuleEditor {
    FindReplace {
        find: Entity<InputState>,
        replace: Entity<InputState>,
        match_case: bool,
        use_regular_expressions: bool,
    },
    Decode(DecodeType),
}

impl RuleEditor {
    fn new(rule: MediaPathModifier, window: &mut Window, cx: &mut App) -> Self {
        match rule {
            MediaPathModifier::Decode { decode_type } => Self::Decode(decode_type),
            MediaPathModifier::FindReplace {
                find,
                replace,
                match_case,
                use_regular_expressions,
                ..
            } => Self::FindReplace {
                find: cx.new(|cx| {
                    InputState::new(window, cx)
                        .placeholder(tr().msg_media_path_find())
                        .default_value(find)
                }),
                replace: cx.new(|cx| {
                    InputState::new(window, cx)
                        .placeholder(tr().msg_media_path_replace())
                        .default_value(replace)
                }),
                match_case,
                use_regular_expressions,
            },
        }
    }

    fn rule(&self, cx: &App) -> MediaPathModifier {
        match self {
            Self::Decode(decode_type) => MediaPathModifier::Decode {
                decode_type: *decode_type,
            },
            Self::FindReplace {
                find,
                replace,
                match_case,
                use_regular_expressions,
            } => MediaPathModifier::find_replace_with(
                find.read(cx).value().to_string(),
                replace.read(cx).value().to_string(),
                *match_case,
                *use_regular_expressions,
            ),
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct PathModifierEditor {
    next: usize,
    rules: Vec<(usize, RuleEditor)>,
}

impl PathModifierEditor {
    fn push(&mut self, rule: MediaPathModifier, window: &mut Window, cx: &mut App) {
        self.rules
            .push((self.next, RuleEditor::new(rule, window, cx)));
        self.next += 1;
    }

    fn rules(&self, cx: &App) -> Vec<MediaPathModifier> {
        self.rules.iter().map(|(_, rule)| rule.rule(cx)).collect()
    }

    fn rule_mut(&mut self, id: usize) -> Option<&mut RuleEditor> {
        self.rules
            .iter_mut()
            .find(|(candidate, _)| *candidate == id)
            .map(|(_, rule)| rule)
    }

    fn actions(&self, index: usize, id: usize, cx: &Context<Self>) -> impl IntoElement {
        let text = tr();
        div()
            .flex()
            .children(
                [
                    (
                        -1,
                        "rfp/arrow-up.svg",
                        "Move up",
                        text.msg_media_path_move_up(),
                    ),
                    (
                        1,
                        "rfp/arrow-down.svg",
                        "Move down",
                        text.msg_media_path_move_down(),
                    ),
                ]
                .map(|(direction, icon, key, title)| {
                    let target = index
                        .checked_add_signed(direction)
                        .filter(|target| *target < self.rules.len());
                    toolbar_button((key, id), Icon::default().path(icon), 16.0)
                        .size(px(20.0))
                        .tooltip(title)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(target) = target {
                                this.rules.swap(index, target);
                                cx.notify();
                            }
                        }))
                }),
            )
            .child(
                toolbar_button(
                    ("remove-modifier", id),
                    Icon::default()
                        .path("rfp/delete.svg")
                        .text_color(rgb(colors::ERROR)),
                    16.0,
                )
                .size(px(20.0))
                .tooltip(text.msg_common_remove())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.rules.remove(index);
                    cx.notify();
                })),
            )
    }

    fn fields(&self, id: usize, rule: &RuleEditor, cx: &Context<Self>) -> impl IntoElement {
        let owner = cx.entity().downgrade();
        match rule {
            RuleEditor::Decode(selected) => div()
                .flex()
                .items_center()
                .gap(px(5.0))
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .child(tr().msg_media_path_decode_type()),
                )
                .child(
                    Button::new(("decode-type", id))
                        .outline()
                        .small()
                        .label(decode_label(*selected))
                        .dropdown_menu(move |menu, _, _| {
                            let owner = owner.clone();
                            choice_items(
                                menu,
                                [
                                    DecodeType::UriUnescapeDataString,
                                    DecodeType::HttpUtilityHtmlDecode,
                                    DecodeType::HttpUtilityUrlDecode,
                                ]
                                .map(|choice| (choice, decode_label(choice))),
                                |_| false,
                                move |choice, _, cx| {
                                    let _ = owner.update(cx, |editor, cx| {
                                        if let Some(RuleEditor::Decode(selected)) =
                                            editor.rule_mut(id)
                                        {
                                            *selected = choice;
                                            cx.notify();
                                        }
                                    });
                                },
                            )
                        }),
                ),
            RuleEditor::FindReplace {
                find,
                replace,
                match_case,
                use_regular_expressions,
            } => div()
                .flex()
                .flex_col()
                .gap(px(7.0))
                .child(rule_text_field(tr().msg_media_path_find(), find, cx))
                .child(rule_text_field(tr().msg_media_path_replace(), replace, cx))
                .child(
                    div().flex().gap(px(20.0)).children(
                        [
                            (
                                "Match case",
                                tr().msg_media_path_match_case(),
                                *match_case,
                                false,
                            ),
                            (
                                "Use regular expressions",
                                tr().msg_media_path_regular_expressions(),
                                *use_regular_expressions,
                                true,
                            ),
                        ]
                        .map(|(key, label, checked, regex)| {
                            let owner = owner.clone();
                            material_checkbox(cx, (key, id), checked)
                                .child(label)
                                .on_change(move |state, _, _, cx| {
                                    let _ = owner.update(cx, |editor, cx| {
                                        if let Some(RuleEditor::FindReplace {
                                            match_case,
                                            use_regular_expressions,
                                            ..
                                        }) = editor.rule_mut(id)
                                        {
                                            let setting = if regex {
                                                use_regular_expressions
                                            } else {
                                                match_case
                                            };
                                            *setting = state == CheckboxState::Checked;
                                            cx.notify();
                                        }
                                    });
                                })
                        }),
                    ),
                ),
        }
    }
}

impl Render for PathModifierEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let owner = cx.entity().downgrade();
        div()
            .flex()
            .flex_col()
            .gap(px(5.0))
            .child(
                div()
                    .id("media-path-rules")
                    .max_h(px(520.0))
                    .overflow_y_scroll()
                    .children(self.rules.iter().enumerate().map(|(index, (id, rule))| {
                        div()
                            .rounded(px(2.0))
                            .shadow_sm()
                            .bg(Palette::get(cx).panel())
                            .relative()
                            .m(px(5.0))
                            .p(px(10.0))
                            .child(
                                div()
                                    .absolute()
                                    .top(px(2.0))
                                    .right(px(2.0))
                                    .child(self.actions(index, *id, cx)),
                            )
                            .child(div().pt(px(14.0)).child(self.fields(*id, rule, cx)))
                    })),
            )
            .child(
                div().flex().justify_center().child(
                    toolbar_button(
                        "add-media-path-modifier",
                        Icon::default().path("rfp/plus.svg"),
                        22.0,
                    )
                    .size(px(32.0))
                    .rounded_full()
                    .bg(rgb(0xe8edef))
                    .tooltip(tr().msg_media_path_add_modifier())
                    .dropdown_menu(move |menu, _, _| {
                        let owner = owner.clone();
                        choice_items(
                            menu,
                            [
                                (
                                    MediaPathModifier::find_replace(String::new(), String::new()),
                                    tr().msg_media_path_find_replace(),
                                ),
                                (
                                    MediaPathModifier::Decode {
                                        decode_type: DecodeType::default(),
                                    },
                                    tr().msg_media_path_decode(),
                                ),
                            ],
                            |_| false,
                            move |rule, window, cx| {
                                let _ = owner.update(cx, |editor, cx| {
                                    editor.push(rule, window, cx);
                                    cx.notify();
                                });
                            },
                        )
                    }),
                ),
            )
    }
}

fn rule_text_field(label: String, field: &Entity<InputState>, cx: &App) -> impl IntoElement {
    div()
        .relative()
        .child(
            Input::new(field)
                .small()
                .font_family(cx.theme().mono_font_family.clone())
                .aria_label(label.clone()),
        )
        .when(!field.read(cx).value().is_empty(), |field| {
            field.child(
                div()
                    .absolute()
                    .top(px(-5.0))
                    .left(px(7.0))
                    .px(px(2.0))
                    .bg(Palette::get(cx).panel())
                    .text_size(px(9.0))
                    .line_height(px(9.0))
                    .child(label),
            )
        })
}

fn decode_label(choice: DecodeType) -> &'static str {
    match choice {
        DecodeType::UriUnescapeDataString => "Uri.UnescapeDataString",
        DecodeType::HttpUtilityHtmlDecode => "HttpUtility.HtmlDecode",
        DecodeType::HttpUtilityUrlDecode => "HttpUtility.UrlDecode",
    }
}

#[derive(Clone)]
struct MediaSelection {
    epoch: u64,
    url: String,
}

impl Player {
    pub(super) fn saved_media_path_modifiers(&self, cx: &App) -> Vec<MediaPathModifier> {
        self.media_path_editor.as_ref().map_or_else(
            || self.media_path_modifiers.borrow().to_vec(),
            |editor| editor.read(cx).rules(cx),
        )
    }

    pub(super) fn media_path_buttons(&self, cx: &Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .child(
                toolbar_button(
                    "media-path-modifiers",
                    Icon::default().path("rfp/file-replace-outline.svg"),
                    19.0,
                )
                .tooltip(tr().msg_media_path_modifiers())
                .accessibility_label(tr().msg_media_path_modifiers())
                .on_click(cx.listener(|this, _, window, cx| this.edit_media_paths(window, cx))),
            )
            .child(
                toolbar_button(
                    "map-media-path",
                    Icon::default().path("rfp/link-plus.svg"),
                    19.0,
                )
                .tooltip(tr().msg_media_path_map())
                .accessibility_label(tr().msg_media_path_map())
                .disabled(self.current_media_url().is_none())
                .on_click(cx.listener(|this, _, window, cx| this.map_media_path(window, cx))),
            )
    }

    fn edit_media_paths(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rules = self.media_path_modifiers.borrow().clone();
        let editor = cx.new(|cx| {
            let mut editor = PathModifierEditor::default();
            for rule in rules.iter().cloned() {
                editor.push(rule, window, cx);
            }
            editor
        });
        self.media_path_editor = Some(editor.clone());
        let owner = cx.entity().downgrade();
        window.open_modal(cx, move |dialog, _, _| {
            let owner = owner.clone();
            dialog
                .title(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(14.0))
                        .font_features(all_small_caps())
                        .child(tr().msg_media_path_modifiers()),
                )
                .width(px(540.0))
                .centered()
                .child(editor.clone())
                .on_close(move |_, _, cx| {
                    let _ = owner.update(cx, |player, cx| {
                        if let Some(editor) = player.media_path_editor.take() {
                            let rules = editor.read(cx).rules(cx);
                            player.set_media_path_modifiers(rules);
                            cx.notify();
                        }
                    });
                })
        });
    }

    fn current_media_url(&self) -> Option<&str> {
        if self.pending_media.is_some() {
            return None;
        }
        let resource = self
            .repository_media
            .as_deref()
            .filter(|resource| resource.is_url())?;
        resource
            .original_path
            .as_ref()?
            .as_str()
            .filter(|&original| self.media.path.as_deref() == Some(original))
    }

    fn selection_is_current(&self, selection: &MediaSelection) -> bool {
        self.media_epoch == selection.epoch && self.current_media_url() == Some(&selection.url)
    }

    fn set_media_path_modifiers(&self, rules: Vec<MediaPathModifier>) {
        self.media_path_modifiers.send_if_modified(move |current| {
            if current.as_ref() == rules {
                return false;
            }
            *current = Arc::from(rules);
            true
        });
    }

    fn map_media_path(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(url) = self.current_media_url().map(str::to_owned) else {
            return;
        };
        let selection = MediaSelection {
            epoch: self.media_epoch,
            url,
        };
        let choice = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr().msg_media_path_map().into()),
        });
        cx.spawn_in(window, async move |owner, cx| {
            let result = choice.await;
            let _ = owner.update_in(cx, |player, window, cx| {
                if !player.selection_is_current(&selection) {
                    return;
                }
                match result {
                    Ok(Ok(Some(paths))) => {
                        if let Some(path) = paths.into_iter().next() {
                            player.map_selected_file(path, selection, cx);
                        }
                    }
                    Ok(Err(_)) => player.enter_mapping_path(selection, window, cx),
                    _ => {}
                }
            });
        })
        .detach();
    }

    fn enter_mapping_path(
        &self,
        selection: MediaSelection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let field =
            cx.new(|cx| InputState::new(window, cx).placeholder(tr().msg_media_path_file_path()));
        let player = cx.entity().downgrade();
        window.open_alert_modal(cx, move |dialog, _, _| {
            let field = field.clone();
            let player = player.clone();
            let selection = selection.clone();
            dialog
                .centered()
                .width(px(440.0))
                .title(tr().msg_media_path_map())
                .child(
                    Input::new(&field)
                        .w_full()
                        .aria_label(tr().msg_media_path_file_path()),
                )
                .confirm()
                .ok_text(tr().msg_media_path_select_file())
                .ok_variant(Default::default())
                .on_ok(move |_, _, cx| {
                    let path = PathBuf::from(field.read(cx).value().as_str());
                    if !path.is_absolute() {
                        return false;
                    }
                    let _ = player.update(cx, |player, cx| {
                        if player.selection_is_current(&selection) {
                            player.map_selected_file(path, selection.clone(), cx);
                        }
                    });
                    true
                })
        });
    }

    fn map_selected_file(&self, path: PathBuf, selection: MediaSelection, cx: &mut Context<Self>) {
        let task = self
            .runtime
            .spawn_blocking(move || verify_mapping_file(path));
        cx.spawn(async move |owner, cx| {
            let result = super::task_result(task.await);
            let _ = owner.update(cx, |player, cx| {
                if !player.selection_is_current(&selection) {
                    return;
                }
                match result {
                    Ok(path) => {
                        let mut rules = player.media_path_modifiers.borrow().to_vec();
                        rules.push(MediaPathModifier::find_replace(selection.url, path));
                        player.set_media_path_modifiers(rules);
                    }
                    Err(error) => player.errors.report(error.into()),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

fn verify_mapping_file(path: PathBuf) -> Result<String, String> {
    if !path.is_file() {
        return Err(tr().msg_media_path_file_missing(path.display().to_string()));
    }
    path.into_os_string()
        .into_string()
        .map_err(|path| tr().msg_media_path_not_text(path.to_string_lossy()))
}
