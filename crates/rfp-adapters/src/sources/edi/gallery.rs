//! An EDI gallery: `EdiConfig.json`, the definitions of its named scenes and
//! the funscripts that play them, sliced per scene the way EDI plays them.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs, io,
    path::{Path, PathBuf},
    sync::Arc,
    time::SystemTime,
};

use rfp_core::keyframes::{Keyframe, Keyframes};
use serde::Deserialize;

use crate::catalog::{CatalogScene, ScriptCatalog};

pub const CONFIG_FILE: &str = "EdiConfig.json";
pub const DEFINITIONS_FILE: &str = "Definitions.csv";
const AUTO_DEFINITIONS_FILE: &str = "Definitions_auto.csv";
/// The folder CubiLink's "Sync Scripts" fills in the game's `Gallery` folder.
pub const CUBILINK_FOLDER: &str = "CubiLink";
/// EDI's device variant that plays nothing.
pub const MUTED_VARIANT: &str = "None";
const DEFAULT_VARIANT: &str = "default";
/// Loop endpoints within this many milliseconds snap to the boundary.
const LOOP_TOLERANCE: i64 = 100;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DefinitionKind {
    Gallery,
    Reaction,
    Filler,
}

impl DefinitionKind {
    fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "gallery" => Some(Self::Gallery),
            "reaction" => Some(Self::Reaction),
            "filler" => Some(Self::Filler),
            _ => None,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Gallery => "gallery",
            Self::Reaction => "reaction",
            Self::Filler => "filler",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Definition {
    pub name: String,
    pub kind: DefinitionKind,
    pub file_name: String,
    pub start: i64,
    pub end: i64,
    pub looped: bool,
    pub description: Option<String>,
}

impl Definition {
    pub fn duration(&self) -> i64 {
        self.end - self.start
    }
}

/// EDI's script axes, named by the last part of a funscript file name.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum EdiAxis {
    Default,
    Surge,
    Sway,
    Twist,
    Roll,
    Pitch,
    Vibrate,
    Valve,
    Suction,
    Rotate,
    Frequency,
    Volume,
    PulseWidth,
}

impl EdiAxis {
    const ALL: [Self; 13] = [
        Self::Default,
        Self::Surge,
        Self::Sway,
        Self::Twist,
        Self::Roll,
        Self::Pitch,
        Self::Vibrate,
        Self::Valve,
        Self::Suction,
        Self::Rotate,
        Self::Frequency,
        Self::Volume,
        Self::PulseWidth,
    ];

