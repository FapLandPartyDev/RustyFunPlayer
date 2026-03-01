//! Watches for running games that ship an EDI gallery and announces each one
//! over Funlink, so RustyFunPlayer can offer to play it. While the settings
//! enable it, it also relays IVE's browser extension to the IVE Companion and
//! announces what IVE plays, and announces a running OpenFunscripter whose
//! WebSocket API listens, mpv, VLC and MPC players it can follow, Intiface
//! Central and USB serial devices. It runs on its own, started by
//! RustyFunPlayer, at login while it relays IVE, or as a user service. With
//! `--notify` and no
//! RustyFunPlayer listening, a desktop notification offers to open it.

use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    process::{Command, ExitCode, Stdio},
    time::{Duration, Instant},
};

use rfp_adapters::{
    sources::{
        edi::{
            DEFAULT_PORT,
            detect::{
                Detector, Exits, LaunchProcess, RunningGame, live_processes, same_launch,
                still_running,
            },
            game::EdiGame,
            processes,
            steam::Steam,
        },
        funlink::{
            self, ANNOUNCE_INTERVAL, Announcement, Announcer, BUTTPLUG_PROTOCOL, EDI_PROTOCOL,
            MPC_PROTOCOL, MPV_PROTOCOL, NeverAskChanges, Service, TCODE_SERIAL_PROTOCOL,
            VLC_PROTOCOL,
        },
        ive::companion::{Choice, Handoff},
    },
    storage::SettingsFile,
};
use serde_json::{Value, json};

mod apps;
mod autostart;
mod companion;
mod devices;
mod ive;
mod mpv;
mod offers;
mod ofs;
mod pages;

const SCAN_INTERVAL: Duration = Duration::from_secs(2);
/// Announcement rounds without any hub before the notification.
const ROUNDS_BEFORE_NOTICE: u32 = 2;
/// Scans a game may be missing from before it counts as closed; Proton
/// briefly replaces its processes while starting.
const MISSING_SCANS: u32 = 2;
/// The announcement extension that tells RustyFunPlayer where the game is.
const EXTENSION: &str = "org.rustyfunplayer.edi";
/// How often the service retries while another detector runs.
const LOCK_RETRY: Duration = Duration::from_secs(5);
const USAGE: &str =
    "Usage: rustyfunplayer-detect [--once] [--notify] [--parent PID] [--while-ive]
       [--edi-port PORT] [--ive on|off] [--ive-extension-port PORT] [--ive-companion-port PORT] [--ive-feed-port PORT]

Announces running games with an EDI gallery and a running OpenFunscripter to
RustyFunPlayer over Funlink, and relays IVE to RustyFunPlayer when the
settings enable it.

  --once                     print the running games as JSON and exit
  --notify                   offer to open RustyFunPlayer when it is not running
  --parent PID               exit when process PID exits
  --while-ive                run while IVE is relayed, starting at login meanwhile
  --edi-port PORT            the port games expect EDI on (default 5000)
  --ive on|off               relay IVE, in place of the settings' ive.enabled
  --ive-extension-port PORT  where IVE's extension connects (default 47269)
  --ive-companion-port PORT  where the IVE Companion listens (default 47279)
  --ive-feed-port PORT       where RustyFunPlayer connects (default 47278)";

#[derive(Debug, Default)]
struct Options {
    once: bool,
    notify: bool,
    parent: Option<u32>,
    while_ive: bool,
    edi_port: u16,
    ive: ive::Overrides,
}

