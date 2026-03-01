use std::{
    collections::VecDeque,
    env,
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU8, Ordering::Relaxed},
        mpsc::{self, Receiver, SyncSender},
    },
    thread::{self, JoinHandle},
};

use jiff::{Timestamp, civil::DateTime};
use log::{Level, Log, Metadata, Record};
use serde::{Deserialize, Serialize};

pub(crate) const UI: &str = "rfp::ui";
pub(crate) const JSON: &str = "rfp::json";
pub(crate) const FATAL: &str = "rfp::fatal";
const LOG_FILE: &str = "application.log";
const MAX_BYTES: u64 = 5 * 1024 * 1024;
const MAX_ARCHIVES: usize = 10;
/// Recent records of the application targets, kept in memory for MCP clients.
const RECENT_RECORDS: usize = 500;

static RECENT: Mutex<VecDeque<Entry>> = Mutex::new(VecDeque::new());
static DIRECTORY: Mutex<Option<PathBuf>> = Mutex::new(None);

pub(crate) fn directory() -> Option<PathBuf> {
    DIRECTORY.lock().ok()?.clone()
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Entry {
    pub time: String,
    pub level: LogLevel,
    pub target: String,
    pub message: String,
}

/// The latest `limit` records at or above `minimum`, oldest first. Records
/// below Info are not kept.
pub(crate) fn recent(minimum: LogLevel, limit: usize) -> Vec<Entry> {
    let recent = RECENT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut entries: Vec<_> = recent
        .iter()
        .rev()
        .filter(|entry| entry.level as u8 >= minimum as u8)
        .take(limit)
        .cloned()
        .collect();
    entries.reverse();
    entries
}

fn remember(record: &Record) {
    let target = record.target();
    if record.level() > Level::Info || matches!(target, UI | JSON) || !file_target_enabled(target) {
        return;
    }
    let entry = Entry {
        time: Timestamp::now()
            .strftime("%Y-%m-%dT%H:%M:%S%.3fZ")
            .to_string(),
        level: file_level(record.level(), target),
        target: target.to_owned(),
        message: record.args().to_string(),
    };
    let mut recent = RECENT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if recent.len() == RECENT_RECORDS {
        recent.pop_front();
    }
    recent.push_back(entry);
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[repr(u8)]
#[serde(rename_all = "snake_case")]
pub(crate) enum LogLevel {
    Trace,
    Debug,
    #[default]
    Info,
    Warn,
    Error,
    Fatal,
    Off,
}

impl LogLevel {
    pub const ALL: [Self; 7] = [
        Self::Trace,
        Self::Debug,
        Self::Info,
        Self::Warn,
        Self::Error,
        Self::Fatal,
        Self::Off,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Trace => "Trace",
            Self::Debug => "Debug",
            Self::Info => "Info",
            Self::Warn => "Warn",
            Self::Error => "Error",
            Self::Fatal => "Fatal",
            Self::Off => "Off",
        }
    }

    pub(crate) fn write(self, message: &str) {
        let level = match self {
            Self::Trace => Level::Trace,
            Self::Debug => Level::Debug,
            Self::Info => Level::Info,
            Self::Warn => Level::Warn,
            Self::Error | Self::Fatal => Level::Error,
            Self::Off => return,
        };
        let target = if self == Self::Fatal {
            FATAL
        } else {
            "rustyfunplayer::shortcut"
        };
        log::log!(target: target, level, "{message}");
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Preferences {
    pub level: LogLevel,
    pub ui: bool,
    pub json: bool,
}

static MINIMUM: AtomicU8 = AtomicU8::new(LogLevel::Info as u8);
static ENABLE_UI: AtomicBool = AtomicBool::new(false);
static ENABLE_JSON: AtomicBool = AtomicBool::new(false);

impl Preferences {
    pub fn apply(self) {
        MINIMUM.store(self.level as u8, Relaxed);
        ENABLE_UI.store(self.ui, Relaxed);
        ENABLE_JSON.store(self.json, Relaxed);
    }
}

struct Logger {
    console: env_logger::Logger,
    file: Option<SyncSender<Option<String>>>,
}

impl Logger {
    fn file_enabled(&self, metadata: &Metadata) -> bool {
        let target = metadata.target();
        if self.file.is_none() || !file_target_enabled(target) {
            return false;
        }
        let level = file_level(metadata.level(), target);
        level as u8 >= MINIMUM.load(Relaxed)
    }
}

fn file_target_enabled(target: &str) -> bool {
    match target {
        UI => ENABLE_UI.load(Relaxed),
        JSON => ENABLE_JSON.load(Relaxed),
        FATAL | "rustyfunplayer" => true,
        _ => target.starts_with("rustyfunplayer::"),
    }
}

fn file_level(level: Level, target: &str) -> LogLevel {
    match level {
        Level::Trace => LogLevel::Trace,
        Level::Debug => LogLevel::Debug,
        Level::Info => LogLevel::Info,
        Level::Warn => LogLevel::Warn,
        Level::Error if target == FATAL => LogLevel::Fatal,
        Level::Error => LogLevel::Error,
    }
}

impl Log for Logger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        self.file_enabled(metadata) || self.console.enabled(metadata)
    }

    fn log(&self, record: &Record) {
        self.console.log(record);
        remember(record);
        if let Some(file) = &self.file
            && self.file_enabled(record.metadata())
        {
            let timestamp = Timestamp::now().strftime("%Y-%m-%dT%H:%M:%S%.3fZ");
            let level = file_level(record.level(), record.target()).label();
            let target = record.target();
            let _ = file.try_send(Some(format!(
                "{timestamp} {level:<5} {target} {}\n",
                record.args()
            )));
        }
    }

    fn flush(&self) {
        self.console.flush();
    }
}

struct Writer {
    sender: SyncSender<Option<String>>,
    thread: JoinHandle<()>,
}

pub(crate) struct Session {
    writer: Option<Writer>,
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Some(writer) = self.writer.take() {
            let Writer { sender, thread } = writer;
            let _ = sender.send(None);
            if thread.join().is_err() {
                eprintln!("RustyFunPlayer log writer stopped unexpectedly");
            }
        }
    }
}

