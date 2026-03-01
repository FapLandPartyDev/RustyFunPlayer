//! Finds the IVE Companion's settings and moves its WebSocket port, so the
//! bridge can take the port IVE's extension connects to. The Companion reads
//! the port only when it starts, fills in the keys a file leaves out, and does
//! not write the file back on exit.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::EXTENSION_PORT;

/// The Companion's application ID, which names its folders.
pub const APP_ID: &str = "io.iveplay.companion";
/// The Companion's program, as its packages install it.
pub const PROGRAM: &str = "ive-companion";
/// The Companion's app bundles on macOS.
#[cfg(any(target_os = "macos", test))]
const APP_BUNDLES: [&str; 2] = ["IVE Companion.app", "ive-companion.app"];
const PORT_KEY: &str = "wsPort";

/// Where one build of the Companion keeps its settings, and the paths whose
/// presence shows it is installed.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Build {
    config: PathBuf,
    marks: Vec<PathBuf>,
}

/// The Companion builds of this user and the record of the ports the bridge
/// moved.
#[derive(Clone, Debug)]
pub struct Handoff {
    builds: Vec<Build>,
    record: Option<PathBuf>,
}

/// The ports the bridge moved, kept so that turning the bridge off moves
/// back only what it moved.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Moved {
    extension_port: u16,
    companion_port: u16,
    configs: Vec<PathBuf>,
}

impl Handoff {
    /// The Flatpak and the native packages (deb, rpm and AppImage) of the
    /// user running this.
    #[cfg(not(target_os = "macos"))]
    pub fn user() -> Self {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let base = |variable: &str, fallback: &str| {
            std::env::var_os(variable)
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .or_else(|| home.as_ref().map(|home| home.join(fallback)))
        };
        let path: Vec<PathBuf> = std::env::var_os("PATH")
            .map(|path| std::env::split_paths(&path).collect())
            .unwrap_or_default();
        Self::at(
            home.as_deref(),
            base("XDG_CONFIG_HOME", ".config").as_deref(),
            base("XDG_DATA_HOME", ".local/share").as_deref(),
            base("XDG_STATE_HOME", ".local/state").as_deref(),
            &path,
            Path::new("/"),
        )
    }

    /// The app of the user running this, which keeps its settings in the
    /// user's Application Support folder.
    #[cfg(target_os = "macos")]
    pub fn user() -> Self {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute());
        Self::mac_at(home.as_deref(), Path::new("/"))
    }

    #[cfg(any(target_os = "macos", test))]
    fn mac_at(home: Option<&Path>, root: &Path) -> Self {
        let Some(home) = home else {
            return Self {
                builds: Vec::new(),
                record: None,
            };
        };
        let support = home.join("Library/Application Support");
        let folder = support.join(APP_ID);
        let mut marks = vec![folder.clone()];
        for applications in [root.join("Applications"), home.join("Applications")] {
            marks.extend(APP_BUNDLES.iter().map(|bundle| applications.join(bundle)));
        }
        Self {
            builds: vec![Build {
                config: folder.join("config.json"),
                marks,
            }],
            record: Some(support.join("RustyFunPlayer").join("ive-companion.json")),
        }
    }

    #[cfg_attr(
        target_os = "macos",
        allow(dead_code, reason = "Linux layouts, kept for tests")
    )]
    fn at(
        home: Option<&Path>,
        config: Option<&Path>,
        data: Option<&Path>,
        state: Option<&Path>,
        path: &[PathBuf],
        root: &Path,
    ) -> Self {
        let mut builds = Vec::new();
        if let Some(home) = home {
            let sandbox = home.join(".var/app").join(APP_ID);
            let mut marks = vec![
                sandbox.clone(),
                root.join("var/lib/flatpak/app").join(APP_ID),
            ];
            marks.extend(data.map(|data| data.join("flatpak/app").join(APP_ID)));
            builds.push(Build {
                config: sandbox.join("config").join(APP_ID).join("config.json"),
                marks,
            });
        }
        if let Some(config) = config {
            let folder = config.join(APP_ID);
            // An AppImage leaves only its settings behind once it ran.
            let mut marks = vec![folder.clone(), root.join("usr/bin").join(PROGRAM)];
            marks.extend(path.iter().map(|folder| folder.join(PROGRAM)));
            builds.push(Build {
                config: folder.join("config.json"),
                marks,
            });
        }
        Self {
            builds,
            record: state.map(|state| state.join("rustyfunplayer").join("ive-companion.json")),
        }
    }

    /// The settings files of the installed builds.
    pub fn configs(&self) -> Vec<PathBuf> {
        self.builds
            .iter()
            .filter(|build| build.marks.iter().any(|mark| mark.exists()))
            .map(|build| build.config.clone())
            .collect()
    }

    /// Whether the Companion is installed.
    pub fn installed(&self) -> bool {
        !self.configs().is_empty()
    }

    /// Points every installed Companion at `companion_port`: those on the
    /// extension's port, IVE's default, and those the bridge moved to another
    /// port before. Tells whether a file changed.
    pub fn adopt(&self, extension_port: u16, companion_port: u16) -> bool {
        let moved = self.moved();
        let mut changed = false;
        let mut configs = Vec::new();
        for config in self.configs() {
            let earlier = moved
                .as_ref()
                .filter(|moved| moved.configs.contains(&config))
                .map(|moved| moved.companion_port);
            let from = |port: u16| port == extension_port || Some(port) == earlier;
            match set_port(&config, from, companion_port) {
                Ok(Some(_)) => {
                    changed = true;
                    configs.push(config);
                }
                // Moved before, or set to this port by hand.
                Ok(None) if port(&config) == Some(companion_port) => configs.push(config),
                Ok(None) => {}
                Err(error) => eprintln!(
                    "cannot move the IVE Companion in {}: {error}",
                    config.display()
                ),
            }
        }
        if let Some(moved) = moved {
            // Builds that are gone keep their entry, so a reinstall moves back.
            for config in moved.configs {
                if !configs.contains(&config) {
                    configs.push(config);
                }
            }
        }
        self.remember(Some(&Moved {
            extension_port,
            companion_port,
            configs,
        }));
        changed
    }

    /// Moves the Companions the bridge moved back to the extension's port.
    /// Returns the port they were on when a file changed, so a Companion
    /// running there can be restarted.
    pub fn release(&self) -> Option<u16> {
        let moved = self.moved()?;
        let mut changed = false;
        for config in &moved.configs {
            match set_port(
                config,
                |port| port == moved.companion_port,
                moved.extension_port,
            ) {
                Ok(change) => changed |= change.is_some(),
                Err(error) => eprintln!(
                    "cannot move back the IVE Companion in {}: {error}",
                    config.display()
                ),
            }
        }
        self.remember(None);
        changed.then_some(moved.companion_port)
    }

    fn moved(&self) -> Option<Moved> {
        serde_json::from_slice(&fs::read(self.record.as_ref()?).ok()?).ok()
    }

    fn remember(&self, moved: Option<&Moved>) {
        let Some(record) = &self.record else {
            return;
        };
        let saved = match moved {
            Some(moved) if !moved.configs.is_empty() => serde_json::to_vec_pretty(moved)
                .map_err(io::Error::other)
                .and_then(|bytes| write(record, &bytes)),
            _ => match fs::remove_file(record) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
                other => other,
            },
        };
        if let Err(error) = saved {
            eprintln!("cannot save {}: {error}", record.display());
        }
    }
}

