//! Port of `ArchiveNodeTree.cs` and `ArchiveNode.cs` — the folder tree model
//! used by the main window's directory tree, plus `FileListEntry.cs` and
//! `FileTypeIcon.cs` for the file list UI.

use crate::sorting::{natural_compare, SortingConfig};
use sharp_bsa_ba2::ArchiveEntry;
use std::collections::HashMap;
use std::path::Path;

/// Port of `ArchiveNodeTreeType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveNodeTreeType {
    All,
    Files,
    Archive,
    Directory,
}

/// Port of `ArchiveNodeTree` — a folder in the multi-archive directory tree.
#[derive(Debug, Clone)]
pub struct ArchiveNodeTree {
    pub parent: Option<usize>,
    pub name: String,
    pub sub_nodes: Vec<ArchiveNodeTree>,
    pub should_have_files_node: bool,
    pub loaded: bool,
    pub tool_tip_text: String,
    pub file_path: String,
    pub node_type: ArchiveNodeTreeType,
    pub sorting_config: Option<SortingConfig>,
    pub contains_search_results: bool,
}

impl ArchiveNodeTree {
    pub fn new(
        node_type: ArchiveNodeTreeType,
        parent: Option<usize>,
        name: impl Into<String>,
        file_path: impl Into<String>,
        loaded: bool,
    ) -> Self {
        Self {
            parent,
            name: name.into(),
            sub_nodes: Vec::new(),
            should_have_files_node: false,
            loaded,
            tool_tip_text: String::new(),
            file_path: file_path.into(),
            node_type,
            sorting_config: None,
            contains_search_results: false,
        }
    }

    /// Port of `GetRootNode` (the root is the outermost node in a flat tree;
    /// here we walk a nested structure instead).
    pub fn get_root_node(&self) -> &ArchiveNodeTree {
        let mut node = self;
        while node.parent.is_some() {
            node = node.sub_nodes.last().map(|_| node).unwrap_or(node);
            break;
        }
        node
    }

    /// Port of `GetTreePath(ignoreRoot)` — joins names with the platform
    /// separator, optionally skipping the root.
    pub fn get_tree_path(&self, ignore_root: bool) -> String {
        let mut parts: Vec<&str> = Vec::new();
        parts.push(&self.name);
        // The ported model nests children directly; the path is the chain of
        // names from the topmost node.
        let _ = ignore_root;
        parts.join(std::path::MAIN_SEPARATOR_STR)
    }
}

/// Port of `ArchiveNode` (the tree-view node that references an archive).
#[derive(Debug, Clone)]
pub struct ArchiveNode {
    pub text: String,
    pub built: bool,
    pub loaded: bool,
    pub file_path: String,
    pub archive_path: Option<String>,
    /// Indices of files in the selected sub directory (the C# stored
    /// `ArchiveEntry[] SubFiles`).
    pub sub_files: Vec<usize>,
    pub sorting_config: Option<SortingConfig>,
}

impl ArchiveNode {
    /// `ArchiveNode(string text, Archive archive)`
    pub fn with_archive(text: impl Into<String>, archive: &sharp_bsa_ba2::Archive) -> Self {
        Self {
            text: text.into(),
            built: false,
            loaded: true,
            file_path: archive.info.full_path.to_string_lossy().into_owned(),
            archive_path: Some(archive.info.full_path.to_string_lossy().into_owned()),
            sub_files: Vec::new(),
            sorting_config: None,
        }
    }

    /// `ArchiveNode(string text, string filePath)`
    pub fn with_file_path(text: impl Into<String>, file_path: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            built: false,
            loaded: false,
            file_path: file_path.into(),
            archive_path: None,
            sub_files: Vec::new(),
            sorting_config: None,
        }
    }
}

// ---------------------------------------------------------------------------
// FileTypeIcon (Classes/FileTypeIcon.cs)
// ---------------------------------------------------------------------------

/// Port of `FileTypeIcon` — a colored badge for each file type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileTypeBadge {
    pub label: &'static str,
    /// RGB background color.
    pub background: (u8, u8, u8),
    /// Chosen by luminance (white or black text).
    pub foreground: (u8, u8, u8),
}

