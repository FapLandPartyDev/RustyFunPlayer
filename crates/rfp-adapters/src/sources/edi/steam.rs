//! Read-only view of local Steam installations: libraries, installed apps,
//! non-Steam shortcuts, cached icons and Proton compatibility tools.

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

use super::vdf;

/// Steam's own game ID for a non-Steam shortcut: the shortcut app ID in the
/// high half and the shortcut type flag in the low half.
pub fn shortcut_game_id(app_id: u32) -> u64 {
    (u64::from(app_id) << 32) | 0x0200_0000
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SteamApp {
    pub app_id: u32,
    pub name: String,
    pub install_dir: PathBuf,
    pub library: PathBuf,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SteamShortcut {
    pub app_id: u32,
    pub name: String,
    pub executable: PathBuf,
    pub start_dir: Option<PathBuf>,
    pub icon: Option<PathBuf>,
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct ProtonTool {
    pub name: String,
    /// The directory holding the `proton` launcher script.
    pub directory: PathBuf,
}

impl ProtonTool {
    pub fn script(&self) -> PathBuf {
        self.directory.join("proton")
    }
}

#[derive(Clone, Debug, Default)]
pub struct Steam {
    roots: Vec<PathBuf>,
}

impl Steam {
    /// Finds native and Flatpak Steam installations of the current user.
    #[cfg(not(target_os = "macos"))]
    pub fn discover() -> Self {
        let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
            return Self::default();
        };
        let data = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .unwrap_or_else(|| home.join(".local/share"));
        let flatpak = home.join(".var/app/com.valvesoftware.Steam");
        Self::from_candidates([
            home.join(".steam/root"),
            home.join(".steam/steam"),
            data.join("Steam"),
            flatpak.join(".local/share/Steam"),
            flatpak.join("data/Steam"),
        ])
    }

    /// Finds the Steam installation of the current user, in its Application
    /// Support folder.
    #[cfg(target_os = "macos")]
    pub fn discover() -> Self {
        let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
            return Self::default();
        };
        Self::from_candidates([home.join("Library/Application Support/Steam")])
    }

    pub fn from_candidates(candidates: impl IntoIterator<Item = PathBuf>) -> Self {
        let mut seen = BTreeSet::new();
        let roots = candidates
            .into_iter()
            .filter(|root| root.join("steamapps").is_dir())
            .filter(|root| seen.insert(fs::canonicalize(root).unwrap_or_else(|_| root.clone())))
            .collect();
        Self { roots }
    }

    pub fn is_installed(&self) -> bool {
        !self.roots.is_empty()
    }

    pub fn roots(&self) -> &[PathBuf] {
        &self.roots
    }

    pub fn libraries(&self) -> Vec<PathBuf> {
        let mut seen = BTreeSet::new();
        let mut libraries = Vec::new();
        for root in &self.roots {
            let mut found = vec![root.clone()];
            if let Ok(text) = fs::read_to_string(root.join("steamapps/libraryfolders.vdf")) {
                let folders = vdf::parse_text(&text);
                if let Some(folders) = folders.map("libraryfolders") {
                    found.extend(
                        folders
                            .maps()
                            .filter_map(|(_, folder)| folder.text("path"))
                            .map(PathBuf::from),
                    );
                }
            }
            for library in found {
                let key = fs::canonicalize(&library).unwrap_or_else(|_| library.clone());
                if library.join("steamapps").is_dir() && seen.insert(key) {
                    libraries.push(library);
                }
            }
        }
        libraries
    }

    pub fn apps(&self) -> Vec<SteamApp> {
        let mut apps = Vec::new();
        for library in self.libraries() {
            let Ok(entries) = fs::read_dir(library.join("steamapps")) else {
                continue;
            };
            for entry in entries.flatten() {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if !(name.starts_with("appmanifest_") && name.ends_with(".acf")) {
                    continue;
                }
                let Ok(text) = fs::read_to_string(entry.path()) else {
                    continue;
                };
                let manifest = vdf::parse_text(&text);
                let Some(state) = manifest.map("AppState") else {
                    continue;
                };
                let (Some(app_id), Some(install_dir)) = (
                    state.integer("appid").and_then(|id| u32::try_from(id).ok()),
                    state.text("installdir"),
                ) else {
                    continue;
                };
                apps.push(SteamApp {
                    app_id,
                    name: state.text("name").unwrap_or(install_dir).to_owned(),
                    install_dir: library.join("steamapps/common").join(install_dir),
                    library: library.clone(),
                });
            }
        }
        apps
    }

    /// The installed app whose folder contains `path`.
    pub fn app_containing(&self, path: &Path) -> Option<SteamApp> {
        let path = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        self.apps().into_iter().find(|app| {
            let install = fs::canonicalize(&app.install_dir).unwrap_or(app.install_dir.clone());
            path.starts_with(install)
        })
    }

    pub fn shortcuts(&self) -> Vec<SteamShortcut> {
        let mut shortcuts = Vec::new();
        for root in &self.roots {
            let Ok(users) = fs::read_dir(root.join("userdata")) else {
                continue;
            };
            for user in users.flatten() {
                let config = user.path().join("config");
                let Ok(bytes) = fs::read(config.join("shortcuts.vdf")) else {
                    continue;
                };
                let Some(map) = vdf::parse_binary(&bytes) else {
                    continue;
                };
                let Some(entries) = map.map("shortcuts") else {
                    continue;
                };
                for (_, entry) in entries.maps() {
                    let Some(app_id) = entry.integer("appid").map(|id| id as u32) else {
                        continue;
                    };
                    let Some(executable) = entry.text("exe").map(unquote) else {
                        continue;
                    };
                    let grid_icon = ["png", "jpg"]
                        .into_iter()
                        .map(|extension| config.join(format!("grid/{app_id}_icon.{extension}")))
                        .find(|path| path.is_file());
                    shortcuts.push(SteamShortcut {
                        app_id,
                        name: entry
                            .text("appname")
                            .filter(|name| !name.is_empty())
                            .unwrap_or_default()
                            .to_owned(),
                        executable: PathBuf::from(executable),
                        start_dir: entry
                            .text("startdir")
                            .map(unquote)
                            .filter(|dir| !dir.is_empty())
                            .map(PathBuf::from),
                        icon: entry
                            .text("icon")
                            .map(unquote)
                            .filter(|icon| !icon.is_empty())
                            .map(PathBuf::from)
                            .filter(|icon| icon.is_file())
                            .or(grid_icon),
                    });
                }
            }
        }
        shortcuts
    }

    /// The non-Steam shortcut that starts a program inside `folder`.
    pub fn shortcut_inside(&self, folder: &Path) -> Option<SteamShortcut> {
        let folder = fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf());
        self.shortcuts().into_iter().find(|shortcut| {
            let executable =
                fs::canonicalize(&shortcut.executable).unwrap_or(shortcut.executable.clone());
            executable.starts_with(&folder)
        })
    }

    /// The small client icon Steam caches for an installed app.
    pub fn app_icon(&self, app_id: u32) -> Option<PathBuf> {
        self.roots.iter().find_map(|root| {
            let cache = root.join("appcache/librarycache");
            let legacy = cache.join(format!("{app_id}_icon.jpg"));
            if legacy.is_file() {
                return Some(legacy);
            }
            // Current clients keep the icon as `<hash>.jpg` directly in the
            // app's folder and artwork in hashed subfolders.
            fs::read_dir(cache.join(app_id.to_string()))
                .ok()?
                .flatten()
                .map(|entry| entry.path())
                .find(|path| {
                    path.is_file()
                        && path
                            .extension()
                            .is_some_and(|extension| extension.eq_ignore_ascii_case("jpg"))
                })
        })
    }

    pub fn proton_tools(&self) -> Vec<ProtonTool> {
        let mut folders: Vec<PathBuf> = self
            .libraries()
            .into_iter()
            .map(|library| library.join("steamapps/common"))
            .collect();
        folders.extend(
            self.roots
                .iter()
                .map(|root| root.join("compatibilitytools.d")),
        );
        folders.extend(
            [
                "/usr/share/steam/compatibilitytools.d",
                "/usr/local/share/steam/compatibilitytools.d",
            ]
            .map(PathBuf::from),
        );
        let mut seen = BTreeSet::new();
        let mut tools = Vec::new();
        for folder in folders {
            let Ok(entries) = fs::read_dir(folder) else {
                continue;
            };
            for entry in entries.flatten() {
                let directory = entry.path();
                if !directory.join("proton").is_file() {
                    continue;
                }
                let key = fs::canonicalize(&directory).unwrap_or_else(|_| directory.clone());
                if seen.insert(key) {
                    tools.push(ProtonTool {
                        name: tool_name(&directory),
                        directory,
                    });
                }
            }
        }
        tools.sort_by_key(|tool| std::cmp::Reverse(proton_rank(tool)));
        tools
    }
}

