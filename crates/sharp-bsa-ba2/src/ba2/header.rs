//! Ports of `BA2Header.cs` and `BA2Enums.cs`.

use crate::binary::BinaryReader;
use crate::enums::ArchiveTypes;
use crate::error::{ArchiveError, Result};

/// Port of `CompressionFormat`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompressionFormat {
    Zip,
    LZ4,
}

/// Port of `BA2HeaderType` (parsed case-insensitively from 4 chars).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BA2HeaderType {
    GNRL,
    DX10,
    GNMF,
    Unknown,
}

impl BA2HeaderType {
    fn parse(s: &str) -> Self {
        match s.to_ascii_uppercase().as_str() {
            "GNRL" => Self::GNRL,
            "DX10" => Self::DX10,
            "GNMF" => Self::GNMF,
            _ => Self::Unknown,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::GNRL => "GNRL",
            Self::DX10 => "DX10",
            Self::GNMF => "GNMF",
            Self::Unknown => "Unknown",
        }
    }
}

/// Port of `BA2Header` struct.
#[derive(Debug, Clone, Copy)]
pub struct BA2Header {
    pub magic: &'static str, // "BTDX" (or Unknown → error at parse time)
    pub version: u32,
    pub type_: BA2HeaderType,
    pub num_files: u32,
    pub name_table_offset: u64,
    pub unknown1: u32,
    pub unknown2: u32,
    pub unknown3: u32,
    pub compression_format: CompressionFormat,
}

impl BA2Header {
    pub fn read(reader: &mut BinaryReader) -> Result<Self> {
        let magic_chars = reader.read_chars(4)?;
        // Enum.TryParse(magic, ignoreCase: true, out BA2HeaderMagic)
        if !magic_chars.eq_ignore_ascii_case("BTDX") {
            return Err(ArchiveError::UnknownBa2Magic(magic_chars));
        }
        let magic = "BTDX";

        let version = reader.read_u32()?;

        let type_chars = reader.read_chars(4)?;
        let type_ = BA2HeaderType::parse(&type_chars);
        if type_ == BA2HeaderType::Unknown {
            return Err(ArchiveError::UnknownBa2Type(type_chars));
        }

        let num_files = reader.read_u32()?;
        let name_table_offset = reader.read_u64()?;

        let (unknown1, unknown2, unknown3) = (0u32, 0u32, 0u32);

        let (unknown1, unknown2) = if version == 2 {
            (reader.read_u32()?, reader.read_u32()?)
        } else {
            (unknown1, unknown2)
        };

        let (unknown1, unknown2, unknown3) = if version == 3 {
            (
                reader.read_u32()?,
                reader.read_u32()?,
                reader.read_u32()?,
            )
        } else {
            (unknown1, unknown2, unknown3)
        };

        // If version is 3, then Unknown1 means which compression format is used.
        let compression_format = if version == 3 && unknown1 == 1 {
            CompressionFormat::LZ4
        } else {
            CompressionFormat::Zip
        };

        Ok(Self {
            magic,
            version,
            type_,
            num_files,
            name_table_offset,
            unknown1,
            unknown2,
            unknown3,
            compression_format,
        })
    }

    /// Port of `BA2.ConvertType` (`Enum.TryParse("BA2_" + type, ...)`).
    pub fn archive_type(&self) -> ArchiveTypes {
        match ArchiveTypes::from_ba2_header_type(self.type_.as_str()) {
            Some(t) => t,
            None => match self.type_ {
                BA2HeaderType::Unknown => ArchiveTypes::BA2_GNRL, // unreachable: parse rejects unknown
                _ => unreachable!(),
            },
        }
    }
}

impl std::fmt::Display for BA2Header {
    /// Port of `BA2Header.ToString()`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Magic: {} Version: {} Type: {} NumFiles: {} NameTableOffset: {}",
            self.magic, self.version, self.type_.as_str(), self.num_files, self.name_table_offset
        )
    }
}
