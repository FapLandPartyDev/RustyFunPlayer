//! Interchangeable interfaces over one shared feature set.
//!
//! Features are rendered by `Player` methods that do not know which
//! interface hosts them: source and output settings are chosen by exhaustive
//! matches over [`SourceKind`](super::settings::SourceKind) and
//! [`OutputKind`](super::settings::OutputKind), and every action goes through
//! the same `Player` methods. An interface ([`Shell`]) only decides where each
//! [`Surface`] appears. Its `place` function must name every surface, so a new
//! surface does not compile until each interface has placed it, and the
//! completeness test checks that every placement is rendered.

pub(super) mod classic;
pub(super) mod compatibility;
mod editor;
pub(super) mod material;
pub(super) mod modern;
pub(super) mod plugins;
pub(super) mod settings;
pub(crate) mod style;
mod theme_file;
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(super) mod tray;
mod welcome;

pub(super) use editor::InterfaceEditor;
pub(crate) use style::{Interface, InterfaceSettings, InterfaceStyle};
pub(crate) use theme_file::{load as load_theme_file, watch as watch_theme_file};

use gpui::{App, Window};
use gpui_component::{Theme, ThemeMode};

use super::theme::{self, ThemeSettings};

macro_rules! surfaces {
    ($($(#[doc = $doc:literal])* $name:ident,)*) => {
        /// A user-facing feature group that every interface must present.
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        pub(super) enum Surface {
            $($(#[doc = $doc])* $name,)*
        }

        impl Surface {
            pub const ALL: &[Self] = &[$(Self::$name,)*];
        }
    };
}

surfaces! {
    /// Plugin status, settings and application information.
    Commands,
    /// Plugin companion views.
    PluginViews,
    /// Media source selection, connection and source settings.
    Source,
    /// Transport, current files, offset, repositories, path rules,
    /// auto-skip, AB loop and sync settings.
    Media,
    /// Heatmap, seeking, curve preview and heatmap settings.
    Timeline,
    /// Chapters and bookmarks.
    Markers,
    /// Axis selection, scripts, invert and motion settings.
    Axes,
    /// Live axis values.
    Values,
    /// Output targets, their connections and settings.
    Outputs,
    /// Error notifications.
    Errors,
    /// The card that offers to connect an announced application or game.
    Connect,
}

/// Where an interface presents a surface.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Placement<R> {
    /// The surface is rendered in a region of the interface.
    In(R),
    /// The surface is presented as part of another surface, for example live
    /// values drawn inside axis rows.
    Within(Surface),
}

pub(super) trait Shell {
    type Region: Copy + Eq + std::fmt::Debug + 'static;

    /// Every region the interface renders. The completeness test requires
    /// each placement to name one of them.
    #[cfg_attr(not(test), expect(dead_code))]
    const REGIONS: &'static [Self::Region];

    /// Places every surface. Implementations match without a wildcard.
    fn place(surface: Surface) -> Placement<Self::Region>;

    /// Surfaces rendered directly in `region`, in [`Surface::ALL`] order.
    fn surfaces(region: Self::Region) -> impl Iterator<Item = Surface> {
        Surface::ALL
            .iter()
            .copied()
            .filter(move |&surface| Self::place(surface) == Placement::In(region))
    }
}

/// Classic theme settings adjusted to the active interface. The modern
/// interface derives its mode and accent from its own tokens.
pub(super) fn effective_theme(settings: ThemeSettings, cx: &App) -> ThemeSettings {
    match cx.try_global::<Interface>() {
        Some(interface) if interface.settings.style == InterfaceStyle::Modern => {
            let style = interface.style;
            ThemeSettings {
                dark: style.dark,
                primary: style.scheme.primary.0 >> 8,
                adjust_colors: false,
                ..settings
            }
        }
        _ => settings,
    }
}

/// Material surfaces for controls shared with the classic interface, so its
/// panels, dialogs and settings pages sit on the modern theme's colors.
pub(super) fn surfaces(cx: &App) -> Option<theme::Surfaces> {
    let interface = cx.try_global::<Interface>()?;
    if interface.settings.style != InterfaceStyle::Modern {
        return None;
    }
    let scheme = interface.style.scheme;
    let rgb = |color: style::Color| color.0 >> 8;
    Some(theme::Surfaces {
        workspace: rgb(scheme.surface),
        dialog: rgb(scheme.surface_container_low),
        panel: rgb(scheme.surface_container_high),
        toolbar: rgb(scheme.surface_container),
        ink: rgb(scheme.on_surface),
    })
}

/// Adapts toolkit colors and geometry, so controls shared with the classic
/// interface follow the modern tokens.
pub(super) fn refine_component_theme(cx: &mut App) {
    let Some(interface) = cx.try_global::<Interface>().cloned() else {
        return;
    };
    if interface.settings.style != InterfaceStyle::Modern {
        return;
    }
    let style = interface.style;
    let scheme = style.scheme;
    Theme::update(cx, |theme| {
        theme.font_family = interface.font.clone();
        theme.radius = material::shape::SMALL;
        theme.radius_lg = material::shape::LARGE;
        theme.window_radius = material::shape::MEDIUM;
        theme.background = style.container(1);
        theme.foreground = scheme.on_surface.hsla();
        theme.border = scheme.outline_variant.hsla();
        theme.input = scheme.outline.hsla();
        theme.popover = scheme.surface_container.hsla();
        theme.popover_foreground = scheme.on_surface.hsla();
        theme.muted = scheme.surface_container_highest.hsla();
        theme.muted_foreground = scheme.on_surface_variant.hsla();
        theme.secondary = scheme.secondary_container.hsla();
        theme.secondary_hover = material::layer(
            scheme.secondary_container.hsla(),
            scheme.on_secondary_container.hsla(),
            0.08,
        );
        theme.secondary_active = material::layer(
            scheme.secondary_container.hsla(),
            scheme.on_secondary_container.hsla(),
            0.10,
        );
        theme.secondary_foreground = scheme.on_secondary_container.hsla();
        theme.primary = scheme.primary.hsla();
        theme.primary_hover =
            material::layer(scheme.primary.hsla(), scheme.on_primary.hsla(), 0.08);
        theme.primary_active =
            material::layer(scheme.primary.hsla(), scheme.on_primary.hsla(), 0.10);
        theme.primary_foreground = scheme.on_primary.hsla();
        theme.accent = scheme.on_surface.hsla().opacity(0.08);
        theme.accent_foreground = scheme.on_surface.hsla();
        theme.list_hover = scheme.on_surface.hsla().opacity(0.08);
        theme.list_active = scheme.secondary_container.hsla();
        theme.ring = scheme.primary.hsla();
        theme.selection = scheme.primary.hsla().opacity(0.3);
        theme.window_border = scheme.outline_variant.hsla();
        theme.title_bar = style.background();
        theme.title_bar_border = scheme.outline_variant.hsla();
        theme.overlay = gpui::black().opacity(0.32);
        theme.switch = scheme.surface_container_highest.hsla();
        theme.slider_bar = scheme.primary.hsla();
        theme.slider_thumb = scheme.primary.hsla();
        theme.danger = scheme.error.hsla();
        theme.success = scheme.success.hsla();
        theme.warning = scheme.warning.hsla();
    });
}

/// Applies changed interface settings to the application and every window.
pub(super) fn apply_interface(settings: InterfaceSettings, cx: &mut App) {
    let previous = cx
        .try_global::<Interface>()
        .map(|interface| interface.settings.style);
    let overlay = cx
        .try_global::<Interface>()
        .and_then(|interface| interface.overlay.clone());
    cx.set_global(Interface::new(settings, overlay));
    let classic = theme::Palette::get(cx).saved;
    let dark = effective_theme(classic, cx).dark;
    if previous != Some(Interface::get(cx).settings.style) {
        // Reset all toolkit colors before the other interface refines them.
        Theme::change(
            if dark {
                ThemeMode::Dark
            } else {
                ThemeMode::Light
            },
            None,
            cx,
        );
        Theme::update(cx, |theme| {
            theme.radius = gpui::px(2.0);
            theme.radius_lg = gpui::px(2.0);
            theme.window_radius = gpui::px(0.0);
            theme.font_family = crate::assets::FONT_FAMILY.into();
        });
    }
    theme::apply_theme(classic, cx);
    cx.refresh_windows();
}

impl super::Player {
    /// Applies interface settings from the settings window or a profile.
    pub(super) fn set_interface(
        &mut self,
        settings: InterfaceSettings,
        window: &mut Window,
        cx: &mut gpui::Context<Self>,
    ) {
        let previous = Interface::get(cx).settings.style;
        apply_interface(settings, cx);
        let style = Interface::get(cx).settings.style;
        if style != previous {
            self.modern.close();
            #[cfg(target_os = "macos")]
            window.set_traffic_light_position(super::macos::traffic_lights(
                style == InterfaceStyle::Modern,
            ));
            match style {
                InterfaceStyle::Modern => {
                    if let Err(error) = self.window_resize.release(window) {
                        self.errors.report(
                            crate::i18n::tr()
                                .msg_ui_window_resize_release_failed(&error)
                                .into(),
                        );
                    }
                    let minimum = super::window_resize::outer_size(
                        window,
                        gpui::size(gpui::px(1240.0), gpui::px(820.0)),
                    );
                    let current = window.viewport_size();
                    if current.width < minimum.width || current.height < minimum.height {
                        window.resize(gpui::size(
                            current.width.max(minimum.width),
                            current.height.max(minimum.height),
                        ));
                    }
                }
                // The classic layout fits the window to its content again.
                InterfaceStyle::Classic => self.fitted_size = None,
                // Only a profile without a layout starts on the first start page.
                InterfaceStyle::Unset => {}
            }
        }
        self.sync_tray(window, cx);
        cx.notify();
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
impl super::Player {
    /// The tray icon needs a status notifier host or the macOS menu bar.
    pub(super) fn sync_tray(&mut self, _: &mut Window, _: &mut gpui::Context<Self>) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_complete<S: Shell>(name: &str) {
        for &surface in Surface::ALL {
            let mut current = surface;
            let mut steps = 0;
            loop {
                match S::place(current) {
                    Placement::In(region) => {
                        assert!(
                            S::REGIONS.contains(&region),
                            "{name} places {surface:?} in unrendered region {region:?}"
                        );
                        break;
                    }
                    Placement::Within(host) => {
                        assert_ne!(host, current, "{name} hosts {surface:?} in itself");
                        current = host;
                        steps += 1;
                        assert!(
                            steps < Surface::ALL.len(),
                            "{name} hosts {surface:?} in a cycle"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn every_interface_presents_every_surface() {
        assert_complete::<classic::Classic>("Classic");
        assert_complete::<modern::Modern>("Modern");
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        assert_complete::<tray::TrayShell>("Tray");
    }

    #[test]
    fn surfaces_are_listed_once() {
        for (index, surface) in Surface::ALL.iter().enumerate() {
            assert!(!Surface::ALL[index + 1..].contains(surface), "{surface:?}");
        }
    }

    #[test]
    fn interface_settings_default_to_no_layout() -> Result<(), serde_json::Error> {
        let settings: InterfaceSettings = serde_json::from_str("{}")?;
        assert_eq!(settings.style, InterfaceStyle::Unset);
        assert_eq!(serde_json::to_value(settings.style)?, "none");
        assert!(!settings.tray);
        assert!(settings.modern.dark);
        let settings: InterfaceSettings = serde_json::from_value(serde_json::json!({
            "style": "modern",
            "tray": true,
            "modern": { "seed": "#0061a4" },
        }))?;
        assert_eq!(settings.style, InterfaceStyle::Modern);
        assert_eq!(settings.modern.seed, style::Color(0x0061a4ff));
        Ok(())
    }

    #[test]
    fn first_start_asks_only_without_a_layout() {
        let unset = InterfaceSettings::default;
        // A plain profile asks.
        let mut settings = unset();
        assert!(settings.resolve_style(false, None));
        assert_eq!(settings.style, InterfaceStyle::Unset);
        // The Nix package's default and a managed profile choose classic.
        let mut settings = unset();
        assert!(!settings.resolve_style(false, Some("classic")));
        assert_eq!(settings.style, InterfaceStyle::Classic);
        let mut settings = unset();
        assert!(!settings.resolve_style(true, None));
        assert_eq!(settings.style, InterfaceStyle::Classic);
        let mut settings = unset();
        assert!(!settings.resolve_style(true, Some("modern")));
        assert_eq!(settings.style, InterfaceStyle::Modern);
        // An unknown default still asks; a chosen layout is kept.
        let mut settings = unset();
        assert!(settings.resolve_style(false, Some("none")));
        let mut settings = InterfaceSettings {
            style: InterfaceStyle::Modern,
            ..unset()
        };
        assert!(!settings.resolve_style(true, Some("classic")));
        assert_eq!(settings.style, InterfaceStyle::Modern);
        assert!(!InterfaceStyle::ALL.contains(&InterfaceStyle::Unset));
    }

    /// The JSON that `programs.rustyfunplayer.settings` generates in NixOS and
    /// Home Manager, with keys in Nix's sorted order.
    #[test]
    fn managed_nix_profile_loads_and_validates() -> Result<(), serde_json::Error> {
        let settings: crate::app::DesktopSettings = serde_json::from_str(
            r##"{
              "interface": {
                "modern": {
                  "colors": { "primary": "#5b8cff" },
                  "dark": false,
                  "seed": "#386a20"
                },
                "style": "modern",
                "tray": true
              }
            }"##,
        )?;
        assert!(settings.validate().is_ok());
        assert_eq!(settings.interface.style, InterfaceStyle::Modern);
        assert!(!settings.interface.modern.dark);
        assert_eq!(
            settings.interface.modern.colors.primary,
            style::Color::parse("#5b8cff")
        );
        Ok(())
    }
}
