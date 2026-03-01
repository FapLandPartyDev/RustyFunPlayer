//! The password of a running VLC's web interface, read as VLC reads it: from
//! its command line, else from the configuration file it loads. VLC answers
//! every request with 403 while no password is set, so a VLC without one
//! cannot be followed.

use std::path::{Path, PathBuf};

use crate::sources::edi::processes::{self, Processes};

/// The password a VLC started with `arguments`, its program name left out,
/// gives its web interface. `variable` reads VLC's environment and
/// `relative` places a relative path the way VLC's folder does.
pub fn password(
    arguments: &[String],
    variable: impl Fn(&str) -> Option<String>,
    relative: impl Fn(&Path) -> PathBuf,
) -> Option<String> {
    if let Some(password) = option(arguments, "http-password") {
        return (!password.is_empty()).then_some(password);
    }
    if flag(arguments, "ignore-config") {
        return None;
    }
    let config = match option(arguments, "config") {
        Some(path) => relative(Path::new(&path)),
        None => default_config(&variable)?,
    };
    let text = std::fs::read_to_string(config).ok()?;
    config_value(&text, "http-password").filter(|password| !password.is_empty())
}

/// The password of the running VLC `pid`, when it still runs as the process
/// started at `start` and belongs to this user, whose files it reads.
pub fn running_password(pid: u32, start: u64) -> Option<String> {
    let processes = processes::native();
    let own = processes.user()?;
    if processes.owner(pid)? != own || processes.launch(pid).start != start {
        return None;
    }
    process_password(&*processes, pid)
}

/// The password of the running VLC `pid`.
pub fn process_password(processes: &dyn Processes, pid: u32) -> Option<String> {
    let command = processes.command_line(pid)?;
    let arguments: Vec<String> = command
        .split(|byte| *byte == 0)
        .skip(1)
        .filter(|argument| !argument.is_empty())
        .map(|argument| String::from_utf8_lossy(argument).into_owned())
        .collect();
    let environment = processes.environment(pid).unwrap_or_default();
    let variable = |name: &str| {
        environment.split(|byte| *byte == 0).find_map(|pair| {
            let pair = String::from_utf8_lossy(pair);
            let (key, value) = pair.split_once('=')?;
            (key == name).then(|| value.to_owned())
        })
    };
    let folder = processes.cwd(pid).unwrap_or_default();
    password(&arguments, variable, |path| folder.join(path))
}

/// The value of the long option `--name`, given as `--name=value` or
/// `--name value`. The last one counts.
fn option(arguments: &[String], name: &str) -> Option<String> {
    let long = format!("--{name}");
    let mut value = None;
    let mut arguments = arguments.iter();
    while let Some(argument) = arguments.next() {
        if argument == "--" {
            break;
        }
        let Some(rest) = argument.strip_prefix(&long) else {
            continue;
        };
        if let Some(inline) = rest.strip_prefix('=') {
            value = Some(inline.to_owned());
        } else if rest.is_empty() {
            value = arguments.next().cloned();
        }
    }
    value
}

/// Whether the switch `--name` is on: given, and not turned off later by
/// `--no-name`.
fn flag(arguments: &[String], name: &str) -> bool {
    let (on, off) = (format!("--{name}"), format!("--no-{name}"));
    arguments
        .iter()
        .take_while(|argument| *argument != "--")
        .fold(false, |set, argument| {
            if *argument == on {
                true
            } else if *argument == off {
                false
            } else {
                set
            }
        })
}

/// VLC's own configuration file: `vlc/vlcrc` in the user's configuration
/// folder. Flatpak points the folder into the app's data.
#[cfg(not(target_os = "macos"))]
fn default_config(variable: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let folder = variable("XDG_CONFIG_HOME")
        .filter(|folder| Path::new(folder).is_absolute())
        .map(PathBuf::from)
        .or_else(|| variable("HOME").map(|home| Path::new(&home).join(".config")))?;
    Some(folder.join("vlc").join("vlcrc"))
}

