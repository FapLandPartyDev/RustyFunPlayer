//! Finds running games that ship an EDI gallery, so a hub can offer to play
//! them. Reads the running processes, so it works for native games and for
//! Windows games under Wine or Proton, whose Windows paths map through the
//! prefix's drives.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    ffi::OsStr,
    fs,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use super::{
    gallery::{CONFIG_FILE, DEFINITIONS_FILE, config_gallery, is_cubilink_gallery},
    game::is_helper,
    launch::is_shell_script,
    processes::{ProcDir, Processes, native, parse_environment},
};

/// Folders above a program that may hold the game's `Edi` folder. Unreal
/// games start from `Binaries/Win64`, three levels below it.
const ANCESTORS: usize = 3;

/// Where shared programs live; their folders never hold a game.
#[cfg(not(target_os = "macos"))]
const SYSTEM: &[&str] = &[
    "/nix/store",
    "/run/current-system",
    "/usr",
    "/bin",
    "/sbin",
    "/lib",
    "/etc",
    "/proc",
    "/sys",
];

/// Where shared programs live; their folders never hold a game. macOS keeps
/// its own below `/System`, and Homebrew its packages below its prefix.
#[cfg(target_os = "macos")]
const SYSTEM: &[&str] = &[
    "/nix/store",
    "/run/current-system",
    "/usr",
    "/bin",
    "/sbin",
    "/etc",
    "/private/etc",
    "/System",
    "/Library/Apple",
    "/opt/homebrew/Cellar",
    "/usr/local/Cellar",
];

/// A running game with an EDI gallery beside its program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunningGame {
    pub executable: PathBuf,
    /// The `EdiConfig.json` beside `executable`, or else the gallery folder in
    /// its `Edi` folder or the `Gallery` folder CubiLink syncs into, with the
    /// same links.
    pub config: PathBuf,
    /// The configuration with links resolved: the same for every process of
    /// the game, however it was launched.
    pub key: PathBuf,
    /// The game's own processes, which identify this launch; helpers such as a
    /// crash handler may outlive it and are left out.
    pub launch: Vec<LaunchProcess>,
    pub pids: Vec<u32>,
}

#[derive(Debug)]
pub struct Detector {
    processes: Box<dyn Processes>,
    uid: Option<u32>,
    own_pid: u32,
    /// Program path to its EDI configuration or gallery folder, or `None`
    /// when it has neither.
    programs: HashMap<PathBuf, Option<PathBuf>>,
    folders: HashMap<PathBuf, Option<PathBuf>>,
}

impl Default for Detector {
    fn default() -> Self {
        Self::with_processes(native())
    }
}

impl Detector {
    /// Scans processes below `proc`, owned by the user who owns `proc/self`.
    pub fn with_proc(proc: PathBuf) -> Self {
        Self::with_processes(Box::new(ProcDir::new(proc)))
    }

    /// Scans `processes` owned by the scanning user.
    pub fn with_processes(processes: Box<dyn Processes>) -> Self {
        let uid = processes.user();
        Self {
            processes,
            uid,
            own_pid: std::process::id(),
            programs: HashMap::new(),
            folders: HashMap::new(),
        }
    }

    /// The user's running games that have an EDI gallery, one per gallery.
    /// A game's crash handler or launcher counts as the same game.
    pub fn scan(&mut self) -> Vec<RunningGame> {
        let mut games: BTreeMap<PathBuf, RunningGame> = BTreeMap::new();
        let mut running = HashSet::new();
        for pid in self.processes.pids() {
            if pid == self.own_pid {
                continue;
            }
            let owned = self
                .processes
                .owner(pid)
                .is_some_and(|owner| self.uid.is_none_or(|uid| owner == uid));
            if !owned {
                continue;
            }
            for program in programs(&*self.processes, pid) {
                // The gallery sits beside the program as launched, which may be a
                // link into another folder, and paths stay as the library knows
                // them. Only the grouping resolves links, so a program named
                // through two links counts once.
                running.insert(program.clone());
                let Some(config) = self.config_for(&program) else {
                    continue;
                };
                let key = fs::canonicalize(&config).unwrap_or_else(|_| config.clone());
                let game = games.entry(key.clone()).or_insert_with(|| RunningGame {
                    executable: program.clone(),
                    config: config.clone(),
                    key,
                    launch: Vec::new(),
                    pids: Vec::new(),
                });
                if !game.pids.contains(&pid) {
                    game.pids.push(pid);
                }
                if !is_helper(&program) && !game.launch.iter().any(|known| known.pid == pid) {
                    game.launch.push(self.processes.launch(pid));
                }
                // The program and its configuration come from one process, so
                // both name the game folder through the same links.
                if program_rank(&program) > program_rank(&game.executable) {
                    game.executable = program;
                    game.config = config;
                }
            }
        }
        // A crash handler that outlives the game does not keep it running.
        games.retain(|_, game| !is_helper(&game.executable));
        // Forget programs that stopped, so a gallery installed since is found
        // when the game starts again.
        let before = self.programs.len();
        self.programs.retain(|program, _| running.contains(program));
        if self.programs.len() != before {
            self.folders.clear();
        }
        games.into_values().collect()
    }

    /// Finds a shell script still running in the launch of the selected gallery.
    pub fn launch_script(&mut self, root: &Path, gallery: &Path) -> Option<PathBuf> {
        let root = fs::canonicalize(root).ok()?;
        let gallery = fs::canonicalize(gallery).ok()?;
        let gallery_folder = config_gallery(&gallery).and_then(|path| fs::canonicalize(path).ok());
        let is_gallery_folder = gallery.is_dir();
        let games = self.scan();
        let detector = &*self;
        let mut scripts = games
            .iter()
            .filter(|game| {
                game.key == gallery
                    || gallery_folder.as_ref() == Some(&game.key)
                    || (is_gallery_folder
                        && config_gallery(&game.config)
                            .and_then(|path| fs::canonicalize(path).ok())
                            .as_ref()
                            == Some(&gallery))
            })
            .flat_map(|game| {
                let root = &root;
                game.launch.iter().filter_map(move |process| {
                    if !detector.runs_game(game, process.pid) {
                        return None;
                    }
                    detector.script_in_launch(root, *process)
                })
            });
        let script = scripts.next()?;
        scripts.all(|other| other == script).then_some(script)
    }

    /// A shell script beside the gallery counts only if it parents a process
    /// running the game.
    fn runs_game(&self, game: &RunningGame, pid: u32) -> bool {
        programs(&*self.processes, pid).iter().any(|program| {
            if is_shell_script(program)
                || is_helper(program)
                || program
                    .file_name()
                    .is_some_and(|name| is_shell(name) || name == "busybox")
            {
                return false;
            }
            self.programs
                .get(program)
                .and_then(Option::as_ref)
                .is_some_and(|config| {
                    config == &game.config
                        || fs::canonicalize(config).ok().as_ref() == Some(&game.key)
                })
        })
    }

    fn script_in_launch(&self, root: &Path, mut process: LaunchProcess) -> Option<PathBuf> {
        let group = process.group;
        let uid = self.uid?;
        let mut script = None;
        let mut visited = HashSet::new();
        while process.pid > 1 && process.start != 0 && visited.insert(process.pid) {
            if self.processes.owner(process.pid) != Some(uid) {
                break;
            }
            let current = self.processes.launch(process.pid);
            if current.start != process.start {
                break;
            }
            if let Some(path) = running_shell_script(&*self.processes, process.pid) {
                let game_script = path
                    .parent()
                    .and_then(|folder| fs::canonicalize(folder).ok())
                    .is_some_and(|folder| folder.starts_with(root));
                // A script elsewhere can be the foreground job that owns this
                // launch's process group. Other ancestor scripts can be desktop
                // or terminal startup scripts.
                if game_script || (current.pid == group && current.pid == current.group) {
                    script = Some(path);
                }
            }
            let parent = self.processes.launch(current.parent);
            if parent.start > current.start {
                break;
            }
            process = parent;
        }
        script
    }

