//! Material 3 foundations for the modern interface: motion tokens, the type
//! scale, shapes and the components the mixer is built from. Components wrap
//! the toolkit's accessible controls and only restyle them.

use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Bounds, ClickEvent, Div, ElementId, GlobalElementId, Hsla, InspectorElementId,
    IntoElement, LayoutId, ParentElement, Pixels, Point, RenderOnce, SharedString, Styled, Window,
    div, prelude::*, px,
};
use gpui_base::{
    Switch, SwitchThumb, SwitchTrack,
    animation::cubic_bezier,
    motion::{Transition, transition},
};
use gpui_component::{
    Icon, IconName,
    button::{Button, ButtonCustomVariant, ButtonVariants},
};

use super::style::Style;

/// Material 3 duration and easing tokens.
pub(super) mod motion {
    use super::*;

    pub const SHORT4: Duration = Duration::from_millis(200);
    pub const MEDIUM1: Duration = Duration::from_millis(250);
    pub const MEDIUM2: Duration = Duration::from_millis(300);
    pub const MEDIUM4: Duration = Duration::from_millis(400);

    /// Elements that stay on screen and change size or position.
    pub fn emphasized() -> impl Fn(f32) -> f32 {
        cubic_bezier(0.2, 0.0, 0.0, 1.0)
    }

    /// Elements entering the screen.
    pub fn emphasized_decelerate() -> impl Fn(f32) -> f32 {
        cubic_bezier(0.05, 0.7, 0.1, 1.0)
    }

    /// Elements leaving the screen.
    pub fn emphasized_accelerate() -> impl Fn(f32) -> f32 {
        cubic_bezier(0.3, 0.0, 0.8, 0.15)
    }

    /// A value transition with a Material duration and easing.
    pub fn tween(duration: Duration, easing: impl Fn(f32) -> f32 + 'static) -> Transition {
        Transition::new(duration).ease(easing)
    }
}

/// Corner radii: Material 3's roles at desktop density. Tight corners read
/// as a desktop application where Material's touch radii read as a phone.
pub(super) mod shape {
    use super::*;

    pub const EXTRA_SMALL: Pixels = px(2.0);
    pub const SMALL: Pixels = px(4.0);
    pub const MEDIUM: Pixels = px(6.0);
    pub const LARGE: Pixels = px(8.0);
    pub const EXTRA_LARGE: Pixels = px(12.0);
}

/// Material 3 type scale roles used by the interface, sized for a desktop
/// rather than a phone.
#[derive(Clone, Copy, Debug)]
pub(super) enum Type {
    HeadlineSmall,
    TitleLarge,
    TitleMedium,
    TitleSmall,
    BodyLarge,
    BodyMedium,
    BodySmall,
    LabelLarge,
    LabelMedium,
    LabelSmall,
}

impl Type {
    /// Size, line height and weight.
    const fn metrics(self) -> (f32, f32, gpui::FontWeight) {
        use gpui::FontWeight as W;
        match self {
            Self::HeadlineSmall => (20.0, 26.0, W::NORMAL),
            Self::TitleLarge => (16.0, 22.0, W::MEDIUM),
            Self::TitleMedium => (14.0, 20.0, W::MEDIUM),
            Self::TitleSmall => (13.0, 18.0, W::MEDIUM),
            Self::BodyLarge => (14.0, 20.0, W::NORMAL),
            Self::BodyMedium => (13.0, 18.0, W::NORMAL),
            Self::BodySmall => (12.0, 16.0, W::NORMAL),
            Self::LabelLarge => (13.0, 18.0, W::MEDIUM),
            Self::LabelMedium => (12.0, 16.0, W::MEDIUM),
            Self::LabelSmall => (11.0, 14.0, W::MEDIUM),
        }
    }

    pub(super) fn apply<E: Styled>(self, element: E) -> E {
        let (size, line, weight) = self.metrics();
        element
            .text_size(px(size))
            .line_height(px(line))
            .font_weight(weight)
    }
}

/// `base` with a Material state layer of `content` at `opacity`.
pub(super) fn layer(base: Hsla, content: Hsla, opacity: f32) -> Hsla {
    let base: gpui::Rgba = base.into();
    let top: gpui::Rgba = content.into();
    let mix = |a: f32, b: f32| a + (b - a) * opacity;
    let alpha = if base.a == 0.0 { opacity } else { base.a };
    let color = if base.a == 0.0 {
        gpui::Rgba {
            r: top.r,
            g: top.g,
            b: top.b,
            a: alpha,
        }
    } else {
        gpui::Rgba {
            r: mix(base.r, top.r),
            g: mix(base.g, top.g),
            b: mix(base.b, top.b),
            a: alpha,
        }
    };
    color.into()
}

