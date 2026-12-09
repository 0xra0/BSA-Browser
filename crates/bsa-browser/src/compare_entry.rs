//! Port of `BSA Browser/Tools/CompareEntryWindow.cs` — the per-entry
//! side-by-side detail comparison: `CompareProperty`, the batched diff
//! engine (`DoCompare`/`Diff`) and `CompareProperties`. The C# showed an OS
//! window; this port keeps the state here and draws an egui floating window
//! in `main.rs` (same deviation as the preview panes).

use sharp_bsa_ba2::{ArchiveEntry, EntryKind};

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;

/// `CompareEntryWindow.BufferSize`.
pub const BUFFER_SIZE: usize = 4096 * 10;

/// Port of `CompareProperty` (the four constructor overloads become
/// constructors with explicit value formatting: `bool.TrueString` → "True").
#[derive(Debug, Clone)]
pub struct CompareProperty {
    pub name: String,
    pub left: String,
    pub right: String,
    pub custom_group: String,
}

impl CompareProperty {
    fn new(name: &str, custom_group: &str) -> Self {
        Self {
            name: name.to_string(),
            left: String::new(),
            right: String::new(),
            custom_group: custom_group.to_string(),
        }
    }

    /// `CompareProperty(string name, string left, string right, string customGroup = "")`
    pub fn str(name: &str, left: impl Into<String>, right: impl Into<String>) -> Self {
        let mut p = Self::new(name, "");
        p.left = left.into();
        p.right = right.into();
        p
    }

    /// `CompareProperty(string name, uint left, uint right, string customGroup = "")`
    pub fn u32(name: &str, left: u32, right: u32, custom_group: &str) -> Self {
        let mut p = Self::new(name, custom_group);
        p.left = left.to_string();
        p.right = right.to_string();
        p
    }

    /// `CompareProperty(string name, bool left, bool right, string customGroup = "")`
    pub fn boolean(name: &str, left: bool, right: bool, custom_group: &str) -> Self {
        let mut p = Self::new(name, custom_group);
        p.left = if left { "True" } else { "False" }.to_string();
        p.right = if right { "True" } else { "False" }.to_string();
        p
    }

    /// `CompareProperty(string name, uint left, uint right, Type enumType, string customGroup = "")`
    /// — `Enum.GetName` returns null for undefined values, rendered empty.
    pub fn enum_u32(
        name: &str,
        left: u32,
        right: u32,
        lookup: fn(u32) -> Option<&'static str>,
        custom_group: &str,
    ) -> Self {
        let mut p = Self::new(name, custom_group);
        p.left = lookup(left).unwrap_or("").to_string();
        p.right = lookup(right).unwrap_or("").to_string();
        p
    }
}