pub(crate) fn start(settings_path: &Path, portable: bool, preferences: Preferences) -> Session {
    preferences.apply();
    let directory = log_directory(settings_path, portable);
    *DIRECTORY.lock().unwrap_or_else(|e| e.into_inner()) = Some(directory.clone());
    let writer = match open_writer(directory) {
        Ok(writer) => Some(writer),
        Err(error) => {
            eprintln!("Cannot open RustyFunPlayer application log: {error}");
            None
        }
    };
    let logger = Logger {
        console: env_logger::Builder::from_default_env().build(),
        file: writer.as_ref().map(|writer| writer.sender.clone()),
    };
    if log::set_boxed_logger(Box::new(logger)).is_ok() {
        log::set_max_level(log::LevelFilter::Trace);
    }
    Session { writer }
}

fn log_directory(settings_path: &Path, portable: bool) -> PathBuf {
    let parent = settings_path.parent().unwrap_or_else(|| Path::new("."));
    if !portable && cfg!(any(target_os = "linux", target_os = "macos")) {
        let absolute_env = |name| {
            env::var_os(name)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
        };
        if let Some(state) = absolute_env("XDG_STATE_HOME")
            .or_else(|| absolute_env("HOME").map(|home| home.join(".local/state")))
        {
            return state.join("rustyfunplayer");
        }
    }
    parent.join("Logs")
}

fn open_writer(directory: PathBuf) -> io::Result<Writer> {
    let (sender, receiver) = mpsc::sync_channel(1024);
    let thread = thread::Builder::new()
        .name("rfp-log".into())
        .spawn(move || {
            if let Err(error) = write_entries(directory, receiver) {
                eprintln!("Cannot write RustyFunPlayer application log: {error}");
            }
        })?;
    Ok(Writer { sender, thread })
}

fn write_entries(directory: PathBuf, receiver: Receiver<Option<String>>) -> io::Result<()> {
    let Ok(Some(first)) = receiver.recv() else {
        return Ok(());
    };
    let mut file = ApplicationLog::open(directory)?;
    file.write(&first)?;
    while let Ok(Some(line)) = receiver.recv() {
        file.write(&line)?;
    }
    Ok(())
}

struct ApplicationLog {
    directory: PathBuf,
    _lock: File,
    file: Option<File>,
    bytes: u64,
}

