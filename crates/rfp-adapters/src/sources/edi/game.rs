//! A game added to the EDI library, discovered from whatever the user drops:
//! its folder, executable, `Edi` folder or `EdiConfig.json`.

use std::{
    fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use super::{
    gallery::{self, CONFIG_FILE},
    icon,
    launch::{Launcher, is_windows_program},
    steam::{Steam, shortcut_game_id},
};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EdiGame {
    pub id: String,
    pub name: String,
    pub root: PathBuf,
    /// The game's `EdiConfig.json`, or its gallery folder when it has none.
    pub gallery: PathBuf,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub executable: Option<PathBuf>,
    /// The shell script selected as the launcher, absolute or relative to `root`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub script: Option<PathBuf>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub arguments: String,
    pub launcher: Launcher,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub steam_game_id: Option<u64>,
    /// A Proton build's folder; the preferred installed build when unset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proton: Option<PathBuf>,
    /// The Wine prefix for Proton and Wine launches.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prefix: Option<PathBuf>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub command: String,
    /// The device variant to play; the gallery's first when unset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
    /// An image file, or the executable whose icon resource to show.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<PathBuf>,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum DiscoverError {
    #[error("{0} does not exist")]
    Missing(PathBuf),
    #[error(
        "No EDI gallery was found in {0}. Add the game's folder, its Edi folder or EdiConfig.json"
    )]
    NoGallery(PathBuf),
}

/// Program names that ship beside games but do not start them.
const HELPERS: [&str; 11] = [
    "unitycrashhandler",
    "crashpad",
    "crashreport",
    "unins",
    "setup",
    "vc_redist",
    "vcredist",
    "dxsetup",
    "dotnet",
    "prereq",
    "notification_helper",
];

impl EdiGame {
    /// Builds a library entry from a dropped path.
    pub fn discover(dropped: &Path, steam: &Steam) -> Result<Self, DiscoverError> {
        if !dropped.exists() {
            return Err(DiscoverError::Missing(dropped.to_path_buf()));
        }
        let start = if dropped.is_file() {
            dropped.parent().unwrap_or(dropped)
        } else {
            dropped
        };
        let gallery = gallery::find_gallery(dropped)
            .ok_or_else(|| DiscoverError::NoGallery(dropped.to_path_buf()))?;
        let root = game_root(start, &gallery);
        let mut game = Self {
            root: root.clone(),
            gallery,
            ..Self::default()
        };
        if dropped.is_file() && is_program(dropped) {
            game.executable = Some(dropped.to_path_buf());
        }
        if let Some(app) = steam.app_containing(&root) {
            game.name = app.name;
            game.steam_game_id = Some(app.app_id.into());
            game.icon = steam.app_icon(app.app_id);
        } else if let Some(shortcut) = steam.shortcut_inside(&root) {
            game.name = shortcut.name;
            game.steam_game_id = Some(shortcut_game_id(shortcut.app_id));
            game.icon = shortcut.icon;
            game.executable.get_or_insert(shortcut.executable);
        }
        if game.executable.is_none() {
            game.executable = find_executable(&root);
        }
        if game.name.trim().is_empty() {
            game.name = display_name(&root);
        }
        if game.icon.is_none() {
            game.icon = icon::engine_icon(&root).or_else(|| {
                game.executable
                    .clone()
                    .filter(|executable| is_windows_program(executable))
            });
        }
        game.launcher = Launcher::Automatic;
        Ok(game)
    }

    /// The same game in the wider folder `root`, such as the one holding the
    /// running program when a helper beside the configuration ended
    /// discovery early. A name taken from the folder follows it.
    pub fn in_folder(self, root: PathBuf) -> Self {
        let name = if self.steam_game_id.is_none() && self.name == display_name(&self.root) {
            display_name(&root)
        } else {
            self.name
        };
        Self { name, root, ..self }
    }

    /// Refreshes what discovery derives, keeping the user's choices.
    pub fn rediscover(&self, steam: &Steam) -> Self {
        let Ok(found) = Self::discover(&self.root, steam) else {
            return self.clone();
        };
        Self {
            id: self.id.clone(),
            name: self.name.clone(),
            executable: self.executable.clone().or(found.executable),
            icon: self
                .icon
                .clone()
                .filter(|icon| icon.exists())
                .or(found.icon),
            steam_game_id: self.steam_game_id.or(found.steam_game_id),
            gallery: if self.gallery.exists() {
                self.gallery.clone()
            } else {
                found.gallery
            },
            ..self.clone()
        }
    }

    /// The folder holding the gallery, for display.
    pub fn gallery_folder(&self) -> &Path {
        if self.gallery.is_file() {
            self.gallery.parent().unwrap_or(&self.gallery)
        } else {
            &self.gallery
        }
    }
}

