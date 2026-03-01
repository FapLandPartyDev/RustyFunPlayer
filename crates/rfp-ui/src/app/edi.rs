//! Desktop owner for the EDI source: the game library, its icons and launch
//! settings, and the session that answers games on `localhost`.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{
    AppContext, Context, Entity, FontWeight, IntoElement, PathPromptOptions, SharedString, Window,
    div, img, prelude::*, px, rgb,
};
use gpui_component::{
    Icon, Sizable,
    button::{Button, ButtonVariants},
    input::{Input, InputState},
    menu::{DropdownMenu, PopupMenuItem},
};
use rfp_adapters::sources::edi::{
    DEFAULT_PORT, EdiClient, EdiControl, EdiOptions, EdiSession, EdiStatus, Gallery, MUTED_VARIANT,
    gallery::{self, CONFIG_FILE},
    game::{EdiGame, unique_id},
    launch::{self, Host, LaunchRequest, Launcher},
    steam::{ProtonTool, Steam},
};
use serde::{Deserialize, Serialize};

use crate::i18n::tr;

use super::{
    Connection, Player, SourceSession,
    settings::{RangeProfile, SourceId, SourceKind},
    task_result,
    theme::{Palette, colors},
    widgets::{all_small_caps, field_label, overflow_scrollbar, toolbar_button},
};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct EdiSettings {
    pub visible: bool,
    pub auto_connect: bool,
    pub port: u16,
    pub games: Vec<EdiGame>,
    /// The ID of the game whose gallery plays.
    pub selected: Option<String>,
}

impl Default for EdiSettings {
    fn default() -> Self {
        Self {
            visible: false,
            auto_connect: false,
            port: DEFAULT_PORT,
            games: Vec::new(),
            selected: None,
        }
    }
}

/// What the library shows about a game's gallery.
#[derive(Clone, Debug, Default)]
struct GallerySummary {
    scenes: usize,
    variants: Vec<String>,
    error: Option<SharedString>,
}

/// Inputs for the expanded game's launch options.
#[derive(Debug)]
struct GameEditor {
    id: String,
    arguments: Entity<InputState>,
    command: Entity<InputState>,
}

pub(super) struct EdiPanel {
    pub settings: EdiSettings,
    pub status: Option<EdiStatus>,
    client: Option<EdiClient>,
    profile: PathBuf,
    port: Entity<InputState>,
    icons: HashMap<PathBuf, Option<Arc<gpui::Image>>>,
    loading_icons: HashSet<PathBuf>,
    galleries: HashMap<String, GallerySummary>,
    proton_tools: Option<Vec<ProtonTool>>,
    editor: Option<GameEditor>,
    adding: bool,
    /// The game list's scroll, which its scrollbar follows.
    list_scroll: gpui::ScrollHandle,
}

impl std::fmt::Debug for EdiPanel {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("EdiPanel")
            .field("settings", &self.settings)
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}

/// Whether `game` is the game in `root` with the gallery `config`, its
/// configuration or else its gallery folder. Two configurations are two games
/// even in one folder, such as two builds installed together, and a gallery
/// folder belongs to the configuration that names it.
pub(super) fn same_game(game: &EdiGame, root: &Path, config: &Path) -> bool {
    use super::funlink::game_key;
    let configuration = |path: &Path| {
        path.file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case(CONFIG_FILE))
    };
    let same = |one: &Path, other: &Path| one == other || game_key(one) == game_key(other);
    let holds = |configuration: &Path, folder: &Path| {
        gallery::config_gallery(configuration).is_some_and(|named| same(&named, folder))
    };
    match (configuration(&game.gallery), configuration(config)) {
        (true, true) => return same(&game.gallery, config),
        (false, true) => return holds(config, &game.gallery),
        (true, false) => return holds(&game.gallery, config),
        (false, false) => {}
    }
    game.root == root
        || game.gallery == config
        || game_key(&game.root) == game_key(root)
        || game_key(&game.gallery) == game_key(config)
}

fn can_detect_edi_script(game: &EdiGame) -> bool {
    game.launcher == Launcher::Automatic && game.script.is_none()
}

