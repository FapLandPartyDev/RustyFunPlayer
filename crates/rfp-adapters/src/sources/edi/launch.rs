//! Starting an EDI game. Steam owns games it knows, including non-Steam
//! shortcuts, so their Proton choice and prefix stay Steam's. Other Windows
//! games run through umu-launcher or a Steam Proton build directly.

use std::{
    ffi::OsString,
    fs::{self, File},
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use serde::{Deserialize, Serialize};

use super::steam::Steam;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Launcher {
    /// Steam when the game is known to Steam, otherwise Proton for Windows
    /// programs and a direct start for native ones.
    #[default]
    Automatic,
    Steam,
    Proton,
    Wine,
    Native,
    Script,
    Command,
}

impl Launcher {
    pub const ALL: [Self; 7] = [
        Self::Automatic,
        Self::Steam,
        Self::Proton,
        Self::Wine,
        Self::Native,
        Self::Script,
        Self::Command,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Automatic => "Automatic",
            Self::Steam => "Steam",
            Self::Proton => "Proton",
            Self::Wine => "Wine",
            Self::Native => "Native",
            Self::Script => "Shell script",
            Self::Command => "Custom command",
        }
    }
}

/// What a launch needs to know about one game.
#[derive(Clone, Debug)]
pub struct LaunchRequest<'a> {
    pub launcher: Launcher,
    pub steam_game_id: Option<u64>,
    pub executable: Option<&'a Path>,
    pub script: Option<&'a Path>,
    pub arguments: &'a str,
    pub command: &'a str,
    /// A Proton build's folder; the preferred installed build when unset.
    pub proton: Option<&'a Path>,
    pub prefix: &'a Path,
    pub root: &'a Path,
}

impl Default for LaunchRequest<'_> {
    fn default() -> Self {
        Self {
            launcher: Launcher::default(),
            steam_game_id: None,
            executable: None,
            script: None,
            arguments: "",
            command: "",
            proton: None,
            prefix: Path::new(""),
            root: Path::new(""),
        }
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum LaunchError {
    #[error("This game is not in Steam. Add it to Steam or choose another launcher")]
    NotInSteam,
    #[error("Choose the game's executable first")]
    NoExecutable,
    #[error("Choose the game's shell script first")]
    NoScript,
    #[error("Cannot use {0} as a shell script. Choose an existing .sh file")]
    InvalidScript(PathBuf),
    #[error("No Proton build was found. Install Proton in Steam or umu-launcher")]
    NoProton,
    #[error("Wine is not installed")]
    NoWine,
    #[error("Steam is not installed")]
    NoSteam,
    #[error("Enter a launch command first")]
    NoCommand,
    #[error("Cannot start the game: {0}")]
    Start(String),
}

/// A resolved process; separate from spawning so tests can inspect it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaunchPlan {
    pub program: PathBuf,
    pub arguments: Vec<OsString>,
    pub environment: Vec<(String, OsString)>,
    pub directory: PathBuf,
    /// The Proton prefix to create before starting, when Proton owns one.
    pub prefix: Option<PathBuf>,
}

/// Host programs a launch may use, looked up once per launch.
#[derive(Clone, Debug, Default)]
pub struct Host {
    pub steam: Option<PathBuf>,
    pub flatpak: Option<PathBuf>,
    pub xdg_open: Option<PathBuf>,
    pub umu: Option<PathBuf>,
    pub wine: Option<PathBuf>,
    /// NixOS cannot run Proton's prebuilt binaries outside an FHS sandbox.
    pub steam_run: Option<PathBuf>,
}

impl Host {
    #[cfg(not(target_os = "macos"))]
    pub fn detect() -> Self {
        let nixos = std::fs::read_to_string("/etc/os-release")
            .is_ok_and(|release| release.lines().any(|line| line.trim() == "ID=nixos"));
        Self {
            steam: find_program("steam"),
            flatpak: find_program("flatpak"),
            xdg_open: find_program("xdg-open"),
            umu: find_program("umu-run"),
            wine: find_program("wine"),
            steam_run: nixos.then(|| find_program("steam-run")).flatten(),
        }
    }

