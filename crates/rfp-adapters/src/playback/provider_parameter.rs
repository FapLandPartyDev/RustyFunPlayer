use rfp_core::playback::providers::{ProviderEdit, ProviderKind, ProviderSettings};

#[derive(Clone, Copy, Debug)]
pub enum ProviderParameter {
    Speed,
    Minimum,
    Maximum,
}

impl ProviderParameter {
    pub(super) fn edit(
        self,
        provider: ProviderKind,
        current: ProviderSettings,
        value: f64,
        relative: bool,
    ) -> Option<ProviderEdit> {
        if !value.is_finite() {
            return None;
        }
        let previous = match self {
            Self::Speed => current.speed,
            Self::Minimum => current.minimum,
            Self::Maximum => current.maximum,
        };
        let input = if relative { previous + value } else { value };
        if !input.is_finite() {
            return None;
        }
        let value = match self {
            Self::Speed => input.max(0.01),
            Self::Minimum | Self::Maximum => input.clamp(0.0, 1.0),
        };

        (value != previous).then_some(match self {
            Self::Speed => ProviderEdit::Speed(provider, value),
            Self::Minimum => ProviderEdit::Range(provider, [value, current.maximum]),
            Self::Maximum => ProviderEdit::Range(provider, [current.minimum, value]),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rfp_core::playback::providers::ProviderConfiguration;

    #[test]
    fn common_provider_endpoints_are_independent_and_relative_speed_is_bounded() {
        let mut configuration = ProviderConfiguration::default();
        let kind = ProviderKind::Pattern;
        let settings = configuration.settings(kind);
        let Some(maximum) = ProviderParameter::Maximum.edit(kind, settings, 0.25, false) else {
            panic!("new maximum should apply");
        };
        configuration.apply(maximum);
        let Some(minimum) =
            ProviderParameter::Minimum.edit(kind, configuration.settings(kind), 0.75, true)
        else {
            panic!("relative minimum should apply independently");
        };
        configuration.apply(minimum);
        assert_eq!(configuration.pattern.minimum, 0.75);
        assert_eq!(configuration.pattern.maximum, 0.25);
        assert!(configuration.valid());
        assert!(matches!(
            ProviderParameter::Speed.edit(kind, configuration.pattern, -5.0, true),
            Some(ProviderEdit::Speed(ProviderKind::Pattern, 0.01))
        ));
        assert!(
            ProviderParameter::Speed
                .edit(kind, configuration.pattern, f64::INFINITY, false)
                .is_none()
        );
    }
}
