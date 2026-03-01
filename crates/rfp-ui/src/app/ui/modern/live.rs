//! The moving parts of the modern interface, drawn apart from the page.
//!
//! Playback changes only fader levels, glyphs, speed meters, position
//! readouts, the device scene, the clock and the scrubber. The page around
//! them is a cached view: a playback frame reuses its layout and paint
//! instead of building every control again. The page records where each
//! moving part goes, and this layer draws them there, on top of it. Only
//! this layer renders at the display rate, and it reads the motion owner's
//! newest values each frame instead of waiting for the next UI refresh.

use std::{cell::RefCell, collections::HashMap, fmt, rc::Rc};

use gpui::{
    AnyElement, App, AppContext, Bounds, ContentMask, Context, Element, ElementId, Entity,
    GlobalElementId, InspectorElementId, IntoElement, LayoutId, ParentElement, Pixels, Render,
    StyleRefinement, Styled, Subscription, WeakEntity, Window, canvas, div,
};
use rfp_core::{axis::AxisId, playback::AxisState};

use super::{
    super::{material::Type, style::Style},
    device::{self, Pose},
    glyph::Headings,
    mixer::speed_meter,
    transport::{tabular_figures, transport_time},
};
use crate::app::Player;

/// Places on the page where the live layer draws.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(in crate::app) enum Slot {
    Fader(usize),
    Meter(usize),
    Readout(usize),
    Device,
    Clock,
    Lanes,
    Markers,
    Sync,
}

#[derive(Clone, Copy, Debug)]
struct Anchor {
    bounds: Bounds<Pixels>,
    /// The clip of the place, such as a scrolled strip row.
    mask: Bounds<Pixels>,
    opacity: f32,
}

/// Where the page last laid out each live part. A page render starts over,
/// so parts it no longer shows disappear with it.
#[derive(Debug, Default)]
pub(in crate::app) struct Anchors {
    places: HashMap<Slot, Anchor>,
    /// Sheets and messages over the page, which the layer leaves visible.
    covers: Vec<Bounds<Pixels>>,
}

impl Anchors {
    fn clear(&mut self) {
        self.places.clear();
        self.covers.clear();
    }
}