    /// Steam opens through its URL with `open`; Wine comes from `PATH`, or
    /// from where Homebrew, CrossOver, Wine's own app or Whisky put it.
    #[cfg(target_os = "macos")]
    pub fn detect() -> Self {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|home| home.is_absolute());
        Self {
            steam: find_program("steam"),
            flatpak: None,
            xdg_open: Some(PathBuf::from("/usr/bin/open")),
            umu: None,
            wine: find_program("wine")
                .or_else(|| find_program("wine64"))
                .or_else(|| mac_wine(home.as_deref(), Path::new("/"))),
            steam_run: None,
        }
    }
}

/// Wine where macOS installs keep it, outside `PATH` of an app started
/// from the Finder.
#[cfg(any(target_os = "macos", test))]
fn mac_wine(home: Option<&Path>, root: &Path) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = [
        "opt/homebrew/bin/wine",
        "opt/homebrew/bin/wine64",
        "usr/local/bin/wine",
        "usr/local/bin/wine64",
        "Applications/Wine Stable.app/Contents/Resources/wine/bin/wine",
        "Applications/Wine Devel.app/Contents/Resources/wine/bin/wine",
        "Applications/Wine Staging.app/Contents/Resources/wine/bin/wine",
        "Applications/CrossOver.app/Contents/SharedSupport/CrossOver/bin/wine",
    ]
    .iter()
    .map(|path| root.join(path))
    .collect();
    if let Some(home) = home {
        let whisky =
            home.join("Library/Application Support/com.isaacmarovitz.Whisky/Libraries/Wine/bin");
        candidates.extend([whisky.join("wine64"), whisky.join("wine")]);
    }
    candidates.into_iter().find(|path| {
        path.metadata()
            .is_ok_and(|metadata| is_executable(&metadata))
    })
}

pub fn find_program(name: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|directory| directory.join(name))
        .find(|path| {
            path.metadata()
                .is_ok_and(|metadata| is_executable(&metadata))
        })
}

#[cfg(unix)]
fn is_executable(metadata: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    metadata.is_file() && metadata.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn is_executable(metadata: &std::fs::Metadata) -> bool {
    metadata.is_file()
}

pub fn is_windows_program(path: &Path) -> bool {
    path.extension().is_some_and(|extension| {
        ["exe", "bat", "msi", "lnk"]
            .iter()
            .any(|known| extension.eq_ignore_ascii_case(known))
    })
}

pub fn is_shell_script(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("sh"))
        && path.is_file()
}

pub fn shell_scripts(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut scripts: Vec<_> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| is_shell_script(path))
        .collect();
    scripts.sort();
    scripts
}

/// Splits arguments on whitespace, keeping double-quoted runs together.
fn split_arguments(arguments: &str) -> Vec<OsString> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut started = false;
    for character in arguments.chars() {
        match character {
            '"' => {
                quoted = !quoted;
                started = true;
            }
            character if character.is_whitespace() && !quoted => {
                if started {
                    parts.push(std::mem::take(&mut current).into());
                    started = false;
                }
            }
            character => {
                current.push(character);
                started = true;
            }
        }
    }
    if started {
        parts.push(current.into());
    }
    parts
}

