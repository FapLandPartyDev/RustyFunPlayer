//! Starting the desktop apps that media sources connect to: finding where an
//! app is installed the usual ways, and running a command line for it
//! detached from the player.

use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// The program `name` on `PATH`.
pub fn program_in_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|directory| directory.join(name))
        .find(|candidate| executable(candidate))
}

/// Whether the Flatpak app `id` is installed for this user or system-wide.
pub fn flatpak_installed(id: &str) -> bool {
    data_home()
        .into_iter()
        .map(|data| data.join("flatpak"))
        .chain([PathBuf::from("/var/lib/flatpak")])
        .any(|installation| installation.join("app").join(id).is_dir())
}

/// The newest AppImage whose file name starts with one of `prefixes`, in
/// the folders AppImages are usually kept in.
pub fn find_appimage(prefixes: &[&str]) -> Option<PathBuf> {
    let home = home()?;
    let folders = ["Applications", "AppImages", ".local/bin", "Downloads"];
    find_appimage_in(folders.iter().map(|folder| home.join(folder)), prefixes)
}

fn find_appimage_in(
    folders: impl IntoIterator<Item = PathBuf>,
    prefixes: &[&str],
) -> Option<PathBuf> {
    let lower: Vec<String> = prefixes
        .iter()
        .map(|prefix| prefix.to_lowercase())
        .collect();
    folders
        .into_iter()
        .filter_map(|folder| std::fs::read_dir(folder).ok())
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            let matches = name.ends_with(".appimage")
                && lower.iter().any(|prefix| name.starts_with(prefix.as_str()));
            let path = entry.path();
            (matches && executable(&path)).then(|| {
                let modified = entry.metadata().and_then(|meta| meta.modified()).ok();
                (modified, path)
            })
        })
        .max_by_key(|(modified, _)| *modified)
        .map(|(_, path)| path)
}

/// The first installed app bundle named one of `names`, such as `VLC` for
/// `VLC.app`, in the system's or the user's Applications folder.
#[cfg(target_os = "macos")]
pub fn app_bundle(names: &[&str]) -> Option<PathBuf> {
    let folders = [
        Some(PathBuf::from("/Applications")),
        home().map(|home| home.join("Applications")),
    ];
    app_bundle_in(folders.into_iter().flatten(), names)
}

#[cfg(any(target_os = "macos", test))]
fn app_bundle_in(folders: impl IntoIterator<Item = PathBuf>, names: &[&str]) -> Option<PathBuf> {
    let folders: Vec<PathBuf> = folders.into_iter().collect();
    names.iter().find_map(|name| {
        folders
            .iter()
            .map(|folder| folder.join(format!("{name}.app")))
            .find(|bundle| bundle.join("Contents").is_dir())
    })
}

/// The shell command that opens the app bundle at `bundle` through Launch
/// Services, with `arguments` already quoted for the shell.
pub fn open_bundle_command(bundle: &Path, arguments: &str) -> String {
    let open = format!("open -a {}", shell_word(&bundle.to_string_lossy()));
    if arguments.trim().is_empty() {
        open
    } else {
        format!("{open} --args {arguments}")
    }
}

/// The command line of the installed desktop entry named `name`, with its
/// field codes removed. An app integrated into the desktop, such as an
/// AppImage added to the menu, starts the way its menu entry does.
pub fn desktop_command(name: &str) -> Option<String> {
    let mut folders: Vec<PathBuf> = data_home().into_iter().collect();
    let dirs = std::env::var_os("XDG_DATA_DIRS")
        .filter(|dirs| !dirs.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    folders.extend(std::env::split_paths(&dirs));
    folders
        .into_iter()
        .map(|folder| folder.join("applications"))
        .filter_map(|folder| std::fs::read_dir(folder).ok())
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension() == Some(OsStr::new("desktop")))
        .filter_map(|path| std::fs::read_to_string(path).ok())
        .find_map(|entry| entry_command(&entry, name))
}

/// The `Exec` line of a desktop entry named `name`, without field codes.
fn entry_command(entry: &str, name: &str) -> Option<String> {
    let mut in_entry = false;
    let (mut named, mut exec, mut hidden) = (false, None, false);
    for line in entry.lines().map(str::trim) {
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        match line
            .split_once('=')
            .map(|(key, value)| (key.trim(), value.trim()))
        {
            Some(("Name", value)) => named = value.eq_ignore_ascii_case(name),
            Some(("Exec", value)) => exec = Some(value.to_owned()),
            Some(("Hidden" | "NoDisplay", value)) => hidden |= value == "true",
            _ => {}
        }
    }
    let exec = exec.filter(|_| named && !hidden)?;
    let mut command = String::new();
    let mut characters = exec.chars();
    while let Some(character) = characters.next() {
        if character != '%' {
            command.push(character);
            continue;
        }
        // %f %F %u %U %i %c %k and the deprecated codes name files, icons
        // and the entry; a launch without files drops them.
        if characters.next() == Some('%') {
            command.push('%');
        }
    }
    let command = command.split_whitespace().collect::<Vec<_>>().join(" ");
    (!command.is_empty()).then_some(command)
}

