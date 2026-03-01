//! MaterialDesignThemes 4.7.0 accent lightness in CIE L*a*b* (D65).
//! Source coefficients and palette behavior are from the pinned MIT toolkit.

use gpui::{Hsla, Rgba, rgb};

const LIGHTNESS_STEP: f64 = 18.0;
const WHITE_X: f64 = 0.95047;
const WHITE_Z: f64 = 1.08883;
const KAPPA: f64 = 24389.0 / 27.0;
const EPSILON: f64 = 216.0 / 24389.0;

#[derive(Clone, Copy)]
pub(super) struct Lab {
    lightness: f64,
    a: f64,
    b: f64,
}

impl Lab {
    pub fn from_rgb(color: Rgba) -> Self {
        let [r, g, b] = [color.r, color.g, color.b].map(|channel| {
            // The toolkit converts the color's bytes to double before applying sRGB.
            let channel = (f64::from(channel) * 255.0).round() / 255.0;
            if channel > 0.04045 {
                ((channel + 0.055) / 1.055).powf(2.4)
            } else {
                channel / 12.92
            }
        });
        let x = (0.4124564 * r + 0.3575761 * g + 0.1804375 * b) / WHITE_X;
        let y = 0.2126729 * r + 0.7151522 * g + 0.0721750 * b;
        let z = (0.0193339 * r + 0.1191920 * g + 0.9503041 * b) / WHITE_Z;
        let [x, y, z] = [x, y, z].map(|channel| {
            if channel > EPSILON {
                channel.cbrt()
            } else {
                (KAPPA * channel + 16.0) / 116.0
            }
        });
        Self {
            lightness: 116.0 * y - 16.0,
            a: 500.0 * (x - y),
            b: 200.0 * (y - z),
        }
    }

    pub fn shifted(self, steps: f64) -> Hsla {
        let y = (self.lightness - steps * LIGHTNESS_STEP + 16.0) / 116.0;
        let x = y + self.a / 500.0;
        let z = y - self.b / 200.0;
        let [x, y, z] = [x, y, z].map(|channel| {
            if channel > 6.0 / 29.0 {
                channel.powi(3)
            } else {
                (116.0 * channel - 16.0) / KAPPA
            }
        });
        let x = x * WHITE_X;
        let z = z * WHITE_Z;
        let channels = [
            3.2404542 * x - 1.5371385 * y - 0.4985314 * z,
            -0.9692660 * x + 1.8760108 * y + 0.0415560 * z,
            0.0556434 * x - 0.2040259 * y + 1.0572252 * z,
        ];
        let [r, g, b] = channels.map(|channel| {
            let srgb = if channel > 0.0031308 {
                1.055 * channel.powf(1.0 / 2.4) - 0.055
            } else {
                12.92 * channel
            };
            (srgb * 255.0).round_ties_even().clamp(0.0, 255.0) as u32
        });
        rgb((r << 16) | (g << 8) | b).into()
    }
}
