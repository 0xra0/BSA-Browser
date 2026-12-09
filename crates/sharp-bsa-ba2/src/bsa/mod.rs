//! Port of `Sharp.BSA.BA2/BSAUtil/*`.

mod dat2;
mod header;
mod version;
mod xng;

pub use dat2::DAT2FileEntry;
pub use header::{BSAFolderInfo, BSAFileInfo, BSAHeader, BSAHeaderMW};
pub use version::BSAFileVersion;

use crate::archive::Archive;
use crate::archive_entry::{ArchiveEntry, EntryKind};
use crate::binary::BinaryReader;
use crate::enums::ArchiveTypes;
use crate::error::{ArchiveError, Result};
use crate::utils::morrowind_name_table;
use crate::utils::path_utils;
use std::path::Path;

/// Port of the private `XnGineIndexType` enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum XnGineIndexType {
    NameRecord,  // 0x0100
    NumberRecord, // 0x0200
}

impl std::fmt::Display for XnGineIndexType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NameRecord => write!(f, "NameRecord"),
            Self::NumberRecord => write!(f, "NumberRecord"),
        }
    }
}

impl XnGineIndexType {
    pub fn raw(self) -> u16 {
        match self {
            Self::NameRecord => 0x0100,
            Self::NumberRecord => 0x0200,
        }
    }
}

/// Port of the private `XnGineDescriptor` class.
#[derive(Debug, Clone, Default)]
pub struct XnGineDescriptor {
    pub name: String,
    pub record_id: u16,
    pub compressed: i16,
    pub size: i32,
}

pub const MW_HEADER_MAGIC: u32 = 0x0000_0100; // Magic for Morrowind BSA
pub const BSA_HEADER_MAGIC: u32 = 0x0041_5342; // "BSA\0"

pub const OB_HEADER_VERSION: i32 = 0x67; // Oblivion
pub const F3_HEADER_VERSION: i32 = 0x68; // Fallout 3
pub const SSE_HEADER_VERSION: i32 = 0x69; // Skyrim Special Edition

pub const OB_BSAARCHIVE_COMPRESSFILES: u32 = 0x4;
pub const F3_BSAARCHIVE_PREFIXFULLFILENAMES: u32 = 0x100;

/// BSA-specific header state (`BSA.Header` was `object` in C#).
#[derive(Debug, Clone, Copy)]
pub enum BsaHeader {
    Ob(BSAHeader),
    Mw(BSAHeaderMW),
    None,
}

/// Port of the `BSA` class (state + `Open`).
#[derive(Debug, Clone)]
pub struct BsaState {
    pub magic: u32,
    pub header: BsaHeader,

    pub is_xn_gine_archive: bool,
    pub xn_gine_has_compressed: bool,
    pub xn_gine_index_type: XnGineIndexType,

    /// `hasNameTableMW` (defaults true).
    pub has_name_table_mw: bool,
}

impl Default for BsaState {
    fn default() -> Self {
        Self {
            magic: 0,
            header: BsaHeader::None,
            is_xn_gine_archive: false,
            xn_gine_has_compressed: false,
            xn_gine_index_type: XnGineIndexType::NameRecord,
            has_name_table_mw: true,
        }
    }
}

impl BsaState {
    /// Port of `BSA.Compressed`.
    pub fn compressed(&self) -> bool {
        if self.is_xn_gine_archive {
            return self.xn_gine_has_compressed;
        }
        match self.magic {
            BSA_HEADER_MAGIC => match self.header {
                BsaHeader::Ob(h) => (h.archive_flags & OB_BSAARCHIVE_COMPRESSFILES) > 0,
                _ => false,
            },
            _ => false,
        }
    }

    /// Port of `BSA.ContainsFileNameBlobs`.
    pub fn contains_file_name_blobs(&self) -> bool {
        match self.magic {
            BSA_HEADER_MAGIC => match self.header {
                BsaHeader::Ob(h) => {
                    if h.version == F3_HEADER_VERSION as u32 || h.version == SSE_HEADER_VERSION as u32
                    {
                        (h.archive_flags & F3_BSAARCHIVE_PREFIXFULLFILENAMES) > 0
                    } else {
                        false
                    }
                }
                _ => false,
            },
            _ => false,
        }
    }

