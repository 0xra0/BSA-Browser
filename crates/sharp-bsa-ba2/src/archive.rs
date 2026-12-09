//! Port of `Sharp.BSA.BA2/Archive.cs` plus the `BSA` / `BA2` Open dispatch.

use crate::archive_entry::{ArchiveEntry, ArchiveInfo};
use crate::ba2::{open_ba2, Ba2State, BA2Header};
use crate::binary::{BinaryReader, TextEncoding};
use crate::bsa::{open_bsa, BsaState};
use crate::enums::ArchiveTypes;
use crate::error::Result;
use std::path::Path;
use std::sync::Arc;
use std::time::SystemTime;

/// Which concrete archive was opened (`BSA` or `BA2` subclass state).
#[derive(Debug, Clone)]
pub enum ArchivePayload {
    Bsa(BsaState),
    Ba2(Ba2State),
}

/// Port of the abstract `Archive` class. `Clone` is derived so the GUI can
/// hand a copy to the compare view while the browser keeps its own (the C#
/// objects were passed by reference).
#[derive(Clone)]
pub struct Archive {
    /// `Archive.MatchLastWriteTime`
    pub match_last_write_time: bool,
    /// `Archive.RetrieveRealSize`
    pub retrieve_real_size: bool,
    /// `Archive.FileSize`
    pub file_size: u64,
    /// `Archive.LastWriteTime`
    pub last_write_time: SystemTime,
    /// `Archive.FileCount`
    pub file_count: i32,
    /// `Archive.HasNameTable` (computed property in C#, resolved at open time)
    pub has_name_table: bool,
    /// `Archive.VersionString` (computed property in C#, resolved at open time)
    pub version_string: String,
    /// `Archive.Files`
    pub files: Vec<ArchiveEntry>,
    /// Shared state the C# entries reached via their `Archive` back-reference.
    pub info: Arc<ArchiveInfo>,
    pub payload: ArchivePayload,
}

impl Archive {
    /// Port of `Archive(string filePath)` (default UTF7 encoding).
    pub fn open(path: &Path) -> Result<Self> {
        Self::open_with(path, TextEncoding::Utf7, false, false)
    }

    /// Port of `Archive(string filePath, Encoding encoding)`.
    pub fn open_with_encoding(path: &Path, encoding: TextEncoding) -> Result<Self> {
        Self::open_with(path, encoding, false, false)
    }

    /// Port of `Archive(string filePath, Encoding encoding, bool retrieveRealSize)`
    /// plus the `MatchLastWriteTime` assignment the GUI applies after
    /// construction (`{ MatchLastWriteTime = ... }`).
    pub fn open_with(
        path: &Path,
        encoding: TextEncoding,
        retrieve_real_size: bool,
        match_last_write_time: bool,
    ) -> Result<Self> {
        let meta = std::fs::metadata(path)?;
        let last_write_time = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        let file_size = meta.len();

        let mut archive = Self {
            match_last_write_time,
            retrieve_real_size,
            file_size,
            last_write_time,
            file_count: 0,
            has_name_table: false,
            version_string: "None".to_string(),
            files: Vec::new(),
            info: Arc::new(ArchiveInfo {
                full_path: path.to_path_buf(),
                last_write_time,
                archive_type: ArchiveTypes::BSA,
                contains_file_name_blobs: false,
                compressed: false,
                has_name_table: false,
                ba2_version: 0,
                ba2_compression_format: crate::ba2::CompressionFormat::Zip,
                match_last_write_time,
                encoding,
            }),
            payload: ArchivePayload::Bsa(BsaState::default()),
        };

        let mut reader = BinaryReader::new(path, encoding)?;

        if peek_magic(path)? == crate::ba2::BA2_MAGIC {
            let mut state = Ba2State::default();
            open_ba2(&mut archive, &mut reader, &mut state)?;
            let has_name_table = state.has_name_table();
            let version_string = state.version_string();
            archive.payload = ArchivePayload::Ba2(state);
            archive.has_name_table = has_name_table;
            archive.version_string = version_string;
        } else {
            let mut state = BsaState::default();
            open_bsa(&mut archive, &mut reader, &mut state)?;
            let has_name_table = state.has_name_table();
            let version_string = state.version_string();
            archive.payload = ArchivePayload::Bsa(state);
            archive.has_name_table = has_name_table;
            archive.version_string = version_string;
        }

        Ok(archive)
    }

    /// The concrete archive type from the payload state.
    pub fn payload_archive_type(&self) -> ArchiveTypes {
        match &self.payload {
            ArchivePayload::Bsa(s) => s.archive_type(),
            ArchivePayload::Ba2(s) => s
                .header
                .map(|h| h.archive_type())
                .unwrap_or(ArchiveTypes::BA2_GNRL),
        }
    }

    /// `Archive.FileName`
    pub fn file_name(&self) -> String {
        self.info.file_name()
    }

    /// `Archive.Close()` — readers are owned per call-site in Rust.
    pub fn close(&self) {}

    /// Update the shared `ArchiveInfo` before entries are created (the C#
    /// entries observe the live Archive object).
    pub(crate) fn set_info(&mut self, archive_type: ArchiveTypes, blobs: bool, compressed: bool) {
        let info = Arc::make_mut(&mut self.info);
        info.archive_type = archive_type;
        info.contains_file_name_blobs = blobs;
        info.compressed = compressed;
        info.has_name_table = self.has_name_table;
    }

    pub(crate) fn set_ba2_info(&mut self, header: &BA2Header) {
        let info = Arc::make_mut(&mut self.info);
        info.ba2_version = header.version;
        info.ba2_compression_format = header.compression_format;
        info.archive_type = header.archive_type();
    }
}

/// Reads the first 4 bytes of `path` without affecting any reader state.
fn peek_magic(path: &Path) -> Result<u32> {
    use std::io::Read;
    let mut f = std::fs::File::open(path)?;
    let mut buf = [0u8; 4];
    let n = f.read(&mut buf)?;
    if n < 4 {
        return Ok(0);
    }
    Ok(u32::from_le_bytes(buf))
}