pub fn plan(
    request: &LaunchRequest<'_>,
    steam: &Steam,
    host: &Host,
) -> Result<LaunchPlan, LaunchError> {
    let windows = request.executable.is_some_and(is_windows_program);
    let launcher = match request.launcher {
        Launcher::Automatic if request.steam_game_id.is_some() => Launcher::Steam,
        Launcher::Automatic if request.executable.is_none() => {
            return Err(LaunchError::NoExecutable);
        }
        // macOS has no Proton; Wine runs Windows games there.
        Launcher::Automatic if windows && cfg!(target_os = "macos") => Launcher::Wine,
        Launcher::Automatic if windows => Launcher::Proton,
        Launcher::Automatic => Launcher::Native,
        launcher => launcher,
    };
    match launcher {
        Launcher::Steam => steam_plan(request, steam, host),
        Launcher::Proton => proton_plan(request, steam, host),
        Launcher::Wine => {
            let executable = request.executable.ok_or(LaunchError::NoExecutable)?;
            let wine = host.wine.clone().ok_or(LaunchError::NoWine)?;
            let mut arguments = vec![executable.as_os_str().to_owned()];
            arguments.extend(split_arguments(request.arguments));
            Ok(LaunchPlan {
                program: wine,
                arguments,
                environment: vec![("WINEPREFIX".into(), request.prefix.as_os_str().to_owned())],
                directory: working_directory(executable, request.root),
                prefix: Some(request.prefix.to_path_buf()),
            })
        }
        Launcher::Native => {
            let executable = request.executable.ok_or(LaunchError::NoExecutable)?;
            Ok(LaunchPlan {
                program: executable.to_path_buf(),
                arguments: split_arguments(request.arguments),
                environment: Vec::new(),
                directory: working_directory(executable, request.root),
                prefix: None,
            })
        }
        Launcher::Script => script_plan(request),
        Launcher::Command => {
            let command = request.command.trim();
            if command.is_empty() {
                return Err(LaunchError::NoCommand);
            }
            Ok(LaunchPlan {
                program: "/bin/sh".into(),
                arguments: vec!["-c".into(), command.into()],
                environment: request
                    .executable
                    .map(|executable| {
                        (
                            "RFP_EDI_EXECUTABLE".into(),
                            executable.as_os_str().to_owned(),
                        )
                    })
                    .into_iter()
                    .collect(),
                directory: request.root.to_path_buf(),
                prefix: None,
            })
        }
        Launcher::Automatic => Err(LaunchError::NoExecutable),
    }
}

fn script_plan(request: &LaunchRequest<'_>) -> Result<LaunchPlan, LaunchError> {
    let script = std::path::absolute(
        request
            .root
            .join(request.script.ok_or(LaunchError::NoScript)?),
    )
    .map_err(|error| LaunchError::Start(error.to_string()))?;
    if !is_shell_script(&script) {
        return Err(LaunchError::InvalidScript(script));
    }

    let read_error = |error| LaunchError::Start(format!("{}: {error}", script.display()));
    let file = File::open(&script).map_err(read_error)?;
    let mut line = Vec::new();
    BufReader::new(file.take(256))
        .read_until(b'\n', &mut line)
        .map_err(read_error)?;

    let mut arguments = Vec::new();
    let program = if let Some(shebang) = line.strip_prefix(b"#!") {
        let shebang = std::str::from_utf8(shebang)
            .map_err(|_| LaunchError::Start(format!("Invalid shebang in {}", script.display())))?
            .trim_ascii();
        let (interpreter, option) = shebang.split_once([' ', '\t']).unwrap_or((shebang, ""));
        if !Path::new(interpreter).is_absolute() {
            return Err(LaunchError::Start(format!(
                "Invalid shebang in {}",
                script.display()
            )));
        }
        if !option.trim_ascii().is_empty() {
            arguments.push(option.trim_ascii().into());
        }
        PathBuf::from(interpreter)
    } else {
        PathBuf::from("/bin/sh")
    };
    let directory = working_directory(&script, request.root);
    arguments.push(script.into_os_string());
    arguments.extend(split_arguments(request.arguments));
    Ok(LaunchPlan {
        program,
        arguments,
        environment: Vec::new(),
        directory,
        prefix: None,
    })
}