impl EdiPanel {
    pub fn new(
        mut settings: EdiSettings,
        profile: PathBuf,
        window: &mut Window,
        cx: &mut Context<Player>,
    ) -> Self {
        if settings.port == 0 {
            settings.port = DEFAULT_PORT;
        }
        if settings
            .selected
            .as_ref()
            .is_none_or(|id| !settings.games.iter().any(|game| &game.id == id))
        {
            settings.selected = settings.games.first().map(|game| game.id.clone());
        }
        let port = settings.port;
        Self {
            settings,
            status: None,
            client: None,
            profile,
            port: cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(port.to_string())
                    .validate(|text, _| {
                        text.is_empty() || text.parse::<u16>().is_ok_and(|port| port > 0)
                    })
            }),
            icons: HashMap::new(),
            loading_icons: HashSet::new(),
            galleries: HashMap::new(),
            proton_tools: None,
            editor: None,
            adding: false,
            list_scroll: gpui::ScrollHandle::new(),
        }
    }

    pub fn active_game_id(&self) -> Option<&str> {
        self.settings.selected.as_deref()
    }

    pub fn active_game(&self) -> Option<&EdiGame> {
        let id = self.active_game_id()?;
        self.settings.games.iter().find(|game| game.id == id)
    }

    /// Adds a discovered game unless the library has it, and returns its ID.
    pub(super) fn insert(&mut self, mut game: EdiGame) -> String {
        if let Some(known) = self
            .settings
            .games
            .iter()
            .find(|known| same_game(known, &game.root, &game.gallery))
        {
            return known.id.clone();
        }
        let games = &self.settings.games;
        game.id = unique_id(&game.name, |id| games.iter().any(|game| game.id == id));
        // The file may have changed since a removed game showed it.
        if let Some(icon) = &game.icon {
            self.icons.remove(icon);
        }
        let id = game.id.clone();
        self.settings.games.push(game);
        id
    }

    /// The library game in `root` or with the configuration `config`, also when
    /// it was added through other links or kept an older idea of its folder.
    pub(super) fn game_in(&self, root: &Path, config: &Path) -> Option<&EdiGame> {
        self.settings
            .games
            .iter()
            .find(|game| same_game(game, root, config))
    }

    /// The decoded image of the icon file `path`, once it has loaded.
    pub(super) fn icon(&self, path: &Path) -> Option<Arc<gpui::Image>> {
        self.icons.get(path).cloned().flatten()
    }

    /// Keeps the decoded image of the icon file `path`.
    pub(super) fn remember_icon(&mut self, path: PathBuf, image: Arc<gpui::Image>) {
        self.loading_icons.remove(&path);
        self.icons.insert(path, Some(image));
    }

    fn game_mut(&mut self, id: &str) -> Option<&mut EdiGame> {
        self.settings.games.iter_mut().find(|game| game.id == id)
    }

    /// Sets the port games call, as if typed into the port field.
    pub(super) fn set_port(&mut self, port: u16, window: &mut Window, cx: &mut Context<Player>) {
        self.settings.port = port;
        self.port.update(cx, |field, cx| {
            field.set_value(port.to_string(), window, cx)
        });
    }

    pub(super) fn port(&self, cx: &gpui::App) -> u16 {
        self.port
            .read(cx)
            .value()
            .trim()
            .parse()
            .ok()
            .filter(|port| *port > 0)
            .unwrap_or(self.settings.port)
    }

    pub fn saved_settings(&self, cx: &gpui::App) -> EdiSettings {
        let mut settings = self.settings.clone();
        settings.port = self.port(cx);
        if let Some(editor) = &self.editor
            && let Some(game) = settings.games.iter_mut().find(|game| game.id == editor.id)
        {
            game.arguments = editor.arguments.read(cx).value().trim().to_owned();
            game.command = editor.command.read(cx).value().trim().to_owned();
        }
        settings
    }

    /// Scripts written for the session, rebuilt on every connection.
    fn cache(&self, game: &str) -> PathBuf {
        #[cfg(target_os = "macos")]
        let cache = home_directory("Library/Caches/RustyFunPlayer");
        #[cfg(not(target_os = "macos"))]
        let cache = xdg_directory("XDG_CACHE_HOME", ".cache");
        cache
            .unwrap_or_else(|| self.profile.join("Cache"))
            .join("edi")
            .join(game)
    }

    /// Where the player keeps files it made, such as Wine prefixes.
    pub(super) fn data(&self) -> PathBuf {
        #[cfg(target_os = "macos")]
        let data = home_directory("Library/Application Support/RustyFunPlayer");
        #[cfg(not(target_os = "macos"))]
        let data =
            xdg_directory("XDG_DATA_HOME", ".local/share").map(|data| data.join("rustyfunplayer"));
        data.unwrap_or_else(|| self.profile.clone())
    }

    /// The Wine prefix of a game started through Proton or Wine.
    fn prefix(&self, game: &EdiGame) -> PathBuf {
        game.prefix
            .clone()
            .unwrap_or_else(|| self.data().join("proton").join(&game.id))
    }
}

/// The folder `relative` below the user's home folder.
#[cfg(target_os = "macos")]
fn home_directory(relative: &str) -> Option<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .map(|home| home.join(relative))
}

#[cfg(not(target_os = "macos"))]
fn xdg_directory(variable: &str, fallback: &str) -> Option<PathBuf> {
    std::env::var_os(variable)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .map(|home| home.join(fallback))
        })
        .map(|directory| directory.join("rustyfunplayer"))
        .map(|directory| {
            if variable == "XDG_DATA_HOME" {
                directory
                    .parent()
                    .map(Path::to_path_buf)
                    .unwrap_or(directory)
            } else {
                directory
            }
        })
}

