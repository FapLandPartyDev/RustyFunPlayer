//! Persistent, explicitly rebuilt filename indexes for remote or large libraries.

use std::{path::PathBuf, sync::Arc};

use super::*;
use crate::storage::SettingsFile;

const FORMAT_VERSION: u32 = 1;

#[derive(Clone, Debug, Default)]
pub struct LibraryIndexes {
    entries: BTreeMap<(PathBuf, bool), Arc<LibraryIndex>>,
}

#[derive(Debug)]
struct LibraryIndex {
    /// Paths remain in discovery order, so matching and group priorities are
    /// identical to a live scan. The lookup keys sort separately.
    paths: Vec<ScriptPath>,
    by_name: Vec<(Vec<u16>, usize)>,
}

#[derive(Deserialize, Serialize)]
struct IndexFile {
    version: u32,
    libraries: Vec<StoredIndex>,
}

#[derive(Deserialize, Serialize)]
struct StoredIndex {
    directory: PathBuf,
    recursive: bool,
    /// Keep path spelling exact on platforms with native UTF-16 paths.
    paths: Vec<StoredPath>,
}

#[derive(Deserialize, Serialize)]
#[serde(untagged)]
enum StoredPath {
    Utf8(String),
    Utf16(Vec<u16>),
}

impl StoredPath {
    fn new(path: &ClrString) -> Self {
        path.as_str().map_or_else(
            || Self::Utf16(path.utf16_units().collect()),
            |text| Self::Utf8(text.to_owned()),
        )
    }

    fn units(self) -> Vec<u16> {
        match self {
            Self::Utf8(text) => text.encode_utf16().collect(),
            Self::Utf16(units) => units,
        }
    }
}

impl LibraryIndex {
    fn new(paths: Vec<ScriptPath>) -> Self {
        let mut by_name: Vec<_> = paths
            .iter()
            .enumerate()
            .map(|(index, path)| (ordinal::uppercase(path.name.utf16_units()).collect(), index))
            .collect();
        by_name.sort_unstable();
        Self { paths, by_name }
    }

    fn candidates(&self, media: &ClrString, cancelled: &AtomicBool) -> io::Result<Vec<ScriptPath>> {
        let media: Vec<_> = media.utf16_units().collect();
        let name = PathFlavor::native().file_name(&media);
        let stem = name
            .iter()
            .rposition(|&unit| unit == 46)
            .map_or(name, |dot| &name[..dot]);
        let prefix: Vec<_> = ordinal::uppercase(stem.iter().copied()).collect();
        if prefix.is_empty() {
            return Ok(Vec::new());
        }
        let start = self.by_name.partition_point(|(name, _)| name < &prefix);
        let mut positions = Vec::new();
        for (name, index) in &self.by_name[start..] {
            if !name.starts_with(&prefix) {
                break;
            }
            check_cancelled(cancelled)?;
            positions.push(*index);
        }
        positions.sort_unstable();
        check_cancelled(cancelled)?;
        Ok(positions
            .into_iter()
            .map(|index| self.paths[index].clone())
            .collect())
    }
}