/// Hover 8 % and pressed 10 % state layers over `container`.
fn variant(container: Hsla, content: Hsla, cx: &App) -> ButtonCustomVariant {
    ButtonCustomVariant::new(cx)
        .color(container)
        .foreground(content)
        .hover(layer(container, content, 0.08))
        .active(layer(container, content, 0.10))
}

/// A button on an opaque container. The component draws a custom variant's
/// resting container at a fifth of its color, so the container is set again.
fn filled(id: impl Into<ElementId>, container: Hsla, content: Hsla, cx: &App) -> Button {
    Button::new(id)
        .custom(variant(container, content, cx))
        .bg(container)
}

/// Disables a filled or tonal button with the Material 3 disabled colors:
/// the container set by [`button`] would otherwise stay.
pub(super) trait Disable {
    fn m3_disabled(self, disabled: bool, cx: &App) -> Self;
}

impl Disable for Button {
    fn m3_disabled(self, disabled: bool, cx: &App) -> Self {
        let scheme = Style::get(cx).scheme;
        gpui_component::Disableable::disabled(self, disabled).when(disabled, |button| {
            button
                .bg(scheme.on_surface.hsla().opacity(0.12))
                .text_color(scheme.on_surface.hsla().opacity(0.38))
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub(in crate::app) enum ButtonKind {
    Filled,
    Tonal,
    Text,
    /// A tonal button in the error colors, for stop actions.
    Danger,
}

/// A common button with a label and an optional leading icon, as tall as a
/// desktop push button.
pub(in crate::app) fn button(
    id: impl Into<ElementId>,
    kind: ButtonKind,
    label: impl Into<SharedString>,
    icon: Option<Icon>,
    cx: &App,
) -> Button {
    let style = Style::get(cx);
    let scheme = style.scheme;
    let clear = gpui::transparent_black();
    let (container, content) = match kind {
        ButtonKind::Filled => (scheme.primary.hsla(), scheme.on_primary.hsla()),
        ButtonKind::Tonal => (
            scheme.secondary_container.hsla(),
            scheme.on_secondary_container.hsla(),
        ),
        ButtonKind::Text => (clear, scheme.primary.hsla()),
        ButtonKind::Danger => (
            scheme.error_container.hsla(),
            scheme.on_error_container.hsla(),
        ),
    };
    filled(id, container, content, cx)
        .h(px(28.0))
        .px(px(if icon.is_some() { 10.0 } else { 12.0 }))
        .rounded(shape::SMALL)
        .label(label)
        .when_some(icon, |button, icon| button.icon(icon.size(px(16.0))))
}

/// A toolbar-sized icon button; `selected` fills it like a toggle.
pub(super) fn icon_button(
    id: impl Into<ElementId>,
    icon: impl Into<Icon>,
    label: impl Into<SharedString>,
    selected: bool,
    cx: &App,
) -> Button {
    let scheme = Style::get(cx).scheme;
    let label = label.into();
    let (container, content) = if selected {
        (
            scheme.secondary_container.hsla(),
            scheme.on_secondary_container.hsla(),
        )
    } else {
        (gpui::transparent_black(), scheme.on_surface_variant.hsla())
    };
    filled(id, container, content, cx)
        .size(px(28.0))
        .rounded(shape::SMALL)
        .icon(icon.into().size(px(16.0)).text_color(content))
        .tooltip(label.clone())
        .accessibility_label(label)
}

/// One segment of a Material 3 segmented button; the caller rounds the ends.
pub(super) fn segment(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
    cx: &App,
) -> Button {
    let scheme = Style::get(cx).scheme;
    let (container, content) = if selected {
        (
            scheme.secondary_container.hsla(),
            scheme.on_secondary_container.hsla(),
        )
    } else {
        (gpui::transparent_black(), scheme.on_surface.hsla())
    };
    filled(id, container, content, cx)
        .h(px(28.0))
        .px(px(10.0))
        .rounded_none()
        .border_1()
        .border_color(scheme.outline.hsla())
        .when(selected, |segment| {
            segment.icon(Icon::new(IconName::Check).size(px(14.0)))
        })
        .label(label)
}

type ChangeHandler = Box<dyn Fn(bool, &ClickEvent, &mut Window, &mut App) + 'static>;
pub(super) type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;
type SelectHandler = std::rc::Rc<dyn Fn(&mut Window, &mut App)>;

/// A Material 3 switch. The handle grows and slides with emphasized easing.
#[derive(IntoElement)]
pub(super) struct Toggle {
    id: ElementId,
    checked: bool,
    disabled: bool,
    label: SharedString,
    on_change: Option<ChangeHandler>,
}

impl Toggle {
    pub(super) fn new(
        id: impl Into<ElementId>,
        label: impl Into<SharedString>,
        checked: bool,
    ) -> Self {
        Self {
            id: id.into(),
            checked,
            disabled: false,
            label: label.into(),
            on_change: None,
        }
    }

    pub(super) fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub(super) fn on_change(
        mut self,
        handler: impl Fn(bool, &ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(Box::new(handler));
        self
    }
}

impl RenderOnce for Toggle {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scheme = Style::get(cx).scheme;
        let checked = self.checked;
        let progress = transition(
            (self.id.clone(), "handle"),
            if checked { 1.0_f32 } else { 0.0 },
            motion::tween(motion::MEDIUM1, motion::emphasized()),
            window,
            cx,
        );
        // 12 px off, 16 px on; the handle travels across the 36 px track.
        let size = 12.0 + 4.0 * progress;
        let left = 4.0 + 16.0 * progress - (size - 12.0) / 2.0;
        let track = if checked {
            scheme.primary.hsla()
        } else {
            scheme.surface_container_highest.hsla()
        };
        let handle = if checked {
            scheme.on_primary.hsla()
        } else {
            scheme.outline.hsla()
        };
        let id = self.id.clone();
        let ring = scheme.primary.hsla();
        let mut switch = Switch::new(self.id)
            .checked(checked)
            .disabled(self.disabled)
            .accessibility_label(self.label)
            .relative()
            .w(px(36.0))
            .h(px(20.0))
            .flex_shrink_0()
            .rounded_full()
            .cursor_pointer()
            // A keyboard focus ring; the border paints over the track.
            .focus_visible(move |switch| switch.border_2().border_color(ring))
            .when(self.disabled, |switch| switch.opacity(0.38))
            .child(
                SwitchTrack::new((id, "track"))
                    .checked(checked)
                    .absolute()
                    .inset_0()
                    .rounded_full()
                    .bg(track)
                    .when(!checked, |track| {
                        track.border_1().border_color(scheme.outline.hsla())
                    }),
            )
            .child(
                SwitchThumb::new(checked)
                    .absolute()
                    .top(px(10.0 - size / 2.0))
                    .left(px(left))
                    .size(px(size))
                    .rounded_full()
                    .bg(handle),
            );
        if let Some(on_change) = self.on_change {
            switch = switch.on_change(on_change);
        }
        switch
    }
}

/// A Material 3 card: filled on a container tier with medium corners.
pub(super) fn card(tier: u8, cx: &App) -> Div {
    div()
        .rounded(shape::MEDIUM)
        .bg(Style::get(cx).container(tier))
}

/// A destination of the sidebar: an icon and its label in one row, or the
/// icon alone with the label as a tooltip when `compact`. The selected row's
/// indicator fades in with emphasized easing.
#[derive(IntoElement)]
pub(super) struct NavItem {
    id: ElementId,
    icon: Icon,
    label: SharedString,
    selected: bool,
    compact: bool,
    focus: gpui::FocusHandle,
    on_select: SelectHandler,
}

impl NavItem {
    pub(super) fn new(
        id: impl Into<ElementId>,
        icon: impl Into<Icon>,
        label: impl Into<SharedString>,
        selected: bool,
        focus: gpui::FocusHandle,
        on_select: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            icon: icon.into(),
            label: label.into(),
            selected,
            compact: false,
            focus,
            on_select: std::rc::Rc::new(on_select),
        }
    }

    pub(super) fn compact(mut self, compact: bool) -> Self {
        self.compact = compact;
        self
    }
}

impl RenderOnce for NavItem {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scheme = Style::get(cx).scheme;
        let shown = transition(
            (self.id.clone(), "indicator"),
            if self.selected { 1.0_f32 } else { 0.0 },
            motion::tween(motion::SHORT4, motion::emphasized()),
            window,
            cx,
        );
        let content = if self.selected {
            scheme.on_secondary_container.hsla()
        } else {
            scheme.on_surface_variant.hsla()
        };
        // A tab stop with a keyboard-only focus ring; Enter or Space selects.
        let focus = self.focus;
        let (click, key) = (self.on_select.clone(), self.on_select);
        let label = self.label.clone();
        div()
            .id(self.id)
            .track_focus(&focus)
            .role(gpui::Role::Tab)
            .aria_selected(self.selected)
            .aria_label(self.label.clone())
            .relative()
            .flex()
            .items_center()
            .gap(px(8.0))
            .h(px(30.0))
            .w_full()
            .px(px(if self.compact { 0.0 } else { 8.0 }))
            .when(self.compact, |item| item.justify_center())
            .rounded(shape::SMALL)
            .border_1()
            .border_color(gpui::transparent_black())
            .focus_visible(|item| item.border_color(scheme.primary.hsla()))
            .cursor_pointer()
            .hover(|item| item.bg(scheme.on_surface_variant.hsla().opacity(0.08)))
            .when(self.compact, |item| {
                item.tooltip(move |window, cx| {
                    gpui_component::tooltip::Tooltip::new(label.clone()).build(window, cx)
                })
            })
            .on_click(move |_, window, cx| click(window, cx))
            .on_key_down(move |event, window, cx| {
                if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                    key(window, cx);
                    cx.stop_propagation();
                }
            })
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(shape::SMALL)
                    .bg(scheme.secondary_container.hsla().opacity(shown)),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top(px(7.0))
                    .bottom(px(7.0))
                    .w(px(3.0))
                    .rounded_full()
                    .bg(scheme.primary.hsla().opacity(shown)),
            )
            .child(self.icon.size(px(16.0)).text_color(content))
            .when(!self.compact, |item| {
                item.child(
                    Type::LabelLarge
                        .apply(div())
                        .min_w_0()
                        .truncate()
                        .text_color(if self.selected {
                            scheme.on_surface.hsla()
                        } else {
                            scheme.on_surface_variant.hsla()
                        })
                        .child(self.label),
                )
            })
    }
}

