//! Port of `Sharp.BSA.BA2/BA2Util/*` (BA2 reader, DDS header generation).

pub mod dds;
mod header;
mod state;

pub use header::{BA2Header, BA2HeaderType, CompressionFormat};
pub use state::{open_ba2, Ba2State};

use crate::archive_entry::{ArchiveEntry, EntryKind};
use crate::error::Result;

/// Magic constant used by `Archive::open` dispatch (`"BTDX"`).
pub const BA2_MAGIC: u32 = 0x58_44_54_42; // 'B','T','D','X' little-endian

/// Port of `BA2TextureChunk`.
#[derive(Debug, Clone, Copy)]
pub struct BA2TextureChunk {
    pub offset: u64,
    pub pack_sz: u32,
    pub full_sz: u32,
    pub start_mip: u16,
    pub end_mip: u16,
    pub align: u32,
}

impl BA2TextureChunk {
    pub fn read(reader: &mut crate::binary::BinaryReader) -> std::io::Result<Self> {
        Ok(Self {
            offset: reader.read_u64()?,
            pack_sz: reader.read_u32()?,
            full_sz: reader.read_u32()?,
            start_mip: reader.read_u16()?,
            end_mip: reader.read_u16()?,
            align: reader.read_u32()?,
        })
    }
}

/// Builds the shared full-path string used by all BA2 entry types:
/// `FullPath = (dirHash > 0 ? $"{dirHash:X}_" : "") + $"{nameHash:X}.{ext}"`
pub(crate) fn build_full_path(name_hash: u32, dir_hash: u32, extension: &str) -> String {
    let mut full_path = if dir_hash > 0 {
        format!("{:X}_", dir_hash)
    } else {
        String::new()
    };
    full_path += &format!("{:X}.{}", name_hash, extension.trim_end_matches('\0'));
    full_path
}

/// Reads the common GNRL/DX10/GNF entry prologue (hashes + extension).
pub(crate) fn read_entry_prelude(
    reader: &mut crate::binary::BinaryReader,
) -> std::io::Result<(u32, String, u32)> {
    let name_hash = reader.read_u32()?;
    let extension = reader.read_chars(4)?;
    let dir_hash = reader.read_u32()?;
    Ok((name_hash, extension, dir_hash))
}

// The C# constructor takes the same parameters (BA2FileEntry(...)).
#[allow(clippy::too_many_arguments)]
pub(crate) fn make_base_entry(
    archive: &crate::archive::Archive,
    name_hash: u32,
    dir_hash: u32,
    extension: String,
    kind: EntryKind,
    compressed: bool,
    offset: u64,
    size: u32,
    real_size: u32,
) -> ArchiveEntry {
    let full_path = build_full_path(name_hash, dir_hash, &extension);
    ArchiveEntry {
        bytes_written: 0,
        index: -1,
        had_hash_translated: false,
        name_hash,
        dir_hash,
        extension,
        full_path: full_path.clone(),
        full_path_original: full_path,
        compressed,
        offset,
        real_size,
        size,
        kind,
        archive: archive.info.clone(),
    }
}

/// Port of `BA2FileEntry` constructor body (GNRL).
pub(crate) fn read_general_entry(
    archive: &crate::archive::Archive,
    reader: &mut crate::binary::BinaryReader,
) -> std::io::Result<ArchiveEntry> {
    let (name_hash, extension, dir_hash) = read_entry_prelude(reader)?;

    let flags = reader.read_u32()?;
    let offset = reader.read_u64()?;
    let size = reader.read_u32()?;
    let real_size = reader.read_u32()?;
    let align = reader.read_u32()?;

    Ok(make_base_entry(
        archive,
        name_hash,
        dir_hash,
        extension,
        EntryKind::Ba2General { flags, align },
        // Compressed => this.Size != 0
        size != 0,
        offset,
        size,
        real_size,
    ))
}

