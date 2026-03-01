//! A Material 3 mixer console over the shared features.
//!
//! The mixer page shows one channel strip per axis: its output limits as a
//! two-handle fader, the live position and speed inside those limits, and a
//! 3D view of the device. Every other feature is reached through the
//! navigation rail and the side sheet, which host the same feature code the
//! classic interface uses, so both interfaces offer the same capabilities.

mod device;
pub(super) mod glyph;
mod launch;
mod live;
pub(super) mod mixer;
mod outputs;
mod pages;
mod sheet;
mod transport;

use gpui::{
    Animation, AnimationExt, AnyElement, App, AppContext, Bounds, ClickEvent, Context, Div, Hsla,
    InteractiveElement, IntoElement, ParentElement, Pixels, Point, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};
use gpui_component::{
    Icon, IconName, TitleBar,
    button::{Button, ButtonCustomVariant, ButtonVariants},
    menu::{DropdownMenu, PopupMenuItem},
};
use rfp_adapters::playback::PlaybackAction;
use rfp_core::axis::AxisId;

use super::{
    Placement, Shell, Surface,
    material::{self, ButtonKind, Disable, NavItem, Type, motion, shape},
    style::Style,
};
use crate::app::{
    Connection, ConnectionCommand, Player, information,
    motion::MotionSetting,
    plugins,
    settings::{OutputId, SourceId},
    shortcuts, widgets,
};
use crate::i18n::tr;

pub(in crate::app) use transport::{time_template, transport_time};

pub(in crate::app) struct Modern;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::app) enum Region {
    TopBar,
    Transport,
    Mixer,
    SourcePage,
    OutputsPage,
    PluginsPage,
    Overlay,
}

impl Shell for Modern {
    type Region = Region;

    const REGIONS: &'static [Region] = &[
        Region::TopBar,
        Region::Transport,
        Region::Mixer,
        Region::SourcePage,
        Region::OutputsPage,
        Region::PluginsPage,
        Region::Overlay,
    ];

    fn place(surface: Surface) -> Placement<Region> {
        match surface {
            Surface::Commands => Placement::In(Region::TopBar),
            Surface::PluginViews => Placement::In(Region::PluginsPage),
            Surface::Source => Placement::In(Region::SourcePage),
            Surface::Media => Placement::In(Region::Transport),
            Surface::Timeline | Surface::Markers => Placement::Within(Surface::Media),
            Surface::Axes => Placement::In(Region::Mixer),
            // Each channel strip draws its axis's live position and speed.
            Surface::Values => Placement::Within(Surface::Axes),
            Surface::Outputs => Placement::In(Region::OutputsPage),
            Surface::Errors | Surface::Connect => Placement::In(Region::Overlay),
        }
    }
}

/// Destinations of the navigation rail.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(in crate::app) enum Page {
    #[default]
    Mixer,
    Source,
    Outputs,
    Plugins,
}

impl Page {
    fn label(self) -> String {
        let tr = tr();
        match self {
            Self::Mixer => tr.msg_ui_page_mixer(),
            Self::Source => tr.msg_ui_page_source(),
            Self::Outputs => tr.msg_ui_page_outputs(),
            Self::Plugins => tr.msg_ui_page_plugins(),
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Mixer => IconName::Settings2.into(),
            Self::Source => IconName::Play.into(),
            Self::Outputs => IconName::Network.into(),
            Self::Plugins => Icon::default().path("rfp/puzzle.svg"),
        }
    }

    fn regions(self) -> &'static [Region] {
        match self {
            Self::Mixer => &[Region::Transport, Region::Mixer],
            Self::Source => &[Region::SourcePage],
            Self::Outputs => &[Region::OutputsPage],
            Self::Plugins => &[Region::PluginsPage],
        }
    }
}

/// The item whose complete settings the side sheet shows.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::app) enum Sheet {
    Axis(AxisId),
    Media,
    /// When the Source page looks for running apps.
    Source,
    /// The name and settings of the app or game edited on the Source page.
    Tile,
}

impl Sheet {
    /// A source's settings panels need the width of the classic narrow pane.
    const fn width(self) -> f32 {
        match self {
            Self::Tile => 420.0,
            Self::Axis(_) | Self::Media | Self::Source => SHEET_WIDTH,
        }
    }
}

/// Output limits the mixer edits.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(in crate::app) enum Target {
    /// Every output that drives an axis receives the same limits.
    #[default]
    All,
    Output(OutputId),
}