    fn parse(text: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|axis| axis.edi_name().eq_ignore_ascii_case(text))
    }

    const fn edi_name(self) -> &'static str {
        match self {
            Self::Default => "Default",
            Self::Surge => "Surge",
            Self::Sway => "Sway",
            Self::Twist => "Twist",
            Self::Roll => "Roll",
            Self::Pitch => "Pitch",
            Self::Vibrate => "Vibrate",
            Self::Valve => "Valve",
            Self::Suction => "Suction",
            Self::Rotate => "Rotate",
            Self::Frequency => "Frequency",
            Self::Volume => "Volume",
            Self::PulseWidth => "PulseWidth",
        }
    }

    /// The funscript name suffix the player's default axes recognize.
    pub const fn suffix(self) -> Option<&'static str> {
        Some(match self {
            Self::Default => return None,
            Self::Surge => "surge",
            Self::Sway => "sway",
            Self::Twist => "twist",
            Self::Roll => "roll",
            Self::Pitch => "pitch",
            Self::Vibrate => "vib",
            Self::Valve => "valve",
            Self::Suction => "suck",
            Self::Rotate => "rotate",
            Self::Frequency => "frequency",
            Self::Volume => "volume",
            Self::PulseWidth => "pulsewidth",
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Action {
    pub at: i64,
    pub pos: f64,
}

/// One scene's actions for one variant, starting at zero.
pub type Slice = BTreeMap<EdiAxis, Vec<Action>>;

#[derive(Debug, thiserror::Error)]
pub enum GalleryError {
    #[error("No EDI gallery was found in {0}")]
    NotFound(PathBuf),
    #[error("Cannot read the EDI gallery: {0}")]
    Io(#[from] io::Error),
    #[error("Invalid {DEFINITIONS_FILE} line {line}: {message}")]
    Definition { line: usize, message: String },
    #[error("Invalid {CONFIG_FILE}: {0}")]
    Config(String),
}

/// Which definition types play, from the `Edi` section of `EdiConfig.json`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Types {
    pub filler: bool,
    pub gallery: bool,
    pub reaction: bool,
}

impl Default for Types {
    fn default() -> Self {
        Self {
            filler: true,
            gallery: true,
            reaction: true,
        }
    }
}

impl Types {
    pub fn enabled(self, kind: DefinitionKind) -> bool {
        match kind {
            DefinitionKind::Filler => self.filler,
            DefinitionKind::Gallery => self.gallery,
            DefinitionKind::Reaction => self.reaction,
        }
    }
}

/// The files a gallery was read from, with their sizes and modification times.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot(Vec<(PathBuf, Option<u64>, Option<SystemTime>)>);

#[derive(Debug, Default, PartialEq)]
pub struct Gallery {
    pub directory: PathBuf,
    pub config: Option<PathBuf>,
    pub types: Types,
    pub definitions: Vec<Definition>,
    index: HashMap<String, usize>,
    /// Variants in discovery order, without the muted variant.
    pub variants: Vec<String>,
    slices: HashMap<(usize, String), Slice>,
    /// Unique file names of the definitions' written scripts.
    stems: Vec<String>,
}

impl Gallery {
    /// Loads the gallery of an `EdiConfig.json` or a gallery folder.
    pub fn load(path: &Path) -> Result<Self, GalleryError> {
        let (directory, config, types, from_chapters) = if path.is_file() {
            let config = read_config(path)?;
            let directory = config.gallery_directory(path);
            (
                directory,
                Some(path.to_path_buf()),
                config.types(),
                config.chapter_definitions(),
            )
        } else {
            (path.to_path_buf(), None, Types::default(), true)
        };
        if !directory.is_dir() {
            return Err(GalleryError::NotFound(directory));
        }
        let files = funscript_files(&directory)?;
        let mut scripts = BTreeMap::new();
        let definitions = match find_file(&directory, DEFINITIONS_FILE) {
            Some(csv) => parse_definitions(&strip_bom(&fs::read_to_string(csv)?))?,
            None => generate_definitions(&files, from_chapters, &mut scripts),
        };
        let mut gallery = Self {
            directory,
            config,
            types,
            index: definitions
                .iter()
                .enumerate()
                .map(|(index, definition)| (definition.name.to_lowercase(), index))
                .collect(),
            definitions,
            ..Self::default()
        };
        gallery.read_slices(&files, &mut scripts);
        gallery.stems = unique_stems(&gallery.definitions);
        Ok(gallery)
    }

    /// The `EdiConfig.json` or gallery folder the gallery loads from.
    pub fn source(&self) -> &Path {
        self.config.as_deref().unwrap_or(&self.directory)
    }

    /// The files a reload reads, so a gallery that changed on disk, such as
    /// one CubiLink synced again, is told apart from one that did not.
    pub fn snapshot(&self) -> Snapshot {
        fn note(files: &mut Vec<(PathBuf, Option<u64>, Option<SystemTime>)>, path: PathBuf) {
            let meta = fs::metadata(&path).ok();
            let size = meta.as_ref().map(fs::Metadata::len);
            let modified = meta.and_then(|meta| meta.modified().ok());
            files.push((path, size, modified));
        }
        let mut files = Vec::new();
        if let Some(config) = &self.config {
            note(&mut files, config.clone());
        }
        let mut folders = vec![self.directory.clone()];
        while let Some(folder) = folders.pop() {
            let Ok(entries) = fs::read_dir(&folder) else {
                continue;
            };
            for path in entries.flatten().map(|entry| entry.path()) {
                if !path.is_dir() {
                    note(&mut files, path);
                } else if folder == self.directory {
                    folders.push(path);
                }
            }
        }
        files.sort();
        Snapshot(files)
    }

    #[cfg(test)]
    pub(super) fn with_definitions(definitions: Vec<Definition>) -> Self {
        Self {
            index: definitions
                .iter()
                .enumerate()
                .map(|(index, definition)| (definition.name.to_lowercase(), index))
                .collect(),
            stems: unique_stems(&definitions),
            definitions,
            ..Self::default()
        }
    }

    pub fn definition(&self, name: &str) -> Option<(usize, &Definition)> {
        let index = *self.index.get(&name.to_lowercase())?;
        Some((index, &self.definitions[index]))
    }

    /// The variant EDI plays for a device that selected `selected`: that
    /// variant when the scene has it, else the scene's first one.
    pub fn slice(&self, definition: usize, selected: &str) -> Option<(&str, &Slice)> {
        if selected == MUTED_VARIANT || selected.is_empty() {
            return None;
        }
        if let Some(((_, variant), slice)) = self
            .slices
            .get_key_value(&(definition, selected.to_owned()))
        {
            return Some((variant.as_str(), slice));
        }
        self.variants.iter().find_map(|variant| {
            self.slices
                .get(&(definition, variant.clone()))
                .map(|slice| (variant.as_str(), slice))
        })
    }

    pub fn default_variant(&self) -> Option<&str> {
        self.variants.first().map(String::as_str)
    }

    fn read_slices(&mut self, files: &[Asset], scripts: &mut BTreeMap<PathBuf, Option<Script>>) {
        let mut variants = Vec::new();
        for (index, definition) in self.definitions.iter().enumerate() {
            for asset in files
                .iter()
                .filter(|asset| asset.name == definition.file_name)
            {
                let script = scripts
                    .entry(asset.path.clone())
                    .or_insert_with(|| read_script(&asset.path))
                    .as_ref();
                let Some(actions) = script.and_then(|script| slice(&script.actions, definition))
                else {
                    continue;
                };
                if !variants.contains(&asset.variant) {
                    variants.push(asset.variant.clone());
                }
                self.slices
                    .entry((index, asset.variant.clone()))
                    .or_default()
                    .insert(asset.axis, actions);
            }
        }
        self.variants = variants;
    }

    /// Writes one scene's scripts for `variant` into `directory`, named so
    /// the player's script search pairs each axis with the main script.
    /// `intensity` scales the stroke the way EDI lowers a device's maximum.
    pub fn write_slice(
        &self,
        definition: usize,
        variant: &str,
        intensity: u8,
        directory: &Path,
    ) -> io::Result<Option<PathBuf>> {
        let Some((variant, slice)) = self.slice(definition, variant) else {
            return Ok(None);
        };
        let directory = directory.join(file_safe(variant));
        fs::create_dir_all(&directory)?;
        let stem = &self.stems[definition];
        let main = directory.join(format!("{stem}.funscript"));
        remove_scene_scripts(&directory, stem)?;
        let empty = Vec::new();
        for axis in EdiAxis::ALL {
            let actions = match (slice.get(&axis), axis) {
                (Some(actions), _) => actions,
                // Every scene gets a main script, so the axes have a file
                // to pair with and the stroke holds still.
                (None, EdiAxis::Default) => &empty,
                (None, _) => continue,
            };
            let path = match axis.suffix() {
                Some(suffix) => directory.join(format!("{stem}.{suffix}.funscript")),
                None => main.clone(),
            };
            let actions: Vec<_> = actions
                .iter()
                .map(|action| {
                    serde_json::json!({
                        "at": action.at,
                        "pos": written_position(action.pos, axis, intensity),
                    })
                })
                .collect();
            let script = serde_json::json!({
                "version": "1.0",
                "inverted": false,
                "range": 100,
                "actions": actions,
                "metadata": { "title": self.definitions[definition].name },
            });
            fs::write(
                &path,
                serde_json::to_vec(&script).map_err(io::Error::other)?,
            )?;
        }
        Ok(Some(main))
    }

    /// Every scene's scripts for `variant`, as the player reads the files
    /// that [`Gallery::write_slice`] writes, so outputs can prepare them
    /// before the game asks for a scene. Empty for the muted variant.
    pub fn catalog(&self, variant: &str, intensity: u8) -> ScriptCatalog {
        let scenes = self
            .definitions
            .iter()
            .enumerate()
            .map(|(definition, scene)| {
                let scripts =
                    self.slice(definition, variant)
                        .map(|(_, slice)| {
                            slice
                                .iter()
                                .filter(|(_, actions)| actions.len() >= 2)
                                .map(|(&axis, actions)| {
                                    // The reader skips points before zero.
                                    let frames = actions
                                        .iter()
                                        .filter(|action| action.at >= 0)
                                        .map(|action| {
                                            Keyframe::new(
                                                action.at as f64 / 1000.0,
                                                (written_position(action.pos, axis, intensity)
                                                    / 100.0)
                                                    .clamp(0.0, 1.0),
                                            )
                                        });
                                    (
                                        Arc::from(axis.suffix().unwrap_or("")),
                                        Arc::new(Keyframes::from_frames(frames)),
                                    )
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                CatalogScene {
                    scripts,
                    duration: scene.duration().max(0) as f64 / 1000.0,
                    looped: scene.looped && scene.duration() > 0,
                }
            })
            .collect();
        ScriptCatalog { scenes }
    }
}

/// A position as `write_slice` writes it. `intensity` scales the stroke the
/// way EDI lowers a device's maximum.
fn written_position(position: f64, axis: EdiAxis, intensity: u8) -> f64 {
    let scale = if axis == EdiAxis::Default {
        f64::from(intensity.min(100)) / 100.0
    } else {
        1.0
    };
    (position * scale * 100.0).round() / 100.0
}

/// Removes the scripts written earlier under `stem`, possibly by another
/// gallery with a scene of the same name, so the player cannot pair their
/// axes with this scene's main script.
fn remove_scene_scripts(directory: &Path, stem: &str) -> io::Result<()> {
    let main = format!("{stem}.funscript");
    let prefix = format!("{}.", stem.to_lowercase());
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        // Stems contain no dots: this matches `{stem}.funscript` in any
        // case and `{stem}.{axis}.funscript`.
        let lower = name.to_lowercase();
        if name == main || !lower.starts_with(&prefix) || !lower.ends_with(".funscript") {
            continue;
        }
        match fs::remove_file(entry.path()) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }
    Ok(())
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct ConfigFile {
    gallery: GallerySection,
    edi: EdiSection,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct GallerySection {
    gallery_path: Option<String>,
    generate_definition_from_chapters: Option<bool>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct EdiSection {
    filler: Option<bool>,
    gallery: Option<bool>,
    reactive: Option<bool>,
}

impl ConfigFile {
    fn gallery_directory(&self, config: &Path) -> PathBuf {
        let base = config.parent().unwrap_or(Path::new("."));
        let relative = self
            .gallery
            .gallery_path
            .as_deref()
            .map(str::trim)
            .filter(|path| !path.is_empty())
            .unwrap_or("./");
        resolve_windows_path(base, relative)
    }

    fn types(&self) -> Types {
        Types {
            filler: self.edi.filler.unwrap_or(true),
            gallery: self.edi.gallery.unwrap_or(true),
            reaction: self.edi.reactive.unwrap_or(true),
        }
    }

    fn chapter_definitions(&self) -> bool {
        self.gallery
            .generate_definition_from_chapters
            .unwrap_or(true)
    }
}

/// The gallery folder an `EdiConfig.json` names.
pub fn config_gallery(config: &Path) -> Option<PathBuf> {
    read_config(config)
        .ok()
        .map(|file| file.gallery_directory(config))
}

fn read_config(path: &Path) -> Result<ConfigFile, GalleryError> {
    let text = fs::read_to_string(path)?;
    serde_json::from_str(&strip_bom(&text)).map_err(|error| GalleryError::Config(error.to_string()))
}

fn strip_bom(text: &str) -> String {
    text.strip_prefix('\u{feff}').unwrap_or(text).to_owned()
}

/// Resolves a path written on Windows against `base`. Galleries ship paths
/// such as `.\Gallery`; each part matches an existing entry without case.
pub fn resolve_windows_path(base: &Path, path: &str) -> PathBuf {
    let normalized = path.replace('\\', "/");
    let is_drive = normalized.as_bytes().get(1) == Some(&b':');
    if normalized.starts_with('/') && Path::new(&normalized).exists() {
        return PathBuf::from(normalized);
    }
    let mut resolved = base.to_path_buf();
    if is_drive {
        // A drive path from another machine: keep only its last part.
        return normalized
            .rsplit('/')
            .find(|part| !part.is_empty())
            .map_or(resolved.clone(), |part| {
                child_ignoring_case(&resolved, part)
            });
    }
    for part in normalized.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                resolved.pop();
            }
            part => resolved = child_ignoring_case(&resolved, part),
        }
    }
    resolved
}

fn child_ignoring_case(directory: &Path, name: &str) -> PathBuf {
    let exact = directory.join(name);
    if exact.exists() {
        return exact;
    }
    fs::read_dir(directory)
        .ok()
        .and_then(|entries| {
            entries
                .flatten()
                .find(|entry| {
                    entry
                        .file_name()
                        .to_string_lossy()
                        .eq_ignore_ascii_case(name)
                })
                .map(|entry| entry.path())
        })
        .unwrap_or(exact)
}

pub fn find_file(directory: &Path, name: &str) -> Option<PathBuf> {
    let path = child_ignoring_case(directory, name);
    path.is_file().then_some(path)
}

#[derive(Clone, Debug)]
struct Asset {
    path: PathBuf,
    name: String,
    variant: String,
    axis: EdiAxis,
    looped: Option<bool>,
    kind: Option<DefinitionKind>,
}

/// The parts EDI reads from a funscript file name:
/// `name[.variant] [loop|nonLoop] [Gallery|Filler|Reaction]`.
struct NameParts<'a> {
    name: &'a str,
    variant: Option<&'a str>,
    looped: Option<bool>,
    kind: Option<DefinitionKind>,
}

fn strip_tag(text: &str) -> Option<(&str, &str)> {
    let inner = text.strip_suffix(']')?;
    let open = inner.rfind('[')?;
    Some((text[..open].trim_end(), &inner[open + 1..]))
}

fn name_parts(stem: &str) -> NameParts<'_> {
    let mut rest = stem;
    let mut kind = None;
    let mut looped = None;
    if let Some((before, tag)) = strip_tag(rest)
        && let Some(parsed) = DefinitionKind::parse(tag)
    {
        kind = Some(parsed);
        rest = before;
    }
    if let Some((before, tag)) = strip_tag(rest) {
        if tag.eq_ignore_ascii_case("loop") {
            looped = Some(true);
            rest = before;
        } else if tag.eq_ignore_ascii_case("nonloop") {
            looped = Some(false);
            rest = before;
        }
    }
    let (name, variant) = match rest.rsplit_once('.') {
        Some((name, variant)) if !variant.is_empty() && !variant.contains(['[', ']']) => {
            (name, Some(variant.trim()))
        }
        _ => (rest, None),
    };
    NameParts {
        name,
        variant,
        looped,
        kind,
    }
}

/// Funscripts in the gallery folder and its direct subfolders, whose names
/// are variants.
fn funscript_files(directory: &Path) -> io::Result<Vec<Asset>> {
    let mut found = Vec::new();
    let mut folders = vec![(directory.to_path_buf(), None)];
    let mut entries: Vec<_> = fs::read_dir(directory)?
        .flatten()
        .map(|entry| entry.path())
        .collect();
    entries.sort();
    for path in &entries {
        if path.is_dir() {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned());
            folders.push((path.clone(), name));
        }
    }
    for (folder, folder_variant) in folders {
        let Ok(entries) = fs::read_dir(&folder) else {
            continue;
        };
        let mut paths: Vec<_> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.is_file()
                    && path
                        .extension()
                        .is_some_and(|extension| extension.eq_ignore_ascii_case("funscript"))
            })
            .collect();
        paths.sort();
        for path in paths {
            let Some(stem) = path
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
            else {
                continue;
            };
            let parts = name_parts(&stem);
            let axis = stem
                .rsplit('.')
                .next()
                .and_then(EdiAxis::parse)
                .unwrap_or(EdiAxis::Default);
            let variant = parts
                .variant
                .filter(|variant| EdiAxis::parse(variant).is_none())
                .map(str::to_owned)
                .or_else(|| folder_variant.clone())
                .unwrap_or_else(|| DEFAULT_VARIANT.to_owned());
            found.push(Asset {
                name: parts.name.to_owned(),
                variant,
                axis,
                looped: parts.looped,
                kind: parts.kind,
                path,
            });
        }
    }
    Ok(found)
}

