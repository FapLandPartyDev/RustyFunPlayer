//! Status notifier icon with a compact mixer popover.
//!
//! The icon follows the freedesktop StatusNotifierItem protocol, which KDE,
//! GNOME with the AppIndicator extension, Waybar, Quickshell shells and
//! most other panels host. Activating it toggles a popover with the mixer's
//! channel strips, transport, output connections and a stop action; the
//! menu offers the same actions for panels that only open menus.
//!
//! On macOS the icon is a status item in the menu bar instead: a click
//! toggles the same popover right under it, and a secondary click opens a
//! menu with the same actions.

#[cfg(target_os = "linux")]
mod item;
#[cfg(any(target_os = "macos", test))]
mod menu_bar;
#[cfg(target_os = "linux")]
mod place;
#[cfg(target_os = "macos")]
mod status_item;

use gpui::{
    AnyElement, AnyWindowHandle, App, AppContext, Bounds, Context, Div, DragMoveEvent, ElementId,
    Global, InteractiveElement, IntoElement, MouseButton, ParentElement, Render,
    StatefulInteractiveElement, Styled, Subscription, Task, WeakEntity, Window, WindowBounds,
    WindowKind, WindowOptions, div, point, prelude::FluentBuilder, px, relative, size,
};
use gpui_component::{Disableable, Icon, IconName, Root, button::Button};
use rfp_adapters::{playback::PlaybackAction, sources::media_server::ServerControl};
use rfp_core::axis::AxisId;
use tokio::sync::mpsc;

use super::{
    Placement, Shell, Surface,
    material::{self, ButtonKind, Type, shape},
    modern::{
        connection_color,
        glyph::{Direction, Frame, Glyph, Headings, overlay},
        mixer::{Grip, handle_centers},
        status_dot as dot,
    },
    style::Style,
};
use crate::app::{Connection, ConnectionCommand, Player, display_text};
use crate::i18n::tr;
#[cfg(target_os = "linux")]
use item::Backend;
#[cfg(target_os = "macos")]
use status_item::Backend;

const WIDTH: f32 = 476.0;
const HEIGHT: f32 = 620.0;
const FADER_HEIGHT: f32 = 220.0;
const TRACK_WIDTH: f32 = 28.0;
const HANDLE_HEIGHT: f32 = 16.0;

pub(in crate::app) struct TrayShell;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::app) enum Region {
    Media,
    Mixer,
    Outputs,
    /// Reached through the popover's Open window action.
    MainWindow,
}

impl Shell for TrayShell {
    type Region = Region;

    const REGIONS: &'static [Region] = &[
        Region::Media,
        Region::Mixer,
        Region::Outputs,
        Region::MainWindow,
    ];

    fn place(surface: Surface) -> Placement<Region> {
        match surface {
            Surface::Media => Placement::In(Region::Media),
            // The progress bar under the transport.
            Surface::Timeline => Placement::Within(Surface::Media),
            Surface::Axes => Placement::In(Region::Mixer),
            // Each strip shows its axis's position and motion.
            Surface::Values => Placement::Within(Surface::Axes),
            Surface::Outputs => Placement::In(Region::Outputs),
            Surface::Commands
            | Surface::PluginViews
            | Surface::Source
            | Surface::Markers
            | Surface::Errors
            | Surface::Connect => Placement::In(Region::MainWindow),
        }
    }
}

/// What the user asked for through the icon.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum TrayEvent {
    /// Toggle the popover; the position is where the panel was clicked, when
    /// the panel reports one.
    Controls(Option<(i32, i32)>),
    OpenWindow,
    StopAll,
}

/// A menu entry: its ID, label in the current language, and event.
type Entry = (i32, fn() -> String, Option<TrayEvent>);

/// Entries of the icon's menu; an entry without an event is a separator.
const ENTRIES: [Entry; 4] = [
    (
        1,
        || tr().msg_ui_tray_show_mixer(),
        Some(TrayEvent::Controls(None)),
    ),
    (
        2,
        || tr().msg_ui_tray_open_window(),
        Some(TrayEvent::OpenWindow),
    ),
    (3, String::new, None),
    (4, || tr().msg_ui_tray_stop_all(), Some(TrayEvent::StopAll)),
];