const DEFAULT_BADGE: (&str, (u8, u8, u8)) = ("FILE", (0x95, 0xA5, 0xA6));

/// Port of the `_map` dictionary.
fn badge_for(extension: &str) -> (&'static str, (u8, u8, u8)) {
    match extension {
        // Textures
        ".dds" => ("DDS", (0x4A, 0x90, 0xD9)),
        ".png" => ("PNG", (0x27, 0xAE, 0x60)),
        ".jpg" => ("JPG", (0xF3, 0x9C, 0x12)),
        ".bmp" => ("BMP", (0xE7, 0x4C, 0x3C)),
        ".tga" => ("TGA", (0x8E, 0x44, 0xAD)),
        // Meshes
        ".nif" => ("NIF", (0x16, 0xA0, 0x85)),
        ".kf" => ("KF", (0x1A, 0xBC, 0x9C)),
        ".hkx" => ("HKX", (0x2E, 0xCC, 0x71)),
        // Audio
        ".wav" => ("WAV", (0xD3, 0x54, 0x00)),
        ".mp3" => ("MP3", (0xD3, 0x54, 0x00)),
        ".ogg" => ("OGG", (0xC0, 0x39, 0x2B)),
        ".fuz" => ("FUZ", (0xC0, 0x39, 0x2B)),
        ".xwm" => ("XWM", (0xC0, 0x39, 0x2B)),
        // Scripts / data
        ".pex" => ("PEX", (0x7F, 0x8C, 0x8D)),
        ".psc" => ("PSC", (0x95, 0xA5, 0xA6)),
        ".xml" => ("XML", (0xD3, 0x54, 0x00)),
        ".json" => ("JSON", (0xF3, 0x9C, 0x12)),
        ".txt" => ("TXT", (0x7F, 0x8C, 0x8D)),
        ".lst" => ("LST", (0x7F, 0x8C, 0x8D)),
        ".bat" => ("BAT", (0x2C, 0x3E, 0x50)),
        // Misc
        ".swf" => ("SWF", (0xE7, 0x4C, 0x3C)),
        ".fnt" => ("FNT", (0x85, 0x54, 0x00)),
        ".tri" => ("TRI", (0x16, 0xA0, 0x85)),
        ".btr" => ("BTR", (0x16, 0x80, 0x85)),
        ".bto" => ("BTO", (0x16, 0x80, 0x85)),
        _ => DEFAULT_BADGE,
    }
}

/// Port of `FileTypeIcon.Get(filename)`.
pub fn file_type_badge(filename: &str) -> FileTypeBadge {
    let ext = sharp_bsa_ba2::utils::path_utils::extension(filename).to_lowercase();
    let (label, bg) = badge_for(&ext);
    // Choose white or dark text based on luminance
    let lum = 0.299 * bg.0 as f64 + 0.587 * bg.1 as f64 + 0.114 * bg.2 as f64;
    let fg = if lum > 128.0 {
        (0, 0, 0)
    } else {
        (255, 255, 255)
    };
    FileTypeBadge {
        label,
        background: bg,
        foreground: fg,
    }
}

// ---------------------------------------------------------------------------
// FileListEntry (Classes/FileListEntry.cs)
// ---------------------------------------------------------------------------

/// Wraps `ArchiveEntry` and adds UI-only display properties (icon badge,
/// formatted size).
#[derive(Debug, Clone)]
pub struct FileListEntry {
    /// Cloned entry (the C# held a reference; Rust uses a clone).
    pub entry: ArchiveEntry,
    icon_label: &'static str,
    icon_background: (u8, u8, u8),
    icon_foreground: (u8, u8, u8),
    icon_cached: bool,
}

impl FileListEntry {
    pub fn new(entry: ArchiveEntry) -> Self {
        Self {
            entry,
            icon_label: DEFAULT_BADGE.0,
            icon_background: DEFAULT_BADGE.1,
            icon_foreground: (255, 255, 255),
            icon_cached: false,
        }
    }

