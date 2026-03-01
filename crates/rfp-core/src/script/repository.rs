//! Selection from successfully read local-repository candidates, in discovery order.
//! Filesystem enumeration, culture sorting and archive reading precede this boundary.

use std::collections::HashSet;

use crate::{axis::AxisId, text::ClrString};

use super::{
    Resource, Script,
    matching::{NameMatcher, NullScriptName},
};

/// Preserve dictionary insertion order and the distinction between an absent
/// axis and a present axis whose selected resource is null. Resources borrow
/// the original candidates; selection never copies their underlying data.
pub type ScriptSelection<'a> = Vec<(AxisId, Option<&'a Resource>)>;

/// The first nonempty multi-axis result reserves every requested axis, including
/// axes missing from that script. Single-axis candidates cannot fill those null
/// entries. Name matching still runs after reservation and can still fail.
pub fn select_scripts<'a>(
    candidates: &'a [Script],
    axes: &[(AxisId, Vec<Option<ClrString>>)],
    media_name: Option<&ClrString>,
    matcher: &NameMatcher<'_>,
) -> Result<ScriptSelection<'a>, NullScriptName> {
    if axes.is_empty() || candidates.is_empty() {
        return Ok(Vec::new());
    }

    let mut selected = Vec::with_capacity(axes.len());
    let mut assigned = HashSet::with_capacity(axes.len());
    for candidate in candidates {
        if let Script::Multi { resources, .. } = candidate
            && !resources.is_empty()
            && selected.is_empty()
        {
            for (axis, _) in axes {
                if assigned.insert(*axis) {
                    selected.push((
                        *axis,
                        resources
                            .iter()
                            .find(|(id, _)| id == axis)
                            .map(|(_, resource)| resource),
                    ));
                }
            }
        }
    }

    // Distinct and ToLookup use ordinal, case-sensitive string equality, with
    // null accepted as a lookup key. Keep each group's first discovery order.
    let mut names = Vec::new();
    let mut first_resources = Vec::new();
    let mut seen_names = HashSet::new();
    for candidate in candidates.iter().filter(|script| !script.is_multi_axis()) {
        let name = candidate.origin().name.clone();
        if seen_names.insert(name.clone()) {
            names.push(name);
            // TryAdd can only accept the first member of a name group. Later
            // resources cannot replace it, including when this one is null.
            first_resources.push(match candidate {
                Script::Single(resource) => Some(resource),
                Script::Multi { .. } => None,
            });
        }
    }

    for (axis, aliases) in axes {
        matcher.visit_names_for_axis(aliases, &names, media_name, |index| {
            if assigned.insert(*axis) {
                selected.push((*axis, first_resources[index]));
            }
        })?;
    }
    Ok(selected)
}
