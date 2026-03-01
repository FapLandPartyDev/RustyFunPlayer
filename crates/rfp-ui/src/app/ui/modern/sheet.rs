//! Axis and settings sheets in the mixer.

use gpui::{
    AnyElement, AppContext, Bounds, Context, DragMoveEvent, ElementId, Hsla, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Pixels, Render, SharedString,
    StatefulInteractiveElement, Styled, Window, canvas, div, point, prelude::FluentBuilder, px,
    rgb,
};
use gpui_base::motion::transition;
use gpui_component::{
    FocusTrapElement, Icon, IconName, Sizable,
    button::{Button, ButtonCustomVariant, ButtonVariants},
    input::NumberInput,
    menu::{DropdownMenu, PopupMenuItem},
};
use rfp_adapters::playback::PlaybackAction;
use rfp_core::{
    axis::AxisId,
    keyframes::Keyframe,
    playback::{AxisControl, providers::ProviderBank},
};

use super::{SIDEBAR_WIDTH, STRIP_CHIP_WIDTH, Sheet, reveal_in, section_label, status_dot};
use crate::app::{
    Player, display_text,
    motion::MotionSetting,
    timeline,
    ui::{
        material::{self, Toggle, Type, motion, shape},
        style::Style,
    },
    widgets::motion::Disclosure,
};
use crate::i18n::tr;

impl Player {
    pub(in crate::app) fn open_sheet(
        &mut self,
        sheet: Sheet,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focus = self
            .modern
            .sheet_focus
            .get_or_insert_with(|| cx.focus_handle())
            .clone();
        // The opener is captured before selecting the axis, which focuses
        // the classic interface's axis tab.
        // A pointer press on an axis name leaves focus wherever it was, so
        // only a keyboard opener is kept; otherwise closing returns focus to
        // the axis's own fader.
        let opener = window.focused(cx).filter(|_| {
            !focus.contains_focused(window, cx)
                && (window.last_input_was_keyboard() || !matches!(sheet, Sheet::Axis(_)))
        });
        if let Sheet::Axis(id) = sheet
            && let Some(index) = self.axes.iter().position(|axis| axis.id == id)
        {
            self.select_axis(index, window, cx);
        }
        if self.modern.sheet == Some(sheet) {
            self.close_sheet(window, cx);
            return;
        }
        self.modern.sheet = Some(sheet);
        self.modern.sheet_width = None;
        self.modern.expanded = None;
        self.modern.sheet_opener = opener;
        self.modern.shown = Some(sheet);
        focus.focus(window, cx);
        cx.notify();
    }

