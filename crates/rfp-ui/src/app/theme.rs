//! Saved appearance and the palette shared by the native windows.

mod color;
mod editor;

pub(super) use editor::ThemeEditor;

use gpui::{App, Global, Hsla, Rgba, rgb, rgba};

use color::Lab;
use gpui_component::{Theme, ThemeMode, ThemeRegistry};
use serde::{Deserialize, Serialize};

const DEFAULT_PRIMARY: u32 = colors::BLUE_GREY_400;

/// Fixed colors of the classic interface, named once. They do not follow the
/// primary color or dark mode, exactly as the original controls.
pub(super) mod colors {
    /// The stock primary color.
    pub const BLUE_GREY_400: u32 = 0x718792;
    pub const BLUE_GREY_100: u32 = 0xcfd8dc;
    pub const BLUE_GREY_200: u32 = 0xb0bec5;
    pub const BLUE_GREY_500: u32 = 0x607d8b;
    pub const WHITE: u32 = 0xffffff;
    pub const GREY_50: u32 = 0xfafafa;
    pub const GREY_500: u32 = 0x9e9e9e;
    pub const GREY_600: u32 = 0x757575;
    /// Inactive toggle icons.
    pub const INACTIVE: u32 = 0x777777;
    /// Secondary text of compact source details.
    pub const SECONDARY_TEXT: u32 = 0x686868;
    /// One-pixel section rules.
    pub const RULE: u32 = 0xe4e4e4;
    /// Background of an active toolbar toggle.
    pub const TOGGLED: u32 = 0xdce4e9;
    /// Running, playing and in-sync states.
    pub const ACTIVE: u32 = 0x008c1a;
    /// Validation and lock errors.
    pub const ERROR: u32 = 0xc62828;
    /// Faulted plugins.
    pub const FAULT: u32 = 0xc41923;
    /// Mouse input gestures.
    pub const MOUSE_INPUT: u32 = 0x81c784;
    /// Translucent black frame of markers and the curve preview, as RGBA.
    pub const SHADE: u32 = 0x000000dd;
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Contrast {
    Low,
    #[default]
    Medium,
    High,
}

impl Contrast {
    const ALL: [Self; 3] = [Self::Low, Self::Medium, Self::High];