fn parse(mut arguments: impl Iterator<Item = String>) -> Result<Options, String> {
    let mut options = Options {
        edi_port: DEFAULT_PORT,
        ..Options::default()
    };
    while let Some(argument) = arguments.next() {
        let mut value = |name: &str| {
            arguments
                .next()
                .ok_or_else(|| format!("{name} needs a value"))
        };
        let port = |name: &str, port: String| {
            port.parse::<u16>()
                .ok()
                .filter(|port| *port != 0)
                .ok_or_else(|| format!("invalid {name} port {port}"))
        };
        match argument.as_str() {
            "--once" => options.once = true,
            "--notify" => options.notify = true,
            "--parent" => {
                let pid = value("--parent")?;
                options.parent = Some(pid.parse().map_err(|_| format!("invalid PID {pid}"))?);
            }
            autostart::ARGUMENT => options.while_ive = true,
            "--edi-port" => options.edi_port = port("EDI", value("--edi-port")?)?,
            "--ive" => {
                options.ive.enabled = Some(match value("--ive")?.as_str() {
                    "on" => true,
                    "off" => false,
                    other => return Err(format!("--ive takes on or off, not {other}")),
                });
            }
            "--ive-extension-port" => {
                options.ive.extension_port =
                    Some(port("extension", value("--ive-extension-port")?)?);
            }
            "--ive-companion-port" => {
                options.ive.companion_port =
                    Some(port("Companion", value("--ive-companion-port")?)?);
            }
            "--ive-feed-port" => {
                options.ive.feed_port = Some(port("feed", value("--ive-feed-port")?)?);
            }
            "--help" | "-h" => return Err(String::new()),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(options)
}

fn main() -> ExitCode {
    let options = match parse(std::env::args().skip(1)) {
        Ok(options) => options,
        Err(error) => {
            if !error.is_empty() {
                eprintln!("{error}\n");
            }
            eprintln!("{USAGE}");
            return if error.is_empty() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(2)
            };
        }
    };
    if options.once {
        let steam = Steam::discover();
        let games: Vec<Value> = Detector::default()
            .scan()
            .iter()
            .filter_map(|game| {
                let (name, root) = describe(game, &steam);
                let mut summary = extension(game, &root)?;
                summary["name"] = json!(name);
                summary["pids"] = json!(game.pids);
                Some(summary)
            })
            .collect();
        println!(
            "{}",
            serde_json::to_string_pretty(&games).unwrap_or_default()
        );
        return ExitCode::SUCCESS;
    }
    // One detector per user. The one RustyFunPlayer starts gives way to a
    // running service; the service waits for RustyFunPlayer's to exit, so
    // detection continues after the app closes.
    let name = rfp_adapters::detector_instance::detector_name();
    let mut waiting = false;
    let _lock = loop {
        match lock(&name) {
            Ok(lock) => break lock,
            Err(_) if options.parent.is_some() || options.while_ive => {
                eprintln!("rustyfunplayer-detect is already running");
                return ExitCode::SUCCESS;
            }
            Err(_) => {
                if !waiting {
                    eprintln!("waiting for the running rustyfunplayer-detect to exit");
                    waiting = true;
                }
                std::thread::sleep(LOCK_RETRY);
            }
        }
    };
    // Scans block their thread; the IVE bridge relays on the other one.
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("cannot start: {error}");
            return ExitCode::FAILURE;
        }
    };
    runtime.block_on(run(options));
    ExitCode::SUCCESS
}

/// Notes which processes exist right when a process of a tracked launch
/// exits, so that `same_launch` can tell a launcher handing over, whose game
/// already runs, from a relaunch, which starts after the exit.
#[derive(Debug)]
struct ExitWatch {
    exits: Exits,
    watched: HashSet<(u32, u64)>,
    sender: std::sync::mpsc::Sender<((u32, u64), HashMap<u32, LaunchProcess>)>,
    receiver: std::sync::mpsc::Receiver<((u32, u64), HashMap<u32, LaunchProcess>)>,
}

impl ExitWatch {
    fn new() -> Self {
        let (sender, receiver) = std::sync::mpsc::channel();
        Self {
            exits: Exits::new(),
            watched: HashSet::new(),
            sender,
            receiver,
        }
    }

    /// The exits noted so far.
    fn collect(&mut self) -> &Exits {
        while let Ok((process, alive)) = self.receiver.try_recv() {
            self.exits.insert(process, alive);
        }
        &self.exits
    }

    /// Watches `processes` and forgets processes no launch holds any more.
    fn follow<'a>(&mut self, processes: impl Iterator<Item = &'a LaunchProcess>) {
        let mut held = HashSet::new();
        for process in processes {
            let key = (process.pid, process.start);
            held.insert(key);
            if self.watched.insert(key) {
                self.watch(process, key);
            }
        }
        self.watched.retain(|key| held.contains(key));
        self.exits.retain(|key, _| held.contains(key));
    }

    fn watch(&self, process: &LaunchProcess, key: (u32, u64)) {
        let Some(exit) = processes::ExitWatch::open(process.pid) else {
            return;
        };
        // The PID may name a newer process by now; its exit stays unknown.
        let current = processes::native().launch(process.pid);
        if current.start != process.start {
            return;
        }
        let sender = self.sender.clone();
        // Each watch waits on its own thread; a launch has few processes.
        std::thread::spawn(move || {
            if exit.wait() {
                let _ = sender.send((key, live_processes()));
            }
        });
    }
}

/// Holds the per-user detector lock until dropped.
fn lock(name: &str) -> std::io::Result<rfp_adapters::detector_instance::Instance> {
    rfp_adapters::detector_instance::claim(name)?
        .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::AddrInUse))
}

/// A game being announced.
#[derive(Debug)]
struct Tracked {
    announcement: Announcement,
    /// The processes of this launch, with their start times.
    launch: Vec<LaunchProcess>,
    announced: Option<Instant>,
    rounds: u32,
    hub_seen: bool,
    notified: bool,
    missing: u32,
}

