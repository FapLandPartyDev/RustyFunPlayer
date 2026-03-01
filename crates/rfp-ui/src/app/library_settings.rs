use crate::app::widgets::choice::choice_items;
use std::path::PathBuf;

use super::widgets::labeled_row;

use gpui::{App, Context, Entity, IntoElement, Subscription, Window, div, prelude::*, px};
use gpui_component::{
    Icon, IconName, Sizable,
    button::{Button, ButtonVariants},
    input::{Input, InputEvent, InputState},
    menu::DropdownMenu,
};
use rfp_adapters::{
    library::catalog::{FapTapSettings, StashSettings, XbvrMatch, XbvrSettings},
    sources::media_server::normalize_endpoint,
};
use rfp_core::axis::AxisId;

use crate::i18n::tr;

use super::{
    credentials::{Detached, PasswordUpdate, credential_slot},
    repository_settings::{LocalRepositoryEditor, Look},
};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum RepositoryTab {
    #[default]
    Local,
    Stash,
    Xbvr,
    FapTap,
}

impl RepositoryTab {
    pub const ALL: [Self; 4] = [Self::Local, Self::Stash, Self::Xbvr, Self::FapTap];

    pub fn toggle_label(self) -> String {
        match self {
            Self::Local => tr().msg_library_local_enable(),
            remote => tr().msg_library_remote_enable(remote.label()),
        }
    }

    pub fn label(self) -> String {
        match self {
            Self::Local => tr().msg_library_local(),
            Self::Stash => "Stash".into(),
            Self::Xbvr => "XBVR".into(),
            Self::FapTap => "FapTap".into(),
        }
    }

    pub fn title(self) -> String {
        match self {
            Self::Local => tr().msg_library_local_title(),
            remote => tr().msg_library_remote_title(remote.label()),
        }
    }

    pub fn description(self) -> String {
        let tr = tr();
        match self {
            Self::Local => tr.msg_library_local_description(),
            Self::Stash => tr.msg_library_stash_description(),
            Self::Xbvr => tr.msg_library_xbvr_description(),
            Self::FapTap => tr.msg_library_faptap_description(),
        }
    }
}

#[derive(Debug)]
pub(super) struct LibraryEditor {
    pub stash: StashSettings,
    pub xbvr: XbvrSettings,
    pub faptap: FapTapSettings,
    pub tab: RepositoryTab,
    axes: Vec<AxisId>,
    profile: PathBuf,
    stash_endpoint: Entity<InputState>,
    xbvr_endpoint: Entity<InputState>,
    key: Entity<InputState>,
    key_dirty: bool,
    revision: u64,
}

impl LibraryEditor {
    pub fn new(
        stash: StashSettings,
        xbvr: XbvrSettings,
        faptap: FapTapSettings,
        axes: Vec<AxisId>,
        profile: PathBuf,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let stash_endpoint =
            cx.new(|cx| InputState::new(window, cx).default_value(stash.endpoint.clone()));
        let xbvr_endpoint =
            cx.new(|cx| InputState::new(window, cx).default_value(xbvr.endpoint.clone()));
        let key = cx.new(|cx| InputState::new(window, cx).masked(true));
        Self {
            stash,
            xbvr,
            faptap,
            tab: RepositoryTab::Local,
            axes,
            profile,
            stash_endpoint,
            xbvr_endpoint,
            key,
            key_dirty: false,
            revision: 0,
        }
    }

    pub fn key(&self, cx: &App) -> Option<String> {
        let key = self.key.read(cx).value();
        (!key.is_empty()).then(|| key.to_string())
    }

    pub fn save_key(&self, cx: &App) -> Option<PasswordUpdate> {
        let endpoint = normalize_endpoint(&self.stash.endpoint).ok()?;
        self.key_dirty.then(|| {
            PasswordUpdate::new(
                credential_slot("stash", &self.profile, endpoint.as_str()),
                self.key.read(cx).value().to_string(),
            )
        })
    }

