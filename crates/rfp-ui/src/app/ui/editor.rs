//! Settings page for the interface, tray icon and the Material 3 theme.

use gpui::{
    Anchor, Context, Entity, IntoElement, ParentElement, Render, Styled, Subscription, WeakEntity,
    Window, div, prelude::*, px,
};
use gpui_component::{
    Disableable,
    button::{Button, ButtonVariants},
    color_picker::{ColorPicker, ColorPickerEvent, ColorPickerState},
    input::{Input, InputEvent, InputState},
    menu::{DropdownMenu, PopupMenuItem},
};

use super::{
    material::{self, ButtonKind, Disable, Toggle, Type, shape},
    style::{Color, ColorOverrides, Interface, InterfaceSettings, InterfaceStyle},
};
use crate::app::{Player, theme::Palette, widgets::toggle_switch};
use crate::i18n::tr;

/// Seed colors offered as swatches, as Material You offers wallpaper colors.
const SEEDS: [u32; 8] = [
    0x6750a4, 0x0061a4, 0x006a6a, 0x386a20, 0x7d5260, 0x984061, 0x8b5000, 0x5c5f61,
];

fn seed_color(rgb: u32) -> Color {
    Color((rgb << 8) | 0xff)
}

/// A seed has no transparency, so a picked color's alpha is dropped.
fn opaque(color: gpui::Hsla) -> Color {
    Color(Color::from(color).0 | 0xff)
}

pub(in crate::app) struct InterfaceEditor {
    player: WeakEntity<Player>,
    seed: Entity<InputState>,
    /// Chooses a seed outside the swatches; kept in step with `seed`.
    seed_picker: Entity<ColorPickerState>,
    font: Entity<InputState>,
    colors: Vec<(&'static str, Entity<InputState>)>,
    /// Fields whose text is not a color, named as in `ColorOverrides`, or
    /// "seed".
    invalid: std::collections::BTreeSet<&'static str>,
    /// Whether the individual color roles are expanded.
    roles: bool,
    _subscriptions: Vec<Subscription>,
}

impl InterfaceEditor {
    pub fn new(player: WeakEntity<Player>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = Interface::get(cx).settings.clone();
        let theme = &settings.modern;
        let seed = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(theme.seed.to_string())
                .placeholder("#6750a4")
        });
        let seed_picker =
            cx.new(|cx| ColorPickerState::new(window, cx).default_value(theme.seed.hsla()));
        let font = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(theme.font.clone().unwrap_or_default())
                .placeholder(tr().msg_ui_appearance_font_placeholder())
        });
        let mut subscriptions = vec![
            cx.subscribe(&font, |this, input, event, cx| {
                if !matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                    return;
                }
                let family = input.read(cx).value().trim().to_owned();
                this.update(cx, |settings| {
                    settings.modern.font = (!family.is_empty()).then_some(family);
                });
            }),
            cx.subscribe_in(&seed, window, |this, input, event, window, cx| {
                if !matches!(event, InputEvent::Change) {
                    return;
                }
                let color = Color::parse(&input.read(cx).value());
                this.mark("seed", color.is_none(), cx);
                if let Some(color) = color {
                    this.sync_seed_picker(color, window, cx);
                    this.update(cx, |settings| settings.modern.seed = color);
                }
            }),
            cx.subscribe_in(&seed_picker, window, |this, _, event, window, cx| {
                let ColorPickerEvent::Change(Some(color)) = event else {
                    return;
                };
                this.mark("seed", false, cx);
                let seed = opaque(*color);
                this.seed.update(cx, |input, cx| {
                    input.set_value(seed.to_string(), window, cx)
                });
                this.update(cx, |settings| settings.modern.seed = seed);
            }),
        ];
        let colors = ColorOverrides::NAMES
            .iter()
            .map(|&name| {
                let value = theme
                    .colors
                    .get(name)
                    .map(|color| color.to_string())
                    .unwrap_or_default();
                let input = cx.new(|cx| {
                    InputState::new(window, cx)
                        .default_value(value)
                        .placeholder(tr().msg_ui_appearance_role_placeholder())
                });
                subscriptions.push(cx.subscribe(&input, move |this, input, event, cx| {
                    if !matches!(event, InputEvent::Change) {
                        return;
                    }
                    let text = input.read(cx).value().trim().to_owned();
                    let color = if text.is_empty() {
                        None
                    } else {
                        let color = Color::parse(&text);
                        this.mark(name, color.is_none(), cx);
                        match color {
                            Some(color) => Some(color),
                            None => return,
                        }
                    };
                    this.mark(name, false, cx);
                    this.update(cx, |settings| settings.modern.colors.set(name, color));
                }));
                (name, input)
            })
            .collect();
        Self {
            player,
            seed,
            seed_picker,
            font,
            colors,
            invalid: Default::default(),
            roles: false,
            _subscriptions: subscriptions,
        }
    }

    fn mark(&mut self, field: &'static str, invalid: bool, cx: &mut Context<Self>) {
        let changed = if invalid {
            self.invalid.insert(field)
        } else {
            self.invalid.remove(field)
        };
        if changed {
            cx.notify();
        }
    }

    fn update(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut InterfaceSettings)) {
        let current = Interface::get(cx).settings.clone();
        let mut settings = current.clone();
        change(&mut settings);
        if settings == current {
            return;
        }
        match self.player.upgrade() {
            Some(player) => {
                let main = player.read(cx).main_window;
                let _ = main.update(cx, |_, window, cx| {
                    player.update(cx, |player, cx| player.set_interface(settings, window, cx));
                });
            }
            None => super::apply_interface(settings, cx),
        }
        cx.notify();
    }

    fn choose_seed(&mut self, seed: Color, window: &mut Window, cx: &mut Context<Self>) {
        self.mark("seed", false, cx);
        self.seed.update(cx, |input, cx| {
            input.set_value(seed.to_string(), window, cx)
        });
        self.sync_seed_picker(seed, window, cx);
        self.update(cx, |settings| settings.modern.seed = seed);
    }

    /// Shows `seed` in the picker without emitting a change. A seed the picker
    /// already shows is left alone, so a drag there is not written back into
    /// its sliders.
    fn sync_seed_picker(&mut self, seed: Color, window: &mut Window, cx: &mut Context<Self>) {
        self.seed_picker.update(cx, |picker, cx| {
            if picker.value().map(opaque) != Some(seed) {
                picker.set_value(seed.hsla(), window, cx);
            }
        });
    }

    fn reset_colors(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for (_, input) in &self.colors {
            input.update(cx, |input, cx| input.set_value("", window, cx));
        }
        self.update(cx, |settings| {
            settings.modern.colors = ColorOverrides::default()
        });
    }
}

