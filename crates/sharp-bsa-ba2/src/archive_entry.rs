//! Port of `Sharp.BSA.BA2/ArchiveEntry.cs` plus the per-type entry classes.
//!
//! The C# entries hold a back-reference to their `Archive` for flags; in Rust
//! that shared state lives in [`ArchiveInfo`] (an `Arc` inside each entry),
//! and type-specific data lives in [`EntryKind`].

use crate::binary::BinaryReader;
use crate::enums::ArchiveTypes;
use crate::error::Result;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

/// Per-entry kind data (the subclass-specific fields of the C# classes).
#[derive(Debug, Clone)]
pub enum EntryKind {
    /// `BSAFileEntry` (also used for DAT_F2 via the Fallout2 constructor).
    Bsa {
        version: crate::bsa::BSAFileVersion,
        mw_name_hash: u64,
    },
    /// `XNGBSAFileEntry`.
    Xng {
        record_id: u16,
    },
    /// `BA2FileEntry` (GNRL).
    Ba2General {
        flags: u32,
        align: u32,
    },
    /// `BA2TextureEntry` (DX10).
    Ba2Texture {
        unk1: u8,
        num_chunks: u8,
        chunk_hdr_len: u16,
        height: u16,
        width: u16,
        num_mips: u8,
        format: u8,
        is_cubemap: u8,
        tile_mode: u8,
        chunks: Vec<crate::ba2::BA2TextureChunk>,
        /// `GenerateTextureHeader` (defaults true).
        generate_texture_header: bool,
        /// `dataSizePosition` (starts at -1).
        data_size_position: i64,
    },
    /// `BA2GNFEntry` (GNMF).
    Ba2Gnf {
        num_chunks: u32,
        format: u32,
        num_format: u32,
        height: u32,
        width: u32,
        gnf_header: Vec<u8>,
        chunk_hdr_len: u16,
        unk2: u32,
        align: u32,
        chunks: Vec<crate::ba2::BA2TextureChunk>,
    },
}

/// Shared per-archive state that C# entries reached through their `Archive`
/// back-reference.
#[derive(Debug, Clone)]
pub struct ArchiveInfo {
    /// `Archive.FullPath`
    pub full_path: PathBuf,
    /// `Archive.LastWriteTime`
    pub last_write_time: SystemTime,
    /// `Archive.Type`
    pub archive_type: ArchiveTypes,
    /// `BSA.ContainsFileNameBlobs`
    pub contains_file_name_blobs: bool,
    /// `BSA.Compressed` (BSA archive flag; false for MW/XN unless XnGine
    /// has compressed records — XnGine entries carry their own flag).
    pub compressed: bool,
    /// `Archive.HasNameTable` (resolved at open time).
    pub has_name_table: bool,
    /// `(BA2)Header.Version`
    pub ba2_version: u32,
    /// `(BA2)Header.CompressionFormat`
    pub ba2_compression_format: crate::ba2::CompressionFormat,
    /// `Archive.MatchLastWriteTime`
    pub match_last_write_time: bool,
    /// The `Encoding` the archive was opened with (C# `Archive.Encoding`).
    pub encoding: crate::binary::TextEncoding,
}

impl ArchiveInfo {
    /// The archive's text encoding (used when re-opening readers for preview
    /// or extraction).
    pub fn encoding_hint(&self) -> crate::binary::TextEncoding {
        self.encoding
    }
}

impl ArchiveInfo {
    pub fn file_name(&self) -> String {
        self.full_path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default()
    }
}

/// Port of the abstract `ArchiveEntry` (fields + dispatch over `EntryKind`).
#[derive(Debug, Clone)]
pub struct ArchiveEntry {
    /// `BytesWritten` — reset at the start of each extraction, as in C#.
    pub bytes_written: u64,
    /// Index of the entry in the archive (preserves the C# `Index` quirk —
    /// see `BSA.Open`, where folder-scoped `j` is assigned instead of a
    /// running counter).
    pub index: i32,
    /// Whether a hash was translated back into a filename.
    pub had_hash_translated: bool,
    pub name_hash: u32,
    pub dir_hash: u32,
    /// File extension (BA2 only; empty for BSA entries).
    pub extension: String,
    /// Full file path.
    pub full_path: String,
    /// Original unchanged full path.
    pub full_path_original: String,
    /// Whether the file is compressed.
    pub compressed: bool,
    pub offset: u64,
    /// Uncompressed file size.
    pub real_size: u32,
    /// File size.
    pub size: u32,
    pub kind: EntryKind,
    pub archive: Arc<ArchiveInfo>,
}

