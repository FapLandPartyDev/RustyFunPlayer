//! Interface selection and the Material 3 color scheme of the modern
//! interface.
//!
//! The scheme follows Material You: one seed color produces tonal palettes,
//! and each color role takes a fixed tone from one palette. Tones are CIE L*,
//! which is the tone dimension of Material's HCT color space; hue and chroma
//! use CIELAB's polar form. `interface.modern.colors` overrides any role by
//! name, so a complete theme can be written in `settings.json` or through
//! `programs.rustyfunplayer.settings` without code changes.

use std::{collections::BTreeMap, fmt};

use gpui::{App, Global, Hsla, Rgba, rgba};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum InterfaceStyle {
    /// No layout chosen yet: the first start asks for one. Hidden from every
    /// picker; it otherwise behaves like the classic layout.
    #[default]
    #[serde(rename = "none")]
    Unset,
    /// The layout of the original application.
    Classic,
    /// A Material 3 mixer console.
    Modern,
}

impl InterfaceStyle {
    /// The selectable layouts.
    pub(crate) const ALL: [Self; 2] = [Self::Classic, Self::Modern];

    /// The environment variable that chooses the layout of a profile that
    /// has none, as the Nix package does, so the first start skips the choice.
    pub(crate) const DEFAULT_VARIABLE: &str = "RFP_DEFAULT_INTERFACE_STYLE";

    pub(crate) fn label(self) -> String {
        let tr = crate::i18n::tr();
        match self {
            Self::Unset | Self::Classic => tr.msg_ui_appearance_style_classic(),
            Self::Modern => tr.msg_ui_appearance_style_mixer(),
        }
    }

    /// Parses a selectable layout by its settings name.
    pub(crate) fn parse(name: &str) -> Option<Self> {
        match name.trim() {
            "classic" => Some(Self::Classic),
            "modern" => Some(Self::Modern),
            _ => None,
        }
    }
}