async fn run(options: Options) {
    let announcer = Announcer::default();
    let mut detector = Detector::default();
    let mut steam = Steam::discover();
    let mut steam_read = Instant::now();
    let mut games: HashMap<PathBuf, Tracked> = HashMap::new();
    let mut launches = Launches::load();
    let mut exits = ExitWatch::new();
    let mut ive = ive::Ive::default();
    let mut ofs = ofs::Ofs::new();
    let mut mpv = mpv::Mpv::new();
    let apps = apps::Apps::new();
    let mut offers = offers::Offers::default();
    let handoff = Handoff::user();
    let login = autostart::Autostart::user();
    let mut login_command = vec![autostart::program(), autostart::ARGUMENT.to_owned()];
    if options.edi_port != DEFAULT_PORT {
        login_command.extend(["--edi-port".to_owned(), options.edi_port.to_string()]);
    }
    let mut terminate =
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).ok();
    loop {
        if options.parent.is_some_and(|pid| !processes::alive(pid)) {
            break;
        }
        if steam_read.elapsed() > Duration::from_secs(60) {
            steam = Steam::discover();
            steam_read = Instant::now();
        }
        let profile = profile().0;
        // A choice made in a running app holds in place of the profile's.
        let settings = match Choice::path().and_then(|path| Choice::load(&path)) {
            Some(enabled) => enabled.then(|| ive::ports(&profile)),
            None => ive::from_settings(&profile),
        };
        let wanted = options.ive.apply(settings).filter(|_| handoff.installed());
        ive.update(wanted, &handoff, &announcer).await;
        if options.while_ive {
            if wanted.is_none() {
                login.remove();
                break;
            }
            login.ensure(&login_command);
        }
        if ive.announce(&announcer).await.is_some()
            && options.notify
            && !ive.hub_seen
            && !ive.notified
            && ive.rounds >= ROUNDS_BEFORE_NOTICE
        {
            ive.notified = true;
            if Preferences::load().offers(ive::ID) {
                notify(
                    "IVE is playing".into(),
                    "Open RustyFunPlayer to play every axis of its scripts.",
                );
            }
        }
        // Apps and devices besides games, offered while the saved settings
        // let the app offer their kind.
        let preferences = Preferences::load();
        let mut found: Vec<Announcement> = ofs.scan(preferences.detect_ofs).into_iter().collect();
        found.extend(mpv.scan());
        found.extend(apps.scan());
        found.extend(devices::scan());
        offers.sync(found, &announcer).await;
        if options.notify {
            for announcement in offers.unanswered(ROUNDS_BEFORE_NOTICE) {
                if let Some((title, body)) = preferences.notice(&announcement) {
                    notify(title, body);
                }
            }
        }
        let running = detector.scan();
        let mut relaunched = Vec::new();
        // One view of the exits per scan, so every decision in it agrees.
        let known = exits.collect().clone();
        for game in &running {
            if let Some(tracked) = games.get_mut(&game.key) {
                // A launch continues while any of its processes runs, such as
                // the game after its launcher exits. When none does, the game
                // was quit and started again between two scans.
                if !same_launch(&tracked.launch, &game.launch, &known, &still_running) {
                    relaunched.push(game.key.clone());
                    continue;
                }
                tracked.launch.clone_from(&game.launch);
                tracked.missing = 0;
                // A better program may appear later, such as the game after
                // its crash handler, or the first process may exit and leave
                // one that names the folder through other links. The name and
                // paths follow it; the ID and session stay.
                let ext = tracked.announcement.ext.get(EXTENSION);
                let moved = ext.is_some_and(|ext| {
                    ext["executable"].as_str() != game.executable.to_str()
                        || ext["config"].as_str() != game.config.to_str()
                });
                if moved {
                    let (name, root) = describe(game, &steam);
                    let session = tracked.announcement.session.clone();
                    if let Some(now) = announcement(game, &name, &root, options.edi_port, session) {
                        tracked.announcement.name = now.name;
                        tracked.announcement.ext = now.ext;
                        tracked.announced = None;
                    }
                }
                continue;
            }
        }
        for key in relaunched {
            if let Some(tracked) = games.remove(&key) {
                bye(&announcer, &tracked.announcement).await;
            }
        }
        for game in &running {
            if games.contains_key(&game.key) {
                continue;
            }
            let (name, root) = describe(game, &steam);
            // A detector that restarts while the game runs keeps its session.
            let session = launches.session(game).unwrap_or_else(funlink::new_session);
            let Some(announcement) = announcement(game, &name, &root, options.edi_port, session)
            else {
                // JSON cannot carry a path that is not UTF-8.
                continue;
            };
            eprintln!("found {name} in {}", root.display());
            games.insert(
                game.key.clone(),
                Tracked {
                    announcement,
                    launch: game.launch.clone(),
                    announced: None,
                    rounds: 0,
                    hub_seen: false,
                    notified: false,
                    missing: 0,
                },
            );
        }
        let mut closed = Vec::new();
        for (key, tracked) in &mut games {
            if !running.iter().any(|game| &game.key == key) {
                tracked.missing += 1;
                if tracked.missing >= MISSING_SCANS {
                    closed.push(key.clone());
                }
            }
        }
        for key in closed {
            if let Some(tracked) = games.remove(&key) {
                eprintln!("{} closed", tracked.announcement.name);
                bye(&announcer, &tracked.announcement).await;
            }
        }
        launches.save(&games);
        exits.follow(games.values().flat_map(|tracked| &tracked.launch));
        for tracked in games.values_mut() {
            if tracked
                .announced
                .is_some_and(|at| at.elapsed() < ANNOUNCE_INTERVAL)
            {
                continue;
            }
            tracked.announced = Some(Instant::now());
            tracked.rounds += 1;
            let mut answered = false;
            for port in funlink::ports() {
                answered |= announcer
                    .announce(port, &tracked.announcement)
                    .await
                    .is_some();
            }
            tracked.hub_seen |= answered;
            if options.notify
                && !tracked.hub_seen
                && !tracked.notified
                && tracked.rounds >= ROUNDS_BEFORE_NOTICE
            {
                tracked.notified = true;
                // RustyFunPlayer is closed, so its saved choices decide.
                if Preferences::load().allows(&tracked.announcement.id) {
                    notify(
                        format!("{} supports EDI", tracked.announcement.name),
                        "Open RustyFunPlayer to play it with your device.",
                    );
                }
            }
        }
        let stop = async {
            match terminate.as_mut() {
                Some(signal) => {
                    signal.recv().await;
                }
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            () = tokio::time::sleep(SCAN_INTERVAL) => {}
            _ = tokio::signal::ctrl_c() => break,
            () = stop => break,
        }
    }
    for tracked in games.values() {
        bye(&announcer, &tracked.announcement).await;
    }
    offers.withdraw(&announcer).await;
    ive.stop(&announcer).await;
}

