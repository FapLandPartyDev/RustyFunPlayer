//! Chapters and bookmarks share the original marker strip. Collection identity,
//! the first non-null axis collection, and empty collections stay distinct.

use crate::app::theme::colors;
use std::sync::Arc;

use gpui::{
    Anchor, AnyElement, AvailableSpace, Context, EventEmitter, IntoElement, Pixels, Point, Render,
    SharedString, Window, anchored, canvas, deferred, div, point, prelude::*, px, rgb, rgba, size,
};
use rfp_core::{
    script::{Bookmarks, Chapters},
    time::{TimeSpan, TimeSpanError},
};

use super::{theme::Palette, timeline};
use crate::i18n::tr;

const COLORS: [u32; 7] = [
    0xd94452, 0xe86c3f, 0xf5ba45, 0x8ac045, 0x35bb9b, 0x5690dc, 0x967ada,
];

#[derive(Clone, Debug)]
pub struct SeekRequest(pub Result<TimeSpan, TimeSpanError>);

#[derive(Debug)]
struct Chapter {
    name: SharedString,
    start: f64,
    end: f64,
    left: f64,
    middle_width: f64,
    color: u32,
}

#[derive(Debug)]
struct Bookmark {
    name: SharedString,
    position: f64,
    left: f64,
}

#[derive(Debug, Default)]
pub struct Markers {
    chapters: Option<Arc<Chapters>>,
    bookmarks: Option<Arc<Bookmarks>>,
    duration: f64,
    position: f64,
    width: f64,
    height: f64,
    origin: Point<Pixels>,
    hovered: Option<Hover>,
    tooltip_open: bool,
    tooltip_content: Option<PopupContent>,
    scrubber: timeline::Scrubber,
    /// Whether another layer draws the scrubber over the strip.
    scrubber_elsewhere: bool,
    chapter_models: Vec<Chapter>,
    bookmark_models: Vec<Bookmark>,
}

impl EventEmitter<SeekRequest> for Markers {}

impl Markers {
    pub(super) fn cursor_moved(&self, position: f64, duration: f64, window: &Window) -> bool {
        self.scrubber.moved(position, duration, window)
    }

    /// Lets another layer draw the playback position over the strip, with the
    /// scrubber it returns.
    pub(super) fn draw_scrubber_elsewhere(&mut self, elsewhere: bool) -> timeline::Scrubber {
        self.scrubber_elsewhere = elsewhere;
        self.scrubber.clone()
    }

    pub fn update(
        &mut self,
        chapters: Option<Arc<Chapters>>,
        bookmarks: Option<Arc<Bookmarks>>,
        duration: f64,
        position: f64,
    ) {
        let changed = !same(&self.chapters, &chapters)
            || !same(&self.bookmarks, &bookmarks)
            || self.duration.to_bits() != duration.to_bits();
        self.chapters = chapters;
        self.bookmarks = bookmarks;
        self.duration = duration;
        if changed {
            self.refresh();
        }
        self.position = position;
    }

    fn refresh(&mut self) {
        self.hovered = None;
        self.tooltip_open = false;
        self.tooltip_content = None;
        self.chapter_models.clear();
        self.bookmark_models.clear();
        if !self.duration.is_finite()
            || self.duration <= 0.0
            || self.width < 1.0
            || self.height < 1.0
        {
            return;
        }
        let multiplier = self.width / self.duration;
        if let Some(chapters) = &self.chapters {
            for chapter in chapters.iter() {
                if chapter.end < 0.0 || chapter.start > self.duration {
                    continue;
                }
                let start = if chapter.start < 0.0 {
                    0.0
                } else {
                    chapter.start
                };
                let end = if chapter.end > self.duration {
                    self.duration
                } else {
                    chapter.end
                };
                let left = (start * multiplier).floor();
                let right = (end * multiplier).floor();
                self.chapter_models.push(Chapter {
                    name: chapter
                        .name
                        .as_ref()
                        .map(super::display_text)
                        .unwrap_or_default(),
                    start,
                    end,
                    left,
                    middle_width: {
                        let width = right - left - 12.0;
                        if width.is_nan() || width > 0.0 {
                            width
                        } else {
                            0.0
                        }
                    },
                    color: COLORS[self.chapter_models.len() % COLORS.len()],
                });
            }
        }
        if let Some(bookmarks) = &self.bookmarks {
            for bookmark in bookmarks.iter() {
                if bookmark.position < 0.0 || bookmark.position > self.duration {
                    continue;
                }
                self.bookmark_models.push(Bookmark {
                    name: bookmark
                        .name
                        .as_ref()
                        .map(super::display_text)
                        .unwrap_or_default(),
                    position: bookmark.position,
                    left: (bookmark.position * multiplier).floor(),
                });
            }
        }
    }

