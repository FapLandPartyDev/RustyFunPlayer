//! Media identity used by resource-change and script-reload decisions.
//!
//! Derived from public 1.32.1 MediaResourceInfo.cs (MIT, Yoooi).

use std::{
    any::Any,
    fmt,
    hash::{Hash, Hasher},
    sync::Arc,
};

use crate::text::ClrString;

mod builder;
pub mod modifier;
pub mod path;
pub mod uri;
pub use builder::{ResourceBuilder, UriLocation};

/// Context objects are opaque to the engine and retain their shared identity.
pub type MediaContext = dyn Any + Send + Sync;

/// Keep unknown .NET enum values when crossing the existing plugin boundary.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct PathType(i32);

impl PathType {
    pub const URL: Self = Self(0);
    pub const FILE: Self = Self(1);

    pub const fn from_raw(value: i32) -> Self {
        Self(value)
    }
    pub const fn raw(self) -> i32 {
        self.0
    }
}

pub struct ResourceInfo<C: ?Sized = ()> {
    pub path_type: PathType,
    pub modified_path: Option<ClrString>,
    pub original_path: Option<ClrString>,
    pub source: Option<ClrString>,
    pub name: Option<ClrString>,
    /// Opaque shared context. Identity and lifetime survive resource clones;
    /// equality deliberately does not inspect it.
    pub context: Option<Arc<C>>,
}

impl<C: ?Sized> fmt::Debug for ResourceInfo<C> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ResourceInfo")
            .field("path_type", &self.path_type)
            .field("modified_path", &self.modified_path)
            .field("original_path", &self.original_path)
            .field("source", &self.source)
            .field("name", &self.name)
            .field("context", &self.context.as_ref().map(|_| "<opaque>"))
            .finish()
    }
}

impl<C: ?Sized> ResourceInfo<C> {
    pub fn is_file(&self) -> bool {
        self.path_type == PathType::FILE
    }
    pub fn is_url(&self) -> bool {
        self.path_type == PathType::URL
    }
    pub fn is_modified(&self) -> bool {
        self.modified_path.is_some()
    }
    pub fn path(&self) -> Option<&ClrString> {
        self.modified_path.as_ref().or(self.original_path.as_ref())
    }
}

impl<C: ?Sized> Clone for ResourceInfo<C> {
    fn clone(&self) -> Self {
        Self {
            path_type: self.path_type,
            modified_path: self.modified_path.clone(),
            original_path: self.original_path.clone(),
            source: self.source.clone(),
            name: self.name.clone(),
            context: self.context.clone(),
        }
    }
}

impl<C: ?Sized> PartialEq for ResourceInfo<C> {
    fn eq(&self, other: &Self) -> bool {
        self.source == other.source && self.name == other.name
    }
}

impl<C: ?Sized> Eq for ResourceInfo<C> {}

impl<C: ?Sized> Hash for ResourceInfo<C> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.source.hash(state);
        self.name.hash(state);
    }
}
