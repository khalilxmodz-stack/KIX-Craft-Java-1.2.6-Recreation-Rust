//! Independent reader and writer for the legacy Java NBT format.
//!
//! The codec handles uncompressed NBT payloads. GZip and region-sector decompression belong in
//! the storage layer so this module can also be tested with in-memory byte streams.

use std::collections::BTreeMap;
use std::fmt;
use std::io::{self, Read, Write};

const MAX_NESTING_DEPTH: usize = 64;
const MAX_COLLECTION_LENGTH: usize = 16 * 1024 * 1024;

/// The tag IDs used by the target legacy NBT format.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[repr(u8)]
pub enum TagType {
    End = 0,
    Byte = 1,
    Short = 2,
    Int = 3,
    Long = 4,
    Float = 5,
    Double = 6,
    ByteArray = 7,
    String = 8,
    List = 9,
    Compound = 10,
}

impl TagType {
    #[must_use]
    pub const fn id(self) -> u8 {
        self as u8
    }

    fn from_id(id: u8) -> Result<Self, NbtError> {
        match id {
            0 => Ok(Self::End),
            1 => Ok(Self::Byte),
            2 => Ok(Self::Short),
            3 => Ok(Self::Int),
            4 => Ok(Self::Long),
            5 => Ok(Self::Float),
            6 => Ok(Self::Double),
            7 => Ok(Self::ByteArray),
            8 => Ok(Self::String),
            9 => Ok(Self::List),
            10 => Ok(Self::Compound),
            value => Err(NbtError::UnknownTagType(value)),
        }
    }
}

/// A named top-level NBT tag.
#[derive(Clone, Debug, PartialEq)]
pub struct NamedTag {
    pub name: String,
    pub payload: Tag,
}

impl NamedTag {
    /// Reads one root tag from an uncompressed NBT stream.
    pub fn read_from<R: Read>(reader: &mut R) -> Result<Self, NbtError> {
        let tag_type = TagType::from_id(read_u8(reader)?)?;
        if tag_type == TagType::End {
            return Err(NbtError::UnexpectedEndTag);
        }

        let name = read_string(reader)?;
        let payload = Tag::read_payload(reader, tag_type, 0)?;

        Ok(Self { name, payload })
    }

    /// Writes one root tag to an uncompressed NBT stream.
    pub fn write_to<W: Write>(&self, writer: &mut W) -> Result<(), NbtError> {
        let tag_type = self.payload.tag_type();
        if tag_type == TagType::End {
            return Err(NbtError::UnexpectedEndTag);
        }

        write_u8(writer, tag_type.id())?;
        write_string(writer, &self.name)?;
        self.payload.write_payload(writer, 0)
    }
}

/// An NBT payload. Names are stored by compound keys and by the root NamedTag.
#[derive(Clone, Debug, PartialEq)]
pub enum Tag {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    ByteArray(Vec<u8>),
    String(String),
    List {
        element_type: TagType,
        elements: Vec<Tag>,
    },
    Compound(BTreeMap<String, Tag>),
}

impl Tag {
    #[must_use]
    pub const fn tag_type(&self) -> TagType {
        match self {
            Self::Byte(_) => TagType::Byte,
            Self::Short(_) => TagType::Short,
            Self::Int(_) => TagType::Int,
            Self::Long(_) => TagType::Long,
            Self::Float(_) => TagType::Float,
            Self::Double(_) => TagType::Double,
            Self::ByteArray(_) => TagType::ByteArray,
            Self::String(_) => TagType::String,
            Self::List { .. } => TagType::List,
            Self::Compound(_) => TagType::Compound,
        }
    }

