//! Port of `BSA Browser/Properties/Settings.cs` (+ `WindowStates.cs`,
//! `WindowState.cs`, `Classes/QuickExtractPath.cs`) — JSON persistence with
//! the same keys, defaults and settings.json location as the C# app.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Port of the `Icons` flags enum (JsonStringEnumConverter writes e.g.
/// `"FileList, FolderTree"`; we store the numeric-compatible flags as a
/// string of the same shape).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Icons(u32);

impl Icons {
    pub const NONE: Icons = Icons(0);
    pub const FILE_LIST: Icons = Icons(1);
    pub const FOLDER_TREE: Icons = Icons(2);

    pub fn contains(self, flag: Icons) -> bool {
        (self.0 & flag.0) == flag.0 && flag.0 != 0
    }
}

impl Default for Icons {
    fn default() -> Self {
        // Icons.FileList | Icons.FolderTree
        Icons(3)
    }
}

impl std::ops::BitOr for Icons {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

impl std::ops::BitOrAssign for Icons {
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

/// Port of `ArchiveFileSortOrder`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArchiveFileSortOrder {
    FilePath,
    FileSize,
    Archive,
    Extra,
}

impl Default for ArchiveFileSortOrder {
    fn default() -> Self {
        Self::FilePath
    }
}

/// Port of `QuickExtractPath`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuickExtractPath {
    pub name: String,
    pub path: String,
    #[serde(rename = "useFolderPath")]
    pub use_folder_path: bool,
}

/// Port of `WindowStateEnum` + `WindowState` (DTO shape from `WindowStateDto`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowState {
    #[serde(default)]
    pub x: i32,
    #[serde(default)]
    pub y: i32,
    #[serde(default)]
    pub width: i32,
    #[serde(default)]
    pub height: i32,
    /// `WindowStateEnum`: 0 Normal, 1 Minimized, 2 Maximized.
    #[serde(default)]
    pub state: i32,
    #[serde(default)]
    pub column_widths: BTreeMap<String, i32>,
}

/// Port of `WindowStates` (serialized as a name → state map).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WindowStates(pub BTreeMap<String, WindowState>);

impl WindowStates {
    pub fn contains(&self, form_name: &str) -> bool {
        self.0.contains_key(form_name)
    }

    pub fn set_state(&mut self, form_name: &str, state: WindowState) {
        self.0.insert(form_name.to_string(), state);
    }

    pub fn get(&self, form_name: &str) -> Option<&WindowState> {
        self.0.get(form_name)
    }

    pub fn get_mut(&mut self, form_name: &str) -> Option<&mut WindowState> {
        self.0.get_mut(form_name)
    }
}

/// Port of the `Settings` class — same keys and defaults as `SettingsDto`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub last_unpack_path: String,
    pub recent_files_max_files: i32,
    pub update_settings: bool,
    pub sort_desc: bool,
    pub sort_type: ArchiveFileSortOrder,
    pub sort_archive_directories: bool,
    pub search_use_regex: bool,
    pub open_archive_dialog: String,
    pub retrieve_real_size: bool,
    pub encoding_code_page: i32,
    pub check_for_updates: bool,
    pub icons: Icons,
    pub replace_gnf_ext: bool,
    pub match_last_write_time: bool,
    pub compare_filter_unique: bool,
    pub compare_filter_different: bool,
    pub compare_filter_identical: bool,
    pub compare_directory_tree: bool,
    pub remember_archives: bool,
    pub preview_max_width: i32,
    pub preview_max_height: i32,
    pub file_list_column_path: i32,
    pub file_list_column_size: i32,
    pub file_list_column_archive: i32,
    pub recent_files: Vec<String>,
    pub built_in_previewing: Vec<String>,
    pub remembered_archives: Vec<String>,
    pub quick_extract_paths: Vec<QuickExtractPath>,
    pub window_states: WindowStates,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            last_unpack_path: String::new(),
            recent_files_max_files: 30,
            update_settings: false,
            sort_desc: true,
            sort_type: ArchiveFileSortOrder::FilePath,
            sort_archive_directories: true,
            search_use_regex: false,
            open_archive_dialog: String::new(),
            retrieve_real_size: false,
            encoding_code_page: 65001,
            check_for_updates: true,
            icons: Icons::default(),
            replace_gnf_ext: false,
            match_last_write_time: false,
            compare_filter_unique: true,
            compare_filter_different: true,
            compare_filter_identical: true,
            compare_directory_tree: true,
            remember_archives: false,
            preview_max_width: 1024,
            preview_max_height: 1024,
            file_list_column_path: -1,
            file_list_column_size: 90,
            file_list_column_archive: 140,
            recent_files: Vec::new(),
            built_in_previewing: [
                ".dds", ".bmp", ".png", ".jpg", ".txt", ".bat", ".xml", ".lst", ".psc", ".json",
            ]
            .iter()
            .map(|s| s.to_string())
            .collect(),
            remembered_archives: Vec::new(),
            quick_extract_paths: Vec::new(),
            window_states: WindowStates::default(),
        }
    }
}

impl Settings {
    /// Port of `Settings.GetSettingsPath()`.
    pub fn get_settings_path() -> PathBuf {
        let config_dir = if cfg!(windows) {
            // %APPDATA%\BSA Browser
            std::env::var("APPDATA")
                .map(|d| PathBuf::from(d).join("BSA Browser"))
                .unwrap_or_else(|_| PathBuf::from("BSA Browser"))
        } else {
            dirs_home()
                .map(|h| h.join(".config").join("BSA Browser"))
                .unwrap_or_else(|| PathBuf::from(".config").join("BSA Browser"))
        };
        config_dir.join("settings.json")
    }

    /// Port of `Settings.Load()`.
    pub fn load() -> Self {
        let path = Self::get_settings_path();
        if let Ok(json) = std::fs::read_to_string(&path) {
            match serde_json::from_str::<Settings>(&json) {
                Ok(s) => return s,
                Err(e) => {
                    eprintln!("Failed to load settings: {e}");
                }
            }
        }
        Self::default()
    }

    /// Port of `Settings.Save()`.
    pub fn save(&self) {
        let path = Self::get_settings_path();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        match serde_json::to_string_pretty(self) {
            Ok(json) => {
                if let Err(e) = std::fs::write(&path, json) {
                    eprintln!("Failed to save settings: {e}");
                }
            }
            Err(e) => eprintln!("Failed to save settings: {e}"),
        }
    }

    /// Port of `Settings.Reset()`.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Port of `Encoding.GetEncoding(Settings.EncodingCodePage)` for the
    /// codepages the app exposes (full codepage selection ports with the
    /// Options dialog).
    pub fn encoding(&self) -> sharp_bsa_ba2::TextEncoding {
        codepage_to_encoding(self.encoding_code_page)
    }
}

fn dirs_home() -> Option<PathBuf> {
    std::env::var("HOME").ok().map(PathBuf::from)
}

/// Maps .NET codepage ids to the port's encodings (65001 UTF-8 is the
/// default; 65000 UTF-7; everything else decodes as single-byte).
pub fn codepage_to_encoding(codepage: i32) -> sharp_bsa_ba2::TextEncoding {
    match codepage {
        65001 => sharp_bsa_ba2::TextEncoding::Utf8,
        65000 => sharp_bsa_ba2::TextEncoding::Utf7,
        _ => sharp_bsa_ba2::TextEncoding::SingleByte,
    }
}
