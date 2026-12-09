//! Port of `Classes/Common.cs` — archive opening, formatting helpers and
//! GNF extension replacement. (GUI-specific message dialogs port with the
//! dialogs milestone.)

use crate::settings::Settings;
use sharp_bsa_ba2::{Archive, ArchiveEntry, ArchiveTypes, EntryKind};

/// Port of `Common.FormatBytes` — identical to the library's
/// `ArchiveEntry::display_size_formatted` logic.
pub fn format_bytes(bytes: i64) -> String {
    sharp_bsa_ba2::archive_entry::format_bytes(bytes)
}

/// Port of `Common.FormatTimeRemaining` (`time` in milliseconds).
pub fn format_time_remaining(time_ms: i64) -> String {
    let total_seconds = time_ms / 1000;
    let hours = (total_seconds / 3600) as i64;
    let minutes = ((total_seconds % 3600) / 60) as i64;
    let seconds = (total_seconds % 60) as i64;

    let mut ss: Vec<String> = Vec::new();
    if hours > 0 {
        ss.push(if hours == 1 {
            "1 hour".to_string()
        } else {
            format!("{} hours", hours)
        });
    }
    if minutes > 0 {
        ss.push(if minutes == 1 {
            "1 minute".to_string()
        } else {
            format!("{} minutes", minutes)
        });
    }
    if seconds > 0 {
        ss.push(if seconds == 1 {
            "1 second".to_string()
        } else {
            format!("{} seconds", seconds)
        });
    }

    match ss.len() {
        0 => String::new(),
        1 => format!("About {} remaining", ss[0]),
        2 => format!("About {} and {} remaining", ss[0], ss[1]),
        3 => format!("About {}, {} and {} remaining", ss[0], ss[1], ss[2]),
        _ => String::new(),
    }
}

/// Result of `Common.OpenArchive` — `None` mirrors the C# `null` returns
/// (unsupported version declined, or open error already reported).
pub enum OpenArchiveResult {
    Ok(Archive),
    /// The archive has an unsupported version; the caller must confirm.
    UnsupportedVersion,
    /// Open failed; `message` mirrors the C# ShowMessage text.
    Error(String),
}

/// Port of `Common.OpenArchive(file, owner)`.
pub fn open_archive(file: &std::path::Path, settings: &Settings) -> OpenArchiveResult {
    let extension = sharp_bsa_ba2::utils::path_utils::extension(
        &file.to_string_lossy(),
    )
    .to_lowercase();
    let encoding = settings.encoding();

    match extension.as_str() {
        ".bsa" | ".dat" => {
            if sharp_bsa_ba2::bsa::is_supported_version_enc(file, encoding).unwrap_or(false) == false
            {
                return OpenArchiveResult::UnsupportedVersion;
            }
            match Archive::open_with(
                file,
                encoding,
                settings.retrieve_real_size,
                settings.match_last_write_time,
            ) {
                Ok(archive) => OpenArchiveResult::Ok(archive),
                Err(e) => OpenArchiveResult::Error(format!(
                    "Error opening archive. Try changing Encoding in Options.\n\n{}",
                    e
                )),
            }
        }
        ".snd" | ".sav" => match Archive::open_with(
            file,
            encoding,
            settings.retrieve_real_size,
            settings.match_last_write_time,
        ) {
            Ok(archive) => OpenArchiveResult::Ok(archive),
            Err(e) => OpenArchiveResult::Error(format!(
                "Error opening archive. Try changing Encoding in Options.\n\n{}",
                e
            )),
        },
        ".ba2" => match Archive::open_with(
            file,
            encoding,
            settings.retrieve_real_size,
            settings.match_last_write_time,
        ) {
            Ok(mut archive) => {
                if archive.payload_archive_type() == ArchiveTypes::BA2_GNMF {
                    replace_gnf_extensions(&mut archive.files, settings.replace_gnf_ext);
                }
                OpenArchiveResult::Ok(archive)
            }
            Err(e) => OpenArchiveResult::Error(format!(
                "Error opening archive. Try changing Encoding in Options.\n\n{}",
                e
            )),
        },
        other => OpenArchiveResult::Error(format!(
            "Error opening archive. Try changing Encoding in Options.\n\nUnrecognized archive file type ({}).",
            other
        )),
    }
}

/// Port of `Common.ReplaceGNFExtensions`.
pub fn replace_gnf_extensions(files: &mut [ArchiveEntry], replace_with_gnf: bool) {
    for entry in files.iter_mut() {
        let is_gnf = matches!(entry.kind, EntryKind::Ba2Gnf { .. });
        if !is_gnf {
            continue;
        }
        if replace_with_gnf
            && sharp_bsa_ba2::utils::path_utils::extension(&entry.full_path).to_lowercase() == ".dds"
        {
            let dir = sharp_bsa_ba2::utils::path_utils::directory_name(&entry.full_path)
                .unwrap_or_default();
            let stem = sharp_bsa_ba2::utils::path_utils::file_name_without_extension(&entry.full_path);
            let mut full_path = sharp_bsa_ba2::utils::path_utils::path_combine(&dir, stem);
            let org_ext = sharp_bsa_ba2::utils::path_utils::extension(&entry.full_path_original);
            let new_ext = ".gnf";
            // for (int i = 0; i < newExt.Length; i++)
            //     entry.FullPath += char.IsUpper(orgExt[i]) ? char.ToUpper(newExt[i]) : newExt[i];
            for (i, c) in new_ext.chars().enumerate() {
                let org_char = org_ext.chars().nth(i).unwrap_or('\0');
                if org_char.is_uppercase() {
                    full_path.push(c.to_ascii_uppercase());
                } else {
                    full_path.push(c);
                }
            }
            entry.set_full_path(full_path);
        } else {
            entry.set_full_path(entry.full_path_original.clone());
        }
    }
}