/// The event of the menu entry with this ID.
#[cfg(target_os = "macos")]
fn entry_event(id: i32) -> Option<TrayEvent> {
    ENTRIES
        .iter()
        .find(|entry| entry.0 == id)
        .and_then(|entry| entry.2)
}

/// The running icon, which removes itself when dropped, and the open popover.
pub(in crate::app) struct Tray {
    #[cfg_attr(
        target_os = "linux",
        allow(dead_code, reason = "the status notifier item lives until dropped")
    )]
    backend: Backend,
    _events: Task<()>,
    popover: Option<AnyWindowHandle>,
    /// When the popover last closed. A click on the status item takes focus
    /// from the popover and closes it first, and must not reopen it.
    #[cfg(target_os = "macos")]
    closed_at: Option<std::time::Instant>,
}

impl Global for Tray {}

impl Tray {
    /// Starts or stops the icon to match the setting.
    pub(in crate::app) fn sync(
        enabled: bool,
        runtime: &tokio::runtime::Handle,
        player: WeakEntity<Player>,
        main: AnyWindowHandle,
        cx: &mut App,
    ) {
        match (enabled, cx.has_global::<Self>()) {
            (true, false) => {
                let (send, mut receive) = mpsc::unbounded_channel();
                let backend = Backend::start(send, runtime);
                let events = cx.spawn(async move |cx| {
                    while let Some(event) = receive.recv().await {
                        let player = player.clone();
                        cx.update(|cx| handle(event, player, main, cx));
                    }
                });
                cx.set_global(Self {
                    backend,
                    _events: events,
                    popover: None,
                    #[cfg(target_os = "macos")]
                    closed_at: None,
                });
            }
            (false, true) => Self::stop(cx),
            _ => {}
        }
    }

    /// Removes the icon and closes the popover.
    pub(in crate::app) fn stop(cx: &mut App) {
        if !cx.has_global::<Self>() {
            return;
        }
        if let Some(popover) = cx.global_mut::<Self>().popover.take() {
            let _ = popover.update(cx, |_, window, _| window.remove_window());
        }
        cx.remove_global::<Self>();
    }
}

impl Player {
    pub(in crate::app) fn sync_tray(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let enabled = super::Interface::get(cx).settings.tray;
        let player = cx.entity().downgrade();
        Tray::sync(enabled, &self.runtime, player, window.window_handle(), cx);
    }
}

fn handle(event: TrayEvent, player: WeakEntity<Player>, main: AnyWindowHandle, cx: &mut App) {
    match event {
        TrayEvent::Controls(at) => toggle(player, main, at, cx),
        TrayEvent::OpenWindow => {
            let _ = main.update(cx, |_, window, _| window.activate_window());
        }
        TrayEvent::StopAll => {
            if let Some(player) = player.upgrade() {
                let _ = main.update(cx, |_, window, cx| {
                    player.update(cx, |player, cx| player.stop_all(window, cx));
                });
            }
        }
    }
}

fn toggle(player: WeakEntity<Player>, main: AnyWindowHandle, at: Option<(i32, i32)>, cx: &mut App) {
    #[cfg(target_os = "macos")]
    if cx
        .try_global::<Tray>()
        .and_then(|tray| tray.closed_at)
        .is_some_and(|closed| closed.elapsed() < std::time::Duration::from_millis(400))
    {
        cx.global_mut::<Tray>().closed_at = None;
        return;
    }
    if let Some(popover) = cx.try_global::<Tray>().and_then(|tray| tray.popover)
        && popover
            .update(cx, |_, window, _| window.remove_window())
            .is_ok()
    {
        cx.global_mut::<Tray>().popover = None;
        return;
    }
    match open(player, main, at, cx) {
        Ok(handle) => {
            if cx.has_global::<Tray>() {
                cx.global_mut::<Tray>().popover = Some(handle);
            }
        }
        Err(error) => log::warn!("Cannot open the tray popover: {error}"),
    }
}

