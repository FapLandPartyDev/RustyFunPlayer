//! Seeded OpenSimplex behavior from the pinned upstream MathUtils.cs (MIT, Yoooi).

use std::fmt;

const SIZE: usize = 2048;
const MASK: i32 = SIZE as i32 - 1;
const NORMALIZATION: f64 = 0.05481866495625118;

#[derive(Clone, Copy, Debug)]
struct Gradient {
    x: f64,
    y: f64,
}

// Kept in original order and precision; the positive/negative constants are not symmetric.
const GRADIENTS: [Gradient; 24] = [
    Gradient {
        x: 0.130526192220052 / NORMALIZATION,
        y: 0.991444861373810 / NORMALIZATION,
    },
    Gradient {
        x: 0.382683432365090 / NORMALIZATION,
        y: 0.923879532511287 / NORMALIZATION,
    },
    Gradient {
        x: 0.608761429008721 / NORMALIZATION,
        y: 0.793353340291235 / NORMALIZATION,
    },
    Gradient {
        x: 0.793353340291235 / NORMALIZATION,
        y: 0.608761429008721 / NORMALIZATION,
    },
    Gradient {
        x: 0.923879532511287 / NORMALIZATION,
        y: 0.382683432365090 / NORMALIZATION,
    },
    Gradient {
        x: 0.991444861373810 / NORMALIZATION,
        y: 0.130526192220051 / NORMALIZATION,
    },
    Gradient {
        x: 0.991444861373810 / NORMALIZATION,
        y: -0.130526192220051 / NORMALIZATION,
    },
    Gradient {
        x: 0.923879532511287 / NORMALIZATION,
        y: -0.382683432365090 / NORMALIZATION,
    },
    Gradient {
        x: 0.793353340291235 / NORMALIZATION,
        y: -0.608761429008720 / NORMALIZATION,
    },
    Gradient {
        x: 0.608761429008721 / NORMALIZATION,
        y: -0.793353340291235 / NORMALIZATION,
    },
    Gradient {
        x: 0.382683432365090 / NORMALIZATION,
        y: -0.923879532511287 / NORMALIZATION,
    },
    Gradient {
        x: 0.130526192220052 / NORMALIZATION,
        y: -0.991444861373810 / NORMALIZATION,
    },
    Gradient {
        x: -0.130526192220052 / NORMALIZATION,
        y: -0.991444861373810 / NORMALIZATION,
    },
    Gradient {
        x: -0.382683432365090 / NORMALIZATION,
        y: -0.923879532511287 / NORMALIZATION,
    },
    Gradient {
        x: -0.608761429008721 / NORMALIZATION,
        y: -0.793353340291235 / NORMALIZATION,
    },
    Gradient {
        x: -0.793353340291235 / NORMALIZATION,
        y: -0.608761429008721 / NORMALIZATION,
    },
    Gradient {
        x: -0.923879532511287 / NORMALIZATION,
        y: -0.382683432365090 / NORMALIZATION,
    },
    Gradient {
        x: -0.991444861373810 / NORMALIZATION,
        y: -0.130526192220052 / NORMALIZATION,
    },
    Gradient {
        x: -0.991444861373810 / NORMALIZATION,
        y: 0.130526192220051 / NORMALIZATION,
    },
    Gradient {
        x: -0.923879532511287 / NORMALIZATION,
        y: 0.382683432365090 / NORMALIZATION,
    },
    Gradient {
        x: -0.793353340291235 / NORMALIZATION,
        y: 0.608761429008721 / NORMALIZATION,
    },
    Gradient {
        x: -0.608761429008721 / NORMALIZATION,
        y: 0.793353340291235 / NORMALIZATION,
    },
    Gradient {
        x: -0.382683432365090 / NORMALIZATION,
        y: 0.923879532511287 / NORMALIZATION,
    },
    Gradient {
        x: -0.130526192220052 / NORMALIZATION,
        y: 0.991444861373810 / NORMALIZATION,
    },
];

#[derive(Clone, Copy, Debug)]
struct Lattice {
    x: i32,
    y: i32,
    dx: f64,
    dy: f64,
}

impl Lattice {
    const fn new(x: i32, y: i32) -> Self {
        Self {
            x,
            y,
            dx: -x as f64 + (x + y) as f64 * 0.211324865405187,
            dy: -y as f64 + (x + y) as f64 * 0.211324865405187,
        }
    }
}