/// View state of the modern interface. Nothing here is saved.
#[derive(Debug, Default)]
pub(in crate::app) struct State {
    page: Page,
    sheet: Option<Sheet>,
    /// The sheet's last content, kept while it closes.
    shown: Option<Sheet>,
    target: Target,
    camera: device::Camera,
    /// The axis under the pointer, highlighted in strips and the device.
    hovered: Option<AxisId>,
    /// Pointer position of a running orbit or band drag.
    drag_origin: Option<(Point<Pixels>, f64)>,
    /// The moving parts drawn over the cached page.
    live: live::State,
    /// The app or game whose settings the Source page shows.
    editing: Option<pages::Tile>,
    /// The name field of the edited app or game.
    name_field: Option<pages::NameField>,
    /// The Source page's tiles when it was last shown, which tells added
    /// ones apart.
    shown_tiles: Option<Vec<pages::Tile>>,
    /// Tiles added to the Source page, and when, while they enter.
    entering: Vec<(pages::Tile, std::time::Instant)>,
    /// The tile being dragged to a new place on the Source page.
    dragging: Option<pages::Tile>,
    /// The Outputs page's outputs when it was last shown, which tells added
    /// ones apart.
    shown_outputs: Option<Vec<crate::app::settings::OutputId>>,
    /// Outputs added to the Outputs page, and when, while they enter.
    entering_outputs: Vec<(crate::app::settings::OutputId, std::time::Instant)>,
    /// The output being dragged to a new place on the Outputs page.
    dragging_output: Option<crate::app::settings::OutputId>,
    /// Where the Outputs page last laid out each card, which places a
    /// dragged one.
    output_slots: outputs::Slots,
    /// The launch command field of the edited source.
    launch_field: Option<pages::LaunchField>,
    /// A source started from the Source page, until it connects.
    launching: Option<launch::Launching>,
    /// Numbers each launch, so a replaced one stops trying.
    launches: u64,
    /// The Advanced setting expanded in the axis sheet, if any.
    expanded: Option<MotionSetting>,
    /// The width the open sheet was dragged to; every opening starts at the
    /// sheet's own width.
    sheet_width: Option<Pixels>,
    /// The axis sheet's scroll, which keeps keyboard focus in view.
    sheet_scroll: gpui::ScrollHandle,
    /// The page and the strip row, scrolled to a fader focused by keyboard.
    page_scroll: gpui::ScrollHandle,
    strips_scroll: gpui::ScrollHandle,
    /// Where each fader track was last painted, to reveal it before a key
    /// edits it.
    fader_bounds: std::rc::Rc<std::cell::RefCell<FaderBounds>>,
    /// Focus outside the sheet when it opened, restored when it closes.
    sheet_opener: Option<gpui::FocusHandle>,
    /// Where each axis sheet row was painted, to scroll a row that takes
    /// keyboard focus fully into view.
    sheet_rows: std::rc::Rc<std::cell::RefCell<SheetRows>>,
    /// Each Advanced row's focus, by setting.
    motion_focus: std::cell::RefCell<std::collections::HashMap<usize, gpui::FocusHandle>>,
    /// The window size at the last render; a resize hides faders again.
    viewport: std::cell::Cell<Option<gpui::Size<Pixels>>>,
    /// Each fader's focus handle, the fallback when the opener is gone.
    fader_focus: std::cell::RefCell<std::collections::HashMap<usize, gpui::FocusHandle>>,
    sheet_focus: Option<gpui::FocusHandle>,
    /// The fader last revealed for keyboard focus.
    revealed: std::cell::Cell<Option<usize>>,
    /// The fader that held focus at the last render, so a focus arrival can
    /// be told apart from a change of input mode.
    focused_fader: std::cell::Cell<Option<usize>>,
    /// What the last Stop ended, so Resume can bring it back.
    resume: Option<Resume>,
}

/// The playback and outputs a Stop ended. Each output is kept with its
/// instance, so a later output reusing an id is neither connected nor held.
#[derive(Debug)]
struct Resume {
    playing: bool,
    /// The outputs Stop disconnected, which Resume connects again.
    outputs: Vec<(OutputId, Option<u64>)>,
    /// Every output present at Stop. Automatic connects leave them alone
    /// until Resume or the user connects one, so a device that comes back
    /// cannot restart motion by itself.
    held: Vec<(OutputId, Option<u64>)>,
}

impl State {
    pub(in crate::app) fn close(&mut self) {
        self.sheet = None;
        self.shown = None;
    }

