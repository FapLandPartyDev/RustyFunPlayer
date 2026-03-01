//! Settings profiles, independent of the application installation.

pub mod credentials;

use serde::{Serialize, de::DeserializeOwned};
use std::{
    env,
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
};

#[derive(Clone, Debug)]
pub struct SettingsFile {
    path: PathBuf,
}

impl SettingsFile {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    /// Portable mode is explicit and uses the executable directory. Normal
    /// installations always store settings under the platform's user directory.
    pub fn discover(portable: bool) -> io::Result<Self> {
        let root = if portable {
            env::current_exe()?
                .parent()
                .ok_or_else(|| io::Error::other("executable has no parent"))?
                .to_owned()
        } else {
            #[cfg(all(unix, not(target_os = "macos")))]
            adopt_legacy_directories();
            configuration_directory()?
        };
        Ok(Self::new(root.join("settings.json")))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn directory(&self) -> &Path {
        self.path
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or(Path::new("."))
    }

    /// A stable sibling lock survives atomic replacement of the JSON file.
    /// Closing its handle releases it even if the process fails during a write.
    pub fn exclusive_lock(&self) -> io::Result<fs::File> {
        fs::create_dir_all(self.directory())?;
        let mut options = OpenOptions::new();
        options.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let lock = options.open(self.path.with_extension("lock"))?;
        lock.lock()?;
        Ok(lock)
    }

    pub fn read_bytes(&self) -> io::Result<Option<Vec<u8>>> {
        match fs::read(&self.path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    pub fn load<T: DeserializeOwned>(&self) -> io::Result<Option<T>> {
        self.read_bytes()?
            .map(|bytes| {
                serde_json::from_slice(&bytes)
                    .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
            })
            .transpose()
    }

    /// Read the first declarative profile in the Linux XDG search order.
    /// This profile is separate from the writable settings file.
    pub fn load_managed<T: DeserializeOwned>(&self) -> io::Result<Option<(PathBuf, T)>> {
        #[cfg(target_os = "linux")]
        {
            let config_dirs = env::var_os("XDG_CONFIG_DIRS");
            self.load_managed_from(config_dirs.as_deref())
        }
        // Home Manager writes the user's managed profile beside the
        // settings; an administrator's applies to everyone.
        #[cfg(target_os = "macos")]
        {
            self.load_managed_from(Some(std::ffi::OsStr::new("/Library/Application Support")))
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        Ok(None)
    }

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    fn load_managed_from<T: DeserializeOwned>(
        &self,
        config_dirs: Option<&std::ffi::OsStr>,
    ) -> io::Result<Option<(PathBuf, T)>> {
        const RELATIVE_PATH: &str = "rustyfunplayer/managed-settings.json";
        let config_dirs = config_dirs
            .filter(|dirs| !dirs.is_empty())
            .unwrap_or_else(|| std::ffi::OsStr::new("/etc/xdg"));
        let system_profiles = env::split_paths(config_dirs)
            .filter(|directory| directory.is_absolute())
            .map(|directory| directory.join(RELATIVE_PATH));
        let user_profile = self.directory().join("managed-settings.json");
        for path in std::iter::once(user_profile).chain(system_profiles) {
            let file = Self::new(path);
            match file.load() {
                Ok(Some(profile)) => return Ok(Some((file.path, profile))),
                Ok(None) => {}
                // A directory this user cannot enter holds no profile for
                // them, such as root's ~/.nix-profile left in XDG_CONFIG_DIRS
                // by runuser. A profile they can see but not read still fails.
                Err(error)
                    if error.kind() == io::ErrorKind::PermissionDenied
                        && fs::metadata(&file.path).is_err() => {}
                Err(error) => {
                    return Err(io::Error::new(
                        error.kind(),
                        format!("{}: {error}", file.path.display()),
                    ));
                }
            }
        }
        Ok(None)
    }

    pub fn save<T: Serialize>(&self, settings: &T) -> io::Result<()> {
        // Finish serialization before touching the old valid configuration.
        let mut bytes = serde_json::to_vec_pretty(settings).map_err(io::Error::other)?;
        bytes.push(b'\n');
        self.save_bytes(&bytes)
    }

    pub fn save_bytes(&self, bytes: &[u8]) -> io::Result<()> {
        let parent = self.directory();
        fs::create_dir_all(parent)?;
        let mut random = [0; 16];
        getrandom::fill(&mut random).map_err(|error| io::Error::other(error.to_string()))?;
        let temporary = parent.join(format!(
            ".rfp-settings-{:032x}.tmp",
            u128::from_ne_bytes(random)
        ));
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let result = (|| {
            let mut file = options.open(&temporary)?;
            file.write_all(bytes)?;
            file.sync_all()?;
            drop(file);
            fs::rename(&temporary, &self.path)?;
            #[cfg(unix)]
            fs::File::open(parent)?.sync_all()?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        result
    }
}

fn required_directory(name: &str) -> io::Result<PathBuf> {
    env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!("{name} must name an absolute user directory"),
            )
        })
}

fn configuration_directory() -> io::Result<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        Ok(required_directory("APPDATA")?.join("RustyFunPlayer"))
    }
    #[cfg(target_os = "macos")]
    {
        Ok(required_directory("HOME")?.join("Library/Application Support/RustyFunPlayer"))
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let base = match env::var_os("XDG_CONFIG_HOME").map(PathBuf::from) {
            Some(path) if path.is_absolute() => path,
            _ => required_directory("HOME")?.join(".config"),
        };
        Ok(base.join("rustyfunplayer"))
    }
}

/// The XDG directories that the application used before it was renamed from
/// MultiFunPlayer to RustyFunPlayer.
#[cfg(all(unix, not(target_os = "macos")))]
const LEGACY_DIRECTORIES: [(&str, &str); 4] = [
    ("XDG_CONFIG_HOME", ".config"),
    ("XDG_STATE_HOME", ".local/state"),
    ("XDG_DATA_HOME", ".local/share"),
    ("XDG_CACHE_HOME", ".cache"),
];

/// Moves settings, logs and data from the former `multifunplayer`
/// directories, so the rename keeps the user's profile.
#[cfg(all(unix, not(target_os = "macos")))]
fn adopt_legacy_directories() {
    for (variable, fallback) in LEGACY_DIRECTORIES {
        let base = match env::var_os(variable).map(PathBuf::from) {
            Some(path) if path.is_absolute() => path,
            _ => match required_directory("HOME") {
                Ok(home) => home.join(fallback),
                Err(_) => continue,
            },
        };
        let legacy = base.join("multifunplayer");
        if let Err(error) = adopt_legacy_directory(&legacy, &base.join("rustyfunplayer")) {
            eprintln!("Cannot move {}: {error}", legacy.display());
        }
    }
}

/// Moves the legacy directory, or each of its entries that the current
/// directory lacks. Home Manager or NixOS may already have created the
/// current directory for its managed profile.
#[cfg(all(unix, not(target_os = "macos")))]
fn adopt_legacy_directory(legacy: &Path, current: &Path) -> io::Result<()> {
    if !fs::symlink_metadata(legacy).is_ok_and(|metadata| metadata.is_dir()) {
        return Ok(());
    }
    if fs::symlink_metadata(current).is_err() {
        return fs::rename(legacy, current);
    }
    for entry in fs::read_dir(legacy)? {
        let entry = entry?;
        let target = current.join(entry.file_name());
        if fs::symlink_metadata(&target).is_err() {
            fs::rename(entry.path(), target)?;
        }
    }
    // Entries that the current directory already has stay behind.
    let _ = fs::remove_dir(legacy);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn legacy_directories_move_without_replacing_current_entries() -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        let legacy = directory.path().join("multifunplayer");
        let current = directory.path().join("rustyfunplayer");
        fs::create_dir_all(legacy.join("Plugins"))?;
        fs::write(legacy.join("settings.json"), "old")?;
        adopt_legacy_directory(&legacy, &current)?;
        assert!(!legacy.exists());
        assert_eq!(fs::read_to_string(current.join("settings.json"))?, "old");

        fs::create_dir_all(&legacy)?;
        fs::write(legacy.join("settings.json"), "older")?;
        fs::write(legacy.join("managed-settings.json"), "{}")?;
        adopt_legacy_directory(&legacy, &current)?;
        assert_eq!(fs::read_to_string(current.join("settings.json"))?, "old");
        assert_eq!(
            fs::read_to_string(current.join("managed-settings.json"))?,
            "{}"
        );
        assert_eq!(fs::read_to_string(legacy.join("settings.json"))?, "older");
        assert!(current.join("Plugins").is_dir());
        Ok(())
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn managed_settings_use_xdg_order_and_surface_errors_from_the_selected_profile()
    -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        let local = SettingsFile::new(directory.path().join("user/settings.json"));
        let user_profile = local.path().with_file_name("managed-settings.json");
        let first = directory.path().join("first");
        let second = directory.path().join("second");
        let profiles =
            env::join_paths([Path::new("relative"), &first, &second]).map_err(io::Error::other)?;
        let first_profile = first.join("rustyfunplayer/managed-settings.json");
        let second_profile = second.join("rustyfunplayer/managed-settings.json");
        let load = || local.load_managed_from::<Vec<u32>>(Some(&profiles));

        local.save(&[0])?;
        assert_eq!(load()?, None);
        SettingsFile::new(second_profile.clone()).save(&[2])?;
        assert_eq!(load()?, Some((second_profile, vec![2])));
        SettingsFile::new(first_profile.clone()).save(&[1])?;
        assert_eq!(load()?, Some((first_profile, vec![1])));
        SettingsFile::new(user_profile.clone()).save(&[3])?;
        assert_eq!(load()?, Some((user_profile.clone(), vec![3])));
        fs::write(&user_profile, b"broken settings")?;
        let error = load()
            .err()
            .ok_or_else(|| io::Error::other("expected invalid profile"))?;
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert!(
            error
                .to_string()
                .contains(&user_profile.display().to_string())
        );
        assert_eq!(local.load::<Vec<u32>>()?, Some(vec![0]));
        Ok(())
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn managed_settings_skip_closed_directories_but_not_unreadable_profiles() -> io::Result<()> {
        use std::os::unix::fs::PermissionsExt;

        let directory = tempfile::tempdir()?;
        let local = SettingsFile::new(directory.path().join("user/settings.json"));
        let closed = directory.path().join("closed");
        let open = directory.path().join("open");
        let open_profile = open.join("rustyfunplayer/managed-settings.json");
        SettingsFile::new(closed.join("rustyfunplayer/managed-settings.json")).save(&[1])?;
        SettingsFile::new(open_profile.clone()).save(&[2])?;
        let profiles = env::join_paths([&closed, &open]).map_err(io::Error::other)?;
        let load = || local.load_managed_from::<Vec<u32>>(Some(&profiles));

        // Root may enter any directory and read any file.
        let root = rustix::process::geteuid().is_root();
        fs::set_permissions(&closed, fs::Permissions::from_mode(0o000))?;
        let skipped = load();
        fs::set_permissions(&closed, fs::Permissions::from_mode(0o755))?;
        if !root {
            assert_eq!(skipped?, Some((open_profile.clone(), vec![2])));
        }

        let readable = closed.join("rustyfunplayer/managed-settings.json");
        fs::set_permissions(&readable, fs::Permissions::from_mode(0o000))?;
        let refused = load();
        fs::set_permissions(&readable, fs::Permissions::from_mode(0o644))?;
        if !root {
            let error = refused
                .err()
                .ok_or_else(|| io::Error::other("expected an unreadable profile"))?;
            assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
        }
        Ok(())
    }

    #[test]
    fn settings_replace_atomically_and_invalid_input_remains_visible() -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        let store = SettingsFile::new(directory.path().join("config/settings.json"));
        assert_eq!(store.load::<Vec<String>>()?, None);
        let first = vec!["/dev/serial/by-id/example".to_owned()];
        store.save(&first)?;
        assert_eq!(store.load()?, Some(first));
        store.save(&vec!["COM3".to_owned()])?;
        assert_eq!(store.load::<Vec<String>>()?, Some(vec!["COM3".into()]));
        fs::write(store.path(), b"broken settings")?;
        assert_eq!(
            store.load::<Vec<String>>().err().map(|e| e.kind()),
            Some(io::ErrorKind::InvalidData)
        );
        assert_eq!(fs::read(store.path())?, b"broken settings");
        assert_eq!(
            fs::read_dir(
                store
                    .path()
                    .parent()
                    .ok_or_else(|| io::Error::other("missing parent"))?
            )?
            .count(),
            1
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(store.path())?.permissions().mode() & 0o777,
                0o600
            );
        }
        Ok(())
    }
}
