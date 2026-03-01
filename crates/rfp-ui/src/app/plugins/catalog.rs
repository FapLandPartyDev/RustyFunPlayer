use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use notify::{
    Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher,
    event::{CreateKind, ModifyKind, RemoveKind},
};
use rfp_core::text::ordinal;
use sha2::{Digest, Sha256};
use tokio::sync::watch;

type ContentHash = [u8; 32];

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Revision {
    source: ContentHash,
    view: Option<(PathBuf, ContentHash)>,
}

#[derive(Debug, Default)]
pub(super) struct Catalog {
    pub sources: BTreeMap<PathBuf, Revision>,
    unreadable: Vec<PathBuf>,
    pub warning: Option<String>,
}

impl Catalog {
    pub fn confirms_removal(&self, path: &Path) -> bool {
        !self.sources.contains_key(path)
            && !self.unreadable.iter().any(|root| path.starts_with(root))
    }

    fn record_error(&mut self, path: PathBuf, error: &io::Error) {
        self.warning.get_or_insert_with(|| {
            crate::i18n::tr()
                .msg_plugin_folder_unreadable(path.display().to_string(), error.to_string())
        });
        self.unreadable.push(path);
    }
}

pub(super) struct SourceWatch {
    pub changes: watch::Receiver<Option<String>>,
    watcher: RecommendedWatcher,
    root: PathBuf,
    /// Set when the Plugins directory itself was created or renamed into
    /// place, so its recursive watch must be armed again.
    replaced: Arc<AtomicBool>,
}

impl SourceWatch {
    pub fn open(path: &Path) -> notify::Result<Self> {
        fs::create_dir_all(path)?;
        #[cfg(unix)]
        if path.file_name().is_some_and(|name| name == "Plugins") {
            // Windows plug-ins use both spellings for profile-relative assets.
            if let Err(error) =
                std::os::unix::fs::symlink("Plugins", path.with_file_name("plugins"))
                && error.kind() != io::ErrorKind::AlreadyExists
            {
                log::warn!("Cannot create lowercase plugin directory alias: {error}");
            }
        }
        let (events, changes) = watch::channel(None);
        let root = path.to_path_buf();
        let parent = fs::canonicalize(path.parent().unwrap_or(path))?;
        let physical_root = parent.join(path.file_name().unwrap_or(path.as_os_str()));
        let replaced = Arc::new(AtomicBool::new(false));
        let watched_root = physical_root.clone();
        let replacement = replaced.clone();
        let mut watcher =
            notify::recommended_watcher(move |result: notify::Result<Event>| match result {
                Ok(event)
                    if event.need_rescan()
                        || (catalog_event(&event)
                            && event.paths.iter().any(|path| {
                                path.starts_with(&root) || path.starts_with(&physical_root)
                            })) =>
                {
                    if event
                        .paths
                        .iter()
                        .any(|path| *path == root || *path == physical_root)
                        && matches!(
                            event.kind,
                            EventKind::Create(_) | EventKind::Modify(ModifyKind::Name(_))
                        )
                    {
                        replacement.store(true, Ordering::Relaxed);
                    }
                    events.send_replace(None);
                }
                Err(error) => {
                    events.send_replace(Some(error.to_string()));
                }
                Ok(_) => {}
            })?;
        // Only the Plugins tree is watched recursively. Its parent also holds
        // settings and, in portable mode, logs, whose writes must not wake the
        // catalog. The non-recursive parent watch still sees Plugins itself
        // being replaced.
        watcher.watch(&parent, RecursiveMode::NonRecursive)?;
        watcher.watch(&watched_root, RecursiveMode::Recursive)?;
        Ok(Self {
            changes,
            watcher,
            root: watched_root,
            replaced,
        })
    }

    /// Watches a replaced Plugins directory again. Called after each change
    /// notification, outside the watcher's own event thread.
    pub fn rearm(&mut self) -> notify::Result<()> {
        if !self.replaced.swap(false, Ordering::Relaxed) {
            return Ok(());
        }
        let _ = self.watcher.unwatch(&self.root);
        match self.watcher.watch(&self.root, RecursiveMode::Recursive) {
            // A removed directory is watched again when it reappears.
            Err(error) if matches!(error.kind, notify::ErrorKind::PathNotFound) => Ok(()),
            result => result,
        }
    }
}

fn has_extension(path: &Path, extension: &str) -> bool {
    path.extension()
        .is_some_and(|value| value.eq_ignore_ascii_case(extension))
}

