#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod app;
mod assets;
mod i18n;
mod logging;
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod mcp;
mod serial_discovery;

use rfp_adapters::storage::SettingsFile;
use std::{
    cell::Cell,
    path::PathBuf,
    process::ExitCode,
    rc::Rc,
    sync::{Arc, Mutex},
    time::Duration,
};

use gpui::{
    App, AppContext, Bounds, Pixels, Point, WindowBounds, WindowDecorations, WindowOptions, px,
    size,
};
use gpui_component::{Root, Theme, TitleBar};

const APP_ID: &str = "io.github.faplandpartydev.RustyFunPlayer";
/// The name shown in titles, distinct from the original application.
const APP_NAME: &str = "RustyFunPlayer";

struct ManagedSettings;

impl gpui::Global for ManagedSettings {}

/// The profile the app writes its settings to, managed or not.
struct ProfilePath(PathBuf);

impl gpui::Global for ProfilePath {}

fn main() -> ExitCode {
    #[cfg(target_os = "macos")]
    add_homebrew_to_path();
    let Arguments { portable, mcp } = match Arguments::parse() {
        Ok(arguments) => arguments,
        Err(code) => return code,
    };
    let storage = match SettingsFile::discover(portable) {
        Ok(storage) => storage,
        Err(error) => {
            eprintln!("Cannot locate settings: {error}");
            return ExitCode::FAILURE;
        }
    };
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    if mcp {
        return match mcp::bridge(&storage) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("{error}");
                ExitCode::FAILURE
            }
        };
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    let _ = mcp;
    let (managed_path, mut settings) = match load_settings(&storage, portable) {
        Ok(loaded) => loaded,
        Err(code) => return code,
    };
    // A profile without a layout opens the first start page, unless the
    // package or a managed profile already decides.
    settings.interface.resolve_style(
        managed_path.is_some(),
        std::env::var(app::InterfaceStyle::DEFAULT_VARIABLE)
            .ok()
            .as_deref(),
    );
    let _log = logging::start(storage.path(), portable, settings.logging);
    log::info!("RustyFunPlayer {} started", env!("CARGO_PKG_VERSION"));
    if let Some(path) = &managed_path {
        log::info!(target: logging::JSON, "Read managed settings from {}", path.display());
    } else {
        log::info!(target: logging::JSON, "Read desktop settings");
    }
    let plugin_directory = storage.path().with_file_name("Plugins");
    if let Err(error) = settings.validate() {
        log::error!(target: logging::FATAL, "Desktop settings failed validation");
        let path = managed_path.as_deref().unwrap_or_else(|| storage.path());
        eprintln!("Invalid {}: {error}", path.display());
        return ExitCode::FAILURE;
    }
    i18n::apply(settings.language.clone(), settings.regional_format.clone());
    let saved = Arc::new(Mutex::new(None));
    let saved_on_close = saved.clone();
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            log::error!(target: logging::FATAL, "Cannot start application I/O runtime");
            eprintln!("Cannot start application I/O runtime: {error}");
            return ExitCode::FAILURE;
        }
    };
    let status = Rc::new(Cell::new(ExitCode::SUCCESS));
    let playback = match app::DesktopPlayback::start(&settings) {
        Ok(playback) => playback,
        Err(error) => {
            log::error!(target: logging::FATAL, "Cannot start playback worker");
            eprintln!("Cannot start playback worker: {error}");
            return ExitCode::FAILURE;
        }
    };
    let launch = Launch {
        outcome: status.clone(),
        runtime: runtime.handle().clone(),
        settings_are_managed: managed_path.is_some(),
        profile: storage.path().to_owned(),
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        mcp_profile: storage.clone(),
        settings,
        playback,
        saved_on_close,
        plugin_directory,
    };
    let shutdown = Rc::new(std::cell::RefCell::new(Some(Shutdown {
        runtime,
        saved,
        save: managed_path.is_none(),
        storage,
        status,
        portable,
    })));
    #[cfg(target_os = "macos")]
    let quit_shutdown = shutdown.clone();
    gpui_platform::application()
        .with_assets(assets::Assets)
        .run(move |cx: &mut App| {
            #[cfg(target_os = "macos")]
            cx.set_global(QuitShutdown(quit_shutdown));
            launch.run(cx)
        });
    // macOS ends the process from its quit hook instead; see `finish_on_quit`.
    let pending = shutdown.borrow_mut().take();
    pending.map_or(ExitCode::SUCCESS, Shutdown::finish)
}

