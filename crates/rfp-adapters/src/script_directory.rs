//! Native directory discovery before script reading and axis selection.

use rfp_core::{
    axis::AxisId,
    media::path::PathFlavor,
    script::{
        self, Origin, Resource, Script,
        file_pattern::FilePattern,
        matching::{MediaVariant, NameMatcher},
        repository::select_scripts,
    },
    text::{ClrString, ordinal},
};
use std::{
    cmp::Ordering,
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    io,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering as AtomicOrdering},
    },
};

use serde::{Deserialize, Serialize};

use crate::sources::media::{directory_exists, native_path, path_text};

mod index;
mod native;
pub use index::LibraryIndexes;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DirectorySearch {
    MediaLocation,
    Library { recursive: bool },
}

#[derive(Clone, Debug)]
pub struct ScriptPath {
    pub name: ClrString,
    pub source: ClrString,
    pub full_name: ClrString,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ScriptLibrary {
    pub directory: PathBuf,
    #[serde(default)]
    pub recursive: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub static_index: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct LocalRepositorySettings {
    pub enabled: bool,
    pub separate_multi_axis: bool,
    pub group_by_basename: bool,
    pub ignore_single_item_groups: bool,
    pub libraries: Vec<ScriptLibrary>,
}

impl Default for LocalRepositorySettings {
    fn default() -> Self {
        Self {
            enabled: true,
            separate_multi_axis: true,
            group_by_basename: true,
            ignore_single_item_groups: true,
            libraries: Vec::new(),
        }
    }
}

pub type RepositoryScripts = Vec<(AxisId, Option<Arc<Resource>>)>;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum GroupKey {
    Basename {
        directory: ClrString,
        suffix: ClrString,
    },
    MultiAxis(ClrString),
    Hosted(ClrString),
}

#[derive(Clone, Debug)]
pub struct LocalScriptGroup {
    pub key: GroupKey,
    pub scripts: BTreeMap<AxisId, Vec<Arc<Resource>>>,
}

impl LocalScriptGroup {
    pub fn is_multi_axis_file(&self) -> bool {
        matches!(self.key, GroupKey::MultiAxis(_))
    }

    pub fn is_single(&self) -> bool {
        self.scripts.values().map(Vec::len).sum::<usize>() == 1
    }
}

#[derive(Debug)]
pub struct LocalRepositoryQuery<'a> {
    pub directory: &'a ClrString,
    pub media_name: &'a ClrString,
    pub settings: &'a LocalRepositorySettings,
    pub cancelled: &'a AtomicBool,
    pub indexes: Option<&'a LibraryIndexes>,
}

fn check_cancelled(cancelled: &AtomicBool) -> io::Result<()> {
    if cancelled.load(AtomicOrdering::Relaxed) {
        return Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "script search superseded",
        ));
    }
    Ok(())
}

/// Search the media directory and user libraries in preference order. Search
/// overlapping locations only once per pathname and retain distinct groups
/// for files in different directories.
pub fn local_script_groups(
    query: LocalRepositoryQuery<'_>,
    enabled_axes: &[AxisId],
    requested_axes: &[(AxisId, Vec<Option<ClrString>>)],
    extensions: &[ClrString],
    compare: impl Fn(&ClrString, &ClrString) -> Ordering,
) -> io::Result<Vec<LocalScriptGroup>> {
    let mut groups = Vec::new();
    visit_local_script_groups(
        query,
        enabled_axes,
        requested_axes,
        extensions,
        compare,
        |batch| {
            groups.extend(batch);
            Ok(())
        },
    )?;
    Ok(groups)
}

/// Internal's explicit additional-script mode resolves one set of scripts
/// across adjacent files and libraries, in the original search order.
pub fn internal_repository_scripts(
    query: LocalRepositoryQuery<'_>,
    enabled_axes: &[AxisId],
    axes: &[(AxisId, Vec<Option<ClrString>>)],
    extensions: &[ClrString],
    compare: impl Fn(&ClrString, &ClrString) -> Ordering,
) -> io::Result<BTreeMap<AxisId, Arc<Resource>>> {
    check_cancelled(query.cancelled)?;
    let matcher = NameMatcher::new(extensions, PathFlavor::native());
    let mut scripts = Vec::new();
    for candidates in local_candidate_batches(&query, &compare) {
        for path in candidates? {
            check_cancelled(query.cancelled)?;
            if matcher
                .media_variant(&path.name, query.media_name)
                .is_some_and(|variant| {
                    matches!(variant.suffix.utf16_units().next(), None | Some(46))
                })
                && let Some(script) = read_candidate(path, enabled_axes)
            {
                scripts.push(script);
            }
        }
    }
    check_cancelled(query.cancelled)?;
    let selection = select_scripts(&scripts, axes, Some(query.media_name), &matcher)
        .map_err(io::Error::other)?;
    Ok(selection
        .into_iter()
        .filter_map(|(axis, resource)| Some((axis, Arc::new(resource?.clone()))))
        .collect())
}