fn steam_plan(
    request: &LaunchRequest<'_>,
    steam: &Steam,
    host: &Host,
) -> Result<LaunchPlan, LaunchError> {
    let game = request.steam_game_id.ok_or(LaunchError::NotInSteam)?;
    let url: OsString = format!("steam://rungameid/{game}").into();
    let flatpak_steam = steam.roots().iter().all(|root| {
        root.to_string_lossy()
            .contains("/.var/app/com.valvesoftware.Steam/")
    });
    let (program, arguments) = match (&host.steam, &host.flatpak) {
        (Some(steam), _) if !flatpak_steam => (steam.clone(), vec![url]),
        (_, Some(flatpak)) if flatpak_steam && steam.is_installed() => (
            flatpak.clone(),
            vec!["run".into(), "com.valvesoftware.Steam".into(), url],
        ),
        (Some(steam), _) => (steam.clone(), vec![url]),
        _ => (
            host.xdg_open.clone().ok_or(LaunchError::NoSteam)?,
            vec![url],
        ),
    };
    Ok(LaunchPlan {
        program,
        arguments,
        environment: Vec::new(),
        directory: request.root.to_path_buf(),
        prefix: None,
    })
}

fn proton_plan(
    request: &LaunchRequest<'_>,
    steam: &Steam,
    host: &Host,
) -> Result<LaunchPlan, LaunchError> {
    let executable = request.executable.ok_or(LaunchError::NoExecutable)?;
    let directory = working_directory(executable, request.root);
    let prefix = request.prefix.to_path_buf();
    let tool = request
        .proton
        .map(Path::to_path_buf)
        .filter(|tool| tool.join("proton").is_file())
        .or_else(|| {
            steam
                .proton_tools()
                .into_iter()
                .next()
                .map(|tool| tool.directory)
        });
    let mut game_arguments = vec![executable.as_os_str().to_owned()];
    game_arguments.extend(split_arguments(request.arguments));

    if let Some(umu) = &host.umu {
        let mut environment = vec![
            ("WINEPREFIX".into(), prefix.as_os_str().to_owned()),
            ("GAMEID".into(), "umu-default".into()),
        ];
        if let Some(tool) = &tool {
            environment.push(("PROTONPATH".into(), tool.as_os_str().to_owned()));
        }
        return Ok(LaunchPlan {
            program: umu.clone(),
            arguments: game_arguments,
            environment,
            directory,
            prefix: Some(prefix),
        });
    }

    let tool = tool.ok_or(LaunchError::NoProton)?;
    let client = steam
        .roots()
        .first()
        .cloned()
        .unwrap_or_else(|| prefix.clone());
    let mut arguments = vec!["run".into()];
    arguments.extend(game_arguments);
    let script = tool.join("proton");
    let (program, arguments) = match &host.steam_run {
        Some(steam_run) => {
            arguments.insert(0, script.into_os_string());
            (steam_run.clone(), arguments)
        }
        None => (script, arguments),
    };
    Ok(LaunchPlan {
        program,
        arguments,
        environment: vec![
            (
                "STEAM_COMPAT_DATA_PATH".into(),
                prefix.as_os_str().to_owned(),
            ),
            (
                "STEAM_COMPAT_CLIENT_INSTALL_PATH".into(),
                client.into_os_string(),
            ),
        ],
        directory,
        prefix: Some(prefix),
    })
}

fn working_directory(executable: &Path, root: &Path) -> PathBuf {
    executable
        .parent()
        .filter(|parent| parent.is_dir())
        .unwrap_or(root)
        .to_path_buf()
}

