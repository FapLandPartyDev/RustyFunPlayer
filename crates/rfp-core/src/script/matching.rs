//! Complete name-query evaluation from public 1.32.1 DeviceAxisUtils (MIT).
//! The caller supplies the original cached, culture-ordered extension set.

use crate::{
    axis::AxisId,
    media::path::PathFlavor,
    text::{ClrString, ordinal},
};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
#[error("script-name matching dereferenced a null filename")]
pub struct NullScriptName;

#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum NameLookupError {
    #[error("the selected script name is a null dictionary key")]
    NullKey,
    #[error("the selected script name is a duplicate dictionary key")]
    DuplicateKey,
    #[error(transparent)]
    Matching(#[from] NullScriptName),
}

#[derive(Debug)]
pub struct NameMatcher<'a> {
    extensions: &'a [ClrString],
    flavor: PathFlavor,
}

/// The extra text between the media basename and the optional axis suffix.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MediaVariant {
    pub suffix: ClrString,
    pub has_axis_suffix: bool,
}

impl<'a> NameMatcher<'a> {
    /// Ordering determines which overlapping suffix wins. Sorting or refreshing
    /// the cached set belongs to the activated registry/culture boundary.
    pub fn new(extensions: &'a [ClrString], flavor: PathFlavor) -> Self {
        Self { extensions, flavor }
    }

    pub fn media_variant(&self, name: &ClrString, media: &ClrString) -> Option<MediaVariant> {
        let units: Vec<_> = name.utf16_units().collect();
        let media_units: Vec<_> = media.utf16_units().collect();
        let stem = self.stem(&units);
        let media = self.stem(&media_units);
        let (prefix, extra) = stem.split_at_checked(media.len())?;
        if media.is_empty() || !ordinal::equals_utf16(prefix.iter().copied(), media.iter().copied())
        {
            return None;
        }
        if extra.first().is_some_and(|&unit| {
            char::from_u32(u32::from(unit)).is_none_or(|delimiter| {
                !matches!(delimiter, '.' | '_' | '-' | '[' | '(') && !delimiter.is_whitespace()
            })
        }) {
            return None;
        }
        let axis = self
            .extensions
            .iter()
            .find(|extension| ends_with(extra, extension));
        let end = extra.len() - axis.map_or(0, ClrString::utf16_len);
        Some(MediaVariant {
            suffix: ClrString::from_utf16(extra[..end].to_vec()),
            has_axis_suffix: axis.is_some(),
        })
    }

    pub fn base_name_with_extension(
        &self,
        name: Option<&ClrString>,
    ) -> Result<Option<ClrString>, NullScriptName> {
        let Some(name) = name else {
            return if self.extensions.is_empty() {
                Ok(None)
            } else {
                Err(NullScriptName)
            };
        };
        let units: Vec<_> = name.utf16_units().collect();
        let stem = self.stem(&units);
        for extension in self.extensions {
            if ends_with(stem, extension) {
                // Whole nonempty Substring plus String.Concat(x, Empty) keeps
                // the input instance when the supplied cached suffix is empty.
                if extension.utf16_len() == 0 && !stem.is_empty() && stem.len() == units.len() {
                    return Ok(Some(name.clone()));
                }
                let file = self.flavor.file_name(&units);
                let suffix = file
                    .iter()
                    .rposition(|&unit| unit == 46)
                    .filter(|&index| index + 1 != file.len())
                    .map_or(&[][..], |index| &file[index..]);
                let prefix = &stem[..stem.len() - extension.utf16_len()];
                return Ok(Some(ClrString::from_utf16(
                    prefix.iter().chain(suffix).copied().collect::<Vec<_>>(),
                )));
            }
        }
        Ok(Some(name.clone()))
    }

    /// Return source indices in alias/name traversal order, including duplicate
    /// matches. Callers retain the exact original name instances through indices.
    pub fn names_for_axis(
        &self,
        aliases: &[Option<ClrString>],
        names: &[Option<ClrString>],
        media: Option<&ClrString>,
    ) -> Result<Vec<usize>, NullScriptName> {
        let mut result = Vec::new();
        self.visit_names_for_axis(aliases, names, media, |index| result.push(index))?;
        Ok(result)
    }

    /// Repository selection consumes every match synchronously. Visit in source
    /// order without buffering the alias/name cross product.
    pub(crate) fn visit_names_for_axis(
        &self,
        aliases: &[Option<ClrString>],
        names: &[Option<ClrString>],
        media: Option<&ClrString>,
        mut visit: impl FnMut(usize),
    ) -> Result<(), NullScriptName> {
        for alias in aliases {
            let wildcard = alias
                .as_ref()
                .is_some_and(|alias| alias.utf16_units().eq([42]));
            let mut suffix = vec![46];
            suffix.extend(
                alias
                    .as_ref()
                    .into_iter()
                    .flat_map(|alias| alias.utf16_units()),
            );
            let suffix = ClrString::from_utf16(suffix);
            for (index, name) in names.iter().enumerate() {
                let base = self.base_name_with_extension(name.as_ref())?;
                if !self.unnamed(base.as_ref(), media) {
                    continue;
                }
                if wildcard && self.unnamed(name.as_ref(), media) {
                    visit(index);
                } else {
                    let name = name.as_ref().ok_or(NullScriptName)?;
                    let units: Vec<_> = name.utf16_units().collect();
                    if ends_with(self.stem(&units), &suffix) {
                        visit(index);
                    }
                }
            }
        }
        Ok(())
    }