fn local_candidate_batches<'a>(
    query: &'a LocalRepositoryQuery<'a>,
    compare: &'a impl Fn(&ClrString, &ClrString) -> Ordering,
) -> impl Iterator<Item = io::Result<Vec<ScriptPath>>> + 'a {
    let pattern = ClrString::from("*.funscript");
    let policy = DiscoveryPolicy {
        ignore_case: true,
        follow_directory_links: false,
        cancelled: Some(query.cancelled),
        strict_root: false,
    };
    let adjacent = discover_with_policy(
        query.directory,
        &pattern,
        DirectorySearch::MediaLocation,
        compare,
        policy,
    );
    let libraries = query.settings.libraries.iter().map(move |library| {
        if library.static_index {
            return query.indexes.map_or_else(
                || Ok(Vec::new()),
                |indexes| indexes.find(library, query.media_name, query.cancelled),
            );
        }
        discover_with_policy(
            &text(&library.directory),
            &pattern,
            DirectorySearch::Library {
                recursive: library.recursive,
            },
            compare,
            policy,
        )
    });
    std::iter::once(adjacent).chain(libraries)
}

/// Publish complete directory batches as discovery progresses. Overlapping
/// library roots may add candidates, so publish only a complete prefix.
pub fn visit_local_script_groups(
    query: LocalRepositoryQuery<'_>,
    enabled_axes: &[AxisId],
    requested_axes: &[(AxisId, Vec<Option<ClrString>>)],
    extensions: &[ClrString],
    compare: impl Fn(&ClrString, &ClrString) -> Ordering,
    mut publish: impl FnMut(Vec<LocalScriptGroup>) -> io::Result<()>,
) -> io::Result<()> {
    let LocalRepositoryQuery {
        media_name,
        settings,
        cancelled,
        ..
    } = query;
    check_cancelled(cancelled)?;
    if requested_axes.is_empty() || !settings.enabled {
        return Ok(());
    }
    let matcher = NameMatcher::new(extensions, PathFlavor::native());
    let roots = settings
        .libraries
        .iter()
        .map(|library| {
            let root = full_path(&text(&library.directory))
                .and_then(|path| native_path(&path_identity(&path)));
            // A relative index retains paths from the working directory
            // in which it was built.
            let cached_relative = library.static_index && library.directory.is_relative();
            (root, library.recursive, cached_relative)
        })
        .collect::<Vec<_>>();
    let mut seen = HashSet::new();
    let mut indexes = HashMap::new();
    let mut directories = Vec::<(ClrString, Vec<_>)>::new();
    let mut published = 0;
    for (stage, candidates) in local_candidate_batches(&query, &compare).enumerate() {
        for path in candidates? {
            check_cancelled(cancelled)?;
            let Some(variant) = matcher.media_variant(&path.name, media_name) else {
                continue;
            };
            let identity = path_identity(&path.full_name);
            if seen.insert(identity) {
                let index = *indexes.entry(path.source.clone()).or_insert_with(|| {
                    directories.push((path.source.clone(), Vec::new()));
                    directories.len() - 1
                });
                directories[index].1.push((path, variant));
            }
        }
        while let Some((directory, paths)) = directories.get_mut(published) {
            check_cancelled(cancelled)?;
            let pending_roots = &roots[stage..];
            if !pending_roots.is_empty()
                && let Some(path) = native_path(&path_identity(directory))
                && pending_roots
                    .iter()
                    .any(|(root, recursive, cached_relative)| {
                        *cached_relative
                            || root.as_ref().is_some_and(|root| {
                                path == *root || (*recursive && path.starts_with(root))
                            })
                    })
            {
                break;
            }
            let batch = group_directory(
                std::mem::take(paths),
                settings,
                &matcher,
                enabled_axes,
                requested_axes,
                cancelled,
            )?;
            published += 1;
            check_cancelled(cancelled)?;
            if !batch.is_empty() {
                publish(batch)?;
            }
        }
    }
    check_cancelled(cancelled)
}

fn path_identity(path: &ClrString) -> ClrString {
    if cfg!(windows) {
        ClrString::from_utf16(ordinal::uppercase(path.utf16_units()).collect::<Vec<_>>())
    } else {
        path.clone()
    }
}

type RankedResource = ((bool, Option<usize>), Arc<Resource>);

struct DirectoryVariant {
    suffix: ClrString,
    discovery_order: usize,
    single_axis_files: Vec<(Arc<Resource>, bool, bool)>,
    multi_axis_scripts: BTreeMap<AxisId, Vec<RankedResource>>,
}

impl DirectoryVariant {
    fn new(suffix: ClrString, discovery_order: usize) -> Self {
        Self {
            suffix,
            discovery_order,
            single_axis_files: Vec::new(),
            multi_axis_scripts: BTreeMap::new(),
        }
    }
}

#[derive(Eq, Ord, PartialEq, PartialOrd)]
enum GroupOrder {
    ConventionalMultiAxis(usize),
    Conventional,
    Variant(usize),
}