    fn seek(&mut self, seconds: f64, cx: &mut Context<Self>) {
        cx.emit(SeekRequest(TimeSpan::from_seconds(seconds)));
    }
}

impl Render for Markers {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let duration = self.duration;
        let position = self.position;
        let entity = cx.entity().downgrade();
        let scrubber = (!self.scrubber_elsewhere).then(|| self.scrubber.clone());
        let popup = self.popup(window, cx);
        let card = div()
            .relative()
            .size_full()
            .rounded(px(4.0))
            .overflow_hidden()
            .shadow_sm()
            .child(
                canvas(
                    |_, _, _| (),
                    |bounds, (), window, cx| {
                        timeline::checkerboard(bounds, 0.0, window, Palette::get(cx));
                    },
                )
                .size_full(),
            )
            .children(
                self.chapter_models
                    .iter()
                    .enumerate()
                    .map(|(index, chapter)| {
                        let start = chapter.start;
                        let end = chapter.end;
                        div()
                            .id(("chapter", index))
                            .hover_listener_mode(gpui::HoverListenerMode::InputModalityIndependent)
                            .absolute()
                            .top_0()
                            .left(px(chapter.left as f32))
                            .h_full()
                            .w(px((chapter.middle_width + 12.0) as f32))
                            .bg(rgb(chapter.color))
                            .on_hover(cx.listener(move |this, entered, _, cx| {
                                this.hover(Hover::ChapterRoot(index), *entered, cx);
                            }))
                            .child(
                                div()
                                    .absolute()
                                    .size_full()
                                    .border(px(0.5))
                                    .border_color(rgba(colors::SHADE)),
                            )
                            .child(
                                div()
                                    .id(("chapter-middle", index))
                                    .hover_listener_mode(
                                        gpui::HoverListenerMode::InputModalityIndependent,
                                    )
                                    .absolute()
                                    .top_0()
                                    .left(px(6.0))
                                    .w(px(chapter.middle_width as f32))
                                    .h_full()
                                    .on_hover(cx.listener(move |this, hovered, _, cx| {
                                        this.hover(Hover::ChapterMiddle(index), *hovered, cx);
                                    })),
                            )
                            .child(
                                div()
                                    .id(("chapter-start", index))
                                    .hover_listener_mode(
                                        gpui::HoverListenerMode::InputModalityIndependent,
                                    )
                                    .absolute()
                                    .top_0()
                                    .left_0()
                                    .w(px(6.0))
                                    .h_full()
                                    .cursor_pointer()
                                    .hover(|style| {
                                        style.border_l_3().border_color(rgba(colors::SHADE))
                                    })
                                    .on_click(
                                        cx.listener(move |this, _, _, cx| this.seek(start, cx)),
                                    )
                                    .on_hover(cx.listener(move |this, hovered, _, cx| {
                                        this.hover(Hover::ChapterStart(index), *hovered, cx);
                                    })),
                            )
                            .child(
                                div()
                                    .id(("chapter-end", index))
                                    .hover_listener_mode(
                                        gpui::HoverListenerMode::InputModalityIndependent,
                                    )
                                    .absolute()
                                    .top_0()
                                    .right_0()
                                    .w(px(6.0))
                                    .h_full()
                                    .cursor_pointer()
                                    .hover(|style| {
                                        style.border_r_3().border_color(rgba(colors::SHADE))
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| this.seek(end, cx)))
                                    .on_hover(cx.listener(move |this, hovered, _, cx| {
                                        this.hover(Hover::ChapterEnd(index), *hovered, cx);
                                    })),
                            )
                    }),
            )
            .children(
                self.bookmark_models
                    .iter()
                    .enumerate()
                    .map(|(index, bookmark)| {
                        let position = bookmark.position;
                        div()
                            .id(("bookmark", index))
                            .hover_listener_mode(gpui::HoverListenerMode::InputModalityIndependent)
                            .absolute()
                            .top_0()
                            .left(px((bookmark.left - 3.0) as f32))
                            .w(px(7.0))
                            .h_full()
                            .px(px(2.0))
                            .group("bookmark")
                            .cursor_pointer()
                            .child(
                                div()
                                    .size_full()
                                    .bg(rgba(colors::SHADE))
                                    .opacity(0.56)
                                    .group_hover("bookmark", |style| style.opacity(1.0)),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| this.seek(position, cx)))
                            .on_hover(cx.listener(move |this, hovered, _, cx| {
                                this.hover(Hover::Bookmark(index), *hovered, cx);
                            }))
                    }),
            )
            .children(scrubber.map(|scrubber| {
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| {
                        scrubber.paint(bounds, position, duration, true, window);
                    },
                )
                .absolute()
                .size_full()
            }))
            .on_children_prepainted(move |bounds, _, cx| {
                let Some(bounds) = bounds.first() else { return };
                let width = f64::from(f32::from(bounds.size.width));
                let height = f64::from(f32::from(bounds.size.height));
                let _ = entity.update(cx, |this, cx| {
                    let moved = this.origin != bounds.origin;
                    this.origin = bounds.origin;
                    if this.width.to_bits() != width.to_bits()
                        || this.height.to_bits() != height.to_bits()
                    {
                        this.width = width;
                        this.height = height;
                        this.refresh();
                        cx.notify();
                    } else if moved && this.hovered.is_some() {
                        cx.notify();
                    }
                });
            });
        div()
            .relative()
            .h(px(18.0))
            .flex_shrink_0()
            .w_full()
            .child(card)
            .when_some(popup, |view, popup| view.child(popup))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Hover {
    ChapterRoot(usize),
    ChapterStart(usize),
    ChapterMiddle(usize),
    ChapterEnd(usize),
    Bookmark(usize),
}

