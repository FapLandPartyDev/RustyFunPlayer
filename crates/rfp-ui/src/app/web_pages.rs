//! Web pages that ask to move the devices through the TCode network input
//! or the Intiface relay. A browser lets any page open a WebSocket to them,
//! so the first time a page asks, a card asks the user. Allowed and blocked
//! pages are remembered the way Funlink's answers are, beside the profile,
//! so a managed profile can supply them too.

use std::{
    collections::HashSet,
    future::Future,
    path::Path,
    pin::Pin,
    sync::{Arc, Mutex, MutexGuard},
};

use gpui::{Context, IntoElement, ParentElement, Styled, div, prelude::*, px};
use gpui_component::{
    ActiveTheme, Sizable,
    button::{Button, ButtonVariants},
};
use rfp_adapters::{
    inputs::web_pages::{ALLOWED_FILE, BLOCKED_FILE, PageGate},
    sources::funlink::{NeverAsk, NeverAskChanges},
};
use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, oneshot};

use super::{
    Player,
    funlink::{AnswerStore, action},
    ui::material::ButtonKind,
};
use crate::i18n::tr;

/// The web pages answered for good, each by its origin such as
/// `https://example.com`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct WebPageSettings {
    /// Pages that connect without asking.
    pub allowed: Vec<NeverAsk>,
    /// Pages refused without asking.
    pub blocked: Vec<NeverAsk>,
}

/// An answer to a page's card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PageAnswer {
    Allow,
    /// Refuses the page until the app restarts.
    NotNow,
    Block,
}

#[derive(Debug, Default)]
struct Answers {
    allowed: Vec<NeverAsk>,
    blocked: Vec<NeverAsk>,
    /// Pages answered with Not now.
    declined: HashSet<String>,
    /// Connections waiting for an answer, by origin.
    waiting: Vec<(String, oneshot::Sender<bool>)>,
}

/// Lets in the pages the user allowed and asks about new ones.
#[derive(Debug)]
struct PageQuestions {
    answers: Mutex<Answers>,
    /// Wakes the window when a question comes or goes.
    wake: mpsc::UnboundedSender<()>,
}

impl PageGate for PageQuestions {
    fn admit(&self, origin: &str) -> Pin<Box<dyn Future<Output = bool> + Send>> {
        let mut answers = lock(&self.answers);
        let listed = |list: &[NeverAsk]| list.iter().any(|page| page.id == origin);
        if listed(&answers.allowed) {
            return Box::pin(async { true });
        }
        if listed(&answers.blocked) || answers.declined.contains(origin) {
            return Box::pin(async { false });
        }
        let (answer, answered) = oneshot::channel();
        answers.waiting.push((origin.to_owned(), answer));
        let _ = self.wake.send(());
        let wake = self.wake.clone();
        Box::pin(async move {
            // A connection that closes or stops waiting takes its question
            // along.
            let _gone = WakeOnDrop(wake);
            answered.await.unwrap_or(false)
        })
    }
}

struct WakeOnDrop(mpsc::UnboundedSender<()>);

impl Drop for WakeOnDrop {
    fn drop(&mut self) {
        let _ = self.0.send(());
    }
}

fn lock(answers: &Mutex<Answers>) -> MutexGuard<'_, Answers> {
    answers
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The pages' answers and questions.
#[derive(Debug)]
pub(super) struct WebPages {
    questions: Arc<PageQuestions>,
    /// Taken once the window wakes on questions.
    woken: Option<mpsc::UnboundedReceiver<()>>,
    allowed_store: Option<AnswerStore>,
    blocked_store: Option<AnswerStore>,
}

impl Default for WebPages {
    fn default() -> Self {
        Self::new(&WebPageSettings::default(), None)
    }
}

impl WebPages {
    /// `profile` is the settings file the app writes.
    pub fn new(settings: &WebPageSettings, profile: Option<&Path>) -> Self {
        let mut allowed = settings.allowed.clone();
        let mut blocked = settings.blocked.clone();
        let allowed_store = profile
            .map(|profile| AnswerStore::open(profile.with_file_name(ALLOWED_FILE), &mut allowed));
        let blocked_store = profile
            .map(|profile| AnswerStore::open(profile.with_file_name(BLOCKED_FILE), &mut blocked));
        let (wake, woken) = mpsc::unbounded_channel();
        Self {
            questions: Arc::new(PageQuestions {
                answers: Mutex::new(Answers {
                    allowed,
                    blocked,
                    ..Answers::default()
                }),
                wake,
            }),
            woken: Some(woken),
            allowed_store,
            blocked_store,
        }
    }

    /// The first page that waits for an answer.
    pub fn question(&self) -> Option<String> {
        let mut answers = lock(&self.questions.answers);
        answers.waiting.retain(|(_, answer)| !answer.is_closed());
        answers.waiting.first().map(|(origin, _)| origin.clone())
    }

