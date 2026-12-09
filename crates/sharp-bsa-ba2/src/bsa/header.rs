//! Ports of `BSAHeader.cs`, `BSAHeaderMW.cs`, `BSAFolderInfo.cs` and
//! `BSAFileInfo.cs`.

use crate::binary::BinaryReader;

/// Port of `BSAHeader`.
#[derive(Debug, Clone, Copy)]
pub struct BSAHeader {
    pub version: u32,
    pub folder_record_offset: u32,
    pub archive_flags: u32,
    pub folder_count: u32,
    pub file_count: u32,
    pub folder_name_length: u32,
    pub file_name_length: u32,
    pub file_flags: u32,
}

impl BSAHeader {
    pub fn read(reader: &mut BinaryReader) -> std::io::Result<Self> {
        Ok(Self {
            version: reader.read_u32()?,
            folder_record_offset: reader.read_u32()?,
            archive_flags: reader.read_u32()?,
            folder_count: reader.read_u32()?,
            file_count: reader.read_u32()?,
            folder_name_length: reader.read_u32()?,
            file_name_length: reader.read_u32()?,
            file_flags: reader.read_u32()?,
        })
    }
}

/// Port of `BSAHeaderMW`.
#[derive(Debug, Clone, Copy)]
pub struct BSAHeaderMW {
    pub version: u32,
    pub hash_offset: u32,
    pub file_count: u32,
}

impl BSAHeaderMW {
    pub const SIZE: u32 = 12;

    pub fn read(reader: &mut BinaryReader, version: u32) -> std::io::Result<Self> {
        Ok(Self {
            version,
            hash_offset: reader.read_u32()?,
            file_count: reader.read_u32()?,
        })
    }
}

/// Port of `BSAFolderInfo`.
#[derive(Debug, Clone)]
pub struct BSAFolderInfo {
    pub hash: u64,
    pub file_count: u32,
    pub unk1: u32,
    pub offset: u64,
    pub folder_name: String,
    pub files: Vec<BSAFileInfo>,
}

impl BSAFolderInfo {
    pub fn read(reader: &mut BinaryReader, version: i32) -> std::io::Result<Self> {
        let hash = reader.read_u64()?;
        let file_count = reader.read_u32()?;

        let unk1 = if version == super::SSE_HEADER_VERSION {
            reader.read_u32()?
        } else {
            0
        };

        let offset = if version == super::SSE_HEADER_VERSION {
            reader.read_u64()?
        } else {
            reader.read_u32()? as u64
        };

        Ok(Self {
            hash,
            file_count,
            unk1,
            offset,
            folder_name: String::new(),
            files: Vec::new(),
        })
    }
}

/// Port of `BSAFileInfo`.
#[derive(Debug, Clone, Copy)]
pub struct BSAFileInfo {
    pub hash: u64,
    pub size_flags: u32,
    pub offset: u32,
}

impl BSAFileInfo {
    pub fn read(reader: &mut BinaryReader) -> std::io::Result<Self> {
        Ok(Self {
            hash: reader.read_u64()?,
            size_flags: reader.read_u32()?,
            offset: reader.read_u32()?,
        })
    }
}