/// VLC's own configuration file on macOS, in its preferences folder.
#[cfg(target_os = "macos")]
fn default_config(variable: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let home = variable("HOME").filter(|home| Path::new(home).is_absolute())?;
    Some(Path::new(&home).join("Library/Preferences/org.videolan.vlc/vlcrc"))
}

/// The value VLC saved for `key`. Options at their default are saved as
/// comments, which do not count.
fn config_value(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let (name, value) = line.split_once('=')?;
        (name == key).then(|| value.trim_end_matches('\r').to_owned())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arguments(text: &str) -> Vec<String> {
        text.split_whitespace().map(str::to_owned).collect()
    }

    fn no_variables(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn the_command_line_comes_first_and_the_last_option_counts() {
        let same = |path: &Path| path.to_path_buf();
        for (line, expected) in [
            ("--extraintf=http --http-password=first", Some("first")),
            (
                "--http-password first --http-password=second",
                Some("second"),
            ),
            ("--http-password= file.mp4", None),
            ("-- --http-password=late", None),
        ] {
            assert_eq!(
                password(&arguments(line), no_variables, same).as_deref(),
                expected,
                "{line}"
            );
        }
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn the_configuration_file_is_found_as_vlc_finds_it() -> std::io::Result<()> {
        let home = tempfile::tempdir()?;
        let config = home.path().join(".config/vlc");
        std::fs::create_dir_all(&config)?;
        std::fs::write(
            config.join("vlcrc"),
            "[core] # core program\n#http-port=8080\nhttp-port=9090\n\
             [lua] # Lua interpreter\n#http-password=\nhttp-password=se=cret\n",
        )?;
        let home_path = home.path().to_string_lossy().into_owned();
        let variable = |name: &str| (name == "HOME").then(|| home_path.clone());
        let same = |path: &Path| path.to_path_buf();
        assert_eq!(password(&[], variable, same).as_deref(), Some("se=cret"));
        assert_eq!(
            password(&arguments("--ignore-config"), variable, same),
            None
        );
        assert_eq!(
            password(
                &arguments("--ignore-config --no-ignore-config"),
                variable,
                same
            )
            .as_deref(),
            Some("se=cret")
        );

        // A relative --config is read from VLC's folder.
        std::fs::write(home.path().join("other"), "http-password=other\n")?;
        let folder = home.path().to_path_buf();
        assert_eq!(
            password(&arguments("--config other"), no_variables, |path| folder
                .join(path))
            .as_deref(),
            Some("other")
        );

        // Flatpak's configuration folder; a password left at its default
        // is a comment.
        let flatpak = home.path().join("flatpak");
        std::fs::create_dir_all(flatpak.join("vlc"))?;
        std::fs::write(flatpak.join("vlc/vlcrc"), "[lua]\n#http-password=\n")?;
        let flatpak = flatpak.to_string_lossy().into_owned();
        let variable = |name: &str| match name {
            "XDG_CONFIG_HOME" => Some(flatpak.clone()),
            "HOME" => Some(home_path.clone()),
            _ => None,
        };
        assert_eq!(password(&[], variable, same), None);
        Ok(())
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_configuration_file_is_found_in_the_preferences_on_macos() -> std::io::Result<()> {
        let home = tempfile::tempdir()?;
        let config = home.path().join("Library/Preferences/org.videolan.vlc");
        std::fs::create_dir_all(&config)?;
        std::fs::write(config.join("vlcrc"), "[lua]\nhttp-password=secret\n")?;
        let home_path = home.path().to_string_lossy().into_owned();
        let variable = |name: &str| (name == "HOME").then(|| home_path.clone());
        let same = |path: &Path| path.to_path_buf();
        assert_eq!(password(&[], variable, same).as_deref(), Some("secret"));
        Ok(())
    }
}