/// Records where the live layer draws `slot`. It fills its parent, which
/// must be positioned.
pub(in crate::app) fn anchor(
    anchors: &Rc<RefCell<Anchors>>,
    slot: Slot,
) -> impl IntoElement + use<> {
    let anchors = anchors.clone();
    canvas(
        move |bounds, window, _| {
            anchors.borrow_mut().places.insert(
                slot,
                Anchor {
                    bounds,
                    mask: window.content_mask().bounds,
                    opacity: window.element_opacity(),
                },
            );
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

/// Records an element over the page that the live layer must not cover. It
/// fills its parent, which must be positioned.
pub(in crate::app) fn cover(anchors: &Rc<RefCell<Anchors>>) -> impl IntoElement + use<> {
    let anchors = anchors.clone();
    canvas(
        move |bounds, window, _| {
            let visible = bounds.intersect(&window.content_mask().bounds);
            anchors.borrow_mut().covers.push(visible);
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

/// The largest part of `mask` beside `cover` that still shows `place`.
fn uncover(mask: Bounds<Pixels>, place: Bounds<Pixels>, cover: Bounds<Pixels>) -> Bounds<Pixels> {
    if !mask.intersect(&place).intersects(&cover) {
        return mask;
    }
    let (left, top, right, bottom) = (mask.left(), mask.top(), mask.right(), mask.bottom());
    let sides = [
        Bounds::from_corners(mask.origin, gpui::point(cover.left().min(right), bottom)),
        Bounds::from_corners(
            gpui::point(cover.right().max(left), top),
            mask.bottom_right(),
        ),
        Bounds::from_corners(mask.origin, gpui::point(right, cover.top().min(bottom))),
        Bounds::from_corners(
            gpui::point(left, cover.bottom().max(top)),
            mask.bottom_right(),
        ),
    ];
    let shown = |side: &Bounds<Pixels>| {
        let shown = side.intersect(&place).size;
        f32::from(shown.width).max(0.0) * f32::from(shown.height).max(0.0)
    };
    sides
        .into_iter()
        .max_by(|a, b| shown(a).total_cmp(&shown(b)))
        .unwrap_or(mask)
}

/// Draws `child` where the page last placed `slot`, clipped like the place
/// and around anything that covers it.
struct Pinned {
    anchors: Rc<RefCell<Anchors>>,
    slot: Slot,
    child: AnyElement,
}

impl IntoElement for Pinned {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for Pinned {
    type RequestLayoutState = ();
    type PrepaintState = Option<(Bounds<Pixels>, f32)>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let style = gpui::Style {
            position: gpui::Position::Absolute,
            ..Default::default()
        };
        (window.request_layout(style, None, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let (anchor, mask) = {
            let anchors = self.anchors.borrow();
            let anchor = *anchors.places.get(&self.slot)?;
            let mask = anchors.covers.iter().fold(anchor.mask, |mask, cover| {
                uncover(mask, anchor.bounds, *cover)
            });
            (anchor, mask)
        };
        let child = &mut self.child;
        window.with_content_mask(Some(ContentMask { bounds: mask }), |window| {
            window.with_element_opacity(Some(anchor.opacity), |window| {
                child.layout_as_root(anchor.bounds.size.into(), window, cx);
                child.prepaint_at(anchor.bounds.origin, window, cx);
            })
        });
        Some((mask, anchor.opacity))
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        placed: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some((mask, opacity)) = *placed else {
            return;
        };
        let child = &mut self.child;
        window.with_content_mask(Some(ContentMask { bounds: mask }), |window| {
            window.with_element_opacity(Some(opacity), |window| child.paint(window, cx))
        });
    }
}

/// The modern page, cached between frames. Every change to the player
/// renders it again; a playback frame does not.
pub(in crate::app) struct PageView {
    player: WeakEntity<Player>,
    _changes: Subscription,
}

impl Render for PageView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.player
            .update(cx, |player, cx| {
                player.modern.live.anchors.borrow_mut().clear();
                player.modern(div(), window, cx)
            })
            .unwrap_or_else(|_| div().into_any_element())
    }
}

/// The layer of moving parts over the page.
pub(in crate::app) struct LiveView {
    player: WeakEntity<Player>,
}

impl Render for LiveView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.player
            .update(cx, |player, cx| player.live_layer(window, cx))
            .unwrap_or_else(|_| div().into_any_element())
    }
}

/// What the live layer draws from, kept between frames.
#[derive(Default)]
pub(in crate::app) struct State {
    pub anchors: Rc<RefCell<Anchors>>,
    views: Option<(Entity<PageView>, Entity<LiveView>)>,
    /// The newest axis states, read every frame.
    states: Vec<(AxisId, AxisState)>,
    /// What the last frame showed, to tell when motion has settled.
    shown: Vec<(u64, u64, u64)>,
    clock: String,
    /// Recent receiver centers in the device scene.
    trail: std::collections::VecDeque<device::Vec3>,
    /// Where each fader glyph points, by axis index.
    headings: Headings,
}

impl fmt::Debug for State {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("State")
            .field("anchors", &self.anchors)
            .field("states", &self.states)
            .finish_non_exhaustive()
    }
}

impl Player {
    /// The cached page and the live layer above it.
    pub(in crate::app) fn modern_layers(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let (page, live) = match &self.modern.live.views {
            Some(views) => views.clone(),
            None => {
                let player = cx.entity();
                let views = (
                    cx.new(|cx| PageView {
                        player: player.downgrade(),
                        _changes: cx.observe(&player, |_, _, cx| cx.notify()),
                    }),
                    cx.new(|_| LiveView {
                        player: player.downgrade(),
                    }),
                );
                self.modern.live.views = Some(views.clone());
                views
            }
        };
        div()
            .size_full()
            .relative()
            .child(page.cached(StyleRefinement::default().size_full()))
            .child(live)
            .into_any_element()
    }

    /// Keeps the live layer off an element over the page, as its child. The
    /// element must be positioned.
    pub(in crate::app) fn live_cover(&self) -> impl IntoElement + use<> {
        cover(&self.modern.live.anchors)
    }

    /// Draws the live layer again, for playback that changed only what it
    /// shows.
    pub(in crate::app) fn notify_live(&self, cx: &mut App) {
        if let Some((_, live)) = &self.modern.live.views {
            live.update(cx, |_, cx| cx.notify());
        }
    }

    fn live_layer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let layer = div().absolute().inset_0();
        if self.modern.page != super::Page::Mixer {
            return layer.into_any_element();
        }
        let client = self.playback.client();
        client.axis_states(&mut self.modern.live.states);
        let position = client.clock().position;
        let duration = self.media.duration.unwrap_or(f64::NAN);
        let states: Vec<AxisState> = self
            .axes
            .iter()
            .map(|axis| {
                self.modern
                    .live
                    .states
                    .iter()
                    .find(|(id, _)| *id == axis.id)
                    .map_or(axis.state, |(_, state)| *state)
            })
            .collect();
        // Keep drawing every display frame while anything moves; a playback
        // update starts the layer again once it has settled.
        let shown: Vec<_> = states
            .iter()
            .map(|state| {
                (
                    state.value.to_bits(),
                    state.speed.to_bits(),
                    state.sync_time.to_bits(),
                )
            })
            .collect();
        let clock = transport_time(position, self.media.duration);
        let markers = self
            .markers
            .update(cx, |markers, _| markers.draw_scrubber_elsewhere(true));
        let turning = self
            .modern
            .live
            .headings
            .step(states.iter().map(|state| state.speed));
        let moving = turning
            || shown != self.modern.live.shown
            || clock != self.modern.live.clock
            || self.timeline.scrubber_moved(position, duration, window)
            || markers.moved(position, duration, window);
        if moving {
            window.request_animation_frame();
        }
        self.modern.live.shown = shown;
        self.modern.live.clock.clone_from(&clock);

        let pose = Pose::from_values(
            self.axes
                .iter()
                .zip(&states)
                .map(|(axis, state)| (axis.id, state.value)),
        );
        let trail = &mut self.modern.live.trail;
        let center = pose.center();
        if trail.back() != Some(&center) {
            trail.push_back(center);
            if trail.len() > 48 {
                trail.pop_front();
            }
        }

        let style = Style::get(cx);
        let anchors = self.modern.live.anchors.clone();
        let pinned = |slot: Slot, child: AnyElement| Pinned {
            anchors: anchors.clone(),
            slot,
            child,
        };
        let mut parts = Vec::with_capacity(self.axes.len() * 3 + 3);
        for (index, state) in states.iter().enumerate() {
            parts.push(pinned(
                Slot::Fader(index),
                self.fader_live(
                    index,
                    state,
                    self.modern.live.headings.get(index),
                    window,
                    cx,
                )
                .into_any_element(),
            ));
            parts.push(pinned(
                Slot::Meter(index),
                speed_meter(state.speed.abs(), &style).into_any_element(),
            ));
            parts.push(pinned(
                Slot::Readout(index),
                self.readout_live(index, state, cx).into_any_element(),
            ));
        }
        parts.push(pinned(
            Slot::Device,
            device::scene(
                pose,
                &self.axes,
                self.modern.hovered,
                self.modern.camera,
                self.modern.live.trail.iter().copied().collect(),
                &style,
                cx,
            )
            .into_any_element(),
        ));
        parts.push(pinned(
            Slot::Clock,
            Type::LabelMedium
                .apply(div())
                .font_features(tabular_figures())
                .text_color(style.scheme.on_surface_variant.hsla())
                .child(clock)
                .into_any_element(),
        ));
        let lanes = self.timeline.scrubber_lanes();
        parts.push(pinned(
            Slot::Lanes,
            canvas(
                |_, _, _| {},
                move |bounds, (), window, _| lanes(bounds, position, duration, window),
            )
            .size_full()
            .into_any_element(),
        ));
        parts.push(pinned(
            Slot::Markers,
            canvas(
                |_, _, _| {},
                move |bounds, (), window, _| {
                    markers.paint(bounds, position, duration, true, window);
                },
            )
            .size_full()
            .into_any_element(),
        ));
        let syncing = states
            .iter()
            .map(|state| state.sync_time)
            .fold(0.0, f64::max);
        parts.push(pinned(
            Slot::Sync,
            self.sync_button(syncing, cx).into_any_element(),
        ));
        layer.children(parts).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use gpui::{point, px, size};

    use super::*;

    fn rect(x: f32, y: f32, width: f32, height: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(width), px(height)))
    }

    #[test]
    fn a_cover_away_from_the_place_keeps_the_clip() {
        let mask = rect(0.0, 0.0, 1000.0, 800.0);
        let place = rect(100.0, 100.0, 50.0, 200.0);
        assert_eq!(uncover(mask, place, rect(600.0, 0.0, 400.0, 800.0)), mask);
    }

    #[test]
    fn a_side_sheet_clips_the_part_it_covers() {
        let mask = rect(0.0, 0.0, 1000.0, 800.0);
        let place = rect(500.0, 100.0, 200.0, 200.0);
        let clipped = uncover(mask, place, rect(600.0, 0.0, 400.0, 800.0));
        assert_eq!(clipped, rect(0.0, 0.0, 600.0, 800.0));
    }

    #[test]
    fn a_message_at_the_bottom_clips_from_below() {
        let mask = rect(0.0, 0.0, 1000.0, 800.0);
        let place = rect(100.0, 500.0, 800.0, 280.0);
        let clipped = uncover(mask, place, rect(200.0, 750.0, 600.0, 50.0));
        assert_eq!(clipped, rect(0.0, 0.0, 1000.0, 750.0));
    }
}