/// `string.Format("{0:n0} bytes", size)` — thousands-separated group format.
pub fn format_n0(value: u32) -> String {
    let digits = value.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Port of `ArchiveEntryCompare`.
#[derive(Debug, Clone)]
pub struct ArchiveEntryCompare {
    pub diff: bool,
    pub entry: ArchiveEntry,
    pub compared_properties: Vec<CompareProperty>,
}

/// Kind discriminant for the C# `a.GetType() == b.GetType()` check.
fn kind_tag(entry: &ArchiveEntry) -> u8 {
    match entry.kind {
        EntryKind::Bsa { .. } => 0,
        EntryKind::Xng { .. } => 1,
        EntryKind::Ba2General { .. } => 2,
        EntryKind::Ba2Texture { .. } => 3,
        EntryKind::Ba2Gnf { .. } => 4,
    }
}

/// Port of `CompareEntryWindow.CompareProperties`.
pub fn compare_properties(a: &ArchiveEntry, b: &ArchiveEntry) -> Vec<CompareProperty> {
    let mut compare_properties = Vec::new();

    compare_properties.push(CompareProperty::str(
        "File Size",
        format!("{} bytes", format_n0(a.size)),
        format!("{} bytes", format_n0(b.size)),
    ));

    // These properties only get compared if they're same type, since some
    // properties only appear on those types.
    if kind_tag(a) == kind_tag(b) {
        match (&a.kind, &b.kind) {
            (
                EntryKind::Ba2Texture {
                    format: a_format,
                    width: a_width,
                    height: a_height,
                    num_chunks: a_chunks,
                    num_mips: a_mips,
                    is_cubemap: a_cubemap,
                    ..
                },
                EntryKind::Ba2Texture {
                    format: b_format,
                    width: b_width,
                    height: b_height,
                    num_chunks: b_chunks,
                    num_mips: b_mips,
                    is_cubemap: b_cubemap,
                    ..
                },
            ) => {
                compare_properties.push(CompareProperty::enum_u32(
                    "DXIGI_FORMAT",
                    *a_format as u32,
                    *b_format as u32,
                    dxgi_format_full_name,
                    "Texture",
                ));
                compare_properties.push(CompareProperty::u32(
                    "Format",
                    *a_format as u32,
                    *b_format as u32,
                    "Texture",
                ));
                compare_properties.push(CompareProperty::u32(
                    "Width",
                    *a_width as u32,
                    *b_width as u32,
                    "Texture",
                ));
                compare_properties.push(CompareProperty::u32(
                    "Height",
                    *a_height as u32,
                    *b_height as u32,
                    "Texture",
                ));
                compare_properties.push(CompareProperty::u32(
                    "Chunks",
                    *a_chunks as u32,
                    *b_chunks as u32,
                    "Texture",
                ));
                compare_properties.push(CompareProperty::u32(
                    "Mipmap Levels",
                    *a_mips as u32,
                    *b_mips as u32,
                    "Texture",
                ));
                compare_properties.push(CompareProperty::boolean(
                    "Cubemap",
                    *a_cubemap == 1,
                    *b_cubemap == 1,
                    "Texture",
                ));
            }
            (
                EntryKind::Ba2Gnf {
                    format: a_format,
                    num_format: a_num_format,
                    width: a_width,
                    height: a_height,
                    num_chunks: a_chunks,
                    ..
                },
                EntryKind::Ba2Gnf {
                    format: b_format,
                    num_format: b_num_format,
                    width: b_width,
                    height: b_height,
                    num_chunks: b_chunks,
                    ..
                },
            ) => {
                compare_properties.push(CompareProperty::enum_u32(
                    "DXGI_FORMAT",
                    *a_format,
                    *b_format,
                    dxgi_format_full_name,
                    "Texture",
                ));
                compare_properties.push(CompareProperty::u32(
                    "Format", *a_format, *b_format, "Texture",
                ));
                compare_properties.push(CompareProperty::u32(
                    "numFormat",
                    *a_num_format,
                    *b_num_format,
                    "Texture",
                ));
                compare_properties.push(CompareProperty::u32(
                    "Width", *a_width, *b_width, "Texture",
                ));
                compare_properties.push(CompareProperty::u32(
                    "Height", *a_height, *b_height, "Texture",
                ));
                compare_properties.push(CompareProperty::u32(
                    "Chunks", *a_chunks, *b_chunks, "Texture",
                ));
            }
            _ => {}
        }
    }

    compare_properties
}

/// Port of `CompareEntryWindow.Diff` — synchronous.
///
/// Deviation: the C# checks reference equality (`this.Entry == entry`); the
/// port compares path + archive (both entries are clones of archive rows).
/// Returns `Err` where the C# task would fault: the entry data can't be read,
/// or the compare data is longer than the source buffer (C#
/// `IndexOutOfRangeException`).
// The C# compare task returns void and simply faults; the port keeps
    // Result<_, ()> to preserve the no-error-text behavior.
    #[allow(clippy::result_unit_err)]
    pub fn diff(
        source: &ArchiveEntry,
    source_buffer: &[u8],
    entry: &ArchiveEntry,
) -> Result<ArchiveEntryCompare, ()> {
    let properties = compare_properties(source, entry);

    // if (this.Entry == entry) → identical without reading data
    if source.full_path_original == entry.full_path_original
        && Arc::ptr_eq(&source.archive, &entry.archive)
    {
        return Ok(ArchiveEntryCompare {
            diff: false,
            entry: entry.clone(),
            compared_properties: properties,
        });
    }

    let compare_data = entry.get_data_stream_owned().map_err(|_| ())?;

    let mut diff = false;
    let mut chunk = 0usize;
    while chunk * BUFFER_SIZE < compare_data.len() {
        let start = chunk * BUFFER_SIZE;
        let end = (start + BUFFER_SIZE).min(compare_data.len());
        for (i, &byte) in compare_data[start..end].iter().enumerate() {
            let source_index = i + BUFFER_SIZE * chunk;
            if source_index >= source_buffer.len() {
                // C# faults the task with IndexOutOfRangeException
                return Err(());
            }
            if source_buffer[source_index] != byte {
                diff = true;
                break;
            }
        }
        if diff {
            break; // break again if diff
        }
        chunk += 1;
    }

    Ok(ArchiveEntryCompare {
        diff,
        entry: entry.clone(),
        compared_properties: properties,
    })
}

/// Status of a row in the entries list (`lvEntries`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompareEntryStatus {
    Pending,
    Same,
    Diff,
    Error,
}