impl ApplicationLog {
    fn open(directory: PathBuf) -> io::Result<Self> {
        let mut directories = fs::DirBuilder::new();
        directories.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            directories.mode(0o700);
        }
        directories.create(&directory)?;
        let lock = append_file(&directory.join(".application.lock"))?;
        lock.try_lock().map_err(io::Error::from)?;
        let mut log = Self {
            directory,
            _lock: lock,
            file: None,
            bytes: 0,
        };
        log.rotate()?;
        Ok(log)
    }

    fn write(&mut self, line: &str) -> io::Result<()> {
        let size = line.len() as u64;
        if self.bytes > 0 && self.bytes.saturating_add(size) > MAX_BYTES {
            self.rotate()?;
        }
        let file = self
            .file
            .as_mut()
            .ok_or_else(|| io::Error::other("application log is closed"))?;
        file.write_all(line.as_bytes())?;
        self.bytes += size;
        Ok(())
    }

    fn rotate(&mut self) -> io::Result<()> {
        self.file.take();
        let active = self.directory.join(LOG_FILE);
        let date = Timestamp::now().strftime("%Y%m%d-%H%M%S%9f");
        let archive = self.directory.join(format!("application.{date}.log"));
        match fs::rename(&active, archive) {
            Ok(()) => self.prune()?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        let file = append_file(&active)?;
        self.bytes = file.metadata()?.len();
        self.file = Some(file);
        Ok(())
    }

    fn prune(&self) -> io::Result<()> {
        let mut archives = Vec::new();
        for entry in fs::read_dir(&self.directory)? {
            let entry = entry?;
            if entry.file_type()?.is_file() && entry.file_name().to_str().is_some_and(is_archive) {
                archives.push(entry.path());
            }
        }
        archives.sort_unstable();
        let excess = archives.len().saturating_sub(MAX_ARCHIVES);
        for archive in archives.into_iter().take(excess) {
            fs::remove_file(archive)?;
        }
        Ok(())
    }
}

fn append_file(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

fn is_archive(name: &str) -> bool {
    let Some(stamp) = name
        .strip_prefix("application.")
        .and_then(|n| n.strip_suffix(".log"))
    else {
        return false;
    };
    let Some((date, time)) = stamp.split_once('-') else {
        return false;
    };
    date.len() == 8
        && time.len() == 15
        && date
            .bytes()
            .chain(time.bytes())
            .all(|byte| byte.is_ascii_digit())
        && DateTime::strptime("%Y%m%d-%H%M%S%9f", stamp).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotates_on_start_and_at_size_without_pruning_other_files() -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        let root = directory.path();
        fs::write(root.join(LOG_FILE), vec![b'a'; 10])?;
        fs::write(root.join("application.notes.log"), "notes")?;
        for day in 1..=10 {
            fs::write(
                root.join(format!("application.200001{day:02}-123456000000000.log")),
                "old",
            )?;
        }
        {
            let mut log = ApplicationLog::open(root.to_owned())?;
            assert_eq!(log.bytes, 0);
            assert!(
                !root
                    .join("application.20000101-123456000000000.log")
                    .exists()
            );
            assert!(
                ApplicationLog::open(root.to_owned()).is_err(),
                "second writer shares the file lock"
            );
            log.write(&"b".repeat(MAX_BYTES as usize))?;
            log.write("new\n")?;
            assert_eq!(log.bytes, 4);
        }
        assert_eq!(fs::read_to_string(root.join(LOG_FILE))?, "new\n");
        assert_eq!(
            fs::read_to_string(root.join("application.notes.log"))?,
            "notes"
        );
        let archives = fs::read_dir(root)?
            .filter_map(Result::ok)
            .filter(|entry| entry.file_name().to_str().is_some_and(is_archive))
            .count();
        assert_eq!(archives, MAX_ARCHIVES);
        assert!(
            !root
                .join("application.20000102-123456000000000.log")
                .exists()
        );
        Ok(())
    }

    #[test]
    fn considers_only_explicitly_tagged_errors_fatal() {
        assert_eq!(file_level(Level::Error, FATAL), LogLevel::Fatal);
        assert_eq!(file_level(Level::Error, "rustyfunplayer"), LogLevel::Error);
        assert_eq!(file_level(Level::Warn, FATAL), LogLevel::Warn);
    }
}