async fn bye(announcer: &Announcer, announcement: &Announcement) {
    for port in funlink::ports() {
        announcer.bye(port, announcement).await;
    }
}

/// The game's display name and folder, as the EDI library adds it from the
/// same `EdiConfig.json` when the user plays it, widened to hold the running
/// program: a helper beside the configuration can make the library stop at
/// the Edi folder, and an offer must keep the program inside its folder.
fn describe(game: &RunningGame, steam: &Steam) -> (String, PathBuf) {
    let widened = |root: &Path| {
        root.ancestors()
            .find(|folder| game.executable.starts_with(folder) && folder.parent().is_some())
            .map_or_else(|| root.to_path_buf(), Path::to_path_buf)
    };
    match EdiGame::discover(&game.config, steam) {
        Ok(found) => {
            let root = widened(&found.root);
            let found = found.in_folder(root);
            (found.name, found.root)
        }
        Err(_) => {
            // The folder around the configuration, or around its Edi folder.
            let mut root = game
                .config
                .parent()
                .map_or_else(|| game.config.clone(), Path::to_path_buf);
            if root
                .file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case("edi"))
                && let Some(parent) = root.parent()
            {
                root = parent.to_path_buf();
            }
            let root = widened(&root);
            let name = root
                .file_name()
                .map_or_else(|| "Game".into(), |name| name.to_string_lossy().into_owned());
            (name, root)
        }
    }
}

/// The paths RustyFunPlayer adds to its library. `detected` tells it that
/// the endpoint port only echoes its own setting, so it keeps its EDI port.
fn extension(game: &RunningGame, root: &Path) -> Option<Value> {
    Some(json!({
        "root": root.to_str()?,
        "executable": game.executable.to_str()?,
        "config": game.config.to_str()?,
        "detected": true,
    }))
}

/// RustyFunPlayer's saved choices about offers.
#[derive(Debug, Default)]
struct Preferences {
    /// Without Funlink the app cannot show the card the notification promises.
    enabled: bool,
    detect_games: bool,
    detect_ofs: bool,
    detect_mpv: bool,
    detect_devices: bool,
    detect_players: bool,
    detect_intiface: bool,
    never_ask: Vec<String>,
}

impl Preferences {
    /// The saved choices, with the never-ask answers given in the app.
    fn load() -> Self {
        let (settings, file) = profile();
        // The app keeps the never-ask answers given in it beside the profile.
        let mut preferences = Self::from_settings(&settings);
        let Some(file) = file else {
            return preferences;
        };
        let changes = NeverAskChanges::load(&NeverAskChanges::path(file.path()));
        preferences
            .never_ask
            .retain(|id| !changes.removed.contains(id));
        preferences
            .never_ask
            .extend(changes.added.into_iter().map(|never| never.id));
        preferences
    }

