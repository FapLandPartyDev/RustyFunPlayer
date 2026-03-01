//! ChapterCollection value and insertion rules from public 1.32.1 (MIT, Yoooi).

use std::ops::Deref;

use super::Chapter;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chapters(Vec<Chapter>);

impl Chapters {
    pub fn with_capacity(capacity: usize) -> Self {
        Self(Vec::with_capacity(capacity))
    }

    pub fn from_chapters(chapters: impl IntoIterator<Item = Chapter>) -> Self {
        chapters.into_iter().collect()
    }

    pub fn add(&mut self, mut chapter: Chapter) -> bool {
        if chapter.start > chapter.end {
            std::mem::swap(&mut chapter.start, &mut chapter.end);
        }
        if self
            .0
            .iter()
            .any(|existing| existing.start >= chapter.start && existing.end <= chapter.end)
        {
            return false;
        }
        let start = self.intersecting(chapter.start);
        let end = self.intersecting(chapter.end);
        if start.is_some() && start == end {
            return false;
        }
        if let Some(start) = start {
            chapter.start = start.end;
        }
        if let Some(end) = end {
            chapter.end = end.start;
        }
        let index = self.index_after(chapter.start);
        self.0.insert(index, chapter);
        true
    }

    fn intersecting(&self, position: f64) -> Option<&Chapter> {
        self.0
            .iter()
            .find(|chapter| position >= chapter.start && position <= chapter.end)
    }

    pub fn find_intersecting(&self, position: f64, epsilon: f64) -> Option<&Chapter> {
        self.intersecting(position).or_else(|| {
            self.0.iter().find(|chapter| {
                position >= chapter.start - epsilon && position <= chapter.end + epsilon
            })
        })
    }

    pub fn index_after(&self, position: f64) -> usize {
        crate::search::index_after(&self.0, position, |chapter| chapter.start)
    }

    pub fn index_before(&self, position: f64) -> isize {
        self.index_after(position) as isize - 1
    }
}

impl FromIterator<Chapter> for Chapters {
    fn from_iter<T: IntoIterator<Item = Chapter>>(iter: T) -> Self {
        let iter = iter.into_iter();
        let mut result = Self::with_capacity(iter.size_hint().0);
        for chapter in iter {
            result.add(chapter);
        }
        result
    }
}

impl Deref for Chapters {
    type Target = [Chapter];
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