/// A one- or two-line list row with a hover state layer.
pub(super) fn list_row(id: impl Into<ElementId>, cx: &App) -> gpui::Stateful<Div> {
    let scheme = Style::get(cx).scheme;
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(12.0))
        .min_h(px(36.0))
        .px(px(12.0))
        .py(px(4.0))
        .hover(|row| row.bg(scheme.on_surface.hsla().opacity(0.08)))
        .active(|row| row.bg(scheme.on_surface.hsla().opacity(0.10)))
}

/// Moves an element that stays on screen from where it was to its new place
/// when `layout` changes, such as a tile added before it, with Material's
/// emphasized easing. Other moves, such as resizing the window or scrolling,
/// place it at once.
pub(super) struct Glide {
    id: ElementId,
    layout: u64,
    child: AnyElement,
}

#[derive(Clone, Copy)]
struct GlideState {
    layout: u64,
    origin: Point<Pixels>,
    /// The offset from the new place when the move started, and when.
    from: Point<Pixels>,
    started: Option<Instant>,
}

impl GlideState {
    fn offset(&self, now: Instant) -> (Point<Pixels>, bool) {
        let Some(started) = self.started else {
            return (Point::default(), false);
        };
        let progress =
            now.saturating_duration_since(started).as_secs_f32() / motion::MEDIUM4.as_secs_f32();
        if progress >= 1.0 {
            return (Point::default(), false);
        }
        let remaining = 1.0 - motion::emphasized()(progress);
        (self.from * remaining, true)
    }
}

