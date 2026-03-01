//! BookmarkCollection insertion from public 1.32.1 (MIT, Yoooi).

use std::ops::Deref;

use super::Bookmark;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bookmarks(Vec<Bookmark>);

impl Bookmarks {
    pub fn with_capacity(capacity: usize) -> Self {
        Self(Vec::with_capacity(capacity))
    }

    pub fn from_bookmarks(bookmarks: impl IntoIterator<Item = Bookmark>) -> Self {
        bookmarks.into_iter().collect()
    }

    pub fn add(&mut self, bookmark: Bookmark) {
        let index = self.index_after(bookmark.position);
        self.0.insert(index, bookmark);
    }

    pub fn index_after(&self, position: f64) -> usize {
        crate::search::index_after(&self.0, position, |bookmark| bookmark.position)
    }

    pub fn index_before(&self, position: f64) -> isize {
        self.index_after(position) as isize - 1
    }
}

impl FromIterator<Bookmark> for Bookmarks {
    fn from_iter<T: IntoIterator<Item = Bookmark>>(iter: T) -> Self {
        let iter = iter.into_iter();
        let mut result = Self::with_capacity(iter.size_hint().0);
        for bookmark in iter {
            result.add(bookmark);
        }
        result
    }
}

impl Deref for Bookmarks {
    type Target = [Bookmark];
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