impl InterfaceSettings {
    /// Chooses a layout for a profile without one: the packaged default, or
    /// the classic layout for a managed profile, which cannot save a choice.
    /// Returns whether the first start still has to ask.
    pub(crate) fn resolve_style(&mut self, managed: bool, default: Option<&str>) -> bool {
        if self.style != InterfaceStyle::Unset {
            return false;
        }
        if let Some(style) = default.and_then(InterfaceStyle::parse) {
            self.style = style;
        } else if managed {
            self.style = InterfaceStyle::Classic;
        }
        self.style == InterfaceStyle::Unset
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub(crate) struct InterfaceSettings {
    pub style: InterfaceStyle,
    pub modern: ModernTheme,
    /// Shows a status notifier icon with a compact control popover.
    pub tray: bool,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(from = "ModernThemeProfile")]
pub(crate) struct ModernTheme {
    /// The source color of every tonal palette.
    pub seed: Color,
    pub dark: bool,
    /// A base16 palette, such as Stylix provides, used instead of the seed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base16: Option<Base16>,
    #[serde(skip_serializing_if = "ColorOverrides::is_empty")]
    pub colors: ColorOverrides,
    /// An installed font family for the interface instead of the bundled
    /// Roboto.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct ModernThemeProfile {
    seed: Option<Color>,
    dark: Option<bool>,
    base16: Option<Base16>,
    #[serde(deserialize_with = "profile_colors")]
    colors: ColorOverrides,
    font: Option<String>,
    preset: Option<LegacyPreset>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum LegacyPreset {
    Midnight,
    Graphite,
    Daylight,
}

impl From<ModernThemeProfile> for ModernTheme {
    fn from(profile: ModernThemeProfile) -> Self {
        let default = Self::default();
        let (seed, dark) = match profile.preset {
            Some(LegacyPreset::Midnight) => (Color(0x34c77bff), true),
            Some(LegacyPreset::Graphite) => (Color(0x5b8cffff), true),
            Some(LegacyPreset::Daylight) => (Color(0x158a52ff), false),
            None => (default.seed, default.dark),
        };
        Self {
            seed: profile.seed.unwrap_or(seed),
            dark: profile.dark.unwrap_or(dark),
            base16: profile.base16,
            colors: profile.colors,
            font: profile.font,
        }
    }
}

/// Reads the old dashboard's color names alongside the mixer's roles.
/// An explicit mixer role takes precedence over its old counterpart.
fn profile_colors<'de, D: Deserializer<'de>>(deserializer: D) -> Result<ColorOverrides, D::Error> {
    let saved = BTreeMap::<String, Option<Color>>::deserialize(deserializer)?;
    let mut colors = ColorOverrides::default();
    for (name, &color) in &saved {
        if ColorOverrides::NAMES.contains(&name.as_str()) {
            colors.set(name, color);
            continue;
        }
        let role = match name.as_str() {
            "background" => "surface",
            "raised" => "surface_container_high",
            "hover" => "surface_container_highest",
            "border" => "outline",
            "text" => "on_surface",
            "muted" => "on_surface_variant",
            "faint" => "outline_variant",
            "accent" => "primary",
            "on_accent" => "on_primary",
            "danger" => "error",
            "track" => "surface_container",
            "fill" => "secondary",
            _ => return Err(serde::de::Error::unknown_field(name, ColorOverrides::NAMES)),
        };
        if !saved.contains_key(role) {
            colors.set(role, color);
        }
    }
    Ok(colors)
}

impl Default for ModernTheme {
    fn default() -> Self {
        Self {
            seed: Color(0x6750a4ff),
            dark: true,
            base16: None,
            colors: ColorOverrides::default(),
            font: None,
        }
    }
}

/// The sixteen colors of a base16 scheme. `base00` to `base07` run from the
/// background to the foreground; `base08` to `base0F` are accents.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Base16 {
    pub base00: Color,
    pub base01: Color,
    pub base02: Color,
    pub base03: Color,
    pub base04: Color,
    pub base05: Color,
    pub base06: Color,
    pub base07: Color,
    pub base08: Color,
    pub base09: Color,
    #[serde(rename = "base0A", alias = "base0a")]
    pub base0a: Color,
    #[serde(rename = "base0B", alias = "base0b")]
    pub base0b: Color,
    #[serde(rename = "base0C", alias = "base0c")]
    pub base0c: Color,
    #[serde(rename = "base0D", alias = "base0d")]
    pub base0d: Color,
    #[serde(rename = "base0E", alias = "base0e")]
    pub base0e: Color,
    #[serde(rename = "base0F", alias = "base0f")]
    pub base0f: Color,
}

impl Base16 {
    /// Whether the background is darker than the foreground.
    pub(crate) fn dark(&self) -> bool {
        Lch::from_color(self.base00).tone < Lch::from_color(self.base05).tone
    }
}

/// Theme values supplied by another program, such as Stylix, in
/// `rustyfunplayer/theme.json`. They take precedence over the saved theme
/// without being saved themselves.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct ThemeOverlay {
    /// The program that wrote the file, shown in the settings.
    pub source: Option<String>,
    pub base16: Option<Base16>,
    pub seed: Option<Color>,
    /// Defaults to the base16 palette's own polarity.
    pub dark: Option<bool>,
    pub colors: ColorOverrides,
    pub font: Option<String>,
}

impl ThemeOverlay {
    /// Whether the overlay decides the colors.
    pub(crate) fn colors_managed(&self) -> bool {
        self.base16.is_some() || self.seed.is_some()
    }

    pub(crate) fn apply(&self, theme: &ModernTheme) -> ModernTheme {
        let mut theme = theme.clone();
        if let Some(base16) = self.base16 {
            theme.base16 = Some(base16);
            theme.dark = base16.dark();
        }
        if let Some(seed) = self.seed {
            theme.seed = seed;
            theme.base16 = None;
        }
        if let Some(dark) = self.dark {
            theme.dark = dark;
        }
        for name in ColorOverrides::NAMES {
            if let Some(color) = self.colors.get(name) {
                theme.colors.set(name, Some(color));
            }
        }
        if let Some(font) = &self.font {
            theme.font = Some(font.clone());
        }
        theme
    }
}

/// An sRGB color written as `#rrggbb` or `#rrggbbaa`.
#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) struct Color(pub u32);

impl Color {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let hex = text.trim().strip_prefix('#')?;
        if !hex.is_ascii() {
            return None;
        }
        let value = u32::from_str_radix(hex, 16).ok()?;
        match hex.len() {
            6 => Some(Self((value << 8) | 0xff)),
            8 => Some(Self(value)),
            _ => None,
        }
    }