    pub fn subscribe(
        &self,
        window: &mut Window,
        cx: &mut Context<LocalRepositoryEditor>,
    ) -> [Subscription; 3] {
        let [stash, xbvr] = [&self.stash_endpoint, &self.xbvr_endpoint].map(|field| {
            cx.subscribe_in(
                field,
                window,
                |editor, input, event: &InputEvent, window, cx| {
                    if !matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                        return;
                    }
                    let value = input.read(cx).value();
                    let Ok(endpoint) = normalize_endpoint(&value) else {
                        editor.error = Some(tr().msg_library_invalid_endpoint());
                        cx.notify();
                        return;
                    };
                    let remote = &mut editor.remote;
                    let stash = *input == remote.stash_endpoint;
                    let field = if stash {
                        &mut remote.stash.endpoint
                    } else {
                        &mut remote.xbvr.endpoint
                    };
                    if normalize_endpoint(field).is_ok_and(|current| current == endpoint) {
                        return;
                    }
                    *field = value.to_string();
                    if stash {
                        remote.revision = remote.revision.wrapping_add(1);
                        remote.key_dirty = false;
                        remote.stash.saved_key = false;
                        remote
                            .key
                            .update(cx, |key, cx| key.set_value("", window, cx));
                    }
                    editor.error = None;
                    editor.changed(cx);
                },
            )
        });
        let key =
            cx.subscribe_in(
                &self.key,
                window,
                |editor, _, event: &InputEvent, _, cx| match event {
                    InputEvent::Change => editor.remote.key_dirty = true,
                    InputEvent::Blur | InputEvent::PressEnter { .. } if editor.remote.key_dirty => {
                        editor.changed(cx);
                    }
                    _ => {}
                },
            );
        [stash, xbvr, key]
    }

    pub fn restore(&self, window: &Window, cx: &mut Context<LocalRepositoryEditor>) {
        let Some(endpoint) = normalize_endpoint(&self.stash.endpoint)
            .ok()
            .filter(|_| self.stash.saved_key)
        else {
            return;
        };
        let revision = self.revision;
        let slot = credential_slot("stash", &self.profile, endpoint.as_str());
        let result = match Detached::spawn("stash-key-load", move || slot.load()) {
            Ok(result) => result,
            Err(error) => {
                eprintln!("Cannot load the Stash API key: {error}");
                return;
            }
        };
        cx.spawn_in(window, async move |this, cx| {
            let result = result
                .finish()
                .await
                // The text of the receiver's own error.
                .map_err(|_| "channel closed".to_owned())
                .and_then(|result| result.map_err(|error| error.to_string()));
            let _ = this.update_in(cx, |this, window, cx| {
                if this.remote.revision != revision || this.remote.key_dirty {
                    return;
                }
                match result {
                    Ok(Some(key)) => {
                        this.remote
                            .key
                            .update(cx, |field, cx| field.set_value(key, window, cx));
                        this.changed(cx);
                    }
                    Ok(None) => this.remote.stash.saved_key = false,
                    Err(error) => {
                        this.error = Some(error);
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    pub fn render(&self, look: Look, cx: &Context<LocalRepositoryEditor>) -> gpui::AnyElement {
        if self.tab == RepositoryTab::FapTap {
            return self.render_faptap(look, cx).into_any_element();
        }
        self.render_library(look, cx).into_any_element()
    }

    /// FapTap needs no endpoint: its watch pages in the Web source name the
    /// video, and a single-axis script plays on the chosen axis.
    fn render_faptap(&self, look: Look, cx: &Context<LocalRepositoryEditor>) -> impl IntoElement {
        let editor = cx.entity().downgrade();
        let axes = self.axes.clone();
        let current = self.faptap.axis;
        fields().child(labeled_row(
            tr().msg_library_axis(),
            LABEL_WIDTH,
            choice("faptap-axis", current.to_string(), look).dropdown_menu(move |menu, _, _| {
                let editor = editor.clone();
                choice_items(
                    menu,
                    axes.iter().map(|&axis| (axis, axis.to_string())),
                    |axis| *axis == current,
                    move |axis, _, cx| {
                        let _ = editor.update(cx, |this, cx| {
                            this.remote.faptap.axis = axis;
                            this.changed(cx);
                        });
                    },
                )
            }),
        ))
    }

    fn render_library(&self, look: Look, cx: &Context<LocalRepositoryEditor>) -> impl IntoElement {
        let stash = self.tab == RepositoryTab::Stash;
        let editor = cx.entity().downgrade();
        let match_local = if stash {
            self.stash.match_local
        } else {
            self.xbvr.match_local
        };
        let match_hosted = self.stash.match_hosted;
        let xbvr_hosted = self.xbvr.hosted;
        let tr = tr();
        let hosted = if stash {
            if match_hosted {
                tr.msg_library_match_axis()
            } else {
                tr.msg_common_none()
            }
        } else {
            xbvr_match_label(xbvr_hosted)
        };
        let current_axis = self.stash.axis;
        let axes = self.axes.clone();
        let owner = editor.clone();
        let hosted_owner = editor.clone();
        fields()
            .child(labeled_row(
                tr.msg_library_endpoint(),
                LABEL_WIDTH,
                text_field(
                    if stash {
                        &self.stash_endpoint
                    } else {
                        &self.xbvr_endpoint
                    },
                    tr.msg_library_endpoint(),
                    look,
                ),
            ))
            .when(stash, |body| {
                body.child(labeled_row(
                    tr.msg_library_api_key(),
                    LABEL_WIDTH,
                    text_field(&self.key, tr.msg_library_api_key(), look),
                ))
            })
            .child(labeled_row(
                tr.msg_library_local_match(),
                LABEL_WIDTH,
                choice(
                    "library-local-match",
                    if match_local {
                        tr.msg_library_match_current_file()
                    } else {
                        tr.msg_common_none()
                    },
                    look,
                )
                .dropdown_menu(move |menu, _, _| {
                    let owner = owner.clone();
                    let tr = crate::i18n::tr();
                    choice_items(
                        menu,
                        [
                            (false, tr.msg_common_none()),
                            (true, tr.msg_library_match_current_file()),
                        ],
                        |enabled| *enabled == match_local,
                        move |enabled, _, cx| {
                            let _ = owner.update(cx, |this, cx| {
                                if stash {
                                    this.remote.stash.match_local = enabled;
                                } else {
                                    this.remote.xbvr.match_local = enabled;
                                }
                                this.changed(cx);
                            });
                        },
                    )
                }),
            ))
            .child(labeled_row(
                tr.msg_library_dms_match(),
                LABEL_WIDTH,
                choice("library-dms-match", hosted, look).dropdown_menu(move |menu, _, _| {
                    let owner = hosted_owner.clone();
                    let tr = crate::i18n::tr();
                    if stash {
                        choice_items(
                            menu,
                            [
                                (false, tr.msg_common_none()),
                                (true, tr.msg_library_match_axis()),
                            ],
                            |enabled| *enabled == match_hosted,
                            move |enabled, _, cx| {
                                let _ = owner.update(cx, |this, cx| {
                                    this.remote.stash.match_hosted = enabled;
                                    this.changed(cx);
                                });
                            },
                        )
                    } else {
                        choice_items(
                            menu,
                            XbvrMatch::ALL.map(|mode| (mode, xbvr_match_label(mode))),
                            |mode| *mode == xbvr_hosted,
                            move |mode, _, cx| {
                                let _ = owner.update(cx, |this, cx| {
                                    this.remote.xbvr.hosted = mode;
                                    this.changed(cx);
                                });
                            },
                        )
                    }
                }),
            ))
            .when(stash && match_hosted, |body| {
                body.child(labeled_row(
                    tr.msg_library_axis(),
                    LABEL_WIDTH,
                    choice("stash-axis", current_axis.to_string(), look).dropdown_menu(
                        move |menu, _, _| {
                            let editor = editor.clone();
                            choice_items(
                                menu,
                                axes.iter().map(|&axis| (axis, axis.to_string())),
                                |axis| *axis == current_axis,
                                move |axis, _, cx| {
                                    let _ = editor.update(cx, |this, cx| {
                                        this.remote.stash.axis = axis;
                                        this.changed(cx);
                                    });
                                },
                            )
                        },
                    ),
                ))
            })
    }
}

const LABEL_WIDTH: gpui::Pixels = px(128.0);

/// How XBVR scripts hosted on the server are matched.
fn xbvr_match_label(mode: XbvrMatch) -> String {
    let tr = tr();
    match mode {
        XbvrMatch::Disabled => tr.msg_common_none(),
        XbvrMatch::CurrentFile => tr.msg_library_match_current_file(),
        XbvrMatch::SelectedOnly => tr.msg_library_match_selected(),
        XbvrMatch::AllUseFirst => tr.msg_library_match_all_first(),
    }
}

fn fields() -> gpui::Div {
    div().flex().flex_col().gap(px(10.0))
}

/// A dropdown trigger with its value on the left and a chevron on the right:
/// filled in the modern interface, underlined in the classic one.
fn choice(id: &'static str, text: impl Into<gpui::SharedString>, look: Look) -> Button {
    let button = Button::new(id)
        .text()
        .w_full()
        .px(px(if look.modern { 12.0 } else { 2.0 }));
    let button = if look.modern {
        button.h(px(32.0)).rounded(px(8.0)).bg(look.field)
    } else {
        button
            .h(px(26.0))
            .rounded_none()
            .border_b_1()
            .border_color(look.field)
    };
    button.child(
        div()
            .flex()
            .w_full()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .child(div().min_w_0().truncate().child(text.into()))
            .child(
                Icon::new(IconName::ChevronDown)
                    .size(px(if look.modern { 16.0 } else { 12.0 }))
                    .flex_shrink_0()
                    .text_color(look.muted),
            ),
    )
}

/// A text input as tall and filled as [`choice`] in the modern interface.
fn text_field(state: &Entity<InputState>, name: String, look: Look) -> gpui::AnyElement {
    if !look.modern {
        return Input::new(state).small().into_any_element();
    }
    div()
        .flex()
        .items_center()
        .h(px(32.0))
        .px(px(12.0))
        .rounded(px(8.0))
        .bg(look.field)
        .child(Input::new(state).appearance(false).px_0().aria_label(name))
        .into_any_element()
}