    fn from_settings(settings: &Value) -> Self {
        let funlink = &settings["funlink"];
        Self {
            enabled: funlink["enabled"].as_bool().unwrap_or(true),
            detect_games: funlink["detect_games"].as_bool().unwrap_or(true),
            detect_ofs: funlink["detect_ofs"].as_bool().unwrap_or(true),
            detect_mpv: funlink["detect_mpv"].as_bool().unwrap_or(true),
            detect_devices: funlink["detect_devices"].as_bool().unwrap_or(true),
            detect_players: funlink["detect_players"].as_bool().unwrap_or(true),
            detect_intiface: funlink["detect_intiface"].as_bool().unwrap_or(true),
            never_ask: funlink["never_ask"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|never| never["id"].as_str().map(str::to_owned))
                .collect(),
        }
    }

    fn allows(&self, id: &str) -> bool {
        self.detect_games && self.offers(id)
    }

    /// The notification that offers to open the app for a detected app or
    /// device, while the app would offer it.
    fn notice(&self, announcement: &Announcement) -> Option<(String, &'static str)> {
        let (detected, title, body) = if announcement.id == ofs::ID {
            (
                self.detect_ofs,
                "OpenFunscripter is running".to_owned(),
                "Open RustyFunPlayer to play its script with your device.",
            )
        } else if announcement.service(MPV_PROTOCOL).is_some() {
            (
                self.detect_mpv,
                "mpv is playing".to_owned(),
                "Open RustyFunPlayer to play the scripts of its videos.",
            )
        } else if announcement.service(TCODE_SERIAL_PROTOCOL).is_some() {
            (
                self.detect_devices,
                format!("{} is plugged in", announcement.name),
                "Open RustyFunPlayer to play on it as a TCode device.",
            )
        } else if announcement.service(VLC_PROTOCOL).is_some()
            || announcement.service(MPC_PROTOCOL).is_some()
        {
            (
                self.detect_players,
                format!("{} is running", announcement.name),
                "Open RustyFunPlayer to play the scripts of its videos.",
            )
        } else if announcement.service(BUTTPLUG_PROTOCOL).is_some() {
            (
                self.detect_intiface,
                format!("{} is running", announcement.name),
                "Open RustyFunPlayer to play on its devices.",
            )
        } else {
            return None;
        };
        (detected && self.offers(&announcement.id)).then_some((title, body))
    }

    /// Whether the app would offer the peer `id`, apart from game detection.
    fn offers(&self, id: &str) -> bool {
        self.enabled && !self.never_ask.iter().any(|never| never == id)
    }
}

/// The managed profile, as the app reads it, or else the saved one, and the
/// file the app saves.
fn profile() -> (Value, Option<SettingsFile>) {
    let Ok(file) = SettingsFile::discover(false) else {
        return (Value::Null, None);
    };
    let settings = match file.load_managed::<Value>() {
        Ok(Some((_, settings))) => settings,
        _ => file.load::<Value>().ok().flatten().unwrap_or(Value::Null),
    };
    (settings, Some(file))
}

/// The sessions of running games, kept in the user's runtime folder, so a
/// detector that restarts while a game runs announces the same session and
/// the answers given to it still hold.
#[derive(Debug)]
struct Launches {
    path: Option<PathBuf>,
    saved: Value,
}

impl Launches {
    fn load() -> Self {
        let folder = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
        // macOS gives each user a private temporary folder instead.
        #[cfg(target_os = "macos")]
        let folder = folder.or_else(|| Some(rfp_adapters::detector_instance::private_temp_dir()));
        Self::at(folder.map(|directory| directory.join("rustyfunplayer-detect.json")))
    }

    fn at(path: Option<PathBuf>) -> Self {
        let saved = path
            .as_ref()
            .and_then(|path| fs::read(path).ok())
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or(Value::Null);
        Self { path, saved }
    }

    /// The session a previous detector announced for this launch, while a
    /// process of it still runs. No detector saw what happened in between, so
    /// a new process may belong to a launch started again meanwhile, such as
    /// while game detection was off.
    fn session(&self, game: &RunningGame) -> Option<String> {
        let entry = &self.saved[game.key.to_str()?];
        let launch: Vec<LaunchProcess> = serde_json::from_value(entry["launch"].clone()).ok()?;
        let session = entry["session"].as_str()?;
        let valid = (8..=32).contains(&session.len())
            && session.bytes().all(|byte| byte.is_ascii_alphanumeric());
        let carried = launch.iter().any(|earlier| {
            game.launch
                .iter()
                .any(|later| later.pid == earlier.pid && later.start == earlier.start)
        });
        (valid && carried).then(|| session.to_owned())
    }

