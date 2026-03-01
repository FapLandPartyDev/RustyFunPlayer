//! A disposable OpenSimplex sample, independent of the live provider's noise and clock.

use std::rc::Rc;

use gpui::{
    App, CursorStyle, HitboxBehavior, IntoElement, MouseDownEvent, PathBuilder, Window, canvas,
    point, prelude::*, px,
};
use rfp_core::playback::{OpenSimplex, providers::RandomParameters};

use crate::app::{theme::Palette, timeline::checkerboard};

const SAMPLES: usize = 300;

pub(super) fn render(
    parameters: RandomParameters,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let state = window.use_keyed_state("motion-noise-preview", cx, |_, _| Preview {
        noise: OpenSimplex::new(getrandom::u64().unwrap_or(0x765d_444d_0e8b_2af0) as i64),
        offset: 0,
        cached: None,
    });
    let samples = state.update(cx, |preview, _| preview.samples(parameters));
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |bounds, hitbox, window, cx| {
            window.set_cursor_style(CursorStyle::PointingHand, &hitbox);
            let state = state.clone();
            window.on_mouse_event(move |_: &MouseDownEvent, phase, window, cx| {
                if phase.capture() && hitbox.is_hovered(window) {
                    state.update(cx, |preview, cx| {
                        let draw = getrandom::u32().unwrap_or(preview.offset as u32 ^ 0x7e1f);
                        preview.offset = (draw % 65_535) as i32 - 32_768;
                        preview.cached = None;
                        cx.notify();
                    });
                    window.refresh();
                    cx.stop_propagation();
                }
            });
            let palette = Palette::get(cx);
            checkerboard(bounds, 10.0, window, palette);
            let mut line = PathBuilder::stroke(px(1.5));
            for (index, &value) in samples.iter().enumerate() {
                let next = bounds.origin
                    + point(
                        bounds.size.width * (index as f32 / SAMPLES as f32),
                        bounds.size.height * value,
                    );
                if index == 0 {
                    line.move_to(next);
                } else {
                    line.line_to(next);
                }
            }
            if let Ok(line) = line.build() {
                window.paint_path(line, palette.tone(0x333333, 0xf1f1f1));
            }
        },
    )
    .w_full()
    .h(px(32.0))
}

struct Preview {
    noise: OpenSimplex,
    offset: i32,
    cached: Option<(RandomParameters, Rc<[f32; SAMPLES]>)>,
}

impl Preview {
    fn samples(&mut self, parameters: RandomParameters) -> Rc<[f32; SAMPLES]> {
        if let Some((previous, samples)) = &self.cached
            && *previous == parameters
        {
            return samples.clone();
        }
        let samples = Rc::new(std::array::from_fn(|index| {
            let position = index as f64 * (5.0 / SAMPLES as f64);
            let noise = self.noise.calculate_fractal(
                position,
                f64::from(self.offset),
                parameters.octaves,
                parameters.persistence,
                parameters.lacunarity,
            );
            ((noise.ok().filter(|value| value.is_finite()).unwrap_or(0.0) + 1.0) / 2.0) as f32
        }));
        self.cached = Some((parameters, samples.clone()));
        samples
    }
}
