//! Cache heat and range data independently of playback position.
//! Bucket mathematics follows upstream KeyframesHeatmap.xaml.cs (MIT, Yoooi).

use crate::app::theme::colors;
use std::{cell::Cell, rc::Rc, sync::Arc};

use gpui::{
    App, Bounds, Context, CursorStyle, DispatchPhase, Entity, HitboxBehavior, IntoElement,
    MouseButton, MouseDownEvent, MouseExitEvent, MouseMoveEvent, PathBuilder, Pixels, Point,
    Render, StyleRefinement, Window, canvas, div, fill, point, prelude::*, px, rgb, rgba, size,
};
use rfp_core::{keyframes::Keyframes, math, script::Resource, time::TimeSpan};

use gpui_component::{
    menu::{ContextMenuExt, PopupMenu, PopupMenuItem},
    slider::{Slider, SliderEvent, SliderState},
};

use super::{AxisScript, Player, settings::HeatmapSettings, theme::Palette};
use crate::i18n::tr;

mod preview;
use preview::{Hover, Preview};

const SINGLE_ROW_HEIGHT: f32 = 36.0;
const SPLIT_ROW_HEIGHT: f32 = 24.0;
const SPLIT_ROW_GAP: f32 = 3.0;
pub(super) const COLORS: [u32; 5] = [0x244b5c, 0x75b9d1, 0xefce62, 0xf39944, 0xf53e2e];

#[derive(Clone, Copy, Debug)]
struct Bucket {
    heat: f64,
    min: f64,
    max: f64,
    has_range: bool,
}

impl Default for Bucket {
    fn default() -> Self {
        Self {
            heat: 0.0,
            min: f64::MAX,
            max: f64::MIN,
            has_range: false,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Band {
    color: u32,
    min: f32,
    max: f32,
}

struct ScriptLane<'a> {
    frames: Option<&'a Keyframes>,
    default_value: f64,
}

#[derive(Debug)]
struct HeatmapRow {
    axis: usize,
    bands: Arc<[Band]>,
}

#[derive(Debug, Default)]
struct HeatmapBackdrop {
    rows: Arc<[HeatmapRow]>,
    show_range: bool,
    height: f32,
}

impl Render for HeatmapBackdrop {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = self.rows.clone();
        let height = self.height;
        let show_range = self.show_range;
        let palette = Palette::get(cx);
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                for (index, row) in rows.iter().enumerate() {
                    paint_lane(
                        lane_bounds(bounds, index, height),
                        &row.bands,
                        show_range,
                        window,
                        palette,
                    );
                }
            },
        )
        .size_full()
    }
}

fn lane_bounds(bounds: Bounds<Pixels>, index: usize, height: f32) -> Bounds<Pixels> {
    let origin = bounds.origin + point(px(0.0), px((height + SPLIT_ROW_GAP) * index as f32));
    Bounds::new(origin, size(bounds.size.width, px(height)))
}

#[derive(Debug)]
pub(super) struct Timeline {
    pub settings: HeatmapSettings,
    drawn_settings: HeatmapSettings,
    resources: Vec<Option<Arc<Resource>>>,
    selected: usize,
    drawn_axis: usize,
    duration: f64,
    rows: Arc<[HeatmapRow]>,
    backdrop: Entity<HeatmapBackdrop>,
    scrubber: Scrubber,
    preview: Preview,
}

impl Timeline {
    pub(super) fn new(settings: HeatmapSettings, cx: &mut App) -> Self {
        Self {
            settings,
            drawn_settings: settings,
            resources: Vec::new(),
            selected: 0,
            drawn_axis: 0,
            duration: f64::NAN,
            rows: Arc::from([]),
            backdrop: cx.new(|_| HeatmapBackdrop::default()),
            scrubber: Scrubber::default(),
            preview: Preview::default(),
        }
    }

    pub(super) fn clear_preview(&mut self) {
        self.preview.clear();
    }