impl ArchiveEntry {
    /// `ArchiveEntry.FileName` — `Path.GetFileName(FullPath)`.
    pub fn file_name(&self) -> String {
        crate::utils::path_utils::file_name(&self.full_path)
    }

    /// `ArchiveEntry.Folder` — `Path.GetDirectoryName(FullPath)`.
    pub fn folder(&self) -> String {
        crate::utils::path_utils::directory_name(&self.full_path).unwrap_or_default()
    }

    /// `LowerPath` — full path in lower case.
    pub fn lower_path(&self) -> String {
        self.full_path.to_lowercase()
    }

    /// Setter for `FullPath` (used by `Common.ReplaceGNFExtensions`).
    pub fn set_full_path(&mut self, path: String) {
        self.full_path = path;
    }

    /// `entry is BA2TextureEntry`
    pub fn kind_is_ba2_texture(&self) -> bool {
        matches!(self.kind, EntryKind::Ba2Texture { .. })
    }

    /// `entry is BA2GNFEntry`
    pub fn kind_is_ba2_gnf(&self) -> bool {
        matches!(self.kind, EntryKind::Ba2Gnf { .. })
    }

    /// `GetDataStream()` using a fresh reader on the entry's own archive —
    /// the convenience shape the GUI's preview code path uses.
    pub fn get_data_stream_owned(&self) -> Result<Vec<u8>> {
        let mut reader = BinaryReader::new(&self.archive.full_path, self.archive.encoding)?;
        self.get_data_stream(&mut reader)
    }

    /// Port of `BA2TextureEntry.IsFormatSupported`.
    pub fn is_format_supported(&self) -> bool {
        match &self.kind {
            EntryKind::Ba2Texture { format, .. } => {
                crate::ba2::dds::is_dxgi_format_defined(*format)
            }
            _ => true,
        }
    }

    /// `DisplaySize` (abstract in C#, per-kind overrides preserved).
    pub fn display_size(&self) -> u32 {
        match &self.kind {
            EntryKind::Bsa { .. } | EntryKind::Xng { .. } => {
                if self.real_size > 0 { self.real_size } else { self.size }
            }
            EntryKind::Ba2General { .. } => self.real_size,
            EntryKind::Ba2Texture { chunks, .. } => {
                self.texture_header_size() + chunks.iter().map(|c| c.full_sz).sum::<u32>()
            }
            EntryKind::Ba2Gnf { chunks, .. } => {
                let mut size = self.real_size;
                for chunk in chunks {
                    size += chunk.full_sz;
                }
                size
            }
        }
    }

    /// `DisplaySizeFormatted` — `FormatBytes(DisplaySize)`.
    pub fn display_size_formatted(&self) -> String {
        format_bytes(self.display_size() as i64)
    }

    /// `Size` override on `BA2TextureEntry`.
    pub fn size(&self) -> u32 {
        match &self.kind {
            EntryKind::Ba2Texture { chunks, .. } => {
                let mut size = self.texture_header_size();
                let compressed = chunks[0].pack_sz != 0;
                for chunk in chunks {
                    size += if compressed { chunk.pack_sz } else { chunk.full_sz };
                }
                size
            }
            _ => self.size,
        }
    }

    /// `RealSize` override on `BA2TextureEntry`: DDS magic + header(s) +
    /// `max(fullSz, packSz)` per chunk.
    pub fn real_size(&self) -> u32 {
        match &self.kind {
            EntryKind::Ba2Texture { chunks, .. } => {
                self.texture_header_size()
                    + chunks
                        .iter()
                        .map(|c| c.full_sz.max(c.pack_sz))
                        .sum::<u32>()
            }
            _ => self.real_size,
        }
    }

    /// `Offset` override on `BA2TextureEntry` → `Chunks[0].offset`.
    pub fn offset(&self) -> u64 {
        match &self.kind {
            EntryKind::Ba2Texture { chunks, .. } => chunks[0].offset,
            _ => self.offset,
        }
    }