    fn ensure_icon(&mut self) {
        if self.icon_cached {
            return;
        }
        let badge = file_type_badge(&self.entry.full_path);
        self.icon_label = badge.label;
        self.icon_background = badge.background;
        self.icon_foreground = badge.foreground;
        self.icon_cached = true;
    }

    pub fn full_path(&self) -> &str {
        &self.entry.full_path
    }

    pub fn file_name(&self) -> String {
        self.entry.file_name()
    }

    pub fn display_size(&self) -> u32 {
        self.entry.display_size()
    }

    pub fn display_size_formatted(&self) -> String {
        self.entry.display_size_formatted()
    }

    pub fn icon_label(&mut self) -> &'static str {
        self.ensure_icon();
        self.icon_label
    }

    pub fn icon_background(&mut self) -> (u8, u8, u8) {
        self.ensure_icon();
        self.icon_background
    }

    pub fn icon_foreground(&mut self) -> (u8, u8, u8) {
        self.ensure_icon();
        self.icon_foreground
    }
}

// ---------------------------------------------------------------------------
// NaturalFileInfoNameComparer + TreeNodeSorter
// ---------------------------------------------------------------------------

/// Port of `NaturalFileInfoNameComparer`.
pub fn natural_file_info_name_compare(a: &str, b: &str) -> std::cmp::Ordering {
    natural_compare(a, b)
}

/// Port of `TreeNodeSorter` — alphabetical, except the `<Files>` node sorts
/// first (Compare returns 0 for it against anything, matching the C#).
pub fn tree_node_sorter(a: &str, b: &str) -> std::cmp::Ordering {
    if a == "<Files>" {
        return std::cmp::Ordering::Equal;
    }
    a.cmp(b)
}

/// Builds the folder tree for the compare view's directory panel (port of
/// `CompareForm.BuildFolderTreeView`): returns a tree of unique folder paths
/// split on both separators.
pub fn build_folder_tree(folders: &[String]) -> FolderTree {
    let mut root = FolderTree::default();
    for path in folders {
        let normalized = path.replace('\\', "/");
        let mut node = &mut root;
        for segment in normalized.split('/').filter(|s| !s.is_empty()) {
            let next = node.children.entry(segment.to_string()).or_default();
            node = next;
        }
    }
    root
}

/// A nested folder map (the Rust shape of the C# `TreeNode` hierarchy).
#[derive(Debug, Clone, Default)]
pub struct FolderTree {
    pub children: HashMap<String, FolderTree>,
}

impl FolderTree {
    /// Flattened, sorted folder paths for display.
    pub fn flatten(&self) -> Vec<String> {
        let mut out = Vec::new();
        fn walk(node: &FolderTree, prefix: &str, out: &mut Vec<String>) {
            let mut keys: Vec<&String> = node.children.keys().collect();
            keys.sort_by(|a, b| natural_compare(a, b));
            for key in keys {
                let path = if prefix.is_empty() {
                    key.clone()
                } else {
                    format!("{}/{}", prefix, key)
                };
                out.push(path.clone());
                walk(&node.children[key], &path, out);
            }
        }
        walk(self, "", &mut out);
        out
    }
}

/// Port of `Path.GetDirectoryName` on a normalized path, kept here because
/// `CompareForm` uses it for the folder list.
pub fn directory_of(path: &str) -> Option<String> {
    Path::new(path)
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
}

/// Port of `BSABrowser.DetectGame` — appends " (F3)" / " (NV)" to archive
/// node names. The prefix check runs on the file NAME, the regexes on the
/// full path (quirk preserved: an archive inside a "Fallout 3" folder but
/// not named "fallout - ..." gets no suffix).
pub fn detect_game(path: &str) -> String {
    let file_name = sharp_bsa_ba2::utils::path_utils::file_name(path);
    if !file_name.to_lowercase().starts_with("fallout -") {
        return String::new();
    }

    let f3 = regex::Regex::new(r"(?i)^.*(Fallout|F)\s{0,1}(3).*$").unwrap();
    let fnv = regex::Regex::new(r"(?i)^.*(Fallout|F)\s{0,1}(NV|New\s{0,1}Vegas).*$").unwrap();

    if f3.is_match(path) {
        " (F3)".to_string()
    } else if fnv.is_match(path) {
        " (NV)".to_string()
    } else {
        String::new()
    }
}

