//! The connected TCode device's name, version and saved range preferences.

use std::sync::Arc;

use gpui::{Context, IntoElement, Window, div, prelude::*, px};
use gpui_component::{Disableable, Sizable, button::Button};
use rfp_adapters::outputs::tcode_device::{DeviceInfo, DeviceRequest, SavedRange};

use super::{
    Player,
    state::{OutputState, TargetSettings},
};
use crate::{
    app::{
        settings::{OUTPUT_MINIMUM_SPAN, OutputAxis},
        widgets::range,
    },
    i18n::tr,
};

/// Device ranges use the four-digit TCode position units.
const DEVICE_UNITS: f64 = 9999.0;

/// Finds the output that owns a device row, if it still exists.
pub(super) type DeviceOwner<S> =
    Arc<dyn Fn(&Player) -> Option<(&Arc<OutputState<S>>, &range::Sliders)>>;

impl Player {
    /// `D0`, `D1` and `D2` replies with buttons to request them and to load or
    /// save the device's range preferences (`$TX-YYYY-ZZZZ`).
    pub(super) fn tcode_device_row<S: TargetSettings>(
        &self,
        id: (&'static str, usize),
        info: &DeviceInfo,
        connected: bool,
        owner: DeviceOwner<S>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let description = match (&info.name, &info.version) {
            (Some(name), Some(version)) => format!("{name} · {version}"),
            (Some(name), None) => name.to_string(),
            (None, Some(version)) => version.to_string(),
            (None, None) if connected => tr().msg_output_device_not_identified(),
            (None, None) => tr().msg_output_device_not_connected(),
        };
        let saved = info
            .ranges
            .iter()
            .map(|range| format!("{} {}–{}", range.axis, range.minimum, range.maximum))
            .collect::<Vec<_>>()
            .join(", ");
        let has_ranges = !info.ranges.is_empty();
        let (identify, load, save) = (owner.clone(), owner.clone(), owner);
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .mt(px(8.0))
            .text_size(px(12.0))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(6.0))
                    .child(tr().msg_output_device_description(description))
                    .child(
                        Button::new((id.0, id.1 * 3))
                            .small()
                            .label(tr().msg_output_device_identify())
                            .tooltip(tr().msg_output_device_identify_tooltip())
                            .disabled(!connected)
                            .on_click(cx.listener(move |this, _, _, _| {
                                if let Some((state, _)) = identify(this) {
                                    state.request_device(DeviceRequest::Identify);
                                }
                            })),
                    )
                    .child(
                        Button::new((id.0, id.1 * 3 + 1))
                            .small()
                            .label(tr().msg_output_device_use_ranges())
                            .tooltip(tr().msg_output_device_use_ranges_tooltip())
                            .disabled(!has_ranges)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                if let Some((state, sliders)) = load(this) {
                                    apply_device_ranges(state, sliders, window, cx);
                                    cx.notify();
                                }
                            })),
                    )
                    .child(
                        Button::new((id.0, id.1 * 3 + 2))
                            .small()
                            .label(tr().msg_output_device_save_ranges())
                            .tooltip(tr().msg_output_device_save_ranges_tooltip())
                            .disabled(!connected)
                            .on_click(cx.listener(move |this, _, _, _| {
                                if let Some((state, sliders)) = save(this) {
                                    state.request_device(DeviceRequest::SaveRanges(device_ranges(
                                        state, sliders,
                                    )));
                                }
                            })),
                    ),
            )
            .when(has_ranges, |row| {
                row.child(
                    div()
                        .text_size(px(11.0))
                        .child(tr().msg_output_device_saved_ranges(saved)),
                )
            })
    }
}

/// The output's ranges for every axis it drives, in device units.
fn device_ranges<S: TargetSettings>(
    state: &OutputState<S>,
    sliders: &range::Sliders,
) -> Vec<SavedRange> {
    sliders
        .iter()
        .map(|&(axis, _)| {
            let range = state.axis_limits(axis);
            SavedRange {
                axis,
                minimum: (range.minimum * DEVICE_UNITS).round() as u16,
                maximum: (range.maximum * DEVICE_UNITS).round() as u16,
                name: "".into(),
            }
        })
        .collect()
}

fn apply_device_ranges<S: TargetSettings>(
    state: &OutputState<S>,
    sliders: &range::Sliders,
    window: &mut Window,
    cx: &mut Context<Player>,
) {
    let saved = state.device.borrow().ranges.clone();
    let mut settings = state.settings();
    for range in saved {
        let Some((_, slider)) = sliders.iter().find(|(axis, _)| *axis == range.axis) else {
            continue;
        };
        let axis = settings.fixed_mut().axes.entry(range.axis).or_default();
        let updated = OutputAxis {
            minimum: f64::from(range.minimum) / DEVICE_UNITS,
            maximum: f64::from(range.maximum) / DEVICE_UNITS,
            ..*axis
        };
        if !updated.valid_bounds() || updated.maximum - updated.minimum < OUTPUT_MINIMUM_SPAN {
            continue;
        }
        *axis = updated;
        let values = range::range_values(updated);
        slider.update(cx, |slider, cx| slider.set_value(values, window, cx));
    }
    state.set_settings(settings);
}