    pub(super) fn cursor_moved(&self, position: f64, duration: f64, window: &Window) -> bool {
        duration.is_finite()
            && duration > 0.0
            && (self.preview.hover.is_some()
                || (!self.rows.is_empty() && self.scrubber.moved(position, duration, window)))
    }

    fn refresh(&mut self, axes: &[AxisScript], duration: f64, cx: &mut App) {
        let same_resources = self.resources.len() == axes.len()
            && self.resources.iter().zip(axes).all(|(previous, axis)| {
                match (previous, &axis.resource) {
                    (Some(previous), Some(current)) => Arc::ptr_eq(previous, current),
                    (None, None) => true,
                    _ => false,
                }
            });
        if same_resources
            && (self.settings.split_axes || self.drawn_axis == self.selected)
            && self.duration.to_bits() == duration.to_bits()
            && self.drawn_settings == self.settings
        {
            return;
        }
        if !same_resources {
            self.resources = axes.iter().map(|axis| axis.resource.clone()).collect();
        }
        let scripts: Vec<_> = axes
            .iter()
            .map(|axis| ScriptLane {
                frames: axis.resource.as_ref().and_then(|resource| {
                    resource
                        .keyframes
                        .as_deref()
                        .filter(|frames| frames.len() >= 2)
                }),
                default_value: axis.default_value,
            })
            .collect();
        self.rows = heatmap_rows(&scripts, self.selected, duration, self.settings);
        self.backdrop.update(cx, |backdrop, cx| {
            backdrop.rows.clone_from(&self.rows);
            backdrop.show_range = self.settings.show_range;
            backdrop.height = self.row_height();
            cx.notify();
        });
        if self
            .preview
            .hover
            .is_some_and(|hover| !self.rows.iter().any(|row| row.axis == hover.axis))
        {
            self.clear_preview();
        }
        self.drawn_settings = self.settings;
        self.drawn_axis = self.selected;
        self.duration = duration;
    }

    /// Paints the playback position over lanes laid out in the bounds it is
    /// given, for a layer drawn above a heatmap without its scrubber.
    pub(super) fn scrubber_lanes(
        &self,
    ) -> impl Fn(Bounds<Pixels>, f64, f64, &mut Window) + 'static {
        let (scrubber, rows, height) = (self.scrubber.clone(), self.rows.len(), self.row_height());
        move |bounds, position, duration, window| {
            for index in 0..rows {
                scrubber.paint(
                    lane_bounds(bounds, index, height),
                    position,
                    duration,
                    false,
                    window,
                );
            }
        }
    }

    /// Whether the pointer previews the script under it.
    pub(super) fn previewing(&self) -> bool {
        self.preview.hover.is_some()
    }

    /// Whether the scrubber would move to other pixels at `position`.
    pub(super) fn scrubber_moved(&self, position: f64, duration: f64, window: &Window) -> bool {
        !self.rows.is_empty() && self.scrubber.moved(position, duration, window)
    }

    fn row_height(&self) -> f32 {
        if self.settings.split_axes {
            SPLIT_ROW_HEIGHT
        } else {
            SINGLE_ROW_HEIGHT
        }
    }

    /// The heatmap lanes. Without `scrubber`, another layer draws the
    /// playback position over them.
    fn view(
        &self,
        position: f64,
        duration: f64,
        scrubber: bool,
        on_seek: impl Fn(&TimeSpan, &mut Window, &mut App) + 'static,
        on_hover: impl Fn(&Option<Hover>, &mut Window, &mut App) + 'static,
    ) -> impl IntoElement {
        let rows = self.rows.clone();
        let height = self.row_height();
        let total_height =
            height * rows.len() as f32 + SPLIT_ROW_GAP * rows.len().saturating_sub(1) as f32;
        let scrubber = scrubber.then(|| self.scrubber.clone());
        let on_hover = Rc::new(on_hover);
        let overlay = canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hitbox, window, _| {
                window.set_cursor_style(CursorStyle::PointingHand, &hitbox);
                let hover_rows = rows.clone();
                let hover_hitbox = hitbox.clone();
                let on_click = on_hover.clone();
                let on_exit = on_hover.clone();
                window.on_mouse_event(move |_: &MouseExitEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture {
                        on_exit(&None, window, cx);
                    }
                });
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase != DispatchPhase::Capture {
                        return;
                    }
                    let hover = hover_hitbox
                        .is_hovered(window)
                        .then_some(event.position)
                        .and_then(|pointer| {
                            let y = f32::from(pointer.y - bounds.origin.y);
                            let spacing = height + SPLIT_ROW_GAP;
                            let row = hover_rows.get((y / spacing).floor() as usize)?;
                            if y % spacing >= height {
                                return None;
                            }
                            Some(Hover {
                                pointer,
                                time: time_for_x(bounds, pointer, duration)?,
                                axis: row.axis,
                            })
                        });
                    on_hover(&hover, window, cx);
                });
                window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                    if phase != DispatchPhase::Capture || !hitbox.is_hovered(window) {
                        return;
                    }
                    if event.button == MouseButton::Right {
                        on_click(&None, window, cx);
                    } else if event.button == MouseButton::Left
                        && let Some(time) = time_for_x(bounds, event.position, duration)
                    {
                        on_seek(&time, window, cx);
                        cx.stop_propagation();
                    }
                });
                if let Some(scrubber) = &scrubber {
                    for index in 0..rows.len() {
                        scrubber.paint(
                            lane_bounds(bounds, index, height),
                            position,
                            duration,
                            false,
                            window,
                        );
                    }
                }
            },
        )
        .absolute()
        .inset_0();
        div()
            .relative()
            .h(px(total_height))
            .w_full()
            // Playback only moves the scrubber. Reuse the static band's
            // tessellation and draw commands while its bounds are unchanged.
            .child(
                self.backdrop
                    .clone()
                    .cached(StyleRefinement::default().size_full()),
            )
            .child(overlay)
    }
}