/// What a theme file, such as the Stylix integration writes, decides.
struct Managed {
    colors: bool,
    font: bool,
    source: Option<String>,
}

impl Managed {
    fn get(interface: &Interface) -> Self {
        let overlay = interface.overlay.as_ref();
        let colors = overlay.is_some_and(|(_, overlay)| overlay.colors_managed());
        let font = overlay.is_some_and(|(_, overlay)| overlay.font.is_some());
        let source = overlay.map(|(path, overlay)| {
            let tr = tr();
            let source = overlay
                .source
                .clone()
                .unwrap_or_else(|| tr.msg_ui_appearance_managed_unnamed());
            let path = path.display().to_string();
            match (colors, font) {
                (true, true) => tr.msg_ui_appearance_managed_colors_and_font(source, path),
                (true, false) => tr.msg_ui_appearance_managed_colors(source, path),
                (false, true) => tr.msg_ui_appearance_managed_font(source, path),
                (false, false) => tr.msg_ui_appearance_managed_nothing(source, path),
            }
        });
        Self {
            colors,
            font,
            source,
        }
    }
}

impl InterfaceEditor {
    /// The Appearance page of the Material 3 settings window.
    fn material(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let interface = Interface::get(cx);
        let settings = interface.settings.clone();
        let scheme = interface.style.scheme;
        let managed = Managed::get(interface);
        let editor = cx.entity().downgrade();
        let switch = |id: &'static str,
                      label: String,
                      supporting: Option<String>,
                      checked: bool,
                      disabled: bool,
                      change: fn(&mut InterfaceSettings, bool),
                      cx: &mut Context<Self>| {
            let editor = editor.clone();
            material::list_row(id, cx)
                .px(px(16.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(Type::BodyLarge.apply(div()).child(label.clone()))
                        .children(supporting.map(|text| {
                            Type::BodyMedium
                                .apply(div())
                                .text_color(scheme.on_surface_variant.hsla())
                                .child(text)
                        })),
                )
                .child(
                    Toggle::new((id, 1_usize), label, checked)
                        .disabled(disabled)
                        .on_change(move |checked, _, _, cx| {
                            let _ = editor.update(cx, |editor, cx| {
                                editor.update(cx, |settings| change(settings, checked));
                            });
                        }),
                )
        };
        let field =
            |label: String, supporting: Option<String>, error: bool, control: gpui::AnyElement| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(16.0))
                    .min_h(px(56.0))
                    .px(px(16.0))
                    .py(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(Type::BodyLarge.apply(div()).child(label))
                            .children(supporting.map(|text| {
                                Type::BodyMedium
                                    .apply(div())
                                    .text_color(if error {
                                        scheme.error.hsla()
                                    } else {
                                        scheme.on_surface_variant.hsla()
                                    })
                                    .child(text)
                            })),
                    )
                    .child(control)
            };
        let styles = InterfaceStyle::ALL;
        let last = styles.len() - 1;
        let style_picker =
            div()
                .flex()
                .children(styles.into_iter().enumerate().map(|(position, style)| {
                    let editor = editor.clone();
                    material::segment(
                        ("appearance-style", position),
                        style.label(),
                        settings.style == style,
                        cx,
                    )
                    .when(position == 0, |button| button.rounded_l(shape::SMALL))
                    .when(position == last, |button| button.rounded_r(shape::SMALL))
                    .when(position > 0, |button| button.border_l_0())
                    .on_click(move |_, _, cx| {
                        let _ = editor.update(cx, |editor, cx| {
                            editor.update(cx, |settings| settings.style = style);
                        });
                    })
                }));
        let swatches = div().flex().gap(px(8.0)).children(SEEDS.map(|seed| {
            let color = seed_color(seed);
            let chosen = settings.modern.seed == color;
            div()
                .id(("appearance-seed", seed as usize))
                .size(px(28.0))
                .rounded_full()
                .bg(color.hsla())
                .flex()
                .items_center()
                .justify_center()
                .when(managed.colors, |swatch| swatch.opacity(0.38))
                .when(chosen, |swatch| {
                    swatch.child(
                        gpui_component::Icon::new(gpui_component::IconName::Check)
                            .size(px(16.0))
                            .text_color(gpui::white()),
                    )
                })
                .when(!managed.colors, |swatch| {
                    swatch.cursor_pointer().on_click(
                        cx.listener(move |this, _, window, cx| this.choose_seed(color, window, cx)),
                    )
                })
        }));
        let seed_invalid = self.invalid.contains("seed");
        let roles: Vec<_> = self
            .colors
            .iter()
            .map(|(name, input)| {
                let resolved = scheme
                    .get(name)
                    .map_or(gpui::transparent_black(), Color::hsla);
                let invalid = self.invalid.contains(name);
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .h(px(48.0))
                    .px(px(16.0))
                    .child(
                        div()
                            .size(px(24.0))
                            .flex_shrink_0()
                            .rounded_full()
                            .border_1()
                            .border_color(scheme.outline_variant.hsla())
                            .bg(resolved),
                    )
                    .child(
                        Type::BodyLarge
                            .apply(div())
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(role_label(name)),
                    )
                    .when(invalid, |row| {
                        row.child(
                            Type::BodySmall
                                .apply(div())
                                .text_color(scheme.error.hsla())
                                .child(tr().msg_ui_appearance_not_a_color()),
                        )
                    })
                    .child(
                        div()
                            .w(px(128.0))
                            .child(Input::new(input).disabled(managed.colors)),
                    )
            })
            .collect();
        let card = |cx: &mut Context<Self>| {
            material::card(2, cx)
                .flex()
                .flex_col()
                .py(px(8.0))
                .overflow_hidden()
        };
        let section = |title: String| {
            Type::TitleSmall
                .apply(div())
                .px(px(4.0))
                .pt(px(8.0))
                .text_color(scheme.primary.hsla())
                .child(title)
        };
        let tr = tr();
        div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .max_w(px(640.0))
            .child(section(tr.msg_ui_appearance_interface()))
            .child(
                card(cx)
                    .child(field(
                        tr.msg_ui_appearance_style(),
                        Some(tr.msg_ui_appearance_style_detail()),
                        false,
                        style_picker.into_any_element(),
                    ))
                    .children(
                        cfg!(any(target_os = "linux", target_os = "macos")).then(|| {
                            switch(
                                "appearance-tray",
                                tr.msg_ui_appearance_tray(),
                                Some(tr.msg_ui_appearance_tray_detail()),
                                settings.tray,
                                false,
                                |settings, enabled| settings.tray = enabled,
                                cx,
                            )
                        }),
                    ),
            )
            .child(section(tr.msg_ui_appearance_color_and_type()))
            .children(managed.source.map(|text| {
                Type::BodyMedium
                    .apply(div())
                    .px(px(4.0))
                    .text_color(scheme.on_surface_variant.hsla())
                    .child(text)
            }))
            .child(
                card(cx)
                    .child(field(
                        tr.msg_ui_appearance_seed(),
                        Some(if seed_invalid {
                            tr.msg_ui_appearance_seed_invalid()
                        } else {
                            tr.msg_ui_appearance_seed_detail()
                        }),
                        seed_invalid,
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            // A theme file decides the colors, so there is
                            // nothing to choose.
                            .when(!managed.colors, |control| {
                                control.child(
                                    ColorPicker::new(&self.seed_picker)
                                        .featured_colors(
                                            SEEDS.map(|seed| seed_color(seed).hsla()).to_vec(),
                                        )
                                        .anchor(Anchor::TopRight)
                                        .accessibility_label(tr.msg_ui_appearance_choose_seed()),
                                )
                            })
                            .child(
                                div()
                                    .w(px(128.0))
                                    .child(Input::new(&self.seed).disabled(managed.colors)),
                            )
                            .into_any_element(),
                    ))
                    .child(div().px(px(16.0)).pb(px(12.0)).child(swatches))
                    .child(switch(
                        "appearance-dark",
                        tr.msg_ui_appearance_dark(),
                        None,
                        settings.modern.dark,
                        managed.colors,
                        |settings, dark| settings.modern.dark = dark,
                        cx,
                    ))
                    .child(field(
                        tr.msg_ui_appearance_font(),
                        Some(tr.msg_ui_appearance_font_detail()),
                        false,
                        div()
                            .w(px(220.0))
                            .child(Input::new(&self.font).disabled(managed.font))
                            .into_any_element(),
                    )),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(section(tr.msg_ui_appearance_advanced_colors()))
                    .child(
                        material::button(
                            "appearance-roles",
                            ButtonKind::Text,
                            if self.roles {
                                tr.msg_ui_appearance_hide_roles()
                            } else {
                                tr.msg_ui_appearance_edit_roles()
                            },
                            None,
                            cx,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.roles = !this.roles;
                            cx.notify();
                        })),
                    ),
            )
            .when(self.roles, |page| {
                page.child(
                    Type::BodyMedium
                        .apply(div())
                        .px(px(4.0))
                        .text_color(scheme.on_surface_variant.hsla())
                        .child(tr.msg_ui_appearance_roles_hint()),
                )
                .child(card(cx).children(roles))
                .child(
                    div().child(
                        material::button(
                            "appearance-reset-colors",
                            ButtonKind::Tonal,
                            tr.msg_ui_appearance_reset_colors(),
                            None,
                            cx,
                        )
                        .m3_disabled(settings.modern.colors.is_empty(), cx)
                        .on_click(cx.listener(|this, _, window, cx| this.reset_colors(window, cx))),
                    ),
                )
            })
            .child(div().h(px(8.0)).rounded(shape::SMALL))
    }
}

