//! Port of `BSA Browser/Tools/CompareForm.cs` — the archive comparison
//! engine: `CompareItem`/`CompareType`, the background compare task
//! (`CompareAsync` + `CompareStreams`), filtering, and the same-archive mode.
//! The egui view lives in `main.rs`.

use sharp_bsa_ba2::{Archive, ArchiveEntry, BinaryReader};
use crate::search;
use crate::sorting::natural_compare;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Port of `CompareType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompareType {
    Removed = 1,
    Added = 2,
    Changed = 3,
    Identical = 4,
}

/// Port of `CompareItem`.
#[derive(Debug, Clone)]
pub struct CompareItem {
    pub full_path: String,
    pub type_: CompareType,
}

/// Port of `CompareForm.FormatType`.
pub fn format_type(type_: sharp_bsa_ba2::ArchiveTypes) -> &'static str {
    use sharp_bsa_ba2::ArchiveTypes::*;
    match type_ {
        BA2_DX10 => "BA2 Texture",
        BA2_GNMF => "BA2 Texture (GNF)",
        BA2_GNRL => "BA2 General",
        BSA => "BSA",
        BSA_XN => "BSA XnGine",
        BSA_MW => "BSA Morrowind",
        BSA_SE => "BSA Special Edition",
        DAT_F2 => "DAT Fallout 2",
    }
}

/// Progress/completion events from the background compare (mirrors the
/// `IProgress<int>` + Task result in `CompareAsync`).
pub enum CompareEvent {
    Progress(u32),
    Completed(Vec<CompareItem>),
    Cancelled,
}

/// Port of `CompareForm.CompareAsync` — runs on a background thread.
///
/// Deviation note: the C# `ToDictionary` throws on duplicate lower-cased
/// paths; the port keeps the last duplicate instead of crashing.
pub fn start_compare(
    arch_a: &Archive,
    arch_b: &Archive,
    cancel: Arc<AtomicBool>,
) -> std::sync::mpsc::Receiver<CompareEvent> {
    let path_a = arch_a.info.full_path.clone();
    let path_b = arch_b.info.full_path.clone();
    let entries_a = arch_a.files.clone();
    let entries_b = arch_b.files.clone();

    let (tx, rx) = std::sync::mpsc::channel::<CompareEvent>();

    std::thread::spawn(move || {
        // archAFileList / archBFileList: FullPath.ToLower() → entry
        let mut list_a: HashMap<String, &ArchiveEntry> = HashMap::new();
        for e in &entries_a {
            list_a.insert(e.full_path.to_lowercase(), e);
        }
        let mut list_b: HashMap<String, &ArchiveEntry> = HashMap::new();
        for e in &entries_b {
            list_b.insert(e.full_path.to_lowercase(), e);
        }

        // Merge file list, ignore duplicates
        let mut merged: Vec<String> = list_a.keys().cloned().collect();
        for k in list_b.keys() {
            if !list_a.contains_key(k) {
                merged.push(k.clone());
            }
        }

        // One reader per archive (mirrors epA/epB SharedExtractParams readers).
        let mut reader_a = BinaryReader::new(&path_a, sharp_bsa_ba2::TextEncoding::Utf7).ok();
        let mut reader_b = BinaryReader::new(&path_b, sharp_bsa_ba2::TextEncoding::Utf7).ok();

        let mut files: Vec<CompareItem> = Vec::new();
        let mut count = 0usize;
        let mut prev_percentage: i64 = 0;

        for file in &merged {
            if cancel.load(Ordering::Relaxed) {
                let _ = tx.send(CompareEvent::Cancelled);
                return;
            }

            let in_a = list_a.contains_key(file);
            let in_b = list_b.contains_key(file);

            if in_a && !in_b {
                // File appears in left archive only
                files.push(CompareItem {
                    full_path: list_a[file].full_path.clone(),
                    type_: CompareType::Removed,
                });
            } else if !in_a && in_b {
                // File appears in right archive only
                files.push(CompareItem {
                    full_path: list_b[file].full_path.clone(),
                    type_: CompareType::Added,
                });
            } else {
                let entry_a = list_a[file];
                let entry_b = list_b[file];

                let (reader_a, reader_b) = match (&mut reader_a, &mut reader_b) {
                    (Some(a), Some(b)) => (a, b),
                    _ => {
                        files.push(CompareItem {
                            full_path: entry_a.full_path.clone(),
                            type_: CompareType::Changed,
                        });
                        count += 1;
                        continue;
                    }
                };

                // epA/epB readers were positioned at Offset before the size
                // checks (GetSizeInArchive may move the position further, as
                // in C#).
                reader_a.set_position(entry_a.offset());
                reader_b.set_position(entry_b.offset());

                let size_a = entry_a.get_size_in_archive(reader_a).unwrap_or(u64::MAX);
                let size_b = entry_b.get_size_in_archive(reader_b).unwrap_or(u64::MAX);

                let identical = size_a == size_b
                    && compare_streams(reader_a, reader_b, size_a).unwrap_or(false);

                files.push(CompareItem {
                    full_path: entry_a.full_path.clone(),
                    type_: if identical {
                        CompareType::Identical
                    } else {
                        CompareType::Changed
                    },
                });
            }

            count += 1;
            let new_percentage =
                (count as f64 / merged.len().max(1) as f64 * 100.0).round() as i64;
            if new_percentage != prev_percentage {
                prev_percentage = new_percentage;
                let _ = tx.send(CompareEvent::Progress(new_percentage as u32));
            }
        }

        // this.Files.Sort: by CompareType ordinal, then NaturalStringComparer
        files.sort_by(|x, y| {
            let cmp = (x.type_ as i32).cmp(&(y.type_ as i32));
            if cmp != std::cmp::Ordering::Equal {
                return cmp;
            }
            natural_compare(&x.full_path, &y.full_path)
        });

        let _ = tx.send(CompareEvent::Completed(files));
    });

    rx
}

/// Port of `CompareForm.CompareStreams` (buffer of 10240, compares `length`
/// bytes from both readers' current positions).
pub fn compare_streams(
    a: &mut BinaryReader,
    b: &mut BinaryReader,
    length: u64,
) -> sharp_bsa_ba2::Result<bool> {
    let mut buffer: usize = 1024 * 10;
    let mut read: u64 = 0;

    loop {
        // Check if read will be more than length
        if read + buffer as u64 > length {
            // Reduce buffer by the difference
            let reduce = (read + buffer as u64) - length;
            buffer -= reduce as usize;
        }

        let one = a.read_bytes_short(buffer)?;
        let two = b.read_bytes_short(buffer)?;

        read += one.len() as u64;

        let mut index = 0usize;
        while index < one.len() && index < two.len() {
            if one[index] != two[index] {
                return Ok(false);
            }
            index += 1;
        }
        if read == length {
            break; // Max length reached
        }
    }
    Ok(true)
}

/// Port of `CompareForm.CompareSameArchive` — every file identical, sorted by
/// path only.
pub fn compare_same_archive(archive: &Archive) -> Vec<CompareItem> {
    let mut files: Vec<CompareItem> = archive
        .files
        .iter()
        .map(|f| CompareItem {
            full_path: f.full_path.clone(),
            type_: CompareType::Identical,
        })
        .collect();

    files.sort_by(|x, y| natural_compare(&x.full_path, &y.full_path));
    files
}

/// Port of `CompareForm.GetFilteredTypes`.
pub fn get_filtered_types(unique: bool, changed: bool, identical: bool) -> Vec<CompareType> {
    let mut types = Vec::new();
    if unique {
        types.push(CompareType::Added);
        types.push(CompareType::Removed);
    }
    if changed {
        types.push(CompareType::Changed);
    }
    if identical {
        types.push(CompareType::Identical);
    }
    types
}

/// Port of `CompareForm.Filter(subFolder)` — returns indices into `files`.
pub fn filter_files(
    files: &[CompareItem],
    sub_folder: &str,
    types: &[CompareType],
    search: &str,
    use_regex: bool,
    search_error: &mut bool,
) -> Vec<usize> {
    *search_error = false;

    let mut regex = None;
    let mut pattern = None;

    if use_regex && !search.is_empty() {
        match regex::RegexBuilder::new(search).dot_matches_new_line(true).build() {
            Ok(re) => regex = Some(re),
            Err(_) => {
                // Set text color to red to indicate an error with the pattern
                *search_error = true;
                return Vec::new();
            }
        }
    } else if !use_regex && !search.is_empty() {
        // Escape special characters, then unescape wildcard characters again
        let escaped = search::WildcardPattern::escape(search).replace("`*", "*");
        pattern = Some(search::WildcardPattern::new(
            &format!("*{}*", escaped),
            search::WildcardOptions::COMPILED | search::WildcardOptions::IGNORE_CASE,
        ));
    }

    let mut filtered = Vec::new();
    for (i, file) in files.iter().enumerate() {
        // Filter by selected folder, if any
        if !sub_folder.is_empty()
            && !file
                .full_path
                .to_lowercase()
                .starts_with(&sub_folder.to_lowercase())
        {
            continue;
        }

        // Filter by type
        if !types.contains(&file.type_) {
            continue;
        }

        // Filter by search
        if !search.is_empty() {
            let matched = if use_regex {
                regex.as_ref().map_or(false, |re| re.is_match(&file.full_path))
            } else {
                pattern.as_ref().map_or(false, |p| p.is_match(&file.full_path))
            };
            if !matched {
                continue;
            }
        }

        filtered.push(i);
    }
    filtered
}

/// Port of `CompareForm.BuildFolderTreeView` — distinct folder paths from
/// compare items (used to build the compare directory tree).
pub fn folders_from_items(items: &[CompareItem]) -> Vec<String> {
    let mut folders: Vec<String> = items
        .iter()
        .map(|i| {
            sharp_bsa_ba2::utils::path_utils::directory_name(&i.full_path).unwrap_or_default()
        })
        .filter(|f| !f.is_empty())
        .collect();
    folders.sort_by(|a, b| natural_compare(a, b));
    folders.dedup();
    folders
}