    fn config_for(&mut self, program: &Path) -> Option<PathBuf> {
        if let Some(known) = self.programs.get(program) {
            return known.clone();
        }
        let mut settled = true;
        let mut config = None;
        if !is_system(program) {
            for folder in program
                .ancestors()
                .skip(1)
                .take(ANCESTORS + 1)
                .take_while(|folder| !is_system(folder) && folder.parent().is_some())
            {
                match self.config_in(folder) {
                    Lookup::Found(found) => {
                        config = Some(found);
                        break;
                    }
                    Lookup::Waiting => settled = false,
                    Lookup::None => {}
                }
            }
        }
        if settled {
            self.programs.insert(program.to_path_buf(), config.clone());
        }
        config
    }

    fn config_in(&mut self, folder: &Path) -> Lookup {
        if let Some(known) = self.folders.get(folder) {
            return known.clone().map_or(Lookup::None, Lookup::Found);
        }
        let edi = || child(folder, "Edi").filter(|path| path.is_dir());
        let config = child(folder, CONFIG_FILE)
            .filter(|path| path.is_file())
            .or_else(|| {
                edi()
                    .and_then(|edi| child(&edi, CONFIG_FILE))
                    .filter(|path| path.is_file())
            })
            .or_else(|| {
                // Mods that play through any EDI server, such as the PNC
                // Framework, install only the gallery and no EDI of their own.
                let edi = edi()?;
                [child(&edi, "Gallery"), Some(edi)]
                    .into_iter()
                    .flatten()
                    .find(|gallery| {
                        child(gallery, DEFINITIONS_FILE).is_some_and(|path| path.is_file())
                    })
            })
            .or_else(|| child(folder, "Gallery").filter(|gallery| is_cubilink_gallery(gallery)));
        match config {
            Some(config) => {
                self.folders
                    .insert(folder.to_path_buf(), Some(config.clone()));
                Lookup::Found(config)
            }
            // CubiLink makes its gallery when its scripts are first synced,
            // usually while the game runs, so its folder is looked at again.
            None if has_cubilink(folder) => Lookup::Waiting,
            None => {
                self.folders.insert(folder.to_path_buf(), None);
                Lookup::None
            }
        }
    }
}

/// What a game folder holds for the detector.
enum Lookup {
    Found(PathBuf),
    /// No gallery yet, but one may appear while the game runs.
    Waiting,
    None,
}

/// Whether CubiLink is installed in `folder` as a BepInEx plugin, directly in
/// its plugins folder or in a folder of its own there.
fn has_cubilink(folder: &Path) -> bool {
    let is_plugin = |path: &Path| {
        path.is_file()
            && path.file_name().is_some_and(|name| {
                let name = name.to_string_lossy().to_ascii_lowercase();
                name.starts_with("cubilink") && name.ends_with(".dll")
            })
    };
    let Some(plugins) = child(folder, "BepInEx").and_then(|bepinex| child(&bepinex, "plugins"))
    else {
        return false;
    };
    let Ok(entries) = fs::read_dir(&plugins) else {
        return false;
    };
    entries.flatten().map(|entry| entry.path()).any(|path| {
        is_plugin(&path)
            || (path.is_dir()
                && fs::read_dir(&path)
                    .is_ok_and(|inner| inner.flatten().any(|entry| is_plugin(&entry.path()))))
    })
}

/// Prefers the program that starts the game: not a helper, and closest to
/// the root, so a launcher wins over the binary it starts.
fn program_rank(program: &Path) -> (bool, std::cmp::Reverse<usize>) {
    (
        !is_helper(program),
        std::cmp::Reverse(program.components().count()),
    )
}

fn is_system(path: &Path) -> bool {
    // Wine's own programs live in a prefix's `drive_c/windows`; a game may
    // have a folder named Windows of its own.
    let parts: Vec<&OsStr> = path.components().map(|part| part.as_os_str()).collect();
    SYSTEM.iter().any(|prefix| path.starts_with(prefix))
        || parts.windows(2).any(|pair| {
            pair[0].eq_ignore_ascii_case("drive_c") && pair[1].eq_ignore_ascii_case("windows")
        })
}

/// `path` with its folder resolved as the system does when it climbs with
/// `..`, or else as launched, without `.` parts.
fn by_name(path: PathBuf) -> PathBuf {
    let climbs = path
        .components()
        .any(|part| matches!(part, std::path::Component::ParentDir));
    // `..` after a linked folder leads where the system went, which may differ
    // from the name. The program keeps its own name, which may be a link
    // into another folder while its gallery sits beside the link.
    if climbs
        && let (Some(folder), Some(name)) = (path.parent(), path.file_name())
        && let Ok(folder) = fs::canonicalize(folder)
    {
        return folder.join(name);
    }
    lexical(&path)
}

/// Resolves `.` and `..` by name, as the launching shell saw the path.
fn lexical(path: &Path) -> PathBuf {
    let mut normal = PathBuf::new();
    for part in path.components() {
        match part {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                normal.pop();
            }
            part => normal.push(part),
        }
    }
    normal
}

/// `folder/name`, matching an existing entry without case like Windows.
fn child(folder: &Path, name: &str) -> Option<PathBuf> {
    let exact = folder.join(name);
    if exact.exists() {
        return Some(exact);
    }
    fs::read_dir(folder).ok()?.flatten().find_map(|entry| {
        entry
            .file_name()
            .to_string_lossy()
            .eq_ignore_ascii_case(name)
            .then(|| entry.path())
    })
}

/// The programs a process runs: Windows programs named on its command line,
/// which covers Wine, Proton and Steam's launch wrappers, then its own file.
fn programs(processes: &dyn Processes, pid: u32) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let command = processes.command_line(pid).unwrap_or_default();
    let arguments = command_arguments(&command);
    // A native program names itself first, as launched; the process's own
    // file below resolves links, which may lead away from the gallery. A
    // script run through its `#!` line names its shell first, any options of
    // that line, then itself.
    let script = script_argument(&arguments);
    let executable = processes.executable(pid);
    // A Windows program runs through Wine: the process is Wine, or a
    // launcher such as Proton that starts it, run itself or as the script of
    // an interpreter. A backup or a file manager naming one is neither, even
    // where every process inherits a WINEPREFIX or a file is named `wine`.
    let name = |index: usize| {
        arguments
            .get(index)
            .and_then(|argument| Path::new(OsStr::from_bytes(argument)).file_name())
            .and_then(OsStr::to_str)
    };
    let launcher = |index: usize| {
        name(index).is_some_and(|name| matches!(name, "proton" | "umu-run" | "wine" | "wine64"))
    };
    let interpreted =
        name(0).is_some_and(|name| name.starts_with("python") || matches!(name, "sh" | "bash"));
    // The script an interpreter runs follows its options.
    let interpreted_script =
        (1..arguments.len()).find(|&index| !arguments[index].starts_with(b"-"));
    let launcher_at = if launcher(0) {
        Some(0)
    } else {
        interpreted_script.filter(|&index| interpreted && launcher(index))
    };
    // The Windows program a Wine process runs, where each lays it out: the
    // loader names it first, a launcher next, Proton after its verb. Other
    // programs named later, such as a file `cmd /k dir` lists, do not run.
    let guest = if executable.as_deref().is_some_and(is_wine_loader) {
        Some(0)
    } else {
        launcher_at.map(|at| {
            if name(at) == Some("proton") {
                at + 2
            } else {
                at + 1
            }
        })
    };
    let mut environment = None;
    for (index, argument) in arguments.into_iter().enumerate() {
        let argument = String::from_utf8_lossy(argument);
        let argument = argument.trim_matches('"');
        let launched = match script {
            Some(script) => index == script,
            None => index == 0 && argument.contains('/'),
        } && !is_windows_path(argument);
        if !launched && !argument.to_ascii_lowercase().ends_with(".exe") {
            continue;
        }
        if !launched && guest != Some(index) {
            continue;
        }
        if script == Some(index) {
            // The shell may have changed folders since; it keeps its script
            // open.
            if let Some(path) = script_path(processes, pid, argument)
                && !found.contains(&path)
            {
                found.push(path);
            }
            continue;
        }
        let path = if is_windows_path(argument) {
            let environment = environment.get_or_insert_with(|| read_environment(processes, pid));
            windows_to_host(environment, argument)
        } else if argument.starts_with('/') {
            Some(by_name(PathBuf::from(argument)))
        } else {
            processes.cwd(pid).map(|cwd| by_name(cwd.join(argument)))
        };
        if let Some(path) = path.filter(|path| path.is_file())
            && !found.contains(&path)
        {
            found.push(path);
        }
    }
    if let Some(executable) = executable
        && !is_wine_loader(&executable)
        && !found.contains(&executable)
    {
        found.push(executable);
    }
    found
}

