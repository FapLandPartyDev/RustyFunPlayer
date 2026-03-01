//! Ordered internal-source playlist and its showable file state.

use std::{
    io::{self, Read},
    path::{Path, PathBuf},
};

use rfp_core::{script::decode_text, text::ordinal};
use serde::{Deserialize, Serialize};

const MAX_PLAYLIST_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PlaylistInput {
    File(PathBuf),
    Paths(Vec<PathBuf>),
}

impl PlaylistInput {
    /// A single .txt path opens a playlist; a multi-file drop is a list.
    pub fn dropped(paths: Vec<PathBuf>) -> Self {
        match paths.as_slice() {
            [path]
                if path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("txt")) =>
            {
                Self::File(path.clone())
            }
            _ => Self::Paths(paths),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlaylistItem {
    pub path: PathBuf,
    pub exists: bool,
}

#[derive(Clone, Debug)]
pub struct Playlist {
    source: Option<PathBuf>,
    items: Vec<PlaylistItem>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Direction {
    Previous,
    Next,
}

impl Playlist {
    pub fn load(input: PlaylistInput) -> io::Result<Self> {
        let (source, paths) = match input {
            PlaylistInput::File(path) => {
                let path = std::path::absolute(path)?;
                let directory = path.parent().unwrap_or(Path::new("/"));
                let paths = match read_playlist(&path) {
                    Ok(contents) => decode_text(&contents)
                        .lines()
                        .filter(|line| !line.is_empty())
                        .map(|name| directory.join(name))
                        .collect(),
                    Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
                    Err(error) => return Err(error),
                };
                (Some(path), paths)
            }
            PlaylistInput::Paths(paths) => (None, paths),
        };
        let items = paths
            .into_iter()
            .filter(|path| {
                path.extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("funscript"))
            })
            .filter_map(|path| std::path::absolute(path).ok())
            .map(|path| {
                let exists = path.is_file();
                PlaylistItem { path, exists }
            })
            .collect();
        Ok(Self { source, items })
    }

    pub fn input(&self) -> PlaylistInput {
        match &self.source {
            Some(source) => PlaylistInput::File(source.clone()),
            None => PlaylistInput::Paths(self.items.iter().map(|item| item.path.clone()).collect()),
        }
    }

    pub fn items(&self) -> &[PlaylistItem] {
        &self.items
    }

    pub fn refresh(&mut self) {
        for item in &mut self.items {
            item.exists = item.path.is_file();
        }
    }

    pub fn remove(&mut self, index: usize) {
        if index < self.items.len() {
            self.items.remove(index);
        }
    }

    /// Retain the current row's identity even when two paths are identical.
    pub fn cleanup(&mut self, current: Option<usize>) -> Option<usize> {
        let mut retained = 0;
        let mut index = 0;
        let mut adjusted = None;
        self.items.retain(|item| {
            if item.exists {
                if Some(index) == current {
                    adjusted = Some(retained);
                }
                retained += 1;
            }
            index += 1;
            item.exists
        });
        adjusted
    }

    pub fn find(&self, query: &str) -> Option<usize> {
        self.find_matching(Some(query), Some(query))
    }

    fn find_matching(&self, name: Option<&str>, path: Option<&str>) -> Option<usize> {
        fn matches(text: &std::ffi::OsStr, query: Option<&str>) -> bool {
            query.is_some_and(|query| {
                ordinal::equals_utf16(text.to_string_lossy().encode_utf16(), query.encode_utf16())
            })
        }
        self.items.iter().position(|item| {
            matches(item.path.as_os_str(), path)
                || item
                    .path
                    .file_name()
                    .is_some_and(|value| matches(value, name))
        })
    }

    /// Shuffle draws from existing files, then resolves the original first
    /// matching playlist row. That row can be an unavailable duplicate.
    pub fn advance(
        &self,
        current: Option<usize>,
        direction: Direction,
        looping: bool,
        shuffle: Option<u64>,
    ) -> Option<usize> {
        let available = |index: usize| self.items.get(index).is_some_and(|item| item.exists);
        if looping && let Some(index) = current.filter(|&index| available(index)) {
            return Some(index);
        }
        if let Some(draw) = shuffle {
            let candidates = self.items.iter().filter(|item| item.exists);
            let count = candidates.clone().count();
            if count == 0 {
                return None;
            }
            let item = candidates.clone().nth((draw % count as u64) as usize)?;
            let name = item.path.file_name().map(std::ffi::OsStr::to_string_lossy);
            return self.find_matching(name.as_deref(), Some(&item.path.to_string_lossy()));
        }
        match direction {
            Direction::Next => (current.map_or(0, |index| index + 1)..self.items.len())
                .find(|&index| available(index)),
            Direction::Previous => (0..current.unwrap_or(self.items.len()).min(self.items.len()))
                .rev()
                .find(|&index| available(index)),
        }
    }
}

fn read_playlist(path: &Path) -> io::Result<Vec<u8>> {
    if !path.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Expected a playlist file",
        ));
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(MAX_PLAYLIST_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_PLAYLIST_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Playlist exceeds 64 MiB",
        ));
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shuffle_samples_all_existing_items_including_the_current_item() -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        let clip = directory.path().join("one.funscript");
        std::fs::write(&clip, b"fixture")?;
        let alternate = directory.path().join("two.funscript");
        let missing = directory.path().join("unavailable.funscript");
        let mut list =
            Playlist::load(PlaylistInput::Paths(vec![clip, missing, alternate.clone()]))?;
        for direction in [Direction::Previous, Direction::Next] {
            assert_eq!(list.advance(Some(0), direction, false, Some(0)), Some(0));
        }
        std::fs::write(&alternate, b"fixture")?;
        list.refresh();
        assert_eq!(
            list.advance(Some(0), Direction::Next, false, Some(1)),
            Some(2)
        );
        assert_eq!(
            list.advance(Some(2), Direction::Previous, false, Some(2)),
            Some(0)
        );
        assert_eq!(
            list.advance(Some(2), Direction::Next, true, Some(2)),
            Some(2)
        );
        assert_eq!(list.advance(Some(2), Direction::Next, false, None), None);
        assert_eq!(list.cleanup(Some(2)), Some(1));
        Ok(())
    }

    #[test]
    fn shuffle_resolves_the_first_matching_row_even_if_unavailable() -> io::Result<()> {
        let folder = tempfile::tempdir()?;
        let first = folder.path().join("shared.funscript");
        let child = folder.path().join("other");
        std::fs::create_dir(&child)?;
        let second = child.join("Shared.funscript");
        std::fs::write(&first, b"first")?;
        std::fs::write(&second, b"second")?;
        let mut list = Playlist::load(PlaylistInput::Paths(vec![first.clone(), second]))?;
        assert_eq!(list.advance(Some(0), Direction::Next, false, None), Some(1));
        assert_eq!(list.advance(None, Direction::Next, false, Some(1)), Some(0));
        std::fs::remove_file(first)?;
        list.refresh();
        assert_eq!(list.advance(None, Direction::Next, false, Some(0)), Some(0));
        assert!(!list.items()[0].exists);
        Ok(())
    }

    #[test]
    fn text_playlist_preserves_order_missing_items_and_its_source() -> io::Result<()> {
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("playlist.txt");
        let content = "\u{feff}Café.FUNSCRIPT\r\nmissing.funscript\r\nignored.jpg\r\n";
        std::fs::write(&path, content)?;
        std::fs::write(directory.path().join("Café.FUNSCRIPT"), b"fixture")?;
        let list = Playlist::load(PlaylistInput::dropped(vec![path.clone()]))?;
        assert_eq!(list.input(), PlaylistInput::File(path));
        assert_eq!(list.items().len(), 2);
        assert!(list.items()[0].exists);
        assert!(!list.items()[1].exists);
        assert_eq!(list.find("CAFÉ.funscript"), Some(0));
        assert_eq!(list.advance(None, Direction::Next, false, None), Some(0));
        Ok(())
    }
}