    fn label(self) -> String {
        let tr = crate::i18n::tr();
        match self {
            Self::Low => tr.msg_ui_theme_contrast_low(),
            Self::Medium => tr.msg_ui_theme_contrast_medium(),
            Self::High => tr.msg_ui_theme_contrast_high(),
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub(crate) struct ThemeSettings {
    pub(super) primary: u32,
    pub(super) dark: bool,
    pub(super) adjust_colors: bool,
    pub(super) contrast: Contrast,
    pub(super) contrast_ratio: f32,
}

impl ThemeSettings {
    pub(super) const CONTRAST_RATIO_RANGE: std::ops::RangeInclusive<f32> = 1.0..=20.0;
}

impl Default for ThemeSettings {
    fn default() -> Self {
        Self {
            primary: DEFAULT_PRIMARY,
            dark: false,
            adjust_colors: false,
            contrast: Contrast::Medium,
            contrast_ratio: 4.5,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Palette {
    /// Settings in effect, adjusted to the active interface.
    pub settings: ThemeSettings,
    /// The saved classic theme. The modern interface derives `settings` from
    /// it without changing it.
    pub saved: ThemeSettings,
    pub light: Hsla,
    pub mid: Hsla,
    pub dark: Hsla,
    /// Surface colors of the active interface, replacing the fixed greys.
    pub surfaces: Option<Surfaces>,
}

/// Background and text colors for controls shared between interfaces, as
/// `0xrrggbb`.
#[derive(Clone, Copy, Debug)]
pub(super) struct Surfaces {
    pub workspace: u32,
    pub dialog: u32,
    pub panel: u32,
    pub toolbar: u32,
    pub ink: u32,
}

impl Global for Palette {}

impl Palette {
    fn new(mut settings: ThemeSettings) -> Self {
        settings.primary &= 0xffffff;
        let range = ThemeSettings::CONTRAST_RATIO_RANGE;
        settings.contrast_ratio = settings.contrast_ratio.clamp(*range.start(), *range.end());
        let primary = rgb(settings.primary);
        let lab = Lab::from_rgb(primary);
        let mut palette = Self {
            settings,
            saved: settings,
            light: lab.shifted(-1.0),
            mid: primary.into(),
            dark: lab.shifted(1.0),
            surfaces: None,
        };
        if settings.adjust_colors {
            let background = palette.tone(0xffffff, 0x000000);
            let anchor = match (settings.contrast, settings.dark) {
                (Contrast::Medium, _) => palette.mid,
                (Contrast::Low, false) | (Contrast::High, true) => palette.dark,
                (Contrast::High, false) | (Contrast::Low, true) => palette.light,
            };
            let offset = contrast_steps(anchor, background, settings.contrast_ratio);
            if offset != 0.0 {
                palette.light = Lab::from_rgb(palette.light.into()).shifted(offset);
                palette.mid = lab.shifted(offset);
                palette.dark = Lab::from_rgb(palette.dark.into()).shifted(offset);
            }
        }
        palette
    }

    pub fn get(cx: &App) -> Self {
        *cx.global::<Self>()
    }

    pub fn uses_default_accent(self) -> bool {
        self.settings.primary == DEFAULT_PRIMARY && !self.settings.adjust_colors
    }

    pub fn is_dark(self) -> bool {
        self.settings.dark
    }

    pub fn tone(self, light: u32, dark: u32) -> Rgba {
        rgb(if self.settings.dark { dark } else { light })
    }

    pub fn text(self, light: u32, dark: u32) -> Rgba {
        rgba(if self.settings.dark { dark } else { light })
    }

    pub fn workspace(self) -> Rgba {
        self.surfaces
            .map_or_else(|| self.tone(0xfafafa, 0x303030), |s| rgb(s.workspace))
    }

    pub fn dialog(self) -> Rgba {
        self.surfaces
            .map_or_else(|| self.tone(0xf8f8f8, 0x303030), |s| rgb(s.dialog))
    }

    pub fn panel(self) -> Rgba {
        self.surfaces
            .map_or_else(|| self.tone(0xffffff, 0x424242), |s| rgb(s.panel))
    }

    pub fn toolbar(self) -> Rgba {
        self.surfaces
            .map_or_else(|| self.tone(0xf5f5f5, 0x212121), |s| rgb(s.toolbar))
    }

    pub fn ink(self) -> Rgba {
        self.surfaces
            .map_or_else(|| self.tone(0x343434, 0xf1f1f1), |s| rgb(s.ink))
    }

    pub fn title_foreground(self) -> Hsla {
        foreground(self.dark)
    }
}

pub(crate) fn apply_theme(saved: ThemeSettings, cx: &mut App) {
    let settings = super::ui::effective_theme(saved, cx);
    let mut palette = Palette::new(settings);
    palette.saved = saved;
    palette.surfaces = super::ui::surfaces(cx);
    cx.set_global(palette);
    let mode = if settings.dark {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    };
    // The app installs its embedded font before initializing the toolkit.
    // In that path, the toolkit leaves the unused preset as a light config.
    if settings.dark && !Theme::global(cx).dark_theme.mode.is_dark() {
        let dark = ThemeRegistry::global(cx).default_dark_theme().clone();
        Theme::global_mut(cx).dark_theme = dark;
    }
    let stock = palette.settings == ThemeSettings::default();
    if stock || Theme::global(cx).mode != mode {
        Theme::change(mode, None, cx);
    }
    // The stock light theme retains the established native colors.
    if !stock {
        Theme::update(cx, |theme| {
            if settings.dark {
                theme.background = palette.panel().into();
                theme.foreground = palette.ink().into();
                theme.popover = palette.dialog().into();
                theme.popover_foreground = theme.foreground;
            }
            theme.primary = palette.mid;
            theme.primary_foreground = foreground(palette.mid);
            theme.accent = palette.mid;
            theme.accent_foreground = theme.primary_foreground;
            theme.ring = palette.mid;
        });
    }
    super::ui::refine_component_theme(cx);
}

fn luminance(color: Rgba) -> f32 {
    let linear = |channel: f32| {
        let channel = (channel * 255.0).round() / 255.0;
        if channel <= 0.03928 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
}

fn ratio(a: f32, b: f32) -> f32 {
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

pub(super) fn foreground(bg: Hsla) -> Hsla {
    rgb(if luminance(bg.into()) > 0.179 {
        0x000000
    } else {
        0xffffff
    })
    .into()
}

fn contrast_steps(color: Hsla, background: Rgba, target: f32) -> f64 {
    let background = luminance(background);
    let mut current = ratio(luminance(color.into()), background);
    if current >= target {
        return 0.0;
    }
    let lab = Lab::from_rgb(color.into());
    let farther: f64 = if ratio(background, 0.0) > ratio(background, 1.0) {
        1.0
    } else {
        -1.0
    };
    let mut steps = 0.0;
    let mut movement = farther;
    for _ in 0..64 {
        let direction = if current < target { farther } else { -farther };
        if movement.signum() != direction {
            movement *= -0.5;
        }
        steps += movement;
        let lum = luminance(lab.shifted(steps).into());
        current = ratio(lum, background);
        if (current - target).abs() <= 0.1 || lum <= 0.0 || lum >= 1.0 {
            break;
        }
    }
    steps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stock_colors_match_the_compact_view() {
        let palette = Palette::new(ThemeSettings::default());
        assert_eq!(palette.light, Hsla::from(rgb(0xa0b7c2)));
        assert_eq!(palette.mid, Hsla::from(rgb(DEFAULT_PRIMARY)));
        assert_eq!(palette.dark, Hsla::from(rgb(0x455a64)));
        assert_eq!(palette.workspace(), rgb(0xfafafa));
    }

    #[test]
    fn contrast_selects_the_correct_swatch_in_both_modes() {
        for dark in [false, true] {
            for contrast in Contrast::ALL {
                let palette = Palette::new(ThemeSettings {
                    dark,
                    contrast,
                    adjust_colors: true,
                    contrast_ratio: 6.0,
                    ..ThemeSettings::default()
                });
                let swatch = match (contrast, dark) {
                    (Contrast::Low, false) | (Contrast::High, true) => palette.dark,
                    (Contrast::Low, true) | (Contrast::High, false) => palette.light,
                    (Contrast::Medium, _) => palette.mid,
                };
                assert!(
                    ratio(
                        luminance(swatch.into()),
                        luminance(palette.tone(0xffffff, 0x000000))
                    ) >= 5.899
                );
                assert!(palette.light.l >= palette.mid.l);
                assert!(palette.mid.l >= palette.dark.l);
            }
        }
    }
}
