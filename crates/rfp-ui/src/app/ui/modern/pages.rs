//! Sources, outputs and plugin status in the mixer.
//!
//! The Source page shows every listed media source and every game in the EDI
//! library as a tile, like apps in a launcher: its main button launches or
//! connects it at once, its pen opens its name and settings in the side
//! sheet, and a right click offers everything else.

use crate::app::widgets::modal::Modal;
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    path::PathBuf,
    rc::Rc,
    sync::{Arc, OnceLock},
    time::Instant,
};

use gpui::{
    AnyElement, App, AppContext, ClickEvent, Context, Div, DragMoveEvent, ElementId, Entity,
    Focusable, FontWeight, InteractiveElement, IntoElement, KeyDownEvent, MouseButton,
    ParentElement, PathPromptOptions, Render, SharedString, Stateful, StatefulInteractiveElement,
    Styled, Subscription, Window, div, img, prelude::FluentBuilder, px,
};
use gpui_component::{
    Icon, IconName, Sizable, WindowExt,
    button::{Button, ButtonCustomVariant, ButtonVariants},
    input::{Input, InputEvent, InputState},
    menu::{ContextMenuExt, DropdownMenu, PopupMenu, PopupMenuItem},
};
use rfp_adapters::sources::edi::game::EdiGame;

use super::{
    Sheet, connection_color,
    launch::{self, Launch},
    page_header, section_label, status_dot,
};
use crate::app::{
    Connection, Player,
    edi::decode_icon,
    settings::{SourceId, SourceKind, SourceLaunch},
    source_list::default_label,
    ui::{
        material::{self, ButtonKind, Disable, Glide, Toggle, Type, motion, shape},
        style::Style,
    },
};
use crate::i18n::tr;

/// A tile's size; the grid wraps tiles to the window.
const TILE_WIDTH: f32 = 196.0;
const TILE_HEIGHT: f32 = 188.0;
const TILE_ICON: f32 = 48.0;
/// How far an added tile rises while it fades in.
const TILE_RISE: f32 = 12.0;
/// The space between tiles.
const TILE_GAP: f32 = 12.0;

/// An app or game on the Source page: a listed source, or a game in the EDI
/// library by its ID. Every game is its own tile; EDI itself has none.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(in crate::app) enum Tile {
    Source(SourceId),
    Game(String),
}

impl Tile {
    fn element_id(&self, name: &str) -> ElementId {
        match self {
            Self::Source(source) => source.element_id(name),
            Self::Game(id) => ElementId::Name(format!("{name}-game-{id}").into()),
        }
    }
}

/// The name field of the edited tile, which renames it while the user types.
pub(in crate::app) struct NameField {
    tile: Tile,
    input: Entity<InputState>,
    _changes: Subscription,
}

impl std::fmt::Debug for NameField {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("NameField")
            .field("tile", &self.tile)
            .finish_non_exhaustive()
    }
}

/// The launch command field of the edited source, which saves the command
/// while the user types.
pub(in crate::app) struct LaunchField {
    source: SourceId,
    input: Entity<InputState>,
    _changes: Subscription,
}

impl std::fmt::Debug for LaunchField {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("LaunchField")
            .field("source", &self.source)
            .finish_non_exhaustive()
    }
}

/// A tile being dragged to a new place.
#[derive(Debug)]
struct TileDrag(Tile);

/// The lifted tile that follows the pointer while it is dragged: its icon
/// and name on a raised card.
#[derive(Clone, Debug)]
struct TilePreview {
    name: SharedString,
    /// The kind of a source; a game shows a controller.
    kind: Option<SourceKind>,
    /// The image chosen for it, which replaces either.
    image: Option<Arc<gpui::Image>>,
}

impl Render for TilePreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let style = Style::get(cx);
        let scheme = style.scheme;
        let icon = match (self.image.clone(), self.kind) {
            (Some(image), _) => image_icon(image, TILE_ICON),
            (None, Some(kind)) => kind_icon(kind, TILE_ICON),
            (None, None) => div()
                .size(px(TILE_ICON))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(TILE_ICON * 0.25))
                .bg(scheme.surface_container_highest.hsla())
                .child(
                    Icon::default()
                        .path("rfp/microsoft-xbox-controller.svg")
                        .size(px(TILE_ICON * 0.6)),
                )
                .into_any_element(),
        };
        div()
            .w(px(TILE_WIDTH))
            .h(px(TILE_HEIGHT))
            .p(px(12.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .rounded(shape::MEDIUM)
            .bg(style.container(3))
            .border_2()
            .border_color(scheme.primary.hsla())
            .shadow_lg()
            .cursor_grabbing()
            .child(icon)
            .child(
                Type::TitleSmall
                    .apply(div())
                    .min_w_0()
                    .truncate()
                    .text_color(scheme.on_surface.hsla())
                    .child(self.name.clone()),
            )
    }
}

/// What a tile's main button does.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Action {
    /// Starts the program, then connects it.
    Launch,
    Connect,
    Disconnect,
    /// Stops an app or browser that is still starting.
    Cancel,
    /// Opens the settings a connection still needs.
    SetUp,
    /// Waits for the running connection or disconnection.
    Busy(Connection),
}

impl Action {
    fn label(self) -> String {
        let tr = tr();
        match self {
            Self::Launch => tr.msg_ui_tile_launch(),
            Self::Connect => tr.msg_common_connect(),
            Self::Disconnect => tr.msg_common_disconnect(),
            Self::Cancel => tr.msg_common_cancel(),
            Self::SetUp => tr.msg_ui_tile_set_up(),
            Self::Busy(Connection::Disconnecting) => tr.msg_ui_tile_disconnecting(),
            Self::Busy(_) => tr.msg_common_connecting(),
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Launch => Icon::new(IconName::Play),
            Self::Connect => Icon::default().path("rfp/power-plug.svg"),
            Self::Disconnect => Icon::default().path("rfp/power-plug-off.svg"),
            Self::Cancel => Icon::default().path("rfp/close.svg"),
            Self::SetUp => Icon::default().path("rfp/wrench.svg"),
            Self::Busy(_) => Icon::new(IconName::Loader),
        }
    }

    const fn kind(self) -> ButtonKind {
        match self {
            Self::Launch | Self::Connect => ButtonKind::Filled,
            Self::Disconnect | Self::Cancel => ButtonKind::Danger,
            Self::SetUp | Self::Busy(_) => ButtonKind::Tonal,
        }
    }
}

/// What a tile shows and offers.
struct Summary {
    tile: Tile,
    name: SharedString,
    detail: SharedString,
    /// The detail reports a problem, such as an unreadable gallery.
    error: bool,
    connection: Connection,
    action: Action,
    /// Another source is connecting or disconnecting.
    blocked: bool,
    auto_connect: Option<bool>,
    /// The app is being started, until the source connects.
    starting: bool,
}

impl Summary {
    fn status(&self) -> String {
        let tr = tr();
        if matches!(self.tile, Tile::Source(source) if matches!(source.kind, SourceKind::IntifaceRelay | SourceKind::VirtualSerial | SourceKind::TcodeNetwork))
        {
            return tr.msg_common_enabled();
        }
        if self.starting {
            return tr.msg_ui_tile_starting();
        }
        match self.connection {
            Connection::Connected => tr.msg_common_connected(),
            Connection::Connecting => tr.msg_common_connecting(),
            Connection::Disconnecting => tr.msg_ui_tile_disconnecting(),
            Connection::Disconnected if matches!(self.action, Action::SetUp) => {
                tr.msg_ui_tile_needs_setup()
            }
            Connection::Disconnected if matches!(self.tile, Tile::Game(_)) => {
                tr.msg_ui_tile_ready_to_launch()
            }
            Connection::Disconnected => tr.msg_ui_tile_not_connected(),
        }
    }

