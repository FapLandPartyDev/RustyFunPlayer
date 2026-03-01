//! Starts the detector at login while it relays IVE, since the IVE Companion
//! then listens where only the bridge leads. A user service that runs the
//! detector does that already.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

const FILE: &str = "rustyfunplayer-detect.desktop";
const SERVICE: &str = "rustyfunplayer-detect.service";
/// Marks the entry as the one this program wrote.
pub const ARGUMENT: &str = "--while-ive";

#[derive(Debug)]
pub struct Autostart {
    entry: Option<PathBuf>,
    services: Vec<PathBuf>,
}

impl Autostart {
    pub fn user() -> Self {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let base = |variable: &str, fallback: &str| {
            std::env::var_os(variable)
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .or_else(|| home.as_ref().map(|home| home.join(fallback)))
        };
        let config = base("XDG_CONFIG_HOME", ".config");
        let data = base("XDG_DATA_HOME", ".local/share");
        let mut services: Vec<PathBuf> = [config.as_ref(), data.as_ref()]
            .into_iter()
            .flatten()
            .map(|base| base.join("systemd/user"))
            .collect();
        services.extend(
            [
                "/etc/systemd/user",
                "/usr/lib/systemd/user",
                "/usr/local/lib/systemd/user",
            ]
            .map(PathBuf::from),
        );
        Self {
            entry: config.map(|config| config.join("autostart").join(FILE)),
            services: services
                .into_iter()
                .map(|folder| folder.join(SERVICE))
                .collect(),
        }
    }

    /// Starts `command` at login, unless a user service runs the detector.
    pub fn ensure(&self, command: &[String]) {
        let Some(entry) = &self.entry else {
            return;
        };
        if self.services.iter().any(|service| service.exists()) {
            self.remove();
            return;
        }
        let contents = desktop_entry(command);
        if fs::read_to_string(entry).is_ok_and(|current| current == contents) {
            return;
        }
        let written = entry
            .parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| fs::write(entry, contents));
        match written {
            Ok(()) => eprintln!("starts at login from {}", entry.display()),
            Err(error) => eprintln!("cannot write {}: {error}", entry.display()),
        }
    }

    /// Removes the entry this program wrote.
    pub fn remove(&self) {
        let Some(entry) = &self.entry else {
            return;
        };
        if fs::read_to_string(entry).is_ok_and(|current| current.contains(ARGUMENT))
            && let Err(error) = fs::remove_file(entry)
            && error.kind() != io::ErrorKind::NotFound
        {
            eprintln!("cannot remove {}: {error}", entry.display());
        }
    }
}

/// How the login entry names this program: by name when that finds this
/// same program, which survives updates that move it, else by its path.
pub fn program() -> String {
    let current = std::env::current_exe().ok();
    let name = "rustyfunplayer-detect";
    let found = std::env::var_os("PATH").and_then(|path| {
        std::env::split_paths(&path)
            .map(|folder| folder.join(name))
            .find(|candidate| candidate.is_file())
    });
    let same = |path: &Path| fs::canonicalize(path).ok();
    match (&current, &found) {
        (Some(current), Some(found)) if same(current) == same(found) => name.into(),
        (Some(current), _) => current.to_string_lossy().into_owned(),
        _ => name.into(),
    }
}

fn desktop_entry(command: &[String]) -> String {
    let exec = command
        .iter()
        .map(|argument| quote(argument))
        .collect::<Vec<_>>()
        .join(" ");
    format!(
        "[Desktop Entry]
Type=Application
Name=RustyFunPlayer IVE bridge
Comment=Lets RustyFunPlayer play every axis of what IVE plays
Exec={exec}
Icon=io.github.faplandpartydev.RustyFunPlayer
Terminal=false
NoDisplay=true
X-GNOME-Autostart-enabled=true
"
    )
}

/// Quotes an argument for a desktop entry's `Exec` key.
fn quote(argument: &str) -> String {
    let plain = !argument.is_empty()
        && argument
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./=:+,@".contains(c));
    if plain {
        return argument.into();
    }
    let mut quoted = String::from('"');
    for c in argument.chars() {
        if matches!(c, '"' | '`' | '$' | '\\') {
            quoted.push('\\');
        }
        quoted.push(c);
    }
    quoted.push('"');
    // `%` starts a field code in the key itself.
    quoted.replace('%', "%%")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_entry_runs_the_detector_and_is_removed_again() -> io::Result<()> {
        let folder = tempfile::tempdir()?;
        let autostart = Autostart {
            entry: Some(folder.path().join("autostart").join(FILE)),
            services: vec![folder.path().join("systemd").join(SERVICE)],
        };
        let command = [
            "/home/a b/rustyfunplayer-detect".to_owned(),
            ARGUMENT.to_owned(),
        ];
        autostart.ensure(&command);
        let entry = fs::read_to_string(folder.path().join("autostart").join(FILE))?;
        assert!(entry.contains("Exec=\"/home/a b/rustyfunplayer-detect\" --while-ive\n"));
        autostart.remove();
        assert!(!folder.path().join("autostart").join(FILE).exists());

        // A user service runs it instead.
        fs::create_dir_all(folder.path().join("systemd"))?;
        fs::write(folder.path().join("systemd").join(SERVICE), "")?;
        autostart.ensure(&command);
        assert!(!folder.path().join("autostart").join(FILE).exists());
        Ok(())
    }

    #[test]
    fn an_entry_written_by_hand_stays() -> io::Result<()> {
        let folder = tempfile::tempdir()?;
        let entry = folder.path().join(FILE);
        fs::write(
            &entry,
            "[Desktop Entry]\nExec=rustyfunplayer-detect --notify\n",
        )?;
        Autostart {
            entry: Some(entry.clone()),
            services: Vec::new(),
        }
        .remove();
        assert!(entry.exists());
        assert_eq!(quote("50%"), "\"50%%\"");
        Ok(())
    }
}