/// The pointer relative to its display, from the panel's report or the
/// compositor.
#[cfg(target_os = "linux")]
fn pointer(
    at: Option<(i32, i32)>,
    wayland: bool,
    cx: &App,
) -> Option<(place::Pointer, Option<gpui::DisplayId>)> {
    // Some Wayland hosts send panel-local coordinates, even when nonzero.
    if wayland && let Some((pointer, (left, top))) = place::hyprland_pointer() {
        let display = cx.displays().into_iter().find(|display| {
            let origin = display.bounds().origin;
            (f32::from(origin.x) - left).abs() < 1.0 && (f32::from(origin.y) - top).abs() < 1.0
        });
        return Some((pointer, display.map(|display| display.id())));
    }
    if let Some((x, y)) = at {
        let (x, y) = (px(x as f32), px(y as f32));
        let display = cx.displays().into_iter().find(|display| {
            let bounds = display.bounds();
            bounds.contains(&point(x, y))
        })?;
        let bounds = display.bounds();
        return Some((
            place::Pointer {
                x: f32::from(x - bounds.left()),
                y: f32::from(y - bounds.top()),
                width: f32::from(bounds.size.width),
                height: f32::from(bounds.size.height),
            },
            Some(display.id()),
        ));
    }
    None
}

/// Opens the popover right under the status item, inside its display's
/// edges; without the item's position, at the primary display's top right.
#[cfg(target_os = "macos")]
fn open(
    player: WeakEntity<Player>,
    main: AnyWindowHandle,
    _: Option<(i32, i32)>,
    cx: &mut App,
) -> Result<AnyWindowHandle, String> {
    let build = move |window: &mut Window, cx: &mut App| {
        let popover = cx.new(|cx| Popover::new(player.clone(), main, window, cx));
        cx.new(|cx| Root::new(popover, window, cx))
    };
    let displays: Vec<_> = cx.displays().iter().map(|display| display.id()).collect();
    let anchored = cx
        .try_global::<Tray>()
        .and_then(|tray| tray.backend.popover_origin(&displays, (WIDTH, HEIGHT)));
    let (display_id, origin) = match anchored {
        Some((display, (x, y))) => (Some(display), point(px(x), px(y))),
        None => {
            let display = cx.primary_display();
            let origin = display.as_ref().map_or(point(px(0.0), px(0.0)), |display| {
                let bounds = display.bounds();
                point(
                    bounds.right() - px(WIDTH + menu_bar::INSET),
                    bounds.top() + px(menu_bar::FALLBACK_TOP),
                )
            });
            (display.map(|display| display.id()), origin)
        }
    };
    let handle = cx
        .open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    origin,
                    size(px(WIDTH), px(HEIGHT)),
                ))),
                kind: WindowKind::PopUp,
                titlebar: None,
                is_movable: false,
                is_resizable: false,
                is_minimizable: false,
                display_id,
                // The popover draws its own rounded container.
                window_background: gpui::WindowBackgroundAppearance::Transparent,
                app_id: Some(crate::APP_ID.into()),
                ..WindowOptions::default()
            },
            build,
        )
        .map_err(|error| error.to_string())?;
    Ok(handle.into())
}

