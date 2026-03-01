use rfp_adapters::plugin_host::{NumericActionSetting, ShortcutGesture};
use rfp_core::axis::AxisId;
use serde::{Deserialize, Serialize};

use crate::app::settings::{OUTPUT_MINIMUM_SPAN, OutputAxis};

#[derive(Clone, Copy, Debug)]
enum Component {
    Minimum,
    Maximum,
    Middle,
    Size,
}

impl Component {
    const ALL: [Self; 4] = [Self::Minimum, Self::Maximum, Self::Middle, Self::Size];

    const fn name(self) -> &'static str {
        match self {
            Self::Minimum => "Minimum",
            Self::Maximum => "Maximum",
            Self::Middle => "Middle",
            Self::Size => "Size",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(in crate::app) enum RangeOperation {
    Set,
    Offset,
    Drive,
}

impl RangeOperation {
    const ALL: [Self; 3] = [Self::Set, Self::Offset, Self::Drive];

    const fn name(self) -> &'static str {
        match self {
            Self::Set => "Set",
            Self::Offset => "Offset",
            Self::Drive => "Drive",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(in crate::app) struct RangeShortcut {
    component: Component,
    pub operation: RangeOperation,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(in crate::app) struct RangeShortcutValue {
    pub axis: Option<AxisId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    offset: Option<f64>,
    minimum_limit: f64,
    maximum_limit: f64,
}

#[derive(Clone, Copy)]
pub(in crate::app) enum RangeField {
    Offset,
    MinimumLimit,
    MaximumLimit,
}

impl RangeField {
    pub fn value(self, settings: RangeShortcutValue) -> f64 {
        match self {
            Self::Offset => settings.offset.unwrap_or_default(),
            Self::MinimumLimit => settings.minimum_limit,
            Self::MaximumLimit => settings.maximum_limit,
        }
    }

    pub fn save(self, settings: &mut RangeShortcutValue, value: f64) {
        match self {
            Self::Offset => settings.offset = Some(value),
            Self::MinimumLimit => settings.minimum_limit = value,
            Self::MaximumLimit => settings.maximum_limit = value,
        }
    }
}

impl RangeShortcut {
    pub fn all() -> impl Iterator<Item = Self> {
        Component::ALL.into_iter().flat_map(|component| {
            RangeOperation::ALL.into_iter().map(move |operation| Self {
                component,
                operation,
            })
        })
    }

    pub(super) fn parse(suffix: &str) -> Option<Self> {
        let (component, operation) = suffix.split_once("::")?;
        Some(Self {
            component: Component::ALL
                .into_iter()
                .find(|choice| choice.name() == component)?,
            operation: RangeOperation::ALL
                .into_iter()
                .find(|choice| choice.name() == operation)?,
        })
    }

    pub(super) fn suffix(self) -> String {
        format!(
            "Axis::Range::{}::{}",
            self.component.name(),
            self.operation.name()
        )
    }

    pub fn default_value(self) -> RangeShortcutValue {
        RangeShortcutValue {
            axis: None,
            offset: matches!(self.operation, RangeOperation::Offset).then_some(0.0),
            minimum_limit: 0.0,
            maximum_limit: 1.0,
        }
    }

    pub fn accepts(self, settings: RangeShortcutValue) -> bool {
        let offset_matches = match self.operation {
            RangeOperation::Set => false,
            RangeOperation::Offset => settings
                .offset
                .is_some_and(|offset| (-1.0..=1.0).contains(&offset)),
            RangeOperation::Drive => settings.offset.is_none(),
        };
        offset_matches
            && (0.0..=1.0).contains(&settings.minimum_limit)
            && (0.0..=1.0).contains(&settings.maximum_limit)
            && (!matches!(self.component, Component::Minimum) || settings.maximum_limit == 1.0)
            && (!matches!(self.component, Component::Maximum) || settings.minimum_limit == 0.0)
    }

    pub fn fields(self) -> impl Iterator<Item = RangeField> {
        [
            matches!(self.operation, RangeOperation::Offset).then_some(RangeField::Offset),
            (!matches!(self.component, Component::Maximum)).then_some(RangeField::MinimumLimit),
            (!matches!(self.component, Component::Minimum)).then_some(RangeField::MaximumLimit),
        ]
        .into_iter()
        .flatten()
    }

    pub fn field_setting(self, field: RangeField) -> NumericActionSetting {
        let text = crate::i18n::tr();
        let (label, minimum) = match (self.component, field) {
            (_, RangeField::Offset) => (text.msg_output_shortcut_value_offset(), -1.0),
            (Component::Minimum | Component::Maximum, _) => {
                (text.msg_output_shortcut_value_limit(), 0.0)
            }
            (_, RangeField::MinimumLimit) => (text.msg_output_shortcut_minimum_limit(), 0.0),
            (_, RangeField::MaximumLimit) => (text.msg_output_shortcut_maximum_limit(), 0.0),
        };
        NumericActionSetting {
            label: Some(label),
            description: None,
            default_value: field.value(self.default_value()),
            minimum,
            maximum: 1.0,
            interval: 0.01,
            format: Some("{0:P0}".into()),
        }
    }

    pub(super) fn set(self, value: f64) -> Option<RangeAdjustment> {
        (0.0..=1.0).contains(&value).then_some(RangeAdjustment {
            bounds: None,
            component: self.component,
            input: Input::Set(value),
            lower: 0.0,
            upper: 1.0,
        })
    }

    pub(super) fn adjustment(
        self,
        settings: RangeShortcutValue,
        gesture: ShortcutGesture,
    ) -> Option<RangeAdjustment> {
        if !self.accepts(settings) {
            return None;
        }
        let input = match (self.operation, gesture) {
            (RangeOperation::Offset, ShortcutGesture::Empty) => Input::Offset(settings.offset?),
            (
                RangeOperation::Drive,
                ShortcutGesture::Axis {
                    value_or_delta_bits,
                    is_absolute,
                    ..
                },
            ) => {
                let value = f64::from_bits(value_or_delta_bits);
                if !value.is_finite() {
                    return None;
                }
                Input::Drive { value, is_absolute }
            }
            _ => return None,
        };
        Some(RangeAdjustment {
            bounds: None,
            component: self.component,
            input,
            lower: settings.minimum_limit,
            upper: settings.maximum_limit,
        })
    }
}

#[derive(Clone, Copy, Debug)]
enum Input {
    Set(f64),
    Offset(f64),
    Drive { value: f64, is_absolute: bool },
}

impl Input {
    fn apply(self, current: f64) -> f64 {
        match self {
            Self::Set(value)
            | Self::Drive {
                value,
                is_absolute: true,
            } => value,
            Self::Offset(delta)
            | Self::Drive {
                value: delta,
                is_absolute: false,
            } => current + delta,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(in crate::app) struct RangeAdjustment {
    bounds: Option<(f64, f64)>,
    component: Component,
    input: Input,
    lower: f64,
    upper: f64,
}

impl RangeAdjustment {
    /// Restores both travel bounds in one update, preserving axis enablement.
    pub(in crate::app) fn bounds(minimum: f64, maximum: f64) -> Self {
        Self {
            bounds: Some((minimum, maximum)),
            ..Self::minimum(minimum)
        }
    }

    fn set(component: Component, value: f64) -> Self {
        Self {
            bounds: None,
            component,
            input: Input::Set(value),
            lower: 0.0,
            upper: 1.0,
        }
    }

    /// Moves the lower limit within the full travel.
    pub(in crate::app) fn minimum(value: f64) -> Self {
        Self::set(Component::Minimum, value)
    }

    /// Moves the upper limit within the full travel.
    pub(in crate::app) fn maximum(value: f64) -> Self {
        Self::set(Component::Maximum, value)
    }

    /// Moves the whole range by `offset` without changing its size,
    /// stopping at either end of the travel. A middle `Set` keeps the
    /// original application's meaning of an offset from the half width, so
    /// the mixer passes the distance it wants instead.
    pub(in crate::app) fn shift(offset: f64) -> Self {
        Self {
            bounds: None,
            component: Component::Middle,
            input: Input::Offset(offset),
            lower: 0.0,
            upper: 1.0,
        }
    }

    pub(super) fn apply(self, range: OutputAxis) -> Option<OutputAxis> {
        if let Some((minimum, maximum)) = self.bounds {
            let restored = OutputAxis {
                minimum,
                maximum,
                ..range
            };
            return restored.valid_bounds().then_some(restored);
        }
        let Self {
            bounds: _,
            component,
            input,
            lower,
            upper,
        } = self;
        let OutputAxis {
            minimum,
            maximum,
            enabled,
        } = range;
        let size = maximum - minimum;
        let half = size / 2.0;
        let middle = (maximum + minimum) / 2.0;
        let (minimum, maximum) = match component {
            Component::Minimum => {
                let high = maximum - OUTPUT_MINIMUM_SPAN;
                (ordered_clamp(input.apply(minimum), lower, high), maximum)
            }
            Component::Maximum => {
                let low = minimum + OUTPUT_MINIMUM_SPAN;
                (minimum, ordered_clamp(input.apply(maximum), low, upper))
            }
            Component::Middle | Component::Size => {
                if upper - lower < OUTPUT_MINIMUM_SPAN - f64::EPSILON {
                    return None;
                }
                let (low, high) = match (component, input) {
                    (Component::Middle, Input::Set(value)) => {
                        translate(minimum, maximum, value - half, lower, upper)
                    }
                    (Component::Middle, Input::Offset(delta)) => {
                        translate(minimum, maximum, delta, lower, upper)
                    }
                    (Component::Middle, Input::Drive { .. }) => {
                        let mut center = input.apply(middle);
                        if center + half > upper {
                            center = upper - half;
                        } else if center - half < lower {
                            center = lower + half;
                        }
                        (center - half, center + half)
                    }
                    (Component::Size, _) => {
                        let width = match input {
                            // Keep the original Set's subtraction followed by
                            // addition, including its rounding behavior.
                            Input::Set(value) => ordered_clamp(
                                size + (value - size),
                                OUTPUT_MINIMUM_SPAN,
                                upper - lower,
                            ),
                            Input::Offset(delta) => {
                                ordered_clamp(size + delta, OUTPUT_MINIMUM_SPAN, upper - lower)
                            }
                            Input::Drive { .. } => input.apply(size),
                        };
                        resize(middle, width, lower, upper)
                    }
                    _ => return None,
                };
                (
                    ordered_clamp(low, lower, upper - OUTPUT_MINIMUM_SPAN),
                    ordered_clamp(high, lower + OUTPUT_MINIMUM_SPAN, upper),
                )
            }
        };
        let adjusted = OutputAxis {
            minimum,
            maximum,
            enabled,
        };
        (adjusted.valid_bounds() && minimum >= lower && maximum <= upper).then_some(adjusted)
    }
}

fn ordered_clamp(value: f64, first: f64, second: f64) -> f64 {
    if first <= second {
        value.clamp(first, second)
    } else {
        value.clamp(second, first)
    }
}

fn translate(minimum: f64, maximum: f64, mut offset: f64, lower: f64, upper: f64) -> (f64, f64) {
    if offset > 0.0 && maximum + offset > upper {
        offset = offset.min(upper - maximum);
    } else if offset < 0.0 && minimum + offset < lower {
        offset = offset.max(lower - minimum);
    }
    (minimum + offset, maximum + offset)
}

fn resize(middle: f64, width: f64, lower: f64, upper: f64) -> (f64, f64) {
    let mut minimum = middle - width / 2.0;
    let mut maximum = middle + width / 2.0;
    if maximum > upper {
        minimum -= maximum - upper;
    }
    if minimum < lower {
        maximum += lower - minimum;
    }
    (minimum, maximum)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixer_adjustments_keep_the_minimum_span_and_size() {
        let narrowed = RangeAdjustment::maximum(0.0).apply(OutputAxis::default());
        assert!(narrowed.is_some_and(|range| {
            range.maximum - range.minimum >= OUTPUT_MINIMUM_SPAN - f64::EPSILON
        }));
        let band = OutputAxis {
            enabled: true,
            minimum: 0.2,
            maximum: 0.4,
        };
        let moved = RangeAdjustment::shift(0.1).apply(band);
        assert!(moved.is_some_and(|range| {
            (range.minimum - 0.3).abs() < 1e-9 && (range.maximum - 0.5).abs() < 1e-9
        }));
        // Repeating a shift from the same range lands in the same place.
        assert_eq!(
            RangeAdjustment::shift(0.1)
                .apply(band)
                .map(|range| range.minimum),
            moved.map(|range| range.minimum)
        );
        let stopped = RangeAdjustment::shift(0.9).apply(band);
        assert!(stopped.is_some_and(|range| {
            (range.maximum - 1.0).abs() < 1e-9 && (range.minimum - 0.8).abs() < 1e-9
        }));
        let lowered = RangeAdjustment::minimum(0.3).apply(OutputAxis::default());
        assert!(lowered.is_some_and(|range| range.minimum == 0.3 && range.enabled));
    }

    fn shortcut(component: Component, operation: RangeOperation) -> RangeShortcut {
        RangeShortcut {
            component,
            operation,
        }
    }

    fn bounds(range: OutputAxis) -> (f64, f64) {
        (range.minimum, range.maximum)
    }

    #[test]
    fn middle_and_size_set_preserve_original_transforms() -> Result<(), &'static str> {
        let mut range = OutputAxis {
            minimum: 0.25,
            maximum: 0.75,
            enabled: true,
        };
        for (component, value, expected) in [
            (Component::Middle, 0.375, (0.375, 0.875)),
            (Component::Middle, 1.0, (0.5, 1.0)),
            (Component::Size, 0.0, (0.745, 0.755)),
            (Component::Size, 1.0, (0.0, 1.0)),
        ] {
            range = shortcut(component, RangeOperation::Set)
                .set(value)
                .and_then(|change| change.apply(range))
                .ok_or("expected admissible Set adjustment")?;
            assert_eq!(bounds(range), expected);
        }
        Ok(())
    }

    #[test]
    fn offset_matches_original_translation_resize_and_individual_limits() -> Result<(), &'static str>
    {
        let initial = OutputAxis {
            minimum: 0.25,
            maximum: 0.75,
            enabled: false,
        };
        for (component, offset, lower, upper, expected) in [
            (Component::Minimum, -0.25, 0.125, 1.0, (0.125, 0.75)),
            (Component::Maximum, 0.25, 0.0, 0.875, (0.25, 0.875)),
            (Component::Middle, 0.375, 0.125, 0.9375, (0.4375, 0.9375)),
            (Component::Middle, -0.375, 0.125, 0.9375, (0.125, 0.625)),
            (Component::Size, -0.25, 0.125, 0.875, (0.375, 0.625)),
            (Component::Size, 0.625, 0.125, 0.875, (0.125, 0.875)),
        ] {
            let setting = RangeShortcutValue {
                axis: Some(AxisId::STROKE),
                offset: Some(offset),
                minimum_limit: lower,
                maximum_limit: upper,
            };
            let updated = shortcut(component, RangeOperation::Offset)
                .adjustment(setting, ShortcutGesture::Empty)
                .and_then(|change| change.apply(initial))
                .ok_or("expected admissible Offset adjustment")?;
            assert_eq!(bounds(updated), expected);
            assert!(!updated.enabled);
        }
        Ok(())
    }

    #[test]
    fn drive_applies_absolute_and_relative_gestures_using_the_original_component()
    -> Result<(), &'static str> {
        let initial = OutputAxis {
            minimum: 0.25,
            maximum: 0.75,
            enabled: true,
        };
        for (component, value, absolute, expected) in [
            (Component::Minimum, 0.375, true, (0.375, 0.75)),
            (Component::Minimum, -0.125, false, (0.125, 0.75)),
            (Component::Maximum, 0.625, true, (0.25, 0.625)),
            (Component::Maximum, 0.125, false, (0.25, 0.875)),
            (Component::Middle, 0.625, true, (0.375, 0.875)),
            (Component::Middle, -0.125, false, (0.125, 0.625)),
            (Component::Size, 0.25, true, (0.375, 0.625)),
            (Component::Size, 0.25, false, (0.125, 0.875)),
        ] {
            let action = shortcut(component, RangeOperation::Drive);
            let updated = action
                .adjustment(
                    action.default_value(),
                    ShortcutGesture::axis(value, 0.375, absolute),
                )
                .and_then(|change| change.apply(initial))
                .ok_or("expected admissible Drive adjustment")?;
            assert_eq!(bounds(updated), expected);
        }
        Ok(())
    }

    #[test]
    fn impossible_limits_and_sub_percent_drive_do_not_replace_either_endpoint() {
        let initial = OutputAxis {
            minimum: 0.25,
            maximum: 0.75,
            enabled: true,
        };
        for (component, offset, lower, upper) in [
            (Component::Minimum, 0.75, 0.875, 1.0),
            (Component::Maximum, -0.75, 0.0, 0.125),
            (Component::Middle, 0.25, 0.495, 0.5),
            (Component::Size, -0.25, 0.75, 0.25),
        ] {
            let action = shortcut(component, RangeOperation::Offset);
            let settings = RangeShortcutValue {
                offset: Some(offset),
                minimum_limit: lower,
                maximum_limit: upper,
                ..action.default_value()
            };
            assert!(
                action
                    .adjustment(settings, ShortcutGesture::Empty)
                    .and_then(|change| change.apply(initial))
                    .is_none()
            );
        }
        assert_eq!(
            ordered_clamp(-1.0, -0.0, 0.0).to_bits(),
            (-0.0f64).to_bits()
        );
        let action = shortcut(Component::Size, RangeOperation::Drive);
        for gesture in [
            ShortcutGesture::axis(0.0, 0.0, true),
            ShortcutGesture::axis(0.005, 0.0, true),
            ShortcutGesture::axis(-1.0, 0.0, false),
            ShortcutGesture::axis(f64::INFINITY, 0.0, true),
            ShortcutGesture::Empty,
        ] {
            assert!(
                action
                    .adjustment(action.default_value(), gesture)
                    .and_then(|change| change.apply(initial))
                    .is_none()
            );
        }
    }
}

#[cfg(test)]
mod integration_range_tests {
    use super::*;

    #[test]
    fn restores_disjoint_bounds_without_changing_enablement() -> Result<(), &'static str> {
        let current = OutputAxis {
            enabled: false,
            minimum: 0.7,
            maximum: 0.9,
        };
        let restored = RangeAdjustment::bounds(0.1, 0.3)
            .apply(current)
            .ok_or("disjoint bounds apply")?;
        assert_eq!((restored.minimum, restored.maximum), (0.1, 0.3));
        assert!(!restored.enabled);
        assert!(RangeAdjustment::bounds(0.8, 0.2).apply(current).is_none());
        assert!(
            RangeAdjustment::bounds(f64::NAN, 0.8)
                .apply(current)
                .is_none()
        );
        Ok(())
    }
}