/// Icons decode off the UI thread into small PNGs GPUI always renders.
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(super) fn decode_icon(path: &Path) -> Option<Arc<gpui::Image>> {
    use rfp_adapters::sources::edi::{icon::executable_icon, launch::is_windows_program};
    let bytes = if is_windows_program(path) {
        executable_icon(path).ok()??
    } else {
        std::fs::read(path).ok()?
    };
    let image = image::load_from_memory(&bytes).ok()?;
    let image = image.resize(64, 64, image::imageops::FilterType::Lanczos3);
    let mut png = std::io::Cursor::new(Vec::new());
    image.write_to(&mut png, image::ImageFormat::Png).ok()?;
    Some(Arc::new(gpui::Image::from_bytes(
        gpui::ImageFormat::Png,
        png.into_inner(),
    )))
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub(super) fn decode_icon(_: &Path) -> Option<Arc<gpui::Image>> {
    None
}

fn summarize(gallery: &Path) -> GallerySummary {
    match Gallery::load(gallery) {
        Ok(gallery) => GallerySummary {
            scenes: gallery.definitions.len(),
            variants: gallery.variants,
            error: None,
        },
        Err(error) => GallerySummary {
            error: Some(error.to_string().into()),
            ..GallerySummary::default()
        },
    }
}

impl Player {
    /// Loads the icons of games and sources and the gallery summaries the
    /// library has not shown yet.
    pub(super) fn prepare_edi_library(&mut self, cx: &mut Context<Self>) {
        let icons: Vec<PathBuf> = self
            .edi
            .settings
            .games
            .iter()
            .filter_map(|game| game.icon.clone())
            .chain(self.source_icons.values().cloned())
            .filter(|icon| {
                !self.edi.icons.contains_key(icon) && !self.edi.loading_icons.contains(icon)
            })
            .collect();
        for icon in icons {
            self.edi.loading_icons.insert(icon.clone());
            let task = cx.background_executor().spawn({
                let icon = icon.clone();
                async move { decode_icon(&icon) }
            });
            cx.spawn(async move |this, cx| {
                let image = task.await;
                let _ = this.update(cx, |this, cx| {
                    this.edi.loading_icons.remove(&icon);
                    this.edi.icons.insert(icon, image);
                    cx.notify();
                });
            })
            .detach();
        }
        let galleries: Vec<(String, PathBuf)> = self
            .edi
            .settings
            .games
            .iter()
            .filter(|game| !self.edi.galleries.contains_key(&game.id))
            .map(|game| (game.id.clone(), game.gallery.clone()))
            .collect();
        for (id, gallery) in galleries {
            self.edi
                .galleries
                .insert(id.clone(), GallerySummary::default());
            let task = cx
                .background_executor()
                .spawn(async move { summarize(&gallery) });
            cx.spawn(async move |this, cx| {
                let summary = task.await;
                let _ = this.update(cx, |this, cx| {
                    this.edi.galleries.insert(id, summary);
                    cx.notify();
                });
            })
            .detach();
        }
    }

    pub(super) fn connect_edi(
        &mut self,
        generation: u64,
        automatic: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(game) = self.edi.active_game().cloned() else {
            self.connection = Connection::Disconnected;
            self.current_source = None;
            if !automatic {
                self.errors.report(tr().msg_edi_no_game().into());
            }
            return;
        };
        let options = EdiOptions {
            port: self.edi.port(cx),
            variant: game.variant.clone(),
            cache: self.edi.cache(&game.id),
            catalog: Some(self.scene_catalog.clone()),
        };
        let id = game.id.clone();
        let gallery_path = game.gallery.clone();
        let task = self.runtime.spawn(async move {
            let (gallery, script) = tokio::task::spawn_blocking(move || {
                Gallery::load(&game.gallery).map(|gallery| {
                    #[cfg(any(target_os = "linux", target_os = "macos"))]
                    let script = if can_detect_edi_script(&game) {
                        rfp_adapters::sources::edi::detect::Detector::default()
                            .launch_script(&game.root, &game.gallery)
                    } else {
                        None
                    };
                    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
                    let script: Option<PathBuf> = None;
                    (gallery, script)
                })
            })
            .await
            .map_err(|error| error.to_string())?
            .map_err(|error| error.to_string())?;
            EdiSession::start(Arc::new(gallery), options)
                .await
                .map(|(session, events)| ((SourceSession::Edi(session), events), script))
                .map_err(|error| error.to_string())
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task_result(task.await);
            let _ = Self::update_desktop(&this, cx, |this, window, cx| {
                let result = result.map(|(session, script)| {
                    if this.generation == generation
                        && let Some(script) = script
                        && let Some(game) = this.edi.game_mut(&id)
                        && game.gallery == gallery_path
                        && can_detect_edi_script(game)
                    {
                        game.launcher = Launcher::Script;
                        game.script = Some(script);
                    }
                    session
                });
                this.finish_network_connection(result, generation, automatic, window, cx);
            });
        })
        .detach();
    }

    pub(super) fn watch_edi(&mut self, client: EdiClient, generation: u64, cx: &mut Context<Self>) {
        let mut updates = client.subscribe();
        self.edi.status = Some(updates.borrow_and_update().clone());
        self.edi.client = Some(client);
        cx.spawn(async move |this, cx| {
            while updates.changed().await.is_ok() {
                let status = updates.borrow_and_update().clone();
                let current = this.update(cx, |this, cx| {
                    if this.generation != generation {
                        return false;
                    }
                    this.edi.status = Some(status);
                    cx.notify();
                    true
                });
                if !matches!(current, Ok(true)) {
                    break;
                }
            }
            let _ = this.update(cx, |this, cx| {
                if this.generation == generation || this.current_kind() != Some(SourceKind::Edi) {
                    this.edi.status = None;
                    this.edi.client = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn edi_session_client(&self) -> Option<EdiClient> {
        matches!(self.session, Some(SourceSession::Edi(_)))
            .then(|| self.edi.client.clone())
            .flatten()
    }

    fn send_edi_control(&mut self, control: EdiControl, cx: &mut Context<Self>) {
        let Some(client) = self.edi_session_client() else {
            return;
        };
        let reply = match client.queue(control) {
            Ok(reply) => reply,
            Err(error) => {
                self.errors.report(error.to_string().into());
                return;
            }
        };
        cx.spawn(async move |this, cx| {
            if let Ok(Err(error)) = reply.await {
                let _ = this.update(cx, |this, cx| {
                    this.errors.report(error.to_string().into());
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Adds dropped or chosen games. Steam is read once for the batch.
    pub(super) fn add_edi_games(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        if paths.is_empty() {
            return;
        }
        self.edi.adding = true;
        cx.notify();
        let task = cx.background_executor().spawn(async move {
            let steam = Steam::discover();
            paths
                .into_iter()
                .map(|path| EdiGame::discover(&path, &steam).map_err(|error| error.to_string()))
                .collect::<Vec<_>>()
        });
        cx.spawn(async move |this, cx| {
            let found = task.await;
            let _ = this.update(cx, |this, cx| {
                this.edi.adding = false;
                let mut errors = Vec::new();
                let mut selected = None;
                for game in found {
                    match game {
                        Ok(game) => selected = Some(this.edi.insert(game)),
                        Err(error) => errors.push(error),
                    }
                }
                if !errors.is_empty() {
                    this.errors.report(errors.join("\n").into());
                }
                if let Some(id) = selected {
                    this.select_edi_game_in(id, cx);
                }
                this.prepare_edi_library(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Shows the image file `icon` for the game `id`; without one, the icon
    /// found for the game again.
    pub(super) fn set_edi_game_icon(
        &mut self,
        id: &str,
        icon: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        if let Some(icon) = icon {
            if let Some(game) = self.edi.game_mut(id) {
                game.icon = Some(icon);
            }
            self.prepare_edi_library(cx);
            cx.notify();
            return;
        }
        let Some(root) = self.edi.game_mut(id).map(|game| game.root.clone()) else {
            return;
        };
        let id = id.to_owned();
        let found = cx.background_executor().spawn(async move {
            EdiGame::discover(&root, &Steam::discover())
                .ok()
                .and_then(|game| game.icon)
        });
        cx.spawn(async move |this, cx| {
            let icon = found.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(game) = this.edi.game_mut(&id) {
                    game.icon = icon;
                }
                this.prepare_edi_library(cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn choose_edi_game(&mut self, window: &Window, cx: &mut Context<Self>) {
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: true,
            multiple: true,
            prompt: Some(tr().msg_edi_add_prompt().into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = prompt.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(Ok(Some(paths))) => this.add_edi_games(paths, cx),
                Ok(Ok(None)) => {}
                result => this.errors.report(
                    tr().msg_source_file_picker_error(format!("{result:?}"))
                        .into(),
                ),
            });
        })
        .detach();
    }

    fn choose_edi_script(&mut self, id: String, window: &Window, cx: &mut Context<Self>) {
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr().msg_edi_script_prompt().into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = prompt.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(Ok(Some(paths))) => {
                        if let Some(path) = paths.into_iter().next() {
                            if !launch::is_shell_script(&path) {
                                this.errors.report(
                                    launch::LaunchError::InvalidScript(path).to_string().into(),
                                );
                            } else if let Some(game) = this.edi.game_mut(&id) {
                                game.script = Some(path);
                            }
                        }
                    }
                    Ok(Ok(None)) => {}
                    result => this.errors.report(
                        tr().msg_source_file_picker_error(format!("{result:?}"))
                            .into(),
                    ),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Makes `id` the playing game. A connected session switches its gallery,
    /// and the game's own output ranges replace the previous game's.
    fn select_edi_game_in(&mut self, id: String, cx: &mut Context<Self>) {
        if self.edi.active_game_id() == Some(id.as_str()) {
            return;
        }
        let Some(game) = self
            .edi
            .settings
            .games
            .iter()
            .find(|game| game.id == id)
            .cloned()
        else {
            return;
        };
        self.edi.settings.selected = Some(id);
        if self.edi_session_client().is_none() {
            return;
        }
        let task = cx
            .background_executor()
            .spawn(async move { Gallery::load(&game.gallery) });
        cx.spawn(async move |this, cx| {
            let gallery = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.edi.active_game_id() != Some(game.id.as_str()) {
                    return;
                }
                match gallery {
                    Ok(gallery) => {
                        let variant = game
                            .variant
                            .clone()
                            .or_else(|| gallery.default_variant().map(str::to_owned));
                        this.send_edi_control(EdiControl::Gallery(Arc::new(gallery)), cx);
                        if let Some(variant) = variant {
                            this.send_edi_control(EdiControl::Variant(variant), cx);
                        }
                    }
                    Err(error) => this.errors.report(error.to_string().into()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn select_edi_game(
        &mut self,
        id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let connected = self.edi_session_client().is_some();
        self.select_edi_game_in(id.clone(), cx);
        if connected {
            self.switch_integration_device_ranges(RangeProfile::EdiGame(id), window, cx);
        }
        cx.notify();
    }

    pub(super) fn remove_edi_game(&mut self, id: &str, cx: &mut Context<Self>) {
        let active = self.edi.active_game_id() == Some(id);
        if active && self.edi_session_client().is_some() {
            self.errors.report(tr().msg_edi_remove_active().into());
            return;
        }
        self.edi.settings.games.retain(|game| game.id != id);
        self.edi.galleries.remove(id);
        if self
            .edi
            .editor
            .as_ref()
            .is_some_and(|editor| editor.id == id)
        {
            self.edi.editor = None;
        }
        if active {
            self.edi.settings.selected =
                self.edi.settings.games.first().map(|game| game.id.clone());
        }
        cx.notify();
    }

    fn set_edi_variant(&mut self, id: &str, variant: Option<String>, cx: &mut Context<Self>) {
        let Some(game) = self.edi.game_mut(id) else {
            return;
        };
        game.variant = variant.clone();
        if self.edi.active_game_id() == Some(id) {
            let summary = self.edi.galleries.get(id);
            let variant = variant
                .or_else(|| summary.and_then(|summary| summary.variants.first().cloned()))
                .unwrap_or_default();
            self.send_edi_control(EdiControl::Variant(variant), cx);
        }
        cx.notify();
    }

    fn toggle_edi_editor(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.store_edi_editor(cx);
        if self.edi.editor.take().is_some_and(|editor| editor.id == id) {
            cx.notify();
            return;
        }
        let Some(game) = self.edi.settings.games.iter().find(|game| game.id == id) else {
            return;
        };
        let (arguments, command) = (game.arguments.clone(), game.command.clone());
        self.edi.editor = Some(GameEditor {
            id,
            arguments: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(tr().msg_edi_options_placeholder())
                    .default_value(arguments)
            }),
            command: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(tr().msg_edi_command_placeholder())
                    .default_value(command)
            }),
        });
        if self.edi.proton_tools.is_none() {
            let task = cx
                .background_executor()
                .spawn(async move { Steam::discover().proton_tools() });
            cx.spawn(async move |this, cx| {
                let tools = task.await;
                let _ = this.update(cx, |this, cx| {
                    this.edi.proton_tools = Some(tools);
                    cx.notify();
                });
            })
            .detach();
        }
        cx.notify();
    }

    fn store_edi_editor(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = &self.edi.editor else {
            return;
        };
        let arguments = editor.arguments.read(cx).value().trim().to_owned();
        let command = editor.command.read(cx).value().trim().to_owned();
        let id = editor.id.clone();
        if let Some(game) = self.edi.game_mut(&id) {
            game.arguments = arguments;
            game.command = command;
        }
    }

    /// Starts the game after the EDI server it talks to is listening.
    pub(super) fn launch_edi_game(
        &mut self,
        id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.store_edi_editor(cx);
        self.select_edi_game(id.clone(), window, cx);
        let Some(mut game) = self
            .edi
            .settings
            .games
            .iter()
            .find(|game| game.id == id)
            .cloned()
        else {
            return;
        };
        if game.launcher == Launcher::Command {
            game.command = game.command.replace(
                "%command%",
                &game
                    .executable
                    .as_ref()
                    .map(|path| shell_quoted(path))
                    .unwrap_or_default(),
            );
        }
        if self.edi_session_client().is_none() && !self.connection.busy() {
            let source = SourceId::from(SourceKind::Edi);
            self.list_source(source, cx);
            if self.session.is_some() {
                self.disconnect_source(Some(source), window, cx);
            } else {
                self.connect_source(source, false, window, cx);
            }
        }
        let prefix = self.edi.prefix(&game);
        let task = cx.background_executor().spawn(async move {
            let steam = Steam::discover();
            let request = LaunchRequest {
                launcher: game.launcher,
                steam_game_id: game.steam_game_id,
                executable: game.executable.as_deref(),
                script: game.script.as_deref(),
                arguments: &game.arguments,
                command: &game.command,
                proton: game.proton.as_deref(),
                prefix: &prefix,
                root: &game.root,
            };
            let plan = launch::plan(&request, &steam, &Host::detect())?;
            log::info!(
                "Launching {} with {} {:?}",
                game.name,
                plan.program.display(),
                plan.arguments
            );
            launch::spawn(&plan)
        });
        cx.spawn(async move |this, cx| {
            if let Err(error) = task.await {
                let _ = this.update(cx, |this, cx| {
                    this.errors.report(error.to_string().into());
                    cx.notify();
                });
            }
        })
        .detach();
        cx.notify();
    }

    pub(super) fn edi_icon(
        &self,
        game: &EdiGame,
        size: f32,
        cx: &Context<Self>,
    ) -> gpui::AnyElement {
        let image = game
            .icon
            .as_ref()
            .and_then(|icon| self.edi.icons.get(icon))
            .cloned()
            .flatten();
        let frame = div()
            .size(px(size))
            .flex_shrink_0()
            .rounded(px(4.0))
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center();
        match image {
            Some(image) => frame.child(img(image).size(px(size))).into_any_element(),
            None => frame
                .bg(Palette::get(cx).toolbar())
                .child(
                    Icon::default()
                        .path("rfp/microsoft-xbox-controller.svg")
                        .size(px(size * 0.6)),
                )
                .into_any_element(),
        }
    }

    /// One line about `game` for the mixer's Source page, and whether it
    /// reports an error.
    pub(super) fn edi_game_detail(&self, game: &EdiGame) -> (String, bool) {
        match self.edi.galleries.get(&game.id) {
            Some(GallerySummary {
                error: Some(error), ..
            }) => (error.to_string(), true),
            Some(summary) if summary.scenes > 0 => (
                tr().msg_edi_game_detail(summary.scenes, self.edi_launch_label(game)),
                false,
            ),
            _ => (self.edi_launch_label(game), false),
        }
    }

    /// Opens the launch settings of `id`, closing another game's.
    pub(super) fn open_edi_editor(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .edi
            .editor
            .as_ref()
            .is_none_or(|editor| editor.id != id)
        {
            self.toggle_edi_editor(id.to_owned(), window, cx);
        }
    }

    /// Keeps the open launch settings and closes them.
    pub(super) fn close_edi_editor(&mut self, cx: &mut Context<Self>) {
        self.store_edi_editor(cx);
        self.edi.editor = None;
    }

    /// The launch settings of `id`, when they are open.
    pub(super) fn edi_game_settings(
        &self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        let editor = self.edi.editor.as_ref().filter(|editor| editor.id == id)?;
        let (index, game) = self
            .edi
            .settings
            .games
            .iter()
            .enumerate()
            .find(|(_, game)| game.id == id)?;
        Some(
            self.edi_game_editor(game, editor, index, false, window, cx)
                .into_any_element(),
        )
    }

    /// Whether dropped or chosen games are still being looked at.
    pub(super) fn edi_adding(&self) -> bool {
        self.edi.adding
    }

    /// The port every game calls EDI on.
    pub(super) fn edi_port_field(&self) -> &Entity<InputState> {
        &self.edi.port
    }

    /// Names the game `id`. An empty name keeps the current one.
    pub(super) fn rename_edi_game(&mut self, id: &str, name: &str, cx: &mut Context<Self>) {
        let name = name.trim();
        if let Some(game) = self.edi.game_mut(id).filter(|_| !name.is_empty()) {
            game.name = name.to_owned();
            cx.notify();
        }
    }

    fn edi_launch_label(&self, game: &EdiGame) -> String {
        let windows = game
            .executable
            .as_deref()
            .is_some_and(launch::is_windows_program);
        match game.launcher {
            Launcher::Automatic if game.steam_game_id.is_some() => "Steam".into(),
            Launcher::Automatic if windows => "Proton".into(),
            Launcher::Automatic if game.executable.is_some() => tr().msg_edi_launcher_native(),
            Launcher::Automatic => tr().msg_edi_no_executable(),
            launcher => launcher_label(launcher),
        }
    }

    pub(super) fn edi_controls(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let active = self.current_kind() == Some(SourceKind::Edi)
            && self.connection != Connection::Disconnected;
        let palette = Palette::get(cx);
        let games = &self.edi.settings.games;
        let status = self.edi.status.as_ref().filter(|_| active);
        let mut list = div()
            .id("edi-games")
            .flex()
            .flex_col()
            .max_h(px(260.0))
            .overflow_y_scroll();
        for (index, game) in games.iter().enumerate() {
            let selected = self.edi.active_game_id() == Some(game.id.as_str());
            let summary = self.edi.galleries.get(&game.id);
            let detail = match summary {
                Some(GallerySummary {
                    error: Some(error), ..
                }) => error.to_string(),
                Some(summary) => {
                    let variant = game
                        .variant
                        .clone()
                        .or_else(|| summary.variants.first().cloned())
                        .unwrap_or_else(|| tr().msg_edi_variant_default());
                    tr().msg_edi_game_detail_variant(
                        summary.scenes,
                        self.edi_launch_label(game),
                        variant,
                    )
                }
                None => self.edi_launch_label(game),
            };
            let id = game.id.clone();
            let launch_id = game.id.clone();
            let edit_id = game.id.clone();
            let remove_id = game.id.clone();
            list = list.child(
                div()
                    .id(("edi-game", index))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .pl(px(9.0))
                    .pr(px(12.0))
                    .py(px(6.0))
                    .cursor_pointer()
                    // The played game is marked like the selected source tab:
                    // an accent edge and a faint accent fill.
                    .border_l_3()
                    .border_color(gpui::transparent_black())
                    .when(selected, |row| {
                        row.border_color(palette.mid).bg(palette.mid.opacity(0.12))
                    })
                    .when(!selected, |row| row.hover(|row| row.bg(palette.toolbar())))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.select_edi_game(id.clone(), window, cx);
                    }))
                    .child(self.edi_icon(game, 36.0, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(if selected {
                                        FontWeight::BOLD
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .child(game.name.clone()),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(11.0))
                                    .text_color(rgb(colors::SECONDARY_TEXT))
                                    .when(
                                        summary.is_some_and(|summary| summary.error.is_some()),
                                        |text| text.text_color(rgb(0xb71c1c)),
                                    )
                                    .child(detail),
                            ),
                    )
                    .child(
                        toolbar_button(
                            ("edi-launch", index),
                            Icon::default().path("rfp/play.svg"),
                            18.0,
                        )
                        .tooltip(tr().msg_edi_launch())
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.launch_edi_game(launch_id.clone(), window, cx);
                            },
                        )),
                    )
                    .child(
                        toolbar_button(
                            ("edi-edit", index),
                            Icon::default().path("rfp/cog.svg"),
                            16.0,
                        )
                        .toggled(
                            self.edi
                                .editor
                                .as_ref()
                                .is_some_and(|editor| editor.id == game.id),
                        )
                        .tooltip(tr().msg_edi_game_settings())
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.toggle_edi_editor(edit_id.clone(), window, cx);
                            },
                        )),
                    )
                    .child(
                        toolbar_button(
                            ("edi-remove", index),
                            Icon::default().path("rfp/trash-can-outline.svg"),
                            15.0,
                        )
                        .tooltip(tr().msg_edi_remove())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.remove_edi_game(&remove_id, cx);
                        })),
                    ),
            );
            if let Some(editor) = self
                .edi
                .editor
                .as_ref()
                .filter(|editor| editor.id == game.id)
            {
                list = list.child(self.edi_game_editor(game, editor, index, true, window, cx));
            }
        }
        let drop_hint = div()
            .id("edi-drop")
            .mx(px(12.0))
            .my(px(8.0))
            .h(px(if games.is_empty() { 80.0 } else { 40.0 }))
            .border_1()
            .border_dashed()
            .border_color(rgb(0xd3d3d3))
            .rounded(px(4.0))
            .flex()
            .gap(px(8.0))
            .items_center()
            .justify_center()
            .drag_over::<gpui::ExternalPaths>(|style, _, _, cx| {
                style.bg(Palette::get(cx).toolbar())
            })
            .child(Icon::default().path("rfp/inbox-arrow-down.svg"))
            .child(if self.edi.adding {
                tr().msg_edi_looking()
            } else {
                tr().msg_edi_drop()
            })
            .child(
                Button::new("edi-add")
                    .ghost()
                    .small()
                    .label(tr().msg_common_browse())
                    .on_click(cx.listener(|this, _, window, cx| this.choose_edi_game(window, cx))),
            );
        let status_line = match status {
            Some(status) => {
                let tr = tr();
                // Each part stands alone; the dots separate them in every
                // language.
                let mut parts = vec![tr.msg_edi_status_listening(status.port.to_string())];
                if let Some(scene) = &status.scene {
                    let scene = match status.kind {
                        Some(kind) => tr.msg_edi_status_scene_kind(scene, scene_kind_label(kind)),
                        None => scene.clone(),
                    };
                    parts.push(if status.paused {
                        tr.msg_edi_status_paused(scene)
                    } else if status.playing {
                        tr.msg_edi_status_playing(scene)
                    } else {
                        tr.msg_edi_status_finished(scene)
                    });
                } else if status.requests == 0 {
                    parts.push(tr.msg_edi_status_waiting());
                }
                if status.intensity < 100 {
                    parts.push(
                        tr.msg_edi_status_intensity(tr.percent(f64::from(status.intensity), 0)),
                    );
                }
                if let Some(unknown) = &status.unknown {
                    parts.push(tr.msg_edi_status_unknown_scene(unknown));
                }
                parts.join(" · ")
            }
            None => tr().msg_edi_status_idle(),
        };
        div()
            .id("edi-library")
            .bg(palette.panel())
            .on_drop::<gpui::ExternalPaths>(cx.listener(
                |this, paths: &gpui::ExternalPaths, _, cx| {
                    this.add_edi_games(paths.paths().to_vec(), cx);
                },
            ))
            .child(
                div()
                    .px(px(12.0))
                    .pt(px(10.0))
                    .pb(px(4.0))
                    .flex()
                    .gap(px(12.0))
                    .items_center()
                    .child(
                        div()
                            .font_features(all_small_caps())
                            .font_weight(FontWeight::BOLD)
                            .child(tr().msg_edi_games()),
                    )
                    .child(div().flex_1())
                    .child(field_label(tr().msg_edi_port_label(), cx))
                    .child(
                        div().w(px(56.0)).child(
                            Input::new(&self.edi.port)
                                .small()
                                .aria_label(tr().msg_edi_port())
                                .disabled(active),
                        ),
                    ),
            )
            .child(
                div()
                    .relative()
                    .child(list.track_scroll(&self.edi.list_scroll))
                    .child(overflow_scrollbar(
                        &self.edi.list_scroll,
                        palette.tone(0xc5c5c5, 0x777777).into(),
                    )),
            )
            .child(drop_hint)
            .child(
                div()
                    .id("edi-status")
                    .px(px(12.0))
                    .pb(px(10.0))
                    .truncate()
                    .text_size(px(12.0))
                    .text_color(rgb(colors::SECONDARY_TEXT))
                    .child(status_line),
            )
    }

    fn edi_game_editor(
        &self,
        game: &EdiGame,
        inputs: &GameEditor,
        index: usize,
        // The classic library lines the settings up under the game name.
        indent: bool,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let view = cx.entity().downgrade();
        let id = game.id.clone();
        let variants = self
            .edi
            .galleries
            .get(&game.id)
            .map(|summary| summary.variants.clone())
            .unwrap_or_default();
        let variant_label = game.variant.clone().unwrap_or_else(|| {
            variants
                .first()
                .map(|variant| tr().msg_edi_variant_first(variant))
                .unwrap_or_else(|| tr().msg_edi_variant_default())
        });
        let variant_menu = Button::new(("edi-variant", index))
            .outline()
            .small()
            .label(variant_label)
            .dropdown_menu({
                let view = view.clone();
                let id = id.clone();
                let current = game.variant.clone();
                move |mut menu, _, _| {
                    for variant in variants.iter().cloned().chain([MUTED_VARIANT.to_owned()]) {
                        let view = view.clone();
                        let id = id.clone();
                        let label = if variant == MUTED_VARIANT {
                            tr().msg_edi_variant_muted()
                        } else {
                            variant.clone()
                        };
                        menu = menu.item(
                            PopupMenuItem::new(label)
                                .checked(current.as_deref() == Some(variant.as_str()))
                                .on_click(move |_, _, cx| {
                                    let _ = view.update(cx, |this, cx| {
                                        this.set_edi_variant(&id, Some(variant.clone()), cx);
                                    });
                                }),
                        );
                    }
                    menu
                }
            });
        let launcher_menu = Button::new(("edi-launcher", index))
            .outline()
            .small()
            .label(launcher_label(game.launcher))
            .dropdown_menu({
                let view = view.clone();
                let id = id.clone();
                let current = game.launcher;
                let in_steam = game.steam_game_id.is_some();
                move |mut menu, _, _| {
                    for launcher in Launcher::ALL {
                        let view = view.clone();
                        let id = id.clone();
                        menu = menu.item(
                            PopupMenuItem::new(launcher_label(launcher))
                                .checked(current == launcher)
                                .disabled(launcher == Launcher::Steam && !in_steam)
                                .on_click(move |_, _, cx| {
                                    let _ = view.update(cx, |this, cx| {
                                        if let Some(game) = this.edi.game_mut(&id) {
                                            game.launcher = launcher;
                                        }
                                        cx.notify();
                                    });
                                }),
                        );
                    }
                    menu
                }
            });
        let tools = self.edi.proton_tools.clone().unwrap_or_default();
        let proton_label = game
            .proton
            .as_ref()
            .and_then(|chosen| tools.iter().find(|tool| &tool.directory == chosen))
            .map(|tool| tool.name.clone())
            .or_else(|| {
                tools
                    .first()
                    .map(|tool| tr().msg_edi_proton_newest(&tool.name))
            })
            .unwrap_or_else(|| tr().msg_edi_proton_fallback());
        let proton_menu = Button::new(("edi-proton", index))
            .outline()
            .small()
            .label(proton_label)
            .dropdown_menu({
                let view = view.clone();
                let id = id.clone();
                let current = game.proton.clone();
                move |mut menu, _, _| {
                    let automatic = {
                        let view = view.clone();
                        let id = id.clone();
                        PopupMenuItem::new(tr().msg_edi_proton_automatic())
                            .checked(current.is_none())
                            .on_click(move |_, _, cx| {
                                let _ = view.update(cx, |this, cx| {
                                    if let Some(game) = this.edi.game_mut(&id) {
                                        game.proton = None;
                                    }
                                    cx.notify();
                                });
                            })
                    };
                    menu = menu.item(automatic);
                    for tool in tools.iter().cloned() {
                        let view = view.clone();
                        let id = id.clone();
                        menu = menu.item(
                            PopupMenuItem::new(tool.name.clone())
                                .checked(current.as_ref() == Some(&tool.directory))
                                .on_click(move |_, _, cx| {
                                    let _ = view.update(cx, |this, cx| {
                                        if let Some(game) = this.edi.game_mut(&id) {
                                            game.proton = Some(tool.directory.clone());
                                        }
                                        cx.notify();
                                    });
                                }),
                        );
                    }
                    menu
                }
            });
        let row = |label: String, control: gpui::AnyElement| {
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .h(px(30.0))
                .child(
                    div()
                        .w(px(96.0))
                        .flex_shrink_0()
                        .child(field_label(label, cx)),
                )
                .child(div().flex_1().min_w_0().child(control))
        };
        let windows = game
            .executable
            .as_deref()
            .is_some_and(launch::is_windows_program);
        let uses_proton = matches!(game.launcher, Launcher::Proton)
            || (game.launcher == Launcher::Automatic && game.steam_game_id.is_none() && windows);
        div()
            .id(("edi-editor", index))
            .when(indent, |editor| {
                editor.pl(px(58.0)).pr(px(12.0)).pb(px(8.0))
            })
            .flex()
            .flex_col()
            .text_size(px(12.0))
            .child(row(
                tr().msg_edi_variant_label(),
                variant_menu.into_any_element(),
            ))
            .child(row(
                tr().msg_edi_launcher_label(),
                launcher_menu.into_any_element(),
            ))
            .when(uses_proton, |editor| {
                editor.child(row(
                    tr().msg_edi_proton_label(),
                    proton_menu.into_any_element(),
                ))
            })
            .when(game.launcher == Launcher::Script, |editor| {
                editor.child(row(
                    tr().msg_edi_script_label(),
                    self.edi_script_menu(game, index, cx).into_any_element(),
                ))
            })
            .when(game.launcher == Launcher::Command, |editor| {
                editor.child(row(
                    tr().msg_edi_command_label(),
                    Input::new(&inputs.command).small().into_any_element(),
                ))
            })
            .child(row(
                tr().msg_edi_options_label(),
                Input::new(&inputs.arguments).small().into_any_element(),
            ))
            .child(
                div()
                    .truncate()
                    .text_color(rgb(colors::SECONDARY_TEXT))
                    .child(tr().msg_edi_game_paths(
                        if game.launcher == Launcher::Script {
                            game.script.as_ref().map_or_else(
                                || tr().msg_edi_no_script(),
                                |path| game.root.join(path).display().to_string(),
                            )
                        } else {
                            game.executable.as_ref().map_or_else(
                                || tr().msg_edi_no_executable_found(),
                                |path| path.display().to_string(),
                            )
                        },
                        game.gallery_folder().display().to_string(),
                    )),
            )
    }

    fn edi_script_menu(
        &self,
        game: &EdiGame,
        index: usize,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let view = cx.entity().downgrade();
        let id = game.id.clone();
        let root = game.root.clone();
        let current = game.script.as_ref().map(|path| root.join(path));
        let label = current
            .as_ref()
            .and_then(|path| path.file_name())
            .map_or_else(
                || tr().msg_edi_choose_script(),
                |name| name.to_string_lossy().into_owned(),
            );
        Button::new(("edi-script", index))
            .outline()
            .small()
            .label(label)
            .dropdown_menu(move |mut menu, _, _| {
                let scripts = launch::shell_scripts(&root);
                for script in &scripts {
                    let Some(name) = script.file_name() else {
                        continue;
                    };
                    let label = name.to_string_lossy().into_owned();
                    let view = view.clone();
                    let id = id.clone();
                    let selected = current.as_ref() == Some(script);
                    let name = PathBuf::from(name);
                    menu = menu.item(PopupMenuItem::new(label).checked(selected).on_click(
                        move |_, _, cx| {
                            let _ = view.update(cx, |this, cx| {
                                if let Some(game) = this.edi.game_mut(&id) {
                                    game.script = Some(name.clone());
                                }
                                cx.notify();
                            });
                        },
                    ));
                }
                if !scripts.is_empty() {
                    menu = menu.separator();
                }
                let view = view.clone();
                let id = id.clone();
                menu.item(PopupMenuItem::new(tr().msg_common_browse()).on_click(
                    move |_, window, cx| {
                        let _ = view.update(cx, |this, cx| {
                            this.choose_edi_script(id.clone(), window, cx)
                        });
                    },
                ))
            })
    }
}

/// The name of a way to start a game.
fn launcher_label(launcher: Launcher) -> String {
    let tr = tr();
    match launcher {
        Launcher::Automatic => tr.msg_edi_launcher_automatic(),
        Launcher::Steam => "Steam".into(),
        Launcher::Proton => "Proton".into(),
        Launcher::Wine => "Wine".into(),
        Launcher::Native => tr.msg_edi_launcher_native(),
        Launcher::Script => tr.msg_edi_launcher_script(),
        Launcher::Command => tr.msg_edi_launcher_command(),
    }
}

/// The name of the kind of a gallery scene.
fn scene_kind_label(kind: gallery::DefinitionKind) -> String {
    let tr = tr();
    match kind {
        gallery::DefinitionKind::Gallery => tr.msg_edi_scene_gallery(),
        gallery::DefinitionKind::Reaction => tr.msg_edi_scene_reaction(),
        gallery::DefinitionKind::Filler => tr.msg_edi_scene_filler(),
    }
}

/// Quote a path as one POSIX shell word. Double quotes would still expand
/// `$`, backticks and backslashes in a game's folder name.
fn shell_quoted(path: &std::path::Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', "'\\''"))
}

#[cfg(test)]
mod tests {
    use std::{path::Path, process::Command};

    use super::shell_quoted;

    #[test]
    fn command_paths_reach_the_shell_as_one_literal_word() -> std::io::Result<()> {
        let path = Path::new("/games/Tom's \"Game\" $HOME `id` \\ dir/run.sh");
        let output = Command::new("/bin/sh")
            .args(["-c", &format!("printf %s {}", shell_quoted(path))])
            .output()?;
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            path.display().to_string()
        );
        Ok(())
    }
}