#[cfg(target_os = "linux")]
fn open(
    player: WeakEntity<Player>,
    main: AnyWindowHandle,
    at: Option<(i32, i32)>,
    cx: &mut App,
) -> Result<AnyWindowHandle, String> {
    let build = move |window: &mut Window, cx: &mut App| {
        let popover = cx.new(|cx| Popover::new(player.clone(), main, window, cx));
        cx.new(|cx| Root::new(popover, window, cx))
    };
    let wayland = main
        .update(cx, |_, window, _| {
            super::super::window_resize::is_wayland(window)
        })
        .unwrap_or(false);
    let pointer = pointer(at, wayland, cx);
    let placement = pointer.map(|(pointer, _)| place::place(pointer, (WIDTH, HEIGHT)));
    let display_id = pointer.and_then(|(_, display)| display);
    if wayland {
        // Wayland clients cannot place windows; the layer shell anchors the
        // popover beside the panel.
        use gpui::layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions};
        let (anchor, margin) = match placement {
            Some(place::Placement { edge, margin }) => (
                match edge {
                    place::Edge::Left => Anchor::LEFT | Anchor::TOP,
                    place::Edge::Right => Anchor::RIGHT | Anchor::TOP,
                    place::Edge::Top => Anchor::TOP | Anchor::LEFT,
                    place::Edge::Bottom => Anchor::BOTTOM | Anchor::LEFT,
                },
                margin,
            ),
            None => (Anchor::TOP | Anchor::RIGHT, (12.0, 12.0, 12.0, 12.0)),
        };
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                point(px(0.0), px(0.0)),
                size(px(WIDTH), px(HEIGHT)),
            ))),
            titlebar: None,
            kind: WindowKind::LayerShell(LayerShellOptions {
                namespace: "rustyfunplayer-tray".into(),
                layer: Layer::Overlay,
                anchor,
                margin: Some((px(margin.0), px(margin.1), px(margin.2), px(margin.3))),
                // Placement uses full output coordinates, including panel space.
                exclusive_zone: Some(px(-1.0)),
                keyboard_interactivity: KeyboardInteractivity::OnDemand,
                ..Default::default()
            }),
            display_id,
            app_id: Some(crate::APP_ID.into()),
            ..WindowOptions::default()
        };
        if let Ok(handle) = cx.open_window(options, build.clone()) {
            return Ok(handle.into());
        }
    }
    let display = at
        .and_then(|(x, y)| {
            cx.displays().into_iter().find(|display| {
                display
                    .bounds()
                    .contains(&point(px(x as f32), px(y as f32)))
            })
        })
        .or_else(|| cx.primary_display());
    let screen = display.as_ref().map(|display| display.bounds());
    let origin = match (placement, screen) {
        (Some(place::Placement { edge, margin }), Some(screen)) => {
            let (top, right, bottom, left) = margin;
            let x = match edge {
                place::Edge::Right => screen.right() - px(right + WIDTH),
                _ => screen.left() + px(left),
            };
            let y = match edge {
                place::Edge::Bottom => screen.bottom() - px(bottom + HEIGHT),
                _ => screen.top() + px(top),
            };
            point(x, y)
        }
        (_, Some(screen)) => point(screen.right() - px(WIDTH + 12.0), screen.top() + px(12.0)),
        _ => point(px(0.0), px(0.0)),
    };
    let handle = cx
        .open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    origin,
                    size(px(WIDTH), px(HEIGHT)),
                ))),
                kind: WindowKind::PopUp,
                titlebar: None,
                is_movable: false,
                is_resizable: false,
                is_minimizable: false,
                display_id: display.map(|display| display.id()),
                app_id: Some(crate::APP_ID.into()),
                ..WindowOptions::default()
            },
            build,
        )
        .map_err(|error| error.to_string())?;
    let _ = handle.update(cx, |_, window, _| {
        window.on_next_frame(|window, _| {
            if let Some(id) = crate::app::x11::window_id(window)
                && let Err(error) = crate::app::x11::focus_popup(id)
            {
                log::warn!("Cannot focus the tray popover: {error}");
            }
        });
    });
    Ok(handle.into())
}

/// A fader drag in the popover.
#[derive(Clone, Copy, Debug)]
struct TrayDrag {
    axis: AxisId,
    grip: Grip,
}

struct Nothing;