    pub fn allowed(&self) -> Vec<NeverAsk> {
        lock(&self.questions.answers).allowed.clone()
    }

    pub fn blocked(&self) -> Vec<NeverAsk> {
        lock(&self.questions.answers).blocked.clone()
    }

    /// Answers every connection of `origin` and remembers the answer.
    pub fn answer(&self, origin: &str, answer: PageAnswer) {
        let page = NeverAsk {
            id: origin.to_owned(),
            name: site(origin).to_owned(),
            address: None,
        };
        let mut answers = lock(&self.questions.answers);
        let answers = &mut *answers;
        match answer {
            PageAnswer::Allow => {
                change(
                    &self.blocked_store,
                    &mut answers.blocked,
                    |changes, supplied| {
                        changes.remove(origin, supplied);
                    },
                );
                change(
                    &self.allowed_store,
                    &mut answers.allowed,
                    |changes, supplied| {
                        changes.add(page, supplied);
                    },
                );
            }
            PageAnswer::Block => {
                change(
                    &self.allowed_store,
                    &mut answers.allowed,
                    |changes, supplied| {
                        changes.remove(origin, supplied);
                    },
                );
                change(
                    &self.blocked_store,
                    &mut answers.blocked,
                    |changes, supplied| {
                        changes.add(page, supplied);
                    },
                );
            }
            PageAnswer::NotNow => {
                answers.declined.insert(origin.to_owned());
            }
        }
        let admitted = answer == PageAnswer::Allow;
        for (_, waiting) in answers
            .waiting
            .extract_if(.., |(waiting, _)| waiting == origin)
        {
            let _ = waiting.send(admitted);
        }
    }

    /// Asks about `origin` again next time.
    pub fn forget(&self, origin: &str) {
        let mut answers = lock(&self.questions.answers);
        let answers = &mut *answers;
        for (store, list) in [
            (&self.allowed_store, &mut answers.allowed),
            (&self.blocked_store, &mut answers.blocked),
        ] {
            change(store, list, |changes, supplied| {
                changes.remove(origin, supplied)
            });
        }
    }
}

/// Saves an answer in `store`, or without a profile only in `list`.
fn change(
    store: &Option<AnswerStore>,
    list: &mut Vec<NeverAsk>,
    change: impl FnOnce(&mut NeverAskChanges, &[NeverAsk]),
) {
    match store {
        Some(store) => store.change(list, change),
        None => {
            let mut changes = NeverAskChanges::default();
            change(&mut changes, list);
            *list = changes.apply(list);
        }
    }
}

/// The page's address without its scheme, as the card names it.
fn site(origin: &str) -> &str {
    origin.split_once("://").map_or(origin, |(_, site)| site)
}

impl Player {
    /// What the inputs ask about web pages. The first call starts waking the
    /// window when a page asks.
    pub(super) fn page_gate(&mut self, cx: &mut Context<Self>) -> Arc<dyn PageGate> {
        if let Some(mut woken) = self.inputs.web_pages.woken.take() {
            cx.spawn(async move |this, cx| {
                while woken.recv().await.is_some() {
                    if this.update(cx, |_, cx| cx.notify()).is_err() {
                        return;
                    }
                }
            })
            .detach();
        }
        self.inputs.web_pages.questions.clone()
    }

    /// The card a waiting web page asks with, or else Funlink's.
    pub(super) fn connect_prompt(&mut self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        self.web_page_prompt(cx)
            .or_else(|| self.funlink_prompt(cx).map(IntoElement::into_any_element))
    }