impl LibraryIndexes {
    pub fn load(file: &SettingsFile) -> io::Result<Self> {
        let Some(snapshot) = file.load::<IndexFile>()? else {
            return Ok(Self::default());
        };
        if snapshot.version != FORMAT_VERSION {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Script library index needs to be rebuilt",
            ));
        }
        let flavor = PathFlavor::native();
        let entries = snapshot
            .libraries
            .into_iter()
            .map(|stored| {
                let paths = stored
                    .paths
                    .into_iter()
                    .map(|path| {
                        let units = path.units();
                        ScriptPath {
                            name: ClrString::from_utf16(flavor.file_name(&units).to_vec()),
                            source: ClrString::from_utf16(flavor.directory_name(&units).to_vec()),
                            full_name: ClrString::from_utf16(units),
                        }
                    })
                    .collect();
                (
                    (stored.directory, stored.recursive),
                    Arc::new(LibraryIndex::new(paths)),
                )
            })
            .collect();
        Ok(Self { entries })
    }

    pub fn save(&self, file: &SettingsFile) -> io::Result<()> {
        let libraries = self
            .entries
            .iter()
            .map(|((directory, recursive), index)| StoredIndex {
                directory: directory.clone(),
                recursive: *recursive,
                paths: index
                    .paths
                    .iter()
                    .map(|path| StoredPath::new(&path.full_name))
                    .collect(),
            })
            .collect();
        file.save(&IndexFile {
            version: FORMAT_VERSION,
            libraries,
        })
    }

    pub fn rebuild(
        &mut self,
        library: &ScriptLibrary,
        cancelled: &AtomicBool,
    ) -> io::Result<usize> {
        let directory = text(&library.directory);
        let paths = discover_with_policy(
            &directory,
            &ClrString::from("*.funscript"),
            DirectorySearch::Library {
                recursive: library.recursive,
            },
            |a, b| a.utf16_units().cmp(b.utf16_units()),
            DiscoveryPolicy {
                ignore_case: true,
                follow_directory_links: false,
                cancelled: Some(cancelled),
                strict_root: true,
            },
        )?;
        let count = paths.len();
        let index = LibraryIndex::new(paths);
        check_cancelled(cancelled)?;
        self.entries.insert(
            (library.directory.clone(), library.recursive),
            Arc::new(index),
        );
        Ok(count)
    }

    pub fn count(&self, library: &ScriptLibrary) -> Option<usize> {
        Some(
            self.entries
                .get(&(library.directory.clone(), library.recursive))?
                .paths
                .len(),
        )
    }

    pub(super) fn find(
        &self,
        library: &ScriptLibrary,
        media: &ClrString,
        cancelled: &AtomicBool,
    ) -> io::Result<Vec<ScriptPath>> {
        self.entries
            .get(&(library.directory.clone(), library.recursive))
            .map_or_else(
                || Ok(Vec::new()),
                |index| index.candidates(media, cancelled),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indexed_repository_preserves_live_results_and_candidate_order() -> io::Result<()> {
        let folder = tempfile::tempdir()?;
        let media = folder.path().join("media");
        let directory = folder.path().join("library");
        let nested = directory.join("subfolder");
        std::fs::create_dir(&media)?;
        std::fs::create_dir_all(&nested)?;
        let valid = br#"{"actions":[{"at":0,"pos":25},{"at":1000,"pos":75}]}"#;
        for path in [
            directory.join("Film.funscript"),
            directory.join("Film.fast.funscript"),
            directory.join("Film.fast.twist.funscript"),
            directory.join("Film2.funscript"),
            nested.join("FILM.slow.FUNSCRIPT"),
        ] {
            std::fs::write(path, valid)?;
        }
        let library = ScriptLibrary {
            directory,
            recursive: true,
            static_index: false,
        };
        let mut settings = LocalRepositorySettings {
            libraries: vec![library.clone()],
            ..LocalRepositorySettings::default()
        };
        let cancelled = AtomicBool::new(false);
        let mut indexes = LibraryIndexes::default();
        assert_eq!(indexes.rebuild(&library, &cancelled)?, 5);
        let compare =
            |left: &ClrString, right: &ClrString| left.utf16_units().cmp(right.utf16_units());
        let stroke = AxisId::STROKE;
        let twist = AxisId::SR6[3];
        let axes = [stroke, twist];
        let aliases = [
            (stroke, vec![Some("*".into())]),
            (twist, vec![Some("twist".into())]),
        ];
        let directory = text(&media);
        let search = |settings: &LocalRepositorySettings| {
            local_script_groups(
                LocalRepositoryQuery {
                    directory: &directory,
                    media_name: &"film.mp4".into(),
                    settings,
                    cancelled: &cancelled,
                    indexes: Some(&indexes),
                },
                &axes,
                &aliases,
                &[".twist".into()],
                compare,
            )
        };
        let live = search(&settings)?;
        settings.libraries[0].static_index = true;
        let indexed = search(&settings)?;
        assert_eq!(live.len(), 3);
        assert_eq!(indexed.len(), live.len());
        for (from_disk, from_index) in live.iter().zip(&indexed) {
            assert_eq!(from_disk.key, from_index.key);
            assert!(from_disk.scripts.keys().eq(from_index.scripts.keys()));
            for (axis, candidates) in &from_disk.scripts {
                assert!(
                    candidates
                        .iter()
                        .map(|resource| &resource.origin)
                        .eq(from_index.scripts[axis]
                            .iter()
                            .map(|resource| &resource.origin))
                );
            }
        }
        Ok(())
    }

    #[test]
    fn indexed_search_retains_discovery_order_until_explicit_rebuild() -> io::Result<()> {
        let folder = tempfile::tempdir()?;
        let library = ScriptLibrary {
            directory: folder.path().join("library"),
            recursive: true,
            static_index: true,
        };
        let nested = library.directory.join("nested");
        std::fs::create_dir_all(&nested)?;
        for path in [
            library.directory.join("Café.funscript"),
            nested.join("Café.fast.twist.FUNSCRIPT"),
            nested.join("Other.funscript"),
        ] {
            std::fs::write(path, b"fixture")?;
        }
        let file = SettingsFile::new(folder.path().join("index.json"));
        let cancelled = AtomicBool::new(false);
        let mut indexes = LibraryIndexes::default();
        assert_eq!(indexes.rebuild(&library, &cancelled)?, 3);
        indexes.save(&file)?;
        let name = ClrString::from("CAFÉ.mp4");
        let names = |indexes: &LibraryIndexes| -> io::Result<Vec<String>> {
            Ok(indexes
                .find(&library, &name, &cancelled)?
                .into_iter()
                .map(|path| path.name.to_utf8_lossy().into_owned())
                .collect())
        };
        assert_eq!(
            names(&indexes)?,
            ["Café.funscript", "Café.fast.twist.FUNSCRIPT"]
        );
        let loaded = LibraryIndexes::load(&file)?;
        assert_eq!(loaded.count(&library), Some(3));
        assert_eq!(names(&loaded)?, names(&indexes)?);

        std::fs::write(nested.join("Café.slow.funscript"), b"new match")?;
        assert_eq!(names(&loaded)?.len(), 2);
        assert_eq!(indexes.rebuild(&library, &cancelled)?, 4);
        assert_eq!(names(&indexes)?.len(), 3);
        assert_eq!(names(&LibraryIndexes::load(&file)?)?.len(), 2);
        Ok(())
    }

    #[test]
    fn failed_or_cancelled_rebuild_keeps_the_previous_snapshot() -> io::Result<()> {
        let folder = tempfile::tempdir()?;
        let library = ScriptLibrary {
            directory: folder.path().join("library"),
            recursive: false,
            static_index: true,
        };
        std::fs::create_dir(&library.directory)?;
        std::fs::write(library.directory.join("Movie.funscript"), b"fixture")?;
        let cancelled = AtomicBool::new(false);
        let mut indexes = LibraryIndexes::default();
        assert_eq!(indexes.rebuild(&library, &cancelled)?, 1);
        cancelled.store(true, AtomicOrdering::Relaxed);
        assert!(matches!(
            indexes.rebuild(&library, &cancelled),
            Err(error) if error.kind() == io::ErrorKind::Interrupted
        ));
        cancelled.store(false, AtomicOrdering::Relaxed);
        std::fs::remove_dir_all(&library.directory)?;
        assert!(matches!(
            indexes.rebuild(&library, &cancelled),
            Err(error) if error.kind() == io::ErrorKind::NotFound
        ));
        assert_eq!(indexes.count(&library), Some(1));
        Ok(())
    }
}