    fn save(&mut self, games: &HashMap<PathBuf, Tracked>) {
        let current = Value::Object(
            games
                .iter()
                .filter_map(|(key, tracked)| {
                    let entry = json!({
                        "session": tracked.announcement.session,
                        "launch": tracked.launch,
                    });
                    Some((key.to_str()?.to_owned(), entry))
                })
                .collect(),
        );
        if current == self.saved {
            return;
        }
        self.saved = current;
        let Some(path) = &self.path else {
            return;
        };
        // Written beside and renamed, so a reader never sees half a file.
        let partial = path.with_extension("json.partial");
        let written = serde_json::to_vec(&self.saved)
            .map_err(std::io::Error::other)
            .and_then(|bytes| fs::write(&partial, bytes))
            .and_then(|()| fs::rename(&partial, path));
        if let Err(error) = written {
            eprintln!("cannot remember running games: {error}");
        }
    }
}

fn announcement(
    game: &RunningGame,
    name: &str,
    root: &Path,
    edi_port: u16,
    session: String,
) -> Option<Announcement> {
    let mut ext = serde_json::Map::new();
    ext.insert(EXTENSION.into(), extension(game, root)?);
    let name: String = name
        .chars()
        .filter(|character| !character.is_control())
        .take(64)
        .collect();
    Some(Announcement {
        id: funlink::edi_game_id(&game.config),
        session,
        name: if name.trim().is_empty() {
            "Game".into()
        } else {
            name
        },
        version: None,
        icon: None,
        services: vec![Service {
            protocol: EDI_PROTOCOL.into(),
            endpoint: format!("http://127.0.0.1:{edi_port}/"),
            features: Vec::new(),
        }],
        ext,
    })
}

/// Offers to open RustyFunPlayer; waits for the click on its own thread.
#[cfg(not(target_os = "macos"))]
fn notify(title: String, body: &'static str) {
    std::thread::spawn(move || {
        let output = Command::new("notify-send")
            .args([
                "--app-name=RustyFunPlayer",
                "--icon=io.github.faplandpartydev.RustyFunPlayer",
                "--hint=string:desktop-entry:io.github.faplandpartydev.RustyFunPlayer",
                "--action=open=Open RustyFunPlayer",
                "--wait",
                &title,
                body,
            ])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output();
        let clicked =
            output.is_ok_and(|output| String::from_utf8_lossy(&output.stdout).trim() == "open");
        if clicked {
            let program =
                std::env::var_os("RFP_EXECUTABLE").unwrap_or_else(|| "rustyfunplayer".into());
            // Inside a service, the app gets its own scope, so restarting the
            // service does not close it.
            let mut command = if std::env::var_os("INVOCATION_ID").is_some() {
                let mut command = Command::new("systemd-run");
                command.args(["--user", "--scope", "--quiet", "--collect", "--"]);
                command.arg(&program);
                command
            } else {
                Command::new(&program)
            };
            if let Err(error) = command.stdin(Stdio::null()).spawn() {
                eprintln!("cannot open RustyFunPlayer: {error}");
            }
        }
    });
}