/// One row of the entries list: the entry plus its status subitem.
#[derive(Debug, Clone)]
pub struct CompareEntryRow {
    pub entry: ArchiveEntry,
    pub status: CompareEntryStatus,
}

/// Events from the background diff worker.
pub enum CompareEntryEvent {
    Result {
        index: usize,
        diff: bool,
        properties: Vec<CompareProperty>,
    },
    Error {
        index: usize,
    },
    /// All batches finished (worker sends this last).
    Done,
}

/// Port of `CompareEntryWindow.DoCompare` — batches of 5 concurrent diffs,
/// 100 ms delay between batches, results reported as they finish.
///
/// If the source data can't be read the C# `DoCompare` faults before any
/// task runs and rows keep their "-" status; the port does the same by not
/// sending any events.
pub fn start_compare(
    source: ArchiveEntry,
    entries: Vec<ArchiveEntry>,
) -> Receiver<CompareEntryEvent> {
    let (tx, rx) = std::sync::mpsc::channel::<CompareEntryEvent>();

    std::thread::spawn(move || {
        let source_buffer: Arc<Vec<u8>> = match source.get_data_stream_owned() {
            Ok(data) => Arc::new(data),
            Err(_) => return,
        };

        let mut batch_start = 0usize;
        while batch_start < entries.len() {
            let batch_end = (batch_start + 5).min(entries.len());
            let mut handles = Vec::with_capacity(batch_end - batch_start);
            for (i, entry) in entries[batch_start..batch_end].iter().enumerate() {
                let tx: Sender<CompareEntryEvent> = tx.clone();
                let source = source.clone();
                let source_buffer = Arc::clone(&source_buffer);
                let entry = entry.clone();
                let index = batch_start + i;
                handles.push(std::thread::spawn(move || {
                    match diff(&source, &source_buffer, &entry) {
                        Ok(result) => {
                            let _ = tx.send(CompareEntryEvent::Result {
                                index,
                                diff: result.diff,
                                properties: result.compared_properties,
                            });
                        }
                        Err(()) => {
                            let _ = tx.send(CompareEntryEvent::Error { index });
                        }
                    }
                }));
            }
            for handle in handles {
                let _ = handle.join();
            }
            batch_start = batch_end;
            if batch_start < entries.len() {
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        let _ = tx.send(CompareEntryEvent::Done);
    });

    rx
}

/// State of the compare-entry window (the C# `CompareEntryWindow` form).
pub struct CompareEntryWindow {
    /// `Entry` — the source entry to compare against.
    pub source: Option<ArchiveEntry>,
    /// `lvEntries` rows (entry + status subitem).
    pub rows: Vec<CompareEntryRow>,
    /// `item.Tag` — finished property lists by row index.
    pub properties: HashMap<usize, Vec<CompareProperty>>,
    /// `lvEntries.SelectedIndices[0]`.
    pub selected_row: Option<usize>,
    rx: Option<Receiver<CompareEntryEvent>>,
}

impl Default for CompareEntryWindow {
    fn default() -> Self {
        Self::new()
    }
}

impl CompareEntryWindow {
    pub fn new() -> Self {
        Self {
            source: None,
            rows: Vec::new(),
            properties: HashMap::new(),
            selected_row: None,
            rx: None,
        }
    }

    /// Port of `SetSource` — `label1.Text = Entry.FullPath`.
    pub fn set_source(&mut self, entry: ArchiveEntry) {
        self.source = Some(entry);
    }

    /// Port of `SetEntries` — fills the rows and starts `DoCompare`.
    pub fn set_entries(&mut self, entries: Vec<ArchiveEntry>) {
        self.rows = entries
            .into_iter()
            .map(|entry| CompareEntryRow {
                entry,
                status: CompareEntryStatus::Pending,
            })
            .collect();
        self.properties.clear();
        self.selected_row = None;

        if let Some(source) = self.source.clone() {
            let entries: Vec<ArchiveEntry> =
                self.rows.iter().map(|r| r.entry.clone()).collect();
            self.rx = Some(start_compare(source, entries));
        }
    }

    /// True while the background compare is still running.
    pub fn is_running(&self) -> bool {
        self.rx.is_some()
    }

    /// Drains finished diff results (called each frame while the window is
    /// open; caller repaints while `is_running()`).
    pub fn poll(&mut self) -> bool {
        let mut got = false;
        let mut done = false;
        if let Some(rx) = &self.rx {
            while let Ok(event) = rx.try_recv() {
                got = true;
                match event {
                    CompareEntryEvent::Result {
                        index,
                        diff,
                        properties,
                    } => {
                        if let Some(row) = self.rows.get_mut(index) {
                            row.status = if diff {
                                CompareEntryStatus::Diff
                            } else {
                                CompareEntryStatus::Same
                            };
                        }
                        self.properties.insert(index, properties);
                    }
                    CompareEntryEvent::Error { index } => {
                        if let Some(row) = self.rows.get_mut(index) {
                            row.status = CompareEntryStatus::Error;
                        }
                    }
                    CompareEntryEvent::Done => {
                        done = true;
                    }
                }
            }
        }
        if done {
            self.rx = None;
        }
        got
    }
}

/// Port of `DXGI_FORMAT_FULL` (`Sharp.BSA.BA2/BA2Util/DDS.cs`) name lookup —
/// `Enum.GetName(typeof(DXGI_FORMAT_FULL), value)`; `None` for undefined
/// values (116-129 have no name in the C# enum either).
pub fn dxgi_format_full_name(value: u32) -> Option<&'static str> {
    Some(match value {
        0 => "UNKNOWN",
        1 => "R32G32B32A32_TYPELESS",
        2 => "R32G32B32A32_FLOAT",
        3 => "R32G32B32A32_UINT",
        4 => "R32G32B32A32_SINT",
        5 => "R32G32B32_TYPELESS",
        6 => "R32G32B32_FLOAT",
        7 => "R32G32B32_UINT",
        8 => "R32G32B32_SINT",
        9 => "R16G16B16A16_TYPELESS",
        10 => "R16G16B16A16_FLOAT",
        11 => "R16G16B16A16_UNORM",
        12 => "R16G16B16A16_UINT",
        13 => "R16G16B16A16_SNORM",
        14 => "R16G16B16A16_SINT",
        15 => "R32G32_TYPELESS",
        16 => "R32G32_FLOAT",
        17 => "R32G32_UINT",
        18 => "R32G32_SINT",
        19 => "R32G8X24_TYPELESS",
        20 => "D32_FLOAT_S8X24_UINT",
        21 => "R32_FLOAT_X8X24_TYPELESS",
        22 => "X32_TYPELESS_G8X24_UINT",
        23 => "R10G10B10A2_TYPELESS",
        24 => "R10G10B10A2_UNORM",
        25 => "R10G10B10A2_UINT",
        26 => "R11G11B10_FLOAT",
        27 => "R8G8B8A8_TYPELESS",
        28 => "R8G8B8A8_UNORM",
        29 => "R8G8B8A8_UNORM_SRGB",
        30 => "R8G8B8A8_UINT",
        31 => "R8G8B8A8_SNORM",
        32 => "R8G8B8A8_SINT",
        33 => "R16G16_TYPELESS",
        34 => "R16G16_FLOAT",
        35 => "R16G16_UNORM",
        36 => "R16G16_UINT",
        37 => "R16G16_SNORM",
        38 => "R16G16_SINT",
        39 => "R32_TYPELESS",
        40 => "D32_FLOAT",
        41 => "R32_FLOAT",
        42 => "R32_UINT",
        43 => "R32_SINT",
        44 => "R24G8_TYPELESS",
        45 => "D24_UNORM_S8_UINT",
        46 => "R24_UNORM_X8_TYPELESS",
        47 => "X24_TYPELESS_G8_UINT",
        48 => "R8G8_TYPELESS",
        49 => "R8G8_UNORM",
        50 => "R8G8_UINT",
        51 => "R8G8_SNORM",
        52 => "R8G8_SINT",
        53 => "R16_TYPELESS",
        54 => "R16_FLOAT",
        55 => "D16_UNORM",
        56 => "R16_UNORM",
        57 => "R16_UINT",
        58 => "R16_SNORM",
        59 => "R16_SINT",
        60 => "R8_TYPELESS",
        61 => "R8_UNORM",
        62 => "R8_UINT",
        63 => "R8_SNORM",
        64 => "R8_SINT",
        65 => "A8_UNORM",
        66 => "R1_UNORM",
        67 => "R9G9B9E5_SHAREDEXP",
        68 => "R8G8_B8G8_UNORM",
        69 => "G8R8_G8B8_UNORM",
        70 => "BC1_TYPELESS",
        71 => "BC1_UNORM",
        72 => "BC1_UNORM_SRGB",
        73 => "BC2_TYPELESS",
        74 => "BC2_UNORM",
        75 => "BC2_UNORM_SRGB",
        76 => "BC3_TYPELESS",
        77 => "BC3_UNORM",
        78 => "BC3_UNORM_SRGB",
        79 => "BC4_TYPELESS",
        80 => "BC4_UNORM",
        81 => "BC4_SNORM",
        82 => "BC5_TYPELESS",
        83 => "BC5_UNORM",
        84 => "BC5_SNORM",
        85 => "B5G6R5_UNORM",
        86 => "B5G5R5A1_UNORM",
        87 => "B8G8R8A8_UNORM",
        88 => "B8G8R8X8_UNORM",
        89 => "R10G10B10_XR_BIAS_A2_UNORM",
        90 => "B8G8R8A8_TYPELESS",
        91 => "B8G8R8A8_UNORM_SRGB",
        92 => "B8G8R8X8_TYPELESS",
        93 => "B8G8R8X8_UNORM_SRGB",
        94 => "BC6H_TYPELESS",
        95 => "BC6H_UF16",
        96 => "BC6H_SF16",
        97 => "BC7_TYPELESS",
        98 => "BC7_UNORM",
        99 => "BC7_UNORM_SRGB",
        100 => "AYUV",
        101 => "Y410",
        102 => "Y416",
        103 => "NV12",
        104 => "P010",
        105 => "P016",
        106 => "420_OPAQUE",
        107 => "YUY2",
        108 => "Y210",
        109 => "Y216",
        110 => "NV11",
        111 => "AI44",
        112 => "IA44",
        113 => "P8",
        114 => "A8P8",
        115 => "B4G4R4A4_UNORM",
        130 => "P208",
        131 => "V208",
        132 => "V408",
        0xFFFFFFFF => "FORCE_UINT",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dxgi_names_match_csharp_enum() {
        assert_eq!(dxgi_format_full_name(0), Some("UNKNOWN"));
        assert_eq!(dxgi_format_full_name(28), Some("R8G8B8A8_UNORM"));
        assert_eq!(dxgi_format_full_name(71), Some("BC1_UNORM"));
        assert_eq!(dxgi_format_full_name(98), Some("BC7_UNORM"));
        assert_eq!(dxgi_format_full_name(106), Some("420_OPAQUE"));
        assert_eq!(dxgi_format_full_name(0xFFFFFFFF), Some("FORCE_UINT"));
        // Undefined range → Enum.GetName returns null
        assert_eq!(dxgi_format_full_name(116), None);
        assert_eq!(dxgi_format_full_name(129), None);
        assert_eq!(dxgi_format_full_name(133), None);
    }

    #[test]
    fn n0_group_formatting() {
        assert_eq!(format_n0(0), "0");
        assert_eq!(format_n0(999), "999");
        assert_eq!(format_n0(1000), "1,000");
        assert_eq!(format_n0(1234567), "1,234,567");
    }

    #[test]
    fn diff_same_and_different_data() {
        let dir = std::env::temp_dir().join(format!("cmp_entry_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);

        // Minimal BA2 GNRL fixture (layout per port_tests.rs::ba2_gnrl_uncompressed).
        fn make_gnrl(path: &std::path::Path, file_data: &[u8]) {
            let mut b = Vec::new();
            b.extend_from_slice(b"BTDX");
            b.extend_from_slice(&1u32.to_le_bytes()); // version
            b.extend_from_slice(b"GNRL");
            b.extend_from_slice(&1u32.to_le_bytes()); // num files
            b.extend_from_slice(&0u64.to_le_bytes()); // name table offset — patched

            b.extend_from_slice(&0xABCDEF01u32.to_le_bytes()); // name hash
            b.extend_from_slice(b"dds\0");
            b.extend_from_slice(&0x11223344u32.to_le_bytes()); // dir hash
            b.extend_from_slice(&0u32.to_le_bytes()); // flags
            let off_pos = b.len();
            b.extend_from_slice(&0u64.to_le_bytes()); // offset — patched
            b.extend_from_slice(&0u32.to_le_bytes()); // size (0 = uncompressed)
            b.extend_from_slice(&(file_data.len() as u32).to_le_bytes()); // real size
            b.extend_from_slice(&0u32.to_le_bytes()); // align

            let name_table_offset = b.len() as u64;
            let full = "0011223344_ABCDEF01.dds";
            b.extend_from_slice(&(full.len() as i16).to_le_bytes());
            b.extend_from_slice(full.as_bytes());

            let data_offset = b.len() as u64;
            b.extend_from_slice(file_data);

            b[off_pos..off_pos + 8].copy_from_slice(&data_offset.to_le_bytes());
            b[16..24].copy_from_slice(&name_table_offset.to_le_bytes());
            std::fs::write(path, &b).unwrap();
        }

        let path_a = dir.join("a.ba2");
        let path_b = dir.join("b.ba2");
        let path_c = dir.join("c.ba2");
        make_gnrl(&path_a, b"AAAABBBBCCCC");
        make_gnrl(&path_b, b"AAAABBBBDDDD");
        make_gnrl(&path_c, b"AAAABBBBCCCCEEEEFFFF");

        let a = sharp_bsa_ba2::Archive::open(&path_a).expect("open a");
        let b = sharp_bsa_ba2::Archive::open(&path_b).expect("open b");
        let c = sharp_bsa_ba2::Archive::open(&path_c).expect("open c");
        let entry_a = a.files[0].clone();
        let entry_b = b.files[0].clone();

        // Same entry (source identity) → no diff
        let source_buffer = entry_a.get_data_stream_owned().unwrap();
        let same = diff(&entry_a, &source_buffer, &entry_a).unwrap();
        assert!(!same.diff);

        // Different byte at the tail → diff
        let result = diff(&entry_a, &source_buffer, &entry_b).unwrap();
        assert!(result.diff);

        // Property list: same kind (GNRL) → only File Size, no Texture group
        let props = &result.compared_properties;
        assert_eq!(props.len(), 1);
        assert_eq!(props[0].name, "File Size");
        // C# uses entry.Size (the raw field — 0 for uncompressed GNRL),
        // not RealSize, so the faithful output is "0 bytes".
        assert_eq!(props[0].left, "0 bytes");
        assert_eq!(props[0].right, "0 bytes");
        assert!(props[0].custom_group.is_empty());

        // Compare data longer than the source → C# faults → Err
        assert!(diff(&entry_a, &source_buffer, &c.files[0]).is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn texture_properties_grouped() {
        let dir = std::env::temp_dir().join(format!("cmp_entry_tex_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);

        // Minimal BA2 DX10 fixture: header + one texture entry + one chunk
        // (BA2TextureChunk: offset u64, packSz u32, fullSz u32, startMip u16,
        // endMip u16, align u32) + name table + data.
        fn make_dx10(path: &std::path::Path, width: u16, height: u16, format: u8, data: &[u8]) {
            let mut b = Vec::new();
            b.extend_from_slice(b"BTDX");
            b.extend_from_slice(&1u32.to_le_bytes()); // version
            b.extend_from_slice(b"DX10");
            b.extend_from_slice(&1u32.to_le_bytes()); // num files
            b.extend_from_slice(&0u64.to_le_bytes()); // name table offset — patched

            b.extend_from_slice(&0xABCDEF01u32.to_le_bytes()); // name hash
            b.extend_from_slice(b"dds\0");
            b.extend_from_slice(&0x11223344u32.to_le_bytes()); // dir hash
            b.extend_from_slice(&0u8.to_le_bytes()); // unk1
            b.extend_from_slice(&1u8.to_le_bytes()); // numChunks
            b.extend_from_slice(&24u16.to_le_bytes()); // chunkHdrLen
            b.extend_from_slice(&height.to_le_bytes());
            b.extend_from_slice(&width.to_le_bytes());
            b.extend_from_slice(&1u8.to_le_bytes()); // numMips
            b.extend_from_slice(&format.to_le_bytes());
            b.extend_from_slice(&0u8.to_le_bytes()); // isCubemap
            b.extend_from_slice(&0u8.to_le_bytes()); // tileMode
            let chunk_off_pos = b.len();
            b.extend_from_slice(&0u64.to_le_bytes()); // chunk offset — patched
            b.extend_from_slice(&0u32.to_le_bytes()); // packSz (0 = uncompressed)
            b.extend_from_slice(&(data.len() as u32).to_le_bytes()); // fullSz
            b.extend_from_slice(&0u16.to_le_bytes()); // startMip
            b.extend_from_slice(&0u16.to_le_bytes()); // endMip
            b.extend_from_slice(&0u32.to_le_bytes()); // align

            let name_table_offset = b.len() as u64;
            let full = "0011223344_ABCDEF01.dds";
            b.extend_from_slice(&(full.len() as i16).to_le_bytes());
            b.extend_from_slice(full.as_bytes());

            let data_offset = b.len() as u64;
            b.extend_from_slice(data);

            b[chunk_off_pos..chunk_off_pos + 8].copy_from_slice(&data_offset.to_le_bytes());
            b[16..24].copy_from_slice(&name_table_offset.to_le_bytes());
            std::fs::write(path, &b).unwrap();
        }

        let path_a = dir.join("a.ba2");
        let path_b = dir.join("b.ba2");
        make_dx10(&path_a, 16, 16, 98, &[0u8; 16]);
        make_dx10(&path_b, 32, 16, 28, &[0u8; 16]);

        let a = sharp_bsa_ba2::Archive::open(&path_a).expect("open texture a");
        let b = sharp_bsa_ba2::Archive::open(&path_b).expect("open texture b");

        let props = compare_properties(&a.files[0], &b.files[0]);
        assert_eq!(props.len(), 8);
        assert_eq!(props[0].name, "File Size");
        assert_eq!(props[1].name, "DXIGI_FORMAT"); // C# typo preserved
        assert_eq!(props[1].left, "BC7_UNORM");
        assert_eq!(props[1].right, "R8G8B8A8_UNORM");
        assert_eq!(props[1].custom_group, "Texture");
        assert_eq!(props[2].name, "Format");
        assert_eq!(props[2].left, "98");
        assert_eq!(props[3].name, "Width");
        assert_eq!(props[3].left, "16");
        assert_eq!(props[3].right, "32");
        assert_eq!(props[6].name, "Mipmap Levels");
        assert_eq!(props[7].name, "Cubemap");
        assert_eq!(props[7].left, "False");
        assert_eq!(props[7].right, "False");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