#[derive(Clone, Copy, Debug)]
enum MarkerKind {
    Bookmark,
    Chapter,
}

#[derive(Debug)]
struct PopupContent {
    kind: MarkerKind,
    name: SharedString,
    first: TimeSpan,
    last: Option<TimeSpan>,
}

impl Markers {
    fn hover(&mut self, target: Hover, entered: bool, cx: &mut Context<Self>) {
        self.hovered = Some(target);
        self.tooltip_open = entered
            || matches!(
                target,
                Hover::ChapterStart(_) | Hover::ChapterMiddle(_) | Hover::ChapterEnd(_)
            );
        if entered && !matches!(target, Hover::ChapterRoot(_)) {
            // Target/open change before the fallible content factory. Leaving
            // a chapter subregion keeps its content open until the next event.
            match self.content(target) {
                Ok(content) => self.tooltip_content = content,
                Err(error) => cx.emit(SeekRequest(Err(error))),
            }
        }
        cx.notify();
    }

    fn content(&self, target: Hover) -> Result<Option<PopupContent>, TimeSpanError> {
        let (kind, name, first, last) = match target {
            Hover::ChapterRoot(_) => return Ok(None),
            Hover::Bookmark(index) => {
                let Some(bookmark) = self.bookmark_models.get(index) else {
                    return Ok(None);
                };
                (
                    MarkerKind::Bookmark,
                    bookmark.name.clone(),
                    bookmark.position,
                    None,
                )
            }
            Hover::ChapterStart(index) | Hover::ChapterMiddle(index) | Hover::ChapterEnd(index) => {
                let Some(chapter) = self.chapter_models.get(index) else {
                    return Ok(None);
                };
                match target {
                    Hover::ChapterStart(_) => (
                        MarkerKind::Chapter,
                        chapter.name.clone(),
                        chapter.start,
                        None,
                    ),
                    Hover::ChapterEnd(_) => {
                        (MarkerKind::Chapter, chapter.name.clone(), chapter.end, None)
                    }
                    _ => (
                        MarkerKind::Chapter,
                        chapter.name.clone(),
                        chapter.start,
                        Some(chapter.end),
                    ),
                }
            }
        };
        Ok(Some(PopupContent {
            kind,
            name,
            first: TimeSpan::from_seconds(first)?,
            last: last.map(TimeSpan::from_seconds).transpose()?,
        }))
    }