    fn read_payload<R: Read>(
        reader: &mut R,
        tag_type: TagType,
        depth: usize,
    ) -> Result<Self, NbtError> {
        check_depth(depth)?;

        match tag_type {
            TagType::End => Err(NbtError::UnexpectedEndTag),
            TagType::Byte => Ok(Self::Byte(read_u8(reader)? as i8)),
            TagType::Short => Ok(Self::Short(read_i16(reader)?)),
            TagType::Int => Ok(Self::Int(read_i32(reader)?)),
            TagType::Long => Ok(Self::Long(read_i64(reader)?)),
            TagType::Float => Ok(Self::Float(f32::from_bits(read_u32(reader)?))),
            TagType::Double => Ok(Self::Double(f64::from_bits(read_u64(reader)?))),
            TagType::ByteArray => {
                let length = read_length(reader)?;
                let mut bytes = Vec::new();
                bytes
                    .try_reserve_exact(length)
                    .map_err(|_| NbtError::AllocationFailed)?;
                bytes.resize(length, 0);
                reader.read_exact(&mut bytes)?;
                Ok(Self::ByteArray(bytes))
            }
            TagType::String => Ok(Self::String(read_string(reader)?)),
            TagType::List => {
                let element_id = read_u8(reader)?;
                let element_type = TagType::from_id(element_id)?;
                let length = read_length(reader)?;

                if element_type == TagType::End && length != 0 {
                    return Err(NbtError::EndTagInNonEmptyList);
                }

                let mut elements = Vec::new();
                elements
                    .try_reserve_exact(length)
                    .map_err(|_| NbtError::AllocationFailed)?;

                for _ in 0..length {
                    elements.push(Self::read_payload(reader, element_type, depth + 1)?);
                }

                Ok(Self::List {
                    element_type,
                    elements,
                })
            }
            TagType::Compound => {
                let mut entries = BTreeMap::new();
                let mut entry_count = 0_usize;

                loop {
                    let child_type = TagType::from_id(read_u8(reader)?)?;
                    if child_type == TagType::End {
                        break;
                    }

                    entry_count += 1;
                    check_collection_length(entry_count)?;

                    let child_name = read_string(reader)?;
                    let child_payload = Self::read_payload(reader, child_type, depth + 1)?;
                    entries.insert(child_name, child_payload);
                }

                Ok(Self::Compound(entries))
            }
        }
    }

    fn write_payload<W: Write>(&self, writer: &mut W, depth: usize) -> Result<(), NbtError> {
        check_depth(depth)?;

        match self {
            Self::Byte(value) => write_u8(writer, *value as u8),
            Self::Short(value) => writer.write_all(&value.to_be_bytes()).map_err(NbtError::Io),
            Self::Int(value) => writer.write_all(&value.to_be_bytes()).map_err(NbtError::Io),
            Self::Long(value) => writer.write_all(&value.to_be_bytes()).map_err(NbtError::Io),
            Self::Float(value) => writer
                .write_all(&value.to_bits().to_be_bytes())
                .map_err(NbtError::Io),
            Self::Double(value) => writer
                .write_all(&value.to_bits().to_be_bytes())
                .map_err(NbtError::Io),
            Self::ByteArray(bytes) => {
                write_length(writer, bytes.len())?;
                writer.write_all(bytes).map_err(NbtError::Io)
            }
            Self::String(value) => write_string(writer, value),
            Self::List {
                element_type,
                elements,
            } => {
                check_collection_length(elements.len())?;
                if *element_type == TagType::End && !elements.is_empty() {
                    return Err(NbtError::EndTagInNonEmptyList);
                }

                write_u8(writer, element_type.id())?;
                write_length(writer, elements.len())?;

                for element in elements {
                    let actual_type = element.tag_type();
                    if actual_type != *element_type {
                        return Err(NbtError::ListElementTypeMismatch {
                            expected: *element_type,
                            actual: actual_type,
                        });
                    }
                    element.write_payload(writer, depth + 1)?;
                }

                Ok(())
            }
            Self::Compound(entries) => {
                check_collection_length(entries.len())?;

                for (name, payload) in entries {
                    write_u8(writer, payload.tag_type().id())?;
                    write_string(writer, name)?;
                    payload.write_payload(writer, depth + 1)?;
                }

                write_u8(writer, TagType::End.id())
            }
        }
    }
}

/// Errors returned by the NBT reader and writer.
#[derive(Debug)]
pub enum NbtError {
    Io(io::Error),
    UnexpectedEndTag,
    UnknownTagType(u8),
    NegativeLength(i32),
    CollectionTooLarge(usize),
    MaximumDepthExceeded,
    InvalidModifiedUtf8,
    StringTooLong(usize),
    EndTagInNonEmptyList,
    ListElementTypeMismatch {
        expected: TagType,
        actual: TagType,
    },
    AllocationFailed,
}

impl fmt::Display for NbtError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "NBT I/O error: {error}"),
            Self::UnexpectedEndTag => write!(formatter, "TAG_End is not valid in this position"),
            Self::UnknownTagType(id) => write!(formatter, "unknown NBT tag type: {id}"),
            Self::NegativeLength(length) => write!(formatter, "negative NBT length: {length}"),
            Self::CollectionTooLarge(length) => {
                write!(formatter, "NBT collection is too large: {length} entries")
            }
            Self::MaximumDepthExceeded => write!(formatter, "maximum NBT nesting depth exceeded"),
            Self::InvalidModifiedUtf8 => write!(formatter, "invalid Java modified UTF-8 string"),
            Self::StringTooLong(length) => {
                write!(formatter, "NBT string is too long: {length} encoded bytes")
            }
            Self::EndTagInNonEmptyList => {
                write!(formatter, "a non-empty NBT list cannot contain TAG_End")
            }
            Self::ListElementTypeMismatch { expected, actual } => write!(
                formatter,
                "NBT list expected {expected:?} elements but found {actual:?}"
            ),
            Self::AllocationFailed => write!(formatter, "could not allocate NBT collection"),
        }
    }
}