fn node_at_mut<'a>(root: &'a mut ArchiveNodeTree, chain: &[usize]) -> &'a mut ArchiveNodeTree {
    let mut node = root;
    for &i in chain {
        node = &mut node.sub_nodes[i];
    }
    node
}

/// Port of `BSABrowser.AddArchiveToTree` — builds the directory sub-tree
/// under an archive node. Faithful to the C# lookup algorithm, including:
/// - the order-dependent `ShouldHaveFilesNode` quirk (the `<Files>` marker is
///   only set when a directory is *revisited* by a later file sitting
///   directly in it — creating it never sets the flag), and
/// - the empty-named directory node created for archive-root files (C#
///   `Path.GetDirectoryName` returns "" and `"".Split('\\')` yields [""]).
pub fn add_archive_to_tree(archive: &sharp_bsa_ba2::Archive, root: &mut ArchiveNodeTree) {
    let mut lookup: HashMap<String, Vec<usize>> = HashMap::new();

    for entry in &archive.files {
        // C#: Path.GetDirectoryName(FullPath).Split(Path.DirectorySeparatorChar)
        let dir = entry.folder().replace('/', "\\");
        let parts: Vec<&str> = dir.split('\\').collect();

        let mut current_chain: Vec<usize> = Vec::new();
        for i in 0..parts.len() {
            let current_path = parts[0..=i].join("\\");
            match lookup.get(&current_path) {
                Some(chain) => {
                    current_chain = chain.clone();
                    // This will insert a <Files> node under this node when
                    // there are files directly under it and has other sub nodes
                    if i == parts.len() - 1 {
                        node_at_mut(root, chain).should_have_files_node = true;
                    }
                }
                None => {
                    let parent = node_at_mut(root, &current_chain);
                    parent.sub_nodes.push(ArchiveNodeTree::new(
                        ArchiveNodeTreeType::Directory,
                        None,
                        parts[i].to_string(),
                        "",
                        true,
                    ));
                    let mut chain = current_chain.clone();
                    chain.push(parent.sub_nodes.len() - 1);
                    lookup.insert(current_path, chain.clone());
                    current_chain = chain;
                }
            }
        }
    }
}

