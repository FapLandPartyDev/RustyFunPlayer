//! Device profiles used at startup and for live configuration changes.

use std::collections::BTreeMap;

use rfp_core::{
    axis::AxisId,
    device::{self, AxisDefinition, DeviceDefinition},
    text::ordinal,
};
use serde::{Deserialize, Serialize};

use crate::i18n::tr;

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub(super) struct DeviceCatalog {
    selected: Option<String>,
    custom: Vec<DeviceDefinition>,
    unavailable: Vec<DeviceDefinition>,
    enabled: BTreeMap<String, BTreeMap<AxisId, bool>>,
}

#[derive(Debug)]
pub(super) struct Devices {
    built_in: [DeviceDefinition; 3],
    catalog: DeviceCatalog,
}

/// The notice shown while no usable device is selected.
pub(super) fn device_recovery() -> String {
    tr().msg_device_recovery()
}

impl DeviceCatalog {
    pub(super) fn import_original(
        definitions: Vec<DeviceDefinition>,
        selected: Option<String>,
    ) -> Self {
        let presets = device::presets();
        let mut catalog = Self::default();
        for definition in definitions {
            if !definition.is_default {
                catalog.custom.push(definition);
                continue;
            }
            let preset = definition
                .name
                .as_deref()
                .and_then(|name| presets.iter().find(|preset| named(preset, name)));
            if let Some(name) = preset.and_then(|preset| preset.name.clone()) {
                let axes = catalog.enabled.entry(name).or_default();
                for axis in definition.axes.into_iter().flatten().flatten() {
                    if let Some(id) = axis.name.as_deref().and_then(|name| name.parse().ok()) {
                        axes.insert(id, axis.enabled);
                    }
                }
            }
        }
        catalog.selected = if let Some(name) = selected.filter(|name| !name.trim().is_empty()) {
            presets
                .iter()
                .chain(&catalog.custom)
                .find(|definition| named(definition, &name))
                .and_then(|definition| definition.name.clone())
                .or(Some(name))
        } else {
            catalog
                .custom
                .last()
                .and_then(|definition| definition.name.clone())
        };
        catalog
    }

    pub fn devices(self) -> Devices {
        let mut built_in = built_in();
        for device in &mut built_in {
            if let Some(overrides) = device.name.as_ref().and_then(|name| self.enabled.get(name)) {
                for axis in device.axes.iter_mut().flatten().flatten() {
                    if let Some(enabled) = axis
                        .name
                        .as_ref()
                        .and_then(|name| name.parse().ok())
                        .and_then(|id: AxisId| overrides.get(&id))
                    {
                        axis.enabled = *enabled;
                    }
                }
            }
        }
        let mut devices = Devices {
            built_in,
            catalog: Self {
                selected: self.selected,
                custom: Vec::with_capacity(self.custom.len()),
                unavailable: self.unavailable,
                enabled: self.enabled,
            },
        };
        for mut custom in self.custom {
            let is_default = custom.is_default;
            custom.is_default = false;
            devices.rename_shadowed(&mut custom);
            if devices.check(&custom, None).is_ok() {
                devices.catalog.custom.push(custom);
            } else {
                custom.is_default = is_default;
                devices.catalog.unavailable.push(custom);
            }
        }
        if devices.catalog.selected.is_none() {
            devices.catalog.selected = devices.built_in[1].name.clone();
        }
        devices
    }

    pub fn active(&self) -> (DeviceDefinition, bool) {
        let devices = self.clone().devices();
        let selected = devices.selected();
        let explicit_missing = devices
            .catalog
            .selected
            .as_deref()
            .is_some_and(|name| !named(selected, name));
        if !explicit_missing && selected.active_axes().is_ok_and(|axes| !axes.is_empty()) {
            (selected.clone(), false)
        } else {
            let [_, preview] = device::presets();
            (preview, true)
        }
    }
}

impl Devices {
    pub fn catalog(&self) -> DeviceCatalog {
        self.catalog.clone()
    }