    /// Generic-item lookup after evaluating its name selector. Dictionary keys
    /// are validated before matching, even when this axis has no aliases.
    pub fn names_for_unique_items(
        &self,
        aliases: &[Option<ClrString>],
        names: &[Option<ClrString>],
        media: Option<&ClrString>,
    ) -> Result<Vec<usize>, NameLookupError> {
        let mut keys = HashSet::with_capacity(names.len());
        for name in names {
            let name = name.as_ref().ok_or(NameLookupError::NullKey)?;
            if !keys.insert(name) {
                return Err(NameLookupError::DuplicateKey);
            }
        }
        Ok(self.names_for_axis(aliases, names, media)?)
    }

    pub fn axes_for_script_name<'b>(
        &self,
        axes: impl IntoIterator<Item = (AxisId, &'b [Option<ClrString>])>,
        name: Option<&ClrString>,
    ) -> Result<Vec<AxisId>, NullScriptName> {
        let unnamed = if self.extensions.is_empty() {
            true
        } else {
            let name = name.ok_or(NullScriptName)?;
            let units: Vec<_> = name.utf16_units().collect();
            !self
                .extensions
                .iter()
                .any(|extension| ends_with(self.stem(&units), extension))
        };
        self.axes_for_name_kind(axes, name, unnamed)
    }

    pub fn axes_for_name<'b>(
        &self,
        axes: impl IntoIterator<Item = (AxisId, &'b [Option<ClrString>])>,
        name: Option<&ClrString>,
        media: Option<&ClrString>,
    ) -> Result<Vec<AxisId>, NullScriptName> {
        let base = self.base_name_with_extension(name)?;
        if !self.unnamed(base.as_ref(), media) {
            return Ok(Vec::new());
        }
        self.axes_for_name_kind(axes, name, self.unnamed(name, media))
    }

    pub fn axes_for_name_kind<'b>(
        &self,
        axes: impl IntoIterator<Item = (AxisId, &'b [Option<ClrString>])>,
        name: Option<&ClrString>,
        unnamed: bool,
    ) -> Result<Vec<AxisId>, NullScriptName> {
        let mut result = Vec::new();
        for (axis, aliases) in axes {
            if self.alias_rank(aliases, name, unnamed)?.is_some() {
                result.push(axis);
            }
        }
        Ok(result)
    }

    /// The configured alias order takes precedence over file order for an axis.
    pub fn alias_rank(
        &self,
        aliases: &[Option<ClrString>],
        name: Option<&ClrString>,
        unnamed: bool,
    ) -> Result<Option<usize>, NullScriptName> {
        if aliases.is_empty() {
            return Ok(None);
        }
        if unnamed {
            return Ok(aliases.iter().position(|alias| {
                alias
                    .as_ref()
                    .is_some_and(|alias| alias.utf16_units().eq([42]))
            }));
        }
        let units: Vec<_> = name.ok_or(NullScriptName)?.utf16_units().collect();
        let stem = self.stem(&units);
        Ok(aliases.iter().position(|alias| {
            let suffix = std::iter::once(46).chain(alias.iter().flat_map(ClrString::utf16_units));
            let length = alias.as_ref().map_or(1, |alias| 1 + alias.utf16_len());
            stem.len()
                .checked_sub(length)
                .is_some_and(|start| ordinal::equals_utf16(stem[start..].iter().copied(), suffix))
        }))
    }

    fn unnamed(&self, name: Option<&ClrString>, media: Option<&ClrString>) -> bool {
        match (name, media) {
            (Some(name), Some(media)) => {
                let name: Vec<_> = name.utf16_units().collect();
                let media: Vec<_> = media.utf16_units().collect();
                ordinal::equals_utf16(
                    self.stem(&name).iter().copied(),
                    self.stem(&media).iter().copied(),
                )
            }
            (None, None) => true,
            _ => false,
        }
    }

    fn stem<'b>(&self, units: &'b [u16]) -> &'b [u16] {
        let file = self.flavor.file_name(units);
        &file[..file
            .iter()
            .rposition(|&unit| unit == 46)
            .unwrap_or(file.len())]
    }
}

fn ends_with(input: &[u16], suffix: &ClrString) -> bool {
    let Some(start) = input.len().checked_sub(suffix.utf16_len()) else {
        return false;
    };
    ordinal::equals_utf16(input[start..].iter().copied(), suffix.utf16_units())
}