    /// Wraps an axis sheet row: when focus inside it came from the keyboard,
    /// the sheet scrolls until the whole row is visible.
    fn sheet_row(
        &self,
        key: &str,
        row: impl IntoElement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let key = SharedString::from(key.to_owned());
        let focus = window
            .use_keyed_state(
                ElementId::Name(format!("modern-sheet-row-{key}").into()),
                cx,
                |_, cx| cx.focus_handle(),
            )
            .read(cx)
            .clone();
        if window.last_input_was_keyboard()
            && focus.contains_focused(window, cx)
            && let Some((bounds, painted)) = self.modern.sheet_rows.borrow().get(&key).copied()
            && reveal_in(
                &self.modern.sheet_scroll,
                bounds.top(),
                bounds.bottom(),
                painted,
            )
        {
            window.refresh();
        }
        let rows = self.modern.sheet_rows.clone();
        let scroll = self.modern.sheet_scroll.clone();
        div()
            .relative()
            .track_focus(&focus)
            .child(row)
            .child(
                canvas(
                    move |bounds, _, _| {
                        rows.borrow_mut()
                            .insert(key.clone(), (bounds, scroll.offset().y));
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .into_any_element()
    }

    /// Closes the sheet and returns keyboard focus to what opened it, or to
    /// the axis's fader, so focus is never left on a control that is gone.
    pub(in crate::app) fn close_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let axis = match self.modern.sheet {
            Some(Sheet::Axis(id)) => self.axes.iter().position(|axis| axis.id == id),
            _ => None,
        };
        self.modern.sheet = None;
        let fallback = axis.and_then(|index| self.modern.fader_focus.borrow().get(&index).cloned());
        if let Some(target) = self.modern.sheet_opener.take().or(fallback) {
            target.focus(window, cx);
        }
        cx.notify();
    }

    pub(super) fn side_sheet(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let open = self.modern.sheet.is_some();
        // An expanded Advanced setting scrolls to whichever control Tab reaches.
        let expanded = open && self.modern.expanded.is_some();
        if expanded != cx.has_global::<crate::app::widgets::RevealScroll>() {
            if expanded {
                cx.set_global(crate::app::widgets::RevealScroll(
                    self.modern.sheet_scroll.clone(),
                ));
            } else {
                cx.remove_global::<crate::app::widgets::RevealScroll>();
            }
        }
        // Entering decelerates, leaving accelerates.
        let progress = transition(
            "modern-sheet",
            if open { 1.0_f32 } else { 0.0 },
            if open {
                motion::tween(motion::MEDIUM4, motion::emphasized_decelerate())
            } else {
                motion::tween(motion::SHORT4, motion::emphasized_accelerate())
            },
            window,
            cx,
        );
        if !open && progress <= 0.0 {
            // A tile's settings stay on screen until its sheet has left.
            if self.modern.shown.take() == Some(Sheet::Tile) {
                self.end_tile_edit(cx);
            }
        }
        if progress < 1.0 && progress > 0.0 {
            window.request_animation_frame();
        }
        let sheet = self.modern.shown?;
        // The axis sheet edits the selected axis; it closes rather than
        // follow when the axis disappears or another one is selected.
        if let Sheet::Axis(id) = sheet
            && self
                .axes
                .get(self.selected)
                .is_none_or(|axis| axis.id != id)
        {
            self.modern.close();
            return None;
        }
        let style = Style::get(cx);
        let scheme = style.scheme;
        let (leading, title, body): (Option<AnyElement>, SharedString, AnyElement) = match sheet {
            Sheet::Media => (
                None,
                tr().msg_ui_sheet_media().into(),
                material::card(3, cx)
                    .p(px(12.0))
                    .child(self.media_file_field(window, cx))
                    .into_any_element(),
            ),
            Sheet::Source => (
                None,
                tr().msg_ui_source_settings().into(),
                self.source_sheet(cx).into_any_element(),
            ),
            Sheet::Tile => {
                // The sheet closes with its tile, such as when it is removed.
                let Some((title, body)) = self.tile_editor(window, cx) else {
                    self.modern.close();
                    self.end_tile_edit(cx);
                    return None;
                };
                (None, title, body.into_any_element())
            }
            Sheet::Axis(_) => {
                let index = self.selected;
                let axis = &self.axes[index];
                (
                    Some(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(status_dot(style.axis_color(index)))
                            .child(
                                Type::LabelLarge
                                    .apply(div())
                                    .text_color(scheme.on_surface_variant.hsla())
                                    .child(axis.id.to_string()),
                            )
                            .into_any_element(),
                    ),
                    axis.friendly_name.clone(),
                    self.axis_sheet(window, cx).into_any_element(),
                )
            }
        };
        // A modal-style side sheet: it slides over the page, so opening it
        // never reflows the strips or the device view.
        // Dragging widens the sheet from its own width, the narrowest, until
        // a sidebar's width of the page is left uncovered.
        let narrowest = sheet.width();
        let widest = (f32::from(window.viewport_size().width) - SIDEBAR_WIDTH).max(narrowest);
        let width = self
            .modern
            .sheet_width
            .map_or(narrowest, |width| f32::from(width).clamp(narrowest, widest));
        let offset = (width + 16.0) * (1.0 - progress);
        let focus = self
            .modern
            .sheet_focus
            .get_or_insert_with(|| cx.focus_handle())
            .clone();
        Some(
            div()
                .id("modern-sheet")
                .absolute()
                .top_0()
                .bottom_0()
                .right(px(-offset))
                .w(px(width))
                .occlude()
                .on_drag_move::<SheetResize>(cx.listener(
                    |this, event: &DragMoveEvent<SheetResize>, _, cx| {
                        this.modern.sheet_width =
                            Some(event.bounds.right() - event.event.position.x);
                        cx.notify();
                    },
                ))
                .child(self.live_cover())
                .child(
                    div()
                        .w(px(width))
                        .h_full()
                        .flex()
                        .flex_col()
                        .opacity(progress.clamp(0.0, 1.0))
                        .rounded_l(shape::LARGE)
                        .shadow_lg()
                        .border_l_1()
                        .border_color(scheme.outline_variant.hsla())
                        .bg(style.container(1))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .h(px(44.0))
                                .pl(px(16.0))
                                .pr(px(8.0))
                                .children(leading)
                                .child(
                                    Type::TitleMedium
                                        .apply(div())
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .child(title),
                                )
                                .child(
                                    material::icon_button(
                                        "modern-sheet-close",
                                        IconName::Close,
                                        tr().msg_common_close(),
                                        false,
                                        cx,
                                    )
                                    .on_click(cx.listener(
                                        |this, _, window, cx| {
                                            this.close_sheet(window, cx);
                                        },
                                    )),
                                ),
                        )
                        .child(
                            div()
                                .id("modern-sheet-scroll")
                                .track_scroll(&self.modern.sheet_scroll)
                                // A control scrolled away by the wheel must not
                                // act on the next key: focus returns to the sheet.
                                .on_scroll(cx.listener(
                                    |this, _: &gpui::ScrollEvent, window, cx| {
                                        if let Some(sheet) = this.modern.sheet_focus.clone()
                                            && sheet.contains_focused(window, cx)
                                            && !sheet.is_focused(window)
                                        {
                                            sheet.focus(window, cx);
                                        }
                                        // The page behind the sheet keeps its place.
                                        cx.stop_propagation();
                                    },
                                ))
                                .flex_1()
                                .min_h_0()
                                .overflow_y_scroll()
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(8.0))
                                        .px(px(8.0))
                                        .pb(px(12.0))
                                        .child(body),
                                ),
                        ),
                )
                .child(self.sheet_resize_handle(width, narrowest, widest, window, cx))
                // Tab and Shift+Tab wrap inside the sheet; nothing it covers
                // is reachable while it is open.
                .focus_trap("modern-sheet-trap", &focus)
                .into_any_element(),
        )
    }

    /// The sheet's leading edge, dragged or moved with the arrow keys to
    /// change the sheet's width.
    fn sheet_resize_handle(
        &self,
        width: f32,
        narrowest: f32,
        widest: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let focus = window
            .use_keyed_state("modern-sheet-resize", cx, |_, cx| cx.focus_handle())
            .read(cx)
            .clone();
        let line = Style::get(cx).scheme.outline.hsla();
        div()
            .id("modern-sheet-resize")
            .track_focus(&focus)
            .tab_stop(true)
            .role(gpui::Role::Splitter)
            .aria_label(tr().msg_ui_sheet_resize())
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(-RESIZE_HANDLE_WIDTH * 0.5))
            .w(px(RESIZE_HANDLE_WIDTH))
            .flex()
            .justify_center()
            .cursor_col_resize()
            .child(
                div()
                    .w(px(2.0))
                    .h_full()
                    .opacity(0.0)
                    .bg(line)
                    .group_hover("modern-sheet-resize", |line| line.opacity(1.0))
                    .when(
                        focus.is_focused(window) && window.last_input_was_keyboard(),
                        |line| line.opacity(1.0),
                    ),
            )
            .group("modern-sheet-resize")
            .on_drag(SheetResize, |_, _, _, cx| cx.new(|_| SheetResize))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                let width = match event.keystroke.key.as_str() {
                    "left" => width + RESIZE_STEP,
                    "right" => width - RESIZE_STEP,
                    "home" => narrowest,
                    "end" => widest,
                    _ => return,
                };
                cx.stop_propagation();
                this.modern.sheet_width = Some(px(width));
                cx.notify();
            }))
    }

    /// When sources are looked for: the classic interface's Media source
    /// settings.
    fn source_sheet(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let scheme = Style::get(cx).scheme;
        let [delay, interval] = self.source_scan.fields();
        let row = |label: String, supporting: String, field| {
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .min_h(px(52.0))
                .px(px(12.0))
                .py(px(4.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(Type::BodyMedium.apply(div()).child(label.clone()))
                        .child(
                            Type::BodySmall
                                .apply(div())
                                .text_color(scheme.on_surface_variant.hsla())
                                .child(supporting),
                        ),
                )
                .child(
                    div().w(px(124.0)).flex_shrink_0().child(
                        NumberInput::new(field)
                            .small()
                            .suffix("ms")
                            .accessibility_label(label),
                    ),
                )
        };
        let tr = tr();
        material::card(3, cx)
            .overflow_hidden()
            .py(px(8.0))
            .child(row(
                tr.msg_ui_sheet_scan_delay(),
                tr.msg_ui_sheet_scan_delay_detail(),
                delay,
            ))
            .child(row(
                tr.msg_ui_sheet_scan_interval(),
                tr.msg_ui_sheet_scan_interval_detail(),
                interval,
            ))
    }

    fn axis_sheet(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let style = Style::get(cx);
        let scheme = style.scheme;
        let index = self.selected;
        let axis = &self.axes[index];
        let id = axis.id;
        let settings = axis.settings.clone();
        let frames = axis
            .resource
            .as_ref()
            .and_then(|resource| resource.keyframes.clone());
        let switch = |key: &'static str,
                      label: String,
                      supporting: Option<String>,
                      checked: bool,
                      action: fn(AxisId) -> PlaybackAction,
                      cx: &mut Context<Self>| {
            let owner = cx.entity().downgrade();
            material::list_row(ElementId::Name(format!("modern-axis-{key}").into()), cx)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(Type::BodyMedium.apply(div()).child(label.clone()))
                        .children(supporting.map(|text| {
                            Type::BodySmall
                                .apply(div())
                                .text_color(scheme.on_surface_variant.hsla())
                                .child(text)
                        })),
                )
                .child(
                    Toggle::new(
                        ElementId::Name(format!("modern-axis-switch-{key}").into()),
                        label,
                        checked,
                    )
                    .on_change(move |_, _, _, cx| {
                        let _ = owner.update(cx, |this, cx| this.playback_command(action(id), cx));
                    }),
                )
        };
        let mut motion_rows = Vec::with_capacity(MotionSetting::ALL.len());
        for setting in MotionSetting::ALL {
            // Each setting expands in place, one at a time, so its controls
            // sit under its name and the rest of the sheet stays in view.
            let expanded = self.modern.expanded == Some(setting);
            let disclosure = Disclosure::new(
                ElementId::Name(format!("modern-motion-disclosure-{id}-{setting:?}").into()),
                expanded,
                window,
                cx,
            );
            let row = Button::new(("modern-motion-setting", setting as usize))
                .custom(
                    ButtonCustomVariant::new(cx)
                        .color(gpui::transparent_black())
                        .foreground(scheme.on_surface.hsla())
                        .hover(scheme.on_surface.hsla().opacity(0.08))
                        .active(scheme.on_surface.hsla().opacity(0.10)),
                )
                .w_full()
                .h(px(44.0))
                .px(px(12.0))
                .rounded_none()
                .justify_start()
                .accessibility_label(setting.label())
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .w_full()
                        .child(
                            Icon::default()
                                .path(setting.icon())
                                .size(px(18.0))
                                .text_color(if expanded {
                                    scheme.primary.hsla()
                                } else {
                                    scheme.on_surface_variant.hsla()
                                }),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .items_start()
                                .child(Type::BodyMedium.apply(div()).child(setting.label()))
                                .child(
                                    Type::BodySmall
                                        .apply(div())
                                        .truncate()
                                        .text_color(scheme.on_surface_variant.hsla())
                                        .child(setting.summary(&settings)),
                                ),
                        )
                        .child(
                            disclosure
                                .icon()
                                .size(px(14.0))
                                .text_color(scheme.on_surface_variant.hsla()),
                        ),
                );
            let focus = self
                .modern
                .motion_focus
                .borrow_mut()
                .entry(setting as usize)
                .or_insert_with(|| cx.focus_handle().tab_stop(true))
                .clone();
            let row = row
                .track_focus(&focus)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.modern.expanded =
                        (this.modern.expanded != Some(setting)).then_some(setting);
                    cx.notify();
                }));
            let body = disclosure.body(|| {
                let player = cx.entity();
                div()
                    .px(px(12.0))
                    .pt(px(4.0))
                    .pb(px(12.0))
                    .child(window.use_keyed_state(
                        ElementId::Name(format!("modern-motion-page-{id}-{setting:?}").into()),
                        cx,
                        |_, _| crate::app::motion::MotionPage::new(&player, id, setting),
                    ))
            });
            let group = div()
                .flex()
                .flex_col()
                .when(expanded, |group| {
                    group.bg(scheme.on_surface.hsla().opacity(0.04))
                })
                .child(row)
                .children(body);
            let key = format!("motion-{}", setting as usize);
            motion_rows.push(self.sheet_row(&key, group, window, cx));
        }
        let tr = tr();
        div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        Type::TitleSmall
                            .apply(div())
                            .child(tr.msg_ui_sheet_next_seconds(PREVIEW_SECONDS)),
                    )
                    .child(curve_preview(
                        frames,
                        self.cursor,
                        settings.invert_script,
                        style.axis_color(index),
                        &style,
                    )),
            )
            .child(
                material::card(3, cx)
                    .overflow_hidden()
                    .py(px(8.0))
                    .child({
                        let row = switch(
                            "Invert",
                            tr.msg_ui_sheet_invert(),
                            None,
                            settings.invert_script,
                            PlaybackAction::ToggleAxisInvert,
                            cx,
                        );
                        self.sheet_row("invert", row, window, cx)
                    })
                    .child({
                        let row = switch(
                            "Lock script",
                            tr.msg_ui_sheet_lock_script(),
                            Some(tr.msg_ui_sheet_lock_script_detail()),
                            settings.lock_script,
                            PlaybackAction::ToggleAxisScriptLock,
                            cx,
                        );
                        self.sheet_row("lock", row, window, cx)
                    }),
            )
            .child(section_label(tr.msg_ui_sheet_advanced(), cx))
            .child(
                material::card(3, cx)
                    .overflow_hidden()
                    .py(px(8.0))
                    .children(motion_rows),
            )
            .child(section_label(tr.msg_ui_sheet_script(), cx))
            .child({
                let card = material::card(3, cx)
                    .p(px(8.0))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(self.script_menu(cx))
                            .child(self.axis_source_menu(index, false, cx)),
                    )
                    .child(self.axis_adjustments(window, cx));
                self.sheet_row("script", card, window, cx)
            })
    }

    /// The script and motion provider of one axis.
    /// `compact` fits the chip in a channel strip. The menu's popover wrapper
    /// sizes to its content, so the chip takes a fixed width and its label
    /// truncates inside it.
    pub(super) fn axis_source_menu(
        &self,
        index: usize,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let scheme = Style::get(cx).scheme;
        let axis = &self.axes[index];
        let id = axis.id;
        let script = axis
            .resource
            .as_ref()
            .and_then(|resource| resource.origin.name.as_ref())
            .map(display_text);
        let provider = axis.settings.selected_motion_provider.clone();
        let label: SharedString = match (&script, &provider) {
            (Some(script), _) => script.clone(),
            (None, Some(provider)) => crate::app::motion::provider_name(provider).into(),
            (None, None) => tr().msg_ui_axis_no_script().into(),
        };
        let has_script = script.is_some();
        let owner = cx.entity().downgrade();
        Button::new(("modern-axis-source", index))
            .custom(
                ButtonCustomVariant::new(cx)
                    .color(scheme.surface_container_highest.hsla())
                    .foreground(scheme.on_surface_variant.hsla())
                    .hover(material::layer(
                        scheme.surface_container_highest.hsla(),
                        scheme.on_surface.hsla(),
                        0.08,
                    ))
                    .active(material::layer(
                        scheme.surface_container_highest.hsla(),
                        scheme.on_surface.hsla(),
                        0.10,
                    )),
            )
            .h(px(24.0))
            .w(px(if compact { STRIP_CHIP_WIDTH } else { 200.0 }))
            // A strip's chip may sit behind the sheet.
            .tab_stop(!compact || self.modern.sheet.is_none())
            .min_w_0()
            // Long file names truncate inside the chip; the chevron keeps
            // its room.
            .overflow_hidden()
            .px(px(6.0))
            .rounded(shape::SMALL)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .w_full()
                    .max_w_full()
                    .min_w_0()
                    .child(
                        Type::LabelMedium
                            .apply(div())
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .child(label.clone()),
                    )
                    .child(
                        Icon::new(IconName::ChevronDown)
                            .size(px(12.0))
                            .flex_shrink_0(),
                    ),
            )
            .tooltip(tr().msg_ui_axis_source_tooltip(label.clone()))
            .accessibility_label(tr().msg_ui_axis_source_label(id.to_string(), label.clone()))
            .dropdown_menu(move |menu, _, _| {
                let load = owner.clone();
                let clear = owner.clone();
                let tr = tr();
                let mut menu = menu
                    .item(PopupMenuItem::new(tr.msg_ui_axis_load_script()).on_click(
                        move |_, window, cx| {
                            let _ = load.update(cx, |this, cx| {
                                this.select_axis(index, window, cx);
                                this.open_script(cx);
                            });
                        },
                    ))
                    .item(
                        PopupMenuItem::new(tr.msg_ui_axis_clear_script())
                            .disabled(!has_script)
                            .on_click(move |_, _, cx| {
                                let _ = clear.update(cx, |this, cx| {
                                    this.clear_axis_script(index, cx);
                                });
                            }),
                    )
                    .separator()
                    .item(PopupMenuItem::label(tr.msg_ui_axis_without_script()));
                for name in std::iter::once(None).chain(ProviderBank::NAMES.map(Some)) {
                    let owner = owner.clone();
                    let label = name.map_or_else(
                        || tr.msg_ui_axis_no_motion(),
                        crate::app::motion::provider_name,
                    );
                    menu = menu.item(
                        PopupMenuItem::new(label)
                            .checked(provider.as_deref() == name)
                            .on_click(move |_, _, cx| {
                                let _ = owner.update(cx, |this, cx| {
                                    this.playback_command(
                                        PlaybackAction::AxisControl {
                                            axis: id,
                                            control: AxisControl::SelectMotionProvider(
                                                name.map(Into::into),
                                            ),
                                        },
                                        cx,
                                    );
                                });
                            }),
                    );
                }
                menu
            })
    }
}

