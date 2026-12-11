//! The 65,536-entry sine lookup used by the Alpha terrain and feature generators.

use std::sync::OnceLock;

static SINE_TABLE: OnceLock<Box<[f32; 65_536]>> = OnceLock::new();

/// Returns the sine lookup value for an angle in radians, using the original float index math.
#[must_use]
pub fn sin(angle: f32) -> f32 {
    let index = (angle * 10_430.378_f32) as i32 & 0xFFFF;
    table_sin(index)
}

/// Returns the cosine lookup value for an angle in radians.
#[must_use]
pub fn cos(angle: f32) -> f32 {
    let index = (angle * 10_430.378_f32 + 16_384.0_f32) as i32 & 0xFFFF;
    table_sin(index)
}

/// Builds the same table used by Alpha: Math.sin(index * 2π / 65536), rounded to f32.
fn table_sin(index: i32) -> f32 {
    let table = SINE_TABLE.get_or_init(|| {
        let mut values = Box::new([0.0_f32; 65_536]);
        for (index, value) in values.iter_mut().enumerate() {
            let radians = index as f64 * core::f64::consts::TAU / 65_536.0;
            *value = radians.sin() as f32;
        }
        values
    });
    table[index as usize]
}

#[cfg(test)]
mod tests {
    use super::{cos, sin};

    #[test]
    fn lookup_quadrants_match_the_alpha_table() {
        assert!(sin(0.0).abs() < 1.0e-7);
        assert!((cos(0.0) - 1.0).abs() < 1.0e-7);
        assert!((sin(core::f32::consts::FRAC_PI_2) - 1.0).abs() < 0.0002);
        assert!(cos(core::f32::consts::FRAC_PI_2).abs() < 0.0002);
    }

    #[test]
    fn lookup_index_wraps_after_one_revolution() {
        let angle = 0.73_f32;
        assert!((sin(angle) - sin(angle + core::f32::consts::TAU)).abs() < 0.001);
        assert!((cos(angle) - cos(angle + core::f32::consts::TAU)).abs() < 0.001);
    }
}