    fn web_page_prompt(&mut self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let origin = self.inputs.web_pages.question()?;
        let theme = cx.theme();
        let (background, border, foreground, muted) = (
            theme.popover,
            theme.border,
            theme.popover_foreground,
            theme.muted_foreground,
        );
        let answer = |answer: PageAnswer| {
            let origin = origin.clone();
            cx.listener(move |player: &mut Player, _, _, cx| {
                cx.stop_propagation();
                player.inputs.web_pages.answer(&origin, answer);
                cx.notify();
            })
        };
        let title = tr().msg_web_page_title(site(&origin));
        let card = div()
            .id("web-page-question")
            .role(gpui::Role::Dialog)
            .aria_label(title.clone())
            .occlude()
            .relative()
            .child(self.live_cover())
            .w_full()
            .max_w(px(420.0))
            .p(px(16.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .rounded(px(16.0))
            .border_1()
            .border_color(border)
            .shadow_lg()
            .bg(background)
            .text_color(foreground)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(16.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(px(13.0))
                            .text_color(muted)
                            .child(tr().msg_web_page_detail()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        action(
                            "web-page-block",
                            ButtonKind::Text,
                            tr().msg_web_page_block(),
                            cx,
                        )
                        .on_click(answer(PageAnswer::Block)),
                    )
                    .child(div().flex_1())
                    .child(
                        action(
                            "web-page-not-now",
                            ButtonKind::Text,
                            tr().msg_web_page_not_now(),
                            cx,
                        )
                        .on_click(answer(PageAnswer::NotNow)),
                    )
                    .child(
                        action(
                            "web-page-allow",
                            ButtonKind::Filled,
                            tr().msg_web_page_allow(),
                            cx,
                        )
                        .on_click(answer(PageAnswer::Allow)),
                    ),
            );
        let raised = self.errors.showing_snackbar();
        Some(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(if raised { 60.0 } else { 16.0 }))
                .flex()
                .justify_center()
                .px(px(12.0))
                .child(card)
                .into_any_element(),
        )
    }

    /// The allowed and the blocked web pages, each with a button that
    /// forgets it.
    pub(super) fn web_page_lists(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        let pages = &self.inputs.web_pages;
        let list =
            |id: &'static str, heading: String, entries: Vec<NeverAsk>, cx: &mut Context<Self>| {
                let rows = entries.into_iter().map(|page| {
                    let origin = page.id.clone();
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .child(div().flex_1().min_w_0().truncate().child(page.name.clone()))
                        .child(
                            Button::new(gpui::ElementId::Name(format!("{id}-{}", page.id).into()))
                                .ghost()
                                .small()
                                .label(tr().msg_common_remove())
                                .accessibility_label(tr().msg_web_page_forget(&page.name))
                                .on_click(cx.listener(move |player, _, _, cx| {
                                    player.inputs.web_pages.forget(&origin);
                                    cx.notify();
                                })),
                        )
                });
                let rows: Vec<_> = rows.collect();
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(heading)
                    .when(rows.is_empty(), |list| {
                        list.child(div().text_color(muted).child(tr().msg_web_page_none()))
                    })
                    .children(rows)
            };
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(list(
                "web-page-allowed",
                tr().msg_web_page_allowed(),
                pages.allowed(),
                cx,
            ))
            .child(list(
                "web-page-blocked",
                tr().msg_web_page_blocked(),
                pages.blocked(),
                cx,
            ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(origin: &str) -> NeverAsk {
        NeverAsk {
            id: origin.into(),
            name: site(origin).into(),
            address: None,
        }
    }

    #[tokio::test]
    async fn a_page_waits_for_its_answer_and_later_ones_use_it() {
        let pages = WebPages::new(
            &WebPageSettings {
                allowed: vec![page("https://allowed.example")],
                blocked: vec![page("https://blocked.example")],
            },
            None,
        );
        let gate = pages.questions.clone();
        assert!(gate.admit("https://allowed.example").await);
        assert!(!gate.admit("https://blocked.example").await);

        let first = gate.admit("https://new.example");
        let second = gate.admit("https://new.example");
        assert_eq!(pages.question().as_deref(), Some("https://new.example"));
        pages.answer("https://new.example", PageAnswer::Allow);
        assert!(first.await && second.await);
        assert_eq!(pages.question(), None);
        assert!(gate.admit("https://new.example").await);
        assert!(pages.allowed().contains(&page("https://new.example")));

        let declined = gate.admit("https://later.example");
        pages.answer("https://later.example", PageAnswer::NotNow);
        assert!(!declined.await);
        assert!(!gate.admit("https://later.example").await);
        assert!(!pages.blocked().contains(&page("https://later.example")));

        pages.answer("https://new.example", PageAnswer::Block);
        assert!(!gate.admit("https://new.example").await);
        assert!(!pages.allowed().contains(&page("https://new.example")));
        pages.forget("https://new.example");
        assert!(pages.blocked() == [page("https://blocked.example")]);
    }

    #[test]
    fn a_question_whose_connection_left_is_dropped() {
        let pages = WebPages::default();
        drop(pages.questions.admit("https://gone.example"));
        assert_eq!(pages.question(), None);
    }

    #[test]
    fn answers_last_beside_the_profile_over_the_supplied_lists() -> std::io::Result<()> {
        let folder = tempfile::tempdir()?;
        let profile = folder.path().join("settings.json");
        let supplied = WebPageSettings {
            allowed: vec![page("https://supplied.example")],
            blocked: Vec::new(),
        };
        let pages = WebPages::new(&supplied, Some(&profile));
        pages.answer("https://supplied.example", PageAnswer::Block);
        pages.answer("https://new.example", PageAnswer::Allow);
        let restarted = WebPages::new(&supplied, Some(&profile));
        assert_eq!(restarted.allowed(), [page("https://new.example")]);
        assert_eq!(restarted.blocked(), [page("https://supplied.example")]);
        Ok(())
    }
}
