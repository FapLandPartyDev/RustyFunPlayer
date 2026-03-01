//! Editable device definitions and original public 1.32.1 presets.
//!
//! These are definition values, not the activated device registry or legacy settings importer.
//! Nullable collections/entries retain the original model's distinct clone failures.

use crate::axis::AxisId;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct AxisDefinition {
    pub name: Option<String>,
    pub friendly_name: Option<String>,
    pub funscript_names: Option<Vec<Option<String>>>,
    pub default_value: f64,
    pub enabled: bool,
}

impl Default for AxisDefinition {
    fn default() -> Self {
        Self {
            name: None,
            friendly_name: None,
            funscript_names: Some(Vec::new()),
            default_value: 0.0,
            enabled: false,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct DeviceDefinition {
    pub name: Option<String>,
    pub is_default: bool,
    pub output_precision: i32,
    pub axes: Option<Vec<Option<AxisDefinition>>>,
}

impl Default for DeviceDefinition {
    fn default() -> Self {
        Self {
            name: None,
            is_default: false,
            output_precision: 3,
            axes: Some(Vec::new()),
        }
    }
}

impl AxisDefinition {
    fn clone_definition(&self) -> Result<Self, CloneError> {
        if self.funscript_names.is_none() {
            return Err(CloneError::NullAliases);
        }
        Ok(self.clone())
    }
}

impl DeviceDefinition {
    /// Select axes in original definition order. Disabled entries never inspect
    /// their name; invalid names are omitted and the first admitted duplicate wins.
    /// This borrows definitions, including their alias lists, without cloning them.
    /// Output-format setup and the process-wide one-time registry are separate.
    pub fn active_axes(&self) -> Result<Vec<(AxisId, &AxisDefinition)>, SelectionError> {
        let mut seen = HashSet::new();
        let mut selected = Vec::new();
        for axis in self.axes.as_ref().ok_or(SelectionError::NullAxes)? {
            let axis = axis.as_ref().ok_or(SelectionError::NullAxis)?;
            if !axis.enabled {
                continue;
            }
            let name = axis.name.as_deref().ok_or(SelectionError::NullName)?;
            if let Ok(id) = name.parse::<AxisId>()
                && seen.insert(id)
            {
                // Admitted names contain only ASCII capitals/digits and an
                // optional LF, so OrdinalIgnoreCase equals exact ID equality.
                selected.push((id, axis));
            }
        }
        Ok(selected)
    }

    /// The original Clone(name) creates independent axis/alias collections and
    /// clears IsDefault. Invalid null collections fail in original traversal order.
    pub fn clone_as(&self, name: Option<String>) -> Result<Self, CloneError> {
        let axes = self.axes.as_ref().ok_or(CloneError::NullAxes)?;
        let axes = axes
            .iter()
            .map(|axis| {
                axis.as_ref()
                    .ok_or(CloneError::NullAxis)?
                    .clone_definition()
                    .map(Some)
            })
            .collect::<Result<_, _>>()?;
        Ok(Self {
            name,
            is_default: false,
            output_precision: self.output_precision,
            axes: Some(axes),
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum SelectionError {
    #[error("device axes collection is null")]
    NullAxes,
    #[error("device axes contain a null entry")]
    NullAxis,
    #[error("an enabled axis name is null")]
    NullName,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum CloneError {
    #[error("device axes collection is null")]
    NullAxes,
    #[error("device axes contain a null entry")]
    NullAxis,
    #[error("axis aliases collection is null")]
    NullAliases,
}

fn axis(
    name: &str,
    friendly: &str,
    aliases: &[&str],
    enabled: bool,
    default: f64,
) -> AxisDefinition {
    AxisDefinition {
        name: Some(name.to_owned()),
        friendly_name: Some(friendly.to_owned()),
        funscript_names: Some(
            aliases
                .iter()
                .map(|value| Some((*value).to_owned()))
                .collect(),
        ),
        default_value: default,
        enabled,
    }
}

/// Fresh editable definitions; changing a returned profile never changes another preset.
pub fn presets() -> [DeviceDefinition; 2] {
    const COMMON: [(&str, &str, &[&str]); 6] = [
        ("L0", "Up/Down", &["*", "stroke", "L0", "up"]),
        ("L1", "Forward/Backward", &["surge", "L1", "forward"]),
        ("L2", "Left/Right", &["sway", "L2", "left"]),
        ("R0", "Twist", &["twist", "R0", "yaw"]),
        ("R1", "Roll", &["roll", "R1"]),
        ("R2", "Pitch", &["pitch", "R2"]),
    ];
    [3, 4].map(|precision| {
        let mut axes: Vec<_> = COMMON
            .iter()
            .map(|(name, friendly, aliases)| Some(axis(name, friendly, aliases, true, 0.5)))
            .collect();
        axes.push(Some(axis("V0", "Vibrate", &["vib", "V0"], false, 0.0)));
        if precision == 3 {
            axes.extend([
                Some(axis("V1", "Pump", &["pump", "lube", "V1"], false, 0.0)),
                Some(axis("L3", "Suction", &["suck", "valve", "L3"], false, 0.0)),
            ]);
        } else {
            axes.extend([
                Some(axis("V1", "Pump", &["pump", "V1"], false, 0.0)),
                Some(axis("A0", "Valve", &["valve", "A0"], false, 0.0)),
                Some(axis("A1", "Suction", &["suck", "A1"], false, 0.0)),
                Some(axis("A2", "Lube", &["lube", "A2"], false, 0.0)),
            ]);
        }
        DeviceDefinition {
            name: Some(
                if precision == 3 {
                    "TCode-0.2"
                } else {
                    "TCode-0.3"
                }
                .to_owned(),
            ),
            is_default: true,
            output_precision: precision,
            axes: Some(axes),
        }
    })
}