#[derive(Debug)]
struct Script {
    actions: Vec<Action>,
    chapters: Vec<(String, String, String)>,
}

#[derive(Deserialize)]
struct ScriptFile {
    #[serde(default)]
    actions: Vec<ActionFile>,
    #[serde(default)]
    metadata: Option<MetadataFile>,
}

#[derive(Deserialize)]
struct ActionFile {
    at: f64,
    pos: f64,
}

#[derive(Deserialize)]
struct MetadataFile {
    #[serde(default)]
    chapters: Vec<ChapterFile>,
}

#[derive(Deserialize)]
struct ChapterFile {
    #[serde(default)]
    name: String,
    #[serde(default, rename = "startTime")]
    start: String,
    #[serde(default, rename = "endTime")]
    end: String,
}

fn read_script(path: &Path) -> Option<Script> {
    let text = fs::read_to_string(path).ok()?;
    let file: ScriptFile = serde_json::from_str(&strip_bom(&text)).ok()?;
    let mut actions: Vec<_> = file
        .actions
        .into_iter()
        .filter(|action| action.at.is_finite() && action.pos.is_finite())
        .map(|action| Action {
            at: action.at as i64,
            pos: action.pos.clamp(0.0, 100.0),
        })
        .collect();
    actions.sort_by_key(|action| action.at);
    Some(Script {
        actions,
        chapters: file
            .metadata
            .map(|metadata| {
                metadata
                    .chapters
                    .into_iter()
                    .map(|chapter| (chapter.name, chapter.start, chapter.end))
                    .collect()
            })
            .unwrap_or_default(),
    })
}