/// Wide enough to grab the sheet's edge.
const RESIZE_HANDLE_WIDTH: f32 = 8.0;
const RESIZE_STEP: f32 = 16.0;

/// A drag of the sheet's leading edge.
struct SheetResize;

impl Render for SheetResize {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

const PREVIEW_SECONDS: f64 = 8.0;
const SAMPLES: usize = 96;

/// The script ahead of the playback position, colored by speed like the heatmap.
fn curve_preview(
    frames: Option<std::sync::Arc<rfp_core::keyframes::Keyframes>>,
    cursor: f64,
    invert: bool,
    line: Hsla,
    style: &Style,
) -> impl IntoElement {
    let scheme = style.scheme;
    let samples = frames.filter(|frames| frames.len() >= 2).map(|frames| {
        sample(
            &frames,
            if cursor.is_finite() { cursor } else { 0.0 },
            invert,
        )
    });
    let has_samples = samples.is_some();
    div()
        .relative()
        .h(px(96.0))
        .rounded(shape::MEDIUM)
        .bg(scheme.surface_container_highest.hsla())
        .overflow_hidden()
        .child(
            canvas(
                |_, _, _| {},
                move |bounds: Bounds<Pixels>, (), window, _| {
                    if let Some(samples) = &samples {
                        paint_curve(samples, bounds, line, window);
                    }
                },
            )
            .absolute()
            .inset_0(),
        )
        .when(!has_samples, |preview| {
            preview
                .flex()
                .items_center()
                .justify_center()
                .text_color(scheme.on_surface_variant.hsla())
                .child(
                    Type::BodyMedium
                        .apply(div())
                        .child(tr().msg_ui_sheet_no_script_ahead()),
                )
        })
}

fn sample(frames: &[Keyframe], start: f64, invert: bool) -> Vec<(f32, f32)> {
    let value_at = |time: f64| -> f64 {
        let next = frames.partition_point(|frame| frame.position <= time);
        let value = match next {
            0 => frames[0].value,
            index if index >= frames.len() => frames[frames.len() - 1].value,
            index => {
                let (a, b) = (frames[index - 1], frames[index]);
                let span = b.position - a.position;
                if span <= 0.0 {
                    b.value
                } else {
                    a.value + (b.value - a.value) * (time - a.position) / span
                }
            }
        };
        let value = value.clamp(0.0, 1.0);
        if invert { 1.0 - value } else { value }
    };
    (0..=SAMPLES)
        .map(|index| {
            let x = index as f64 / SAMPLES as f64;
            (x as f32, value_at(start + x * PREVIEW_SECONDS) as f32)
        })
        .collect()
}

fn heat(speed: f32) -> Hsla {
    let colors = timeline::COLORS;
    let index = ((speed / 4.0).clamp(0.0, 0.999) * colors.len() as f32) as usize;
    rgb(colors[index]).into()
}

fn paint_curve(samples: &[(f32, f32)], bounds: Bounds<Pixels>, line: Hsla, window: &mut Window) {
    let width = f32::from(bounds.size.width);
    let height = f32::from(bounds.size.height) - 8.0;
    let at = |(x, y): (f32, f32)| {
        point(
            bounds.origin.x + px(x * width),
            bounds.origin.y + px(4.0 + (1.0 - y) * height),
        )
    };
    let bottom = bounds.origin.y + bounds.size.height;
    let seconds = (PREVIEW_SECONDS / SAMPLES as f64) as f32;
    for pair in samples.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let speed = (b.1 - a.1).abs() / seconds;
        let mut fill = gpui::PathBuilder::fill();
        let (top_a, top_b) = (at(a), at(b));
        fill.move_to(top_a);
        fill.line_to(top_b);
        fill.line_to(point(top_b.x, bottom));
        fill.line_to(point(top_a.x, bottom));
        fill.close();
        if let Ok(path) = fill.build() {
            window.paint_path(path, heat(speed).opacity(0.55));
        }
    }
    let mut stroke = gpui::PathBuilder::stroke(px(2.0));
    for (index, &sample) in samples.iter().enumerate() {
        if index == 0 {
            stroke.move_to(at(sample));
        } else {
            stroke.line_to(at(sample));
        }
    }
    if let Ok(path) = stroke.build() {
        window.paint_path(path, line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_samples_follow_and_invert_the_script() {
        let frames = [
            Keyframe {
                position: 0.0,
                value: 0.0,
            },
            Keyframe {
                position: 8.0,
                value: 1.0,
            },
        ];
        let samples = sample(&frames, 0.0, false);
        assert_eq!(samples.len(), SAMPLES + 1);
        assert!((samples[SAMPLES / 2].1 - 0.5).abs() < 1e-6);
        assert!((sample(&frames, 0.0, true)[0].1 - 1.0).abs() < 1e-6);
        assert!(
            sample(&frames, 20.0, false)
                .iter()
                .all(|&(_, value)| value == 1.0)
        );
    }
}