impl std::error::Error for NbtError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for NbtError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

fn check_depth(depth: usize) -> Result<(), NbtError> {
    if depth > MAX_NESTING_DEPTH {
        return Err(NbtError::MaximumDepthExceeded);
    }
    Ok(())
}

fn check_collection_length(length: usize) -> Result<(), NbtError> {
    if length > MAX_COLLECTION_LENGTH {
        return Err(NbtError::CollectionTooLarge(length));
    }
    Ok(())
}

fn read_length<R: Read>(reader: &mut R) -> Result<usize, NbtError> {
    let length = read_i32(reader)?;
    if length < 0 {
        return Err(NbtError::NegativeLength(length));
    }

    let length = length as usize;
    check_collection_length(length)?;
    Ok(length)
}

fn write_length<W: Write>(writer: &mut W, length: usize) -> Result<(), NbtError> {
    check_collection_length(length)?;
    let length = i32::try_from(length).map_err(|_| NbtError::CollectionTooLarge(length))?;
    writer.write_all(&length.to_be_bytes())?;
    Ok(())
}

fn read_u8<R: Read>(reader: &mut R) -> Result<u8, NbtError> {
    let mut bytes = [0_u8; 1];
    reader.read_exact(&mut bytes)?;
    Ok(bytes[0])
}

fn write_u8<W: Write>(writer: &mut W, value: u8) -> Result<(), NbtError> {
    writer.write_all(&[value])?;
    Ok(())
}

fn read_u16<R: Read>(reader: &mut R) -> Result<u16, NbtError> {
    let mut bytes = [0_u8; 2];
    reader.read_exact(&mut bytes)?;
    Ok(u16::from_be_bytes(bytes))
}

fn read_u32<R: Read>(reader: &mut R) -> Result<u32, NbtError> {
    let mut bytes = [0_u8; 4];
    reader.read_exact(&mut bytes)?;
    Ok(u32::from_be_bytes(bytes))
}

fn read_u64<R: Read>(reader: &mut R) -> Result<u64, NbtError> {
    let mut bytes = [0_u8; 8];
    reader.read_exact(&mut bytes)?;
    Ok(u64::from_be_bytes(bytes))
}

fn read_i16<R: Read>(reader: &mut R) -> Result<i16, NbtError> {
    let mut bytes = [0_u8; 2];
    reader.read_exact(&mut bytes)?;
    Ok(i16::from_be_bytes(bytes))
}

fn read_i32<R: Read>(reader: &mut R) -> Result<i32, NbtError> {
    let mut bytes = [0_u8; 4];
    reader.read_exact(&mut bytes)?;
    Ok(i32::from_be_bytes(bytes))
}

fn read_i64<R: Read>(reader: &mut R) -> Result<i64, NbtError> {
    let mut bytes = [0_u8; 8];
    reader.read_exact(&mut bytes)?;
    Ok(i64::from_be_bytes(bytes))
}

fn read_string<R: Read>(reader: &mut R) -> Result<String, NbtError> {
    let encoded_length = read_u16(reader)? as usize;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(encoded_length)
        .map_err(|_| NbtError::AllocationFailed)?;
    bytes.resize(encoded_length, 0);
    reader.read_exact(&mut bytes)?;
    decode_modified_utf8(&bytes)
}

fn write_string<W: Write>(writer: &mut W, value: &str) -> Result<(), NbtError> {
    let bytes = encode_modified_utf8(value)?;
    let length =
        u16::try_from(bytes.len()).map_err(|_| NbtError::StringTooLong(bytes.len()))?;
    writer.write_all(&length.to_be_bytes())?;
    writer.write_all(&bytes)?;
    Ok(())
}