/// One definition's actions as EDI plays them: the actions within its time
/// span, repaired into a seamless loop when it loops, shifted to start at
/// zero and held until its end.
fn slice(actions: &[Action], definition: &Definition) -> Option<Vec<Action>> {
    let (start, end) = (definition.start, definition.end);
    let mut selected: Vec<Action> = actions
        .iter()
        .filter(|action| action.at >= start && action.at <= end)
        .copied()
        .collect();
    if selected.is_empty() {
        return None;
    }
    let (first, last) = (selected[0], selected[selected.len() - 1]);
    if definition.looped && !(first.at == start && last.at == end && first.pos == last.pos) {
        if (first.at - start).abs() > LOOP_TOLERANCE {
            let previous = actions
                .iter()
                .rev()
                .find(|action| action.at < start && start - action.at <= LOOP_TOLERANCE);
            selected.insert(
                0,
                Action {
                    at: start,
                    pos: previous.map_or(first.pos, |action| action.pos),
                },
            );
        } else {
            selected[0].at = start;
        }
        let last = selected[selected.len() - 1];
        if (last.at - end).abs() > LOOP_TOLERANCE {
            let next = actions
                .iter()
                .find(|action| action.at > end && action.at - end <= LOOP_TOLERANCE);
            selected.push(Action {
                at: end,
                pos: next.map_or(last.pos, |action| action.pos),
            });
        } else if let Some(last) = selected.last_mut() {
            last.at = end;
        }
        let first = selected[0].pos;
        if let Some(last) = selected.last_mut() {
            last.pos = first;
        }
    }
    for action in &mut selected {
        action.at -= start;
    }
    let duration = definition.duration();
    selected.retain(|action| action.at <= duration);
    if let Some(&last) = selected.last()
        && last.at != duration
    {
        selected.push(Action {
            at: duration,
            pos: last.pos,
        });
    }
    Some(selected)
}

