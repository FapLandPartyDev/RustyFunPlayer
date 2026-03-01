//! Output travel ranges remembered for each media integration.
use super::*;
use crate::app::settings::{IntegrationOutputRange, RangeProfile, SourceKind};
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
        let ranges = self
            .integration_device_ranges
            .entry(profile.clone())
            .or_default()
            .clone();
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