const fn lattice_lookup() -> [Lattice; 32] {
    let mut result = [Lattice::new(0, 0); 32];
    let mut index = 0;
    while index < 8 {
        let (x1, y1, x2, y2) = if index & 1 == 0 {
            (
                if index & 2 == 0 { -1 } else { 1 },
                0,
                0,
                if index & 4 == 0 { -1 } else { 1 },
            )
        } else {
            (
                if index & 2 != 0 { 2 } else { 0 },
                1,
                1,
                if index & 4 != 0 { 2 } else { 0 },
            )
        };
        result[index * 4] = Lattice::new(0, 0);
        result[index * 4 + 1] = Lattice::new(1, 1);
        result[index * 4 + 2] = Lattice::new(x1, y1);
        result[index * 4 + 3] = Lattice::new(x2, y2);
        index += 1;
    }
    result
}

const LATTICE: [Lattice; 32] = lattice_lookup();

#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
#[error("OpenSimplex lattice index {0} is outside its lookup table")]
pub struct NoiseError(pub i32);

pub struct OpenSimplex {
    permutation: Box<[u16; SIZE]>,
}

impl fmt::Debug for OpenSimplex {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("OpenSimplex")
            .finish_non_exhaustive()
    }
}

impl OpenSimplex {
    pub fn new(mut seed: i64) -> Self {
        let mut permutation = Box::new([0; SIZE]);
        let mut source = [0; SIZE];
        for (index, value) in source.iter_mut().enumerate() {
            *value = index as u16;
        }
        for index in (0..SIZE).rev() {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let mut selected = seed.wrapping_add(31) % (index as i64 + 1);
            if selected < 0 {
                selected += index as i64 + 1;
            }
            permutation[index] = source[selected as usize];
            source[selected as usize] = source[index];
        }
        Self { permutation }
    }

    pub fn calculate_2d(&self, x: f64, y: f64) -> Result<f64, NoiseError> {
        let stretch = 0.366025403784439 * (x + y);
        self.calculate_stretched(x + stretch, y + stretch)
    }

    pub fn calculate_fractal(
        &self,
        x: f64,
        y: f64,
        octaves: i32,
        persistence: f64,
        lacunarity: f64,
    ) -> Result<f64, NoiseError> {
        let mut frequency = 1.0;
        let mut amplitude = 1.0;
        let mut total_value = 0.0;
        let mut total_amplitude = 0.0;
        for _ in 0..octaves {
            total_value += self.calculate_2d(x * frequency, y * frequency)? * amplitude;
            total_amplitude += amplitude;
            amplitude *= persistence;
            frequency *= lacunarity;
        }
        // The original x64 runtime's 0/0 result is its negative canonical NaN.
        if total_value == 0.0 && total_amplitude == 0.0 {
            return Ok(super::UNDEFINED);
        }
        Ok(total_value / total_amplitude)
    }

    fn calculate_stretched(&self, xs: f64, ys: f64) -> Result<f64, NoiseError> {
        let mut value = 0.0;
        let xsb = xs.floor() as i32;
        let ysb = ys.floor() as i32;
        let xsi = xs - f64::from(xsb);
        let ysi = ys - f64::from(ysb);
        let a = (xsi + ysi) as i32;
        let index = a.wrapping_shl(2)
            | ((xsi - ysi / 2.0 + 1.0 - f64::from(a) / 2.0) as i32).wrapping_shl(3)
            | ((ysi - xsi / 2.0 + 1.0 - f64::from(a) / 2.0) as i32).wrapping_shl(4);
        let squish = (xsi + ysi) * -0.211324865405187;
        let xi = xsi + squish;
        let yi = ysi + squish;
        for offset in 0..4 {
            let index = index.wrapping_add(offset);
            let point = usize::try_from(index)
                .ok()
                .and_then(|index| LATTICE.get(index))
                .ok_or(NoiseError(index))?;
            let dx = xi + point.dx;
            let dy = yi + point.dy;
            let mut attenuation = 2.0 / 3.0 - dx * dx - dy * dy;
            if attenuation <= 0.0 {
                continue;
            }
            let px = (xsb.wrapping_add(point.x) & MASK) as usize;
            let py = (ysb.wrapping_add(point.y) & MASK) as u16;
            // Upstream stores GradLookup[permutation[i]] in every instance.
            // Resolve the identical 24-entry cycle directly instead of duplicating 32 KiB.
            let gradient =
                GRADIENTS[usize::from(self.permutation[usize::from(self.permutation[px] ^ py)])
                    % GRADIENTS.len()];
            let extrapolation = gradient.x * dx + gradient.y * dy;
            attenuation *= attenuation;
            value += attenuation * attenuation * extrapolation;
        }
        Ok(value)
    }
}