/// Port of `BA2TextureEntry` constructor body (DX10).
pub(crate) fn read_texture_entry(
    archive: &crate::archive::Archive,
    reader: &mut crate::binary::BinaryReader,
) -> std::io::Result<ArchiveEntry> {
    let (name_hash, extension, dir_hash) = read_entry_prelude(reader)?;

    let unk1 = reader.read_u8()?;
    let num_chunks = reader.read_u8()?;
    let chunk_hdr_len = reader.read_u16()?;
    let height = reader.read_u16()?;
    let width = reader.read_u16()?;
    let num_mips = reader.read_u8()?;
    let format = reader.read_u8()?;
    let is_cubemap = reader.read_u8()?;
    let tile_mode = reader.read_u8()?;

    let mut chunks = Vec::with_capacity(num_chunks as usize);
    for _ in 0..num_chunks {
        chunks.push(BA2TextureChunk::read(reader)?);
    }

    // After testing it seems like ALL textures are compressed.
    let compressed = chunks[0].pack_sz != 0;

    Ok(make_base_entry(
        archive,
        name_hash,
        dir_hash,
        extension,
        EntryKind::Ba2Texture {
            unk1,
            num_chunks,
            chunk_hdr_len,
            height,
            width,
            num_mips,
            format,
            is_cubemap,
            tile_mode,
            chunks,
            generate_texture_header: true,
            data_size_position: -1,
        },
        compressed,
        0, // Offset override → Chunks[0].offset (see ArchiveEntry::offset)
        0, // Size/RealSize are computed overrides
        0,
    ))
}

/// Port of `BA2GNFEntry` constructor body (GNMF).
pub(crate) fn read_gnf_entry(
    archive: &crate::archive::Archive,
    reader: &mut crate::binary::BinaryReader,
) -> Result<ArchiveEntry> {
    const GNF_INT_FIRST_14_BIT_MASK: u32 = (1 << 14) - 1;

    let (name_hash, extension, dir_hash) = read_entry_prelude(reader)?;

    reader.read_u8()?; // Unknown
    let num_chunks = reader.read_u8()? as u32;
    let chunk_hdr_len = reader.read_u16()?;

    let gnf_header = reader.read_bytes(32)?;

    let format_info = u32::from_le_bytes([gnf_header[4], gnf_header[5], gnf_header[6], gnf_header[7]]);
    let format = format_info >> 20 & ((1 << 6) - 1); // Skip first 20 bits then take 6 next bits
    let num_format = format_info >> 26 & ((1 << 4) - 1); // Skip first 26 bits then take 4 next bits

    let size_info = u32::from_le_bytes([gnf_header[8], gnf_header[9], gnf_header[10], gnf_header[11]]);
    let width = (size_info & GNF_INT_FIRST_14_BIT_MASK) + 1; // Get first 14 bits
    let height = (size_info >> 14 & GNF_INT_FIRST_14_BIT_MASK) + 1;

    let offset = reader.read_u64()?;
    let size = reader.read_u32()?;
    let real_size = reader.read_u32()?;
    let unk2 = reader.read_u32()?;
    let align = reader.read_u32()?;

    let mut chunks = Vec::with_capacity(num_chunks.saturating_sub(1) as usize);
    for _ in 0..num_chunks.saturating_sub(1) {
        chunks.push(BA2TextureChunk::read(reader)?);
    }

    Ok(make_base_entry(
        archive,
        name_hash,
        dir_hash,
        extension,
        EntryKind::Ba2Gnf {
            num_chunks,
            format,
            num_format,
            height,
            width,
            gnf_header,
            chunk_hdr_len,
            unk2,
            align,
            chunks,
        },
        false,
        offset,
        size,
        real_size,
    ))
}

/// Port of `BA2.IsFormatSupported` support check helper.
pub fn is_format_supported(format: u8) -> bool {
    dds::is_dxgi_format_defined(format)
}

/// Convenience port of `BA2TextureEntry.IsFormatSupported` on an entry.
pub fn entry_is_format_supported(entry: &ArchiveEntry) -> Result<bool> {
    match &entry.kind {
        EntryKind::Ba2Texture { format, .. } => Ok(dds::is_dxgi_format_defined(*format)),
        _ => Ok(false),
    }
}