fn time_for_x(bounds: Bounds<Pixels>, pointer: Point<Pixels>, duration: f64) -> Option<TimeSpan> {
    if !duration.is_finite() || duration <= 0.0 || bounds.size.width < px(1.0) {
        return None;
    }
    let x = f64::from(f32::from(pointer.x - bounds.origin.x));
    let width = f64::from(f32::from(bounds.size.width));
    TimeSpan::from_seconds(x / width * duration).ok()
}

impl Player {
    /// The heatmap. Without `scrubber`, the modern live layer draws the
    /// playback position over it.
    pub(super) fn heatmap(&mut self, scrubber: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let seek = cx.listener(|this, time: &TimeSpan, _, cx| this.seek_time(*time, cx));
        let hover = cx.listener(|this, hover: &Option<Hover>, _, cx| {
            if this.timeline.preview.hover != *hover {
                if hover.is_some() {
                    this.timeline.preview.hover = *hover;
                } else {
                    this.timeline.clear_preview();
                }
                cx.notify();
            }
        });
        let duration = self.media.duration.unwrap_or(f64::NAN);
        if !duration.is_finite() || duration <= 0.0 {
            self.timeline.clear_preview();
        }
        self.timeline.refresh(&self.axes, duration, cx);
        let overlay = self.timeline.preview.hover.and_then(|hover| {
            let axis = self.axes.get(hover.axis)?;
            self.timeline.preview.view(
                axis,
                self.timeline.settings.enable_preview,
                self.cursor,
                Palette::get(cx),
            )
        });
        let body = self
            .timeline
            .view(self.cursor, duration, scrubber, seek, hover);
        let view = cx.entity().downgrade();
        div()
            .id("script-heatmap")
            .on_scroll(cx.listener(|this, event: &gpui::ScrollEvent, _, cx| {
                let vertical = event.delta.pixel_delta(px(1.0)).y;
                if !this.timeline.settings.split_axes && vertical != px(0.0) {
                    let direction = if vertical > px(0.0) { -1 } else { 1 };
                    this.timeline.selected = this
                        .timeline
                        .selected
                        .saturating_add_signed(direction)
                        .min(this.axes.len().saturating_sub(1));
                    if let Some(hover) = &mut this.timeline.preview.hover {
                        hover.axis = this.timeline.selected;
                    }
                    cx.notify();
                    cx.stop_propagation();
                }
            }))
            .child(body)
            .children(overlay)
            .context_menu(move |mut menu, _, cx| {
                let Some(player) = view.upgrade() else {
                    return menu;
                };
                let settings = player.read(cx).timeline.settings;
                type Toggle = (String, bool, bool, fn(&mut HeatmapSettings));
                let text = tr();
                let toggles: [Toggle; 6] = [
                    (
                        text.msg_media_heatmap_split_axes(),
                        true,
                        settings.split_axes,
                        |s| s.split_axes = !s.split_axes,
                    ),
                    (
                        text.msg_media_heatmap_hide_empty(),
                        settings.split_axes,
                        settings.hide_unused_axes,
                        |s| s.hide_unused_axes = !s.hide_unused_axes,
                    ),
                    (
                        text.msg_media_heatmap_show_range(),
                        true,
                        settings.show_range,
                        |s| s.show_range = !s.show_range,
                    ),
                    (
                        text.msg_media_heatmap_enable_preview(),
                        true,
                        settings.enable_preview,
                        |s| s.enable_preview = !s.enable_preview,
                    ),
                    (
                        text.msg_media_heatmap_combine_heat(),
                        !settings.split_axes,
                        settings.combine_heat,
                        |s| s.combine_heat = !s.combine_heat,
                    ),
                    (
                        text.msg_media_heatmap_invert(),
                        true,
                        settings.invert_y,
                        |s| s.invert_y = !s.invert_y,
                    ),
                ];
                for (label, _, checked, toggle) in
                    toggles.into_iter().filter(|(_, show, _, _)| *show)
                {
                    let player = player.clone();
                    menu = menu.item(PopupMenuItem::new(label).checked(checked).on_click(
                        move |_, _, cx| {
                            player.update(cx, |player, cx| {
                                toggle(&mut player.timeline.settings);
                                cx.notify();
                            });
                        },
                    ));
                }
                heat_menu_controls(menu, &player, settings, cx)
            })
    }
}