impl Render for Nothing {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

struct Popover {
    player: WeakEntity<Player>,
    main: AnyWindowHandle,
    was_active: bool,
    /// Where each strip's glyph points.
    headings: Headings,
    _subscriptions: Vec<Subscription>,
}

impl Popover {
    fn new(
        player: WeakEntity<Player>,
        main: AnyWindowHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut subscriptions = vec![cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.was_active = true;
            } else if this.was_active {
                close(window, cx);
            }
        })];
        if let Some(entity) = player.upgrade() {
            subscriptions.push(cx.observe(&entity, |_, _, cx| cx.notify()));
        }
        Self {
            player,
            main,
            was_active: false,
            headings: Headings::default(),
            _subscriptions: subscriptions,
        }
    }

    /// Runs a player action with the main window, which source and output
    /// connections need.
    fn with_player(
        &self,
        cx: &mut App,
        action: impl FnOnce(&mut Player, &mut Window, &mut Context<Player>) + 'static,
    ) {
        let Some(player) = self.player.upgrade() else {
            return;
        };
        let _ = self.main.update(cx, |_, window, cx| {
            player.update(cx, |player, cx| action(player, window, cx));
        });
    }

    fn region(&self, region: Region, player: &Player, cx: &Context<Self>) -> Vec<AnyElement> {
        TrayShell::surfaces(region)
            .filter_map(|surface| self.surface(surface, player, cx))
            .collect()
    }

    fn surface(&self, surface: Surface, player: &Player, cx: &Context<Self>) -> Option<AnyElement> {
        Some(match surface {
            Surface::Media => self.media(player, cx).into_any_element(),
            Surface::Axes => self.mixer(player, cx).into_any_element(),
            Surface::Outputs => self.outputs(player, cx).into_any_element(),
            Surface::Timeline | Surface::Values => return None,
            Surface::Commands
            | Surface::PluginViews
            | Surface::Source
            | Surface::Markers
            | Surface::Errors
            | Surface::Connect => return None,
        })
    }

    fn media(&self, player: &Player, cx: &Context<Self>) -> Div {
        let style = Style::get(cx);
        let paused = player.media.paused;
        let allowed = player.server_controls_available(ServerControl::Play(paused));
        let name = player
            .media_resource
            .as_ref()
            .and_then(|resource| resource.name.as_ref())
            .map(display_text)
            .unwrap_or_else(|| tr().msg_ui_transport_no_media().into());
        let progress = match player.media.duration {
            Some(duration) if duration > 0.0 && player.cursor.is_finite() => {
                (player.cursor / duration).clamp(0.0, 1.0) as f32
            }
            _ => 0.0,
        };
        let time = if player.cursor.is_finite() {
            super::modern::clock(player.cursor)
        } else {
            String::new()
        };
        let owner = self.player.clone();
        div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .p(px(10.0))
            .rounded(shape::MEDIUM)
            .bg(style.container(3))
            .child(
                Button::new("tray-play-pause")
                    .icon(if paused {
                        IconName::Play
                    } else {
                        IconName::Pause
                    })
                    .rounded(shape::MEDIUM)
                    .size(px(40.0))
                    .disabled(!allowed)
                    .accessibility_label(if paused {
                        tr().msg_common_play()
                    } else {
                        tr().msg_common_pause()
                    })
                    .on_click(move |_, _, cx| {
                        let _ = owner.update(cx, |player, cx| {
                            player.playback_command(
                                PlaybackAction::PlayPause(player.media.paused),
                                cx,
                            );
                        });
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex()
                            .gap(px(8.0))
                            .child(
                                Type::TitleSmall
                                    .apply(div())
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .child(name),
                            )
                            .child(
                                Type::LabelMedium
                                    .apply(div())
                                    .text_color(style.scheme.on_surface_variant.hsla())
                                    .child(time),
                            ),
                    )
                    .child(
                        div()
                            .h(px(4.0))
                            .rounded_full()
                            .bg(style.scheme.surface_container_highest.hsla())
                            .child(
                                div()
                                    .h_full()
                                    .rounded_full()
                                    .w(relative(progress))
                                    .bg(style.scheme.primary.hsla()),
                            ),
                    ),
            )
    }

    fn mixer(&self, player: &Player, cx: &Context<Self>) -> Div {
        let scheme = Style::get(cx).scheme;
        // Six strips fit; more scroll sideways instead of being cut off.
        let fits = player.axes.len() <= 6;
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                Type::LabelMedium
                    .apply(div())
                    .text_color(scheme.on_surface_variant.hsla())
                    .child(tr().msg_ui_mixer_limits_of(player.mixer_target_label())),
            )
            .child(
                div()
                    .id("tray-strips")
                    .flex()
                    .when(fits, |strips| strips.justify_center())
                    .gap(px(6.0))
                    .overflow_x_scroll()
                    .children((0..player.axes.len()).map(|index| self.strip(player, index, cx))),
            )
    }

    /// A compact channel strip editing the same limits as the window's mixer.
    fn strip(&self, player: &Player, index: usize, cx: &Context<Self>) -> impl IntoElement {
        let style = Style::get(cx);
        let scheme = style.scheme;
        let axis = &player.axes[index];
        let id = axis.id;
        let color = style.axis_color(index);
        let limits = player.mixer_limits(id);
        let mixed = player.mixer_mixed(id);
        let ghosts: Vec<_> = if mixed {
            player
                .mixer_spread(id)
                .into_iter()
                .map(|(_, limits)| limits)
                .collect()
        } else {
            Vec::new()
        };
        let has_limits = limits.is_some();
        let limits = limits.unwrap_or_default();
        let sending = player.mixer_sending(id);
        let enabled = has_limits && sending == Some(true);
        // Mixed limits cannot be dragged here; the window offers Match.
        let editable = has_limits && !mixed;
        let tint = if enabled {
            color
        } else {
            scheme.outline.hsla()
        };
        let value = axis.state.value;
        let position = value.is_finite() && !mixed;
        let position = position
            .then(|| limits.minimum + value.clamp(0.0, 1.0) * (limits.maximum - limits.minimum));
        let y = |value: f64| (1.0 - value.clamp(0.0, 1.0) as f32) * FADER_HEIGHT;
        let (top, bottom) = (y(limits.maximum), y(limits.minimum));
        let (upper, lower) = handle_centers(top, bottom, FADER_HEIGHT, HANDLE_HEIGHT);
        let glyph = Glyph::for_axis(&id.to_string());
        let rides_level = glyph == Some(Glyph::Linear(Direction::Vertical));
        let frame = glyph.zip(position).map(|(glyph, position)| Frame {
            glyph,
            value: value.clamp(0.0, 1.0) as f32,
            heading: self.headings.get(index),
            anchor: if rides_level {
                y(position) / FADER_HEIGHT
            } else {
                (top + bottom) / 2.0 / FADER_HEIGHT
            },
            color: scheme.on_surface.hsla(),
            shadow: scheme.on_surface.hsla().opacity(0.3),
        });
        let handle = |grip: Grip, value: f64, center: f32| {
            div()
                .id(ElementId::Name(format!("tray-fader-{id}-{grip:?}").into()))
                .absolute()
                .left(px(-6.0))
                .w(px(TRACK_WIDTH + 12.0))
                .top(px(center - HANDLE_HEIGHT / 2.0))
                .h(px(HANDLE_HEIGHT))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .bg(tint)
                .shadow_sm()
                .cursor_ns_resize()
                .text_color(scheme.surface.hsla())
                .child(
                    Type::LabelSmall
                        .apply(div())
                        .text_size(px(10.0))
                        .child(tr().number(value * 100.0, 0)),
                )
                .on_drag(TrayDrag { axis: id, grip }, |_, _, _, cx| {
                    cx.new(|_| Nothing)
                })
        };
        let track = div()
            .id(("tray-fader", index))
            .role(gpui::Role::Slider)
            .aria_label(tr().msg_ui_mixer_fader_label(
                id.to_string(),
                tr().number(limits.minimum * 100.0, 0),
                tr().number(limits.maximum * 100.0, 0),
            ))
            .relative()
            .w(px(TRACK_WIDTH))
            .h(px(FADER_HEIGHT))
            .rounded(shape::SMALL)
            .bg(scheme.surface_container_highest.hsla())
            .on_scroll(cx.listener(move |this, event: &gpui::ScrollEvent, _, cx| {
                let event = event.clone();
                this.with_player(cx, move |player, window, cx| {
                    player.scroll_fader(id, &event, window, cx);
                });
            }))
            .on_drag_move::<TrayDrag>(cx.listener(
                move |this, event: &DragMoveEvent<TrayDrag>, _, cx| {
                    let drag = *event.drag(cx);
                    if drag.axis != id {
                        return;
                    }
                    let (bounds, pointer) = (event.bounds, event.event.position);
                    this.with_player(cx, move |player, window, cx| {
                        player.drag_limits(drag.axis, drag.grip, bounds, pointer, window, cx);
                    });
                },
            ))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.with_player(cx, |player, _, _| player.end_fader_drag());
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.with_player(cx, |player, _, _| player.end_fader_drag());
                }),
            )
            .children(ghosts.iter().enumerate().map(|(index, limits)| {
                let (top, bottom) = (y(limits.maximum), y(limits.minimum));
                let inset = 3.0 + 4.0 * index as f32;
                div()
                    .absolute()
                    .left(px(inset))
                    .right(px(inset))
                    .top(px(top))
                    .h(px((bottom - top).max(2.0)))
                    .rounded(shape::EXTRA_SMALL)
                    .border_2()
                    .border_color(tint.opacity(0.8))
            }))
            .when(editable, |track| {
                track.child(
                    div()
                        .id(("tray-fader-band", index))
                        .absolute()
                        .left_0()
                        .right_0()
                        .top(px(top))
                        .h(px((bottom - top).max(1.0)))
                        .rounded(shape::EXTRA_SMALL)
                        .bg(tint.opacity(0.22))
                        .cursor_grab()
                        .on_drag(
                            TrayDrag {
                                axis: id,
                                grip: Grip::Band,
                            },
                            |_, _, _, cx| cx.new(|_| Nothing),
                        ),
                )
            })
            .children(position.map(|position| {
                let level = y(position);
                div()
                    .absolute()
                    .left(px(8.0))
                    .right(px(8.0))
                    .top(px(level.min(bottom)))
                    .h(px((bottom - level).abs().max(2.0)))
                    .rounded(shape::EXTRA_SMALL)
                    .bg(tint.opacity(if enabled { 0.75 } else { 0.35 }))
            }))
            .children(frame.map(overlay))
            .when(editable, |track| {
                track
                    .child(handle(Grip::Maximum, limits.maximum, upper))
                    .child(handle(Grip::Minimum, limits.minimum, lower))
            });
        div()
            .id(("tray-strip", index))
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.0))
            .w(px(68.0))
            .py(px(10.0))
            .rounded(shape::MEDIUM)
            .bg(style.container(2))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(div().w(px(20.0)).h(px(3.0)).rounded_full().bg(color))
                    .child(
                        Type::LabelLarge
                            .apply(div())
                            .mt(px(4.0))
                            .text_color(color)
                            .child(id.to_string()),
                    )
                    .child(
                        Type::LabelSmall
                            .apply(div())
                            .w(px(60.0))
                            .text_center()
                            .truncate()
                            .text_color(scheme.on_surface_variant.hsla())
                            .child(crate::app::axis::friendly_name(&axis.friendly_name)),
                    ),
            )
            .child(div().px(px(6.0)).child(track))
            .child(
                Type::LabelLarge
                    .apply(div())
                    .when(position.is_none() || mixed, |label| {
                        label.text_color(scheme.on_surface_variant.hsla())
                    })
                    .child(match position {
                        _ if mixed => tr().msg_ui_tray_mixed(),
                        Some(position) => tr().percent(position * 100.0, 0),
                        None => tr().msg_ui_mixer_idle(),
                    }),
            )
            .child(
                material::icon_button(
                    ("tray-strip-send", index),
                    // The same three states as the window's strips.
                    Icon::default().path(if sending.is_none() {
                        "rfp/power-plug-off.svg"
                    } else {
                        "rfp/power-plug.svg"
                    }),
                    match sending {
                        Some(true) => tr().msg_ui_mixer_stop_sending(),
                        Some(false) => tr().msg_ui_mixer_send(),
                        None => tr().msg_ui_mixer_send_to_all(),
                    },
                    enabled,
                    cx,
                )
                .size(px(28.0))
                .rounded(shape::SMALL)
                .disabled(!has_limits)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.with_player(cx, move |player, _, cx| player.toggle_mixer_axis(id, cx));
                })),
            )
    }

    fn outputs(&self, player: &Player, cx: &Context<Self>) -> Div {
        let style = Style::get(cx);
        let summaries: Vec<_> = player
            .output_order
            .iter()
            .map(|&id| player.output_summary(id, cx))
            .collect();
        div()
            .flex()
            .flex_wrap()
            .gap(px(6.0))
            .children(summaries.into_iter().map(|summary| {
                let id = summary.id;
                let label = if id.index == 0 {
                    id.kind.display_name()
                } else {
                    format!("{} {}", id.kind.display_name(), id.index)
                };
                let connected = summary.connection == Connection::Connected;
                let player = self.player.clone();
                let main = self.main;
                div()
                    .id(ElementId::Name(
                        format!("tray-output-{:?}-{}", id.kind, id.index).into(),
                    ))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .h(px(32.0))
                    .px(px(12.0))
                    .rounded(shape::SMALL)
                    .border_1()
                    .border_color(if connected {
                        style.scheme.success.hsla().opacity(0.5)
                    } else {
                        style.scheme.outline_variant.hsla()
                    })
                    .bg(if connected {
                        style.scheme.success.hsla().opacity(0.14)
                    } else {
                        gpui::transparent_black()
                    })
                    .cursor_pointer()
                    .hover(|chip| chip.bg(style.scheme.on_surface.hsla().opacity(0.08)))
                    .child(dot(connection_color(summary.connection, &style)))
                    .child(Type::LabelLarge.apply(div()).child(label))
                    .on_click(move |_, _, cx| {
                        let Some(player) = player.upgrade() else {
                            return;
                        };
                        let _ = main.update(cx, |_, window, cx| {
                            player.update(cx, |player, cx| {
                                player.command_output_connection(
                                    id,
                                    ConnectionCommand::Toggle,
                                    window,
                                    cx,
                                );
                            });
                        });
                    })
            }))
    }
}