    const fn enabled(&self) -> bool {
        !self.blocked && !matches!(self.action, Action::Busy(_))
    }
}

/// What a source of `kind` is, shown under its name.
fn kind_role(kind: SourceKind) -> String {
    let tr = tr();
    match kind {
        SourceKind::Mpv | SourceKind::Vlc | SourceKind::Mpc => tr.msg_ui_source_role_video_player(),
        SourceKind::Whirligig | SourceKind::DeoVr | SourceKind::HereSphere => {
            tr.msg_ui_source_role_vr_player()
        }
        SourceKind::Ofs => tr.msg_ui_source_role_script_editor(),
        SourceKind::FapLand => tr.msg_ui_source_role_game(),
        SourceKind::Ive => tr.msg_ui_source_role_browser_sync(),
        SourceKind::Internal => tr.msg_ui_source_role_built_in_player(),
        SourceKind::Emby | SourceKind::Jellyfin | SourceKind::Plex => {
            tr.msg_ui_source_role_media_server()
        }
        #[cfg(unix)]
        SourceKind::Web => tr.msg_ui_source_role_web_browser(),
        SourceKind::Edi => tr.msg_ui_source_role_game_server(),
        SourceKind::IntifaceRelay | SourceKind::VirtualSerial | SourceKind::TcodeNetwork => {
            tr.msg_ui_source_role_motion_input()
        }
    }
}

/// The letters and hue of the icon of a source of `kind`.
const fn kind_badge(kind: SourceKind) -> (&'static str, f32) {
    match kind {
        SourceKind::Mpv => ("mpv", 0.78),
        SourceKind::Ofs => ("OFS", 0.58),
        SourceKind::FapLand => ("FL", 0.92),
        SourceKind::Ive => ("IVE", 0.97),
        SourceKind::Vlc => ("VLC", 0.07),
        SourceKind::Mpc => ("MPC", 0.63),
        SourceKind::Whirligig => ("WG", 0.45),
        SourceKind::DeoVr => ("Deo", 0.03),
        SourceKind::HereSphere => ("HS", 0.83),
        SourceKind::Internal => ("MFP", 0.70),
        SourceKind::Emby => ("Em", 0.36),
        SourceKind::Jellyfin => ("JF", 0.75),
        SourceKind::Plex => ("Px", 0.11),
        #[cfg(unix)]
        SourceKind::Web => ("Web", 0.50),
        SourceKind::Edi => ("EDI", 0.0),
        SourceKind::IntifaceRelay => ("IF", 0.85),
        SourceKind::VirtualSerial => ("USB", 0.65),
        SourceKind::TcodeNetwork => ("TC", 0.15),
    }
}

/// The app's own icon for a source of `kind`, where one ships with the
/// player.
fn kind_image(kind: SourceKind) -> Option<Arc<gpui::Image>> {
    static FAPLAND: OnceLock<Arc<gpui::Image>> = OnceLock::new();
    match kind {
        SourceKind::FapLand => Some(
            FAPLAND
                .get_or_init(|| {
                    Arc::new(gpui::Image::from_bytes(
                        gpui::ImageFormat::Png,
                        include_bytes!("../../../../../../assets/sources/fapland.png").to_vec(),
                    ))
                })
                .clone(),
        ),
        _ => None,
    }
}

/// An app icon for a source of `kind`: the app's own icon, else its letters
/// on its color.
fn kind_icon(kind: SourceKind, size: f32) -> AnyElement {
    if let Some(image) = kind_image(kind) {
        return image_icon(image, size);
    }
    let (letters, hue) = kind_badge(kind);
    div()
        .size(px(size))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(size * 0.25))
        .bg(gpui::hsla(hue, 0.5, 0.42, 1.0))
        .text_color(gpui::white())
        .text_size(px(size * if letters.len() > 2 { 0.3 } else { 0.38 }))
        .font_weight(FontWeight::BOLD)
        .child(letters)
        .into_any_element()
}

/// An app icon from an image file the user or a game chose.
fn image_icon(image: Arc<gpui::Image>, size: f32) -> AnyElement {
    div()
        .size(px(size))
        .flex_shrink_0()
        .child(img(image).size(px(size)).rounded(px(size * 0.25)))
        .into_any_element()
}

/// The actions of a tile's context menu and More button.
type MenuBuilder = Rc<dyn Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu>;

impl Player {
    fn game(&self, id: &str) -> Option<&EdiGame> {
        self.edi.settings.games.iter().find(|game| game.id == id)
    }

    /// Whether `tile` is still on the page.
    fn tile_present(&self, tile: &Tile) -> bool {
        match tile {
            Tile::Source(source) => self.source_is_visible(*source),
            Tile::Game(id) => self.game(id).is_some(),
        }
    }

    fn tile_name(&self, tile: &Tile) -> SharedString {
        match tile {
            Tile::Source(source) => self.source_label(*source),
            Tile::Game(id) => self
                .game(id)
                .map(|game| SharedString::from(game.name.clone()))
                .unwrap_or_default(),
        }
    }

    /// The image the user or the game chose for `tile`, once it has loaded.
    fn tile_image(&self, tile: &Tile) -> Option<Arc<gpui::Image>> {
        let path = match tile {
            Tile::Source(source) => self.source_icons.get(source),
            Tile::Game(id) => self.game(id).and_then(|game| game.icon.as_ref()),
        }?;
        self.edi.icon(path)
    }

    fn tile_icon(&self, tile: &Tile, size: f32, cx: &Context<Self>) -> AnyElement {
        match tile {
            Tile::Source(source) => match self.tile_image(tile) {
                Some(image) => image_icon(image, size),
                None => kind_icon(source.kind, size),
            },
            Tile::Game(id) => match self.game(id) {
                Some(game) => self.edi_icon(game, size, cx),
                None => kind_icon(SourceKind::Edi, size),
            },
        }
    }

    /// Whether connecting a source of `kind` starts its program first.
    fn starts_program(&self, kind: SourceKind) -> bool {
        match kind {
            SourceKind::Mpv => self.mpv_source.auto_start(),
            #[cfg(unix)]
            SourceKind::Web => true,
            _ => false,
        }
    }

    /// Whether EDI plays the game `id`.
    fn game_playing(&self, id: &str) -> bool {
        self.current_kind() == Some(SourceKind::Edi) && self.edi.active_game_id() == Some(id)
    }