    pub(crate) fn hsla(self) -> Hsla {
        rgba(self.0).into()
    }

    fn channels(self) -> [f64; 3] {
        [24, 16, 8].map(|shift| f64::from((self.0 >> shift) & 0xff) / 255.0)
    }

    fn from_channels([r, g, b]: [f64; 3]) -> Self {
        let byte = |channel: f64| (channel.clamp(0.0, 1.0) * 255.0).round() as u32;
        Self((byte(r) << 24) | (byte(g) << 16) | (byte(b) << 8) | 0xff)
    }
}

impl fmt::Debug for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0 & 0xff == 0xff {
            write!(f, "#{:06x}", self.0 >> 8)
        } else {
            write!(f, "#{:08x}", self.0)
        }
    }
}

impl From<Hsla> for Color {
    fn from(color: Hsla) -> Self {
        let Rgba { r, g, b, a } = color.into();
        let byte = |channel: f32| (channel.clamp(0.0, 1.0) * 255.0).round() as u32;
        Self((byte(r) << 24) | (byte(g) << 16) | (byte(b) << 8) | byte(a))
    }
}

impl Serialize for Color {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::parse(&text).ok_or_else(|| {
            serde::de::Error::custom(format!("expected #rrggbb or #rrggbbaa, found {text:?}"))
        })
    }
}

/// CIELAB in polar form: tone (L*), chroma and hue in degrees.
#[derive(Clone, Copy, Debug)]
struct Lch {
    tone: f64,
    chroma: f64,
    hue: f64,
}

const WHITE: [f64; 3] = [0.95047, 1.0, 1.08883];

fn linear(channel: f64) -> f64 {
    if channel <= 0.04045 {
        channel / 12.92
    } else {
        ((channel + 0.055) / 1.055).powf(2.4)
    }
}

fn gamma(channel: f64) -> f64 {
    if channel <= 0.0031308 {
        12.92 * channel
    } else {
        1.055 * channel.powf(1.0 / 2.4) - 0.055
    }
}

impl Lch {
    fn from_color(color: Color) -> Self {
        let [r, g, b] = color.channels().map(linear);
        let xyz = [
            0.4124564 * r + 0.3575761 * g + 0.1804375 * b,
            0.2126729 * r + 0.7151522 * g + 0.0721750 * b,
            0.0193339 * r + 0.1191920 * g + 0.9503041 * b,
        ];
        let [x, y, z] = [0, 1, 2].map(|index| {
            let value = xyz[index] / WHITE[index];
            if value > 216.0 / 24389.0 {
                value.cbrt()
            } else {
                (24389.0 / 27.0 * value + 16.0) / 116.0
            }
        });
        let (a, b) = (500.0 * (x - y), 200.0 * (y - z));
        Self {
            tone: 116.0 * y - 16.0,
            chroma: a.hypot(b),
            hue: b.atan2(a).to_degrees().rem_euclid(360.0),
        }
    }

    /// The color in sRGB, or `None` outside the sRGB gamut.
    fn to_color(self) -> Option<Color> {
        let (sin, cos) = self.hue.to_radians().sin_cos();
        let fy = (self.tone + 16.0) / 116.0;
        let fx = fy + self.chroma * cos / 500.0;
        let fz = fy - self.chroma * sin / 200.0;
        let [x, y, z] = [fx, fy, fz].map(|value| {
            if value > 6.0 / 29.0 {
                value.powi(3)
            } else {
                (116.0 * value - 16.0) * 27.0 / 24389.0
            }
        });
        let [x, y, z] = [x * WHITE[0], y * WHITE[1], z * WHITE[2]];
        let rgb = [
            3.2404542 * x - 1.5371385 * y - 0.4985314 * z,
            -0.9692660 * x + 1.8760108 * y + 0.0415560 * z,
            0.0556434 * x - 0.2040259 * y + 1.0572252 * z,
        ];
        rgb.iter()
            .all(|channel| (-0.0005..=1.0005).contains(channel))
            .then(|| Color::from_channels(rgb.map(gamma)))
    }
}