fn basename_order(suffix: &ClrString, order: usize) -> GroupOrder {
    if suffix.utf16_len() == 0 {
        GroupOrder::Conventional
    } else {
        GroupOrder::Variant(order)
    }
}

fn group_directory(
    paths: Vec<(ScriptPath, MediaVariant)>,
    settings: &LocalRepositorySettings,
    matcher: &NameMatcher<'_>,
    enabled_axes: &[AxisId],
    requested_axes: &[(AxisId, Vec<Option<ClrString>>)],
    cancelled: &AtomicBool,
) -> io::Result<Vec<LocalScriptGroup>> {
    let Some((first, _)) = paths.first() else {
        return Ok(Vec::new());
    };
    let directory = first.source.clone();
    let primary = ClrString::from("");
    let mut indices = HashMap::from([(primary.clone(), 0)]);
    let mut variants = vec![DirectoryVariant::new(primary, 0)];
    let mut multi = Vec::new();
    for (order, (path, variant)) in paths.into_iter().enumerate() {
        check_cancelled(cancelled)?;
        let alternate = variant.suffix.utf16_len() != 0;
        let suffix = if settings.group_by_basename {
            ClrString::from_utf16(
                ordinal::uppercase(variant.suffix.utf16_units()).collect::<Vec<_>>(),
            )
        } else {
            ClrString::from("")
        };
        let full_name = path.full_name.clone();
        let mut basename_index = || {
            *indices.entry(suffix.clone()).or_insert_with(|| {
                variants.push(DirectoryVariant::new(suffix.clone(), order));
                variants.len() - 1
            })
        };
        match read_candidate(path, enabled_axes) {
            Some(Script::Single(resource)) => {
                let index = basename_index();
                variants[index].single_axis_files.push((
                    Arc::new(resource),
                    variant.has_axis_suffix,
                    alternate,
                ));
            }
            Some(Script::Multi { resources, .. }) => {
                let scripts: BTreeMap<_, _> = resources
                    .into_iter()
                    .filter(|(axis, _)| requested_axes.iter().any(|(id, _)| id == axis))
                    .map(|(axis, resource)| (axis, vec![Arc::new(resource)]))
                    .collect();
                if scripts.is_empty() {
                    continue;
                }
                if settings.separate_multi_axis {
                    multi.push((
                        if alternate {
                            GroupOrder::Variant(order)
                        } else {
                            GroupOrder::ConventionalMultiAxis(order)
                        },
                        LocalScriptGroup {
                            key: GroupKey::MultiAxis(full_name),
                            scripts,
                        },
                    ));
                } else {
                    let index = basename_index();
                    for (axis, scripts) in scripts {
                        variants[index]
                            .multi_axis_scripts
                            .entry(axis)
                            .or_default()
                            .extend(
                                scripts
                                    .into_iter()
                                    .map(|resource| ((alternate, None), resource)),
                            );
                    }
                }
            }
            None => {}
        }
    }

    let mut groups = Vec::new();
    for DirectoryVariant {
        suffix,
        discovery_order,
        single_axis_files,
        multi_axis_scripts: mut scripts,
    } in variants
    {
        check_cancelled(cancelled)?;
        for (axis, aliases) in requested_axes {
            for (resource, has_axis_suffix, alternate) in &single_axis_files {
                check_cancelled(cancelled)?;
                if let Some(rank) = matcher
                    .alias_rank(aliases, resource.origin.name.as_ref(), !has_axis_suffix)
                    .map_err(io::Error::other)?
                {
                    scripts
                        .entry(*axis)
                        .or_default()
                        .push(((*alternate, Some(rank)), Arc::clone(resource)));
                }
            }
        }
        let scripts: BTreeMap<_, _> = scripts
            .into_iter()
            .map(|(axis, mut ranked)| {
                ranked.sort_by_key(|(priority, _)| *priority);
                (
                    axis,
                    ranked.into_iter().map(|(_, resource)| resource).collect(),
                )
            })
            .collect();
        if !scripts.is_empty() {
            groups.push((
                basename_order(&suffix, discovery_order),
                LocalScriptGroup {
                    key: GroupKey::Basename {
                        directory: directory.clone(),
                        suffix,
                    },
                    scripts,
                },
            ));
        }
    }
    if settings.ignore_single_item_groups
        && let Some(((GroupOrder::Conventional, directory_group), variants)) =
            groups.split_first_mut()
    {
        for (_, group) in variants.iter_mut().filter(|(_, group)| group.is_single()) {
            for (axis, mut candidates) in std::mem::take(&mut group.scripts) {
                directory_group
                    .scripts
                    .entry(axis)
                    .or_default()
                    .append(&mut candidates);
            }
        }
    }
    // Conventional multi-axis files came first in the adjacent search. If
    // only variants exist, keep the discovered order of all viable packs.
    groups.extend(multi);
    groups.retain(|(_, group)| !group.scripts.is_empty());
    groups.sort_by(|(left, _), (right, _)| left.cmp(right));
    Ok(groups.into_iter().map(|(_, group)| group).collect())
}