/// Port of `Program.CreateTempDirectory()`.
pub fn create_temp_directory() -> std::io::Result<String> {
    let temp_path = std::env::temp_dir().join("bsa_browser");
    for i in 0..32000 {
        let tmp = temp_path.join(i.to_string());
        if !tmp.exists() {
            std::fs::create_dir_all(&tmp)?;
            return Ok(format!(
                "{}{}",
                tmp.display(),
                std::path::MAIN_SEPARATOR
            ));
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::Other,
        "Could not create temp folder: directory is full",
    ))
}

/// Port of `Program.Simulate` (compile-time off in the shipped GUI).
pub const SIMULATE: bool = false;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_remaining_formatting() {
        assert_eq!(format_time_remaining(0), "");
        assert_eq!(format_time_remaining(5_000), "About 5 seconds remaining");
        assert_eq!(
            format_time_remaining(65_000),
            "About 1 minute and 5 seconds remaining"
        );
        assert_eq!(
            format_time_remaining(3_661_000),
            "About 1 hour, 1 minute and 1 second remaining"
        );
    }

    #[test]
    fn gnf_extension_replace() {
        let mut entry = ArchiveEntry {
            bytes_written: 0,
            index: 0,
            had_hash_translated: false,
            name_hash: 0,
            dir_hash: 0,
            extension: String::new(),
            full_path: "textures/test.dds".to_string(),
            full_path_original: "textures/test.DDS".to_string(),
            compressed: false,
            offset: 0,
            real_size: 0,
            size: 0,
            kind: EntryKind::Ba2Gnf {
                num_chunks: 1,
                format: 0,
                num_format: 0,
                height: 0,
                width: 0,
                gnf_header: vec![0; 32],
                chunk_hdr_len: 0,
                unk2: 0,
                align: 0,
                chunks: Vec::new(),
            },
            archive: std::sync::Arc::new(sharp_bsa_ba2::ArchiveInfo {
                full_path: "x.ba2".into(),
                last_write_time: std::time::SystemTime::UNIX_EPOCH,
                archive_type: ArchiveTypes::BA2_GNMF,
                contains_file_name_blobs: false,
                compressed: false,
                has_name_table: true,
                ba2_version: 0,
                ba2_compression_format: sharp_bsa_ba2::CompressionFormat::Zip,
                match_last_write_time: false,
                encoding: sharp_bsa_ba2::TextEncoding::Utf7,
            }),
        };

        replace_gnf_extensions(std::slice::from_mut(&mut entry), true);
        // original ext ".DDS" starts uppercase → ".GNF". The C# uses
        // Path.Combine, which inserts the platform separator — mirrored
        // via MAIN_SEPARATOR (on Windows the original yields
        // "textures\test.GNF" too).
        let sep = std::path::MAIN_SEPARATOR;
        assert_eq!(entry.full_path, format!("textures{sep}test.GNF"));

        replace_gnf_extensions(std::slice::from_mut(&mut entry), false);
        assert_eq!(entry.full_path, "textures/test.DDS");
    }
}

/// Port of `Common.PreviewTexture` — decides how a file entry is previewed.
pub enum PreviewAction {
    /// Built-in image viewer (`DDSViewer.Show`).
    Image { file_name: String, data: Vec<u8> },
    /// Built-in text viewer (`TextViewer`).
    Text(sharp_bsa_ba2::ArchiveEntry),
    /// Extract to a temp folder and open with the system shell (default case).
    External { file_name: String, data: Vec<u8> },
    /// ShowMessage text.
    Message(String),
}

pub fn preview_texture(entry: &sharp_bsa_ba2::ArchiveEntry, settings: &Settings) -> PreviewAction {
    let file_name = entry.file_name();
    let extension = entry.lower_path();
    let extension = sharp_bsa_ba2::utils::path_utils::extension(&extension);

    match extension {
        ".dds" | ".bmp" | ".png" | ".jpg" => {
            // (entry as BA2TextureEntry)?.IsFormatSupported() == false
            if entry.kind_is_ba2_texture() && !entry.is_format_supported() {
                return PreviewAction::Message("Unsupported DDS texture.".to_string());
            }
            if !settings.built_in_previewing.iter().any(|e| e == extension) {
                return external_action(entry, file_name);
            }
            // GNF entries keep their original name in the title when
            // ReplaceGNFExt is on (the C# renames to ".gnf" for the title).
            let mut file_name = file_name;
            if entry.kind_is_ba2_gnf() && settings.replace_gnf_ext {
                file_name = format!(
                    "{}.gnf",
                    sharp_bsa_ba2::utils::path_utils::file_name_without_extension(&file_name)
                );
            }
            match entry.get_data_stream_owned() {
                Ok(data) => PreviewAction::Image { file_name, data },
                // Debug.WriteLine(ex); goto default → open externally
                Err(_) => external_action(entry, file_name),
            }
        }
        ".txt" | ".bat" | ".xml" | ".lst" | ".psc" | ".json" => {
            if !settings.built_in_previewing.iter().any(|e| e == extension) {
                if extension == ".bat" {
                    return PreviewAction::Message(
                        "Can only preview batch scripts with built-in viewer (enable in Options)."
                            .to_string(),
                    );
                }
                return external_action(entry, file_name);
            }
            PreviewAction::Text(entry.clone())
        }
        _ => external_action(entry, file_name),
    }
}

fn external_action(entry: &sharp_bsa_ba2::ArchiveEntry, file_name: String) -> PreviewAction {
    match entry.get_data_stream_owned() {
        Ok(data) => PreviewAction::External { file_name, data },
        Err(e) => PreviewAction::Message(format!("Error: {}", e)),
    }
}