    fn popup(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.tooltip_open {
            return None;
        }
        let content = self.tooltip_content.as_ref();
        let center = match self.hovered? {
            Hover::Bookmark(index) => self.bookmark_models.get(index)?.left + 0.5,
            Hover::ChapterStart(index) => self.chapter_models.get(index)?.left + 3.0,
            Hover::ChapterEnd(index) => {
                let chapter = self.chapter_models.get(index)?;
                chapter.left + chapter.middle_width + 9.0
            }
            Hover::ChapterRoot(index) | Hover::ChapterMiddle(index) => {
                let chapter = self.chapter_models.get(index)?;
                chapter.left + (chapter.middle_width + 12.0) / 2.0
            }
        };
        let palette = Palette::get(cx);
        let card = || {
            div().child(
                div()
                    .m(px(10.0))
                    .p(px(5.0))
                    .rounded(px(4.0))
                    .shadow_md()
                    .bg(palette.panel())
                    .text_color(palette.text(0x000000dd, 0xffffffdd))
                    .font_family(crate::assets::FONT_FAMILY)
                    .text_size(px(13.0))
                    .line_height(px(15.234375))
                    .flex()
                    .flex_col()
                    .items_center()
                    .whitespace_nowrap()
                    .when_some(content, |view, content| {
                        view.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(5.0))
                                .child(match content.kind {
                                    MarkerKind::Bookmark => tr().msg_media_marker_bookmark(),
                                    MarkerKind::Chapter => tr().msg_media_marker_chapter(),
                                })
                                .child(
                                    div()
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .child(content.name.clone()),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(5.0))
                                .child(time(content.first))
                                .when_some(content.last, |row, last| {
                                    row.child("-").child(time(last))
                                }),
                        )
                    }),
            )
        };
        let dimensions = card().into_any_element().layout_as_root(
            size(AvailableSpace::MaxContent, AvailableSpace::MaxContent),
            window,
            cx,
        );
        let center = self.origin + point(px(center as f32), px(self.height as f32 / 2.0 - 40.0));
        Some(
            deferred(
                anchored()
                    .anchor(Anchor::TopCenter)
                    .position(center - point(px(0.0), dimensions.height / 2.0))
                    .snap_to_window()
                    .child(card().id("marker-popup").on_mouse_move(cx.listener(
                        |this, _, _, cx| {
                            this.tooltip_open = false;
                            cx.notify();
                        },
                    ))),
            )
            .into_any_element(),
        )
    }
}

fn same<T>(left: &Option<Arc<T>>, right: &Option<Arc<T>>) -> bool {
    match (left, right) {
        (Some(left), Some(right)) => Arc::ptr_eq(left, right),
        (None, None) => true,
        _ => false,
    }
}

pub(super) fn time(time: TimeSpan) -> String {
    let millis = time.ticks().unsigned_abs() / 10_000;
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        millis / 3_600_000 % 24,
        millis / 60_000 % 60,
        millis / 1_000 % 60,
        millis % 1_000
    )
}