fn command_arguments(command: &[u8]) -> Vec<&[u8]> {
    command
        .split(|byte| *byte == 0)
        .filter(|argument| !argument.is_empty())
        .collect()
}

fn is_shell(name: &OsStr) -> bool {
    matches!(name.to_str(), Some("sh" | "bash" | "dash" | "zsh" | "ksh"))
}

fn running_shell_script(processes: &dyn Processes, pid: u32) -> Option<PathBuf> {
    let executable = processes.executable(pid)?;
    let name = executable.file_name()?;
    if !is_shell(name) && name != "busybox" {
        return None;
    }
    let command = processes.command_line(pid)?;
    let arguments = command_arguments(&command);
    let argument = std::str::from_utf8(arguments[script_argument(&arguments)?]).ok()?;
    let script = script_path(processes, pid, argument)?;
    (is_shell_script(&script) && !is_system(&script)).then_some(script)
}

/// Which argument names the script a shell runs, if `arguments` start with
/// a shell: the first after its options, unless it runs a command line.
fn script_argument(arguments: &[&[u8]]) -> Option<usize> {
    let shell = Path::new(OsStr::from_bytes(arguments.first()?));
    if !is_shell(shell.file_name()?) {
        return None;
    }
    let mut value = false;
    for (index, argument) in arguments.iter().enumerate().skip(1) {
        if std::mem::take(&mut value) {
            continue;
        }
        if *argument == b"--" {
            return arguments.get(index + 1).map(|_| index + 1);
        }
        let Some((&sign, options)) = argument
            .split_first()
            .filter(|(sign, _)| matches!(sign, b'-' | b'+'))
        else {
            return Some(index);
        };
        // A `#!` line passes all its options as one argument.
        if options.contains(&b' ') {
            continue;
        }
        if options.starts_with(b"-") {
            // `--rcfile FILE` and `--init-file FILE` name a file next.
            value = matches!(*argument, b"--rcfile" | b"--init-file");
            continue;
        }
        // `-c` and `-s` read commands rather than a script.
        if sign == b'-' && options.iter().any(|option| matches!(option, b'c' | b's')) {
            return None;
        }
        // `-o pipefail` and `-O extglob` name their setting next.
        value = options
            .last()
            .is_some_and(|option| matches!(option, b'o' | b'O'));
    }
    None
}

/// The script a shell process runs, named `argument` on its command line:
/// the file as launched through any links, from the folder the shell is in
/// or else the one it started in, when the shell holds that file open; else
/// the file of that name it holds open; else the file from either folder.
fn script_path(processes: &dyn Processes, pid: u32, argument: &str) -> Option<PathBuf> {
    let candidates: Vec<PathBuf> = if argument.starts_with('/') {
        vec![PathBuf::from(argument)]
    } else {
        // The shell may have changed folders since; its environment names
        // the folder it was started in, unless its launcher left an older one.
        let now = processes.cwd(pid);
        let started = read_environment(processes, pid)
            .remove("PWD")
            .map(PathBuf::from);
        now.into_iter()
            .chain(started)
            .filter(|folder| folder.is_absolute())
            .map(|folder| folder.join(argument))
            .collect()
    };
    let candidates: Vec<PathBuf> = candidates
        .into_iter()
        .map(by_name)
        .filter(|path| path.is_file())
        .collect();
    let open: Vec<PathBuf> = processes
        .open_files(pid)
        .into_iter()
        .filter(|open| open.is_file())
        .collect();
    let held: Vec<&PathBuf> = candidates
        .iter()
        .filter(|launched| fs::canonicalize(launched).is_ok_and(|real| open.contains(&real)))
        .collect();
    let folder = |path: &Path| {
        path.parent()
            .and_then(|parent| fs::canonicalize(parent).ok())
    };
    match held.as_slice() {
        // One folder, perhaps named through a link in `PWD` and resolved in
        // the shell's folder: the name the shell started with is the one
        // the user launched.
        [first, rest @ ..] if rest.iter().all(|other| folder(other) == folder(first)) => {
            return held.last().map(|path| (*path).clone());
        }
        // Both folders hold a link to the open script, so either build may
        // have run it, as when a launcher changed folders or left another
        // build's `PWD`; offering the wrong one is worse than none.
        [_, ..] => return None,
        [] => {}
    }
    let name = Path::new(argument).file_name()?;
    let mut open = open
        .into_iter()
        .filter(|open| open.file_name() == Some(name));
    if let Some(first) = open.next() {
        return open.all(|other| other == first).then_some(first);
    }
    match candidates.as_slice() {
        [only] => Some(only.clone()),
        [now, started] if folder(now) == folder(started) => Some(started.clone()),
        _ => None,
    }
}

/// One process of a game's launch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaunchProcess {
    pub pid: u32,
    /// Clock ticks since boot; with the PID it names one process, since PIDs
    /// are reused.
    pub start: u64,
    /// The process group. A game started by a launcher inherits it and keeps
    /// it after the launcher exits.
    pub group: u32,
    /// The parent process. A game whose launcher exited has a new parent; one
    /// started by a store that keeps running still has the store.
    #[serde(default)]
    pub parent: u32,
}

impl LaunchProcess {
    /// Reads `stat`, whose fields follow the command name, which may hold
    /// spaces and parentheses. Unknown values read as 0.
    pub fn read(process: &Path, pid: u32) -> Self {
        let stat = fs::read_to_string(process.join("stat")).unwrap_or_default();
        let fields: Vec<&str> = stat
            .rsplit_once(')')
            .map(|(_, fields)| fields.split_whitespace().collect())
            .unwrap_or_default();
        let number = |index: usize| fields.get(index).and_then(|field| field.parse().ok());
        let id = |index: usize| number(index).map_or(0, |id: u64| u32::try_from(id).unwrap_or(0));
        Self {
            pid,
            start: number(19).unwrap_or(0),
            group: id(2),
            parent: id(1),
        }
    }
}

/// The processes that existed right when a process exited, by PID, keyed by
/// the PID and start time of the process that exited.
pub type Exits = HashMap<(u32, u64), HashMap<u32, LaunchProcess>>;