    fn summary(&self, tile: &Tile, cx: &App) -> Option<Summary> {
        Some(match tile {
            Tile::Source(source) => {
                if matches!(
                    source.kind,
                    SourceKind::IntifaceRelay
                        | SourceKind::VirtualSerial
                        | SourceKind::TcodeNetwork
                ) {
                    return Some(Summary {
                        tile: tile.clone(),
                        name: self.source_label(*source),
                        detail: if source.kind == SourceKind::VirtualSerial {
                            self.inputs.serial_status()
                        } else {
                            self.inputs.relay_status()
                        }
                        .into(),
                        error: false,
                        connection: Connection::Disconnected,
                        action: Action::SetUp,
                        blocked: false,
                        auto_connect: None,
                        starting: false,
                    });
                }
                let source = *source;
                let current = self.current_source == Some(source);
                let starting = self.launching(source);
                let connection = if current {
                    self.connection
                } else {
                    Connection::Disconnected
                };
                let action = if starting || (current && self.can_cancel_source_connection()) {
                    Action::Cancel
                } else if connection == Connection::Connected {
                    Action::Disconnect
                } else if connection.busy() {
                    Action::Busy(connection)
                } else if !self.source_can_connect(source, cx) {
                    Action::SetUp
                } else if self.starts_program(source.kind) || self.launch_plan(source, cx).is_some()
                {
                    Action::Launch
                } else {
                    Action::Connect
                };
                let role = kind_role(source.kind);
                // A renamed source still says what it is.
                let detail = if let Some(site) = self.ive_script_source(source) {
                    tr().msg_source_ive_script_from(&site).into()
                } else if self.source_names.contains_key(&source) {
                    format!("{} · {role}", source.kind.title()).into()
                } else {
                    role.into()
                };
                Summary {
                    tile: tile.clone(),
                    name: self.source_label(source),
                    detail,
                    error: false,
                    connection,
                    action,
                    blocked: !current && self.connection.busy(),
                    auto_connect: self.source_auto_connect(source),
                    starting,
                }
            }
            Tile::Game(id) => {
                let game = self.game(id)?;
                let playing = self.game_playing(id);
                let connection = if playing {
                    self.connection
                } else {
                    Connection::Disconnected
                };
                let action = match connection {
                    Connection::Connected => Action::Disconnect,
                    Connection::Connecting | Connection::Disconnecting => Action::Busy(connection),
                    Connection::Disconnected => Action::Launch,
                };
                let (detail, error) = self.edi_game_detail(game);
                Summary {
                    tile: tile.clone(),
                    name: game.name.clone().into(),
                    detail: detail.into(),
                    error,
                    connection,
                    action,
                    blocked: !playing && self.connection.busy(),
                    auto_connect: None,
                    starting: false,
                }
            }
        })
    }

    /// The main button of `tile`: launches or connects it, or disconnects it.
    fn tile_action(&mut self, tile: &Tile, window: &mut Window, cx: &mut Context<Self>) {
        let Some(summary) = self.summary(tile, cx) else {
            return;
        };
        match (summary.action, tile) {
            (Action::SetUp, _) => self.edit_tile(tile.clone(), window, cx),
            (Action::Launch, Tile::Game(_)) => self.launch_tile(tile, window, cx),
            (Action::Disconnect, Tile::Game(_)) => self.disconnect_source(None, window, cx),
            (Action::Busy(_), _) | (_, Tile::Game(_)) => {}
            (_, Tile::Source(source)) if self.launching(*source) => self.cancel_launch(cx),
            (Action::Launch, Tile::Source(source))
                if let Some(launch) = self.launch_plan(*source, cx) =>
            {
                self.modern.follow_selection(*source);
                self.launch_source(*source, launch, window, cx);
            }
            (_, Tile::Source(source)) => {
                // Connecting another source replaces the connected one. Open
                // settings follow, since they show the selected source.
                self.selected_source = *source;
                self.modern.follow_selection(*source);
                self.toggle_connect(window, cx);
            }
        }
        cx.notify();
    }

    /// Starts `tile` and connects it without asking: a game launches and
    /// EDI plays it, and a source connects, starting MPV or a browser first.
    /// A connected source stays connected.
    fn launch_tile(&mut self, tile: &Tile, window: &mut Window, cx: &mut Context<Self>) {
        match tile {
            Tile::Game(id) => {
                if self.game(id).is_none() {
                    return;
                }
                self.note_launched_game(id);
                self.launch_edi_game(id.clone(), window, cx);
            }
            Tile::Source(source) => {
                if self.connection.busy()
                    || self.current_source == Some(*source)
                    || self.launching(*source)
                {
                    return;
                }
                self.tile_action(tile, window, cx);
            }
        }
    }

    /// Shows the name and settings of `tile` in the side sheet.
    fn edit_tile(&mut self, tile: Tile, window: &mut Window, cx: &mut Context<Self>) {
        match &tile {
            Tile::Source(source) => {
                self.close_edi_editor(cx);
                self.selected_source = *source;
            }
            Tile::Game(id) => self.open_edi_editor(id, window, cx),
        }
        // An app installed meanwhile is found when its settings open.
        launch::forget_defaults();
        self.modern.editing = Some(tile);
        self.keep_name_field(window, cx);
        // An open sheet shows the new tile in place.
        if self.modern.sheet != Some(Sheet::Tile) {
            self.open_sheet(Sheet::Tile, window, cx);
        }
        cx.notify();
    }

