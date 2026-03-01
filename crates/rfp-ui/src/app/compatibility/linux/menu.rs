//! The application menu entry of an AppImage, which only the user can add:
//! an AppImage brings no files outside its own.

use std::{
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
};

use super::super::{Action, Check, State, Step};
use crate::{APP_ID, i18n::tr};

const DESKTOP: &str =
    include_str!("../../../../../../assets/io.github.faplandpartydev.RustyFunPlayer.desktop");
const ICON: &str = include_str!("../../../../../../assets/icon.svg");
const SYMBOLIC_ICON: &str = include_str!("../../../../../../assets/icon-symbolic.svg");

/// Where desktop entries and icons are read from and written to.
pub(super) struct DataDirs {
    /// The user's own folder, which the entry is added to.
    pub home: Option<PathBuf>,
    /// The system's folders, searched after `home`.
    pub system: Vec<PathBuf>,
}

impl DataDirs {
    pub(super) fn current() -> Self {
        let absolute = |path: PathBuf| path.is_absolute().then_some(path);
        let home = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .and_then(absolute)
            .or_else(|| {
                std::env::var_os("HOME")
                    .map(PathBuf::from)
                    .and_then(absolute)
                    .map(|home| home.join(".local/share"))
            });
        let dirs = std::env::var_os("XDG_DATA_DIRS")
            .filter(|dirs| !dirs.is_empty())
            .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
        Self {
            home,
            system: std::env::split_paths(&dirs).filter_map(absolute).collect(),
        }
    }

    fn all(&self) -> impl Iterator<Item = &PathBuf> {
        self.home.iter().chain(&self.system)
    }
}

/// The running AppImage, as its runtime reports it.
pub(super) fn running_appimage() -> Option<PathBuf> {
    std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

/// Whether the menu lists RustyFunPlayer. `None` when it does not run as an
/// AppImage, since packages install their own entry.
pub(super) fn menu_check(appimage: Option<&Path>, dirs: &DataDirs) -> Option<Check> {
    let appimage = appimage?;
    let tr = tr();
    let title = tr.msg_compat_menu_title();
    let mut stale = false;
    for entry in entries(dirs) {
        match Entry::read(&entry, appimage) {
            Some(Entry::Listed) => {
                return Some(Check::new(title, tr.msg_compat_menu_ready(), State::Ready));
            }
            Some(Entry::Moved) => stale = true,
            None => {}
        }
    }
    let detail = if stale {
        tr.msg_compat_menu_moved()
    } else {
        tr.msg_compat_menu_missing()
    };
    let mut check = Check::new(title, detail, State::Limited)
        .status(tr.msg_compat_status_not_in_menu())
        .impact(tr.msg_compat_menu_impact());
    if dirs.home.is_some() {
        check = check.steps([Step::Text(tr.msg_compat_menu_step())]);
        check.action = Some(Action::AddMenuEntry(appimage.to_path_buf()));
    }
    Some(check)
}

fn entries(dirs: &DataDirs) -> impl Iterator<Item = PathBuf> + '_ {
    dirs.all()
        .filter_map(|dir| fs::read_dir(dir.join("applications")).ok())
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension() == Some(OsStr::new("desktop")))
}

#[derive(Debug, Eq, PartialEq)]
enum Entry {
    /// The menu shows it.
    Listed,
    /// It starts an AppImage that is gone, so the menu hides it.
    Moved,
}