/// Whether two views of a game's processes belong to one launch: a process
/// appears in both, or the previous view handed over to a new process.
///
/// A launcher starts the game before it exits, or starts a bootstrapper that
/// starts the game after it, while a relaunched game starts after the
/// previous one exited. So the processes that existed at the exit decide: the
/// new process itself, or a member of its process group that has exited since,
/// such as a bootstrapper. A store or runner that keeps running is not such a
/// member. `running` tells whether a process still runs.
///
/// Without a seen exit, such as one not collected yet, a new process in the
/// previous view's process group counts when its parent no longer leads the
/// group, as once the launcher that started it has exited.
pub fn same_launch(
    previous: &[LaunchProcess],
    current: &[LaunchProcess],
    exits: &Exits,
    running: &dyn Fn(&LaunchProcess) -> bool,
) -> bool {
    let carried = previous.iter().any(|earlier| {
        current
            .iter()
            .any(|later| later.pid == earlier.pid && later.start == earlier.start)
    });
    let handed_over = current.iter().any(|later| {
        previous
            .iter()
            .any(|earlier| match exits.get(&(earlier.pid, earlier.start)) {
                Some(alive) => {
                    // The new process itself, not a later one with its PID.
                    alive
                        .get(&later.pid)
                        .is_some_and(|seen| seen.start == later.start)
                        || (later.group != 0
                            && alive.values().any(|between| {
                                between.group == later.group
                                    && !running(between)
                                    // A process of the old launch shutting down
                                    // hands over nothing.
                                    && !previous.iter().any(|old| {
                                        old.pid == between.pid && old.start == between.start
                                    })
                            }))
                }
                None => {
                    later.group != 0 && earlier.group == later.group && later.parent != later.group
                }
            })
    });
    carried || handed_over
}

/// Whether `process` still runs: its PID names a process with its start time.
pub fn still_running(process: &LaunchProcess) -> bool {
    let current = native().launch(process.pid);
    current.start != 0 && current.start == process.start
}

/// Every process, read right after an exit. The PIDs are listed first, so a
/// game relaunched after the exit is not among them.
pub fn live_processes() -> HashMap<u32, LaunchProcess> {
    let processes = native();
    let pids = processes.pids();
    pids.into_iter()
        .map(|pid| (pid, processes.launch(pid)))
        .collect()
}

fn is_wine_loader(path: &Path) -> bool {
    path.file_name()
        .and_then(OsStr::to_str)
        .is_some_and(|name| name.contains("wine") || name.contains("preloader"))
}

fn is_windows_path(text: &str) -> bool {
    let bytes = text.as_bytes();
    (bytes.len() > 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':') || text.contains('\\')
}

fn read_environment(processes: &dyn Processes, pid: u32) -> HashMap<String, String> {
    parse_environment(&processes.environment(pid).unwrap_or_default())
}

/// The prefix a Wine process runs in: Wine's own variable, then Proton's.
fn wine_prefix(environment: &HashMap<String, String>) -> Option<PathBuf> {
    if let Some(prefix) = environment
        .get("WINEPREFIX")
        .filter(|value| !value.is_empty())
    {
        return Some(PathBuf::from(prefix));
    }
    if let Some(data) = environment
        .get("STEAM_COMPAT_DATA_PATH")
        .filter(|value| !value.is_empty())
    {
        return Some(Path::new(data).join("pfx"));
    }
    environment
        .get("HOME")
        .map(|home| Path::new(home).join(".wine"))
}