fn catalog_event(event: &Event) -> bool {
    !event.kind.is_access()
        && (matches!(
            event.kind,
            EventKind::Any
                | EventKind::Create(CreateKind::Folder)
                | EventKind::Remove(RemoveKind::Folder)
                | EventKind::Modify(ModifyKind::Name(_))
        ) || event
            .paths
            .iter()
            .any(|path| has_extension(path, "cs") || has_extension(path, "xaml")))
}

pub(super) fn scan(directory: &Path) -> io::Result<Catalog> {
    let mut catalog = Catalog::default();
    match visit(directory, true, &mut catalog) {
        Ok(()) => Ok(catalog),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(catalog),
        Err(error) => Err(error),
    }
}

fn visit(directory: &Path, read_child: bool, catalog: &mut Catalog) -> io::Result<()> {
    let mut sources = Vec::new();
    let mut views = Vec::new();
    for entry in fs::read_dir(directory)? {
        let result = entry.and_then(|entry| {
            let path = entry.path();
            let kind = entry.file_type()?;
            if kind.is_dir() && read_child {
                if let Err(error) = visit(&path, false, catalog) {
                    catalog.record_error(path, &error);
                }
            } else if kind.is_file() || (kind.is_symlink() && path.is_file()) {
                if has_extension(&path, "cs") {
                    sources.push(path);
                } else if has_extension(&path, "xaml") {
                    views.push(path);
                }
            }
            Ok(())
        });
        if let Err(error) = result {
            catalog.record_error(directory.to_path_buf(), &error);
        }
    }
    views.sort();
    for path in sources {
        match fingerprint(&path, &views) {
            Ok(revision) => {
                catalog.sources.insert(path, revision);
            }
            Err(error) => catalog.record_error(path, &error),
        }
    }
    Ok(())
}

fn fingerprint(path: &Path, views: &[PathBuf]) -> io::Result<Revision> {
    let exact = path.with_extension("xaml");
    let mut view = views.iter().find(|candidate| **candidate == exact);
    if view.is_none()
        && let Some(stem) = path.file_stem().and_then(|stem| stem.to_str())
    {
        view = views.iter().find(|candidate| {
            candidate
                .file_stem()
                .and_then(|stem| stem.to_str())
                .is_some_and(|candidate| {
                    ordinal::equals_utf16(stem.encode_utf16(), candidate.encode_utf16())
                })
        });
    }
    let view = view
        .map(|path| Ok::<_, io::Error>((path.clone(), hash_source(path)?)))
        .transpose()?;
    Ok(Revision {
        source: hash_source(path)?,
        view,
    })
}

fn hash_source(path: &Path) -> io::Result<ContentHash> {
    let mut hash = Sha256::new();
    let mut file = fs::File::open(path)?;
    let mut buffer = [0; 8_192];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hash.update(&buffer[..read]);
    }
    Ok(hash.finalize().into())
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use std::time::Duration;

    use super::*;

    fn changed(watch: &mut SourceWatch) -> bool {
        // Collect every event of the preceding writes before judging.
        std::thread::sleep(Duration::from_millis(200));
        let changed = watch.changes.has_changed().unwrap_or(false);
        watch.changes.mark_unchanged();
        changed
    }

    #[test]
    fn only_the_plugin_tree_wakes_the_catalog() -> Result<(), Box<dyn std::error::Error>> {
        let profile = tempfile::tempdir()?;
        let plugins = profile.path().join("Plugins");
        let logs = profile.path().join("Logs");
        fs::create_dir(&logs)?;
        let mut watch = SourceWatch::open(&plugins)?;
        fs::write(logs.join("rustyfunplayer.log"), "flushed")?;
        fs::write(profile.path().join("settings.json"), "{}")?;
        assert!(
            !changed(&mut watch),
            "log or settings writes woke the catalog"
        );
        fs::write(plugins.join("Plugin.cs"), "")?;
        assert!(changed(&mut watch));

        fs::rename(&plugins, profile.path().join("Plugins.old"))?;
        assert!(changed(&mut watch));
        watch.rearm()?;
        fs::create_dir(&plugins)?;
        assert!(changed(&mut watch));
        watch.rearm()?;
        fs::create_dir(plugins.join("Nested"))?;
        assert!(changed(&mut watch));
        fs::write(plugins.join("Nested/Plugin.cs"), "")?;
        assert!(
            changed(&mut watch),
            "the replaced Plugins tree is not watched"
        );
        Ok(())
    }
}