fn heat_menu_controls(
    menu: PopupMenu,
    player: &Entity<Player>,
    settings: HeatmapSettings,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let quality = cx.new(|_| {
        SliderState::new()
            .min(HeatmapSettings::MIN_QUALITY as f32)
            .max(HeatmapSettings::MAX_QUALITY as f32)
            .step(1.0)
            .default_value(settings.quality as f32)
    });
    cx.subscribe(&quality, {
        let player = player.downgrade();
        move |_, _, event: &SliderEvent, cx| {
            if let SliderEvent::Change(value) = event {
                let _ = player.update(cx, |player, cx| {
                    player.timeline.settings.quality = (value.start() as usize)
                        .clamp(HeatmapSettings::MIN_QUALITY, HeatmapSettings::MAX_QUALITY);
                    cx.notify();
                });
                cx.notify();
            }
        }
    })
    .detach();

    menu.min_w(px(230.0))
        .separator()
        .item(PopupMenuItem::label(tr().msg_media_heatmap_quality()))
        // A selectable parent row would dismiss the popup before the slider handles input.
        .item(
            PopupMenuItem::element(move |_, cx| {
                let value = quality.read(cx).value().start() as usize;
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .text_color(Palette::get(cx).ink())
                    .child(tr().integer(i64::try_from(value).unwrap_or(i64::MAX)))
                    .child(
                        Slider::new(&quality)
                            .w(px(150.0))
                            .bg(Palette::get(cx).mid)
                            .text_color(Palette::get(cx).mid)
                            .accessibility_label(tr().msg_media_heatmap_quality_accessible()),
                    )
            })
            .disabled(true)
            .element_accessibility_label(tr().msg_media_heatmap_quality_accessible()),
        )
}

