//! Read-only axis values from the motion owner's snapshots. The original
//! percentage converter rounds before scaling; the resulting bits are kept
//! until the final conversion to GPUI's pixel coordinates.

use gpui::{Bounds, Context, IntoElement, Window, canvas, div, fill, prelude::*, px, size};
use rfp_core::playback::AxisState;

use super::{
    Player,
    theme::Palette,
    widgets::{all_small_caps, motion::Disclosure, toolbar_button},
};
use crate::i18n::tr;

impl Player {
    pub(super) fn values(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let disclosure =
            Disclosure::new("axis-values-disclosure", self.values_expanded, window, cx);
        let palette = Palette::get(cx);
        // During playback, draw the bars from the owner's per-tick values on
        // every display frame instead of only at its UI refresh notifications.
        let client = self.playback.client();
        let live = self.values_expanded && client.clock().playing;
        let mut states = Vec::new();
        if live {
            client.axis_states(&mut states);
            window.request_animation_frame();
        }
        let value = |axis: &super::AxisScript| {
            states
                .iter()
                .find(|(id, _)| *id == axis.id)
                .map_or(axis.state.value, |(_, state)| state.value)
        };
        div()
            .id("axis-values")
            .flex_shrink_0()
            .rounded(px(2.0))
            .shadow_sm()
            .bg(palette.toolbar())
            .child(
                div()
                    .flex()
                    .h(px(36.0))
                    .items_center()
                    .pl(px(12.0))
                    .child(
                        div()
                            .text_size(px(14.0))
                            .font_features(all_small_caps())
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(palette.text(0x000000dd, 0xffffffdd))
                            .child(tr().msg_axis_values()),
                    )
                    .child(div().flex_1())
                    .child(
                        toolbar_button("axis-values-expand", disclosure.icon(), 24.0)
                            .tab_stop(false)
                            .tooltip(if self.values_expanded {
                                tr().msg_common_close()
                            } else {
                                tr().msg_common_open()
                            })
                            .accessibility_label(if self.values_expanded {
                                tr().msg_axis_values_close()
                            } else {
                                tr().msg_axis_values_open()
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.values_expanded = !this.values_expanded;
                                cx.notify();
                            })),
                    ),
            )
            .children(disclosure.body(|| {
                div()
                    .border_t_1()
                    .border_color(palette.mid)
                    .bg(palette.panel())
                    .p(px(15.0))
                    .grid()
                    .grid_cols(self.axis_columns(window))
                    .children(self.axes.iter().map(|axis| {
                        div()
                            .mx(px(5.0))
                            .h(px(16.0))
                            .flex()
                            .items_center()
                            .text_size(px(13.0))
                            .line_height(px(16.0))
                            .text_color(palette.text(0x000000dd, 0xffffffdd))
                            .child(
                                div()
                                    .w(px(15.0))
                                    .mr(px(5.0))
                                    .flex_shrink_0()
                                    .whitespace_nowrap()
                                    .child(axis.label.clone()),
                            )
                            .child(bar(value(axis), axis.state.inside_script(), palette))
                    }))
            }))
    }
}

fn bar(value: f64, inside_script: bool, palette: Palette) -> impl IntoElement {
    let ratio = percent(value) / 100.0;
    let foreground = if inside_script {
        palette.dark
    } else {
        palette.mid
    };
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            window.paint_quad(fill(bounds, palette.light));
            let width = (f64::from(f32::from(bounds.size.width)) * ratio) as f32;
            if width > 0.0 {
                window.paint_quad(fill(
                    Bounds::new(bounds.origin, size(px(width), bounds.size.height)),
                    foreground,
                ));
            }
        },
    )
    .flex_1()
    .max_w(px(155.0))
    .h(px(10.0))
}

pub(super) fn bar_changed(previous: AxisState, current: AxisState) -> bool {
    percent(previous.value) != percent(current.value)
        || previous.inside_script() != current.inside_script()
}

fn percent(value: f64) -> f64 {
    if !value.is_finite() {
        return 0.0;
    }
    let rounded = if value.abs() < 1e16 {
        (value * 100.0).round_ties_even() / 100.0
    } else {
        value
    };
    (rounded * 100.0).clamp(0.0, 100.0)
}

#[cfg(test)]
mod tests {
    use super::{AxisState, bar_changed, percent};

    #[test]
    fn repaint_a_value_bar_when_its_fill_or_color_changes() {
        let previous = AxisState {
            value: 0.501,
            ..AxisState::default()
        };
        let mut current = AxisState {
            value: 0.504,
            ..previous
        };
        assert!(!bar_changed(previous, current));
        current.value = 0.506;
        assert!(bar_changed(previous, current));
        current.value = previous.value;
        current.index = 0;
        assert!(bar_changed(previous, current));
    }

    #[test]
    fn original_percentage_witnesses_preserve_rounding_stages_and_signed_zero()
    -> Result<(), Box<dyn std::error::Error>> {
        let cases: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../parity/fixtures/axis-percent-original-witnesses.json"
        ))?;
        let mut count = 0;
        for case in cases.as_array().ok_or("missing converter cases")? {
            if case["Input"]["Kind"] != "Double" {
                continue;
            }
            let input = case["Input"]["Bits"].as_u64().ok_or("missing input bits")?;
            let expected = u64::from_str_radix(
                case["Expected"]["Forward"]
                    .as_str()
                    .ok_or("missing expected bits")?,
                16,
            )?;
            assert_eq!(
                percent(f64::from_bits(input)).to_bits(),
                expected,
                "input {input:016x}"
            );
            count += 1;
        }
        assert_eq!(count, 25);
        Ok(())
    }
}