/// EDI times are milliseconds, or a .NET TimeSpan such as `00:01:02.500`
/// when they contain a colon or a period.
pub fn parse_time(text: &str) -> Option<i64> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if !text.contains([':', '.']) {
        return text.parse().ok();
    }
    let negative = text.starts_with('-');
    let text = text.trim_start_matches('-');
    let (days, clock) = match text.split_once(':') {
        Some((head, rest)) => match head.split_once('.') {
            Some((days, hours)) => (days.parse::<i64>().ok()?, format!("{hours}:{rest}")),
            None => (0, text.to_owned()),
        },
        // `d.hh` without a colon.
        None => {
            let (days, hours) = text.split_once('.')?;
            return Some(
                days.parse::<i64>().ok()? * 86_400_000 + hours.parse::<i64>().ok()? * 3_600_000,
            );
        }
    };
    let mut parts = clock.split(':');
    let hours: i64 = parts.next()?.parse().ok()?;
    let minutes: i64 = parts.next()?.parse().ok()?;
    let (seconds, fraction) = match parts.next() {
        Some(seconds) => match seconds.split_once('.') {
            Some((seconds, fraction)) => (seconds.parse::<i64>().ok()?, fraction),
            None => (seconds.parse::<i64>().ok()?, ""),
        },
        None => (0, ""),
    };
    if parts.next().is_some() || hours > 23 || minutes > 59 || seconds > 59 {
        return None;
    }
    if !fraction.bytes().all(|byte| byte.is_ascii_digit()) || fraction.len() > 7 {
        return None;
    }
    let ticks = format!("{fraction:0<7}").parse::<i64>().ok()?;
    let milliseconds = ((days * 24 + hours) * 60 + minutes) * 60_000
        + seconds * 1000
        + (ticks as f64 / 10_000.0).round() as i64;
    Some(if negative {
        -milliseconds
    } else {
        milliseconds
    })
}

/// RFC 4180 records: quoted fields may hold commas, quotes and line breaks.
fn csv_records(text: &str) -> Vec<Vec<String>> {
    let mut records = Vec::new();
    let mut record = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(character) = chars.next() {
        match (quoted, character) {
            (true, '"') if chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            (true, '"') => quoted = false,
            (true, character) => field.push(character),
            (false, '"') if field.is_empty() => quoted = true,
            (false, ',') => record.push(std::mem::take(&mut field)),
            (false, '\r') => {}
            (false, '\n') => {
                record.push(std::mem::take(&mut field));
                if record.iter().any(|field| !field.is_empty()) {
                    records.push(std::mem::take(&mut record));
                } else {
                    record.clear();
                }
            }
            (false, character) => field.push(character),
        }
    }
    if !field.is_empty() || !record.is_empty() {
        record.push(field);
        records.push(record);
    }
    records
}

fn parse_definitions(text: &str) -> Result<Vec<Definition>, GalleryError> {
    let mut records = csv_records(text).into_iter();
    let Some(header) = records.next() else {
        return Ok(Vec::new());
    };
    let column = |name: &str| {
        header
            .iter()
            .position(|field| field.trim().eq_ignore_ascii_case(name))
    };
    let missing = |name: &str| GalleryError::Definition {
        line: 1,
        message: format!("the header has no {name} column"),
    };
    let columns = ["Name", "FileName", "StartTime", "EndTime", "Type", "Loop"]
        .map(|name| column(name).ok_or_else(|| missing(name)));
    let [name, file, start, end, kind, looped] = columns;
    let (name, file, start, end, kind, looped) = (name?, file?, start?, end?, kind?, looped?);
    let description = column("Description");
    let mut definitions: Vec<Definition> = Vec::new();
    for (index, record) in records.enumerate() {
        let line = index + 2;
        let field = |column: usize| record.get(column).map_or("", String::as_str);
        let error = |message: String| GalleryError::Definition { line, message };
        let definition = Definition {
            name: field(name).to_owned(),
            file_name: field(file).trim().to_owned(),
            start: parse_time(field(start))
                .ok_or_else(|| error(format!("invalid StartTime {:?}", field(start))))?,
            end: parse_time(field(end))
                .ok_or_else(|| error(format!("invalid EndTime {:?}", field(end))))?,
            kind: DefinitionKind::parse(field(kind))
                .ok_or_else(|| error(format!("invalid Type {:?}", field(kind))))?,
            looped: field(looped).trim().eq_ignore_ascii_case("true"),
            // EDI reports an empty cell as "", and null only without the column.
            description: description.map(|column| field(column).trim().to_owned()),
        };
        if definitions
            .iter()
            .any(|known| known.name.eq_ignore_ascii_case(&definition.name))
        {
            return Err(error(format!("{:?} is defined twice", definition.name)));
        }
        definitions.push(definition);
    }
    Ok(definitions)
}