/// A lowercase ASCII ID for `name`, distinct from `taken`.
pub fn unique_id(name: &str, taken: impl Fn(&str) -> bool) -> String {
    let mut base: String = name
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    while base.contains("--") {
        base = base.replace("--", "-");
    }
    let base = base.trim_matches('-');
    let base = if base.is_empty() { "game" } else { base };
    if !taken(base) {
        return base.to_owned();
    }
    (2..)
        .map(|number| format!("{base}-{number}"))
        .find(|id| !taken(id))
        .unwrap_or_else(|| base.to_owned())
}

/// The game folder for a gallery found under `start`: the nearest folder
/// that holds a program, walking up from the gallery but not above `start`'s
/// parent.
fn game_root(start: &Path, gallery: &Path) -> PathBuf {
    let ceiling = start.parent().unwrap_or(start);
    let mut folder = gallery.parent();
    while let Some(candidate) = folder {
        if find_executable(candidate).is_some() {
            return candidate.to_path_buf();
        }
        if candidate == ceiling || !candidate.starts_with(ceiling) {
            break;
        }
        folder = candidate.parent();
    }
    // A dropped Edi or gallery folder belongs to the folder around it. A
    // folder that merely holds the configuration is the game's own unless
    // the game's program sits beside it, so sibling installations keep
    // separate folders.
    let is_edi_folder = |path: &Path| {
        path.file_name()
            .map(|name| name.to_string_lossy().to_ascii_lowercase())
            .is_some_and(|name| matches!(name.as_str(), "edi" | "gallery"))
            || (gallery::find_file(path, CONFIG_FILE).is_some()
                && path.parent().and_then(find_executable).is_some())
    };
    let mut root = start.to_path_buf();
    while is_edi_folder(&root) {
        match root.parent() {
            Some(parent) => root = parent.to_path_buf(),
            None => break,
        }
    }
    root
}

fn is_program(path: &Path) -> bool {
    if is_windows_program(path) {
        return true;
    }
    let extension = path
        .extension()
        .map(|extension| extension.to_string_lossy().to_ascii_lowercase());
    if matches!(
        extension.as_deref(),
        Some("x86_64" | "x86" | "appimage" | "sh")
    ) {
        return true;
    }
    // ELF executables without an extension.
    extension.is_none()
        && fs::File::open(path).is_ok_and(|mut file| {
            let mut magic = [0; 4];
            std::io::Read::read_exact(&mut file, &mut magic).is_ok() && magic == *b"\x7fELF"
        })
}

/// Whether `path` is a program that ships beside games without starting them,
/// such as a crash handler or Edi itself.
pub fn is_helper(path: &Path) -> bool {
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    stem == "edi" || HELPERS.iter().any(|helper| stem.contains(helper))
}

/// The program that most likely starts the game in `root`. Windows builds
/// come first, since EDI mods target them; Unity players match their data
/// folder.
pub fn find_executable(root: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(root).ok()?;
    let folder = root
        .file_name()
        .map(|name| name.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let mut best: Option<((bool, bool, bool, u64), PathBuf)> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() || !is_program(&path) {
            continue;
        }
        let stem = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if is_helper(&path) {
            continue;
        }
        let unity = root
            .join(format!(
                "{}_Data",
                path.file_stem()
                    .map(|stem| stem.to_string_lossy())
                    .unwrap_or_default()
            ))
            .is_dir();
        let size = entry.metadata().map(|metadata| metadata.len()).unwrap_or(0);
        let rank = (
            is_windows_program(&path),
            unity,
            !folder.is_empty() && (folder.contains(&stem) || stem.contains(&folder)),
            size,
        );
        if best.as_ref().is_none_or(|(known, _)| rank > *known) {
            best = Some((rank, path));
        }
    }
    best.map(|(_, path)| path)
}