/// Offers to open RustyFunPlayer in a dialog, since a notification from a
/// script cannot open the app; waits for the answer on its own thread.
#[cfg(target_os = "macos")]
fn notify(title: String, body: &'static str) {
    std::thread::spawn(move || {
        const OPEN: &str = "Open RustyFunPlayer";
        let answer = pages::dialog(&title, body, &["Not now", OPEN], "Not now", OPEN);
        if answer.as_deref() != Some(OPEN) {
            return;
        }
        let mut command = match std::env::var_os("RFP_EXECUTABLE") {
            Some(program) => Command::new(program),
            None => {
                // The app bundle the detector ships in, else the installed app.
                let bundle = std::env::current_exe().ok().and_then(|exe| {
                    exe.ancestors()
                        .find(|folder| {
                            folder
                                .extension()
                                .is_some_and(|extension| extension == "app")
                        })
                        .map(Path::to_path_buf)
                });
                let mut command = Command::new("/usr/bin/open");
                match bundle {
                    Some(bundle) => command.arg(bundle),
                    None => command.args(["-b", "io.github.faplandpartydev.RustyFunPlayer"]),
                };
                command
            }
        };
        if let Err(error) = command.stdin(Stdio::null()).spawn() {
            eprintln!("cannot open RustyFunPlayer: {error}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_parse_and_reject_unknown_ones() {
        let parsed = parse(
            ["--notify", "--parent", "42", "--edi-port", "5001"]
                .map(String::from)
                .into_iter(),
        );
        let Ok(options) = parsed else {
            panic!("{parsed:?}");
        };
        assert!(options.notify && !options.once);
        assert_eq!(options.parent, Some(42));
        assert_eq!(options.edi_port, 5001);
        assert!(parse(["--edi-port", "0"].map(String::from).into_iter()).is_err());
        let parsed = parse(
            ["--ive", "on", "--ive-companion-port", "48000"]
                .map(String::from)
                .into_iter(),
        );
        let Ok(options) = parsed else {
            panic!("{parsed:?}");
        };
        assert_eq!(options.ive.enabled, Some(true));
        assert_eq!(options.ive.companion_port, Some(48000));
        assert!(parse(["--ive", "maybe"].map(String::from).into_iter()).is_err());
        assert!(parse(["--bogus"].map(String::from).into_iter()).is_err());
    }

    #[test]
    fn only_one_detector_holds_the_lock() -> std::io::Result<()> {
        let name = format!("rustyfunplayer-detect-test-{}", std::process::id());
        let held = lock(&name)?;
        assert!(lock(&name).is_err());
        drop(held);
        lock(&name).map(drop)
    }

    #[test]
    fn unreal_games_are_named_after_the_folder_the_library_adds()
    -> Result<(), Box<dyn std::error::Error>> {
        let folder = tempfile::tempdir()?;
        let root = folder.path().join("Unreal Game");
        let shipping = root.join("Game/Binaries/Win64/Game-Win64-Shipping.exe");
        for file in [
            &shipping,
            &root.join("Unreal Game.exe"),
            &root.join("Edi/EdiConfig.json"),
        ] {
            fs::create_dir_all(file.parent().ok_or("parent")?)?;
            fs::write(file, b"MZ")?;
        }
        let game = RunningGame {
            executable: shipping,
            config: root.join("Edi/EdiConfig.json"),
            key: PathBuf::new(),
            launch: Vec::new(),
            pids: vec![1],
        };
        let (name, described) = describe(&game, &Steam::default());
        assert_eq!(described, root);
        assert_eq!(name, "Unreal Game");
        Ok(())
    }

    #[test]
    fn a_helper_beside_the_configuration_keeps_the_program_in_the_folder()
    -> Result<(), Box<dyn std::error::Error>> {
        let folder = tempfile::tempdir()?;
        let root = folder.path().join("Game");
        let program = root.join("bin/game");
        for file in [
            &program,
            &root.join("Edi/EdiConfig.json"),
            &root.join("Edi/launch-edi.sh"),
        ] {
            fs::create_dir_all(file.parent().ok_or("parent")?)?;
            fs::write(file, b"")?;
        }
        let game = RunningGame {
            executable: program,
            config: root.join("Edi/EdiConfig.json"),
            key: PathBuf::new(),
            launch: Vec::new(),
            pids: vec![1],
        };
        // The library stops at the Edi folder, which holds a program.
        let found = EdiGame::discover(&game.config, &Steam::default())?;
        assert_eq!(found.root, root.join("Edi"));
        let (name, described) = describe(&game, &Steam::default());
        assert_eq!(described, root);
        assert_eq!(name, "Game");
        let paths = extension(&game, &described).ok_or("paths")?;
        assert_eq!(paths["root"], json!(root.to_str()));
        Ok(())
    }

    #[test]
    fn announcements_are_valid_and_stable_per_folder() -> Result<(), &'static str> {
        let game = RunningGame {
            executable: PathBuf::from("/games/Post Nut Calamity/Post Nut Calamity.exe"),
            config: PathBuf::from("/games/Post Nut Calamity/Edi/EdiConfig.json"),
            key: PathBuf::new(),
            launch: Vec::new(),
            pids: vec![1],
        };
        let root = Path::new("/games/Post Nut Calamity");
        let first = announcement(
            &game,
            "Post Nut Calamity",
            root,
            5000,
            funlink::new_session(),
        )
        .ok_or("announcement")?;
        let second = announcement(
            &game,
            "Post Nut Calamity",
            root,
            5000,
            funlink::new_session(),
        )
        .ok_or("announcement")?;
        assert_eq!(first.validate(), Ok(()));
        assert_eq!(first.id, second.id);
        assert_ne!(first.session, second.session);
        assert_eq!(first.services[0].endpoint, "http://127.0.0.1:5000/");
        assert_eq!(
            first.ext[EXTENSION]["config"],
            json!("/games/Post Nut Calamity/Edi/EdiConfig.json")
        );
        assert_eq!(first.ext[EXTENSION]["detected"], json!(true));
        Ok(())
    }

    #[test]
    fn a_restarted_detector_keeps_the_session_of_a_running_launch()
    -> Result<(), Box<dyn std::error::Error>> {
        let folder = tempfile::tempdir()?;
        let path = folder.path().join("rustyfunplayer-detect.json");
        let process = |pid, start, group| LaunchProcess {
            pid,
            start,
            group,
            parent: 1,
        };
        let game = |launch: Vec<LaunchProcess>| RunningGame {
            executable: PathBuf::from("/games/Castle/Castle.exe"),
            config: PathBuf::from("/games/Castle/Edi/EdiConfig.json"),
            key: PathBuf::from("/games/Castle/Edi/EdiConfig.json"),
            launch,
            pids: vec![1, 2],
        };
        let running = game(vec![process(1, 100, 1), process(2, 105, 1)]);
        let root = Path::new("/games/Castle");
        let announcement = announcement(&running, "Castle", root, 5000, "castle12345".into())
            .ok_or("announcement")?;
        let tracked = Tracked {
            announcement,
            launch: running.launch.clone(),
            announced: None,
            rounds: 0,
            hub_seen: false,
            notified: false,
            missing: 0,
        };
        Launches::at(Some(path.clone())).save(&HashMap::from([(running.key.clone(), tracked)]));
        let restarted = Launches::at(Some(path));
        // The launcher exited while the detector was down.
        assert_eq!(
            restarted
                .session(&game(vec![process(2, 105, 1)]))
                .as_deref(),
            Some("castle12345")
        );
        assert_eq!(restarted.session(&game(vec![process(7, 950, 7)])), None);
        // A runner that does not lead the group started the game again while
        // no detector ran, such as while game detection was off.
        let again = LaunchProcess {
            parent: 9,
            ..process(3, 300, 1)
        };
        assert_eq!(restarted.session(&game(vec![again])), None);
        Ok(())
    }

    #[test]
    fn games_in_folders_json_cannot_name_are_skipped() {
        use std::os::unix::ffi::OsStrExt;
        let folder = PathBuf::from(std::ffi::OsStr::from_bytes(b"/games/\xff"));
        let game = RunningGame {
            executable: folder.join("Game.exe"),
            config: folder.join("Edi/EdiConfig.json"),
            key: PathBuf::new(),
            launch: Vec::new(),
            pids: vec![1],
        };
        assert!(announcement(&game, "Game", &folder, 5000, funlink::new_session()).is_none());
        let (_, root) = describe(&game, &Steam::default());
        assert_eq!(root, folder);
    }

    #[test]
    fn saved_choices_decide_notifications() {
        let settings = json!({"funlink": {"never_ask": [{"id": "edi-1", "name": "Castle"}]}});
        let preferences = Preferences::from_settings(&settings);
        assert!(!preferences.allows("edi-1"));
        assert!(preferences.allows("edi-2"));
        let off = json!({"funlink": {"detect_games": false}});
        assert!(!Preferences::from_settings(&off).allows("edi-2"));
        let closed = json!({"funlink": {"enabled": false}});
        assert!(!Preferences::from_settings(&closed).allows("edi-2"));
        assert!(Preferences::from_settings(&Value::Null).allows("edi-2"));
        // IVE is offered without game detection.
        assert!(Preferences::from_settings(&off).offers(ive::ID));
        assert!(!Preferences::from_settings(&closed).offers(ive::ID));
        // Detected apps and devices have their own switches.
        let detected = |protocol: &str, id: &str| Announcement {
            id: id.into(),
            session: "abcdefgh12".into(),
            name: "Found".into(),
            version: None,
            icon: None,
            services: vec![Service {
                protocol: protocol.into(),
                endpoint: "unix://127.0.0.1/x".into(),
                features: Vec::new(),
            }],
            ext: serde_json::Map::new(),
        };
        let ofs = detected("ofs-ws", ofs::ID);
        let mpv = detected(MPV_PROTOCOL, "mpv-1");
        let device = detected(TCODE_SERIAL_PROTOCOL, "serial-1");
        let vlc = detected(VLC_PROTOCOL, "vlc-8080");
        let mpc = detected(MPC_PROTOCOL, "mpc-hc-13579");
        let intiface = detected(BUTTPLUG_PROTOCOL, "intiface-12345");
        let all = Preferences::from_settings(&off);
        assert!(
            [&ofs, &mpv, &device, &vlc, &mpc, &intiface]
                .iter()
                .all(|found| all.notice(found).is_some())
        );
        assert_eq!(
            all.notice(&device).map(|(title, _)| title).as_deref(),
            Some("Found is plugged in")
        );
        let none = Preferences::from_settings(&json!({"funlink": {
            "detect_ofs": false, "detect_mpv": false, "detect_devices": false,
            "detect_players": false, "detect_intiface": false
        }}));
        assert!(
            [&ofs, &mpv, &device, &vlc, &mpc, &intiface]
                .iter()
                .all(|found| none.notice(found).is_none())
        );
        assert!(none.allows("edi-2"));
        let never = json!({"funlink": {"never_ask": [{"id": ofs::ID, "name": "OpenFunscripter"}]}});
        assert!(Preferences::from_settings(&never).notice(&ofs).is_none());
        assert!(Preferences::from_settings(&closed).notice(&mpv).is_none());
    }
}