impl Entry {
    /// What the desktop entry at `path` is to RustyFunPlayer, or `None` when
    /// it belongs to another app or the menu never shows it.
    fn read(path: &Path, appimage: &Path) -> Option<Self> {
        let text = fs::read_to_string(path).ok()?;
        let named = path.file_stem() == Some(OsStr::new(APP_ID));
        let appimage = appimage.to_string_lossy();
        let (mut ours, mut try_exec, mut hidden) = (named, None, false);
        let mut in_entry = false;
        for line in text.lines().map(str::trim) {
            if line.starts_with('[') {
                in_entry = line == "[Desktop Entry]";
                continue;
            }
            let Some((key, value)) = line.split_once('=').filter(|_| in_entry) else {
                continue;
            };
            let value = value.trim();
            match key.trim() {
                "StartupWMClass" => ours |= value == APP_ID,
                // Integration tools name the entry after a hash, but start
                // this AppImage.
                "Exec" => ours |= unescape(value).contains(appimage.as_ref()),
                "TryExec" => try_exec = Some(unescape(value)),
                "Hidden" | "NoDisplay" => hidden |= value == "true",
                _ => {}
            }
        }
        if !ours || hidden {
            return None;
        }
        // The menu hides an entry whose TryExec program is missing.
        match try_exec {
            Some(program) if Path::new(&program).is_absolute() && !Path::new(&program).exists() => {
                Some(Self::Moved)
            }
            _ => Some(Self::Listed),
        }
    }
}

/// A desktop entry string value with its escapes resolved.
fn unescape(value: &str) -> String {
    let mut text = String::with_capacity(value.len());
    let mut characters = value.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            text.push(character);
            continue;
        }
        match characters.next() {
            Some('s') => text.push(' '),
            Some('n') => text.push('\n'),
            Some('t') => text.push('\t'),
            Some('r') => text.push('\r'),
            Some(other) => text.push(other),
            None => text.push('\\'),
        }
    }
    text
}

/// `text` as a desktop entry string value.
fn escape(text: &str) -> String {
    text.replace('\\', "\\\\")
}

/// `path` as the program of an `Exec` key, before string escaping.
fn exec_argument(path: &str) -> String {
    let mut argument = String::from("\"");
    for character in path.chars() {
        match character {
            '"' | '`' | '$' | '\\' => {
                argument.push('\\');
                argument.push(character);
            }
            '%' => argument.push_str("%%"),
            _ => argument.push(character),
        }
    }
    argument.push('"');
    argument
}

/// The shipped desktop entry, starting `appimage` instead of the packaged
/// program.
fn desktop_entry(appimage: &Path) -> io::Result<String> {
    let path = appimage
        .to_str()
        .filter(|path| !path.contains(['\n', '\r']))
        .ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, tr().msg_compat_menu_bad_path())
        })?;
    let mut text = String::with_capacity(DESKTOP.len() + 2 * path.len());
    for line in DESKTOP.lines() {
        if line.starts_with("Exec=") {
            text.push_str(&format!("TryExec={}\n", escape(path)));
            text.push_str(&format!("Exec={}\n", escape(&exec_argument(path))));
        } else if !line.starts_with("TryExec=") {
            text.push_str(line);
            text.push('\n');
        }
    }
    Ok(text)
}

/// Writes `contents` to `path` whole, so the menu never reads half a file.
fn write(path: &Path, contents: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut partial = path.as_os_str().to_owned();
    partial.push(".partial");
    fs::write(&partial, contents)?;
    fs::rename(&partial, path)
}

/// Adds the menu entry and icons for `appimage` to the user's data folder,
/// replacing an entry that started a moved AppImage. Returns the entry.
pub(in crate::app) fn add_menu_entry(appimage: &Path) -> io::Result<PathBuf> {
    let home = DataDirs::current().home.ok_or_else(|| {
        io::Error::new(io::ErrorKind::NotFound, tr().msg_compat_menu_no_data_home())
    })?;
    add_menu_entry_in(&home, appimage)
}