/// What runs once the main window has closed: the workers stop and the
/// settings are saved.
struct Shutdown {
    runtime: tokio::runtime::Runtime,
    saved: Arc<Mutex<Option<app::SavedDesktop>>>,
    save: bool,
    storage: SettingsFile,
    status: Rc<Cell<ExitCode>>,
    portable: bool,
}

impl Shutdown {
    fn finish(self) -> ExitCode {
        let Self {
            runtime,
            saved,
            save,
            storage,
            status,
            portable,
        } = self;
        let configuration = saved
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take();
        let finished = configuration.map(|saved| saved.finish(&runtime));
        // Motion, files, plugins and media are joined above. A native DNS lookup
        // may still be blocked in the OS after its connection attempt is dropped.
        runtime.shutdown_timeout(Duration::from_secs(1));
        let saved = match finished {
            Some(finished) => save_finished(finished, save, &storage, &status),
            None => Ok(()),
        };
        if let Some(image) = app::take_relaunch() {
            relaunch(&image, portable);
        }
        if let Err(code) = saved {
            return code;
        }
        log::info!("RustyFunPlayer stopped");
        status.get()
    }
}

/// The shutdown, for the quit hook. AppKit ends the process right after
/// the application's quit handlers ran, so `run` never returns there.
#[cfg(target_os = "macos")]
struct QuitShutdown(Rc<std::cell::RefCell<Option<Shutdown>>>);

#[cfg(target_os = "macos")]
impl gpui::Global for QuitShutdown {}

/// Stops the workers and saves the settings from the quit hook, after the
/// player handed over its state.
#[cfg(target_os = "macos")]
pub(crate) fn finish_on_quit(cx: &App) {
    let pending = cx
        .try_global::<QuitShutdown>()
        .and_then(|shutdown| shutdown.0.borrow_mut().take());
    if let Some(shutdown) = pending {
        let _ = shutdown.finish();
    }
}

/// Apps opened from the Finder get launchd's minimal PATH, which misses the
/// players and tools Homebrew installs, such as mpv and dotnet.
#[cfg(target_os = "macos")]
fn add_homebrew_to_path() {
    let current = std::env::var_os("PATH").unwrap_or_default();
    let mut paths: Vec<PathBuf> = std::env::split_paths(&current).collect();
    for extra in ["/opt/homebrew/bin", "/usr/local/bin"] {
        if !paths.iter().any(|path| path.as_os_str() == extra) {
            paths.push(PathBuf::from(extra));
        }
    }
    if let Ok(joined) = std::env::join_paths(paths) {
        // SAFETY: this runs first in main, before any other thread exists.
        #[allow(unsafe_code, reason = "no other thread runs yet")]
        unsafe {
            std::env::set_var("PATH", joined);
        }
    }
}

/// Starts the AppImage an update installed, detached from this process.
fn relaunch(image: &std::path::Path, portable: bool) {
    let mut command = std::process::Command::new(image);
    if portable {
        command.arg("--portable");
    }
    command.stdin(std::process::Stdio::null());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    match command.spawn() {
        Ok(_) => log::info!("Started {}", image.display()),
        Err(error) => log::error!("Cannot start {}: {error}", image.display()),
    }
}

struct Arguments {
    portable: bool,
    mcp: bool,
}