    pub fn has_unavailable_profiles(&self) -> bool {
        !self.catalog.unavailable.is_empty()
    }

    /// Profiles saved before the `TCode-0.4` example existed may use its name.
    /// Rename such a profile like a clone, and keep it selected if it was.
    fn rename_shadowed(&mut self, custom: &mut DeviceDefinition) {
        let Some(name) = custom
            .name
            .clone()
            .filter(|name| named(&self.built_in[2], name))
        else {
            return;
        };
        let base = tr().msg_device_clone_name(name.as_str());
        let renamed = std::iter::once(base.clone())
            .chain((2..).map(|number| format!("{base} {number}")))
            .find(|candidate| self.all().all(|device| !named(device, candidate)))
            .unwrap_or(base);
        if self
            .catalog
            .selected
            .as_deref()
            .is_some_and(|selected| named(custom, selected))
        {
            self.catalog.selected = Some(renamed.clone());
        }
        custom.name = Some(renamed);
    }

    pub fn all(&self) -> impl Iterator<Item = &DeviceDefinition> {
        self.built_in.iter().chain(&self.catalog.custom)
    }

    pub fn selected(&self) -> &DeviceDefinition {
        self.catalog
            .selected
            .as_deref()
            .and_then(|name| self.all().find(|definition| named(definition, name)))
            .unwrap_or(&self.built_in[1])
    }

    fn custom_index(&self) -> Option<usize> {
        let name = self.catalog.selected.as_deref()?;
        self.catalog
            .custom
            .iter()
            .position(|definition| named(definition, name))
    }

    pub fn select(&mut self, name: &str) {
        let selection = self
            .all()
            .find(|definition| named(definition, name))
            .and_then(|device| device.name.clone());
        if let Some(name) = selection {
            self.catalog.selected = Some(name);
        }
    }

    fn check(&self, device: &DeviceDefinition, skip: Option<usize>) -> Result<(), String> {
        let name = device
            .name
            .as_deref()
            .filter(|name| !name.trim().is_empty())
            .ok_or_else(|| tr().msg_device_error_name_missing())?;
        if self
            .all()
            .enumerate()
            .any(|(index, definition)| Some(index) != skip && named(definition, name))
        {
            return Err(tr().msg_device_error_name_taken());
        }
        if !(1..=10).contains(&device.output_precision) {
            return Err(tr().msg_device_error_precision_range());
        }
        let axes = device.axes.as_ref().ok_or_else(no_axis_list)?;
        let mut seen = std::collections::BTreeSet::new();
        for axis in axes {
            let axis = axis
                .as_ref()
                .ok_or_else(|| tr().msg_device_error_empty_axis())?;
            let id = axis
                .name
                .as_ref()
                .and_then(|name| name.parse::<AxisId>().ok())
                .filter(|id| id.as_bytes().len() == 2)
                .ok_or_else(|| tr().msg_device_error_axis_id())?;
            if !seen.insert(id) {
                return Err(tr().msg_device_error_axis_duplicate());
            }
            if !(0.0..=1.0).contains(&axis.default_value) {
                return Err(tr().msg_device_error_axis_default_range());
            }
            if axis.funscript_names.is_none() {
                return Err(tr().msg_device_error_no_funscript_names());
            }
        }
        Ok(())
    }

    pub fn insert(&mut self, mut definition: DeviceDefinition) -> Result<(), String> {
        definition.name = definition.name.map(|name| name.trim().to_owned());
        definition.is_default = false;
        self.check(&definition, None)?;
        self.catalog.selected.clone_from(&definition.name);
        self.catalog.custom.push(definition);
        Ok(())
    }

    pub fn clone_as(&mut self, name: String) -> Result<(), String> {
        let clone = self
            .selected()
            .clone_as(Some(name))
            .map_err(|_| tr().msg_device_error_clone_failed())?;
        self.insert(clone)
    }

