//! Output travel ranges remembered for each media integration.
use super::*;
use crate::app::settings::{
    IntegrationMotionProviders, IntegrationOutputRange, RangeProfile, SourceKind,
};
use rfp_adapters::playback::PlaybackAction;
use rfp_core::playback::{AxisControl, providers::ProviderBank};
use std::collections::BTreeMap;

impl Player {
    fn capture_integration_device_ranges(&self) -> Vec<IntegrationOutputRange> {
        let axes = self.playback.axis_ids();
        self.serial
            .keys()
            .map(|&index| OutputId::serial(index))
            .chain(self.networks.keys().copied())
            .chain(self.recordings.keys().map(|&index| OutputId {
                kind: OutputKind::File,
                index,
            }))
            .chain(self.buttplugs.keys().map(|&index| OutputId {
                kind: OutputKind::Buttplug,
                index,
            }))
            .chain(self.handy_outputs.keys().map(|&index| OutputId {
                kind: OutputKind::Handy,
                index,
            }))
            .filter_map(|id| {
                let output = self.output_entry(id)?;
                Some(IntegrationOutputRange {
                    output: id,
                    axes: axes
                        .iter()
                        .filter_map(|&axis| output.axis_limits(axis).map(|range| (axis, range)))
                        .collect(),
                })
            })
            .collect()
    }

    pub(in crate::app) fn saved_integration_device_ranges(
        &self,
    ) -> BTreeMap<RangeProfile, Vec<IntegrationOutputRange>> {
        let mut profiles = self.integration_device_ranges.clone();
        if self.per_integration_device_range
            && let Some(profile) = self.range_source.clone()
        {
            profiles.insert(profile, self.capture_integration_device_ranges());
        }
        profiles
    }

    fn capture_integration_motion_providers(&self) -> IntegrationMotionProviders {
        self.axes
            .iter()
            .map(|axis| (axis.id, axis.settings.selected_motion_provider.clone()))
            .collect()
    }

    pub(in crate::app) fn saved_integration_motion_providers(
        &self,
    ) -> BTreeMap<RangeProfile, IntegrationMotionProviders> {
        let mut profiles = self.integration_motion_providers.clone();
        if self.per_integration_device_range
            && let Some(profile) = self.range_source.clone()
        {
            profiles.insert(profile, self.capture_integration_motion_providers());
        }
        profiles
    }

    /// Selects the motion providers `profile` last used. An axis it never
    /// saw keeps its provider, and a provider this version does not know is
    /// ignored.
    fn restore_integration_motion_providers(
        &mut self,
        profile: &RangeProfile,
        cx: &mut Context<Self>,
    ) {
        let Some(providers) = self.integration_motion_providers.get(profile).cloned() else {
            return;
        };
        for axis in self.axes.iter().map(|axis| axis.id).collect::<Vec<_>>() {
            let Some(provider) = providers.get(&axis) else {
                continue;
            };
            if provider
                .as_deref()
                .is_some_and(|name| ProviderBank::recognized_name(Some(name)).is_none())
            {
                continue;
            }
            self.playback_command(
                PlaybackAction::AxisControl {
                    axis,
                    control: AxisControl::SelectMotionProvider(provider.clone()),
                },
                cx,
            );
        }
    }

    pub(in crate::app) fn set_per_integration_device_range(
        &mut self,
        enabled: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.per_integration_device_range == enabled {
            return;
        }
        if !enabled {
            self.integration_device_ranges = self.saved_integration_device_ranges();
            self.integration_motion_providers = self.saved_integration_motion_providers();
        }
        self.per_integration_device_range = enabled;
        self.range_source = None;
        if enabled && let Some(source) = self.current_source {
            let profile = self.range_profile(source.kind);
            self.switch_integration_device_ranges(profile, window, cx);
        }
    }

    pub(in crate::app) fn switch_integration_device_ranges(
        &mut self,
        profile: RangeProfile,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.per_integration_device_range || self.range_source.as_ref() == Some(&profile) {
            return;
        }
        self.integration_device_ranges = self.saved_integration_device_ranges();
        self.integration_motion_providers = self.saved_integration_motion_providers();
        let ranges = self
            .integration_device_ranges
            .entry(profile.clone())
            .or_default()
            .clone();
        self.restore_integration_motion_providers(&profile, cx);
        self.range_source = Some(profile);
        for output in ranges {
            for (axis, range) in output.axes {
                self.set_output_range(
                    output.output,
                    axis,
                    RangeAdjustment::bounds(range.minimum, range.maximum),
                    window,
                    cx,
                );
            }
        }
    }
}

impl Player {
    /// The range profile a connection to `source` uses. EDI keeps one for
    /// each game, so every game remembers its own device ranges.
    pub(in crate::app) fn range_profile(&self, source: SourceKind) -> RangeProfile {
        match self.edi.active_game_id() {
            Some(game) if source == SourceKind::Edi => RangeProfile::EdiGame(game.to_owned()),
            _ => RangeProfile::Source(source),
        }
    }
}