fn read_candidate(candidate: ScriptPath, enabled_axes: &[AxisId]) -> Option<Script> {
    let path = native_path(&candidate.full_name)?;
    // File metadata prevents waiting for a writer on a named pipe.
    if !path.metadata().ok()?.is_file() {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    let origin = Origin {
        name: Some(candidate.name),
        source: Some(candidate.source),
    };
    script::read_funscript(&script::decode_text(&bytes), enabled_axes)
        .ok()
        .map(|script| script.with_origin(origin))
}

#[derive(Debug, thiserror::Error)]
pub enum FunscriptFileError {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("Expected a regular script file")]
    NotRegularFile,
    #[error(transparent)]
    Decode(#[from] script::ReadError),
}

/// Read an explicitly selected file with its native file name and directory.
pub fn read_funscript_file(path: &Path, axes: &[AxisId]) -> Result<Script, FunscriptFileError> {
    let metadata = path.metadata()?;
    if !metadata.is_file() {
        return Err(FunscriptFileError::NotRegularFile);
    }
    let bytes = std::fs::read(path)?;
    let script = script::read_funscript(&script::decode_text(&bytes), axes)?;
    Ok(script.with_origin(Origin {
        name: path.file_name().map(|name| path_text(Path::new(name))),
        source: path.parent().map(path_text),
    }))
}

/// The caller captures the current culture's comparer when sorting starts.
/// Stable ties retain native directory enumeration order, as LINQ OrderBy does.
pub fn discover(
    directory: &ClrString,
    pattern: &ClrString,
    search: DirectorySearch,
    compare: impl Fn(&ClrString, &ClrString) -> Ordering,
) -> io::Result<Vec<ScriptPath>> {
    discover_with_policy(
        directory,
        pattern,
        search,
        compare,
        DiscoveryPolicy {
            ignore_case: cfg!(windows),
            follow_directory_links: true,
            cancelled: None,
            strict_root: false,
        },
    )
}

#[derive(Clone, Copy)]
struct DiscoveryPolicy<'a> {
    ignore_case: bool,
    follow_directory_links: bool,
    cancelled: Option<&'a AtomicBool>,
    strict_root: bool,
}

impl DiscoveryPolicy<'_> {
    fn check_cancelled(self) -> io::Result<()> {
        self.cancelled.map_or(Ok(()), check_cancelled)
    }
}

fn discover_with_policy(
    directory: &ClrString,
    pattern: &ClrString,
    search: DirectorySearch,
    compare: impl Fn(&ClrString, &ClrString) -> Ordering,
    policy: DiscoveryPolicy<'_>,
) -> io::Result<Vec<ScriptPath>> {
    policy.check_cancelled()?;
    let library = matches!(search, DirectorySearch::Library { .. });
    if !directory_exists(directory) {
        if policy.strict_root {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "Cannot open the script library",
            ));
        }
        return Ok(Vec::new());
    }
    let pattern: Vec<_> = pattern.utf16_units().collect();
    let flavor = PathFlavor::native();
    if pattern.contains(&0) || flavor.root_len(&pattern) != 0 {
        return if library {
            Ok(Vec::new())
        } else {
            Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "search pattern is rooted or contains NUL",
            ))
        };
    }
    let prefix = flavor.directory_name(&pattern);
    let (directory, pattern) = if prefix.is_empty() {
        (directory.clone(), pattern.as_slice())
    } else {
        (
            ClrString::from_utf16(
                flavor.join(&directory.utf16_units().collect::<Vec<_>>(), prefix),
            ),
            &pattern[prefix.len() + 1..],
        )
    };
    let Some(managed_root) = full_path(&directory) else {
        return Ok(Vec::new());
    };
    let Some(root) = native_path(&managed_root) else {
        return Ok(Vec::new());
    };
    let escaped: Vec<_> = if pattern.is_empty() || pattern == [46] || pattern == [42, 46, 42] {
        vec![42]
    } else if cfg!(not(windows)) {
        pattern
            .iter()
            .flat_map(|&unit| {
                let (units, count) = if matches!(unit, 92 | 34 | 60 | 62) {
                    ([92, unit], 2)
                } else {
                    ([unit, 0], 1)
                };
                units.into_iter().take(count)
            })
            .collect()
    } else {
        pattern.to_vec()
    };
    let pattern = FilePattern::win32(&escaped);
    let recursive = matches!(search, DirectorySearch::Library { recursive: true });
    let mut first = Some(match native::open(&root) {
        Ok(entries) => entries,
        Err(_) if library && !policy.strict_root => return Ok(Vec::new()),
        Err(error) => return Err(error),
    });
    let mut pending = VecDeque::from([(managed_root, root)]);
    let mut found = Vec::new();
    while let Some((managed_directory, directory)) = pending.pop_front() {
        policy.check_cancelled()?;
        let directory_units: Vec<_> = managed_directory.utf16_units().collect();
        let entries = if let Some(first) = first.take() {
            first
        } else {
            match native::open(&directory) {
                Ok(entries) => entries,
                Err(error)
                    if !policy.strict_root
                        && matches!(
                            error.kind(),
                            io::ErrorKind::NotFound
                                | io::ErrorKind::NotADirectory
                                | io::ErrorKind::PermissionDenied
                        ) =>
                {
                    continue;
                }
                Err(error) => return Err(error),
            }
        };
        for entry in entries {
            policy.check_cancelled()?;
            let entry = match entry {
                Ok(entry) => entry,
                Err(error)
                    if library
                        && !policy.strict_root
                        && error.kind() == io::ErrorKind::PermissionDenied =>
                {
                    break;
                }
                Err(error) => return Err(error),
            };
            let filename = native::name(&entry);
            if library && native::skipped(&entry, &filename)? {
                continue;
            }
            if native::is_directory(&entry, &directory, &filename)? {
                if recursive
                    && (policy.follow_directory_links
                        || !native::is_link(&entry, &directory, &filename)?)
                {
                    let name = text(Path::new(&filename));
                    let child = ClrString::from_utf16(
                        flavor.join(&directory_units, &name.utf16_units().collect::<Vec<_>>()),
                    );
                    if let Some(native) = native_path(&child) {
                        pending.push_back((child, native));
                    }
                }
                continue;
            }
            let name = text(Path::new(&filename));
            let name_units: Vec<_> = name.utf16_units().collect();
            if pattern.matches(&name_units, policy.ignore_case) {
                let full_name = flavor.join(&directory_units, &name_units);
                found.push(ScriptPath {
                    name,
                    source: ClrString::from_utf16(flavor.directory_name(&full_name)),
                    full_name: ClrString::from_utf16(full_name),
                });
            }
        }
    }
    policy.check_cancelled()?;
    rfp_core::script::ordering::order_by(&mut found, |a, b| compare(&a.full_name, &b.full_name))
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;
    policy.check_cancelled()?;
    Ok(found)
}