    pub fn edit(
        &mut self,
        edit: impl FnOnce(&mut DeviceDefinition) -> Result<(), String>,
    ) -> Result<(), String> {
        let index = self
            .custom_index()
            .ok_or_else(|| tr().msg_device_error_clone_to_customize())?;
        let mut next = self.catalog.custom[index].clone();
        edit(&mut next)?;
        self.check(&next, Some(self.built_in.len() + index))?;
        self.catalog.selected.clone_from(&next.name);
        self.catalog.custom[index] = next;
        Ok(())
    }

    pub fn remove(&mut self) {
        if let Some(index) = self.custom_index() {
            self.catalog.custom.remove(index);
            let selected = self
                .all()
                .nth(self.built_in.len() + index)
                .or_else(|| self.all().last())
                .and_then(|device| device.name.clone());
            self.catalog.selected = selected;
        }
    }

    pub fn set_enabled(&mut self, index: usize, enabled: bool) -> Result<(), String> {
        if let Some(name) = self.catalog.selected.as_deref()
            && let Some(device) = self.built_in.iter_mut().find(|device| named(device, name))
        {
            let axis = axis_mut(device, index)?;
            let id = axis
                .name
                .as_ref()
                .and_then(|name| name.parse::<AxisId>().ok())
                .ok_or_else(axis_unavailable)?;
            axis.enabled = enabled;
            self.catalog
                .enabled
                .entry(name.to_owned())
                .or_default()
                .insert(id, enabled);
            return Ok(());
        }
        self.edit(|device| {
            axis_mut(device, index)?.enabled = enabled;
            Ok(())
        })
    }

    pub fn add_axis(&mut self) -> Result<(), String> {
        self.edit(|device| {
            let axes = device.axes.as_mut().ok_or_else(no_axis_list)?;
            let next = (b'A'..=b'Z')
                .flat_map(|letter| (b'0'..=b'9').map(move |digit| [letter, digit]))
                .filter_map(|name| String::from_utf8(name.to_vec()).ok())
                .find(|name| {
                    !axes.iter().flatten().any(|axis| {
                        axis.name
                            .as_ref()
                            .is_some_and(|id| id.eq_ignore_ascii_case(name))
                    })
                })
                .ok_or_else(|| tr().msg_device_error_axes_exhausted())?;
            axes.push(Some(AxisDefinition {
                name: Some(next.clone()),
                funscript_names: Some(vec![Some(next)]),
                ..AxisDefinition::default()
            }));
            Ok(())
        })
    }
}

fn axis_mut(
    definition: &mut DeviceDefinition,
    index: usize,
) -> Result<&mut AxisDefinition, String> {
    definition
        .axes
        .as_mut()
        .and_then(|axes| axes.get_mut(index))
        .and_then(Option::as_mut)
        .ok_or_else(axis_unavailable)
}

/// The error of an edit of an axis that no longer exists.
pub(super) fn axis_unavailable() -> String {
    tr().msg_device_error_axis_unavailable()
}

/// The error of an edit of a device without an axis list.
pub(super) fn no_axis_list() -> String {
    tr().msg_device_error_no_axis_list()
}

/// The original presets, then the `TCode-0.4` example. `TCode-0.3` stays the default.
fn built_in() -> [DeviceDefinition; 3] {
    let [v02, v03] = device::presets();
    [v02, v03, device::tcode_v04_preset()]
}

