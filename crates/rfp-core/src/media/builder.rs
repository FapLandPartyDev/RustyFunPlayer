//! Resource-builder state and native/URI dispatch from public 1.32.1 (MIT, Yoooi).
//!
//! The default resolver preserves the original System.Uri component rules.

use std::{fmt, sync::Arc};

use super::{
    PathType, ResourceInfo,
    path::{FileLocation, PathFlavor, is_blank, parse_file_path_with_directory},
};
use crate::text::ClrString;

/// Only successfully recognized absolute URIs reach this boundary. A declined
/// parse is distinct from a URL that claims its input but has no filename.
#[derive(Clone, Debug)]
pub enum UriLocation {
    File(ClrString),
    Url {
        scheme: ClrString,
        host: ClrString,
        port: i32,
        local_path: ClrString,
    },
}

pub struct ResourceBuilder<C: ?Sized = ()> {
    original: Option<ClrString>,
    modified: Option<ClrString>,
    context: Option<Arc<C>>,
}

impl<C: ?Sized> fmt::Debug for ResourceBuilder<C> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ResourceBuilder")
            .field("original", &self.original)
            .field("modified", &self.modified)
            .field("context", &self.context.as_ref().map(|_| "<opaque>"))
            .finish()
    }
}

impl<C: ?Sized> ResourceBuilder<C> {
    pub fn new(original: Option<ClrString>) -> Self {
        Self {
            original,
            modified: None,
            context: None,
        }
    }

    pub fn with_context(&mut self, context: Option<Arc<C>>) {
        self.context = context;
    }

    pub fn path(&self) -> Option<&ClrString> {
        self.modified.as_ref().or(self.original.as_ref())
    }

    /// Each aggregation starts from the original instance. Null intermediate
    /// values still reach later modifiers; errors leave the prior state intact.
    pub fn with_modifiers<E, M>(&mut self, modifiers: impl IntoIterator<Item = M>) -> Result<(), E>
    where
        M: FnMut(Option<ClrString>) -> Result<Option<ClrString>, E>,
    {
        let Some(original) = self.original.as_ref() else {
            return Ok(());
        };
        let mut modified = Some(original.clone());
        for mut modifier in modifiers {
            modified = modifier(modified)?;
        }
        if !modified
            .as_ref()
            .is_some_and(|value| value.ptr_eq(original))
        {
            self.modified = modified;
        }
        Ok(())
    }

    /// Resolve the original built-in URI and native-path branches. Filesystem
    /// state, CWD and culture remain explicit inputs to the deterministic core.
    pub fn build(
        &self,
        flavor: PathFlavor,
        directory: &ClrString,
        negative_sign: &ClrString,
        file_exists: impl FnMut(&ClrString) -> bool,
    ) -> Option<ResourceInfo<C>> {
        self.build_with_uri_resolver(
            flavor,
            directory,
            negative_sign,
            |path| super::uri::resource::resolve(path, flavor),
            file_exists,
        )
    }

    /// Supply URI components from a registered parser or a controlled oracle
    /// boundary. A claimed empty URL filename still prevents native fallback.
    pub fn build_with_uri_resolver(
        &self,
        flavor: PathFlavor,
        directory: &ClrString,
        negative_sign: &ClrString,
        uri: impl FnMut(&ClrString) -> Option<UriLocation>,
        file_exists: impl FnMut(&ClrString) -> bool,
    ) -> Option<ResourceInfo<C>> {
        self.resolve(
            flavor,
            || Ok::<_, std::convert::Infallible>(directory.clone()),
            negative_sign,
            uri,
            file_exists,
        )
        .unwrap_or_else(|never| match never {})
    }

    /// Resolve native paths with a fallible live CWD getter. A file URI catches
    /// native path failures before trying the original text; the final native
    /// branch propagates them, matching TryParseUri's original catch boundary.
    pub fn build_with_directory<E>(
        &self,
        flavor: PathFlavor,
        directory: impl FnMut() -> Result<ClrString, E>,
        negative_sign: &ClrString,
        file_exists: impl FnMut(&ClrString) -> bool,
    ) -> Result<Option<ResourceInfo<C>>, E> {
        self.resolve(
            flavor,
            directory,
            negative_sign,
            |path| super::uri::resource::resolve(path, flavor),
            file_exists,
        )
    }

    fn resolve<E>(
        &self,
        flavor: PathFlavor,
        mut directory: impl FnMut() -> Result<ClrString, E>,
        negative_sign: &ClrString,
        mut uri: impl FnMut(&ClrString) -> Option<UriLocation>,
        mut file_exists: impl FnMut(&ClrString) -> bool,
    ) -> Result<Option<ResourceInfo<C>>, E> {
        let Some(path) = self.path() else {
            return Ok(None);
        };
        match uri(path) {
            Some(UriLocation::Url {
                scheme,
                host,
                port,
                local_path,
            }) => {
                let local: Vec<_> = local_path.utf16_units().collect();
                let name = flavor.file_name(&local);
                // This URI claimed its input; an empty filename does not trigger
                // fallback to parsing the original URI text as a file.
                if is_blank(name) {
                    return Ok(None);
                }
                let name_text = if name.len() == local.len() {
                    local_path.clone()
                } else {
                    ClrString::from_utf16(name)
                };
                let mut prefix = &local[..local.len() - name.len()];
                while prefix.last().is_some_and(|&unit| matches!(unit, 47 | 92)) {
                    prefix = &prefix[..prefix.len() - 1];
                }
                let mut source: Vec<_> = scheme.utf16_units().collect();
                source.extend("://".encode_utf16());
                source.extend(host.utf16_units());
                if port != 80 {
                    source.push(b':' as u16);
                    if port < 0 {
                        source.extend(negative_sign.utf16_units());
                    }
                    source.extend(port.unsigned_abs().to_string().encode_utf16());
                }
                source.extend_from_slice(prefix);
                return Ok(Some(self.resource(
                    PathType::URL,
                    FileLocation {
                        source: ClrString::from_utf16(source),
                        name: name_text,
                    },
                )));
            }
            Some(UriLocation::File(local)) => {
                if let Ok(Some(location)) =
                    parse_file_path_with_directory(&local, flavor, &mut directory, &mut file_exists)
                {
                    return Ok(Some(self.resource(PathType::FILE, location)));
                }
                // Unlike an empty URL filename, failure of a file URI's native
                // LocalPath falls through to the original-text file branch.
            }
            None => {}
        }
        Ok(
            parse_file_path_with_directory(path, flavor, directory, file_exists)?
                .map(|location| self.resource(PathType::FILE, location)),
        )
    }

    fn resource(&self, path_type: PathType, location: FileLocation) -> ResourceInfo<C> {
        ResourceInfo {
            path_type,
            original_path: self.original.clone(),
            modified_path: self.modified.clone(),
            source: Some(location.source),
            name: Some(location.name),
            context: self.context.clone(),
        }
    }
}