    /// Port of `BSA.HasNameTable`.
    pub fn has_name_table(&self) -> bool {
        if self.is_xn_gine_archive {
            return self.xn_gine_index_type == XnGineIndexType::NameRecord;
        }
        match self.magic {
            BSA_HEADER_MAGIC => match self.header {
                BsaHeader::Ob(h) => (h.archive_flags & 0x1) > 0 && (h.archive_flags & 0x2) > 0,
                _ => false,
            },
            MW_HEADER_MAGIC => self.has_name_table_mw,
            _ => true,
        }
    }

    /// Port of `BSA.VersionString`.
    pub fn version_string(&self) -> String {
        if self.is_xn_gine_archive {
            return self.xn_gine_index_type.to_string();
        }
        match self.magic {
            MW_HEADER_MAGIC => match self.header {
                BsaHeader::Mw(h) => format!("{:X}", h.version),
                _ => "None".to_string(),
            },
            BSA_HEADER_MAGIC => match self.header {
                BsaHeader::Ob(h) => h.version.to_string(),
                _ => "None".to_string(),
            },
            _ => "None".to_string(),
        }
    }

    /// Port of `BSA.Type`.
    pub fn archive_type(&self) -> ArchiveTypes {
        if self.is_xn_gine_archive {
            return ArchiveTypes::BSA_XN;
        }
        match self.magic {
            MW_HEADER_MAGIC => ArchiveTypes::BSA_MW,
            BSA_HEADER_MAGIC => match self.header {
                BsaHeader::Ob(h) if h.version == SSE_HEADER_VERSION as u32 => ArchiveTypes::BSA_SE,
                BsaHeader::Ob(_) => ArchiveTypes::BSA,
                _ => ArchiveTypes::DAT_F2,
            },
            _ => ArchiveTypes::DAT_F2,
        }
    }
}