/// `text` as one POSIX shell word.
pub fn shell_word(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// `template` with each `%name%` of `values` replaced by its value as one
/// shell word. Other text, including unknown placeholders, stays.
pub fn expand(template: &str, values: &[(&str, &str)]) -> String {
    values
        .iter()
        .fold(template.to_owned(), |command, (name, value)| {
            command.replace(&format!("%{name}%"), &shell_word(value))
        })
}

/// Runs `command` through the shell in its own process group, so the app
/// outlives the player and does not receive its terminal's signals.
pub fn spawn(command: &str) -> std::io::Result<()> {
    #[cfg(unix)]
    let mut process = {
        let mut process = Command::new("/bin/sh");
        process.arg("-c").arg(command);
        std::os::unix::process::CommandExt::process_group(&mut process, 0);
        process
    };
    #[cfg(windows)]
    let mut process = {
        let mut process = Command::new("cmd");
        process.arg("/C").arg(command);
        process
    };
    let mut child = process
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    // Reap the shell when it exits so it does not linger as a zombie.
    std::thread::Builder::new()
        .name("app-launch".into())
        .spawn(move || {
            let _ = child.wait();
        })?;
    Ok(())
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|home| home.is_absolute())
}

fn data_home() -> Option<PathBuf> {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|data| data.is_absolute())
        .or_else(|| home().map(|home| home.join(".local/share")))
}

#[cfg(unix)]
fn executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn executable(path: &Path) -> bool {
    path.is_file()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_bundles_are_found_by_name_and_opened_with_their_arguments() -> std::io::Result<()> {
        let folder = tempfile::tempdir()?;
        std::fs::create_dir_all(folder.path().join("VLC.app/Contents"))?;
        let found = app_bundle_in([folder.path().to_path_buf()], &["Missing", "VLC"]);
        assert_eq!(found, Some(folder.path().join("VLC.app")));
        assert_eq!(
            app_bundle_in([folder.path().to_path_buf()], &["Other"]),
            None
        );
        assert_eq!(
            open_bundle_command(Path::new("/Applications/VLC.app"), "--extraintf=http"),
            "open -a '/Applications/VLC.app' --args --extraintf=http"
        );
        assert_eq!(
            open_bundle_command(Path::new("/Applications/VLC.app"), ""),
            "open -a '/Applications/VLC.app'"
        );
        Ok(())
    }

    #[test]
    fn desktop_entries_drop_field_codes_and_match_their_name() {
        let entry = "[Desktop Entry]\nName=OpenFunscripter\nExec=\"/opt/OFS/OFS.AppImage\" --x %U %%\n\n[Desktop Action New]\nName=Other\nExec=other\n";
        assert_eq!(
            entry_command(entry, "openfunscripter").as_deref(),
            Some("\"/opt/OFS/OFS.AppImage\" --x %")
        );
        assert_eq!(entry_command(entry, "Other"), None);
        let hidden = "[Desktop Entry]\nName=VLC\nExec=vlc\nNoDisplay=true\n";
        assert_eq!(entry_command(hidden, "VLC"), None);
    }

    #[cfg(unix)]
    #[test]
    fn placeholders_become_single_shell_words() -> std::io::Result<()> {
        let command = expand(
            "printf '%%s|' --port=%port% %password% %unknown%",
            &[("port", "8080"), ("password", "it's $HOME `id`")],
        );
        assert_eq!(
            command,
            "printf '%%s|' --port='8080' 'it'\\''s $HOME `id`' %unknown%"
        );
        let output = Command::new("/bin/sh")
            .args(["-c", &command.replace("%%", "%")])
            .output()?;
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "--port=8080|it's $HOME `id`|%unknown%|"
        );
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn the_newest_matching_appimage_wins() -> Result<(), Box<dyn std::error::Error>> {
        use std::os::unix::fs::PermissionsExt;
        let folder = tempfile::tempdir()?;
        let make = |name: &str| -> std::io::Result<PathBuf> {
            let path = folder.path().join(name);
            std::fs::write(&path, "")?;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))?;
            Ok(path)
        };
        make("Fap Land-1.0.0.AppImage")?;
        std::thread::sleep(std::time::Duration::from_millis(20));
        let newer = make("Fap Land-1.1.0.AppImage")?;
        make("Other-2.0.AppImage")?;
        std::fs::write(folder.path().join("Fap Land-9.AppImage"), "")?;
        let found = find_appimage_in([folder.path().to_path_buf()], &["fap land"]);
        assert_eq!(found, Some(newer));
        Ok(())
    }
}