/// Definitions EDI derives without `Definitions.csv`: one per OFS chapter,
/// otherwise one per script, named by the file.
fn generate_definitions(
    files: &[Asset],
    from_chapters: bool,
    scripts: &mut BTreeMap<PathBuf, Option<Script>>,
) -> Vec<Definition> {
    let mut seen_files = BTreeSet::new();
    let mut definitions: Vec<Definition> = Vec::new();
    for asset in files {
        let file_name = asset.path.file_name().map(|name| name.to_os_string());
        if !seen_files.insert(file_name) {
            continue;
        }
        let Some(script) = scripts
            .entry(asset.path.clone())
            .or_insert_with(|| read_script(&asset.path))
            .as_ref()
        else {
            continue;
        };
        let kind = asset.kind.unwrap_or(DefinitionKind::Gallery);
        let looped = asset.looped.unwrap_or(true);
        if from_chapters && !script.chapters.is_empty() {
            for (chapter, start, end) in &script.chapters {
                // EDI drops anything after a chapter name's last period.
                let chapter = chapter
                    .rsplit_once('.')
                    .map_or(chapter.as_str(), |(name, _)| name);
                let parts = name_parts(chapter);
                let (Some(start), Some(end)) = (parse_time(start), parse_time(end)) else {
                    continue;
                };
                definitions.push(Definition {
                    name: match parts.variant {
                        Some(variant) => format!("{}.{variant}", parts.name),
                        None => parts.name.to_owned(),
                    },
                    kind: parts.kind.unwrap_or(kind),
                    file_name: asset.name.clone(),
                    start,
                    end,
                    looped: parts.looped.unwrap_or(looped),
                    description: None,
                });
            }
        } else if let Some(last) = script.actions.iter().map(|action| action.at).max() {
            definitions.push(Definition {
                name: asset.name.clone(),
                kind,
                file_name: asset.name.clone(),
                start: 0,
                end: last,
                looped,
                description: None,
            });
        }
    }
    let mut seen = BTreeSet::new();
    definitions.retain(|definition| seen.insert(definition.name.clone()));
    definitions
}

/// File names for each definition, made unique case-insensitively.
fn unique_stems(definitions: &[Definition]) -> Vec<String> {
    let mut seen = BTreeSet::new();
    definitions
        .iter()
        .enumerate()
        .map(|(index, definition)| {
            let stem = file_safe(&definition.name);
            if seen.insert(stem.to_lowercase()) {
                stem
            } else {
                let stem = format!("{stem}-{index}");
                seen.insert(stem.to_lowercase());
                stem
            }
        })
        .collect()
}

/// Keeps file names portable: no separators, dots or control characters.
pub fn file_safe(name: &str) -> String {
    let safe: String = name
        .chars()
        .map(|character| {
            if character.is_alphanumeric() || matches!(character, '-' | '_' | ' ') {
                character
            } else {
                '_'
            }
        })
        .take(80)
        .collect();
    if safe.trim().is_empty() {
        "scene".into()
    } else {
        safe
    }
}

/// Whether `directory` is a game's `Gallery` folder that CubiLink synced its
/// scripts into. CubiLink plays them through any EDI server and writes no
/// `EdiConfig.json` or `Definitions.csv`, so each script names a scene.
pub fn is_cubilink_gallery(directory: &Path) -> bool {
    directory
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("gallery"))
        && child_ignoring_case(directory, CUBILINK_FOLDER).is_dir()
}

/// Folders a dropped game may keep its gallery in, closest first.
pub fn find_gallery(root: &Path) -> Option<PathBuf> {
    // CubiLink's own folder, or a script in it, is a variant of the gallery
    // around it.
    if root.is_dir()
        && root
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case(CUBILINK_FOLDER))
        && let Some(gallery) = root.parent()
        && is_cubilink_gallery(gallery)
    {
        return Some(gallery.to_path_buf());
    }
    if root.is_file() {
        let name = root.file_name()?.to_string_lossy().to_ascii_lowercase();
        if name == CONFIG_FILE.to_ascii_lowercase() {
            return Some(root.to_path_buf());
        }
        if name == DEFINITIONS_FILE.to_ascii_lowercase()
            || name == AUTO_DEFINITIONS_FILE.to_ascii_lowercase()
        {
            return root.parent().map(Path::to_path_buf);
        }
        return find_gallery(root.parent()?);
    }
    // Breadth first, so the game's own Edi folder wins over nested copies.
    let mut queue = std::collections::VecDeque::from([(root.to_path_buf(), 0)]);
    let mut definitions = None;
    let mut visited = 0;
    while let Some((directory, depth)) = queue.pop_front() {
        visited += 1;
        if visited > 4000 {
            break;
        }
        if let Some(config) = find_file(&directory, CONFIG_FILE) {
            return Some(config);
        }
        if definitions.is_none()
            && (find_file(&directory, DEFINITIONS_FILE).is_some()
                || is_cubilink_gallery(&directory))
        {
            definitions = Some(directory.clone());
        }
        if depth >= 5 {
            continue;
        }
        let Ok(entries) = fs::read_dir(&directory) else {
            continue;
        };
        let mut children: Vec<_> = entries
            .flatten()
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
            .map(|entry| entry.path())
            .filter(|path| !skipped_folder(path))
            .collect();
        // Folders named like EDI's come first at each level.
        children.sort_by_key(|path| {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            (!matches!(name.as_str(), "edi" | "gallery"), name)
        });
        queue.extend(children.into_iter().map(|path| (path, depth + 1)));
    }
    definitions
}