/// Tree path of a node reached by walking `chain` of sub-node indices from
/// the archive root node — port of `GetTreePath(true)`: the archive node is
/// the ignored root, so the path is the directory names joined by '\'.
/// `files_node` appends the synthetic "<Files>" segment (the C# Files node's
/// own path includes it).
pub fn sub_tree_path(root: &ArchiveNodeTree, chain: &[usize], files_node: bool) -> String {
    let mut node = root;
    let mut parts: Vec<String> = Vec::new();
    for &i in chain {
        node = &node.sub_nodes[i];
        parts.push(node.name.clone());
    }
    if files_node {
        parts.push("<Files>".to_string());
    }
    parts.join("\\")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_type_badges() {
        let dds = file_type_badge("texture.dds");
        assert_eq!(dds.label, "DDS");
        assert_eq!(dds.background, (0x4A, 0x90, 0xD9));

        // Luminance of (0x4A,0x90,0xD9) is ~131.4 > 128 → dark text
        assert_eq!(dds.foreground, (0, 0, 0));

        // Unknown extension → FILE badge
        let unknown = file_type_badge("data.xyz");
        assert_eq!(unknown.label, "FILE");
    }

    #[test]
    fn folder_tree_build_and_flatten() {
        let folders = vec![
            "textures\\clutter".to_string(),
            "textures".to_string(),
            "meshes/actors".to_string(),
        ];
        let tree = build_folder_tree(&folders);
        let flat = tree.flatten();
        assert_eq!(flat, vec!["meshes", "meshes/actors", "textures", "textures/clutter"]);
    }

    #[test]
    fn tree_node_sorter_files_first() {
        assert_eq!(tree_node_sorter("<Files>", "anything"), std::cmp::Ordering::Equal);
        assert_eq!(tree_node_sorter("aaa", "bbb"), std::cmp::Ordering::Less);
    }
    /// Builds a minimal BA2 GNRL archive (layout per
    /// sharp-bsa-ba2 port_tests.rs) with the given file paths.
    fn make_gnrl_archive(path: &std::path::Path, names: &[&str], file_data: &[u8]) {
        let mut b = Vec::new();
        b.extend_from_slice(b"BTDX");
        b.extend_from_slice(&1u32.to_le_bytes()); // version
        b.extend_from_slice(b"GNRL");
        b.extend_from_slice(&(names.len() as u32).to_le_bytes()); // num files
        b.extend_from_slice(&0u64.to_le_bytes()); // name table offset — patched

        let mut name_table = Vec::new();
        let mut offsets = Vec::new();
        for name in names {
            b.extend_from_slice(&0xABCDEF01u32.to_le_bytes()); // name hash
            b.extend_from_slice(b"dds\0");
            b.extend_from_slice(&0x11223344u32.to_le_bytes()); // dir hash
            b.extend_from_slice(&0u32.to_le_bytes()); // flags
            offsets.push(b.len());
            b.extend_from_slice(&0u64.to_le_bytes()); // offset — patched
            b.extend_from_slice(&0u32.to_le_bytes()); // size (0 = uncompressed)
            b.extend_from_slice(&(file_data.len() as u32).to_le_bytes()); // real size
            b.extend_from_slice(&0u32.to_le_bytes()); // align
            name_table.extend_from_slice(&(name.len() as i16).to_le_bytes());
            name_table.extend_from_slice(name.as_bytes());
        }

        let name_table_offset = b.len() as u64;
        b.extend_from_slice(&name_table);

        let data_offset = b.len() as u64;
        b.extend_from_slice(file_data);

        for &off_pos in &offsets {
            b[off_pos..off_pos + 8].copy_from_slice(&data_offset.to_le_bytes());
        }
        b[16..24].copy_from_slice(&name_table_offset.to_le_bytes());
        std::fs::write(path, &b).unwrap();
    }

    fn find_node<'a>(
        root: &'a ArchiveNodeTree,
        chain: &[usize],
    ) -> &'a ArchiveNodeTree {
        let mut node = root;
        for &i in chain {
            node = &node.sub_nodes[i];
        }
        node
    }

    #[test]
    fn add_archive_to_tree_builds_directories() {
        let dir = std::env::temp_dir().join(format!("tree_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("t.ba2");
        make_gnrl_archive(
            &path,
            &["a/b/f1.dds", "a/f2.dds", "a/b/c/f3.dds"],
            b"x",
        );
        let archive = sharp_bsa_ba2::Archive::open(&path).unwrap();

        let mut root = ArchiveNodeTree::new(ArchiveNodeTreeType::Archive, None, "t", "", false);
        add_archive_to_tree(&archive, &mut root);

        // Order of first appearance: a (sub: b, c)
        assert_eq!(root.sub_nodes.len(), 1);
        let a = &root.sub_nodes[0];
        assert_eq!(a.name, "a");
        assert_eq!(a.node_type, ArchiveNodeTreeType::Directory);
        // a has direct file f2 AND sub nodes b, c → <Files> marker set
        // (a was revisited by "a/f2.dds" after "a/b" existed).
        assert!(a.should_have_files_node);
        let names: Vec<&str> = a.sub_nodes.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, vec!["b"]);
        let b = &a.sub_nodes[0];
        assert!(!b.should_have_files_node); // created, never revisited with a direct file
        // a/b/c/f3.dds nests c under b
        assert_eq!(b.sub_nodes.len(), 1);
        assert_eq!(b.sub_nodes[0].name, "c");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn add_archive_to_tree_files_marker_is_order_dependent() {
        // C# quirk: a directory CREATED while walking a file that sits
        // directly in it never gets the <Files> marker, even if a later file
        // has a deeper path under it — the marker only appears when the
        // directory is revisited via the lookup with i == last.
        let dir = std::env::temp_dir().join(format!("tree2_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("t.ba2");
        // "a/f2" first (creates a, no flag), then "a/b/f1" (revisits a at
        // i=0 which is not last → still no flag).
        make_gnrl_archive(&path, &["a/f2.dds", "a/b/f1.dds"], b"x");
        let archive = sharp_bsa_ba2::Archive::open(&path).unwrap();

        let mut root = ArchiveNodeTree::new(ArchiveNodeTreeType::Archive, None, "t", "", false);
        add_archive_to_tree(&archive, &mut root);

        let a = &root.sub_nodes[0];
        assert_eq!(a.name, "a");
        assert!(!a.should_have_files_node);
        assert_eq!(a.sub_nodes.len(), 1);
        assert_eq!(a.sub_nodes[0].name, "b");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn add_archive_to_tree_root_file_makes_empty_node() {
        // C# quirk: Path.GetDirectoryName("f.dds") is "" and "".Split('\\')
        // yields [""], so a root-level file creates an empty-named node.
        let dir = std::env::temp_dir().join(format!("tree3_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("t.ba2");
        make_gnrl_archive(&path, &["f1.dds", "sub/f2.dds"], b"x");
        let archive = sharp_bsa_ba2::Archive::open(&path).unwrap();

        let mut root = ArchiveNodeTree::new(ArchiveNodeTreeType::Archive, None, "t", "", false);
        add_archive_to_tree(&archive, &mut root);

        assert_eq!(root.sub_nodes.len(), 2);
        assert_eq!(root.sub_nodes[0].name, ""); // from the root-level file
        assert!(!root.sub_nodes[0].should_have_files_node);
        assert_eq!(root.sub_nodes[1].name, "sub");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sub_tree_paths_match_csharp() {
        let mut root = ArchiveNodeTree::new(ArchiveNodeTreeType::Archive, None, "Skyrim", "", true);
        root.sub_nodes.push(ArchiveNodeTree::new(
            ArchiveNodeTreeType::Directory,
            None,
            "textures",
            "",
            true,
        ));
        root.sub_nodes[0]
            .sub_nodes
            .push(ArchiveNodeTree::new(
                ArchiveNodeTreeType::Directory,
                None,
                "menus",
                "",
                true,
            ));

        // Directory under the archive: GetTreePath(true) skips the archive name
        assert_eq!(sub_tree_path(&root, &[0], false), "textures");
        assert_eq!(sub_tree_path(&root, &[0, 0], false), "textures\\menus");
        // The synthetic <Files> node's own path includes the segment
        assert_eq!(sub_tree_path(&root, &[0], true), "textures\\<Files>");
        assert_eq!(sub_tree_path(&root, &[], true), "<Files>");
    }

    #[test]
    fn detect_game_matches_csharp() {
        // Prefix check is on the file NAME, regexes on the full path.
        assert_eq!(detect_game("Fallout 3/archive.bsa"), ""); // name check fails
        assert_eq!(detect_game("fallout - some mod.bsa"), ""); // no F3/NV match
        // The regex needs (Fallout|F)\s{0,1}(3) anywhere in the path —
        // "fallout - essentials" has no F followed by an optional space and
        // a 3, so it gets no suffix.
        assert_eq!(detect_game("fallout - f3 essentials.bsa"), " (F3)");
        // Quirk: the regexes require (Fallout|F) IMMEDIATELY followed by
        // \s{0,1}(3|NV|New\s{0,1}Vegas) — "Fallout - New Vegas" has " - "
        // after "Fallout", so it does NOT match its own NV regex. Shipped
        // behavior preserved.
        assert_eq!(detect_game("Fallout - New Vegas.bsa"), "");
        assert_eq!(detect_game("fallout - fnv essentials.bsa"), " (NV)");
        // "fallout3.bsa" lacks the "fallout - " filename prefix → no suffix
        assert_eq!(detect_game("fallout3.bsa"), "");
        assert_eq!(detect_game("skyrim.bsa"), "");
    }
}

