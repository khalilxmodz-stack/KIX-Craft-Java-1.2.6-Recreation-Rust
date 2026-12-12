//! Java-compatible 48-bit pseudo-random generator used by Alpha world features.

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct JavaRandom {
    seed: u64,
}

impl JavaRandom {
    #[must_use]
    pub fn new(seed: i64) -> Self {
        Self {
            seed: (seed as u64 ^ 0x5DEECE66D) & ((1_u64 << 48) - 1),
        }
    }

    pub fn set_seed(&mut self, seed: i64) {
        self.seed = (seed as u64 ^ 0x5DEECE66D) & ((1_u64 << 48) - 1);
    }

    fn next_bits(&mut self, bits: u32) -> u32 {
        self.seed = self.seed.wrapping_mul(0x5DEECE66D).wrapping_add(0xB) & ((1_u64 << 48) - 1);
        (self.seed >> (48 - bits)) as u32
    }

    #[must_use]
    pub fn next_int(&mut self, bound: u32) -> u32 {
        assert!(bound > 0 && bound <= i32::MAX as u32);
        if bound.is_power_of_two() {
            return ((u64::from(bound) * u64::from(self.next_bits(31))) >> 31) as u32;
        }
        loop {
            let bits = self.next_bits(31) as i32;
            let value = bits % bound as i32;
            if bits.wrapping_sub(value).wrapping_add(bound as i32 - 1) >= 0 {
                return value as u32;
            }
        }
    }

    #[must_use]
    pub fn next_long(&mut self) -> i64 {
        let high = self.next_bits(32) as i32 as i64;
        let low = self.next_bits(32) as i32 as i64;
        (high << 32).wrapping_add(low)
    }

    #[must_use]
    pub fn next_float(&mut self) -> f32 {
        self.next_bits(24) as f32 / (1_u32 << 24) as f32
    }

    #[must_use]
    pub fn next_double(&mut self) -> f64 {
        let high = u64::from(self.next_bits(26));
        let low = u64::from(self.next_bits(27));
        ((high << 27) + low) as f64 / (1_u64 << 53) as f64
    }
}

#[cfg(test)]
mod tests {
    use super::JavaRandom;

    #[test]
    fn seed_zero_matches_java_util_random_sequence() {
        let mut random = JavaRandom::new(0);
        assert_eq!(random.next_int(100), 60);
        assert!((random.next_float() - 0.831441).abs() < 0.00001);
        assert!((random.next_double() - 0.24053641567148587).abs() < 1.0e-12);
    }

    #[test]
    fn reseeding_replays_the_same_sequence() {
        let mut random = JavaRandom::new(1234);
        let first = [
            random.next_int(17),
            random.next_int(1000),
            random.next_int(5),
        ];
        random.set_seed(1234);
        let second = [
            random.next_int(17),
            random.next_int(1000),
            random.next_int(5),
        ];
        assert_eq!(first, second);
    }    #[test]
    fn seed_zero_next_long_matches_java_util_random() {
        let mut random = JavaRandom::new(0);
        assert_eq!(random.next_long(), -4_962_768_465_676_381_896);
    }


}