/// Starts the plan in its own process group, so the game outlives the player
/// and does not receive its terminal's signals.
pub fn spawn(plan: &LaunchPlan) -> Result<(), LaunchError> {
    if let Some(prefix) = &plan.prefix {
        std::fs::create_dir_all(prefix).map_err(|error| LaunchError::Start(error.to_string()))?;
    }
    let mut command = Command::new(&plan.program);
    command
        .args(&plan.arguments)
        .envs(plan.environment.iter().map(|(key, value)| (key, value)))
        .current_dir(&plan.directory)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut child = command
        .spawn()
        .map_err(|error| LaunchError::Start(format!("{}: {error}", plan.program.display())))?;
    // Reap the launcher when it exits so it does not linger as a zombie.
    std::thread::Builder::new()
        .name("edi-launch".into())
        .spawn(move || {
            let _ = child.wait();
        })
        .map_err(|error| LaunchError::Start(error.to_string()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request<'a>(executable: Option<&'a Path>) -> LaunchRequest<'a> {
        LaunchRequest {
            executable,
            arguments: "-screen-fullscreen 0 \"--name=Two words\"",
            prefix: Path::new("/data/prefix"),
            root: Path::new("/games/Game"),
            ..LaunchRequest::default()
        }
    }

    #[cfg(unix)]
    #[test]
    fn custom_command_runs_an_unquoted_script_path() -> Result<(), Box<dyn std::error::Error>> {
        let folder = tempfile::tempdir()?;
        fs::write(folder.path().join("launch.sh"), b"printf '%s' \"$1\"\n")?;
        let command = format!("bash {}/launch.sh 'two words'", folder.path().display());
        let request = LaunchRequest {
            launcher: Launcher::Command,
            command: &command,
            root: folder.path(),
            ..request(None)
        };
        let launch = plan(&request, &Steam::default(), &Host::default())?;
        let output = Command::new(&launch.program)
            .args(&launch.arguments)
            .current_dir(&launch.directory)
            .output()?;
        assert!(output.status.success(), "{output:?}");
        assert_eq!(output.stdout, b"two words");
        Ok(())
    }

    #[test]
    fn steam_games_launch_through_steam() -> Result<(), LaunchError> {
        let host = Host {
            steam: Some("/usr/bin/steam".into()),
            ..Host::default()
        };
        let steam_game = LaunchRequest {
            steam_game_id: Some(42),
            ..request(Some(Path::new("/games/Game/Game.exe")))
        };
        let plan = plan(&steam_game, &Steam::default(), &host)?;
        assert_eq!(plan.program, PathBuf::from("/usr/bin/steam"));
        assert_eq!(plan.arguments, [OsString::from("steam://rungameid/42")]);
        let missing = LaunchRequest {
            launcher: Launcher::Steam,
            ..request(None)
        };
        assert_eq!(
            super::plan(&missing, &Steam::default(), &host),
            Err(LaunchError::NotInSteam)
        );
        Ok(())
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn windows_programs_prefer_umu_then_proton_in_steam_run()
    -> Result<(), Box<dyn std::error::Error>> {
        let folder = tempfile::tempdir()?;
        let tool = folder.path().join("GE-Proton10-4");
        std::fs::create_dir_all(&tool)?;
        std::fs::write(tool.join("proton"), b"")?;
        let executable = PathBuf::from("/games/Game/Game.exe");
        let request = LaunchRequest {
            proton: Some(&tool),
            ..request(Some(&executable))
        };
        let umu = Host {
            umu: Some("/bin/umu-run".into()),
            ..Host::default()
        };
        let plan = plan(&request, &Steam::default(), &umu)?;
        assert_eq!(plan.program, PathBuf::from("/bin/umu-run"));
        assert_eq!(
            plan.arguments,
            [
                "/games/Game/Game.exe",
                "-screen-fullscreen",
                "0",
                "--name=Two words"
            ]
            .map(OsString::from)
        );
        assert!(
            plan.environment
                .contains(&("PROTONPATH".into(), tool.clone().into_os_string()))
        );

        let nixos = Host {
            steam_run: Some("/bin/steam-run".into()),
            ..Host::default()
        };
        let plan = super::plan(&request, &Steam::default(), &nixos)?;
        assert_eq!(plan.program, PathBuf::from("/bin/steam-run"));
        assert_eq!(plan.arguments[0], tool.join("proton").into_os_string());
        assert_eq!(plan.arguments[1], OsString::from("run"));
        assert!(plan.environment.contains(&(
            "STEAM_COMPAT_DATA_PATH".into(),
            OsString::from("/data/prefix")
        )));

        let without = LaunchRequest {
            proton: None,
            ..request.clone()
        };
        assert_eq!(
            super::plan(&without, &Steam::default(), &Host::default()),
            Err(LaunchError::NoProton)
        );
        Ok(())
    }

    #[test]
    fn native_programs_start_directly() -> Result<(), LaunchError> {
        let executable = PathBuf::from("/games/Game/Game.x86_64");
        let plan = plan(
            &request(Some(&executable)),
            &Steam::default(),
            &Host::default(),
        )?;
        assert_eq!(plan.program, executable);
        assert_eq!(plan.prefix, None);
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn shell_launcher_runs_the_selected_script_with_its_interpreter_and_options()
    -> Result<(), Box<dyn std::error::Error>> {
        let folder = tempfile::tempdir()?;
        let script = folder.path().join("Launch Game.sh");
        let fallback = folder.path().join("fallback.sh");
        fs::write(&script, b"#!/bin/sh -u\ncase $- in *u*) ;; *) exit 1;; esac\nprintf '%s\\n' \"$(pwd -P)\" \"$@\"\n")?;
        fs::write(&fallback, b"printf '%s\\n' \"$1\"\n")?;
        fs::write(folder.path().join("Game.exe"), b"")?;
        fs::create_dir(folder.path().join("directory.sh"))?;
        assert_eq!(
            shell_scripts(folder.path()),
            [script.clone(), fallback.clone()]
        );

        let request = LaunchRequest {
            launcher: Launcher::Script,
            root: folder.path(),
            script: script.file_name().map(Path::new),
            arguments: "\"two words\"",
            ..request(None)
        };
        let launch = plan(&request, &Steam::default(), &Host::default())?;
        assert!(launch.environment.is_empty());
        assert_eq!(launch.prefix, None);
        let output = Command::new(&launch.program)
            .args(&launch.arguments)
            .current_dir(&launch.directory)
            .output()?;
        assert!(output.status.success());
        assert_eq!(
            String::from_utf8(output.stdout)?,
            format!("{}\ntwo words\n", folder.path().canonicalize()?.display())
        );

        let fallback = LaunchRequest {
            script: Some(&fallback),
            ..request.clone()
        };
        let launch = plan(&fallback, &Steam::default(), &Host::default())?;
        assert_eq!(launch.program, Path::new("/bin/sh"));
        assert_eq!(launch.arguments.len(), 2);

        fs::remove_file(&script)?;
        assert_eq!(
            plan(&request, &Steam::default(), &Host::default()),
            Err(LaunchError::InvalidScript(script))
        );
        Ok(())
    }

    #[test]
    fn windows_programs_run_through_wine_on_macos() -> Result<(), Box<dyn std::error::Error>> {
        let executable = PathBuf::from("/games/Game/Game.exe");
        let wine = Host {
            wine: Some("/opt/homebrew/bin/wine".into()),
            ..Host::default()
        };
        let request = LaunchRequest {
            launcher: if cfg!(target_os = "macos") {
                Launcher::Automatic
            } else {
                Launcher::Wine
            },
            ..request(Some(&executable))
        };
        let plan = plan(&request, &Steam::default(), &wine)?;
        assert_eq!(plan.program, PathBuf::from("/opt/homebrew/bin/wine"));
        assert_eq!(plan.prefix.as_deref(), Some(Path::new("/data/prefix")));

        // Wine outside `PATH`, as Whisky installs it.
        let folder = tempfile::tempdir()?;
        assert_eq!(mac_wine(Some(folder.path()), folder.path()), None);
        let whisky = folder
            .path()
            .join("Library/Application Support/com.isaacmarovitz.Whisky/Libraries/Wine/bin/wine64");
        std::fs::create_dir_all(whisky.parent().ok_or("parent")?)?;
        std::fs::write(&whisky, b"")?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&whisky, std::fs::Permissions::from_mode(0o755))?;
        }
        assert_eq!(mac_wine(Some(folder.path()), folder.path()), Some(whisky));
        Ok(())
    }
}
