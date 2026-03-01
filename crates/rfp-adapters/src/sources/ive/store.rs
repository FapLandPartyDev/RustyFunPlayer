//! The scripts found beside each loaded script, kept so that IVE's library
//! can load the video again later, when no page offers the other axes.

use std::{
    fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Older entries are removed beyond this many.
const KEEP: usize = 512;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(super) struct Entry {
    pub url: String,
    pub base: String,
    pub scripts: Vec<(String, Map<String, Value>)>,
}

#[derive(Clone, Debug)]
pub(super) struct Store {
    directory: Option<PathBuf>,
}

impl Store {
    /// The `rustyfunplayer/ive` folder of the user's cache.
    pub fn user() -> Self {
        let cache = std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache")));
        Self::at(cache.map(|cache| cache.join("rustyfunplayer").join("ive")))
    }

    pub fn at(directory: Option<PathBuf>) -> Self {
        Self { directory }
    }

    fn path(&self, url: &str) -> Option<PathBuf> {
        let hash = url.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
        Some(self.directory.as_ref()?.join(format!("{hash:016x}.json")))
    }

    pub fn load(&self, url: &str) -> Option<Entry> {
        let entry: Entry = serde_json::from_slice(&fs::read(self.path(url)?).ok()?).ok()?;
        (entry.url == url).then_some(entry)
    }

    pub fn save(&self, entry: &Entry) {
        let (Some(directory), Some(path)) = (&self.directory, self.path(&entry.url)) else {
            return;
        };
        // Written beside and renamed, so a reader never sees half a file.
        let partial = path.with_extension("json.partial");
        let written = fs::create_dir_all(directory)
            .and_then(|()| serde_json::to_vec(entry).map_err(std::io::Error::other))
            .and_then(|bytes| fs::write(&partial, bytes))
            .and_then(|()| fs::rename(&partial, &path));
        if let Err(error) = written {
            log::warn!("Cannot keep the scripts of {}: {error}", entry.url);
            return;
        }
        prune(directory);
    }
}

fn prune(directory: &Path) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    let mut files: Vec<_> = entries
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "json"))
        .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
        .collect();
    if files.len() <= KEEP {
        return;
    }
    files.sort();
    for (_, path) in &files[..files.len() - KEEP] {
        let _ = fs::remove_file(path);
    }
}
