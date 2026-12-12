//! Improved Perlin and 2D simplex octave noise used by the Alpha 1.2.6 terrain pipeline.

use crate::rng::JavaRandom;

#[derive(Clone, Debug)]
pub struct PerlinNoise {
    permutation: [u8; 512],
    offset_x: f64,
    offset_y: f64,
    offset_z: f64,
}

impl PerlinNoise {
    #[must_use]
    pub fn new(random: &mut JavaRandom) -> Self {
        let offset_x = random.next_double() * 256.0;
        let offset_y = random.next_double() * 256.0;
        let offset_z = random.next_double() * 256.0;
        let mut permutation = [0_u8; 512];
        for (index, slot) in permutation.iter_mut().take(256).enumerate() {
            *slot = index as u8;
        }
        for index in 0..256 {
            let swap = index + random.next_int((256 - index) as u32) as usize;
            permutation.swap(index, swap);
            permutation[index + 256] = permutation[index];
        }
        for index in 0..256 {
            permutation[index + 256] = permutation[index];
        }
        Self {
            permutation,
            offset_x,
            offset_y,
            offset_z,
        }
    }

    #[must_use]
    pub fn sample(&self, x: f64, y: f64, z: f64) -> f64 {
        let x = x + self.offset_x;
        let y = y + self.offset_y;
        let z = z + self.offset_z;

        let floor_x = x.floor();
        let floor_y = y.floor();
        let floor_z = z.floor();
        let xi = floor_x as i32 & 255;
        let yi = floor_y as i32 & 255;
        let zi = floor_z as i32 & 255;
        let xf = x - floor_x;
        let yf = y - floor_y;
        let zf = z - floor_z;

        let u = fade(xf);
        let v = fade(yf);
        let w = fade(zf);

        let a = self.permutation[xi as usize] as usize + yi as usize;
        let aa = self.permutation[a] as usize + zi as usize;
        let ab = self.permutation[a + 1] as usize + zi as usize;
        let b = self.permutation[xi as usize + 1] as usize + yi as usize;
        let ba = self.permutation[b] as usize + zi as usize;
        let bb = self.permutation[b + 1] as usize + zi as usize;

        let x00 = lerp(
            grad(self.permutation[aa], xf, yf, zf),
            grad(self.permutation[ba], xf - 1.0, yf, zf),
            u,
        );
        let x10 = lerp(
            grad(self.permutation[ab], xf, yf - 1.0, zf),
            grad(self.permutation[bb], xf - 1.0, yf - 1.0, zf),
            u,
        );
        let x01 = lerp(
            grad(self.permutation[aa + 1], xf, yf, zf - 1.0),
            grad(self.permutation[ba + 1], xf - 1.0, yf, zf - 1.0),
            u,
        );
        let x11 = lerp(
            grad(self.permutation[ab + 1], xf, yf - 1.0, zf - 1.0),
            grad(self.permutation[bb + 1], xf - 1.0, yf - 1.0, zf - 1.0),
            u,
        );

        lerp(lerp(x00, x10, v), lerp(x01, x11, v), w)
    }

    #[must_use]
    pub fn offset(&self) -> [f64; 3] {
        [self.offset_x, self.offset_y, self.offset_z]
    }
}

#[derive(Clone, Debug)]
pub struct OctavePerlin {
    octaves: Vec<PerlinNoise>,
}

impl OctavePerlin {
    #[must_use]
    pub fn new(random: &mut JavaRandom, octave_count: usize) -> Self {
        let octaves = (0..octave_count)
            .map(|_| PerlinNoise::new(random))
            .collect();
        Self { octaves }
    }

    #[must_use]
    pub fn octave_count(&self) -> usize {
        self.octaves.len()
    }

    #[must_use]
    pub fn sample(&self, x: f64, y: f64, z: f64) -> f64 {
        let mut frequency = 1.0;
        let mut result = 0.0;
        for octave in &self.octaves {
            result += octave.sample(x * frequency, y * frequency, z * frequency) / frequency;
            frequency *= 0.5;
        }
        result
    }

    #[must_use]
    pub fn sample_2d(&self, x: f64, z: f64) -> f64 {
        self.sample(x, 0.0, z)
    }
}

#[derive(Clone, Debug)]
pub struct SimplexNoise {
    permutation: [u8; 512],
    offset_x: f64,
    offset_y: f64,
}

impl SimplexNoise {
    #[must_use]
    pub fn new(random: &mut JavaRandom) -> Self {
        let offset_x = random.next_double() * 256.0;
        let offset_y = random.next_double() * 256.0;
        let _offset_z = random.next_double() * 256.0;
        let mut permutation = [0_u8; 512];
        for (index, slot) in permutation.iter_mut().take(256).enumerate() {
            *slot = index as u8;
        }
        for index in 0..256 {
            let swap = index + random.next_int((256 - index) as u32) as usize;
            permutation.swap(index, swap);
            permutation[index + 256] = permutation[index];
        }
        for index in 0..256 {
            permutation[index + 256] = permutation[index];
        }
        Self {
            permutation,
            offset_x,
            offset_y,
        }
    }