/// The port a settings file names; a missing file or key means IVE's
/// default. A file that is not JSON names none.
fn port(config: &Path) -> Option<u16> {
    let settings = match fs::read(config) {
        Ok(bytes) => serde_json::from_slice::<Map<String, Value>>(&bytes).ok()?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => Map::new(),
        Err(_) => return None,
    };
    Some(
        settings
            .get(PORT_KEY)
            .and_then(Value::as_u64)
            .and_then(|port| u16::try_from(port).ok())
            .unwrap_or(EXTENSION_PORT),
    )
}

/// Sets the port of `config` to `to` when its port matches `from`, keeping
/// its other settings. Returns the port it replaced.
fn set_port(config: &Path, from: impl Fn(u16) -> bool, to: u16) -> io::Result<Option<u16>> {
    let mut settings = match fs::read(config) {
        Ok(bytes) => match serde_json::from_slice::<Map<String, Value>>(&bytes) {
            Ok(settings) => settings,
            // The Companion's own problem; leave it to the Companion.
            Err(_) => return Ok(None),
        },
        Err(error) if error.kind() == io::ErrorKind::NotFound => Map::new(),
        Err(error) => return Err(error),
    };
    let current = settings
        .get(PORT_KEY)
        .and_then(Value::as_u64)
        .and_then(|port| u16::try_from(port).ok())
        .unwrap_or(EXTENSION_PORT);
    if current == to || !from(current) {
        return Ok(None);
    }
    settings.insert(PORT_KEY.into(), to.into());
    let bytes = serde_json::to_vec_pretty(&settings).map_err(io::Error::other)?;
    write(config, &bytes)?;
    Ok(Some(current))
}

/// Writes beside and renames, so the Companion never reads half a file.
fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let partial = path.with_extension("json.rfp-partial");
    fs::write(&partial, bytes)?;
    fs::rename(&partial, path)
}

/// The relay choice made in a running app, which holds while that app runs,
/// in place of the profile's. A managed profile is not saved, and an
/// unmanaged one only when the app closes; both then decide again.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choice {
    pub pid: u32,
    pub enabled: bool,
}

impl Choice {
    /// The file in the user's runtime folder, on macOS the user's private
    /// temporary folder.
    pub fn path() -> Option<PathBuf> {
        let folder = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute());
        #[cfg(target_os = "macos")]
        let folder = folder.or_else(|| Some(crate::detector_instance::private_temp_dir()));
        folder.map(|folder| folder.join("rustyfunplayer-ive.json"))
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        write(path, &serde_json::to_vec(self).map_err(io::Error::other)?)
    }

    /// The choice of an app that still runs.
    pub fn load(path: &Path) -> Option<bool> {
        let choice: Self = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
        running(choice.pid).then_some(choice.enabled)
    }
}