/// Prefers GE builds, then numbered official releases from newest, then
/// Experimental, which is the most likely to be installed.
fn proton_rank(tool: &ProtonTool) -> (u8, Vec<u32>) {
    let name = tool.name.to_ascii_lowercase();
    let version = name
        .split(|character: char| !character.is_ascii_digit())
        .filter_map(|part| part.parse().ok())
        .collect();
    let family = if name.contains("ge-proton") || name.contains("proton-ge") {
        3
    } else if name.contains("experimental") {
        1
    } else if name.contains("hotfix") {
        0
    } else {
        2
    };
    (family, version)
}

fn tool_name(directory: &Path) -> String {
    let fallback = || {
        directory
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    let Ok(text) = fs::read_to_string(directory.join("compatibilitytool.vdf")) else {
        return fallback();
    };
    vdf::parse_text(&text)
        .map("compatibilitytools")
        .and_then(|tools| tools.map("compat_tools"))
        .and_then(|tools| tools.maps().next().map(|(_, tool)| tool))
        .and_then(|tool| tool.text("display_name"))
        .map_or_else(fallback, str::to_owned)
}

fn unquote(text: &str) -> &str {
    let text = text.trim();
    text.strip_prefix('"')
        .and_then(|text| text.strip_suffix('"'))
        .unwrap_or(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn libraries_apps_icons_and_tools_come_from_the_steam_root()
    -> Result<(), Box<dyn std::error::Error>> {
        let home = tempfile::tempdir()?;
        let root = home.path().join("Steam");
        let other = home.path().join("Games");
        fs::create_dir_all(root.join("steamapps/common/Proton 9.0"))?;
        fs::create_dir_all(other.join("steamapps/common/Edi Game/Edi"))?;
        fs::create_dir_all(root.join("compatibilitytools.d/GE-Proton10-4"))?;
        fs::create_dir_all(root.join("appcache/librarycache/42/abc"))?;
        fs::write(root.join("appcache/librarycache/42/0123.jpg"), b"jpg")?;
        fs::write(root.join("steamapps/common/Proton 9.0/proton"), b"")?;
        fs::write(root.join("compatibilitytools.d/GE-Proton10-4/proton"), b"")?;
        fs::write(
            root.join("steamapps/libraryfolders.vdf"),
            format!(
                "\"libraryfolders\" {{ \"0\" {{ \"path\" \"{}\" }} \"1\" {{ \"path\" \"{}\" }} }}",
                root.display(),
                other.display()
            ),
        )?;
        fs::write(
            other.join("steamapps/appmanifest_42.acf"),
            "\"AppState\" { \"appid\" \"42\" \"name\" \"Edi Game\" \"installdir\" \"Edi Game\" }",
        )?;
        let steam = Steam::from_candidates([root.clone(), root.clone()]);
        assert_eq!(steam.roots().len(), 1);
        assert_eq!(steam.libraries().len(), 2);
        let app = steam.app_containing(&other.join("steamapps/common/Edi Game/Edi"));
        assert_eq!(app.as_ref().map(|app| app.app_id), Some(42));
        assert_eq!(app.map(|app| app.name), Some("Edi Game".into()));
        assert_eq!(
            steam.app_icon(42),
            Some(root.join("appcache/librarycache/42/0123.jpg"))
        );
        let tools: Vec<_> = steam
            .proton_tools()
            .into_iter()
            .map(|tool| tool.name)
            .collect();
        assert_eq!(tools, ["GE-Proton10-4", "Proton 9.0"]);
        Ok(())
    }

    #[test]
    fn shortcut_game_ids_carry_the_shortcut_flag() {
        assert_eq!(shortcut_game_id(0x8000_0001), 0x8000_0001_0200_0000);
    }
}