/// Path.GetFullPath retains managed UTF-16 before OS marshaling. This is
/// distinct from the native path used to open a directory with replacement UTF-8.
fn full_path(path: &ClrString) -> Option<ClrString> {
    #[cfg(windows)]
    {
        native_path(path).map(|path| text(&path))
    }
    #[cfg(not(windows))]
    {
        let original: Vec<_> = path.utf16_units().collect();
        if original.is_empty() || original.contains(&0) {
            return None;
        }
        let absolute = original.first() == Some(&47);
        let units = if absolute {
            original
        } else {
            let cwd = text(&std::env::current_dir().ok()?);
            PathFlavor::Unix.join(&cwd.utf16_units().collect::<Vec<_>>(), &original)
        };
        // .NET9 PathInternal.RemoveRelativeSegments for Unix's one-unit root.
        let mut result = Vec::with_capacity(units.len());
        let mut index = 0;
        while index < units.len() {
            let unit = units[index];
            if unit == 47 && index + 1 < units.len() {
                if units[index + 1] == 47 {
                    index += 1;
                    continue;
                }
                if units[index + 1] == 46 && (index + 2 == units.len() || units[index + 2] == 47) {
                    index += 2;
                    continue;
                }
                if index + 2 < units.len()
                    && units[index + 1..index + 3] == [46, 46]
                    && (index + 3 == units.len() || units[index + 3] == 47)
                {
                    if let Some(slash) = result.iter().rposition(|&unit| unit == 47) {
                        result.truncate(if index + 3 >= units.len() && slash == 0 {
                            1
                        } else {
                            slash
                        });
                    } else {
                        result.clear();
                    }
                    index += 3;
                    continue;
                }
            }
            result.push(unit);
            index += 1;
        }
        if result.is_empty() {
            result.push(47);
        }
        Some(if absolute && result.len() == units.len() {
            path.clone()
        } else {
            ClrString::from_utf16(result)
        })
    }
}