fn paint_lane(
    bounds: Bounds<gpui::Pixels>,
    bands: &[Band],
    show_range: bool,
    window: &mut Window,
    palette: Palette,
) {
    checkerboard(bounds, 8.0, window, palette);
    if bands.len() < 2 {
        return;
    }
    let step = bounds.size.width / (bands.len() - 1) as f32;
    let vertex = |index: usize, value: f32| {
        bounds.origin + point(step * index as f32, bounds.size.height * (1.0 - value))
    };
    // A path per color preserves the stepped palette while keeping edges
    // continuous and the number of draw calls independent of bucket count.
    let mut fills = [0, COLORS[0], COLORS[1], COLORS[2], COLORS[3], COLORS[4]]
        .map(|color| (color, PathBuilder::fill()));
    for (index, pair) in bands.windows(2).enumerate() {
        let [left, right] = [pair[0], pair[1]];
        let Some((_, path)) = fills.iter_mut().find(|(color, _)| *color == left.color) else {
            continue;
        };
        path.move_to(vertex(index, left.max));
        path.line_to(vertex(index + 1, right.max));
        path.line_to(vertex(index + 1, right.min));
        path.line_to(vertex(index, left.min));
        path.close();
    }
    for (color, path) in fills {
        if let Ok(path) = path.build() {
            window.paint_path(path, rgb(color));
        }
    }
    if show_range {
        let mut outline = PathBuilder::stroke(px(0.5));
        outline.move_to(vertex(0, bands[0].max));
        for (index, band) in bands.iter().enumerate().skip(1) {
            outline.line_to(vertex(index, band.max));
        }
        for (index, band) in bands.iter().enumerate().rev() {
            outline.line_to(vertex(index, band.min));
        }
        outline.close();
        if let Ok(path) = outline.build() {
            window.paint_path(path, palette.ink());
        }
    }
}