impl Arguments {
    /// Reads the command line. A serial discovery child or a usage error ends
    /// the process with the returned code.
    fn parse() -> Result<Self, ExitCode> {
        let arguments: Vec<_> = std::env::args_os().skip(1).collect();
        if arguments.len() == 1 && arguments[0] == serial_discovery::ARGUMENT {
            return Err(match serial_discovery::write_ports() {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("{error}");
                    ExitCode::FAILURE
                }
            });
        }
        let portable = arguments.iter().any(|value| value == "--portable");
        let mcp = cfg!(any(target_os = "linux", target_os = "macos"))
            && arguments.iter().any(|value| value == "--mcp");
        if arguments.len() != usize::from(portable) + usize::from(mcp)
            || arguments
                .iter()
                .any(|value| value != "--portable" && value != "--mcp")
        {
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            eprintln!("Usage: rustyfunplayer [--portable] [--mcp]");
            #[cfg(not(any(target_os = "linux", target_os = "macos")))]
            eprintln!("Usage: rustyfunplayer [--portable]");
            return Err(ExitCode::FAILURE);
        }
        Ok(Self { portable, mcp })
    }
}

/// Reads managed settings when installed, else the profile's desktop settings.
fn load_settings(
    storage: &SettingsFile,
    portable: bool,
) -> Result<(Option<PathBuf>, app::DesktopSettings), ExitCode> {
    let managed = if portable {
        Ok(None)
    } else {
        storage.load_managed::<app::DesktopSettings>()
    };
    match managed {
        Ok(Some((path, settings))) => Ok((Some(path), settings)),
        Ok(None) => match app::DesktopSettings::load(storage) {
            Ok(settings) => Ok((None, settings)),
            Err(error) => {
                eprintln!("Cannot read {}: {error}", storage.path().display());
                Err(ExitCode::FAILURE)
            }
        },
        Err(error) => {
            eprintln!("Cannot read managed settings: {error}");
            Err(ExitCode::FAILURE)
        }
    }
}

/// Everything the GPUI application needs to open the main window.
struct Launch {
    outcome: Rc<Cell<ExitCode>>,
    runtime: tokio::runtime::Handle,
    settings_are_managed: bool,
    profile: PathBuf,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    mcp_profile: SettingsFile,
    settings: app::DesktopSettings,
    playback: app::DesktopPlayback,
    saved_on_close: Arc<Mutex<Option<app::SavedDesktop>>>,
    plugin_directory: PathBuf,
}

impl Launch {
    fn run(self, cx: &mut App) {
        let Self {
            outcome,
            runtime: application_runtime,
            settings_are_managed,
            profile,
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            mcp_profile,
            settings,
            playback,
            saved_on_close,
            plugin_directory,
        } = self;
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        mcp::install(
            settings.mcp_enabled,
            mcp_profile,
            application_runtime.clone(),
            cx,
        );
        // Names the app in its desktop notifications.
        cx.set_app_identity(APP_ID, "RustyFunPlayer");
        #[cfg(target_os = "macos")]
        app::macos::install_app_menu(cx);
        if settings_are_managed {
            cx.set_global(ManagedSettings);
        }
        cx.set_global(ProfilePath(profile));
        if let Err(error) = cx.text_system().add_fonts(assets::fonts()) {
            eprintln!("Cannot load application font: {error}");
            outcome.set(ExitCode::FAILURE);
            cx.quit();
            return;
        }
        install_theme(&settings, cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let (bounds, saved_origin) = main_window_bounds(&settings, cx);
        #[cfg(not(target_os = "linux"))]
        let _ = saved_origin;
        let mut titlebar = TitleBar::title_bar_options();
        #[cfg(target_os = "macos")]
        {
            titlebar.traffic_light_position =
                Some(app::macos::traffic_lights(app::Interface::modern(cx)));
        }
        titlebar.title = Some(if app::Interface::modern(cx) {
            APP_NAME.into()
        } else {
            "RustyFunPlayer".into()
        });
        let result = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(titlebar),
                app_id: Some(APP_ID.into()),
                window_min_size: Some(app::window_resize::MIN_SIZE),
                window_decorations: Some(WindowDecorations::Client),
                #[cfg(any(target_os = "linux", target_os = "macos"))]
                icon: assets::app_icon(128).map(Arc::new),
                ..TitleBar::window_options()
            },
            move |window, cx| {
                let outer = app::window_resize::outer_size(window, bounds.size);
                if outer != bounds.size {
                    window.resize(outer);
                }
                // AppKit opens the window at the saved origin by itself.
                #[cfg(target_os = "linux")]
                if let Some(origin) = saved_origin {
                    app::window_location::WindowLocation::request_x11_restore(window, origin);
                }
                let view = cx.new(|cx| {
                    app::Player::new(
                        application_runtime,
                        playback,
                        settings,
                        saved_on_close,
                        plugin_directory,
                        window,
                        cx,
                    )
                });
                cx.new(|cx| Root::new(view, window, cx))
            },
        );
        match result {
            Ok(_) => cx.activate(true),
            Err(error) => {
                log::error!(target: logging::FATAL, "Cannot open RustyFunPlayer window");
                eprintln!("Cannot open RustyFunPlayer window: {error}");
                outcome.set(ExitCode::FAILURE);
                cx.quit();
            }
        }
    }
}

