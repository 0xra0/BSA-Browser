//! Port of the `BA2` class state and `Open` method.

use super::{read_general_entry, read_gnf_entry, read_texture_entry, BA2Header};
use crate::archive::Archive;
use crate::binary::BinaryReader;
use crate::enums::ArchiveTypes;
use crate::error::{ArchiveError, Result};
use crate::utils::path_utils;

/// BA2-specific state (port of the `BA2` class members).
#[derive(Debug, Clone, Default)]
pub struct Ba2State {
    pub header: Option<BA2Header>,
}

impl Ba2State {
    /// Port of `BA2.HasNameTable` → `Header.NameTableOffset > 0`.
    pub fn has_name_table(&self) -> bool {
        self.header.map_or(false, |h| h.name_table_offset > 0)
    }

    /// Port of `BA2.VersionString` → `Header.Version.ToString()`.
    pub fn version_string(&self) -> String {
        self.header.map_or_else(|| "None".to_string(), |h| h.version.to_string())
    }
}

/// Port of `BA2.Open(filePath)`.
pub fn open_ba2(
    archive: &mut Archive,
    reader: &mut BinaryReader,
    state: &mut Ba2State,
) -> Result<()> {
    let header = BA2Header::read(reader)?;
    state.header = Some(header);

    // Set more detailed archive type, used for comparing
    archive.set_ba2_info(&header);

    // Computed properties in C# — resolve now so call sites see them.
    archive.file_count = header.num_files as i32;
    archive.has_name_table = header.name_table_offset > 0;
    archive.version_string = header.version.to_string();
    archive.files.reserve(header.num_files as usize);

    for i in 0..header.num_files {
        let entry = match header.type_ {
            super::BA2HeaderType::GNRL => read_general_entry(archive, reader)?,
            super::BA2HeaderType::DX10 => read_texture_entry(archive, reader)?,
            super::BA2HeaderType::GNMF => read_gnf_entry(archive, reader)?,
            super::BA2HeaderType::Unknown => {
                return Err(ArchiveError::UnknownBa2HeaderType("Unknown".to_string()));
            }
        };
        archive.files.push(entry);
        archive.files[i as usize].index = i as i32;
    }

    if archive.has_name_table {
        // Seek to name table
        reader.set_position(header.name_table_offset);

        // Assign full names to each file
        for i in 0..header.num_files as usize {
            // Port of the try/catch wrapper:
            // `throw new Exception("Error reading name table. Try different encoding.", ex)`
            let len = reader.read_i16()?;
            if len < 0 {
                return Err(ArchiveError::NameTableRead);
            }
            let full_path = match reader.read_chars(len as usize) {
                Ok(s) => s,
                Err(e) => {
                    return Err(ArchiveError::Io(std::io::Error::new(
                        e.kind(),
                        format!("Error reading name table. Try different encoding. ({})", e),
                    )));
                }
            };

            archive.files[i].full_path = path_utils::normalize_path(&full_path);
            archive.files[i].full_path_original = archive.files[i].full_path.clone();
        }
    }

    Ok(())
}

/// Type conversion helper kept for parity with `BA2.ConvertType` errors.
#[allow(dead_code)]
pub fn convert_type(type_: &str) -> Result<ArchiveTypes> {
    ArchiveTypes::from_ba2_header_type(type_).ok_or_else(|| {
        ArchiveError::UnableToConvertType(type_.to_string())
    })
}