impl Glide {
    pub(super) fn new(id: impl Into<ElementId>, layout: u64, child: impl IntoElement) -> Self {
        Self {
            id: id.into(),
            layout,
            child: child.into_any_element(),
        }
    }
}

impl IntoElement for Glide {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

impl gpui::Element for Glide {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        // GPUI gives every element with an id a global one.
        let Some(id) = id else {
            self.child.prepaint(window, cx);
            return;
        };
        let now = cx.background_executor().now();
        let animate = !cx.reduce_motion();
        let (layout, origin) = (self.layout, bounds.origin);
        let (offset, moving) = window.with_element_state(id, |state: Option<GlideState>, _| {
            let mut state = state.unwrap_or(GlideState {
                layout,
                origin,
                from: Point::default(),
                started: None,
            });
            if state.layout != layout && state.origin != origin && animate {
                // Start from where it shows now, which may be partway
                // through an earlier move.
                let (current, _) = state.offset(now);
                state.from = state.origin + current - origin;
                state.started = Some(now);
            }
            state.layout = layout;
            state.origin = origin;
            (state.offset(now), state)
        });
        if moving {
            window.request_animation_frame();
        }
        window.with_element_offset(offset, |window| self.child.prepaint(window, cx));
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_layers_blend_toward_the_content_color() {
        let base: Hsla = gpui::rgb(0x000000).into();
        let content: Hsla = gpui::rgb(0xffffff).into();
        let hovered: gpui::Rgba = layer(base, content, 0.08).into();
        assert!((hovered.r - 0.08).abs() < 1e-3);
        let clear: gpui::Rgba = layer(gpui::transparent_black(), content, 0.1).into();
        assert!((clear.a - 0.1).abs() < 1e-3 && clear.r > 0.99);
    }

    #[test]
    fn emphasized_easing_spends_its_time_decelerating() {
        let ease = motion::emphasized();
        assert!(ease(0.25) > 0.6);
        assert!((ease(1.0) - 1.0).abs() < 1e-3);
        let enter = motion::emphasized_decelerate();
        let exit = motion::emphasized_accelerate();
        assert!(enter(0.5) > exit(0.5));
    }
}
