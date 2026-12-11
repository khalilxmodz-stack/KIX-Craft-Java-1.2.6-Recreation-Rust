//! Packed four-bit arrays used by legacy chunk metadata and light values.
//!
//! The target client stores the lower-index value in the low nibble and the next value in the
//! high nibble. Its block index is x * 2048 + z * 128 + y, with y changing fastest.

use core::fmt;

use crate::coordinates::LocalBlockPos;
use crate::CHUNK_VOLUME;

/// Number of four-bit values in one 16 x 128 x 16 chunk.
pub const NIBBLE_COUNT: usize = CHUNK_VOLUME;

/// Number of bytes required to store all four-bit values.
pub const NIBBLE_ARRAY_LENGTH: usize = NIBBLE_COUNT / 2;

/// Error returned when raw nibble data has the wrong length.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct NibbleArrayError {
    pub expected: usize,
    pub actual: usize,
}

impl fmt::Display for NibbleArrayError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "invalid nibble array length: expected {} bytes, received {}",
            self.expected, self.actual
        )
    }
}

impl std::error::Error for NibbleArrayError {}

/// A packed array containing one four-bit value per block position.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NibbleArray {
    bytes: Vec<u8>,
}

impl NibbleArray {
    /// Creates a zero-filled nibble array.
    #[must_use]
    pub fn new_zeroed() -> Self {
        Self {
            bytes: vec![0; NIBBLE_ARRAY_LENGTH],
        }
    }

    /// Creates an array filled with the low four bits of value.
    #[must_use]
    pub fn filled(value: u8) -> Self {
        let nibble = value & 0x0F;
        Self {
            bytes: vec![nibble | (nibble << 4); NIBBLE_ARRAY_LENGTH],
        }
    }

    /// Creates an array from an existing legacy byte array.
    pub fn from_raw(raw: &[u8]) -> Result<Self, NibbleArrayError> {
        if raw.len() != NIBBLE_ARRAY_LENGTH {
            return Err(NibbleArrayError {
                expected: NIBBLE_ARRAY_LENGTH,
                actual: raw.len(),
            });
        }

        Ok(Self {
            bytes: raw.to_vec(),
        })
    }

    /// Reads the four-bit value at a local block coordinate.
    #[must_use]
    pub fn get(&self, position: LocalBlockPos) -> u8 {
        self.get_by_index(Self::linear_index(position))
            .expect("validated local positions always fit the nibble array")
    }

    /// Writes the low four bits of a value at a local block coordinate and returns the old value.
    pub fn set(&mut self, position: LocalBlockPos, value: u8) -> u8 {
        self.set_by_index(Self::linear_index(position), value)
            .expect("validated local positions always fit the nibble array")
    }

    /// Reads a value by its linear block index.
    #[must_use]
    pub fn get_by_index(&self, block_index: usize) -> Option<u8> {
        if block_index >= NIBBLE_COUNT {
            return None;
        }

        let byte = self.bytes[block_index >> 1];
        Some(if block_index & 1 == 0 {
            byte & 0x0F
        } else {
            (byte >> 4) & 0x0F
        })
    }

    /// Writes a value by its linear block index and returns the previous value.
    pub fn set_by_index(&mut self, block_index: usize, value: u8) -> Option<u8> {
        if block_index >= NIBBLE_COUNT {
            return None;
        }

        let byte_index = block_index >> 1;
        let previous = self.get_by_index(block_index)?;
        let nibble = value & 0x0F;

        if block_index & 1 == 0 {
            self.bytes[byte_index] = (self.bytes[byte_index] & 0xF0) | nibble;
        } else {
            self.bytes[byte_index] = (self.bytes[byte_index] & 0x0F) | (nibble << 4);
        }

        Some(previous)
    }

    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    #[must_use]
    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }

    #[must_use]
    const fn linear_index(position: LocalBlockPos) -> usize {
        ((position.x() as usize) << 11)
            | ((position.z() as usize) << 7)
            | position.y() as usize
    }
}

#[cfg(test)]
mod tests {
    use super::{NibbleArray, NibbleArrayError, NIBBLE_ARRAY_LENGTH, NIBBLE_COUNT};
    use crate::coordinates::LocalBlockPos;

    #[test]
    fn adjacent_vertical_values_share_one_byte_in_legacy_order() {
        let mut data = NibbleArray::new_zeroed();
        let lower = LocalBlockPos::new(0, 0, 0).expect("valid local position");
        let upper = LocalBlockPos::new(0, 1, 0).expect("valid local position");

        assert_eq!(data.set(lower, 0x1A), 0);
        assert_eq!(data.set(upper, 0x23), 0);
        assert_eq!(data.as_bytes()[0], 0x3A);
        assert_eq!(data.get(lower), 0x0A);
        assert_eq!(data.get(upper), 0x03);
    }

    #[test]
    fn x_and_z_coordinates_use_legacy_chunk_indexing() {
        let mut data = NibbleArray::new_zeroed();
        let position = LocalBlockPos::new(2, 7, 3).expect("valid local position");
        let expected_index = (2 << 11) | (3 << 7) | 7;

        data.set(position, 12);

        assert_eq!(data.get_by_index(expected_index), Some(12));
    }

    #[test]
    fn raw_nibble_bytes_round_trip() {
        let original = vec![0xAB; NIBBLE_ARRAY_LENGTH];
        let data = NibbleArray::from_raw(&original).expect("valid nibble array");

        assert_eq!(data.as_bytes(), original);
        assert_eq!(NIBBLE_COUNT, 32768);
    }

    #[test]
    fn out_of_range_linear_indices_are_rejected() {
        let mut data = NibbleArray::filled(0xF);

        assert_eq!(data.get_by_index(NIBBLE_COUNT), None);
        assert_eq!(data.set_by_index(NIBBLE_COUNT, 0), None);
        assert_eq!(data.get_by_index(0), Some(0x0F));
    }

    #[test]
    fn invalid_raw_lengths_are_rejected() {
        let error = NibbleArray::from_raw(&[0; 10]).unwrap_err();

        assert_eq!(
            error,
            NibbleArrayError {
                expected: NIBBLE_ARRAY_LENGTH,
                actual: 10
            }
        );
    }
}