fn decode_modified_utf8(bytes: &[u8]) -> Result<String, NbtError> {
    let mut utf16 = Vec::with_capacity(bytes.len());
    let mut index = 0;

    while index < bytes.len() {
        let first = bytes[index];

        if first & 0x80 == 0 {
            utf16.push(u16::from(first));
            index += 1;
            continue;
        }

        if first & 0xE0 == 0xC0 {
            if index + 1 >= bytes.len() {
                return Err(NbtError::InvalidModifiedUtf8);
            }
            let second = bytes[index + 1];
            if second & 0xC0 != 0x80 {
                return Err(NbtError::InvalidModifiedUtf8);
            }

            let value = (u16::from(first & 0x1F) << 6) | u16::from(second & 0x3F);
            if value != 0 && value < 0x80 {
                return Err(NbtError::InvalidModifiedUtf8);
            }

            utf16.push(value);
            index += 2;
            continue;
        }

        if first & 0xF0 == 0xE0 {
            if index + 2 >= bytes.len() {
                return Err(NbtError::InvalidModifiedUtf8);
            }
            let second = bytes[index + 1];
            let third = bytes[index + 2];
            if second & 0xC0 != 0x80 || third & 0xC0 != 0x80 {
                return Err(NbtError::InvalidModifiedUtf8);
            }

            let value = (u16::from(first & 0x0F) << 12)
                | (u16::from(second & 0x3F) << 6)
                | u16::from(third & 0x3F);
            if value < 0x800 {
                return Err(NbtError::InvalidModifiedUtf8);
            }

            utf16.push(value);
            index += 3;
            continue;
        }

        return Err(NbtError::InvalidModifiedUtf8);
    }

    String::from_utf16(&utf16).map_err(|_| NbtError::InvalidModifiedUtf8)
}

fn encode_modified_utf8(value: &str) -> Result<Vec<u8>, NbtError> {
    let mut bytes = Vec::new();

    for unit in value.encode_utf16() {
        if (1..=0x7F).contains(&unit) {
            bytes.push(unit as u8);
        } else if unit <= 0x07FF {
            bytes.push(0xC0 | ((unit >> 6) as u8));
            bytes.push(0x80 | ((unit & 0x3F) as u8));
        } else {
            bytes.push(0xE0 | ((unit >> 12) as u8));
            bytes.push(0x80 | (((unit >> 6) & 0x3F) as u8));
            bytes.push(0x80 | ((unit & 0x3F) as u8));
        }

        if bytes.len() > u16::MAX as usize {
            return Err(NbtError::StringTooLong(bytes.len()));
        }
    }

    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::{NamedTag, NbtError, Tag, TagType};
    use std::collections::BTreeMap;
    use std::io::Cursor;

    #[test]
    fn nested_nbt_round_trips_and_preserves_java_strings() {
        let mut entries = BTreeMap::new();
        entries.insert("Byte".to_owned(), Tag::Byte(-7));
        entries.insert("Short".to_owned(), Tag::Short(32000));
        entries.insert("Int".to_owned(), Tag::Int(123456));
        entries.insert("Long".to_owned(), Tag::Long(9_000_000_000));
        entries.insert("Float".to_owned(), Tag::Float(0.5));
        entries.insert("Double".to_owned(), Tag::Double(0.25));
        entries.insert("Bytes".to_owned(), Tag::ByteArray(vec![0, 1, 127, 255]));
        entries.insert(
            "Text".to_owned(),
            Tag::String("KIX\0 Craft 🌍".to_owned()),
        );
        entries.insert(
            "Numbers".to_owned(),
            Tag::List {
                element_type: TagType::Int,
                elements: vec![Tag::Int(1), Tag::Int(2), Tag::Int(3)],
            },
        );

        let original = NamedTag {
            name: "Level".to_owned(),
            payload: Tag::Compound(entries),
        };

        let mut encoded = Vec::new();
        original.write_to(&mut encoded).expect("NBT write succeeds");
        let decoded =
            NamedTag::read_from(&mut Cursor::new(encoded)).expect("NBT read succeeds");

        assert_eq!(decoded, original);
    }

    #[test]
    fn empty_compound_has_the_legacy_end_marker() {
        let mut encoded = Vec::new();
        let root = NamedTag {
            name: String::new(),
            payload: Tag::Compound(BTreeMap::new()),
        };

        root.write_to(&mut encoded).expect("NBT write succeeds");

        assert_eq!(encoded, vec![10, 0, 0, 0]);
    }

    #[test]
    fn end_tag_cannot_be_a_root_tag() {
        let error = NamedTag::read_from(&mut Cursor::new(vec![0])).unwrap_err();

        assert!(matches!(error, NbtError::UnexpectedEndTag));
    }

    #[test]
    fn unknown_tag_ids_are_rejected() {
        let error = NamedTag::read_from(&mut Cursor::new(vec![11])).unwrap_err();

        assert!(matches!(error, NbtError::UnknownTagType(11)));
    }

    #[test]
    fn list_payloads_must_match_the_declared_type() {
        let root = NamedTag {
            name: String::new(),
            payload: Tag::List {
                element_type: TagType::Byte,
                elements: vec![Tag::Int(1)],
            },
        };
        let error = root.write_to(&mut Vec::new()).unwrap_err();

        assert!(matches!(
            error,
            NbtError::ListElementTypeMismatch {
                expected: TagType::Byte,
                actual: TagType::Int
            }
        ));
    }
}