impl Render for InterfaceEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if Interface::modern(cx) {
            return self.material(cx);
        }
        let palette = Palette::get(cx);
        let interface = Interface::get(cx);
        let settings = interface.settings.clone();
        let scheme = interface.style.scheme;
        let editor = cx.entity().downgrade();
        let style_editor = editor.clone();
        let tray_editor = editor.clone();
        let dark_editor = editor.clone();
        let underline = palette.tone(0xababab, 0x707070);
        let managed = Managed::get(interface);
        let tr = tr();
        div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(
                row(tr.msg_ui_appearance_interface_label()).child(
                    Button::new("interface-style")
                        .text()
                        .w(px(160.0))
                        .h(px(24.0))
                        .justify_start()
                        .border_b_1()
                        .border_color(underline)
                        .label(settings.style.label())
                        .dropdown_menu(move |menu, _, _| {
                            InterfaceStyle::ALL.into_iter().fold(menu, |menu, style| {
                                let editor = style_editor.clone();
                                menu.item(PopupMenuItem::new(style.label()).on_click(
                                    move |_, _, cx| {
                                        let _ = editor.update(cx, |editor, cx| {
                                            editor.update(cx, |settings| settings.style = style);
                                        });
                                    },
                                ))
                            })
                        }),
                ),
            )
            .children(
                cfg!(any(target_os = "linux", target_os = "macos")).then(|| {
                    row(tr.msg_ui_appearance_tray_label()).child(
                        toggle_switch(
                            cx,
                            "interface-tray",
                            tr.msg_ui_appearance_tray(),
                            settings.tray,
                        )
                        .on_change(move |enabled, _, _, cx| {
                            let _ = tray_editor.update(cx, |editor, cx| {
                                editor.update(cx, |settings| settings.tray = enabled);
                            });
                        }),
                    )
                }),
            )
            .child(note(tr.msg_ui_appearance_classic_note(), palette))
            .child(heading(tr.msg_ui_appearance_mixer_theme()))
            .children(managed.source.map(|text| {
                div()
                    .text_size(px(12.0))
                    .text_color(palette.mid)
                    .child(text)
            }))
            .child(
                row(tr.msg_ui_appearance_seed_label())
                    .child(
                        div()
                            .w(px(120.0))
                            .child(Input::new(&self.seed).disabled(managed.colors)),
                    )
                    .child(div().flex().gap(px(6.0)).children(SEEDS.map(|seed| {
                        let color = Color((seed << 8) | 0xff);
                        div()
                            .id(("interface-seed", seed as usize))
                            .size(px(22.0))
                            .rounded_full()
                            .bg(color.hsla())
                            .when(managed.colors, |swatch| swatch.opacity(0.38))
                            .when(settings.modern.seed == color, |swatch| {
                                swatch.border_2().border_color(underline)
                            })
                            .when(!managed.colors, |swatch| {
                                swatch.cursor_pointer().on_click(cx.listener(
                                    move |this, _, window, cx| this.choose_seed(color, window, cx),
                                ))
                            })
                    }))),
            )
            .child(
                row(tr.msg_ui_appearance_font_label()).child(
                    div()
                        .w(px(220.0))
                        .child(Input::new(&self.font).disabled(managed.font)),
                ),
            )
            .child(
                row(tr.msg_ui_appearance_dark_label()).child(
                    toggle_switch(
                        cx,
                        "interface-dark",
                        tr.msg_ui_appearance_dark(),
                        settings.modern.dark,
                    )
                    .disabled(managed.colors)
                    .on_change(move |dark, _, _, cx| {
                        let _ = dark_editor.update(cx, |editor, cx| {
                            editor.update(cx, |settings| settings.modern.dark = dark);
                        });
                    }),
                ),
            )
            .child(heading(tr.msg_ui_appearance_color_roles()))
            .child(note(tr.msg_ui_appearance_classic_roles_hint(), palette))
            .children(self.colors.iter().map(|(name, input)| {
                let resolved = scheme
                    .get(name)
                    .map_or(gpui::transparent_black(), Color::hsla);
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(div().w(px(180.0)).flex_shrink_0().child(role_label(name)))
                    .child(
                        div()
                            .size(px(18.0))
                            .flex_shrink_0()
                            .rounded(px(4.0))
                            .border_1()
                            .border_color(underline)
                            .bg(resolved),
                    )
                    .child(
                        div()
                            .w(px(120.0))
                            .child(Input::new(input).disabled(managed.colors)),
                    )
            }))
            .child(
                Button::new("interface-reset-colors")
                    .outline()
                    .mt(px(6.0))
                    .h(px(24.0))
                    .w(px(120.0))
                    .label(tr.msg_ui_appearance_reset_colors())
                    .disabled(settings.modern.colors.is_empty())
                    .on_click(cx.listener(|this, _, window, cx| this.reset_colors(window, cx))),
            )
    }
}

fn row(label: String) -> gpui::Div {
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .min_h(px(24.0))
        .gap(px(10.0))
        .child(div().w(px(130.0)).flex_shrink_0().child(label))
}

fn heading(text: String) -> gpui::Div {
    div()
        .mt(px(8.0))
        .font_weight(gpui::FontWeight::BOLD)
        .child(text)
}

fn note(text: String, palette: Palette) -> gpui::Div {
    div()
        .text_size(px(12.0))
        .text_color(palette.tone(0x595959, 0xbfbfbf))
        .child(text)
}

fn role_label(name: &str) -> String {
    let mut label = name.replace('_', " ");
    if let Some(first) = label.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    label
}