/// Port of `BSA.Open(filePath)`.
pub fn open_bsa(
    archive: &mut Archive,
    reader: &mut BinaryReader,
    state: &mut BsaState,
) -> Result<()> {
    state.is_xn_gine_archive = false;
    state.xn_gine_has_compressed = false;
    state.xn_gine_index_type = XnGineIndexType::NameRecord;

    state.magic = reader.read_u32()?;

    if state.magic == MW_HEADER_MAGIC {
        // Morrowind uses this as version
        let header = BSAHeaderMW::read(reader, state.magic)?;
        state.header = BsaHeader::Mw(header);
        archive.file_count = header.file_count as i32;
        archive.files.reserve(header.file_count as usize);
        let data_offset =
            BSAHeaderMW::SIZE as u64 + header.hash_offset as u64 + header.file_count as u64 * 8;

        // Set the shared archive info before entries are created (the C#
        // entries observe the live Archive object).
        archive.set_info(ArchiveTypes::BSA_MW, false, false);

        // Store file sizes and offsets
        for _ in 0..header.file_count {
            let size = reader.read_u32()?;
            let offset = reader.read_u32()? as u64 + data_offset;

            let entry = ArchiveEntry {
                bytes_written: 0,
                index: -1,
                had_hash_translated: false,
                name_hash: 0,
                dir_hash: 0,
                extension: String::new(),
                full_path: offset.to_string(),
                full_path_original: offset.to_string(),
                compressed: false,
                offset,
                real_size: 0,
                size,
                kind: EntryKind::Bsa {
                    version: crate::bsa::BSAFileVersion::Morrowind,
                    mw_name_hash: 0,
                },
                archive: archive.info.clone(),
            };
            archive.files.push(entry);
        }

        // Check if archive has name offset and name table, for example for Xbox
        reader.set_position(BSAHeaderMW::SIZE as u64 + header.file_count as u64 * 8);

        // First name offset should be 0 if there is one, otherwise it doesn't have one
        state.has_name_table_mw = reader.read_u32()? == 0;

        if state.has_name_table_mw {
            reader.set_position(BSAHeaderMW::SIZE as u64 + header.file_count as u64 * 12);
        } else {
            reader.set_position(reader.position() - 4); // Go Back
        }

        for i in 0..header.file_count as usize {
            if state.has_name_table_mw {
                let name = reader.read_string_to('\0')?;
                archive.files[i].full_path = path_utils::normalize_path(&name);
            } else {
                let hash = reader.read_u64()?;

                if morrowind_name_table::contains(hash) {
                    archive.files[i].full_path = morrowind_name_table::get(hash).unwrap().to_string();
                    archive.files[i].had_hash_translated = true;
                } else {
                    archive.files[i].full_path = format!("{:X}", hash);
                }

                if let EntryKind::Bsa { mw_name_hash, .. } = &mut archive.files[i].kind {
                    *mw_name_hash = hash;
                }
            }

            archive.files[i].full_path_original = archive.files[i].full_path.clone();
            archive.files[i].index = i as i32;
        }
    } else if state.magic == BSA_HEADER_MAGIC {
        let header = BSAHeader::read(reader)?;

        state.header = BsaHeader::Ob(header);
        archive.file_count = header.file_count as i32;
        archive.files.reserve(header.file_count as usize);

        // Set the shared archive info before entries are created.
        archive.set_info(
            state.archive_type(),
            state.contains_file_name_blobs(),
            state.compressed(),
        );

        let mut numfiles = vec![0i32; header.folder_count as usize];
        for item in numfiles.iter_mut() {
            // Skip hash
            reader.set_position(reader.position() + 8);
            // Read fileCount
            *item = reader.read_i32()?;
            // Skip Unk1 + offset (4 + 8 bytes) if SSE. Otherwise only offset (4 bytes)
            reader.set_position(
                reader.position()
                    + if header.version == SSE_HEADER_VERSION as u32 { 12 } else { 4 },
            );
        }

        for (i, &nf) in numfiles.iter().enumerate() {
            let folder_len = reader.read_u8()?;
            let folder = reader.read_chars(folder_len.saturating_sub(1) as usize)?;
            reader.set_position(reader.position() + 1);

            for j in 0..nf as usize {
                // Skip hash
                reader.set_position(reader.position() + 8);
                let mut size = reader.read_u32()?;
                let offset = reader.read_u32()? as u64;
                let mut comp = state.compressed();

                if (size & (1 << 30)) != 0 {
                    comp = !comp;
                    size ^= 1 << 30;
                }

                let entry = ArchiveEntry {
                    bytes_written: 0,
                    index: -1,
                    had_hash_translated: false,
                    name_hash: 0,
                    dir_hash: 0,
                    extension: String::new(),
                    full_path: folder.clone(),
                    full_path_original: folder.clone(),
                    compressed: comp,
                    offset,
                    real_size: 0,
                    size,
                    kind: EntryKind::Bsa {
                        version: crate::bsa::BSAFileVersion::Bsa,
                        mw_name_hash: 0,
                    },
                    archive: archive.info.clone(),
                };
                archive.files.push(entry);
                // NOTE: preserves the C# quirk `this.Files[j].Index = j;` —
                // `j` indexes the whole file list, not the entry just added,
                // so indices from earlier folders get overwritten.
                archive.files[j].index = j as i32;
            }
            let _ = i;
        }

        // Grab the uncompressed file size before each data block
        if archive.retrieve_real_size {
            // Save the position so we can go back after to the name table
            let pos = reader.position();

            for i in 0..header.file_count as usize {
                if !archive.files[i].compressed {
                    continue;
                }

                reader.set_position(archive.files[i].offset);

                if state.contains_file_name_blobs() {
                    let len = reader.read_u8()?;
                    // C# `Position += ReadByte() + 1` (from the pre-read position)
                    reader.set_position(archive.files[i].offset + len as u64 + 1);
                }

                archive.files[i].real_size = reader.read_u32()?;
            }

            reader.set_position(pos);
        }

        // Read name table
        for i in 0..header.file_count as usize {
            let name = reader.read_string_to('\0')?;
            let full_path = path_utils::path_combine(&archive.files[i].full_path, &name);
            archive.files[i].full_path = path_utils::normalize_path(&full_path);
            archive.files[i].full_path_original = archive.files[i].full_path.clone();
        }
    } else if {
        let fp = archive.info.full_path.clone();
        try_open_xn_gine_bsa(archive, reader, state, &fp)?
    } {
        // Parsed in helper.
    } else {
        // Assume it's a Fallout 2 DAT
        archive.set_info(ArchiveTypes::DAT_F2, false, false);

        // Assume it's a Fallout 2 DAT
        reader.set_position(reader.base_stream_len() - 8);
        let tree_size = reader.read_u32()?;
        let data_size = reader.read_u32()?;

        if data_size as u64 != reader.base_stream_len() {
            return Err(ArchiveError::NotValidBsa);
        }

        // DAT archives always have a name table
        {
            let info = std::sync::Arc::make_mut(&mut archive.info);
            info.has_name_table = true;
        }

        reader.set_position(data_size as u64 - tree_size as u64 - 8);
        archive.file_count = reader.read_i32()?;
        archive.files.reserve(archive.file_count.max(0) as usize);

        for i in 0..archive.file_count {
            let entry = DAT2FileEntry::read(reader)?;

            let e = ArchiveEntry {
                bytes_written: 0,
                index: -1,
                had_hash_translated: false,
                name_hash: 0,
                dir_hash: 0,
                extension: String::new(),
                full_path: entry.filename.clone(),
                full_path_original: entry.filename.clone(),
                compressed: entry.compressed,
                offset: entry.offset as u64,
                real_size: entry.real_size,
                size: entry.packed_size,
                kind: EntryKind::Bsa {
                    version: crate::bsa::BSAFileVersion::Fallout2,
                    mw_name_hash: 0,
                },
                archive: archive.info.clone(),
            };
            archive.files.push(e);
            archive.files[i as usize].index = i;
        }
    }

    Ok(())
}