impl Render for Popover {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let style = Style::get(cx);
        let this = cx.entity().downgrade();
        let Some(player) = self.player.upgrade() else {
            return div().into_any_element();
        };
        let player = player.read(cx);
        // A glyph still fading needs frames after playback settles.
        if self
            .headings
            .step(player.axes.iter().map(|axis| axis.state.speed))
        {
            window.request_animation_frame();
        }
        let media = self.region(Region::Media, player, cx);
        let mixer = self.region(Region::Mixer, player, cx);
        let outputs = self.region(Region::Outputs, player, cx);
        let main = self.main;
        let resumable = player.resumable();
        let resume_owner = this.clone();
        let resume = move |event: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
            if event.click_count() > 1 {
                return;
            }
            let _ = resume_owner.update(cx, |this, cx| {
                this.with_player(cx, |player, window, cx| player.resume_all(window, cx));
            });
        };
        let stop = move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| {
                this.with_player(cx, |player, window, cx| player.stop_all(window, cx));
            });
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .p(px(16.0))
            .rounded(shape::EXTRA_LARGE)
            .border_1()
            .border_color(style.scheme.outline_variant.hsla())
            .bg(style.container(1))
            .text_color(style.scheme.on_surface.hsla())
            .font_family(super::style::Interface::get(cx).font.clone())
            .text_size(px(14.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .child(
                        Type::TitleMedium
                            .apply(div())
                            .flex_1()
                            .child(crate::APP_NAME),
                    )
                    .child(
                        material::button(
                            "tray-open-window",
                            ButtonKind::Text,
                            tr().msg_ui_tray_open_window(),
                            None,
                            cx,
                        )
                        .h(px(32.0))
                        .on_click(move |_, window, cx| {
                            let _ = main.update(cx, |_, window, _| window.activate_window());
                            close(window, cx);
                        }),
                    ),
            )
            .children(media)
            .children(mixer)
            .children(outputs)
            // Resume takes Stop's place and ignores double clicks, so a
            // second press on Stop cannot start the device again.
            .child(if resumable {
                material::button(
                    "tray-resume-all",
                    ButtonKind::Tonal,
                    tr().msg_ui_top_bar_resume(),
                    Some(Icon::new(IconName::Play)),
                    cx,
                )
                .w_full()
                .tooltip(tr().msg_ui_top_bar_resume_tooltip())
                .on_click(resume)
            } else {
                material::button(
                    "tray-stop-all",
                    ButtonKind::Danger,
                    tr().msg_ui_tray_stop_all(),
                    Some(Icon::new(IconName::Square)),
                    cx,
                )
                .w_full()
                .tooltip(tr().msg_ui_top_bar_stop_tooltip())
                .on_click(stop)
            })
            .into_any_element()
    }
}

fn close(window: &mut Window, cx: &mut App) {
    if cx.has_global::<Tray>() {
        let tray = cx.global_mut::<Tray>();
        tray.popover = None;
        #[cfg(target_os = "macos")]
        {
            tray.closed_at = Some(std::time::Instant::now());
        }
    }
    window.remove_window();
}