/// Original 20px DrawingBrush viewport, with 10px alternating squares.
pub(super) fn checkerboard(
    bounds: Bounds<gpui::Pixels>,
    offset_y: f32,
    window: &mut Window,
    palette: Palette,
) {
    // The mixer interface draws charts on a flat tonal surface: Material
    // has no transparency pattern.
    if palette.surfaces.is_some() {
        let ink: gpui::Hsla = palette.ink().into();
        window.paint_quad(fill(bounds, ink.opacity(0.06)));
        return;
    }
    window.paint_quad(fill(bounds, palette.tone(0xffffff, 0x202020)));
    let width = f32::from(bounds.size.width);
    let height = f32::from(bounds.size.height);
    for row in -1..((height - offset_y) / 10.0).ceil() as i32 {
        for column in -1..((width - 4.0) / 10.0).ceil() as i32 {
            if (row + column) % 2 != 0 {
                continue;
            }
            let x = 4.0 + column as f32 * 10.0;
            let y = offset_y + row as f32 * 10.0;
            let left = x.max(0.0);
            let top = y.max(0.0);
            let right = (x + 10.0).min(width);
            let bottom = (y + 10.0).min(height);
            if right > left && bottom > top {
                window.paint_quad(fill(
                    Bounds::new(
                        bounds.origin + point(px(left), px(top)),
                        size(px(right - left), px(bottom - top)),
                    ),
                    palette.tone(0xf8f8f8, 0x282828),
                ));
            }
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct Scrubber {
    painted: Rc<Cell<Option<ScrubberPaint>>>,
}

#[derive(Clone, Copy, Debug)]
struct ScrubberPaint {
    bounds: Bounds<Pixels>,
    canvas_left: f64,
    clip: bool,
}

impl ScrubberPaint {
    fn width(self) -> f64 {
        f64::from(f32::from(self.bounds.size.width))
    }

    fn rectangles(self) -> [Option<Bounds<Pixels>>; 3] {
        let left = if self.canvas_left.is_nan() {
            -2.0
        } else {
            self.canvas_left - 2.0
        };
        [(0.0, 1.0), (1.0, 2.0), (3.0, 1.0)].map(|(offset, length)| {
            let start = left + offset;
            let end = start + length;
            let (start, end) = if self.clip {
                (start.max(0.0), end.min(self.width()))
            } else {
                (start, end)
            };
            (end > start).then(|| {
                Bounds::new(
                    self.bounds.origin + point(px(start as f32), px(0.0)),
                    size(px((end - start) as f32), self.bounds.size.height),
                )
            })
        })
    }
}

impl Scrubber {
    pub(super) fn moved(&self, position: f64, duration: f64, window: &Window) -> bool {
        if !duration.is_finite() || duration <= 0.0 {
            return false;
        }
        let Some(previous) = self.painted.get() else {
            return true;
        };
        let next = position / duration * previous.width();
        if next.is_infinite() {
            return false;
        }
        let projected = ScrubberPaint {
            canvas_left: next,
            ..previous
        };
        // Compare the last painted position with the next one after GPUI's
        // pixel snapping. The model keeps every subpixel position.
        let edges = |paint: ScrubberPaint| {
            paint.rectangles().map(|rectangle| {
                rectangle.map(|bounds| {
                    (
                        window.pixel_snap(bounds.left()),
                        window.pixel_snap(bounds.right()),
                    )
                })
            })
        };
        edges(previous) != edges(projected)
    }

    /// Canvas accepts NaN (automatic left=0), but rejects an infinite binding
    /// value and retains its previous property. The heatmap allows overflow;
    /// MarkersPreview clips its scrubber canvas to the strip's bounds.
    pub(super) fn paint(
        &self,
        bounds: Bounds<gpui::Pixels>,
        position: f64,
        duration: f64,
        clip: bool,
        window: &mut Window,
    ) {
        let width = f64::from(f32::from(bounds.size.width));
        let visible = duration.is_finite() && duration > 0.0;
        let next = if visible {
            position / duration * width
        } else {
            0.0
        };
        let canvas_left = if next.is_infinite() {
            self.painted
                .get()
                .map_or(f64::NAN, |previous| previous.canvas_left)
        } else {
            next
        };
        let paint = ScrubberPaint {
            bounds,
            canvas_left,
            clip,
        };
        self.painted.set(Some(paint));
        if !visible {
            return;
        }
        let colors = [rgba(colors::SHADE), rgb(colors::WHITE), rgba(colors::SHADE)];
        for (rectangle, color) in paint.rectangles().into_iter().zip(colors) {
            if let Some(rectangle) = rectangle {
                window.paint_quad(fill(rectangle, color));
            }
        }
    }
}

fn heatmap_rows(
    scripts: &[ScriptLane<'_>],
    selected: usize,
    duration: f64,
    settings: HeatmapSettings,
) -> Arc<[HeatmapRow]> {
    let bucket_size = duration / settings.quality as f64;
    if !bucket_size.is_finite()
        || bucket_size <= 0.0
        || scripts.iter().all(|lane| lane.frames.is_none())
    {
        let count = if settings.split_axes && !settings.hide_unused_axes {
            scripts.len().max(1)
        } else {
            1
        };
        return (0..count)
            .map(|axis| HeatmapRow {
                axis: if settings.split_axes { axis } else { selected },
                bands: Arc::from([]),
            })
            .collect();
    }
    let rows: Vec<_> = scripts
        .iter()
        .enumerate()
        .map(|(index, lane)| {
            if settings.split_axes || settings.combine_heat || selected == index {
                lane.frames
                    .map(|frames| collect_buckets(frames, bucket_size, settings.quality))
            } else {
                None
            }
        })
        .collect();
    if settings.split_axes {
        return rows
            .iter()
            .zip(scripts)
            .enumerate()
            .filter_map(|(axis, (row, lane))| {
                let bands = match row {
                    Some(row) => color_bands(
                        row.iter().map(|bucket| bucket.heat),
                        Some(row),
                        lane.default_value,
                        settings,
                    ),
                    None if settings.hide_unused_axes => return None,
                    None => Arc::from([]),
                };
                Some(HeatmapRow { axis, bands })
            })
            .collect::<Vec<_>>()
            .into();
    }

    let default = scripts.get(selected).map_or(0.5, |lane| lane.default_value);
    let range = rows.get(selected).and_then(Option::as_deref);
    let heat = (0..settings.quality).map(|index| {
        if settings.combine_heat {
            rows.iter().flatten().map(|row| row[index].heat).sum()
        } else {
            range.map_or(0.0, |row| row[index].heat)
        }
    });
    Arc::from([HeatmapRow {
        axis: selected,
        bands: color_bands(heat, range, default, settings),
    }])
}

fn collect_buckets(frames: &Keyframes, bucket_size: f64, count: usize) -> Vec<Bucket> {
    let mut buckets = vec![Bucket::default(); count];
    for pair in frames.windows(2) {
        let [previous, next] = [pair[0], pair[1]];
        let dx = (next.position - previous.position).abs();
        let dy = (next.value - previous.value).abs();
        let has_heat =
            !(dy < 0.001 || dy.atan2(dx) * 180.0 / f64::from(std::f32::consts::PI) < 5.0);
        let start = (previous.position / bucket_size).floor() as i32;
        let end = (next.position / bucket_size).floor() as i32;
        for index in start.max(0)..(count as i32).min(end.saturating_add(1)) {
            let bucket = &mut buckets[index as usize];
            let from = dotnet_max(f64::from(index) * bucket_size, previous.position);
            let to = dotnet_min(f64::from(index + 1) * bucket_size, next.position);
            if has_heat && dx > 0.0 {
                bucket.heat += dy * (to - from) / dx;
            }
            let map = |position| {
                math::lerp(
                    previous.value,
                    next.value,
                    math::unlerp(previous.position, next.position, position),
                )
            };
            let value_from = map(from);
            let value_to = map(to);
            bucket.min = dotnet_min(dotnet_min(value_from, value_to), bucket.min);
            bucket.max = dotnet_max(dotnet_max(value_from, value_to), bucket.max);
            bucket.has_range = true;
        }
    }
    buckets
}

fn color_bands(
    heat: impl Iterator<Item = f64> + Clone,
    range: Option<&[Bucket]>,
    default_value: f64,
    settings: HeatmapSettings,
) -> Arc<[Band]> {
    let normalization = 1.0 / heat.clone().fold(0.0, dotnet_max);
    heat.enumerate()
        .map(|(index, heat)| {
            let weight = (heat * normalization).clamp(0.0, 1.0);
            let color = if weight >= 0.001 {
                let index = (weight * (COLORS.len() - 1) as f64).round_ties_even() as usize;
                COLORS[index]
            } else {
                0
            };
            let (mut min, mut max) = if settings.show_range
                && let Some(range) = range
            {
                let bucket = &range[index];
                if bucket.has_range {
                    (range_bound(bucket.min), range_bound(bucket.max))
                } else {
                    let default = range_bound(default_value);
                    (default, default)
                }
            } else {
                (0.0, 1.0)
            };
            if settings.invert_y {
                (min, max) = (1.0 - max, 1.0 - min);
            }
            Band { color, min, max }
        })
        .collect()
}

fn range_bound(value: f64) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0) as f32
    } else {
        1.0
    }
}

fn dotnet_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || a < b { a } else { b }
}
fn dotnet_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || a > b { a } else { b }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rfp_core::keyframes::Keyframe;

    fn lanes<const N: usize>(frames: [Option<&Keyframes>; N]) -> [ScriptLane<'_>; N] {
        frames.map(|frames| ScriptLane {
            frames,
            default_value: 0.5,
        })
    }

    #[test]
    fn legacy_scale_settings_cannot_disable_peak_based_coloring() -> serde_json::Result<()> {
        let script = Keyframes::from_frames([
            Keyframe::new(0.0, 0.2),
            Keyframe::new(0.5, 0.8),
            Keyframe::new(1.0, 0.2),
        ]);
        let inputs = lanes([Some(&script)]);
        let defaults = serde_json::from_str::<HeatmapSettings>("{}")?;
        let legacy =
            serde_json::from_str::<HeatmapSettings>(r#"{"normalize_heat":false,"max_heat":500}"#)?;
        assert_eq!(
            heatmap_rows(&inputs, 0, 1.0, defaults)[0].bands[0].color,
            COLORS[4]
        );
        assert_eq!(
            heatmap_rows(&inputs, 0, 1.0, legacy)[0].bands[0].color,
            COLORS[4]
        );
        Ok(())
    }

    #[test]
    fn split_axes_keep_their_own_heat_and_can_hide_unused_rows() {
        let slow = Keyframes::from_frames([Keyframe::new(0.0, 0.0), Keyframe::new(1.0, 1.0)]);
        let overlap = Keyframes::from_frames([Keyframe::new(0.5, 0.0), Keyframe::new(1.0, 0.5)]);
        let inputs = lanes([None, Some(&slow), Some(&overlap), None]);
        let settings = HeatmapSettings {
            quality: 100,
            ..HeatmapSettings::default()
        };
        assert_eq!(
            heatmap_rows(&inputs, 1, 1.0, settings)[0].bands[0].color,
            COLORS[2]
        );
        let split = HeatmapSettings {
            split_axes: true,
            ..settings
        };
        let rows = heatmap_rows(&inputs, 1, 1.0, split);
        assert_eq!(rows.len(), 4);
        assert!(rows[0].bands.is_empty() && rows[3].bands.is_empty());
        assert_eq!(rows[1].bands[0].color, COLORS[4]);
        let hidden = HeatmapSettings {
            hide_unused_axes: true,
            ..split
        };
        assert_eq!(heatmap_rows(&inputs, 1, 1.0, hidden).len(), 2);
        assert_eq!(heatmap_rows(&lanes([None; 4]), 1, 1.0, hidden).len(), 1);
    }

    #[test]
    fn range_uses_the_axis_default_outside_the_script() {
        let script = Keyframes::from_frames([Keyframe::new(0.2, 0.0), Keyframe::new(0.8, 1.0)]);
        let lanes = [ScriptLane {
            frames: Some(&script),
            default_value: 0.25,
        }];
        let settings = HeatmapSettings {
            quality: 100,
            ..HeatmapSettings::default()
        };
        let rows = heatmap_rows(&lanes, 0, 1.0, settings);
        assert_eq!((rows[0].bands[0].min, rows[0].bands[0].max), (0.25, 0.25));
        assert_eq!((rows[0].bands[99].min, rows[0].bands[99].max), (0.25, 0.25));
        assert!(rows[0].bands[45].min < rows[0].bands[45].max);
    }

    #[test]
    fn negative_timestamps_clip_to_the_first_bucket_and_range_inversion_is_local() {
        let script = Keyframes::from_frames([Keyframe::new(-1.0, 0.0), Keyframe::new(1.0, 0.5)]);
        let settings = HeatmapSettings {
            quality: 100,
            ..HeatmapSettings::default()
        };
        let inputs = lanes([Some(&script)]);
        let base = heatmap_rows(&inputs, 0, 1.0, settings);
        let flip = HeatmapSettings {
            invert_y: true,
            ..settings
        };
        let flipped = heatmap_rows(&inputs, 0, 1.0, flip);
        assert_eq!(base[0].bands[0].min, 0.25);
        assert_eq!(flipped[0].bands[0].max, 0.75);
        assert_eq!(base[0].bands[0].color, flipped[0].bands[0].color);
        let full_range = HeatmapSettings {
            show_range: false,
            ..settings
        };
        let full = heatmap_rows(&inputs, 0, 1.0, full_range);
        assert_eq!((full[0].bands[0].min, full[0].bands[0].max), (0.0, 1.0));
    }
}