/// Whether the process `pid` runs.
fn running(pid: u32) -> bool {
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        crate::sources::edi::processes::alive(pid)
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        Path::new(&format!("/proc/{pid}")).exists()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("rfp-ive-companion-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap_or_default();
        folder
    }

    fn handoff(root: &Path) -> Handoff {
        Handoff::at(
            Some(&root.join("home")),
            Some(&root.join("home/.config")),
            Some(&root.join("home/.local/share")),
            Some(&root.join("home/.local/state")),
            &[root.join("bin")],
            root,
        )
    }

    fn read(path: &Path) -> Value {
        serde_json::from_slice(&fs::read(path).unwrap_or_default()).unwrap_or_default()
    }

    #[test]
    fn only_installed_builds_count() -> io::Result<()> {
        let root = folder("installed");
        let handoff = handoff(&root);
        assert!(!handoff.installed());
        let flatpak = root.join("home/.local/share/flatpak/app").join(APP_ID);
        fs::create_dir_all(&flatpak)?;
        assert_eq!(
            handoff.configs(),
            [root.join(
                "home/.var/app/io.iveplay.companion/config/io.iveplay.companion/config.json"
            )]
        );
        fs::create_dir_all(root.join("bin"))?;
        fs::write(root.join("bin").join(PROGRAM), "")?;
        assert_eq!(handoff.configs().len(), 2);
        fs::remove_dir_all(root)
    }

    #[test]
    fn the_port_moves_and_moves_back() -> io::Result<()> {
        let root = folder("moves");
        let handoff = handoff(&root);
        let native = root.join("home/.config").join(APP_ID);
        fs::create_dir_all(&native)?;
        let config = native.join("config.json");
        fs::write(
            &config,
            r#"{"wsPort": 47269, "handyKey": "secret", "autoUpdate": true}"#,
        )?;
        // Installed but never started: no file yet.
        fs::create_dir_all(root.join("home/.var/app").join(APP_ID))?;
        let sandboxed =
            root.join("home/.var/app/io.iveplay.companion/config/io.iveplay.companion/config.json");

        assert!(handoff.adopt(47269, 47279));
        assert_eq!(read(&config)["wsPort"], 47279);
        assert_eq!(read(&config)["handyKey"], "secret");
        assert_eq!(read(&sandboxed), serde_json::json!({"wsPort": 47279}));
        assert!(!handoff.adopt(47269, 47279));

        // A new Companion port moves what the bridge moved.
        assert!(handoff.adopt(47269, 48000));
        assert_eq!(read(&config)["wsPort"], 48000);

        assert_eq!(handoff.release(), Some(48000));
        assert_eq!(read(&config)["wsPort"], 47269);
        assert_eq!(read(&sandboxed)["wsPort"], 47269);
        assert_eq!(handoff.release(), None);
        fs::remove_dir_all(root)
    }

    #[test]
    fn a_port_chosen_by_hand_stays() -> io::Result<()> {
        let root = folder("chosen");
        let handoff = handoff(&root);
        let native = root.join("home/.config").join(APP_ID);
        fs::create_dir_all(&native)?;
        let config = native.join("config.json");
        fs::write(&config, r#"{"wsPort": 50000}"#)?;
        assert!(!handoff.adopt(47269, 47279));
        assert_eq!(handoff.release(), None);
        assert_eq!(read(&config)["wsPort"], 50000);
        // Broken settings are the Companion's to report.
        fs::write(&config, "{")?;
        assert!(!handoff.adopt(47269, 47279));
        assert_eq!(fs::read_to_string(&config)?, "{");
        fs::remove_dir_all(root)
    }

    #[test]
    fn the_mac_app_keeps_its_settings_in_application_support() -> io::Result<()> {
        let root = folder("mac");
        let home = root.join("Users/me");
        let handoff = Handoff::mac_at(Some(&home), &root);
        assert!(!handoff.installed());
        fs::create_dir_all(root.join("Applications/IVE Companion.app"))?;
        assert_eq!(
            handoff.configs(),
            [home.join("Library/Application Support/io.iveplay.companion/config.json")]
        );
        assert!(Handoff::mac_at(None, &root).configs().is_empty());
        fs::remove_dir_all(root)
    }

    #[test]
    fn a_choice_holds_while_its_app_runs() -> io::Result<()> {
        let root = folder("choice");
        let path = root.join("choice.json");
        assert_eq!(Choice::load(&path), None);
        Choice {
            pid: std::process::id(),
            enabled: false,
        }
        .save(&path)?;
        assert_eq!(Choice::load(&path), Some(false));
        Choice {
            pid: u32::MAX,
            enabled: false,
        }
        .save(&path)?;
        assert_eq!(Choice::load(&path), None);
        fs::remove_dir_all(root)
    }
}