fn install_theme(settings: &app::DesktopSettings, cx: &mut App) {
    // Set the embedded family before component initialization probes system fonts.
    // Minimal NixOS installations need not have any desktop fonts installed.
    let mut theme = Theme::default();
    theme.font_family = assets::FONT_FAMILY.into();
    theme.font_size = px(13.0);
    theme.radius = px(2.0);
    cx.set_global(theme);
    gpui_component::init(cx);
    cx.set_global(app::Interface::new(
        settings.interface.clone(),
        app::load_theme_file(),
    ));
    app::watch_theme_file(cx);
    app::apply_theme(settings.theme, cx);
}

/// The restored main window bounds and the saved origin, when it is still visible.
fn main_window_bounds(
    settings: &app::DesktopSettings,
    cx: &mut App,
) -> (Bounds<Pixels>, Option<Point<Pixels>>) {
    let mut height = px(408.0);
    if settings.allow_window_resize
        && let Some(saved) = settings
            .window_height
            .filter(|height| height.is_finite() && *height >= 300.0)
    {
        let available = cx
            .displays()
            .into_iter()
            .map(|display| display.visible_bounds().size.height)
            .max_by(|a, b| f32::from(*a).total_cmp(&f32::from(*b)))
            .unwrap_or(px(4096.0));
        height = px(saved).min(available).max(px(300.0));
    }
    // The modern dashboard sizes itself freely; the classic layout fits its
    // content. The first start page shows both layouts side by side.
    let width = match app::Interface::get(cx).settings.style {
        app::InterfaceStyle::Modern => {
            height = height.max(px(820.0));
            px(1240.0)
        }
        app::InterfaceStyle::Unset => {
            height = height.max(px(720.0));
            px(1040.0)
        }
        app::InterfaceStyle::Classic => settings.orientation.width(),
    };
    let mut bounds = Bounds::centered(None, size(width, height), cx);
    let saved_origin = settings.window_location.restore(
        bounds,
        cx.displays().into_iter().map(|display| display.bounds()),
    );
    if let Some(origin) = saved_origin {
        bounds.origin = origin;
    }
    (bounds, saved_origin)
}

/// Saves finished settings and reports shutdown failures. A settings failure
/// ends the process at once; output and credential failures mark the status.
fn save_finished(
    finished: Result<app::FinishedDesktop, Box<dyn std::error::Error>>,
    save: bool,
    storage: &SettingsFile,
    status: &Cell<ExitCode>,
) -> Result<(), ExitCode> {
    let finished = match finished {
        Ok(finished) => finished,
        Err(error) => {
            log::error!("Cannot finish playback settings");
            eprintln!("Cannot finish playback settings: {error}");
            return Err(ExitCode::FAILURE);
        }
    };
    if save {
        if let Err(error) = finished
            .settings
            .validate()
            .and_then(|()| finished.settings.save(storage))
        {
            log::error!("Cannot save desktop settings");
            eprintln!("Cannot save {}: {error}", storage.path().display());
            return Err(ExitCode::FAILURE);
        }
        log::info!(target: logging::JSON, "Wrote desktop settings");
    }
    if let Some(error) = finished.output_error {
        log::error!("Cannot finish output");
        eprintln!("Cannot finish output: {error}");
        status.set(ExitCode::FAILURE);
    }
    if let Some(error) = finished.credential_error {
        log::error!("Cannot save credentials in the system credential store");
        eprintln!("Cannot save credentials in the system credential store: {error}");
        status.set(ExitCode::FAILURE);
    }
    Ok(())
}