/// Colors of one hue and chroma at any tone, reducing chroma where a tone
/// cannot reach it within sRGB.
#[derive(Clone, Copy, Debug)]
struct TonalPalette {
    hue: f64,
    chroma: f64,
}

impl TonalPalette {
    fn tone(self, tone: f64) -> Color {
        let tone = tone.clamp(0.0, 100.0);
        let at = |chroma| {
            Lch {
                tone,
                chroma,
                hue: self.hue,
            }
            .to_color()
        };
        if let Some(color) = at(self.chroma) {
            return color;
        }
        let (mut low, mut high) = (0.0, self.chroma);
        for _ in 0..24 {
            let middle = (low + high) / 2.0;
            if at(middle).is_some() {
                low = middle;
            } else {
                high = middle;
            }
        }
        at(low).unwrap_or(Color(0x000000ff))
    }
}

macro_rules! roles {
    ($($(#[doc = $doc:literal])* $name:ident,)*) => {
        /// Resolved Material 3 color roles.
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub(crate) struct Scheme {
            $($(#[doc = $doc])* pub $name: Color,)*
        }

        /// Per-role overrides of the generated scheme.
        #[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
        #[serde(default, deny_unknown_fields)]
        pub(crate) struct ColorOverrides {
            $(#[serde(skip_serializing_if = "Option::is_none")] pub $name: Option<Color>,)*
        }

        impl ColorOverrides {
            /// Every role name in settings order.
            pub(crate) const NAMES: &[&str] = &[$(stringify!($name),)*];

            pub(crate) fn is_empty(&self) -> bool {
                true $(&& self.$name.is_none())*
            }

            fn apply(&self, scheme: &mut Scheme) {
                $(if let Some(color) = self.$name {
                    scheme.$name = color;
                })*
            }

            pub(crate) fn get(&self, name: &str) -> Option<Color> {
                match name {
                    $(stringify!($name) => self.$name,)*
                    _ => None,
                }
            }

            pub(crate) fn set(&mut self, name: &str, color: Option<Color>) {
                match name {
                    $(stringify!($name) => self.$name = color,)*
                    _ => {}
                }
            }
        }

        impl Scheme {
            pub(crate) fn get(&self, name: &str) -> Option<Color> {
                match name {
                    $(stringify!($name) => Some(self.$name),)*
                    _ => None,
                }
            }
        }
    };
}

roles! {
    primary,
    on_primary,
    primary_container,
    on_primary_container,
    secondary,
    on_secondary,
    secondary_container,
    on_secondary_container,
    tertiary,
    on_tertiary,
    tertiary_container,
    on_tertiary_container,
    error,
    on_error,
    error_container,
    on_error_container,
    surface,
    surface_dim,
    surface_bright,
    surface_container_lowest,
    surface_container_low,
    surface_container,
    surface_container_high,
    surface_container_highest,
    on_surface,
    on_surface_variant,
    outline,
    outline_variant,
    inverse_surface,
    inverse_on_surface,
    inverse_primary,
    /// Connected states; a custom color harmonized toward the seed.
    success,
    /// Generated motion and attention; a custom color harmonized toward the seed.
    warning,
}

/// Rotates a custom color's hue up to 15 degrees toward the seed, as
/// Material's color harmonization does.
fn harmonize(hue: f64, seed: f64) -> f64 {
    let difference = (seed - hue + 540.0).rem_euclid(360.0) - 180.0;
    (hue + difference.clamp(-15.0, 15.0)).rem_euclid(360.0)
}

fn luminance(color: Color) -> f64 {
    let [r, g, b] = color.channels().map(linear);
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn contrast_ratio(a: Color, b: Color) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// `color` moved toward `toward` until it reaches `ratio` against
/// `background`, for palettes whose dim foregrounds are too faint.
fn legible(color: Color, background: Color, toward: Color, ratio: f64) -> Color {
    (0..=10)
        .map(|step| mix(color, toward, f64::from(step) / 10.0))
        .find(|candidate| contrast_ratio(*candidate, background) >= ratio)
        .unwrap_or(toward)
}

/// `a` moved toward `b` by `amount`, in sRGB.
fn mix(a: Color, b: Color, amount: f64) -> Color {
    let (a, b) = (a.channels(), b.channels());
    Color::from_channels([0, 1, 2].map(|index| a[index] + (b[index] - a[index]) * amount))
}

impl Scheme {
    /// Material roles from a base16 palette, as Stylix themes applications:
    /// the background ramp becomes the surfaces, blue the primary accent,
    /// cyan and magenta the secondary and tertiary, red the errors.
    pub(crate) fn from_base16(colors: &Base16, dark: bool) -> Self {
        let background = colors.base00;
        let container = |accent| mix(accent, background, 0.65);
        let on_container = |accent| mix(accent, colors.base07, 0.6);
        Self {
            primary: colors.base0d,
            on_primary: background,
            primary_container: container(colors.base0d),
            on_primary_container: on_container(colors.base0d),
            secondary: colors.base0c,
            on_secondary: background,
            secondary_container: mix(colors.base02, colors.base0c, 0.25),
            on_secondary_container: colors.base06,
            tertiary: colors.base0e,
            on_tertiary: background,
            tertiary_container: container(colors.base0e),
            on_tertiary_container: on_container(colors.base0e),
            error: colors.base08,
            on_error: background,
            error_container: container(colors.base08),
            on_error_container: on_container(colors.base08),
            surface: background,
            surface_dim: if dark {
                background
            } else {
                mix(background, colors.base02, 0.5)
            },
            surface_bright: mix(background, colors.base02, if dark { 1.0 } else { 0.0 }),
            surface_container_lowest: mix(
                background,
                Color(if dark { 0x000000ff } else { 0xffffffff }),
                0.25,
            ),
            surface_container_low: mix(background, colors.base01, 0.5),
            surface_container: colors.base01,
            surface_container_high: mix(colors.base01, colors.base02, 0.5),
            surface_container_highest: colors.base02,
            on_surface: colors.base05,
            on_surface_variant: legible(colors.base04, colors.base01, colors.base05, 4.5),
            outline: legible(colors.base03, background, colors.base05, 3.0),
            outline_variant: colors.base02,
            inverse_surface: colors.base05,
            inverse_on_surface: background,
            inverse_primary: mix(colors.base0d, background, 0.4),
            success: colors.base0b,
            warning: colors.base0a,
        }
    }

    /// Material's tonal-spot scheme for a seed color.
    pub(crate) fn new(seed: Color, dark: bool) -> Self {
        let source = Lch::from_color(seed);
        let hue = source.hue;
        let palette = |hue: f64, chroma: f64| TonalPalette {
            hue: hue.rem_euclid(360.0),
            chroma,
        };
        let primary = palette(hue, source.chroma.max(48.0));
        let secondary = palette(hue, 20.0);
        let tertiary = palette(hue + 60.0, 32.0);
        let neutral = palette(hue, 5.0);
        let variant = palette(hue, 10.0);
        let error = palette(25.0, 64.0);
        let success = palette(harmonize(145.0, hue), 48.0);
        let warning = palette(harmonize(80.0, hue), 56.0);
        let n = |tone| neutral.tone(tone);
        let v = |tone| variant.tone(tone);
        // (accent, on accent, container, on container) tones.
        let (accent, on_accent, container, on_container) = if dark {
            (80.0, 20.0, 30.0, 90.0)
        } else {
            (40.0, 100.0, 90.0, 10.0)
        };
        let tone = |light: f64, dark_tone: f64| if dark { dark_tone } else { light };
        Self {
            primary: primary.tone(accent),
            on_primary: primary.tone(on_accent),
            primary_container: primary.tone(container),
            on_primary_container: primary.tone(on_container),
            secondary: secondary.tone(accent),
            on_secondary: secondary.tone(on_accent),
            secondary_container: secondary.tone(container),
            on_secondary_container: secondary.tone(on_container),
            tertiary: tertiary.tone(accent),
            on_tertiary: tertiary.tone(on_accent),
            tertiary_container: tertiary.tone(container),
            on_tertiary_container: tertiary.tone(on_container),
            error: error.tone(accent),
            on_error: error.tone(on_accent),
            error_container: error.tone(container),
            on_error_container: error.tone(on_container),
            surface: n(tone(98.0, 6.0)),
            surface_dim: n(tone(87.0, 6.0)),
            surface_bright: n(tone(98.0, 24.0)),
            surface_container_lowest: n(tone(100.0, 4.0)),
            surface_container_low: n(tone(96.0, 10.0)),
            surface_container: n(tone(94.0, 12.0)),
            surface_container_high: n(tone(92.0, 17.0)),
            surface_container_highest: n(tone(90.0, 22.0)),
            on_surface: n(tone(10.0, 90.0)),
            on_surface_variant: v(tone(30.0, 80.0)),
            outline: v(tone(50.0, 60.0)),
            outline_variant: v(tone(80.0, 30.0)),
            inverse_surface: n(tone(20.0, 90.0)),
            inverse_on_surface: n(tone(95.0, 20.0)),
            inverse_primary: primary.tone(tone(80.0, 40.0)),
            success: success.tone(accent),
            warning: warning.tone(accent),
        }
    }
}

/// The resolved modern theme.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Style {
    pub scheme: Scheme,
    pub dark: bool,
    seed_hue: f64,
    /// Axis colors from a base16 palette's accents.
    accents: Option<[Color; 6]>,
}

impl Style {
    pub(crate) fn new(theme: &ModernTheme) -> Self {
        let mut scheme = match theme.base16 {
            Some(base16) => Scheme::from_base16(&base16, theme.dark),
            None => Scheme::new(theme.seed, theme.dark),
        };
        theme.colors.apply(&mut scheme);
        let accent = theme.base16.map_or(theme.seed, |base16| base16.base0d);
        Self {
            scheme,
            dark: theme.dark,
            seed_hue: Lch::from_color(accent).hue,
            accents: theme.base16.map(|base16| {
                [
                    base16.base0d,
                    base16.base0b,
                    base16.base09,
                    base16.base0c,
                    base16.base0e,
                    base16.base08,
                ]
            }),
        }
    }

    pub(crate) fn get(cx: &App) -> Self {
        cx.global::<Interface>().style
    }

    /// The window background.
    pub(crate) fn background(&self) -> Hsla {
        self.scheme.surface.hsla()
    }

    /// A surface container tier, from 0 (lowest) to 4 (highest).
    pub(crate) fn container(&self, tier: u8) -> Hsla {
        let scheme = &self.scheme;
        let color = match tier {
            0 => scheme.surface_container_lowest,
            1 => scheme.surface_container_low,
            2 => scheme.surface_container,
            3 => scheme.surface_container_high,
            _ => scheme.surface_container_highest,
        };
        color.hsla()
    }

    /// The color identifying one axis in strips and the device view. Hues
    /// step around the seed so neighbours stay distinct and harmonious.
    pub(crate) fn axis_color(&self, index: usize) -> Hsla {
        if let Some(accents) = self.accents {
            return accents[index % accents.len()].hsla();
        }
        const STEPS: [f64; 6] = [0.0, 200.0, 120.0, 300.0, 60.0, 240.0];
        let hue = self.seed_hue + STEPS[index % STEPS.len()];
        TonalPalette { hue, chroma: 52.0 }
            .tone(if self.dark { 78.0 } else { 45.0 })
            .hsla()
    }
}

/// Interface settings and the resolved modern theme.
#[derive(Clone, Debug)]
pub(crate) struct Interface {
    /// The saved settings, without the overlay.
    pub settings: InterfaceSettings,
    /// Theme values from `theme.json` and the file they came from.
    pub overlay: Option<(std::path::PathBuf, ThemeOverlay)>,
    pub style: Style,
    /// The interface font family.
    pub font: gpui::SharedString,
}

impl Global for Interface {}

impl Interface {
    pub(crate) fn new(
        settings: InterfaceSettings,
        overlay: Option<(std::path::PathBuf, ThemeOverlay)>,
    ) -> Self {
        let theme = match &overlay {
            Some((_, overlay)) => overlay.apply(&settings.modern),
            None => settings.modern.clone(),
        };
        let style = Style::new(&theme);
        let font = theme
            .font
            .filter(|font| !font.trim().is_empty())
            .map_or_else(|| crate::assets::FONT_FAMILY.into(), Into::into);
        Self {
            settings,
            overlay,
            style,
            font,
        }
    }

    pub(crate) fn get(cx: &App) -> &Self {
        cx.global::<Self>()
    }

    pub(crate) fn modern(cx: &App) -> bool {
        cx.try_global::<Self>()
            .is_some_and(|interface| interface.settings.style == InterfaceStyle::Modern)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dashboard_theme_loads_with_mixer_roles() -> Result<(), serde_json::Error> {
        let theme: ModernTheme = serde_json::from_str(
            r##"{
                "preset": "daylight",
                "radius": 16,
                "font_size": 14,
                "colors": {
                    "accent": "#5b8cff",
                    "primary": "#0061a4",
                    "border": "#dfe2e6",
                    "on_accent": "#08160f"
                },
                "glass": {"enabled": true, "opacity": 0.75}
            }"##,
        )?;
        assert!(!theme.dark);
        assert_eq!(theme.seed, Color(0x158a52ff));
        assert_eq!(theme.colors.primary, Some(Color(0x0061a4ff)));
        assert_eq!(theme.colors.outline, Some(Color(0xdfe2e6ff)));
        assert_eq!(theme.colors.on_primary, Some(Color(0x08160fff)));
        let saved = serde_json::to_value(&theme)?;
        assert!(saved.get("preset").is_none());
        assert!(saved["colors"].get("accent").is_none());
        Ok(())
    }

    fn contrast(a: Color, b: Color) -> f64 {
        let luminance = |color: Color| {
            let [r, g, b] = color.channels().map(linear);
            0.2126 * r + 0.7152 * g + 0.0722 * b
        };
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn colors_round_trip_as_hex_text() -> Result<(), serde_json::Error> {
        for text in ["#1e2126", "#1e2126cc"] {
            let color: Color = serde_json::from_str(&format!("\"{text}\""))?;
            assert_eq!(color.to_string(), text);
        }
        assert!(serde_json::from_str::<Color>("\"1e2126\"").is_err());
        assert!(serde_json::from_str::<Color>("\"#1e212\"").is_err());
        Ok(())
    }

    #[test]
    fn tones_are_lightness_and_survive_the_round_trip() {
        for color in [0x6750a4ff, 0x34c77bff, 0x000000ff, 0xffffffff] {
            let lch = Lch::from_color(Color(color));
            assert_eq!(lch.to_color(), Some(Color(color)));
        }
        let palette = TonalPalette {
            hue: 290.0,
            chroma: 48.0,
        };
        for tone in [0.0, 10.0, 40.0, 80.0, 100.0] {
            let measured = Lch::from_color(palette.tone(tone)).tone;
            assert!((measured - tone).abs() < 1.0, "{tone} -> {measured}");
        }
    }

    #[test]
    fn roles_keep_material_contrast_in_both_modes() {
        for dark in [false, true] {
            let scheme = Scheme::new(Color(0x6750a4ff), dark);
            assert!(contrast(scheme.primary, scheme.on_primary) >= 4.5);
            assert!(contrast(scheme.on_surface, scheme.surface) >= 7.0);
            assert!(contrast(scheme.on_surface_variant, scheme.surface_container) >= 4.5);
            assert!(contrast(scheme.on_secondary_container, scheme.secondary_container) >= 4.5);
        }
    }

    #[test]
    fn overrides_replace_only_named_roles() -> Result<(), serde_json::Error> {
        let theme: ModernTheme = serde_json::from_value(serde_json::json!({
            "seed": "#0061a4",
            "dark": false,
            "colors": { "primary": "#ff0080" },
        }))?;
        let style = Style::new(&theme);
        let generated = Scheme::new(Color(0x0061a4ff), false);
        assert_eq!(style.scheme.primary, Color(0xff0080ff));
        assert_eq!(style.scheme.surface, generated.surface);
        assert!(
            serde_json::from_value::<ColorOverrides>(serde_json::json!({ "primery": "#000000" }))
                .is_err()
        );
        let mut overrides = ColorOverrides::default();
        for name in ColorOverrides::NAMES {
            assert!(generated.get(name).is_some(), "{name}");
            overrides.set(name, Some(Color(0x123456ff)));
            assert_eq!(overrides.get(name), Some(Color(0x123456ff)));
        }
        Ok(())
    }

    /// Catppuccin Mocha, as Stylix supplies it.
    fn mocha() -> Base16 {
        let c = |value: u32| Color((value << 8) | 0xff);
        Base16 {
            base00: c(0x1e1e2e),
            base01: c(0x181825),
            base02: c(0x313244),
            base03: c(0x45475a),
            base04: c(0x585b70),
            base05: c(0xcdd6f4),
            base06: c(0xf5e0dc),
            base07: c(0xb4befe),
            base08: c(0xf38ba8),
            base09: c(0xfab387),
            base0a: c(0xf9e2af),
            base0b: c(0xa6e3a1),
            base0c: c(0x94e2d5),
            base0d: c(0x89b4fa),
            base0e: c(0xcba6f7),
            base0f: c(0xf2cdcd),
        }
    }

    #[test]
    fn base16_palettes_map_to_material_roles() {
        let palette = mocha();
        assert!(palette.dark());
        let scheme = Scheme::from_base16(&palette, true);
        assert_eq!(scheme.surface, palette.base00);
        assert_eq!(scheme.primary, palette.base0d);
        assert_eq!(scheme.on_surface, palette.base05);
        assert_eq!(scheme.error, palette.base08);
        assert!(contrast(scheme.primary, scheme.on_primary) >= 4.5);
        assert!(contrast(scheme.on_surface, scheme.surface_container) >= 4.5);
        assert!(contrast(scheme.on_surface_variant, scheme.surface_container) >= 4.5);
        assert!(contrast(scheme.outline, scheme.surface) >= 3.0);
        assert!(contrast(scheme.on_secondary_container, scheme.secondary_container) >= 3.0);
    }

    #[test]
    fn stylix_overlays_take_precedence_without_changing_saved_settings()
    -> Result<(), serde_json::Error> {
        let overlay: ThemeOverlay = serde_json::from_value(serde_json::json!({
            "source": "Stylix",
            "base16": {
                "base00": "#1e1e2e", "base01": "#181825", "base02": "#313244",
                "base03": "#45475a", "base04": "#585b70", "base05": "#cdd6f4",
                "base06": "#f5e0dc", "base07": "#b4befe", "base08": "#f38ba8",
                "base09": "#fab387", "base0A": "#f9e2af", "base0B": "#a6e3a1",
                "base0C": "#94e2d5", "base0D": "#89b4fa", "base0E": "#cba6f7",
                "base0F": "#f2cdcd"
            },
            "font": "Inter"
        }))?;
        let saved = ModernTheme {
            dark: false,
            ..ModernTheme::default()
        };
        let theme = overlay.apply(&saved);
        assert!(theme.dark, "the base16 polarity wins");
        assert_eq!(theme.base16, Some(mocha()));
        assert_eq!(theme.font.as_deref(), Some("Inter"));
        assert!(!saved.dark && saved.base16.is_none());
        let interface = Interface::new(
            InterfaceSettings::default(),
            Some((std::path::PathBuf::from("theme.json"), overlay)),
        );
        assert_eq!(interface.style.scheme.primary, mocha().base0d);
        assert_eq!(interface.font.as_ref(), "Inter");
        assert!(
            serde_json::from_value::<ThemeOverlay>(serde_json::json!({ "colour": 1 })).is_err()
        );
        Ok(())
    }

    #[test]
    fn harmonized_hues_move_at_most_fifteen_degrees() {
        assert_eq!(harmonize(145.0, 145.0), 145.0);
        assert_eq!(harmonize(145.0, 300.0), 160.0);
        assert_eq!(harmonize(145.0, 30.0), 130.0);
        assert!((harmonize(10.0, 350.0) - 355.0).abs() < 1e-9);
    }
}