    /// Shows the settings of `source`, newly selected, in place of another
    /// source's. EDI has no tile of its own, so its selection closes them.
    pub(in crate::app) fn follow_selection(&mut self, source: SourceId) {
        if matches!(self.editing, Some(pages::Tile::Source(edited)) if edited != source) {
            self.editing = (source.kind != crate::app::settings::SourceKind::Edi)
                .then_some(pages::Tile::Source(source));
        }
    }

    /// Closes the settings of a source that left the Source page.
    pub(in crate::app) fn forget_source(&mut self, source: SourceId) {
        if self.editing == Some(pages::Tile::Source(source)) {
            self.editing = None;
            self.name_field = None;
            self.launch_field = None;
        }
        if self
            .launching
            .as_ref()
            .is_some_and(|launching| launching.source == source)
        {
            self.launching = None;
        }
    }
}

/// Each axis sheet row's painted bounds and the sheet offset at that time.
type SheetRows = std::collections::HashMap<SharedString, (Bounds<Pixels>, Pixels)>;

/// Each fader track's painted bounds with the strip and page offsets.
type FaderBounds = std::collections::HashMap<usize, (Bounds<Pixels>, Point<Pixels>)>;

const SHEET_WIDTH: f32 = 320.0;
/// A channel strip's width less its padding.
const STRIP_CHIP_WIDTH: f32 = mixer::STRIP_WIDTH - 8.0;
/// Fits the longest label, "Choose source".
const SOURCE_PICKER_WIDTH: f32 = 156.0;
/// Fits the longest connection label, "Disconnecting".
const CONNECT_WIDTH: f32 = 128.0;
/// The sidebar with labels, and with icons alone below the breakpoint.
const SIDEBAR_WIDTH: f32 = 148.0;
const SIDEBAR_COMPACT_WIDTH: f32 = 46.0;
const SIDEBAR_BREAKPOINT: f32 = 900.0;

impl Player {
    fn navigate(&mut self, page: Page, cx: &mut Context<Self>) {
        if self.modern.page != page {
            self.modern.page = page;
            // Sheets describe the mixer page, so they close with it.
            self.modern.sheet = None;
            cx.notify();
        }
    }