fn text(path: &Path) -> ClrString {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        ClrString::from_utf16(path.as_os_str().encode_wide().collect::<Vec<_>>())
    }
    #[cfg(not(windows))]
    ClrString::from(path.to_string_lossy().as_ref())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FUNSCRIPT: &str = r#"{"actions":[{"at":0,"pos":10},{"at":1000,"pos":70}]}"#;

    fn names(directory: &Path, media: &str) -> io::Result<Vec<(AxisId, String)>> {
        names_for(directory, media, 2)
    }

    fn catalog(
        directory: &Path,
        media: &str,
        axis_count: usize,
    ) -> io::Result<Vec<LocalScriptGroup>> {
        catalog_with_settings(
            directory,
            media,
            axis_count,
            &LocalRepositorySettings::default(),
        )
    }

    fn catalog_with_settings(
        directory: &Path,
        media: &str,
        axis_count: usize,
        settings: &LocalRepositorySettings,
    ) -> io::Result<Vec<LocalScriptGroup>> {
        let stroke = AxisId::STROKE;
        let twist = "R0".parse().map_err(io::Error::other)?;
        let axes = [
            (stroke, vec![Some("*".into()), Some("stroke".into())]),
            (twist, vec![Some("twist".into())]),
        ];
        local_script_groups(
            LocalRepositoryQuery {
                directory: &text(directory),
                media_name: &media.into(),
                settings,
                cancelled: &AtomicBool::new(false),
                indexes: None,
            },
            &[stroke, twist],
            &axes[..axis_count],
            &[".stroke".into(), ".twist".into()],
            |left, right| left.utf16_units().cmp(right.utf16_units()),
        )
    }

    fn names_for(
        directory: &Path,
        media: &str,
        axis_count: usize,
    ) -> io::Result<Vec<(AxisId, String)>> {
        Ok(catalog(directory, media, axis_count)?
            .first()
            .into_iter()
            .flat_map(|group| &group.scripts)
            .filter_map(|(&id, candidates)| {
                let resource = candidates.first()?;
                Some((
                    id,
                    resource.origin.name.as_ref()?.to_utf8_lossy().into_owned(),
                ))
            })
            .collect())
    }

    #[test]
    fn publishes_a_library_before_searching_an_unrelated_later_library() -> io::Result<()> {
        let workspace = tempfile::tempdir()?;
        let media = workspace.path().join("media");
        let preferred = workspace.path().join("preferred");
        let later = workspace.path().join("later");
        for folder in [&media, &preferred, &later] {
            std::fs::create_dir(folder)?;
        }
        std::fs::write(preferred.join("clip.funscript"), FUNSCRIPT)?;
        let settings = LocalRepositorySettings {
            libraries: [&preferred, &later]
                .into_iter()
                .map(|directory| ScriptLibrary {
                    directory: directory.clone(),
                    recursive: true,
                    static_index: false,
                })
                .collect(),
            ..Default::default()
        };
        let stroke = AxisId::STROKE;
        let mut observed = Vec::new();
        visit_local_script_groups(
            LocalRepositoryQuery {
                directory: &text(&media),
                media_name: &"clip.mp4".into(),
                settings: &settings,
                cancelled: &AtomicBool::new(false),
                indexes: None,
            },
            &[stroke],
            &[(stroke, vec![Some("*".into())])],
            &[],
            |left, right| left.utf16_units().cmp(right.utf16_units()),
            |batch| {
                if observed.is_empty() {
                    std::fs::write(later.join("clip.funscript"), FUNSCRIPT)?;
                }
                observed.extend(
                    batch
                        .into_iter()
                        .filter_map(|group| group.scripts[&stroke][0].origin.source.clone()),
                );
                Ok(())
            },
        )?;
        assert_eq!(observed, [text(&preferred), text(&later)]);
        Ok(())
    }

    #[test]
    fn retains_axes_from_a_relative_index_built_in_another_directory() -> io::Result<()> {
        use crate::storage::SettingsFile;

        let workspace = tempfile::tempdir()?;
        let directory = workspace.path().join("scripts");
        std::fs::create_dir(&directory)?;
        let primary = directory.join("clip.funscript");
        let twist = directory.join("clip.twist.funscript");
        std::fs::write(&primary, FUNSCRIPT)?;
        std::fs::write(&twist, FUNSCRIPT)?;
        let relative = PathBuf::from("scripts");
        let file = SettingsFile::new(workspace.path().join("index.json"));
        file.save(&serde_json::json!({
            "version": 1,
            "libraries": [
                { "directory": directory, "recursive": false, "paths": [primary] },
                { "directory": relative, "recursive": false, "paths": [twist] },
            ],
        }))?;
        let indexes = LibraryIndexes::load(&file)?;
        let settings = LocalRepositorySettings {
            libraries: [directory, relative]
                .into_iter()
                .map(|directory| ScriptLibrary {
                    directory,
                    static_index: true,
                    recursive: false,
                })
                .collect(),
            ..Default::default()
        };
        let stroke_axis = AxisId::STROKE;
        let twist_axis = "R0".parse().map_err(io::Error::other)?;
        let groups = local_script_groups(
            LocalRepositoryQuery {
                directory: &ClrString::empty(),
                media_name: &"clip.mp4".into(),
                settings: &settings,
                cancelled: &AtomicBool::new(false),
                indexes: Some(&indexes),
            },
            &[stroke_axis, twist_axis],
            &[
                (stroke_axis, vec![Some("*".into())]),
                (twist_axis, vec![Some("twist".into())]),
            ],
            &[".twist".into()],
            |left, right| left.utf16_units().cmp(right.utf16_units()),
        )?;
        assert_eq!(groups.len(), 1);
        assert_eq!(
            groups[0].scripts.keys().copied().collect::<Vec<_>>(),
            [stroke_axis, twist_axis]
        );
        Ok(())
    }

    #[test]
    fn adjacent_variants_keep_axis_suffixes_and_do_not_mix_groups() -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        for name in [
            "MyVideo [fast].funscript",
            "MyVideo [FAST].twist.FUNSCRIPT",
            "MyVideo.slow.funscript",
            "MyVideo.slow.twist.funscript",
            "MyVideo2.funscript",
        ] {
            std::fs::write(directory.path().join(name), FUNSCRIPT)?;
        }
        let selected = names(directory.path(), "myvideo.mp4")?;
        assert_eq!(
            selected
                .iter()
                .map(|(_, name)| name.as_str())
                .collect::<Vec<_>>(),
            ["MyVideo [fast].funscript", "MyVideo [FAST].twist.FUNSCRIPT",]
        );
        std::fs::remove_file(directory.path().join("MyVideo [fast].funscript"))?;
        std::fs::remove_file(directory.path().join("MyVideo [FAST].twist.FUNSCRIPT"))?;
        let selected = names(directory.path(), "MyVideo.mp4")?;
        assert_eq!(
            selected
                .iter()
                .map(|(_, name)| name.as_str())
                .collect::<Vec<_>>(),
            ["MyVideo.slow.funscript", "MyVideo.slow.twist.funscript",]
        );
        std::fs::write(directory.path().join("MyVideo.funscript"), FUNSCRIPT)?;
        let selected = names(directory.path(), "MyVideo.mp4")?;
        assert_eq!(selected, [(AxisId::STROKE, "MyVideo.funscript".into())]);
        assert!(names(directory.path(), "My.mp4")?.is_empty());
        Ok(())
    }

    #[test]
    fn adjacent_catalog_keeps_candidates_and_only_folds_singletons_into_a_conventional_group()
    -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        for name in [
            "Movie.funscript",
            "Movie.other.funscript",
            "Movie.fast.funscript",
            "Movie.FAST.twist.FUNSCRIPT",
            "Movie.twist.funscript",
        ] {
            std::fs::write(directory.path().join(name), FUNSCRIPT)?;
        }
        std::fs::write(directory.path().join("Movie.invalid.funscript"), "[invalid")?;
        let groups = catalog(directory.path(), "Movie.mp4", 2)?;
        assert_eq!(groups.len(), 2);
        let stroke_files = |group: &LocalScriptGroup| {
            group.scripts[&AxisId::STROKE]
                .iter()
                .map(|resource| {
                    resource
                        .origin
                        .name
                        .as_ref()
                        .map(|name| name.to_utf8_lossy().into_owned())
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            stroke_files(&groups[0]),
            [
                Some("Movie.funscript".into()),
                Some("Movie.other.funscript".into())
            ]
        );
        assert_eq!(
            stroke_files(&groups[1]),
            [Some("Movie.fast.funscript".into())]
        );
        assert!(groups.iter().all(|group| !group.is_single()));

        for name in ["Movie.funscript", "Movie.twist.funscript"] {
            std::fs::remove_file(directory.path().join(name))?;
        }
        let groups = catalog(directory.path(), "Movie.mp4", 2)?;
        assert_eq!(groups.len(), 2);
        assert_eq!(
            stroke_files(&groups[0]),
            [Some("Movie.fast.funscript".into())]
        );
        assert!(!groups[0].is_single());
        assert_eq!(
            stroke_files(&groups[1]),
            [Some("Movie.other.funscript".into())]
        );
        assert!(groups[1].is_single());
        Ok(())
    }

    #[test]
    fn desktop_search_cancellation_discards_discovered_candidates() -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        for name in ["Movie.funscript", "Movie.other.funscript"] {
            std::fs::write(directory.path().join(name), FUNSCRIPT)?;
        }
        let cancelled = AtomicBool::new(false);
        let result = local_script_groups(
            LocalRepositoryQuery {
                directory: &text(directory.path()),
                media_name: &"Movie.mp4".into(),
                settings: &LocalRepositorySettings::default(),
                cancelled: &cancelled,
                indexes: None,
            },
            &[AxisId::STROKE],
            &[(AxisId::STROKE, vec![Some("*".into())])],
            &[],
            |left, right| {
                cancelled.store(true, AtomicOrdering::Relaxed);
                left.utf16_units().cmp(right.utf16_units())
            },
        );
        assert_eq!(
            result.err().map(|error| error.kind()),
            Some(io::ErrorKind::Interrupted)
        );
        Ok(())
    }

    #[test]
    fn local_libraries_are_recursive_only_when_asked_and_deduplicate_overlapping_roots()
    -> io::Result<()> {
        let folder = tempfile::tempdir()?;
        let media = folder.path().join("media");
        let library = folder.path().join("library");
        let nested = library.join("subfolder");
        for directory in [&media, &library, &nested] {
            std::fs::create_dir_all(directory)?;
            std::fs::write(directory.join("Movie.funscript"), FUNSCRIPT)?;
            std::fs::write(directory.join("Movie.twist.FUNSCRIPT"), FUNSCRIPT)?;
        }
        let mut settings = LocalRepositorySettings {
            libraries: vec![
                ScriptLibrary {
                    directory: media.clone(),
                    recursive: false,
                    static_index: false,
                },
                ScriptLibrary {
                    directory: library.clone(),
                    recursive: false,
                    static_index: false,
                },
                ScriptLibrary {
                    directory: library.clone(),
                    recursive: false,
                    static_index: false,
                },
            ],
            ..LocalRepositorySettings::default()
        };
        let groups = catalog_with_settings(&media, "Movie.mp4", 2, &settings)?;
        assert_eq!(groups.len(), 2);
        assert!(
            groups
                .iter()
                .all(|group| group.scripts.values().all(|scripts| scripts.len() == 1))
        );
        settings.libraries[1].recursive = true;
        let groups = catalog_with_settings(&media, "Movie.mp4", 2, &settings)?;
        let sources: Vec<_> = groups
            .iter()
            .filter_map(|group| {
                group.scripts[&AxisId::STROKE][0]
                    .origin
                    .source
                    .as_ref()
                    .cloned()
            })
            .collect();
        assert_eq!(sources, [text(&media), text(&library), text(&nested)]);
        settings.enabled = false;
        assert!(catalog_with_settings(&media, "Movie.mp4", 2, &settings)?.is_empty());
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn recursive_library_does_not_descend_through_symbolic_links() -> io::Result<()> {
        let folder = tempfile::tempdir()?;
        let media = folder.path().join("media");
        let library = folder.path().join("library");
        let nested = library.join("nested");
        std::fs::create_dir_all(&media)?;
        std::fs::create_dir_all(&nested)?;
        std::fs::write(nested.join("Movie.funscript"), FUNSCRIPT)?;
        std::os::unix::fs::symlink(&library, nested.join("parent"))?;
        std::os::unix::fs::symlink(&nested, library.join("alias"))?;
        let settings = LocalRepositorySettings {
            libraries: vec![ScriptLibrary {
                directory: library,
                recursive: true,
                static_index: false,
            }],
            ..LocalRepositorySettings::default()
        };
        let groups = catalog_with_settings(&media, "Movie.mp4", 2, &settings)?;
        assert_eq!(groups.len(), 1);
        assert_eq!(
            groups[0].scripts[&AxisId::STROKE][0].origin.source.as_ref(),
            Some(&text(&nested)),
        );
        Ok(())
    }

    #[test]
    fn configured_grouping_controls_loose_and_multi_axis_candidates() -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        let multi = r#"{"axes":[{"id":"R0","actions":[{"at":0,"pos":10},{"at":1000,"pos":70}]}]}"#;
        for (name, source) in [
            ("Movie.funscript", FUNSCRIPT),
            ("Movie.other.funscript", FUNSCRIPT),
            ("Movie.multi.funscript", multi),
        ] {
            std::fs::write(directory.path().join(name), source)?;
        }
        let mut settings = LocalRepositorySettings {
            ignore_single_item_groups: false,
            ..LocalRepositorySettings::default()
        };
        let groups = catalog_with_settings(directory.path(), "Movie.mp4", 2, &settings)?;
        assert_eq!(groups.len(), 3);
        assert_eq!(
            groups
                .iter()
                .filter(|group| group.is_multi_axis_file())
                .count(),
            1
        );

        settings.group_by_basename = false;
        settings.separate_multi_axis = false;
        let groups = catalog_with_settings(directory.path(), "Movie.mp4", 2, &settings)?;
        assert_eq!(groups.len(), 1);
        let stroke = &groups[0].scripts[&AxisId::STROKE];
        assert_eq!(
            stroke[0].origin.name.as_ref(),
            Some(&"Movie.funscript".into())
        );
        assert_eq!(groups[0].scripts[&AxisId::STROKE].len(), 2);
        assert_eq!(groups[0].scripts.len(), 2);
        Ok(())
    }

    #[test]
    fn a_multi_axis_file_without_the_requested_axis_does_not_hide_alternatives() -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        let funscript =
            r#"{"axes":[{"id":"R0","actions":[{"at":0,"pos":10},{"at":1000,"pos":70}]}]}"#;
        let twist = "R0".parse().map_err(io::Error::other)?;
        let script = script::read_funscript(funscript, &[AxisId::STROKE, twist])
            .map_err(io::Error::other)?;
        assert!(script.is_multi_axis());
        std::fs::write(directory.path().join("Movie.funscript"), funscript)?;
        std::fs::write(directory.path().join("Movie.slow.funscript"), FUNSCRIPT)?;
        assert_eq!(
            names_for(directory.path(), "Movie.mp4", 1)?,
            [(AxisId::STROKE, "Movie.slow.funscript".into())],
        );
        Ok(())
    }

    #[test]
    fn suffix_in_media_basename_is_not_an_axis_override() -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        std::fs::write(directory.path().join("Movie.twist.funscript"), FUNSCRIPT)?;
        assert_eq!(
            names(directory.path(), "Movie.twist.mp4")?,
            [(AxisId::STROKE, "Movie.twist.funscript".into())],
        );
        Ok(())
    }
}