fn named(definition: &DeviceDefinition, name: &str) -> bool {
    definition.name.as_deref().is_some_and(|candidate| {
        ordinal::equals_utf16(candidate.encode_utf16(), name.encode_utf16())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clone_rename_remove_and_axisless_fallback_preserve_device_order() -> Result<(), String> {
        let mut devices = DeviceCatalog::default().devices();
        assert_eq!(devices.selected().name.as_deref(), Some("TCode-0.3"));
        devices.clone_as("Shared".into())?;
        assert!(devices.clone_as("shared".into()).is_err());
        devices.clone_as("Other".into())?;
        devices.select("shared");
        devices.edit(|device| {
            device.name = Some("Renamed".into());
            device.axes = Some(Vec::new());
            Ok(())
        })?;
        assert_eq!(
            devices.catalog().active().0.name.as_deref(),
            Some("TCode-0.3")
        );
        assert_eq!(devices.selected().name.as_deref(), Some("Renamed"));
        assert!(devices.catalog().active().1);
        devices.add_axis()?;
        devices.edit(|device| {
            let axis = device
                .axes
                .as_mut()
                .and_then(|axes| axes.first_mut())
                .and_then(Option::as_mut)
                .ok_or("missing axis")?;
            axis.enabled = true;
            Ok(())
        })?;
        assert_eq!(
            devices.catalog().active().0.name.as_deref(),
            Some("Renamed")
        );
        assert!(!devices.catalog().active().1);
        devices.remove();
        assert_eq!(devices.selected().name.as_deref(), Some("Other"));
        Ok(())
    }
    #[test]
    fn preset_enabled_axes_survive_json_round_trip() -> Result<(), Box<dyn std::error::Error>> {
        let mut devices = DeviceCatalog::default().devices();
        devices.set_enabled(6, true)?;
        let settings = serde_json::to_vec(&devices.catalog())?;
        let restored: DeviceCatalog = serde_json::from_slice(&settings)?;
        let (active, recovery) = restored.active();
        assert!(!recovery);
        assert_eq!(active.output_precision, 4);
        assert!(
            active
                .active_axes()?
                .iter()
                .any(|(axis, _)| axis.as_bytes() == b"V0")
        );
        Ok(())
    }
    /// `programs.rustyfunplayer.settings.devices.selected` can pick the v0.4
    /// example; without a selection `TCode-0.3` stays the default.
    #[test]
    fn tcode_v04_example_is_built_in_and_selectable() -> Result<(), serde_json::Error> {
        let devices = DeviceCatalog::default().devices();
        let names: Vec<_> = devices
            .all()
            .filter_map(|device| device.name.as_deref())
            .collect();
        assert_eq!(names, ["TCode-0.2", "TCode-0.3", "TCode-0.4"]);
        assert_eq!(devices.selected().name.as_deref(), Some("TCode-0.3"));
        let catalog: DeviceCatalog =
            serde_json::from_value(serde_json::json!({"selected": "TCode-0.4"}))?;
        let (active, recovery) = catalog.active();
        assert!(!recovery);
        assert_eq!(active.name.as_deref(), Some("TCode-0.4"));
        assert!(active.is_default);
        Ok(())
    }

    #[test]
    fn custom_profile_named_like_the_v04_example_is_renamed_and_stays_selected() {
        let custom = |name: &str| DeviceDefinition {
            name: Some(name.into()),
            is_default: false,
            ..device::tcode_v04_preset()
        };
        let catalog = DeviceCatalog {
            selected: Some("TCode-0.4".into()),
            custom: vec![custom("TCode-0.4 (custom)"), custom("TCode-0.4")],
            ..DeviceCatalog::default()
        };
        let devices = catalog.devices();
        assert!(!devices.has_unavailable_profiles());
        let names: Vec<_> = devices
            .all()
            .filter_map(|device| device.name.as_deref())
            .collect();
        assert_eq!(names[3..], ["TCode-0.4 (custom)", "TCode-0.4 (custom) 2"]);
        assert_eq!(
            devices.selected().name.as_deref(),
            Some("TCode-0.4 (custom) 2")
        );
        assert!(!devices.selected().is_default);
    }

    #[test]
    fn preserves_unavailable_selected_profile_without_activating_it() {
        let catalog = DeviceCatalog {
            selected: Some("Broken".into()),
            custom: vec![DeviceDefinition {
                name: Some("Broken".into()),
                output_precision: 0,
                ..DeviceDefinition::default()
            }],
            ..DeviceCatalog::default()
        };
        let devices = catalog.devices();
        assert!(devices.has_unavailable_profiles());
        assert_eq!(devices.all().count(), 3);
        let saved = devices.catalog();
        assert_eq!(saved.selected.as_deref(), Some("Broken"));
        assert_eq!(saved.unavailable[0].output_precision, 0);
        assert!(saved.active().1);
    }
}
