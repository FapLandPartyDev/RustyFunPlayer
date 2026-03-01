//! Script data and readers, independent of filesystems and playback clocks.

mod bookmarks;
mod chapters;
pub mod configured;
mod encoding;
pub mod extensions;
pub mod file_pattern;
mod json;
crate::oracle_modules! {
    json_buffer,
    json_lex,
    json_number,
    json_string,
}
pub mod json_reader;
pub mod json_state;
pub mod json_trace;
pub mod matching;
pub mod metadata_format;
pub mod ordering;
pub mod repository;
mod sort;
use crate::number;
mod raw;
mod reader;
pub mod text_reader;
mod timespan;
mod writer;

use std::sync::Arc;

use crate::{axis::AxisId, keyframes::Keyframes, math, text::ClrString};

pub use bookmarks::Bookmarks;
pub use chapters::Chapters;
pub use encoding::decode_text;
pub use reader::{ReadError, read_csv, read_csv_stream, read_funscript};
pub use writer::{ScriptEncoder, ScriptFormat};

#[derive(Clone, Debug)]
pub struct Chapter {
    pub name: Option<ClrString>,
    pub start: f64,
    pub end: f64,
}

impl PartialEq for Chapter {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
            && math::number_eq(self.start, other.start)
            && math::number_eq(self.end, other.end)
    }
}

#[derive(Clone, Debug)]
pub struct Bookmark {
    pub name: Option<ClrString>,
    pub position: f64,
}

impl PartialEq for Bookmark {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name && math::number_eq(self.position, other.position)
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Origin {
    pub name: Option<ClrString>,
    pub source: Option<ClrString>,
}

impl Origin {
    pub fn new(name: Option<&str>, source: Option<&str>) -> Self {
        Self {
            name: name.map(ClrString::from),
            source: source.map(ClrString::from),
        }
    }
}

/// Absence and an empty collection have distinct upstream meanings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Resource {
    pub kind: ResourceKind,
    pub origin: Origin,
    pub keyframes: Option<Arc<Keyframes>>,
    pub chapters: Option<Arc<Chapters>>,
    pub bookmarks: Option<Arc<Bookmarks>>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ResourceKind {
    #[default]
    Script,
    Linked,
}

impl Resource {
    /// The original linked record is a new object sharing all underlying data.
    /// Its runtime kind survives forwarding and subsequent shallow clones.
    pub fn link_to(other: &Self) -> Self {
        Self {
            kind: ResourceKind::Linked,
            ..other.clone()
        }
    }

    pub fn is_linked(&self) -> bool {
        self.kind == ResourceKind::Linked
    }

    /// Original virtual record Equals. A plain record can equal a linked record
    /// while the reverse call is false. Keep this asymmetric CLR behavior out of
    /// Rust's structural PartialEq contract and out of identity-based assignment.
    pub fn clr_equals(&self, other: &Self) -> bool {
        (!self.is_linked() || other.is_linked())
            && self.origin == other.origin
            && self.keyframes == other.keyframes
            && self.chapters == other.chapters
            && self.bookmarks == other.bookmarks
    }
}

/// An empty multi-axis map is still a successful read, but `is_multi_axis` is false.
#[derive(Clone, Debug, PartialEq)]
pub enum Script {
    Single(Resource),
    Multi {
        origin: Origin,
        resources: Vec<(AxisId, Resource)>,
    },
}

impl Script {
    pub fn is_multi_axis(&self) -> bool {
        matches!(self, Self::Multi { resources, .. } if !resources.is_empty())
    }

    pub fn origin(&self) -> &Origin {
        match self {
            Self::Single(resource) => &resource.origin,
            Self::Multi { origin, .. } => origin,
        }
    }

    /// The result retains its origin even when no configured axis matches its resources.
    pub fn with_origin(mut self, origin: Origin) -> Self {
        match &mut self {
            Self::Single(resource) => resource.origin = origin,
            Self::Multi {
                origin: result_origin,
                resources,
            } => {
                for (_, resource) in resources {
                    resource.origin = origin.clone();
                }
                *result_origin = origin;
            }
        }
        self
    }
}