    /// Pauses playback and disconnects every output, stopping each device
    /// as its output closes, and remembers both for Resume. A repeated Stop
    /// adds to what the first one remembered, and the outputs it
    /// disconnected stay disconnected until Resume or the user connects
    /// them, even with auto-connect.
    pub(in crate::app) fn stop_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let playing = !self.media.paused;
        self.playback_command(PlaybackAction::SetPlaying(false), cx);
        let mut outputs = Vec::new();
        let mut held = Vec::new();
        for id in self.output_order.clone() {
            let output = (id, self.output_instance(id));
            held.push(output);
            if self.output_connection(id) != Connection::Disconnected {
                outputs.push(output);
                if let Some(entry) = self.output_entry(id) {
                    entry.halt_on_close();
                }
                self.command_output_connection(id, ConnectionCommand::Disconnect, window, cx);
            }
        }
        if !playing && held.is_empty() {
            return;
        }
        let resume = self.modern.resume.get_or_insert(Resume {
            playing: false,
            outputs: Vec::new(),
            held: Vec::new(),
        });
        resume.playing |= playing;
        for (list, added) in [(&mut resume.outputs, outputs), (&mut resume.held, held)] {
            for output in added {
                if !list.contains(&output) {
                    list.push(output);
                }
            }
        }
    }

    /// Reconnects the outputs and resumes the playback the last Stop ended.
    pub(in crate::app) fn resume_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(resume) = self.modern.resume.take() else {
            return;
        };
        for output in resume.outputs {
            let id = output.0;
            if self.stopped_output(output) && self.output_connection(id) == Connection::Disconnected
            {
                self.command_output_connection(id, ConnectionCommand::Connect, window, cx);
            }
        }
        if resume.playing {
            self.playback_command(PlaybackAction::SetPlaying(true), cx);
        }
        cx.notify();
    }

    /// Whether automatic connects leave `id` alone because it was present at
    /// the last Stop, as the same output.
    pub(in crate::app) fn auto_connect_suspended(&self, id: OutputId) -> bool {
        self.modern.resume.as_ref().is_some_and(|resume| {
            resume
                .held
                .iter()
                .any(|&(output, instance)| output == id && self.output_instance(id) == instance)
        })
    }

    /// The user connected `id` themselves, so automatic connects may reach
    /// it again and Resume no longer restores it.
    pub(in crate::app) fn forget_stopped_output(&mut self, id: OutputId) {
        if let Some(resume) = &mut self.modern.resume {
            resume.outputs.retain(|&(output, _)| output != id);
            resume.held.retain(|&(output, _)| output != id);
        }
    }

    /// Whether playback runs or any output is connected.
    pub(in crate::app) fn stoppable(&self) -> bool {
        !self.media.paused || self.outputs_live()
    }

    /// Whether any output is connected, connecting or disconnecting. An
    /// automatic connect attempt that has not connected yet does not count,
    /// so a failing auto-connect does not flash Stop every scan interval.
    fn outputs_live(&self) -> bool {
        self.output_order.iter().any(|&id| self.output_engaged(id))
    }

    /// Whether an output the last Stop ended still exists.
    fn stopped_output(&self, (id, instance): (OutputId, Option<u64>)) -> bool {
        self.output_order.contains(&id) && self.output_instance(id) == instance
    }

    /// Whether Resume shows in Stop's place: no output is connected, the
    /// last Stop left paused playback, a disconnected output or an output
    /// held from automatic connects to bring back, and none of its outputs
    /// is still connecting or disconnecting. Playback still running does not
    /// keep Stop once the outputs are off, since a source can ignore or drop
    /// the pause Stop sends. Resume answers single clicks only, so the second
    /// click of a double click on Stop cannot start the device again.
    pub(in crate::app) fn resumable(&self) -> bool {
        !self.outputs_live()
            && self.modern.resume.as_ref().is_some_and(|resume| {
                let held = resume
                    .held
                    .iter()
                    .filter(|&&output| self.stopped_output(output))
                    .map(|&(id, _)| self.output_connection(id));
                let mut settled = true;
                let mut restorable = resume.playing && self.media.paused;
                for connection in held {
                    settled &= !connection.busy();
                    restorable |= connection == Connection::Disconnected;
                }
                settled && restorable
            })
    }

    /// Whether the window shows output statistics such as the command rate:
    /// the classic output panels do, the modern interface only on its
    /// Outputs page.
    pub(in crate::app) fn output_statistics_shown(&self, cx: &App) -> bool {
        super::Interface::get(cx).settings.style == super::InterfaceStyle::Classic
            || self.modern.page == Page::Outputs
    }

    pub(in crate::app) fn active_outputs(&self) -> usize {
        self.output_order
            .iter()
            .filter(|&&id| self.output_connection(id) == Connection::Connected)
            .count()
    }

    pub(in crate::app) fn modern(
        &mut self,
        root: Div,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let style = Style::get(cx);
        let scheme = style.scheme;
        let page = self.modern.page;
        let top = self.modern_region(Region::TopBar, window, cx);
        let content: Vec<AnyElement> = page
            .regions()
            .iter()
            .flat_map(|&region| self.modern_region(region, window, cx))
            .collect();
        let animate = !cx.reduce_motion();
        // Fade through: the incoming page fades in and settles from 96 %.
        let body = div()
            .id(("modern-page", page as usize))
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            // The regions are direct children, so a region can be scrolled
            // to by its index.
            .track_scroll(&self.modern.page_scroll)
            .flex()
            .flex_col()
            .gap(px(8.0))
            .p(px(8.0))
            .pl(px(0.0))
            .children(content);
        let body = if animate {
            body.with_animation(
                ("modern-page-enter", page as usize),
                Animation::new(motion::MEDIUM2).with_easing(motion::emphasized_decelerate()),
                |page, progress| page.opacity(progress).mt(px(8.0 * (1.0 - progress))),
            )
            .into_any_element()
        } else {
            body.into_any_element()
        };
        let sheet = self.side_sheet(window, cx);
        let overlay = self.modern_region(Region::Overlay, window, cx);
        let viewport = window.viewport_size();
        if self.modern.viewport.replace(Some(viewport)) != Some(viewport) {
            self.modern.revealed.set(None);
        }
        root.size_full()
            .relative()
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" && this.modern.sheet.is_some() {
                    this.close_sheet(window, cx);
                    cx.stop_propagation();
                }
            }))
            .capture_any_mouse_down(cx.listener(|this, _, _, _| this.modern.revealed.set(None)))
            .on_scroll(cx.listener(|this, _: &gpui::ScrollEvent, _, _| {
                this.modern.revealed.set(None);
            }))
            .flex()
            .flex_col()
            .bg(style.background())
            .text_color(scheme.on_surface.hsla())
            .font_family(super::style::Interface::get(cx).font.clone())
            .text_size(px(13.0))
            .children(top)
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(self.rail(window, cx))
                    .child(
                        // The scrollbar sits in the page's right padding.
                        div()
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .flex()
                            .child(body)
                            .child(widgets::overflow_scrollbar(
                                &self.modern.page_scroll,
                                scheme.on_surface_variant.hsla().opacity(0.5),
                            )),
                    )
                    .children(sheet),
            )
            .children(overlay)
            .into_any_element()
    }

    fn timeline_empty(&self) -> bool {
        self.media_resource.is_none() && self.axes.iter().all(|axis| axis.resource.is_none())
    }

    fn modern_region(
        &mut self,
        region: Region,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        Modern::surfaces(region)
            .filter_map(|surface| self.modern_surface(surface, window, cx))
            .collect()
    }

    fn modern_surface(
        &mut self,
        surface: Surface,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        Some(match surface {
            Surface::Commands => self.top_bar(window, cx).into_any_element(),
            Surface::PluginViews => self.plugins_page(cx).into_any_element(),
            Surface::Source => self.source_page(window, cx).into_any_element(),
            Surface::Media => self.transport(window, cx).into_any_element(),
            // Without media or scripts there is nothing to chart or seek: one
            // quiet line says how to get a heatmap instead of empty lanes.
            Surface::Timeline if self.timeline_empty() => {
                let scheme = Style::get(cx).scheme;
                Type::BodyMedium
                    .apply(div())
                    .flex()
                    .items_center()
                    .justify_center()
                    .min_h(px(28.0))
                    .px(px(12.0))
                    .py(px(4.0))
                    .text_center()
                    .rounded(shape::SMALL)
                    .bg(scheme.surface_container_highest.hsla())
                    .text_color(scheme.on_surface_variant.hsla())
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .text_center()
                            .child(tr().msg_ui_timeline_empty()),
                    )
                    .into_any_element()
            }
            Surface::Markers if self.timeline_empty() => return None,
            // The live layer draws the playback position over the lanes.
            Surface::Timeline => div()
                .relative()
                .child(self.heatmap(false, cx))
                .child(live::anchor(&self.modern.live.anchors, live::Slot::Lanes))
                .into_any_element(),
            Surface::Markers => div()
                .relative()
                .w_full()
                .child(self.markers.clone())
                .child(live::anchor(&self.modern.live.anchors, live::Slot::Markers))
                .into_any_element(),
            Surface::Axes => self.mixer(window, cx).into_any_element(),
            // Drawn by each channel strip.
            Surface::Values => return None,
            Surface::Outputs => self.outputs_page(window, cx).into_any_element(),
            Surface::Errors => return self.error_snackbar(cx).map(IntoElement::into_any_element),
            Surface::Connect => return self.connect_prompt(cx),
        })
    }

    fn rail(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pages: Vec<(Page, gpui::FocusHandle)> = [Page::Mixer, Page::Source, Page::Outputs]
            .into_iter()
            .chain(self.plugins.read(cx).has_views().then_some(Page::Plugins))
            .map(|page| {
                let focus = window
                    .use_keyed_state(("modern-rail-focus", page as usize), cx, |_, cx| {
                        cx.focus_handle().tab_stop(true)
                    })
                    .read(cx)
                    .clone();
                (page, focus)
            })
            .collect();
        let current = self.modern.page;
        let order = pages.clone();
        // Narrow windows keep the icons and move the labels into tooltips.
        let compact = f32::from(window.viewport_size().width) < SIDEBAR_BREAKPOINT;
        div()
            .id("modern-rail")
            // Up and Down move between pages, as in a vertical tab list.
            .on_key_down(
                cx.listener(move |this, event: &gpui::KeyDownEvent, window, cx| {
                    let step: isize = match event.keystroke.key.as_str() {
                        "up" => -1,
                        "down" => 1,
                        _ => return,
                    };
                    // Arrows move from the focused tab, if one is.
                    let at = order
                        .iter()
                        .position(|(_, focus)| focus.is_focused(window))
                        .or_else(|| order.iter().position(|(page, _)| *page == this.modern.page))
                        .unwrap_or(0);
                    let next = (at as isize + step).rem_euclid(order.len() as isize) as usize;
                    // Focus follows the selection, so Enter keeps it.
                    let (page, focus) = &order[next];
                    focus.focus(window, cx);
                    this.navigate(*page, cx);
                    cx.stop_propagation();
                }),
            )
            .role(gpui::Role::TabList)
            .aria_orientation(gpui::Orientation::Vertical)
            .flex()
            .flex_col()
            .gap(px(2.0))
            .w(px(if compact {
                SIDEBAR_COMPACT_WIDTH
            } else {
                SIDEBAR_WIDTH
            }))
            .flex_shrink_0()
            .p(px(8.0))
            .children(pages.into_iter().map(|(page, focus)| {
                let view = cx.entity().downgrade();
                NavItem::new(
                    ("modern-rail", page as usize),
                    page.icon(),
                    page.label(),
                    page == current,
                    focus,
                    move |_, cx| {
                        let _ = view.update(cx, |this, cx| this.navigate(page, cx));
                    },
                )
                .compact(compact)
            }))
    }

    fn top_bar(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Narrow windows drop the title, then the status text, then button
        // labels, so Stop and the commands always stay visible.
        let width = f32::from(window.viewport_size().width);
        let titled = width >= 1100.0;
        let status_text = width >= 900.0;
        let compact = width < 760.0;
        let style = Style::get(cx);
        let scheme = style.scheme;
        let active = self.active_outputs();
        let stoppable = self.stoppable();
        let resumable = self.resumable();
        let plugins = self.plugins.clone();
        let shortcuts = self.shortcuts.clone();
        let devices = self.devices.clone();
        let player = cx.entity().downgrade();
        let tr = tr();
        TitleBar::new()
            .h(px(44.0))
            // On macOS the window's traffic lights sit at the start of the bar.
            .pl(px(if cfg!(target_os = "macos") {
                82.0
            } else {
                12.0
            }))
            .border_b_1()
            .border_color(scheme.outline_variant.hsla().opacity(0.6))
            .bg(style.background())
            .text_color(scheme.on_surface.hsla())
            .child(
                div()
                    .flex()
                    .flex_1()
                    .items_center()
                    .gap(px(12.0))
                    .min_w_0()
                    .overflow_hidden()
                    .when(titled, |bar| {
                        bar.child(
                            Type::TitleMedium
                                .apply(div())
                                .min_w_0()
                                .flex_shrink(1.0)
                                .truncate()
                                .child(crate::APP_NAME),
                        )
                    })
                    .child(
                        div()
                            .flex_shrink_0()
                            .child(self.source_switcher(compact, cx)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(2.0))
                    .pl(px(8.0))
                    .pr(px(if compact { 4.0 } else { 8.0 }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .mr(px(8.0))
                            .text_color(scheme.on_surface_variant.hsla())
                            .child(status_dot(if active > 0 {
                                scheme.success.hsla()
                            } else {
                                scheme.outline.hsla()
                            }))
                            .when(status_text, |status| {
                                status.child(
                                    Type::LabelMedium
                                        .apply(div())
                                        .child(tr.msg_ui_top_bar_outputs_active(active)),
                                )
                            }),
                    )
                    .child(if resumable {
                        material::button(
                            "modern-resume-all",
                            ButtonKind::Tonal,
                            if compact {
                                String::new()
                            } else {
                                tr.msg_ui_top_bar_resume()
                            },
                            Some(Icon::new(IconName::Play)),
                            cx,
                        )
                        .when(compact, |button| button.w(px(28.0)).px_0())
                        .accessibility_label(tr.msg_ui_top_bar_resume())
                        .tooltip(tr.msg_ui_top_bar_resume_tooltip())
                        .on_click(cx.listener(
                            |this, event: &ClickEvent, window, cx| {
                                if event.click_count() <= 1 {
                                    this.resume_all(window, cx);
                                }
                            },
                        ))
                    } else {
                        // Red only while there is something to stop.
                        material::button(
                            "modern-stop-all",
                            if stoppable {
                                ButtonKind::Danger
                            } else {
                                ButtonKind::Tonal
                            },
                            if compact {
                                String::new()
                            } else {
                                tr.msg_common_stop()
                            },
                            Some(Icon::new(IconName::Square)),
                            cx,
                        )
                        .when(compact, |button| button.w(px(28.0)).px_0())
                        .accessibility_label(tr.msg_common_stop())
                        .tooltip(tr.msg_ui_top_bar_stop_tooltip())
                        .m3_disabled(!stoppable, cx)
                        .on_click(cx.listener(|this, _, window, cx| this.stop_all(window, cx)))
                    })
                    .child(
                        material::icon_button(
                            "modern-plugins",
                            Icon::default().path("rfp/puzzle.svg"),
                            tr.msg_ui_page_plugins(),
                            false,
                            cx,
                        )
                        .on_click(move |_, window, cx| {
                            plugins::open_status(plugins.clone(), window, cx)
                        }),
                    )
                    .child(
                        material::icon_button(
                            "modern-settings",
                            IconName::Settings,
                            tr.msg_common_settings(),
                            false,
                            cx,
                        )
                        .on_click(move |_, window, cx| {
                            shortcuts::open_settings(
                                shortcuts.clone(),
                                devices.clone(),
                                player.clone(),
                                window,
                                cx,
                            )
                        }),
                    )
                    .child(
                        material::icon_button(
                            "modern-information",
                            IconName::Info,
                            tr.msg_ui_top_bar_information(),
                            false,
                            cx,
                        )
                        .on_click(|_, window, cx| information::open(window, cx)),
                    ),
            )
    }

    /// The selected media source with its connection, as an assist chip.
    fn source_switcher(&self, compact: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let scheme = Style::get(cx).scheme;
        let selected = self.selected_source;
        let status = if self.current_source == Some(selected) {
            self.connection
        } else {
            Connection::Disconnected
        };
        let connected = status == Connection::Connected;
        let cancel = self.can_cancel_source_connection();
        let tr = tr();
        let action: SharedString = match (cancel, status) {
            (true, _) => tr.msg_ui_top_bar_cancel_connection(),
            (false, Connection::Connected) => tr.msg_common_disconnect(),
            (false, Connection::Connecting) => tr.msg_ui_top_bar_connecting(),
            (false, Connection::Disconnecting) => tr.msg_ui_top_bar_disconnecting(),
            (false, Connection::Disconnected) => tr.msg_common_connect(),
        }
        .into();
        // With no source shown, the field asks for one instead of naming a
        // hidden source.
        let chosen: SharedString = if self.source_tabs.is_empty() {
            tr.msg_ui_top_bar_choose_source().into()
        } else if let Some(peer) = self
            .fapland_peer()
            .filter(|_| self.current_source == Some(selected))
        {
            format!("{} · {}", self.source_label(selected), peer.application).into()
        } else {
            self.source_label(selected)
        };
        let tabs: Vec<_> = self
            .source_tabs
            .iter()
            .map(|&source| (source, self.source_label(source)))
            .collect();
        let owner = cx.entity().downgrade();
        let visible = self.source_is_visible(selected);
        let can_connect = visible && (connected || self.source_can_connect(selected, cx));
        div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(
                Button::new("modern-source-picker")
                    .custom(
                        ButtonCustomVariant::new(cx)
                            .color(gpui::transparent_black())
                            .foreground(scheme.on_surface.hsla())
                            .hover(scheme.on_surface.hsla().opacity(0.08))
                            .active(scheme.on_surface.hsla().opacity(0.10)),
                    )
                    .h(px(28.0))
                    // Fixed widths keep the bar still when the source or its
                    // connection changes.
                    .w(px(if compact { 120.0 } else { SOURCE_PICKER_WIDTH }))
                    .px(px(8.0))
                    .rounded(shape::SMALL)
                    .border_1()
                    .border_color(scheme.outline_variant.hsla())
                    .child(
                        div()
                            .flex()
                            .w_full()
                            .items_center()
                            .gap(px(8.0))
                            .child(status_dot(connection_color(status, &Style::get(cx))))
                            .child(
                                Type::LabelLarge
                                    .apply(div())
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .child(chosen.clone()),
                            )
                            .child(
                                Icon::new(IconName::ChevronDown)
                                    .size(px(14.0))
                                    .text_color(scheme.on_surface_variant.hsla()),
                            ),
                    )
                    .accessibility_label(tr.msg_ui_top_bar_media_source(chosen.clone()))
                    .dropdown_menu(move |mut menu, _, _| {
                        let tr = crate::i18n::tr();
                        if tabs.is_empty() {
                            menu = menu.item(
                                PopupMenuItem::new(tr.msg_ui_top_bar_no_sources()).disabled(true),
                            );
                        }
                        for (source, label) in tabs.iter().cloned() {
                            let owner = owner.clone();
                            menu = menu.item(
                                PopupMenuItem::new(label)
                                    .checked(source == selected)
                                    .on_click(move |_, _, cx| {
                                        let _ = owner.update(cx, |this, cx| {
                                            this.selected_source = source;
                                            this.modern.follow_selection(source);
                                            cx.notify();
                                        });
                                    }),
                            );
                        }
                        let owner = owner.clone();
                        menu.separator().item(
                            PopupMenuItem::new(tr.msg_ui_top_bar_manage_sources()).on_click(
                                move |_, _, cx| {
                                    let _ = owner
                                        .update(cx, |this, cx| this.navigate(Page::Source, cx));
                                },
                            ),
                        )
                    }),
            )
            .child(
                material::button(
                    "modern-source-connect",
                    ButtonKind::Tonal,
                    if compact {
                        SharedString::default()
                    } else {
                        action.clone()
                    },
                    // Compact Disconnect differs from Stop and names itself.
                    Some(match (cancel, connected, compact) {
                        (true, _, _) => Icon::default().path("rfp/close.svg"),
                        (false, true, true) => Icon::default().path("rfp/power-plug-off.svg"),
                        (false, true, false) => Icon::new(IconName::Square),
                        (false, false, _) => Icon::new(IconName::Play),
                    }),
                    cx,
                )
                .when(compact, |button| {
                    button.w(px(28.0)).px_0().tooltip(action.clone())
                })
                .when(!compact, |button| button.w(px(CONNECT_WIDTH)))
                .accessibility_label(action)
                .when(!cancel && !visible, |button| {
                    button.tooltip(tr.msg_ui_top_bar_source_hidden())
                })
                .when(!cancel && visible && !can_connect, |button| {
                    button.tooltip(tr.msg_ui_top_bar_source_incomplete())
                })
                .m3_disabled(!cancel && (!can_connect || self.connection.busy()), cx)
                .on_click(cx.listener(|this, _, window, cx| this.toggle_connect(window, cx))),
            )
    }
}

fn output_label(id: OutputId) -> SharedString {
    let kind = id.kind.display_name();
    if id.index == 0 {
        kind.into()
    } else {
        format!("{kind} {}", id.index).into()
    }
}

/// Scrolls `scroll` until the span from `top` to `bottom`, painted when the
/// offset was `painted`, is visible. Returns whether it moved.
fn reveal_in(scroll: &gpui::ScrollHandle, top: Pixels, bottom: Pixels, painted: Pixels) -> bool {
    let view = scroll.bounds();
    let moved = scroll.offset().y - painted;
    let (top, bottom) = (top + moved, bottom + moved);
    let shift = reveal_shift(top, bottom, view.top(), view.bottom());
    if shift == px(0.0) {
        return false;
    }
    let mut offset = scroll.offset();
    offset.y = (offset.y + shift).clamp(-scroll.max_offset().y, px(0.0));
    scroll.set_offset(offset);
    true
}

/// The translation needed to see a span, favoring its start if it is too large.
fn reveal_shift(start: Pixels, end: Pixels, view_start: Pixels, view_end: Pixels) -> Pixels {
    if start < view_start {
        view_start - start
    } else if end > view_end {
        (view_end - end).max(view_start - start)
    } else {
        px(0.0)
    }
}

fn page_header(title: impl Into<SharedString>, cx: &App) -> Div {
    Type::TitleLarge
        .apply(div())
        .text_color(Style::get(cx).scheme.on_surface.hsla())
        .child(title.into())
}

fn section_label(title: impl Into<SharedString>, cx: &App) -> Div {
    Type::TitleSmall
        .apply(div())
        .px(px(4.0))
        .text_color(Style::get(cx).scheme.primary.hsla())
        .child(title.into())
}

pub(super) fn status_dot(color: Hsla) -> Div {
    div().size(px(8.0)).flex_shrink_0().rounded_full().bg(color)
}

pub(super) fn connection_color(connection: Connection, style: &Style) -> Hsla {
    match connection {
        Connection::Connected => style.scheme.success.hsla(),
        Connection::Connecting | Connection::Disconnecting => style.scheme.warning.hsla(),
        Connection::Disconnected => style.scheme.outline.hsla(),
    }
}

pub(super) fn clock(seconds: f64) -> String {
    let total = seconds.max(0.0) as u64;
    let (hours, minutes, seconds) = (total / 3600, total / 60 % 60, total % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// An empty drag preview; faders and the device view draw their own feedback.
struct Nothing;

impl gpui::Render for Nothing {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn nothing(cx: &mut App) -> gpui::Entity<Nothing> {
    cx.new(|_| Nothing)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_formats_minutes_and_hours() {
        assert_eq!(clock(768.4), "12:48");
        assert_eq!(clock(3725.0), "1:02:05");
        assert_eq!(clock(-1.0), "0:00");
    }
}