/// Maps `C:\Games\Game.exe` through the prefix's `dosdevices` links. Each
/// part matches an existing entry without case.
pub fn windows_to_host(environment: &HashMap<String, String>, path: &str) -> Option<PathBuf> {
    let normalized = path.replace('\\', "/");
    let (drive, rest) = match normalized.as_bytes() {
        [letter, b':', ..] => (letter.to_ascii_lowercase() as char, &normalized[2..]),
        _ => return None,
    };
    let device = wine_prefix(environment)
        .map(|prefix| prefix.join("dosdevices").join(format!("{drive}:")))
        .and_then(|device| fs::canonicalize(device).ok());
    let root = match device {
        Some(device) => device,
        // Wine maps Z: to the root by default.
        None if drive == 'z' => PathBuf::from("/"),
        None => return None,
    };
    // Windows resolves `.` and `..` by name before it looks at the disk,
    // never above the drive.
    let mut parts: Vec<&str> = Vec::new();
    for part in rest.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    let mut resolved = root;
    for part in parts {
        resolved = child(&resolved, part)?;
    }
    Some(resolved)
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;

    fn touch(path: &Path) -> std::io::Result<()> {
        fs::create_dir_all(path.parent().unwrap_or(Path::new("/")))?;
        fs::write(path, b"MZ")
    }

    fn process(
        proc: &Path,
        pid: u32,
        arguments: &[&str],
        environment: &[&str],
    ) -> std::io::Result<PathBuf> {
        let directory = proc.join(pid.to_string());
        fs::create_dir_all(&directory)?;
        let join = |parts: &[&str]| {
            parts
                .iter()
                .flat_map(|part| [part.as_bytes(), b"\0"])
                .flatten()
                .copied()
                .collect::<Vec<u8>>()
        };
        fs::write(directory.join("cmdline"), join(arguments))?;
        fs::write(directory.join("environ"), join(environment))?;
        Ok(directory)
    }

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn wine_proton_and_native_games_with_an_edi_folder_are_found() -> TestResult {
        let root = tempfile::tempdir()?;
        let proc = root.path().join("proc");
        fs::create_dir_all(&proc)?;
        symlink(&proc, proc.join("self"))?;

        // A Proton game named by its host path on the command line; Steam
        // gives Proton its prefix.
        let proton = root.path().join("steamapps/common/Post Nut Calamity");
        touch(&proton.join("Post Nut Calamity.exe"))?;
        touch(&proton.join("Edi/EdiConfig.json"))?;
        let argument = proton.join("Post Nut Calamity.exe");
        let compat = format!(
            "STEAM_COMPAT_DATA_PATH={}",
            root.path().join("compatdata/1").display()
        );
        process(
            &proc,
            10,
            &[
                "python3",
                "-u",
                "/steam/proton",
                "waitforexitandrun",
                argument.to_str().ok_or("path")?,
            ],
            &[&compat],
        )?;

        // A Wine game named by its Windows path, below Unreal's binaries.
        let prefix = root.path().join("prefix");
        let drive = prefix.join("drive_c");
        let unreal = drive.join("Games/Unreal");
        touch(&unreal.join("Binaries/Win64/Game-Win64-Shipping.exe"))?;
        touch(&unreal.join("edi/ediconfig.json"))?;
        fs::create_dir_all(prefix.join("dosdevices"))?;
        symlink("../drive_c", prefix.join("dosdevices/c:"))?;
        let wine_prefix = format!("WINEPREFIX={}", prefix.display());
        // Wine runs Windows programs through its loader.
        let loader = root.path().join("wine/bin/wine64-preloader");
        touch(&loader)?;
        let wine_process = process(
            &proc,
            11,
            &["C:\\games\\unreal\\Binaries\\Win64\\Game-Win64-Shipping.exe"],
            &[&wine_prefix],
        )?;
        symlink(&loader, wine_process.join("exe"))?;
        // A second process of the same game is grouped with it.
        let wine_process = process(
            &proc,
            12,
            &[
                "C:\\Games\\Unreal\\Binaries\\Win64\\Game-Win64-Shipping.exe",
                "-child",
            ],
            &[&wine_prefix],
        )?;
        symlink(&loader, wine_process.join("exe"))?;

        // A native game found through its own file.
        let native = root.path().join("native");
        touch(&native.join("game.x86_64"))?;
        touch(&native.join("EdiConfig.json"))?;
        let process_13 = process(&proc, 13, &["./game.x86_64"], &[])?;
        symlink(native.join("game.x86_64"), process_13.join("exe"))?;

        // Wine listing a game's file runs `cmd`, not the game.
        let listed = format!("Z:{}", argument.display().to_string().replace('/', "\\"));
        let listing = process(
            &proc,
            17,
            &["C:\\windows\\system32\\cmd.exe", "/k", "dir", &listed],
            &[&wine_prefix],
        )?;
        symlink(&loader, listing.join("exe"))?;
        process(
            &proc,
            18,
            &["wine", "cmd", "/k", "dir", &listed],
            &[&wine_prefix],
        )?;
        // A backup copying a game is not the game running.
        process(
            &proc,
            16,
            &[
                "rsync",
                "-a",
                "/games/wine",
                argument.to_str().ok_or("path")?,
                "/backup/",
            ],
            &["HOME=/home/user", &wine_prefix],
        )?;
        // Programs without a gallery and Wine's own programs are ignored.
        let plain = root.path().join("plain");
        touch(&plain.join("Other.exe"))?;
        process(
            &proc,
            14,
            &[plain.join("Other.exe").to_str().ok_or("path")?],
            &[],
        )?;
        process(
            &proc,
            15,
            &["C:\\windows\\system32\\services.exe"],
            &[&wine_prefix],
        )?;

        let mut detector = Detector::with_proc(proc.clone());
        let games = detector.scan();
        let summary: Vec<_> = games
            .iter()
            .map(|game| {
                (
                    game.executable.clone(),
                    game.config.clone(),
                    game.pids.clone(),
                )
            })
            .collect();
        let mut expected = vec![
            (
                proton.join("Post Nut Calamity.exe"),
                proton.join("Edi/EdiConfig.json"),
                vec![10],
            ),
            (
                fs::canonicalize(&drive)?
                    .join("Games/Unreal/Binaries/Win64/Game-Win64-Shipping.exe"),
                fs::canonicalize(&drive)?.join("Games/Unreal/edi/ediconfig.json"),
                vec![11, 12],
            ),
            (
                native.join("game.x86_64"),
                native.join("EdiConfig.json"),
                vec![13],
            ),
        ];
        let mut summary = summary;
        summary
            .iter_mut()
            .for_each(|(_, _, pids)| pids.sort_unstable());
        // A case-insensitive file system, as macOS uses, finds Wine's
        // lowercase paths as written instead of correcting their case.
        let fold = |paths: &mut Vec<(PathBuf, PathBuf, Vec<u32>)>| {
            if case_insensitive(root.path()) {
                for (executable, config, _) in paths.iter_mut() {
                    *executable = executable.to_string_lossy().to_lowercase().into();
                    *config = config.to_string_lossy().to_lowercase().into();
                }
            }
            paths.sort();
        };
        fold(&mut expected);
        fold(&mut summary);
        assert_eq!(summary, expected);

        // The game stops; the next scan no longer reports it.
        fs::remove_dir_all(proc.join("10"))?;
        assert_eq!(detector.scan().len(), 2);
        Ok(())
    }

    #[test]
    fn helpers_and_launchers_count_as_one_game_started_by_its_main_program() -> TestResult {
        let root = tempfile::tempdir()?;
        let proc = root.path().join("proc");
        fs::create_dir_all(&proc)?;
        symlink(&proc, proc.join("self"))?;
        let unity = root.path().join("Unity Game");
        touch(&unity.join("Edi/EdiConfig.json"))?;
        for (pid, program) in [(30, "UnityCrashHandler64.exe"), (31, "Unity Game.exe")] {
            touch(&unity.join(program))?;
            let path = unity.join(program);
            process(&proc, pid, &[path.to_str().ok_or("path")?], &[])?;
        }
        let unreal = root.path().join("Unreal Game");
        touch(&unreal.join("Edi/EdiConfig.json"))?;
        let shipping = unreal.join("Game/Binaries/Win64/Game-Win64-Shipping.exe");
        touch(&shipping)?;
        touch(&unreal.join("Game.exe"))?;
        process(&proc, 40, &[shipping.to_str().ok_or("path")?], &[])?;
        let launcher = unreal.join("Game.exe");
        process(&proc, 41, &[launcher.to_str().ok_or("path")?], &[])?;

        let mut games = Detector::with_proc(proc).scan();
        games.iter_mut().for_each(|game| game.pids.sort_unstable());
        let summary: Vec<_> = games
            .into_iter()
            .map(|game| (game.executable, game.pids))
            .collect();
        assert_eq!(
            summary,
            vec![
                (unity.join("Unity Game.exe"), vec![30, 31]),
                (unreal.join("Game.exe"), vec![40, 41]),
            ]
        );
        Ok(())
    }

    #[test]
    fn a_program_started_through_a_link_counts_once() -> TestResult {
        let root = tempfile::tempdir()?;
        let proc = root.path().join("proc");
        fs::create_dir_all(&proc)?;
        symlink(&proc, proc.join("self"))?;
        let game = root.path().join("game");
        touch(&game.join("Game.exe"))?;
        touch(&game.join("Edi/EdiConfig.json"))?;
        symlink(&game, root.path().join("link"))?;
        let linked = root.path().join("link/Game.exe");
        let directory = process(&proc, 50, &[linked.to_str().ok_or("path")?], &[])?;
        symlink(game.join("Game.exe"), directory.join("exe"))?;
        let games = Detector::with_proc(proc).scan();
        assert_eq!(games.len(), 1);
        // The path stays as launched, so it matches a library entry added
        // through the same link.
        assert_eq!(games[0].executable, linked);
        assert_eq!(games[0].config, root.path().join("link/Edi/EdiConfig.json"));
        Ok(())
    }

    #[test]
    fn a_game_program_linked_from_a_runtime_folder_is_found_beside_its_gallery() -> TestResult {
        let root = tempfile::tempdir()?;
        let proc = root.path().join("proc");
        fs::create_dir_all(&proc)?;
        symlink(&proc, proc.join("self"))?;
        let runtime = root.path().join("runtime/real-game");
        touch(&runtime)?;
        let game = root.path().join("game");
        touch(&game.join("Edi/EdiConfig.json"))?;
        symlink(&runtime, game.join("Game.exe"))?;
        let launched = game.join("Game.exe");
        let directory = process(&proc, 60, &[launched.to_str().ok_or("path")?], &[])?;
        symlink(&runtime, directory.join("exe"))?;
        let games = Detector::with_proc(proc).scan();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].executable, launched);
        Ok(())
    }

    #[test]
    fn a_script_run_through_its_shell_is_found_as_launched() -> TestResult {
        let root = tempfile::tempdir()?;
        let proc = root.path().join("proc");
        fs::create_dir_all(&proc)?;
        symlink(&proc, proc.join("self"))?;
        let shell = root.path().join("bin/bash");
        touch(&shell)?;
        let game = root.path().join("game");
        touch(&game.join("Edi/EdiConfig.json"))?;
        let script = game.join("Game.sh");
        touch(&script)?;
        // The kernel runs `./Game.sh` as its `#!` shell with the script next.
        let directory = process(
            &proc,
            90,
            &[shell.to_str().ok_or("path")?, "./Game.sh"],
            &[],
        )?;
        symlink(&shell, directory.join("exe"))?;
        symlink(&game, directory.join("cwd"))?;
        let games = Detector::with_proc(proc.clone()).scan();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].executable, script);
        // `-o pipefail`, `--rcfile rc`, and a script that changed into a
        // folder holding another copy of itself and its own configuration:
        // the shell keeps the script it runs open.
        let elsewhere = root.path().join("game/runtime");
        touch(&elsewhere.join("Game.sh"))?;
        touch(&elsewhere.join("rc"))?;
        touch(&elsewhere.join("Edi/EdiConfig.json"))?;
        let directory = process(
            &proc,
            91,
            &[
                shell.to_str().ok_or("path")?,
                "--rcfile",
                "rc",
                "-e",
                "-o",
                "pipefail",
                "./Game.sh",
            ],
            &[],
        )?;
        symlink(&shell, directory.join("exe"))?;
        symlink(&elsewhere, directory.join("cwd"))?;
        fs::create_dir_all(directory.join("fd"))?;
        symlink(&script, directory.join("fd/255"))?;
        fs::remove_dir_all(proc.join("90"))?;
        let games = Detector::with_proc(proc.clone()).scan();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].executable, script);
        assert_eq!(games[0].config, game.join("Edi/EdiConfig.json"));
        // A script linked into the game folder from elsewhere, which the shell
        // holds open under its own path, is the one in the game folder.
        let engine = root.path().join("engine/Game.sh");
        touch(&engine)?;
        let linked = root.path().join("linked");
        touch(&linked.join("Edi/EdiConfig.json"))?;
        symlink(&engine, linked.join("Game.sh"))?;
        let launched = linked.join("Game.sh");
        let directory = process(
            &proc,
            92,
            &[
                shell.to_str().ok_or("path")?,
                launched.to_str().ok_or("path")?,
            ],
            &[],
        )?;
        symlink(&shell, directory.join("exe"))?;
        symlink(&elsewhere, directory.join("cwd"))?;
        fs::create_dir_all(directory.join("fd"))?;
        symlink(fs::canonicalize(&engine)?, directory.join("fd/255"))?;
        fs::remove_dir_all(proc.join("91"))?;
        let games = Detector::with_proc(proc.clone()).scan();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].executable, launched);
        fs::remove_dir_all(proc.join("92"))?;
        // The same link launched by a relative name, after which the script
        // changed folders: the folder it was started in comes from its
        // environment.
        let started = format!("PWD={}", linked.display());
        let directory = process(
            &proc,
            93,
            &[shell.to_str().ok_or("path")?, "./Game.sh"],
            &[&started],
        )?;
        symlink(&shell, directory.join("exe"))?;
        symlink(&elsewhere, directory.join("cwd"))?;
        fs::create_dir_all(directory.join("fd"))?;
        symlink(fs::canonicalize(&engine)?, directory.join("fd/255"))?;
        let games = Detector::with_proc(proc.clone()).scan();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].executable, launched);
        fs::remove_dir_all(proc.join("93"))?;
        // A launcher left the `PWD` of another build that links the same
        // engine, or changed into it: either build may have run the script,
        // so neither is offered.
        let newer = root.path().join("newer");
        touch(&newer.join("Edi/EdiConfig.json"))?;
        symlink(&engine, newer.join("Game.sh"))?;
        let directory = process(
            &proc,
            94,
            &[shell.to_str().ok_or("path")?, "./Game.sh"],
            &[&started],
        )?;
        symlink(&shell, directory.join("exe"))?;
        symlink(&newer, directory.join("cwd"))?;
        fs::create_dir_all(directory.join("fd"))?;
        symlink(fs::canonicalize(&engine)?, directory.join("fd/255"))?;
        assert!(Detector::with_proc(proc.clone()).scan().is_empty());
        fs::remove_dir_all(proc.join("94"))?;
        // A library reached through a link: the shell's folder is the
        // resolved one and `PWD` the linked name, both one game.
        let library = root.path().join("library/Linky");
        touch(&library.join("Edi/EdiConfig.json"))?;
        touch(&library.join("Game.sh"))?;
        symlink(root.path().join("library"), root.path().join("games"))?;
        let named = root.path().join("games/Linky");
        let started = format!("PWD={}", named.display());
        let directory = process(
            &proc,
            95,
            &[shell.to_str().ok_or("path")?, "./Game.sh"],
            &[&started],
        )?;
        symlink(&shell, directory.join("exe"))?;
        symlink(fs::canonicalize(&library)?, directory.join("cwd"))?;
        fs::create_dir_all(directory.join("fd"))?;
        symlink(
            fs::canonicalize(library.join("Game.sh"))?,
            directory.join("fd/255"),
        )?;
        let games = Detector::with_proc(proc.clone()).scan();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].executable, named.join("Game.sh"));
        fs::remove_dir_all(proc.join("95"))?;
        // A shell running a command names no program.
        process(
            &proc,
            91,
            &[shell.to_str().ok_or("path")?, "-ec", "./Game.sh"],
            &[],
        )?;
        assert!(Detector::with_proc(proc).scan().is_empty());
        Ok(())
    }

    #[test]
    fn the_selected_game_remembers_a_live_launcher_from_its_own_process_tree() -> TestResult {
        let root = tempfile::tempdir()?;
        let proc = root.path().join("proc");
        fs::create_dir_all(&proc)?;
        symlink(&proc, proc.join("self"))?;
        let game = root.path().join("Castle");
        let config = game.join("Edi/EdiConfig.json");
        let executable = game.join("Castle.exe");
        let script = game.join("Launch Castle.sh");
        let outside = root.path().join("bin/Play Castle.sh");
        let unrelated = game.join("Backup.sh");
        let shell = root.path().join("bin/bash");
        for path in [&config, &executable, &script, &outside, &unrelated, &shell] {
            touch(path)?;
        }
        let stat = |pid: u32, parent: u32, group: u32| {
            fs::write(
                proc.join(pid.to_string()).join("stat"),
                format!(
                    "{pid} (launcher) S {parent} {group} {group} 0 -1 0 0 0 0 0 0 0 0 0 0 0 1 0 {pid}"
                ),
            )
        };
        let script_process = |pid, path: &Path| -> TestResult {
            let directory = process(
                &proc,
                pid,
                &["bash", "--", path.to_str().ok_or("path")?],
                &[],
            )?;
            symlink(&shell, directory.join("exe"))?;
            stat(pid, 1, pid)?;
            Ok(())
        };
        script_process(10, &script)?;
        script_process(11, &outside)?;
        script_process(12, &unrelated)?;
        process(
            &proc,
            21,
            &["umu-run", executable.to_str().ok_or("path")?],
            &[],
        )?;
        let mut detector = Detector::with_proc(proc.clone());

        stat(21, 10, 21)?;
        assert_eq!(detector.launch_script(&game, &config), Some(script));
        stat(21, 11, 11)?;
        assert_eq!(detector.launch_script(&game, &config), Some(outside));
        stat(21, 11, 21)?;
        assert_eq!(detector.launch_script(&game, &config), None);
        stat(21, 1, 10)?;
        assert_eq!(detector.launch_script(&game, &config), None);
        Ok(())
    }

    #[test]
    fn a_native_program_linked_from_a_runtime_folder_is_found_as_launched() -> TestResult {
        let root = tempfile::tempdir()?;
        let proc = root.path().join("proc");
        fs::create_dir_all(&proc)?;
        symlink(&proc, proc.join("self"))?;
        let runtime = root.path().join("runtime/engine");
        touch(&runtime)?;
        let game = root.path().join("game");
        touch(&game.join("Edi/EdiConfig.json"))?;
        symlink(&runtime, game.join("Game.x86_64"))?;
        let launched = game.join("Game.x86_64");
        let directory = process(
            &proc,
            80,
            &[launched.to_str().ok_or("path")?, "-windowed"],
            &[],
        )?;
        symlink(&runtime, directory.join("exe"))?;
        let games = Detector::with_proc(proc).scan();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].executable, launched);
        Ok(())
    }

    #[test]
    fn processes_reaching_a_game_through_different_links_keep_one_form() -> TestResult {
        let root = tempfile::tempdir()?;
        let proc = root.path().join("proc");
        fs::create_dir_all(&proc)?;
        symlink(&proc, proc.join("self"))?;
        let real = root.path().join("ssd/Games/Game");
        touch(&real.join("Game.exe"))?;
        touch(&real.join("Binaries/Game-Shipping.exe"))?;
        touch(&real.join("Edi/EdiConfig.json"))?;
        symlink(root.path().join("ssd/Games"), root.path().join("Games"))?;
        // A wrapper names the deep program through the link; the game
        // itself runs from the real folder and ranks higher.
        let wrapped = root.path().join("Games/Game/Binaries/Game-Shipping.exe");
        process(&proc, 90, &[wrapped.to_str().ok_or("path")?], &[])?;
        let launcher = real.join("Game.exe");
        process(&proc, 91, &[launcher.to_str().ok_or("path")?], &[])?;
        let games = Detector::with_proc(proc).scan();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].executable, launcher);
        assert_eq!(games[0].config, real.join("Edi/EdiConfig.json"));
        assert_eq!(
            games[0].key,
            fs::canonicalize(real.join("Edi/EdiConfig.json"))?
        );
        Ok(())
    }

    /// Whether `directory`'s file system matches names regardless of case.
    fn case_insensitive(directory: &Path) -> bool {
        let probe = directory.join("CaseProbe");
        fs::write(&probe, b"").is_ok() && directory.join("caseprobe").exists()
    }

    #[test]
    fn a_game_in_its_own_windows_folder_is_found_and_paths_have_no_dots() -> TestResult {
        let temporary = tempfile::tempdir()?;
        // macOS reaches its temporary folder through the /var link.
        let root = fs::canonicalize(temporary.path())?;
        let proc = root.join("proc");
        fs::create_dir_all(&proc)?;
        symlink(&proc, proc.join("self"))?;
        let windows = root.join("Castle/Windows");
        touch(&windows.join("Castle.exe"))?;
        touch(&windows.join("Edi/EdiConfig.json"))?;
        let castle = windows.join("Castle.exe");
        process(&proc, 100, &[castle.to_str().ok_or("path")?], &[])?;
        // A native game started as `../Game` from a sibling folder.
        let native = root.join("Native");
        touch(&native.join("Game"))?;
        touch(&native.join("Edi/EdiConfig.json"))?;
        fs::create_dir_all(native.join("bin"))?;
        let directory = process(&proc, 101, &["../Game"], &[])?;
        symlink(native.join("bin"), directory.join("cwd"))?;
        let mut games = Detector::with_proc(proc).scan();
        games.sort_by(|first, second| first.executable.cmp(&second.executable));
        let found: Vec<_> = games.iter().map(|game| game.executable.clone()).collect();
        assert_eq!(found, vec![castle, native.join("Game")]);
        assert!(
            games
                .iter()
                .all(|game| !game.config.to_string_lossy().contains(".."))
        );
        Ok(())
    }

    #[test]
    fn a_crash_handler_left_alone_does_not_keep_the_game_running() -> TestResult {
        let root = tempfile::tempdir()?;
        let proc = root.path().join("proc");
        fs::create_dir_all(&proc)?;
        symlink(&proc, proc.join("self"))?;
        let game = root.path().join("game");
        touch(&game.join("Edi/EdiConfig.json"))?;
        touch(&game.join("UnityCrashHandler64.exe"))?;
        let helper = game.join("UnityCrashHandler64.exe");
        process(&proc, 70, &[helper.to_str().ok_or("path")?], &[])?;
        assert!(Detector::with_proc(proc).scan().is_empty());
        Ok(())
    }

    #[test]
    fn a_gallery_installed_while_the_game_is_closed_is_found_on_its_next_start() -> TestResult {
        let root = tempfile::tempdir()?;
        let proc = root.path().join("proc");
        fs::create_dir_all(&proc)?;
        symlink(&proc, proc.join("self"))?;
        let game = root.path().join("game");
        touch(&game.join("Game.exe"))?;
        let program = game.join("Game.exe");
        let program = program.to_str().ok_or("path")?;
        process(&proc, 20, &[program], &[])?;
        let mut detector = Detector::with_proc(proc.clone());
        assert!(detector.scan().is_empty());

        fs::remove_dir_all(proc.join("20"))?;
        assert!(detector.scan().is_empty());
        touch(&game.join("Edi/EdiConfig.json"))?;
        process(&proc, 21, &[program], &[])?;
        assert_eq!(detector.scan().len(), 1);
        Ok(())
    }

    #[test]
    fn a_gallery_installed_without_edi_is_found_by_its_definitions() -> TestResult {
        let root = tempfile::tempdir()?;
        let proc = root.path().join("proc");
        fs::create_dir_all(&proc)?;
        symlink(&proc, proc.join("self"))?;
        // The PNC Framework installs only the gallery; any EDI server plays it.
        let game = root.path().join("Post Nut Calamity");
        touch(&game.join("Post Nut Calamity.exe"))?;
        touch(&game.join("Edi/Gallery/handy2/scene.funscript"))?;
        let program = game.join("Post Nut Calamity.exe");
        process(&proc, 30, &[program.to_str().ok_or("path")?], &[])?;
        let mut detector = Detector::with_proc(proc.clone());
        assert!(detector.scan().is_empty());

        touch(&game.join("Edi/Gallery/Definitions.csv"))?;
        fs::remove_dir_all(proc.join("30"))?;
        assert!(detector.scan().is_empty());
        process(&proc, 31, &[program.to_str().ok_or("path")?], &[])?;
        let games = detector.scan();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].config, game.join("Edi/Gallery"));

        // A gallery kept in the Edi folder itself counts too, and a
        // configuration still wins over it.
        let other = root.path().join("Other");
        touch(&other.join("Other.exe"))?;
        touch(&other.join("Edi/Definitions.csv"))?;
        let program = other.join("Other.exe");
        process(&proc, 32, &[program.to_str().ok_or("path")?], &[])?;
        let games = detector.scan();
        assert!(games.iter().any(|found| found.config == other.join("Edi")));
        touch(&game.join("Edi/EdiConfig.json"))?;
        fs::remove_dir_all(proc.join("31"))?;
        fs::remove_dir_all(proc.join("32"))?;
        assert!(detector.scan().is_empty());
        process(
            &proc,
            33,
            &[game.join("Post Nut Calamity.exe").to_str().ok_or("path")?],
            &[],
        )?;
        assert_eq!(detector.scan()[0].config, game.join("Edi/EdiConfig.json"));
        Ok(())
    }

    #[test]
    fn a_cubilink_game_is_found_once_its_scripts_are_synced() -> TestResult {
        let root = tempfile::tempdir()?;
        let proc = root.path().join("proc");
        fs::create_dir_all(&proc)?;
        symlink(&proc, proc.join("self"))?;
        let game = root.path().join("Kaiju");
        touch(&game.join("Kaiju.exe"))?;
        touch(&game.join("BepInEx/plugins/CubiLink/CubiLink.dll"))?;
        let program = game.join("Kaiju.exe");
        process(&proc, 40, &[program.to_str().ok_or("path")?], &[])?;
        let mut detector = Detector::with_proc(proc.clone());
        assert!(detector.scan().is_empty());

        // CubiLink makes its gallery while the game runs.
        touch(&game.join("Gallery/CubiLink/Walk_1x.funscript"))?;
        let games = detector.scan();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].config, game.join("Gallery"));

        // Without CubiLink, a game with no gallery is not looked at again.
        let other = root.path().join("Other");
        touch(&other.join("Other.exe"))?;
        let program = other.join("Other.exe");
        process(&proc, 41, &[program.to_str().ok_or("path")?], &[])?;
        assert_eq!(detector.scan().len(), 1);
        touch(&other.join("Gallery/CubiLink/Walk_1x.funscript"))?;
        assert_eq!(detector.scan().len(), 1);
        Ok(())
    }

    #[test]
    fn launch_processes_survive_command_names_with_spaces_and_parentheses() -> TestResult {
        let process = tempfile::tempdir()?;
        fs::write(
            process.path().join("stat"),
            "42 (Game (x64) .exe) S 1 40 40 0 -1 4194560 100 0 0 0 5 3 0 0 20 0 8 0 123456 0 0",
        )?;
        assert_eq!(
            LaunchProcess::read(process.path(), 42),
            LaunchProcess {
                pid: 42,
                start: 123_456,
                group: 40,
                parent: 1,
            }
        );
        let missing = LaunchProcess::read(&process.path().join("missing"), 7);
        assert_eq!((missing.start, missing.group), (0, 0));
        Ok(())
    }

    #[test]
    fn a_launch_continues_through_its_processes_or_a_handover() {
        let process = |pid, start, group, parent| LaunchProcess {
            pid,
            start,
            group,
            parent,
        };
        // The launcher exits and leaves the game running.
        assert!(same_launch(
            &[process(1, 100, 1, 900), process(2, 105, 1, 1)],
            &[process(2, 105, 1, 1)],
            &Exits::new(),
            &|_| false
        ));
        // The launcher, leading its group, started the game and exited between
        // two scans; the game has a new parent.
        assert!(same_launch(
            &[process(1, 100, 1, 900)],
            &[process(2, 105, 1, 900)],
            &Exits::new(),
            &|_| false
        ));
        // A store leading group 50 started the launcher, which handed over to
        // the game and exited between two scans.
        assert!(same_launch(
            &[process(20, 100, 50, 50)],
            &[process(21, 105, 50, 1)],
            &Exits::new(),
            &|_| false
        ));
        // The store started the game again: it is still the parent.
        assert!(!same_launch(
            &[process(11, 100, 50, 50)],
            &[process(12, 200, 50, 50)],
            &Exits::new(),
            &|_| false
        ));
        // Quit and started again from a terminal: a new group, even when a
        // PID comes back.
        assert!(!same_launch(
            &[process(1, 100, 1, 900)],
            &[process(1, 900, 7, 900)],
            &Exits::new(),
            &|_| false
        ));
        // An unknown group links nothing.
        assert!(!same_launch(
            &[process(1, 100, 0, 0)],
            &[process(2, 105, 0, 0)],
            &Exits::new(),
            &|_| false
        ));
    }

    #[test]
    fn the_processes_at_an_exit_tell_a_handover_from_a_relaunch() {
        let process = |pid, start, group, parent| LaunchProcess {
            pid,
            start,
            group,
            parent,
        };
        let exited = |pid, start, alive: &[LaunchProcess]| {
            Exits::from([(
                (pid, start),
                alive
                    .iter()
                    .map(|process| (process.pid, *process))
                    .collect(),
            )])
        };
        let runner = process(40, 50, 5, 5);
        let runs = |candidate: &LaunchProcess| candidate.pid == runner.pid;
        // A runner that keeps running and does not lead the group starts the
        // game, which exits, then starts it again.
        assert!(!same_launch(
            &[process(30, 100, 5, 40)],
            &[process(31, 200, 5, 40)],
            &exited(30, 100, &[process(30, 100, 5, 40), runner]),
            &runs
        ));
        // A launcher started the game, which was running when it exited; a
        // subreaper leading the group adopted the game.
        assert!(same_launch(
            &[process(20, 100, 5, 40)],
            &[process(21, 205, 5, 5)],
            &exited(20, 100, &[process(20, 100, 5, 40), process(21, 205, 5, 20)]),
            &runs
        ));
        // The launcher started a bootstrapper and exited; the bootstrapper
        // started the game later and exited too, all between two scans.
        let bootstrapper = process(22, 102, 5, 20);
        assert!(same_launch(
            &[process(20, 100, 5, 40)],
            &[process(23, 300, 5, 1)],
            &exited(20, 100, &[process(20, 100, 5, 40), bootstrapper]),
            &|_| false
        ));
        // The game exits while its launcher still runs, then the launcher
        // exits; a runner starts the game again in the same group.
        let game = process(50, 100, 5, 40);
        let launcher = process(51, 90, 5, 40);
        let mut both = exited(50, 100, &[game, launcher]);
        both.extend(exited(51, 90, &[launcher]));
        assert!(!same_launch(
            &[game, launcher],
            &[process(52, 300, 5, 40)],
            &both,
            &|_| false
        ));
        // The new game got the PID of a process that ran at the exit.
        assert!(!same_launch(
            &[process(30, 100, 0, 40)],
            &[process(60, 400, 0, 1)],
            &exited(30, 100, &[process(30, 100, 0, 40), process(60, 90, 0, 1)]),
            &|_| false
        ));
        // A process of another group that was running proves nothing.
        assert!(!same_launch(
            &[process(20, 100, 5, 40)],
            &[process(23, 300, 9, 1)],
            &exited(20, 100, &[process(20, 100, 5, 40), bootstrapper]),
            &|_| false
        ));
    }

    #[test]
    fn a_linked_program_started_through_dots_keeps_its_own_folder() -> TestResult {
        let root = tempfile::tempdir()?;
        let proc = root.path().join("proc");
        fs::create_dir_all(&proc)?;
        symlink(&proc, proc.join("self"))?;
        let runtime = root.path().join("runtime/engine");
        touch(&runtime)?;
        let game = root.path().join("GameDir");
        touch(&game.join("Edi/EdiConfig.json"))?;
        fs::create_dir_all(game.join("bin"))?;
        symlink(&runtime, game.join("Game"))?;
        let directory = process(&proc, 120, &["../Game"], &[])?;
        symlink(game.join("bin"), directory.join("cwd"))?;
        symlink(&runtime, directory.join("exe"))?;
        let games = Detector::with_proc(proc).scan();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].executable, fs::canonicalize(&game)?.join("Game"));
        Ok(())
    }

    #[test]
    fn a_surviving_crash_handler_is_not_part_of_the_launch() -> TestResult {
        let root = tempfile::tempdir()?;
        let proc = root.path().join("proc");
        fs::create_dir_all(&proc)?;
        symlink(&proc, proc.join("self"))?;
        let game = root.path().join("game");
        touch(&game.join("Edi/EdiConfig.json"))?;
        for program in ["Game.exe", "UnityCrashHandler64.exe"] {
            touch(&game.join(program))?;
        }
        let helper = game.join("UnityCrashHandler64.exe");
        process(&proc, 110, &[helper.to_str().ok_or("path")?], &[])?;
        let main = game.join("Game.exe");
        process(&proc, 111, &[main.to_str().ok_or("path")?], &[])?;
        let games = Detector::with_proc(proc).scan();
        assert_eq!(games.len(), 1);
        let pids: Vec<u32> = games[0].launch.iter().map(|process| process.pid).collect();
        assert_eq!(pids, vec![111]);
        Ok(())
    }

    #[test]
    fn windows_paths_climb_by_name_within_their_drive() -> TestResult {
        let root = tempfile::tempdir()?;
        let prefix = root.path().join("prefix");
        let drive = root.path().join("drive");
        fs::create_dir_all(prefix.join("dosdevices"))?;
        fs::create_dir_all(drive.join("Castle/assets"))?;
        touch(&drive.join("Castle/Castle.exe"))?;
        symlink(&drive, prefix.join("dosdevices/d:"))?;
        let environment = HashMap::from([(
            "WINEPREFIX".to_owned(),
            prefix.to_string_lossy().into_owned(),
        )]);
        let drive = fs::canonicalize(&drive)?;
        assert_eq!(
            windows_to_host(&environment, "D:\\Castle\\assets\\..\\Castle.exe"),
            Some(drive.join("Castle/Castle.exe"))
        );
        assert_eq!(
            windows_to_host(&environment, "D:\\..\\Castle\\Castle.exe"),
            Some(drive.join("Castle/Castle.exe"))
        );
        // A folder that `..` leaves again need not exist.
        assert_eq!(
            windows_to_host(&environment, "D:\\Castle\\old-assets\\..\\Castle.exe"),
            Some(drive.join("Castle/Castle.exe"))
        );
        Ok(())
    }

    #[test]
    fn drive_z_maps_to_the_root_without_a_prefix() {
        let environment = HashMap::new();
        assert_eq!(
            windows_to_host(&environment, "Z:\\"),
            Some(PathBuf::from("/"))
        );
        assert_eq!(windows_to_host(&environment, "D:\\Game.exe"), None);
    }
}