fn skipped_folder(path: &Path) -> bool {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    name.starts_with('.')
        || matches!(
            name.as_str(),
            "pfx" | "shadercache" | "compatdata" | "node_modules" | "monobleedingedge"
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, text: &str) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, text)
    }

    #[test]
    fn times_accept_milliseconds_and_dotnet_time_spans() {
        assert_eq!(parse_time("1500"), Some(1500));
        assert_eq!(parse_time("00:01:02.5"), Some(62_500));
        assert_eq!(parse_time("01:02"), Some(3_720_000));
        assert_eq!(parse_time("1.00:00:01"), Some(86_401_000));
        assert_eq!(parse_time("00:00:00.0004"), Some(0));
        assert_eq!(parse_time("1.5"), Some(86_400_000 + 5 * 3_600_000));
        assert_eq!(parse_time("x"), None);
        assert_eq!(parse_time(""), None);
    }

    #[test]
    fn file_names_carry_variant_loop_and_type_tags() {
        let parts = name_parts("scene.handy1 [nonLoop] [Filler]");
        assert_eq!(parts.name, "scene");
        assert_eq!(parts.variant, Some("handy1"));
        assert_eq!(parts.looped, Some(false));
        assert_eq!(parts.kind, Some(DefinitionKind::Filler));
        let parts = name_parts("scene.intense.twist");
        assert_eq!(
            (parts.name, parts.variant),
            ("scene.intense", Some("twist"))
        );
        assert_eq!(name_parts("scene").variant, None);
    }

    #[test]
    fn loops_snap_or_extend_their_endpoints() {
        let actions = [
            (0, 50.0),
            (950, 10.0),
            (1040, 90.0),
            (1990, 20.0),
            (2100, 70.0),
        ]
        .map(|(at, pos)| Action { at, pos });
        let looped = Definition {
            name: "a".into(),
            kind: DefinitionKind::Gallery,
            file_name: "a".into(),
            start: 1000,
            end: 2000,
            looped: true,
            description: None,
        };
        let sliced = slice(&actions, &looped).unwrap_or_default();
        assert_eq!(
            sliced,
            [(0, 90.0), (1000, 90.0)].map(|(at, pos)| Action { at, pos })
        );
        let once = Definition {
            looped: false,
            start: 900,
            end: 2050,
            ..looped
        };
        let sliced = slice(&actions, &once).unwrap_or_default();
        assert_eq!(sliced.first(), Some(&Action { at: 50, pos: 10.0 }));
        assert_eq!(
            sliced.last(),
            Some(&Action {
                at: 1150,
                pos: 20.0
            })
        );
    }

    #[test]
    fn galleries_read_windows_config_paths_and_variant_folders()
    -> Result<(), Box<dyn std::error::Error>> {
        let root = tempfile::tempdir()?;
        let edi = root.path().join("Edi");
        write(
            &edi.join(CONFIG_FILE),
            "\u{feff}{\"Gallery\":{\"GalleryPath\":\".\\\\gallery\"},\"Edi\":{\"Reactive\":false}}",
        )?;
        write(
            &edi.join("Gallery/definitions.csv"),
            "Name,FileName,StartTime,EndTime,Type,Loop,Description\r\nIntro,scene,0,1000,gallery,TRUE,\"First, then\"\r\nhit,scene,00:00:01,00:00:01.5,reaction,false,\r\n",
        )?;
        let script = |pos: u8| {
            format!(
                "{{\"actions\":[{{\"at\":0,\"pos\":{pos}}},{{\"at\":500,\"pos\":100}},{{\"at\":1000,\"pos\":{pos}}},{{\"at\":1500,\"pos\":0}}]}}"
            )
        };
        write(&edi.join("Gallery/detailed/scene.funscript"), &script(10))?;
        write(
            &edi.join("Gallery/detailed/scene.twist.funscript"),
            &script(40),
        )?;
        write(&edi.join("Gallery/handy1/scene.funscript"), &script(20))?;
        assert_eq!(find_gallery(root.path()), Some(edi.join(CONFIG_FILE)));

        let gallery = Gallery::load(&edi.join(CONFIG_FILE))?;
        assert!(!gallery.types.reaction && gallery.types.gallery);
        assert_eq!(gallery.variants, ["detailed", "handy1"]);
        let (index, intro) = gallery.definition("INTRO").ok_or("missing definition")?;
        assert_eq!(intro.description.as_deref(), Some("First, then"));
        assert!(intro.looped);
        let (_, hit) = gallery.definition("hit").ok_or("missing reaction")?;
        assert_eq!(
            (hit.start, hit.end, hit.kind),
            (1000, 1500, DefinitionKind::Reaction)
        );

        let (variant, slice) = gallery.slice(index, "missing").ok_or("missing slice")?;
        assert_eq!(variant, "detailed");
        assert_eq!(slice.len(), 2);
        assert!(gallery.slice(index, MUTED_VARIANT).is_none());

        let cache = root.path().join("cache");
        let main = gallery
            .write_slice(index, "handy1", 50, &cache)?
            .ok_or("missing script")?;
        let written: serde_json::Value = serde_json::from_slice(&fs::read(&main)?)?;
        assert_eq!(written["actions"][0]["pos"], 10.0);
        assert_eq!(written["actions"][1]["pos"], 50.0);
        let twist = gallery.write_slice(index, "detailed", 100, &cache)?;
        assert!(twist.is_some_and(|main| main.with_extension("twist.funscript").is_file()));

        // The catalog holds exactly what the player reads from those files.
        let catalog = gallery.catalog("handy1", 50);
        assert_eq!(catalog.scenes.len(), gallery.definitions.len());
        let scene = &catalog.scenes[index];
        assert!(scene.looped && (scene.duration - 1.0).abs() < 1e-12);
        let read = rfp_core::script::read_funscript(
            &fs::read_to_string(&main)?,
            &[rfp_core::axis::AxisId::STROKE],
        )?;
        let rfp_core::script::Script::Single(resource) = read else {
            return Err("expected one script".into());
        };
        let (name, keyframes) = scene.scripts.first().ok_or("missing catalog script")?;
        assert_eq!(&**name, "");
        assert_eq!(Some(keyframes), resource.keyframes.as_ref());
        assert!(
            gallery
                .catalog(MUTED_VARIANT, 100)
                .scenes
                .iter()
                .all(|scene| scene.scripts.is_empty())
        );
        Ok(())
    }

    #[test]
    fn a_scene_does_not_keep_axis_scripts_of_another_gallery()
    -> Result<(), Box<dyn std::error::Error>> {
        let root = tempfile::tempdir()?;
        let script = "{\"actions\":[{\"at\":0,\"pos\":0},{\"at\":1000,\"pos\":100}]}";
        let definitions =
            "Name,FileName,StartTime,EndTime,Type,Loop\nIntro,scene,0,1000,gallery,true\n";
        let first = root.path().join("first");
        write(&first.join(DEFINITIONS_FILE), definitions)?;
        write(&first.join("scene.funscript"), script)?;
        write(&first.join("scene.twist.funscript"), script)?;
        let second = root.path().join("second");
        write(
            &second.join(DEFINITIONS_FILE),
            &definitions.replace("Intro", "intro"),
        )?;
        write(&second.join("scene.funscript"), script)?;

        let cache = root.path().join("cache");
        let first = Gallery::load(&first)?;
        let variant = first.default_variant().ok_or("missing variant")?.to_owned();
        let main = first
            .write_slice(0, &variant, 100, &cache)?
            .ok_or("missing script")?;
        let twist = main.with_extension("twist.funscript");
        assert!(twist.is_file());

        // The next game reuses the scene name and the session's cache.
        let second = Gallery::load(&second)?;
        let main = second
            .write_slice(0, &variant, 100, &cache)?
            .ok_or("missing script")?;
        assert!(main.is_file());
        let leftovers: Vec<_> = fs::read_dir(main.parent().ok_or("missing folder")?)?
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.to_lowercase().starts_with("intro."))
            .collect();
        assert_eq!(leftovers, ["intro.funscript"]);
        Ok(())
    }

    #[test]
    fn cubilink_galleries_name_a_scene_after_each_synced_script()
    -> Result<(), Box<dyn std::error::Error>> {
        let root = tempfile::tempdir()?;
        let gallery = root.path().join("Gallery");
        assert_eq!(find_gallery(root.path()), None);
        // CubiLink's "Sync Scripts" writes one script per axis and a list of
        // what it wrote, and no definitions.
        let cubilink = gallery.join(CUBILINK_FOLDER);
        let script = |end: i64| {
            format!("{{\"actions\":[{{\"at\":0,\"pos\":0}},{{\"at\":{end},\"pos\":100}}]}}")
        };
        write(&cubilink.join("Walk_1x.funscript"), &script(1200))?;
        write(&cubilink.join("Walk_1x.roll.funscript"), &script(900))?;
        write(&cubilink.join("Idle.funscript"), &script(3000))?;
        write(
            &cubilink.join(".cubilink-files.txt"),
            "Walk_1x.funscript\r\nWalk_1x.roll.funscript\r\nIdle.funscript",
        )?;
        assert_eq!(find_gallery(root.path()), Some(gallery.clone()));
        assert_eq!(find_gallery(&cubilink), Some(gallery.clone()));
        assert_eq!(
            find_gallery(&cubilink.join("Idle.funscript")),
            Some(gallery.clone())
        );

        let loaded = Gallery::load(&gallery)?;
        let scenes: Vec<_> = loaded
            .definitions
            .iter()
            .map(|definition| (definition.name.as_str(), definition.end, definition.looped))
            .collect();
        assert_eq!(scenes, [("Idle", 3000, true), ("Walk_1x", 1200, true)]);
        assert_eq!(loaded.variants, [CUBILINK_FOLDER]);
        let (index, _) = loaded.definition("walk_1x").ok_or("missing scene")?;
        let (_, slice) = loaded.slice(index, "default").ok_or("missing slice")?;
        assert_eq!(
            slice.keys().copied().collect::<Vec<_>>(),
            [EdiAxis::Default, EdiAxis::Roll]
        );
        Ok(())
    }

    #[test]
    fn snapshots_change_with_the_files_a_reload_reads() -> Result<(), Box<dyn std::error::Error>> {
        let root = tempfile::tempdir()?;
        let script = "{\"actions\":[{\"at\":0,\"pos\":0},{\"at\":1000,\"pos\":100}]}";
        write(&root.path().join("CubiLink/a.funscript"), script)?;
        let gallery = Gallery::load(root.path())?;
        let first = gallery.snapshot();
        assert_eq!(gallery.snapshot(), first);
        write(&root.path().join("CubiLink/b.funscript"), script)?;
        assert_ne!(gallery.snapshot(), first);
        Ok(())
    }

    #[test]
    fn galleries_without_definitions_use_chapters_or_file_names()
    -> Result<(), Box<dyn std::error::Error>> {
        let root = tempfile::tempdir()?;
        write(
            &root.path().join("loop [Filler].funscript"),
            "{\"actions\":[{\"at\":0,\"pos\":0},{\"at\":800,\"pos\":100}]}",
        )?;
        write(
            &root.path().join("chapters.funscript"),
            "{\"actions\":[{\"at\":0,\"pos\":0},{\"at\":3000,\"pos\":100}],\"metadata\":{\"chapters\":[{\"name\":\"one [nonLoop]\",\"startTime\":\"00:00:00.000\",\"endTime\":\"00:00:01.000\"}]}}",
        )?;
        let gallery = Gallery::load(root.path())?;
        let names: Vec<_> = gallery
            .definitions
            .iter()
            .map(|definition| (definition.name.as_str(), definition.kind, definition.looped))
            .collect();
        assert_eq!(
            names,
            [
                ("one", DefinitionKind::Gallery, false),
                ("loop", DefinitionKind::Filler, true)
            ]
        );
        assert_eq!(
            gallery.definition("loop").map(|(_, loop_)| loop_.end),
            Some(800)
        );
        Ok(())
    }
}