    #[must_use]
    pub fn sample(&self, x: f64, y: f64) -> f64 {
        const F2: f64 = 0.366_025_403_784_438_6;
        const G2: f64 = 0.211_324_865_405_187_13;
        const GRADIENTS: [[f64; 2]; 12] = [
            [1.0, 1.0],
            [-1.0, 1.0],
            [1.0, -1.0],
            [-1.0, -1.0],
            [1.0, 0.0],
            [-1.0, 0.0],
            [1.0, 0.0],
            [-1.0, 0.0],
            [0.0, 1.0],
            [0.0, -1.0],
            [0.0, 1.0],
            [0.0, -1.0],
        ];
        let x = x + self.offset_x;
        let y = y + self.offset_y;
        let skew = (x + y) * F2;
        let i = (x + skew).floor() as i32;
        let j = (y + skew).floor() as i32;
        let unskew = f64::from(i + j) * G2;
        let x0 = x - (f64::from(i) - unskew);
        let y0 = y - (f64::from(j) - unskew);
        let (i1, j1) = if x0 > y0 { (1, 0) } else { (0, 1) };
        let x1 = x0 - f64::from(i1) + G2;
        let y1 = y0 - f64::from(j1) + G2;
        let x2 = x0 - 1.0 + 2.0 * G2;
        let y2 = y0 - 1.0 + 2.0 * G2;
        let ii = i & 255;
        let jj = j & 255;
        let g0 =
            self.permutation[(ii + self.permutation[jj as usize] as i32) as usize] as usize % 12;
        let g1 = self.permutation[(ii + i1 + self.permutation[(jj + j1) as usize] as i32) as usize]
            as usize
            % 12;
        let g2 = self.permutation[(ii + 1 + self.permutation[(jj + 1) as usize] as i32) as usize]
            as usize
            % 12;
        let contribution = |dx: f64, dy: f64, gradient: usize| {
            let t = 0.5 - dx * dx - dy * dy;
            if t < 0.0 {
                0.0
            } else {
                let t2 = t * t;
                t2 * t2 * (GRADIENTS[gradient][0] * dx + GRADIENTS[gradient][1] * dy)
            }
        };
        70.0 * (contribution(x0, y0, g0) + contribution(x1, y1, g1) + contribution(x2, y2, g2))
    }
}

#[derive(Clone, Debug)]
pub struct OctaveSimplex {
    octaves: Vec<SimplexNoise>,
}

impl OctaveSimplex {
    #[must_use]
    pub fn new(random: &mut JavaRandom, octave_count: usize) -> Self {
        Self {
            octaves: (0..octave_count)
                .map(|_| SimplexNoise::new(random))
                .collect(),
        }
    }

    #[must_use]
    pub fn sample(
        &self,
        x: f64,
        z: f64,
        scale_x: f64,
        scale_z: f64,
        frequency_step: f64,
        amplitude_divisor: f64,
    ) -> f64 {
        let mut frequency = 1.0;
        let mut amplitude_scale = 1.0;
        let mut result = 0.0;
        for octave in &self.octaves {
            result += octave.sample(
                x * (scale_x / 1.5) * frequency,
                z * (scale_z / 1.5) * frequency,
            ) * (0.55 / amplitude_scale);
            frequency *= frequency_step;
            amplitude_scale *= amplitude_divisor;
        }
        result
    }
}

fn fade(value: f64) -> f64 {
    value * value * value * (value * (value * 6.0 - 15.0) + 10.0)
}

fn lerp(start: f64, end: f64, amount: f64) -> f64 {
    start + amount * (end - start)
}

fn grad(hash: u8, x: f64, y: f64, z: f64) -> f64 {
    let h = hash & 15;
    let u = if h < 8 { x } else { y };
    let v = if h < 4 {
        y
    } else if h == 12 || h == 14 {
        x
    } else {
        z
    };
    (if h & 1 == 0 { u } else { -u }) + (if h & 2 == 0 { v } else { -v })
}

#[cfg(test)]
mod tests {
    use super::{OctavePerlin, OctaveSimplex, PerlinNoise, SimplexNoise};
    use crate::rng::JavaRandom;

    #[test]
    fn perlin_is_deterministic_and_finite() {
        let mut first_rng = JavaRandom::new(42);
        let mut second_rng = JavaRandom::new(42);
        let first = PerlinNoise::new(&mut first_rng);
        let second = PerlinNoise::new(&mut second_rng);
        for point in [[0.0, 0.0, 0.0], [1.25, -7.5, 19.0], [-128.0, 64.0, 0.125]] {
            assert_eq!(
                first.sample(point[0], point[1], point[2]),
                second.sample(point[0], point[1], point[2])
            );
            assert!(first.sample(point[0], point[1], point[2]).is_finite());
        }
    }

    #[test]
    fn octave_noise_uses_expected_number_of_generators() {
        let mut random = JavaRandom::new(123);
        let noise = OctavePerlin::new(&mut random, 8);
        assert_eq!(noise.octave_count(), 8);
        assert!(noise.sample_2d(10.0, -20.0).is_finite());
    }

    #[test]
    fn simplex_and_octave_simplex_are_deterministic() {
        let mut one = JavaRandom::new(99);
        let mut two = JavaRandom::new(99);
        let simplex_one = SimplexNoise::new(&mut one);
        let simplex_two = SimplexNoise::new(&mut two);
        assert_eq!(
            simplex_one.sample(-20.0, 30.0),
            simplex_two.sample(-20.0, 30.0)
        );
        let mut one = JavaRandom::new(12345);
        let mut two = JavaRandom::new(12345);
        let octave_one = OctaveSimplex::new(&mut one, 4);
        let octave_two = OctaveSimplex::new(&mut two, 4);
        assert_eq!(
            octave_one.sample(80.0, -32.0, 0.025, 0.025, 0.5, 0.5),
            octave_two.sample(80.0, -32.0, 0.025, 0.025, 0.5, 0.5)
        );
    }
    #[test]
    fn scalar_two_dimensional_perlin_samples_at_zero_y() {
        let mut random = JavaRandom::new(5678);
        let noise = OctavePerlin::new(&mut random, 8);
        assert_eq!(noise.sample_2d(12.5, -3.25), noise.sample(12.5, 0.0, -3.25));
    }
}