    /// Lets the user pick an image file to show as the icon of `tile`.
    fn choose_tile_icon(&mut self, tile: Tile, window: &Window, cx: &mut Context<Self>) {
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr().msg_ui_tile_choose_icon().into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let path = match prompt.await {
                Ok(Ok(Some(paths))) => match paths.into_iter().next() {
                    Some(path) => path,
                    None => return,
                },
                Ok(Ok(None)) => return,
                result => {
                    let _ = this.update(cx, |this, cx| {
                        let message = tr().msg_ui_file_picker_failed(format!("{result:?}"));
                        this.errors.report(message.into());
                        cx.notify();
                    });
                    return;
                }
            };
            // Check the file before it replaces the icon.
            let image = cx
                .background_executor()
                .spawn({
                    let path = path.clone();
                    async move { decode_icon(&path) }
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                let Some(image) = image else {
                    let message = tr().msg_ui_tile_icon_unreadable(path.display().to_string());
                    this.errors.report(message.into());
                    cx.notify();
                    return;
                };
                this.edi.remember_icon(path.clone(), image);
                this.set_tile_icon(&tile, Some(path), cx);
            });
        })
        .detach();
    }

    /// Shows the image file `icon` for `tile`; without one, its own icon.
    fn set_tile_icon(&mut self, tile: &Tile, icon: Option<PathBuf>, cx: &mut Context<Self>) {
        match tile {
            Tile::Source(source) => {
                match icon {
                    Some(icon) => self.source_icons.insert(*source, icon),
                    None => self.source_icons.remove(source),
                };
                cx.notify();
            }
            Tile::Game(id) => self.set_edi_game_icon(id, icon, cx),
        }
    }

    /// Edits `tile` with its name field focused.
    fn rename_tile(&mut self, tile: Tile, window: &mut Window, cx: &mut Context<Self>) {
        self.edit_tile(tile, window, cx);
        if let Some(field) = &self.modern.name_field {
            field.input.update(cx, |input, cx| input.focus(window, cx));
            // Typing replaces the whole name, as when renaming a file.
            window.dispatch_action(Box::new(gpui_component::input::SelectAll), cx);
        }
    }

    /// Forgets the edited tile once its sheet has closed.
    pub(super) fn end_tile_edit(&mut self, cx: &mut Context<Self>) {
        self.close_edi_editor(cx);
        self.modern.editing = None;
        self.modern.name_field = None;
        self.modern.launch_field = None;
        cx.notify();
    }

    /// Keeps the name field on the edited tile, which may have changed
    /// through the top bar's source picker.
    fn keep_name_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.keep_launch_field(window, cx);
        let Some(tile) = self.modern.editing.clone() else {
            self.modern.name_field = None;
            return;
        };
        if self
            .modern
            .name_field
            .as_ref()
            .is_some_and(|field| field.tile == tile)
        {
            return;
        }
        let placeholder = match &tile {
            Tile::Source(source) => default_label(*source),
            Tile::Game(_) => tr().msg_ui_tile_game_name_placeholder().into(),
        };
        let name = self.tile_name(&tile);
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(name)
                .placeholder(placeholder)
        });
        let renamed = tile.clone();
        let changes = cx.subscribe_in(&input, window, move |this, input, event, _, cx| {
            if matches!(event, InputEvent::Change) {
                let name = input.read(cx).value().to_string();
                match &renamed {
                    Tile::Source(source) => this.rename_source(*source, &name, cx),
                    Tile::Game(id) => this.rename_edi_game(id, &name, cx),
                }
            }
        });
        self.modern.name_field = Some(NameField {
            tile,
            input,
            _changes: changes,
        });
    }

    /// Keeps the launch command field on the edited source.
    fn keep_launch_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let source = match self.modern.editing {
            Some(Tile::Source(source)) if launch::has_launch_command(source.kind) => source,
            _ => {
                self.modern.launch_field = None;
                return;
            }
        };
        if self
            .modern
            .launch_field
            .as_ref()
            .is_some_and(|field| field.source == source)
        {
            return;
        }
        let command = self
            .source_launch
            .get(&source)
            .map(|launch| launch.command.clone())
            .unwrap_or_default();
        let placeholder: SharedString = match launch::default_launch(source.kind) {
            Some(Launch::Command(template)) => template.into(),
            Some(Launch::Page(page)) => tr().msg_ui_launch_opens_page(&page).into(),
            None => tr().msg_ui_launch_command_placeholder().into(),
        };
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(command)
                .placeholder(placeholder)
        });
        let changes = cx.subscribe_in(&input, window, move |this, input, event, _, cx| {
            if matches!(event, InputEvent::Change) {
                let command = input.read(cx).value().trim().to_owned();
                this.change_source_launch(source, |launch| launch.command = command, cx);
            }
        });
        self.modern.launch_field = Some(LaunchField {
            source,
            input,
            _changes: changes,
        });
    }

    /// Changes how `source` launches. A launch left at its default is not
    /// saved, so it follows the app found later.
    fn change_source_launch(
        &mut self,
        source: SourceId,
        change: impl FnOnce(&mut SourceLaunch),
        cx: &mut Context<Self>,
    ) {
        let launch = self.source_launch.entry(source).or_default();
        change(launch);
        if *launch == SourceLaunch::default() {
            self.source_launch.remove(&source);
        }
        cx.notify();
    }

    fn remove_tile(&mut self, tile: &Tile, window: &mut Window, cx: &mut Context<Self>) {
        match tile {
            Tile::Source(source) => self.confirm_remove_source(*source, window, cx),
            Tile::Game(id) => {
                let id = id.clone();
                self.confirm_removal(
                    tr().msg_ui_game_remove_title(self.tile_name(tile)),
                    tr().msg_ui_game_remove_body(),
                    window,
                    cx,
                    move |this, window, cx| {
                        this.remove_edi_game(&id, cx);
                        if this.game(&id).is_none()
                            && this.modern.editing == Some(Tile::Game(id.clone()))
                            && this.modern.sheet == Some(Sheet::Tile)
                        {
                            this.close_sheet(window, cx);
                        }
                    },
                );
            }
        }
    }

    /// The actions of `summary` for its context menu and its More button.
    fn tile_menu(&self, summary: &Summary, cx: &mut Context<Self>) -> MenuBuilder {
        type Run = fn(&mut Player, &Tile, &mut Window, &mut Context<Player>);
        let owner = cx.entity().downgrade();
        let tile = summary.tile.clone();
        let action = summary.action;
        let enabled = summary.enabled();
        let auto_connect = summary.auto_connect;
        let custom_icon = match &tile {
            Tile::Source(source) => self.source_icons.contains_key(source),
            Tile::Game(_) => true,
        };
        Rc::new(move |menu, _, _| {
            let tr = tr();
            let remove = match &tile {
                Tile::Game(_) => tr.msg_ui_tile_remove_from_library_ellipsis(),
                Tile::Source(source) if source.index == 0 => tr.msg_ui_tile_remove_from_sources(),
                Tile::Source(_) => tr.msg_ui_tile_remove_ellipsis(),
            };
            let item = |label: String, run: Run| {
                let owner = owner.clone();
                let tile = tile.clone();
                PopupMenuItem::new(label).on_click(move |_, window, cx| {
                    let _ = owner.update(cx, |this, cx| run(this, &tile, window, cx));
                })
            };
            let mut menu = menu.item(
                item(action.label(), |this, tile, window, cx| {
                    this.tile_action(tile, window, cx);
                })
                .disabled(!enabled),
            );
            if matches!(tile, Tile::Game(_)) && action != Action::Launch {
                menu = menu.item(
                    item(tr.msg_ui_tile_launch_again(), |this, tile, window, cx| {
                        this.launch_tile(tile, window, cx);
                    })
                    .disabled(!enabled),
                );
            }
            menu = menu
                .separator()
                .item(item(
                    tr.msg_ui_tile_edit_settings(),
                    |this, tile, window, cx| {
                        this.edit_tile(tile.clone(), window, cx);
                    },
                ))
                .item(item(tr.msg_ui_tile_rename(), |this, tile, window, cx| {
                    this.rename_tile(tile.clone(), window, cx);
                }))
                .item(item(
                    tr.msg_ui_tile_change_icon_ellipsis(),
                    |this, tile, window, cx| {
                        this.choose_tile_icon(tile.clone(), window, cx);
                    },
                ));
            // A game's own icon is found again, so it is always offered.
            if custom_icon {
                menu = menu.item(item(tr.msg_ui_tile_default_icon(), |this, tile, _, cx| {
                    this.set_tile_icon(tile, None, cx);
                }));
            }
            if let (Some(automatic), Tile::Source(source)) = (auto_connect, &tile) {
                let owner = owner.clone();
                let source = *source;
                menu = menu.item(
                    PopupMenuItem::new(tr.msg_ui_tile_connect_automatically())
                        .checked(automatic)
                        .on_click(move |_, _, cx| {
                            let _ = owner.update(cx, |this, cx| {
                                this.change_source_auto_connect(source, Some(!automatic), cx);
                            });
                        }),
                );
            }
            menu.separator()
                .item(item(remove, |this, tile, window, cx| {
                    this.remove_tile(tile, window, cx);
                }))
        })
    }

    /// The kinds the Add menu offers: every source that is not listed, and
    /// further sources of a listed kind when the settings allow them. Games
    /// are added by their folder.
    fn add_source_menu(&self, cx: &mut Context<Self>) -> MenuBuilder {
        let owner = cx.entity().downgrade();
        let hidden: Vec<SourceKind> = SourceKind::ALL
            .into_iter()
            .filter(|&kind| kind != SourceKind::Edi && !self.source_is_visible(kind.into()))
            .collect();
        let more: Vec<SourceKind> = SourceKind::ALL
            .into_iter()
            .filter(|&kind| {
                self.funlink.settings.manual_services
                    && kind.has_instances()
                    && self.source_is_visible(kind.into())
            })
            .collect();
        Rc::new(move |mut menu, _, _| {
            let tr = tr();
            let add = |kind: SourceKind, label: String| {
                let owner = owner.clone();
                PopupMenuItem::new(label).on_click(move |_, window, cx| {
                    let _ = owner.update(cx, |this, cx| {
                        // A new source usually needs its address first.
                        if let Some(source) = this.add_source(kind, window, cx) {
                            this.edit_tile(Tile::Source(source), window, cx);
                        }
                    });
                })
            };
            for &kind in &hidden {
                menu = menu.item(add(kind, format!("{} · {}", kind.title(), kind_role(kind))));
            }
            if !hidden.is_empty() && !more.is_empty() {
                menu = menu.separator();
            }
            for &kind in &more {
                menu = menu.item(add(kind, tr.msg_ui_source_add_another(kind.title())));
            }
            if hidden.is_empty() && more.is_empty() {
                menu =
                    menu.item(PopupMenuItem::new(tr.msg_ui_source_add_none_left()).disabled(true));
            }
            let owner = owner.clone();
            menu.separator().item(
                PopupMenuItem::new(tr.msg_ui_source_add_edi_game()).on_click(
                    move |_, window, cx| {
                        let _ = owner.update(cx, |this, cx| this.choose_edi_game(window, cx));
                    },
                ),
            )
        })
    }

    /// Every listed source and every EDI game as a tile; the edited one's
    /// settings are in the side sheet.
    pub(super) fn source_page(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        // Settings close when their tile is gone, when another source was
        // selected elsewhere, such as by launching a game, or when their
        // sheet is gone, such as after switching interfaces.
        let stale = self.modern.editing.as_ref().is_some_and(|tile| {
            !self.tile_present(tile)
                || matches!(tile, Tile::Source(source) if *source != self.selected_source)
                || self.modern.shown != Some(Sheet::Tile)
        });
        if stale {
            self.end_tile_edit(cx);
        }
        self.keep_name_field(window, cx);
        if !cx.has_active_drag() {
            self.modern.dragging = None;
        }
        let scheme = Style::get(cx).scheme;
        let sources: Vec<Tile> = self
            .source_tabs
            .iter()
            .filter(|source| source.kind != SourceKind::Edi)
            .map(|&source| Tile::Source(source))
            .collect();
        let games: Vec<Tile> = self
            .edi
            .settings
            .games
            .iter()
            .map(|game| Tile::Game(game.id.clone()))
            .collect();
        let shown: Vec<Tile> = sources.iter().chain(&games).cloned().collect();
        let now = Instant::now();
        if let Some(before) = self.modern.shown_tiles.replace(shown.clone()) {
            let added = shown.iter().filter(|tile| !before.contains(tile));
            self.modern
                .entering
                .extend(added.map(|tile| (tile.clone(), now)));
        }
        self.modern
            .entering
            .retain(|(_, since)| now.saturating_duration_since(*since) < motion::MEDIUM4);
        // Tiles move to their new places when one is added or removed.
        let layout = {
            let mut hasher = DefaultHasher::new();
            shown.hash(&mut hasher);
            hasher.finish()
        };
        let glide =
            |id: ElementId, tile: AnyElement| Glide::new(id, layout, tile).into_any_element();
        let tr = tr();
        let mut apps: Vec<AnyElement> = sources
            .iter()
            .filter_map(|tile| {
                let element = self.tile(tile, window, cx)?;
                Some(glide(tile.element_id("modern-tile-glide"), element))
            })
            .collect();
        apps.push(glide(
            "modern-add-source-glide".into(),
            self.add_tile(
                "modern-add-source-tile",
                tr.msg_ui_source_add(),
                tr.msg_ui_source_add_detail(),
                cx,
            )
            .dropdown_menu({
                let menu = self.add_source_menu(cx);
                move |popup, window, cx| menu(popup, window, cx)
            })
            .into_any_element(),
        ));
        let mut library: Vec<AnyElement> = games
            .iter()
            .filter_map(|tile| {
                let element = self.tile(tile, window, cx)?;
                Some(glide(tile.element_id("modern-tile-glide"), element))
            })
            .collect();
        library.push(glide(
            "modern-add-game-glide".into(),
            self.add_tile(
                "modern-add-game-tile",
                tr.msg_ui_game_add(),
                if self.edi_adding() {
                    tr.msg_ui_game_add_searching()
                } else {
                    tr.msg_ui_game_add_detail()
                },
                cx,
            )
            .on_click(cx.listener(|this, _, window, cx| this.choose_edi_game(window, cx)))
            .into_any_element(),
        ));
        let (app_count, game_count) = (sources.len(), games.len());
        let grid = |id: &'static str, label: String, tiles: Vec<AnyElement>| {
            div()
                .id(id)
                .role(gpui::Role::List)
                .aria_label(label)
                .flex()
                .flex_wrap()
                .gap(px(TILE_GAP))
                .children(tiles)
        };
        let tiles = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(section_label(tr.msg_ui_source_apps(), cx))
            .child(self.arrangeable(
                grid("modern-source-apps", tr.msg_ui_source_apps(), apps),
                false,
                app_count,
                cx,
            ))
            .child(Glide::new(
                "modern-games-label-glide",
                layout,
                section_label(tr.msg_ui_source_games(), cx).mt(px(8.0)),
            ))
            .child(self.arrangeable(
                grid("modern-source-games", tr.msg_ui_source_games(), library),
                true,
                game_count,
                cx,
            ));
        let add = material::button(
            "modern-add-source",
            ButtonKind::Filled,
            tr.msg_ui_source_add(),
            Some(Icon::new(IconName::Plus)),
            cx,
        )
        .dropdown_menu_with_anchor(gpui::Anchor::TopRight, {
            let menu = self.add_source_menu(cx);
            move |popup, window, cx| menu(popup, window, cx)
        });
        div()
            .id("modern-source-page")
            .flex()
            .flex_col()
            .gap(px(8.0))
            .rounded(shape::MEDIUM)
            .drag_over::<gpui::ExternalPaths>(move |style, _, _, _| {
                style.bg(scheme.primary.hsla().opacity(0.06))
            })
            .on_drop(cx.listener(|this, paths: &gpui::ExternalPaths, _, cx| {
                this.add_edi_games(paths.paths().to_vec(), cx);
            }))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.0))
                    .child(page_header(tr.msg_ui_source_page_title(), cx))
                    .child(div().flex_1())
                    .child(
                        material::button(
                            "modern-source-common",
                            ButtonKind::Text,
                            tr.msg_ui_source_settings(),
                            Some(Icon::new(IconName::Settings2)),
                            cx,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_sheet(Sheet::Source, window, cx)
                        })),
                    )
                    .child(add),
            )
            .child(
                Type::BodyMedium
                    .apply(div())
                    .text_color(scheme.on_surface_variant.hsla())
                    .child(tr.msg_ui_source_page_help()),
            )
            .child(tiles)
    }

    /// One app or game: its icon, name and state, its main button, and its
    /// pen and More buttons. A double click or Enter launches it, F2 renames
    /// it, Delete removes it, and a right click offers every action.
    fn tile(&self, tile: &Tile, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let summary = self.summary(tile, cx)?;
        let style = Style::get(cx);
        let scheme = style.scheme;
        let editing = self.modern.editing.as_ref() == Some(tile);
        let focus = window
            .use_keyed_state(tile.element_id("modern-tile-focus"), cx, |_, cx| {
                cx.focus_handle().tab_stop(true)
            })
            .read(cx)
            .clone();
        let name = summary.name.clone();
        let context = self.tile_menu(&summary, cx);
        let more = context.clone();
        let (clicked, pressed, edited, acted) =
            (tile.clone(), tile.clone(), tile.clone(), tile.clone());
        let own_focus = focus.clone();
        // The game EDI plays stands out from the rest of the library.
        let selected =
            matches!(tile, Tile::Game(id) if self.edi.active_game_id() == Some(id.as_str()));
        let container = if selected {
            scheme.secondary_container.hsla()
        } else {
            style.container(1)
        };
        let ink = scheme.on_surface_variant.hsla();
        let lifted = cx.has_active_drag() && self.modern.dragging.as_ref() == Some(tile);
        let preview = TilePreview {
            name: name.clone(),
            kind: match tile {
                Tile::Source(source) => Some(source.kind),
                Tile::Game(_) => None,
            },
            image: self.tile_image(tile),
        };
        // An added tile fades in and settles into the place the Add tile
        // leaves.
        let entrance = self
            .modern
            .entering
            .iter()
            .find(|(entering, _)| entering == tile)
            .filter(|_| !cx.reduce_motion())
            .map(|(_, since)| {
                let progress = since.elapsed().as_secs_f32() / motion::MEDIUM4.as_secs_f32();
                motion::emphasized_decelerate()(progress.min(1.0))
            });
        if entrance.is_some() {
            window.request_animation_frame();
        }
        Some(
            div()
                .id(tile.element_id("modern-source-tile"))
                .track_focus(&focus)
                .role(gpui::Role::ListItem)
                .aria_label(tr().msg_ui_tile_aria(name.clone(), summary.status()))
                .when(selected, |tile| tile.aria_selected(true))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .w(px(TILE_WIDTH))
                .min_h(px(TILE_HEIGHT))
                .when_some(entrance, |tile, shown| {
                    tile.opacity(shown)
                        .relative()
                        .top(px(TILE_RISE * (1.0 - shown)))
                })
                // The dragged tile leaves a faint copy where it will land.
                .when(lifted, |tile| tile.opacity(0.38))
                .p(px(12.0))
                .rounded(shape::MEDIUM)
                .bg(container)
                .border_2()
                .border_color(if editing || selected {
                    scheme.primary.hsla()
                } else {
                    scheme.outline_variant.hsla().opacity(0.5)
                })
                .focus_visible(|tile| tile.border_color(scheme.primary.hsla()))
                .hover(move |tile| {
                    tile.bg(material::layer(container, scheme.on_surface.hsla(), 0.05))
                })
                .cursor_pointer()
                .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                    if event.click_count() >= 2 {
                        this.launch_tile(&clicked, window, cx);
                    } else if this.modern.sheet == Some(Sheet::Tile) {
                        // An open settings sheet follows the clicked tile.
                        this.edit_tile(clicked.clone(), window, cx);
                    }
                }))
                .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                    // Keys typed into a button or field inside belong to it.
                    if !own_focus.is_focused(window) {
                        return;
                    }
                    match event.keystroke.key.as_str() {
                        "enter" => this.launch_tile(&pressed, window, cx),
                        "f2" => this.rename_tile(pressed.clone(), window, cx),
                        "delete" => this.remove_tile(&pressed, window, cx),
                        _ => return,
                    }
                    cx.stop_propagation();
                }))
                .child(
                    div()
                        .flex()
                        .items_start()
                        .gap(px(2.0))
                        .child(self.tile_icon(tile, TILE_ICON, cx))
                        .child(div().flex_1())
                        .child(
                            material::icon_button(
                                tile.element_id("modern-edit-tile"),
                                Icon::default().path("rfp/pencil.svg"),
                                tr().msg_ui_tile_edit(name.clone()),
                                editing,
                                cx,
                            )
                            .on_click(cx.listener(
                                move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.edit_tile(edited.clone(), window, cx);
                                },
                            )),
                        )
                        .child(
                            // The menu's own click must not reach the tile.
                            div()
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .child(
                                    material::icon_button(
                                        tile.element_id("modern-tile-more"),
                                        IconName::Ellipsis,
                                        tr().msg_ui_tile_more(name.clone()),
                                        false,
                                        cx,
                                    )
                                    .dropdown_menu(move |menu, window, cx| more(menu, window, cx)),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .min_w_0()
                        .child(
                            Type::TitleSmall
                                .apply(div())
                                .min_w_0()
                                .truncate()
                                .text_color(scheme.on_surface.hsla())
                                .child(name.clone()),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .text_color(ink)
                                .child(status_dot(connection_color(summary.connection, &style)))
                                .child(Type::LabelMedium.apply(div()).child(summary.status())),
                        )
                        .child({
                            let detail = summary.detail.clone();
                            Type::BodySmall
                                .apply(div())
                                .id(tile.element_id("modern-tile-detail"))
                                .min_w_0()
                                .truncate()
                                .text_color(if summary.error {
                                    scheme.error.hsla()
                                } else {
                                    ink
                                })
                                .child(summary.detail.clone())
                                // A long detail, such as a script's site, is cut.
                                .tooltip(move |window, cx| {
                                    gpui_component::tooltip::Tooltip::new(detail.clone())
                                        .build(window, cx)
                                })
                        }),
                )
                .child(div().flex_1())
                .child(
                    self.action_button(&summary, "modern-tile-action", cx)
                        .w_full()
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.tile_action(&acted, window, cx);
                        })),
                )
                .on_drag(TileDrag(tile.clone()), move |_, _, _, cx| {
                    let preview = preview.clone();
                    cx.new(|_| preview)
                })
                .context_menu(move |menu, window, cx| context(menu, window, cx))
                .into_any_element(),
        )
    }

    /// Lets the tiles of one section, the apps or the games, be dragged
    /// into a new order: the dragged tile takes the place under the pointer
    /// and the others make way for it.
    fn arrangeable(
        &self,
        grid: Stateful<Div>,
        games: bool,
        count: usize,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        grid.on_drag_move::<TileDrag>(cx.listener(
            move |this, event: &DragMoveEvent<TileDrag>, _, cx| {
                let tile = event.drag(cx).0.clone();
                if matches!(tile, Tile::Game(_)) != games
                    || !event.bounds.contains(&event.event.position)
                {
                    return;
                }
                // Tiles share one size, so the slot under the pointer
                // follows from the grid's own bounds, which stay put while
                // the tiles glide.
                let offset = event.event.position - event.bounds.origin;
                let (column_width, row_height) = (TILE_WIDTH + TILE_GAP, TILE_HEIGHT + TILE_GAP);
                let columns =
                    ((f32::from(event.bounds.size.width) + TILE_GAP) / column_width).max(1.0);
                let column = (f32::from(offset.x) / column_width).min(columns - 1.0);
                let row = f32::from(offset.y) / row_height;
                let slot = row.floor() * columns.floor() + column.floor();
                let index = (slot as usize).min(count.saturating_sub(1));
                this.modern.dragging = Some(tile.clone());
                if this.move_tile(&tile, index) {
                    cx.notify();
                }
            },
        ))
        .on_drop(cx.listener(|this, _: &TileDrag, _, cx| {
            this.modern.dragging = None;
            cx.notify();
        }))
    }

    /// Moves `tile` to `index` among the tiles of its section, and tells
    /// whether it moved.
    fn move_tile(&mut self, tile: &Tile, index: usize) -> bool {
        match tile {
            Tile::Source(source) => {
                // EDI is listed without a tile; it keeps its place.
                let mut tiles: Vec<SourceId> = self
                    .source_tabs
                    .iter()
                    .copied()
                    .filter(|listed| listed.kind != SourceKind::Edi)
                    .collect();
                let Some(from) = tiles.iter().position(|listed| listed == source) else {
                    return false;
                };
                if from == index {
                    return false;
                }
                tiles.remove(from);
                self.source_tabs.retain(|listed| listed != source);
                let position = |listed: &SourceId| {
                    self.source_tabs
                        .iter()
                        .position(|tab| tab == listed)
                        .unwrap_or(self.source_tabs.len())
                };
                let at = match tiles.get(index) {
                    Some(next) => position(next),
                    None => tiles
                        .last()
                        .map_or(self.source_tabs.len(), |last| position(last) + 1),
                };
                self.source_tabs.insert(at, *source);
                self.sources_arranged = true;
            }
            Tile::Game(id) => {
                let games = &mut self.edi.settings.games;
                let Some(from) = games.iter().position(|game| game.id == *id) else {
                    return false;
                };
                let index = index.min(games.len() - 1);
                if from == index {
                    return false;
                }
                let game = games.remove(from);
                games.insert(index, game);
            }
        }
        true
    }

    /// The icon of the edited tile, which picks a new one: a pen badge on
    /// its corner says so.
    fn icon_button(&self, tile: &Tile, cx: &mut Context<Self>) -> Button {
        let scheme = Style::get(cx).scheme;
        let chosen = tile.clone();
        Button::new("modern-tile-editor-icon")
            .custom(
                ButtonCustomVariant::new(cx)
                    .color(gpui::transparent_black())
                    .foreground(scheme.on_surface.hsla())
                    .hover(scheme.on_surface.hsla().opacity(0.08))
                    .active(scheme.on_surface.hsla().opacity(0.10)),
            )
            .size(px(48.0))
            .p(px(4.0))
            .flex_shrink_0()
            .rounded(px(12.0))
            .accessibility_label(tr().msg_ui_tile_change_icon())
            .tooltip(tr().msg_ui_tile_change_icon())
            .child(
                div()
                    .relative()
                    .child(self.tile_icon(tile, 40.0, cx))
                    .child(
                        div()
                            .absolute()
                            .right(px(-2.0))
                            .bottom(px(-2.0))
                            .size(px(18.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .bg(scheme.primary_container.hsla())
                            .border_2()
                            .border_color(scheme.surface_container_low.hsla())
                            .child(
                                Icon::default()
                                    .path("rfp/pencil.svg")
                                    .size(px(10.0))
                                    .text_color(scheme.on_primary_container.hsla()),
                            ),
                    ),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.choose_tile_icon(chosen.clone(), window, cx);
            }))
    }

    fn action_button(&self, summary: &Summary, id: &str, cx: &App) -> Button {
        let action = summary.action;
        material::button(
            summary.tile.element_id(id),
            action.kind(),
            action.label(),
            Some(action.icon()),
            cx,
        )
        .accessibility_label(tr().msg_ui_tile_action_label(action.label(), summary.name.clone()))
        .when(summary.blocked, |button| {
            button.tooltip(tr().msg_ui_tile_wait_for_connection())
        })
        .m3_disabled(!summary.enabled(), cx)
    }

    /// A dashed tile that adds an app or a game.
    fn add_tile(&self, id: &'static str, label: String, detail: String, cx: &App) -> Button {
        let scheme = Style::get(cx).scheme;
        let ink = scheme.on_surface_variant.hsla();
        Button::new(id)
            .custom(
                ButtonCustomVariant::new(cx)
                    .color(gpui::transparent_black())
                    .foreground(ink)
                    .hover(scheme.on_surface.hsla().opacity(0.06))
                    .active(scheme.on_surface.hsla().opacity(0.10)),
            )
            .w(px(TILE_WIDTH))
            .h(px(TILE_HEIGHT))
            .rounded(shape::MEDIUM)
            .border_2()
            .border_dashed()
            .border_color(scheme.outline_variant.hsla())
            .accessibility_label(label.clone())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(6.0))
                    .px(px(12.0))
                    .text_center()
                    .child(Icon::new(IconName::Plus).size(px(24.0)).text_color(ink))
                    .child(
                        Type::LabelLarge
                            .apply(div())
                            .text_color(scheme.on_surface.hsla())
                            .child(label),
                    )
                    .child(Type::BodySmall.apply(div()).child(detail)),
            )
    }

    /// The side sheet's title and content for the edited tile: its name and
    /// every setting, with its main action and its removal.
    pub(super) fn tile_editor(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<(SharedString, Div)> {
        let tile = self.modern.editing.clone()?;
        let field = self
            .modern
            .name_field
            .as_ref()
            .filter(|field| field.tile == tile)?;
        let summary = self.summary(&tile, cx)?;
        let style = Style::get(cx);
        let scheme = style.scheme;
        let focused = field.input.read(cx).focus_handle(cx).is_focused(window);
        let serial_name =
            matches!(&tile, Tile::Source(source) if source.kind == SourceKind::VirtualSerial)
                .then(|| self.virtual_serial_name_field(window, cx));
        let settings = match &tile {
            Tile::Source(source) => {
                // The panels show the selected source.
                if *source != self.selected_source {
                    return None;
                }
                let actions = self.source_actions(cx);
                let toolbar = !actions.leading.is_empty() || !actions.trailing.is_empty();
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .when(toolbar, |settings| {
                        settings.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(4.0))
                                .children(actions.leading)
                                .child(div().flex_1())
                                .children(actions.trailing),
                        )
                    })
                    .child(if let Some(input) = &serial_name {
                        self.virtual_serial_controls(input, cx).into_any_element()
                    } else {
                        self.source_settings(window, cx).into_any_element()
                    })
                    .children(self.launch_section(*source, window, cx))
            }
            Tile::Game(id) => {
                let edi = SourceId::from(SourceKind::Edi);
                let owner = cx.entity().downgrade();
                let active = self.current_kind() == Some(SourceKind::Edi)
                    && self.connection != Connection::Disconnected;
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .children(self.edi_game_settings(id, window, cx))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .h(px(30.0))
                            .text_size(px(12.0))
                            .child(
                                div()
                                    .w(px(96.0))
                                    .flex_shrink_0()
                                    .child(tr().msg_ui_game_edi_port()),
                            )
                            .child(
                                div().w(px(72.0)).child(
                                    Input::new(self.edi_port_field())
                                        .small()
                                        .aria_label(tr().msg_ui_game_edi_port())
                                        .disabled(active),
                                ),
                            )
                            .child(
                                Type::BodySmall
                                    .apply(div())
                                    .min_w_0()
                                    .truncate()
                                    .text_color(scheme.on_surface_variant.hsla())
                                    .child(tr().msg_ui_game_edi_port_shared()),
                            ),
                    )
                    .when_some(self.source_auto_connect(edi), |settings, automatic| {
                        settings.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    Type::BodyMedium
                                        .apply(div())
                                        .flex_1()
                                        .child(tr().msg_ui_game_edi_auto_start()),
                                )
                                .child(
                                    Toggle::new(
                                        "modern-edi-auto-connect",
                                        tr().msg_ui_game_edi_auto_connect(),
                                        automatic,
                                    )
                                    .on_change(
                                        move |checked, _, _, cx| {
                                            let _ = owner.update(cx, |this, cx| {
                                                this.change_source_auto_connect(
                                                    edi,
                                                    Some(checked),
                                                    cx,
                                                );
                                            });
                                        },
                                    ),
                                ),
                        )
                    })
            }
        };
        let (acted, removed) = (tile.clone(), tile.clone());
        let title = summary.name.clone();
        let content = material::card(3, cx)
            .flex()
            .flex_col()
            .gap(px(12.0))
            .p(px(12.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(self.icon_button(&tile, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h(px(36.0))
                            .px(px(10.0))
                            .flex()
                            .items_center()
                            .rounded(px(4.0))
                            .border_1()
                            .border_color(if focused {
                                scheme.primary.hsla()
                            } else {
                                scheme.outline.hsla()
                            })
                            .child(
                                Input::new(&field.input)
                                    .appearance(false)
                                    .px_0()
                                    .text_size(px(15.0))
                                    .aria_label(tr().msg_ui_tile_name()),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .text_color(scheme.on_surface_variant.hsla())
                    .child(status_dot(connection_color(summary.connection, &style)))
                    .child(Type::LabelMedium.apply(div()).child(summary.status()))
                    .child(
                        Type::BodySmall
                            .apply(div())
                            .min_w_0()
                            .truncate()
                            .text_color(if summary.error {
                                scheme.error.hsla()
                            } else {
                                scheme.on_surface_variant.hsla()
                            })
                            .child(format!("· {}", summary.detail)),
                    ),
            )
            .child(settings)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .pt(px(4.0))
                    .child(
                        material::button(
                            "modern-remove-tile",
                            ButtonKind::Text,
                            match tile {
                                Tile::Game(_) => tr().msg_ui_tile_remove_from_library(),
                                Tile::Source(_) => tr().msg_common_remove(),
                            },
                            Some(Icon::default().path("rfp/trash-can-outline.svg")),
                            cx,
                        )
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                this.remove_tile(&removed, window, cx);
                            },
                        )),
                    )
                    .child(div().flex_1())
                    .child(
                        self.action_button(&summary, "modern-editor-action", cx)
                            .when(serial_name.is_some(), |button| {
                                button.m3_disabled(!self.can_apply_virtual_serial_name(), cx)
                            })
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if let Some(input) = &serial_name {
                                    this.apply_virtual_serial_name(input, cx);
                                } else {
                                    this.tile_action(&acted, window, cx);
                                }
                            })),
                    ),
            );
        Some((title, content))
    }

    /// Whether launching `source` starts its app first, and with which
    /// command, for sources that connect to a separate app.
    fn launch_section(
        &self,
        source: SourceId,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let field = self
            .modern
            .launch_field
            .as_ref()
            .filter(|field| field.source == source)?;
        let scheme = Style::get(cx).scheme;
        let setting = self.source_launch.get(&source).cloned().unwrap_or_default();
        let focused = field.input.read(cx).focus_handle(cx).is_focused(window);
        let tr = tr();
        let hint = match (
            launch::default_launch(source.kind),
            setting.command.is_empty(),
        ) {
            (_, false) => tr.msg_ui_launch_hint_placeholders(),
            (Some(Launch::Page(_)), true) => tr.msg_ui_launch_hint_page(),
            (Some(Launch::Command(_)), true) => tr.msg_ui_launch_hint_command(),
            (None, true) => tr.msg_ui_launch_hint_missing(),
        };
        let owner = cx.entity().downgrade();
        Some(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .pt(px(8.0))
                .border_t_1()
                .border_color(scheme.outline_variant.hsla().opacity(0.6))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            Type::TitleSmall
                                .apply(div())
                                .flex_1()
                                .child(tr.msg_ui_launch_start_app()),
                        )
                        .child(
                            Toggle::new(
                                source.element_id("modern-launch-enabled"),
                                tr.msg_ui_launch_start_app(),
                                setting.enabled,
                            )
                            .on_change(move |enabled, _, _, cx| {
                                let _ = owner.update(cx, |this, cx| {
                                    this.change_source_launch(
                                        source,
                                        |launch| launch.enabled = enabled,
                                        cx,
                                    );
                                });
                            }),
                        ),
                )
                .child(
                    div()
                        .h(px(36.0))
                        .px(px(10.0))
                        .flex()
                        .items_center()
                        .rounded(px(4.0))
                        .border_1()
                        .border_color(if focused {
                            scheme.primary.hsla()
                        } else {
                            scheme.outline.hsla()
                        })
                        .when(!setting.enabled, |input| input.opacity(0.5))
                        .child(
                            Input::new(&field.input)
                                .appearance(false)
                                .px_0()
                                .text_size(px(13.0))
                                .disabled(!setting.enabled)
                                .aria_label(tr.msg_ui_launch_command()),
                        ),
                )
                .child(
                    Type::BodySmall
                        .apply(div())
                        .text_color(scheme.on_surface_variant.hsla())
                        .child(hint),
                ),
        )
    }

    /// Asks before `remove` deletes what `title` names.
    fn confirm_removal(
        &self,
        title: String,
        body: String,
        window: &mut Window,
        cx: &mut Context<Self>,
        remove: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let owner = cx.entity().downgrade();
        let remove = Rc::new(remove);
        window.open_modal(cx, move |dialog, _, cx| {
            let scheme = Style::get(cx).scheme;
            let owner = owner.clone();
            let remove = remove.clone();
            crate::app::ui::plugins::surface(
                dialog
                    .width(px(crate::app::ui::plugins::WIDTH))
                    .p(px(0.0))
                    .centered()
                    .close_button(false),
                cx,
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .p(px(16.0))
                    .child(
                        Type::HeadlineSmall
                            .apply(div())
                            .text_color(scheme.on_surface.hsla())
                            .child(title.clone()),
                    )
                    .child(
                        Type::BodyMedium
                            .apply(div())
                            .text_color(scheme.on_surface_variant.hsla())
                            .child(body.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap(px(8.0))
                            .pt(px(8.0))
                            .child(
                                material::button(
                                    "modern-remove-source-cancel",
                                    ButtonKind::Text,
                                    tr().msg_common_cancel(),
                                    None,
                                    cx,
                                )
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                            )
                            .child(
                                material::button(
                                    "modern-remove-source-confirm",
                                    ButtonKind::Danger,
                                    tr().msg_common_remove(),
                                    None,
                                    cx,
                                )
                                .on_click(move |_, window, cx| {
                                    window.close_dialog(cx);
                                    let _ = owner.update(cx, |this, cx| remove(this, window, cx));
                                }),
                            ),
                    ),
            )
        });
    }
}

impl Player {
    /// Removing an added source deletes its settings, so it asks first. The
    /// first source of a kind keeps its settings for when it is added again.
    fn confirm_remove_source(
        &mut self,
        source: SourceId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if source.index == 0 {
            self.remove_source(source, window, cx);
            return;
        }
        self.confirm_removal(
            tr().msg_ui_remove_title(self.source_label(source)),
            tr().msg_ui_source_remove_body(),
            window,
            cx,
            move |this, window, cx| this.remove_source(source, window, cx),
        );
    }

    pub(super) fn plugins_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(page_header(tr().msg_ui_page_plugins(), cx))
            .child(
                material::card(1, cx)
                    .p(px(8.0))
                    .child(self.plugin_strip.clone()),
            )
    }
}