fn add_menu_entry_in(home: &Path, appimage: &Path) -> io::Result<PathBuf> {
    let entry = desktop_entry(appimage)?;
    let icons = home.join("icons/hicolor/scalable/apps");
    write(&icons.join(format!("{APP_ID}.svg")), ICON)?;
    write(&icons.join(format!("{APP_ID}-symbolic.svg")), SYMBOLIC_ICON)?;
    let path = home.join("applications").join(format!("{APP_ID}.desktop"));
    write(&path, &entry)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    type Outcome = Result<(), Box<dyn std::error::Error>>;

    fn dirs(home: &Path) -> DataDirs {
        DataDirs {
            home: Some(home.to_path_buf()),
            system: Vec::new(),
        }
    }

    fn appimage(folder: &Path, name: &str) -> io::Result<PathBuf> {
        let path = folder.join(name);
        fs::write(&path, "")?;
        Ok(path)
    }

    fn check(app: &Path, home: &Path) -> Result<Check, &'static str> {
        menu_check(Some(app), &dirs(home)).ok_or("no menu check")
    }

    #[test]
    fn no_check_outside_an_appimage() -> Outcome {
        let home = tempfile::tempdir()?;
        assert!(menu_check(None, &dirs(home.path())).is_none());
        Ok(())
    }

    #[test]
    fn missing_entry_offers_to_add_one_that_then_counts() -> Outcome {
        let home = tempfile::tempdir()?;
        let app = appimage(home.path(), "Rusty $Fun \"Player\" 100%.AppImage")?;
        let missing = check(&app, home.path())?;
        assert_eq!(missing.state, State::Limited);
        assert_eq!(missing.action, Some(Action::AddMenuEntry(app.clone())));

        let path = add_menu_entry_in(home.path(), &app)?;
        let entry = fs::read_to_string(&path)?;
        let folder = home.path().display();
        assert!(entry.contains(&format!(
            "Exec=\"{folder}/Rusty \\\\$Fun \\\\\"Player\\\\\" 100%%.AppImage\"\n"
        )));
        assert!(entry.contains(&format!(
            "TryExec={folder}/Rusty $Fun \"Player\" 100%.AppImage\n"
        )));
        assert!(entry.contains(&format!("Icon={APP_ID}\n")));
        assert!(!entry.contains("Exec=rustyfunplayer"));
        assert!(
            home.path()
                .join(format!("icons/hicolor/scalable/apps/{APP_ID}.svg"))
                .is_file()
        );

        let added = check(&app, home.path())?;
        assert_eq!(added.state, State::Ready);
        assert_eq!(added.action, None);
        Ok(())
    }

    #[test]
    fn entry_of_a_moved_appimage_is_replaced() -> Outcome {
        let home = tempfile::tempdir()?;
        let old = appimage(home.path(), "old.AppImage")?;
        add_menu_entry_in(home.path(), &old)?;
        fs::remove_file(&old)?;
        let app = appimage(home.path(), "new.AppImage")?;
        let moved = check(&app, home.path())?;
        assert_eq!(moved.state, State::Limited);
        assert_eq!(moved.detail, tr().msg_compat_menu_moved());

        add_menu_entry_in(home.path(), &app)?;
        assert_eq!(check(&app, home.path())?.state, State::Ready);
        Ok(())
    }

    #[test]
    fn entries_of_integration_tools_count() -> Outcome {
        let home = tempfile::tempdir()?;
        let app = appimage(home.path(), "RustyFunPlayer.AppImage")?;
        let applications = home.path().join("applications");
        fs::create_dir_all(&applications)?;
        fs::write(
            applications.join("other.desktop"),
            "[Desktop Entry]\nName=Other\nExec=other\n",
        )?;
        assert_eq!(check(&app, home.path())?.state, State::Limited);

        fs::write(
            applications.join("appimagekit_0123-RustyFunPlayer.desktop"),
            format!(
                "[Desktop Entry]\nName=RustyFunPlayer\nExec={} %U\n",
                app.display()
            ),
        )?;
        assert_eq!(check(&app, home.path())?.state, State::Ready);
        Ok(())
    }

    #[test]
    fn hidden_entries_do_not_count() -> Outcome {
        let home = tempfile::tempdir()?;
        let app = appimage(home.path(), "RustyFunPlayer.AppImage")?;
        let applications = home.path().join("applications");
        fs::create_dir_all(&applications)?;
        fs::write(
            applications.join(format!("{APP_ID}.desktop")),
            "[Desktop Entry]\nName=RustyFunPlayer\nExec=x\nHidden=true\n",
        )?;
        assert_eq!(check(&app, home.path())?.state, State::Limited);
        Ok(())
    }

    #[test]
    fn unescape_resolves_desktop_escapes() {
        assert_eq!(unescape(r"a\sb\\c\n"), "a b\\c\n");
        assert_eq!(unescape(&escape(r"a\b")), r"a\b");
    }
}