fn display_name(root: &Path) -> String {
    let name = root
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Game".into());
    let spaced = name.replace(['_', '.'], " ");
    let trimmed = spaced.trim();
    if trimmed.is_empty() {
        name
    } else {
        trimmed.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, bytes)
    }

    #[test]
    fn a_dropped_edi_folder_belongs_to_a_game_whose_program_is_in_bin()
    -> Result<(), Box<dyn std::error::Error>> {
        let folder = tempfile::tempdir()?;
        let root = folder.path().join("Game");
        touch(&root.join("bin/Game.exe"), b"MZ")?;
        touch(&root.join("Edi/EdiConfig.json"), b"{}")?;
        touch(&root.join("Edi/Gallery/Definitions.csv"), b"Name\n")?;
        let game = EdiGame::discover(&root.join("Edi"), &Steam::default())?;
        assert_eq!(game.root, root);
        Ok(())
    }

    #[test]
    fn sibling_installations_with_their_own_configuration_keep_their_folders()
    -> Result<(), Box<dyn std::error::Error>> {
        let games = tempfile::tempdir()?;
        for name in ["A", "B"] {
            let root = games.path().join(name);
            touch(&root.join("bin/Game.exe"), b"MZ")?;
            touch(&root.join("EdiConfig.json"), b"{}")?;
            touch(&root.join("Gallery/Definitions.csv"), b"Name\n")?;
            let game = EdiGame::discover(&root.join("EdiConfig.json"), &Steam::default())?;
            assert_eq!(game.root, root);
        }
        Ok(())
    }

    #[test]
    fn dropped_game_folders_find_their_gallery_program_and_icon()
    -> Result<(), Box<dyn std::error::Error>> {
        let folder = tempfile::tempdir()?;
        let root = folder.path().join("Post_Nut_Calamity");
        touch(&root.join("Post Nut Calamity.exe"), b"MZ")?;
        touch(&root.join("UnityCrashHandler64.exe"), &[0; 4096])?;
        touch(
            &root.join("Post Nut Calamity_Data/Resources/UnityPlayer.png"),
            b"png",
        )?;
        touch(&root.join("Edi/Edi.exe"), b"MZ")?;
        touch(&root.join("Edi/EdiConfig.json"), b"{}")?;
        touch(&root.join("Edi/Gallery/Definitions.csv"), b"Name\n")?;

        for dropped in [
            root.clone(),
            root.join("Edi"),
            root.join("Edi/EdiConfig.json"),
            root.join("Post Nut Calamity.exe"),
        ] {
            let game = EdiGame::discover(&dropped, &Steam::default())?;
            assert_eq!(game.root, root, "{}", dropped.display());
            assert_eq!(game.gallery, root.join("Edi/EdiConfig.json"));
            assert_eq!(game.executable, Some(root.join("Post Nut Calamity.exe")));
            assert_eq!(game.name, "Post Nut Calamity");
            assert_eq!(
                game.icon,
                Some(root.join("Post Nut Calamity_Data/Resources/UnityPlayer.png"))
            );
        }
        assert_eq!(
            EdiGame::discover(folder.path().join("missing").as_path(), &Steam::default()),
            Err(DiscoverError::Missing(folder.path().join("missing")))
        );
        let empty = folder.path().join("Empty");
        fs::create_dir_all(&empty)?;
        assert_eq!(
            EdiGame::discover(&empty, &Steam::default()),
            Err(DiscoverError::NoGallery(empty))
        );
        Ok(())
    }

    #[test]
    fn games_with_cubilink_scripts_are_found_by_their_gallery()
    -> Result<(), Box<dyn std::error::Error>> {
        let folder = tempfile::tempdir()?;
        let root = folder.path().join("Kaiju");
        touch(&root.join("Kaiju.exe"), b"MZ")?;
        touch(&root.join("BepInEx/plugins/CubiLink.dll"), b"MZ")?;
        touch(&root.join("Gallery/CubiLink/Walk_1x.funscript"), b"{}")?;
        for dropped in [
            root.clone(),
            root.join("Gallery"),
            root.join("Gallery/CubiLink"),
            root.join("Gallery/CubiLink/Walk_1x.funscript"),
        ] {
            let game = EdiGame::discover(&dropped, &Steam::default())?;
            assert_eq!(game.root, root, "{}", dropped.display());
            assert_eq!(game.gallery, root.join("Gallery"));
            assert_eq!(game.executable, Some(root.join("Kaiju.exe")));
        }
        Ok(())
    }

    #[test]
    fn games_inside_steam_libraries_launch_through_steam() -> Result<(), Box<dyn std::error::Error>>
    {
        let folder = tempfile::tempdir()?;
        let steam_root = folder.path().join("Steam");
        let root = steam_root.join("steamapps/common/Castle");
        touch(&root.join("Castle.exe"), b"MZ")?;
        touch(&root.join("Gallery/Definitions.csv"), b"Name\n")?;
        touch(
            &steam_root.join("steamapps/appmanifest_77.acf"),
            b"\"AppState\" { \"appid\" \"77\" \"name\" \"Castle of Temptation\" \"installdir\" \"Castle\" }",
        )?;
        let steam = Steam::from_candidates([steam_root]);
        let game = EdiGame::discover(&root, &steam)?;
        assert_eq!(game.steam_game_id, Some(77));
        assert_eq!(game.name, "Castle of Temptation");
        assert_eq!(game.gallery, root.join("Gallery"));
        Ok(())
    }

    #[test]
    fn ids_are_readable_and_unique() {
        assert_eq!(
            unique_id("Post Nut Calamity!", |_| false),
            "post-nut-calamity"
        );
        assert_eq!(unique_id("Game", |id| id == "game"), "game-2");
        assert_eq!(unique_id("???", |_| false), "game");
    }
}