/// Port of `BSA.TryOpenXnGineBsa(filePath)`.
fn try_open_xn_gine_bsa(
    archive: &mut Archive,
    reader: &mut BinaryReader,
    state: &mut BsaState,
    file_path: &Path,
) -> Result<bool> {
    let extension = file_path
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    let is_bsa = extension.eq_ignore_ascii_case(".bsa");
    let is_snd = extension.eq_ignore_ascii_case(".snd");
    let is_sav = extension.eq_ignore_ascii_case(".sav");

    if !is_bsa && !is_snd && !is_sav {
        return Ok(false);
    }

    let stream_len = reader.base_stream_len();
    if stream_len < 2 {
        return Ok(false);
    }

    reader.set_position(0);
    let record_count = reader.read_u16()?;
    let mut type_raw = XnGineIndexType::NameRecord.raw();
    let mut data_start_offset: u64 = 4;

    if stream_len >= 4 {
        type_raw = reader.read_u16()?;
    } else {
        data_start_offset = 2;
    }

    let type_;
    if type_raw == XnGineIndexType::NameRecord.raw() {
        type_ = XnGineIndexType::NameRecord;
    } else if type_raw == XnGineIndexType::NumberRecord.raw() {
        type_ = XnGineIndexType::NumberRecord;
    } else {
        // Only .bsa should allow the legacy headerless variant (Arena
        // GLOBAL.BSA style). .snd/.sav must have an explicit marker.
        if !is_bsa {
            return Ok(false);
        }
        type_ = XnGineIndexType::NameRecord;
        data_start_offset = 2;
    }

    let descriptor_size: u64 = if type_ == XnGineIndexType::NameRecord { 18 } else { 8 };
    let footer_size = record_count as u64 * descriptor_size;
    let footer_offset = stream_len as i64 - footer_size as i64;

    if footer_offset < data_start_offset as i64 {
        return Ok(false);
    }

    reader.set_position(footer_offset as u64);
    let mut descriptors: Vec<XnGineDescriptor> = Vec::with_capacity(record_count as usize);

    for _ in 0..record_count {
        let mut descriptor = XnGineDescriptor::default();

        if type_ == XnGineIndexType::NameRecord {
            let name_raw = reader.read_bytes(12)?;
            if name_raw.len() != 12 {
                return Ok(false);
            }

            let null_pos = name_raw
                .iter()
                .position(|&b| b == 0)
                .unwrap_or(name_raw.len());

            descriptor.name = String::from_utf8_lossy(&name_raw[..null_pos]).into_owned();
            descriptor.compressed = reader.read_i16()?;
            descriptor.size = reader.read_i32()?;
        } else {
            descriptor.record_id = reader.read_u16()?;
            descriptor.compressed = reader.read_i16()?;
            descriptor.size = reader.read_i32()?;
        }

        if descriptor.size < 0 {
            return Ok(false);
        }

        descriptors.push(descriptor);
    }

    let mut record_offset = data_start_offset;
    let mut parsed_entries: Vec<ArchiveEntry> = Vec::with_capacity(descriptors.len());

    // Set the shared archive info before entries are created.
    archive.set_info(ArchiveTypes::BSA_XN, false, false);

    for (i, descriptor) in descriptors.iter().enumerate() {
        let size = descriptor.size as u64;

        if record_offset + size > footer_offset as u64 {
            return Ok(false);
        }

        let full_path: String;
        if type_ == XnGineIndexType::NameRecord {
            let mut p = descriptor.name.clone();
            if p.trim().is_empty() {
                p = format!("{:06}.bin", i);
            }
            full_path = path_utils::normalize_path(&p);
        } else {
            full_path = format!("{:05}_{:06}.bin", descriptor.record_id, i);
        }

        let entry = ArchiveEntry {
            bytes_written: 0,
            index: i as i32,
            had_hash_translated: false,
            name_hash: 0,
            dir_hash: 0,
            extension: String::new(),
            full_path: full_path.clone(),
            full_path_original: full_path,
            compressed: descriptor.compressed != 0,
            offset: record_offset as u64,
            real_size: 0,
            size: descriptor.size as u32,
            kind: EntryKind::Xng {
                record_id: descriptor.record_id,
            },
            archive: archive.info.clone(),
        };

        parsed_entries.push(entry);
        record_offset += size;
    }

    if record_offset != footer_offset as u64 {
        return Ok(false);
    }

    archive.file_count = record_count as i32;
    archive.files.clear();
    archive.files.reserve(record_count as usize);
    archive.files.extend(parsed_entries);

    state.is_xn_gine_archive = true;
    state.xn_gine_has_compressed = archive.files.iter().any(|f| f.compressed);
    state.xn_gine_index_type = type_;
    state.header = BsaHeader::None;

    Ok(true)
}

/// Port of `BSA.IsSupportedVersion(filePath[, encoding])`.
pub fn is_supported_version(file_path: &Path) -> Result<bool> {
    is_supported_version_enc(file_path, crate::binary::TextEncoding::Utf7)
}

pub fn is_supported_version_enc(file_path: &Path, encoding: crate::binary::TextEncoding) -> Result<bool> {
    let mut br = BinaryReader::new(file_path, encoding)?;
    let type_ = br.read_u32()?;
    let version = br.read_i32()?;

    // Only Oblivion/Fallout BSAs need this version check, so if it's neither
    // always return true
    if type_ != BSA_HEADER_MAGIC {
        return Ok(true);
    }

    Ok(version == OB_HEADER_VERSION
        || version == F3_HEADER_VERSION
        || version == SSE_HEADER_VERSION)
}