    /// `GetSizeInArchive` (per-type overrides preserved). The BSA_SE branch
    /// reads the name-blob length byte live from the stream at `Offset` and
    /// leaves the position moved, exactly as the C# does.
    pub fn get_size_in_archive(&self, reader: &mut BinaryReader) -> Result<u64> {
        match &self.kind {
            EntryKind::Bsa { .. } => {
                if self.archive.archive_type == ArchiveTypes::BSA_SE {
                    let mut filesz = (self.size & 0x3fff_ffff) as u64;
                    reader.set_position(self.offset);

                    if self.archive.contains_file_name_blobs {
                        let len = reader.read_u8()? as u64;
                        filesz -= len + 1;
                    }

                    if self.size > 0 && self.compressed {
                        filesz -= 4;
                    }

                    Ok(filesz)
                } else {
                    Ok(self.size as u64)
                }
            }
            EntryKind::Xng { .. } => Ok(self.size as u64),
            EntryKind::Ba2General { .. } => {
                Ok(if self.compressed { self.size as u64 } else { self.real_size as u64 })
            }
            EntryKind::Ba2Texture { chunks, .. } => Ok(chunks
                .iter()
                .map(|c| if self.compressed { c.pack_sz } else { c.full_sz } as u64)
                .sum()),
            EntryKind::Ba2Gnf { .. } => Ok(self.size.max(self.real_size) as u64),
        }
    }

    /// `GetToolTipText` (per-type overrides preserved).
    pub fn get_tool_tip_text(&self) -> String {
        match &self.kind {
            EntryKind::Bsa { version, .. } => format!(
                "Version:\t\t {}\nOffset:\t\t {}\nSize:\t\t {}\nReal Size:\t {}\nCompressed:\t {}",
                version, self.offset, self.size, self.real_size, self.compressed
            ),
            EntryKind::Xng { record_id } => format!(
                "Offset:\t\t {}\nSize:\t\t {}\nReal Size:\t {}\nCompressed:\t {}\nRecord ID:\t {}",
                self.offset, self.size, self.real_size, self.compressed, record_id
            ),
            EntryKind::Ba2General { flags, align } => format!(
                "Name hash:\t {:X}\nDirectory hash:\t {:X}\nFlags:\t\t {:X}\nOffset:\t\t {}\nSize:\t\t {}\nReal Size:\t {}\nAlign:\t\t {:X}",
                self.name_hash, self.dir_hash, flags, self.offset, self.size, self.real_size, align
            ),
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
                ..
            } => format!(
                "Name hash:\t {:X}\nDirectory hash:\t {:X}\nDXGI format:\t {} ({})\nResolution:\t {}x{}\nChunks:\t\t {}\nChunk header len:\t {}\nMipmaps:\t {}\nCubemap:\t {}\nTile mode:\t {}\n\nunk1:\t\t {}",
                self.name_hash,
                self.dir_hash,
                crate::ba2::dds::dxgi_format_full_name(*format).unwrap_or(""),
                format,
                width,
                height,
                num_chunks,
                chunk_hdr_len,
                num_mips,
                *is_cubemap != 0,
                tile_mode,
                unk1
            ),
            EntryKind::Ba2Gnf {
                num_chunks,
                format,
                num_format,
                height,
                width,
                chunk_hdr_len,
                unk2,
                align,
                ..
            } => format!(
                "Name hash:\t {:X}\nDirectory hash:\t {:X}\nDXGI format:\t {} ({})\nResolution:\t {}x{}\nChunks:\t\t {}\nChunk header len:\t {}\nNum format:\t {}\nOffset:\t\t {}\nSize:\t\t {}\nReal Size:\t {}\nAlign:\t\t {:X}\n\nunk2:\t\t {}",
                self.name_hash,
                self.dir_hash,
                crate::ba2::dds::dxgi_format_full_name(*format as u8).unwrap_or(""),
                format,
                width,
                height,
                num_chunks,
                chunk_hdr_len,
                num_format,
                self.offset,
                self.size,
                self.real_size,
                align,
                unk2
            ),
        }
    }
}

/// Port of `ArchiveEntry.FormatBytes`.
pub fn format_bytes(bytes: i64) -> String {
    const SCALE: i64 = 1024;
    let orders = ["GB", "MB", "KB", "Bytes"];
    let mut max: i64 = SCALE.pow(orders.len() as u32 - 1);
    for order in orders {
        if bytes > max {
            // string.Format("{0:##.##} {1}", decimal.Divide(bytes, max), order)
            // → up to two decimals, trailing zeros dropped.
            let value = bytes as f64 / max as f64;
            return format!("{} {}", format_two_decimals(value), order);
        }
        max /= SCALE;
    }
    "0 Bytes".to_string()
}

/// .NET custom numeric format `"##.##"`: two decimals max, no trailing zeros,
/// no leading zero digits beyond the integer part.
fn format_two_decimals(value: f64) -> String {
    let s = format!("{:.2}", value);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    s.to_string()
}
