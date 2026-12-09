//! Port of `DAT2FileEntry.cs`.

use crate::binary::BinaryReader;

/// Port of `DAT2FileEntry`.
#[derive(Debug, Clone)]
pub struct DAT2FileEntry {
    pub filename_size: i32,
    pub filename: String,
    pub compressed: bool,
    pub real_size: u32,
    pub packed_size: u32,
    pub offset: u32,
}

impl DAT2FileEntry {
    pub fn read(reader: &mut BinaryReader) -> std::io::Result<Self> {
        let filename_size = reader.read_i32()?;
        let filename = reader
            .read_chars(filename_size.max(0) as usize)?
            .trim_start_matches('\\')
            .to_string();
        let compressed = reader.read_u8()? == 1;
        let real_size = reader.read_u32()?;
        let packed_size = reader.read_u32()?;
        let offset = reader.read_u32()?;

        Ok(Self {
            filename_size,
            filename,
            compressed,
            real_size,
            packed_size,
            offset,
        })
    }
}
