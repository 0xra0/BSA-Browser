//! BSA Browser — Rust GUI port (eframe/egui + wgpu renderer).
//!
//! Port of the main window (`BSABrowser.cs` / `.axaml`) plus `Common.cs`,
//! `ExtractOperation.cs` and `Settings.cs` behavior.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use bsa_browser::{common, compare, dialogs, extract, platform, preview, search, settings, sorting};

use egui_extras::{Column, TableBuilder};
use sharp_bsa_ba2::{Archive, ArchiveTypes};
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;
use std::sync::Arc;

fn main() -> eframe::Result {
    // Port of Program.Main: single-instance enforcement + argument handling.
    let args: Vec<String> = std::env::args().skip(1).collect();

    if platform::handle_association_args(&args) {
        return Ok(()); // --associate / --associate-disable ran and exits
    }

    let incoming = match platform::enforce_single_instance(&args) {
        platform::SingleInstanceResult::First(rx) => Some(rx),
        platform::SingleInstanceResult::Forwarded => return Ok(()), // args forwarded, exit
        platform::SingleInstanceResult::Unavailable => None,
    };

    let mut settings = settings::Settings::load();
    // Port of App.axaml.cs: "/s" resets settings this session.
    let settings_reset = args.iter().any(|a| a.eq_ignore_ascii_case("/s"));
    if settings_reset {
        settings.reset();
        settings.save();
    }
    let startup_archives: Vec<PathBuf> = args
        .iter()
        .filter(|a| platform::is_supported_file(a))
        .map(PathBuf::from)
        .collect();

    // Port of WindowStates.Restore(this, false) from Form_Load: size is
    // applied only when > 0, position always, Maximized state only.
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1024.0, 768.0])
        .with_title("BSA Browser");
    if let Some(ws) = settings.window_states.get("BSABrowser") {
        if ws.width > 0 && ws.height > 0 {
            viewport = viewport.with_inner_size([ws.width as f32, ws.height as f32]);
        }
        viewport = viewport.with_position([ws.x as f32, ws.y as f32]);
        if ws.state == 2 {
            viewport = viewport.with_maximized(true);
        }
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "BSA Browser",
        options,
        Box::new(move |cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);
            let mut app = BrowserApp::new(cc, settings);
            app.incoming_args = incoming;
            app.startup_archives = startup_archives;
            app.settings_reset_notice = settings_reset;
            app.add_remembered_archives_to_list();
            Ok(Box::new(app))
        }),
    )
}

/// A folder node in the left-hand tree (port of the tree built from
/// `ArchiveEntry.Folder` paths in the original).
/// Port of the `tlvFolders` selection — which node of the tree is selected.
#[derive(Debug, Clone, PartialEq)]
enum NodeSelection {
    /// roots[0] — the "All" node.
    All,
    /// Archive node at tree_roots[i] (i >= 1).
    Root(usize),
    /// Directory node under tree_roots[root], `chain` = sub-node indices.
    Directory { root: usize, chain: Vec<usize> },
    /// The synthetic <Files> node under the node at `chain` (empty chain =
    /// directly under the archive node).
    FilesNode { root: usize, chain: Vec<usize> },
}

/// The inputs the cached visible-file list was computed from.
#[derive(Debug, Clone, PartialEq)]
struct VisibleSig {
    sort_type: settings::ArchiveFileSortOrder,
    sort_desc: bool,
    filter: String,
    regex: bool,
    node: Option<NodeSelection>,
}

/// Which part of the path the Edit → Copy menu copies.
#[derive(Debug, Clone, Copy, PartialEq)]
enum CopyWhat {
    Path,
    FolderPath,
    FileName,
}

/// Result of a background archive open.
enum OpenOutcome {
    Ok(Archive, PathBuf),
    UnsupportedVersion(PathBuf),
    Error(String),
}

/// Resolves a node reference for reads (None if the tree changed).
fn node_ref<'a>(
    roots: &'a [bsa_browser::archive_nodes::ArchiveNodeTree],
    sel: &NodeSelection,
) -> Option<&'a bsa_browser::archive_nodes::ArchiveNodeTree> {
    match sel {
        NodeSelection::All => roots.first(),
        NodeSelection::Root(i) => roots.get(*i),
        NodeSelection::Directory { root, chain } | NodeSelection::FilesNode { root, chain } => {
            let mut node = roots.get(*root)?;
            for &i in chain {
                node = node.sub_nodes.get(i)?;
            }
            Some(node)
        }
    }
}

/// Number of sub-nodes at the given chain under a root node.
fn chain_len(
    root: &bsa_browser::archive_nodes::ArchiveNodeTree,
    chain: &[usize],
) -> usize {
    let mut node = root;
    for &i in chain {
        node = &node.sub_nodes[i];
    }
    node.sub_nodes.len()
}

/// Stable expansion key for a node (index-chain based).
fn node_key(sel: &NodeSelection) -> String {
    match sel {
        NodeSelection::All => "r0".to_string(),
        NodeSelection::Root(i) => format!("r{}", i),
        NodeSelection::Directory { root, chain } => format!(
            "r{}/{}",
            root,
            chain
                .iter()
                .map(|i| i.to_string())
                .collect::<Vec<_>>()
                .join("/")
        ),
        NodeSelection::FilesNode { root, chain } => format!(
            "r{}/{}/F",
            root,
            chain
                .iter()
                .map(|i| i.to_string())
                .collect::<Vec<_>>()
                .join("/")
        ),
    }
}

/// Live extraction state shown in the progress strip.
struct RunningExtraction {
    handle: extract::ExtractHandle,
    description: String,
    footer: String,
    progress: f32,
}

/// The compare view state (port of `CompareForm`'s instance fields).
struct CompareView {
    archives: Vec<Archive>,
    files: Vec<compare::CompareItem>,
    filtered: Vec<usize>,
    /// Selected rows in the filtered list.
    selected: Vec<usize>,
    sel_a: Option<usize>,
    sel_b: Option<usize>,
    search: String,
    use_regex: bool,
    search_error: bool,
    sub_folder: String,
    job: Option<(Arc<AtomicBool>, mpsc::Receiver<compare::CompareEvent>)>,
    progress: u32,
}

impl CompareView {
    fn new(archives: Vec<Archive>) -> Self {
        Self {
            archives,
            files: Vec::new(),
            filtered: Vec::new(),
            selected: Vec::new(),
            sel_a: None,
            sel_b: None,
            search: String::new(),
            use_regex: false,
            search_error: false,
            sub_folder: String::new(),
            job: None,
            progress: 0,
        }
    }

    fn add_archive(&mut self, archive: Archive) {
        self.archives.push(archive);
        self.files.clear();
        self.filtered.clear();
        self.sel_a = None;
        self.sel_b = None;
    }

    /// Port of the compare trigger in `cbArchives_SelectedIndexChanged`:
    /// same archive → all identical; two archives → background compare.
    fn maybe_start_compare(&mut self, settings: &settings::Settings) {
        self.files.clear();
        self.filtered.clear();
        self.selected.clear();
        self.progress = 0;

        match (self.sel_a, self.sel_b) {
            (Some(a), Some(b)) if a == b => {
                self.files = compare::compare_same_archive(&self.archives[a]);
            }
            (Some(a), Some(b)) => {
                let cancel = Arc::new(AtomicBool::new(false));
                let rx =
                    compare::start_compare(&self.archives[a], &self.archives[b], Arc::clone(&cancel));
                self.job = Some((cancel, rx));
            }
            _ => {}
        }
        self.apply_filter(settings);
    }

    fn apply_filter(&mut self, settings: &settings::Settings) {
        let types = compare::get_filtered_types(
            settings.compare_filter_unique,
            settings.compare_filter_different,
            settings.compare_filter_identical,
        );
        self.filtered = compare::filter_files(
            &self.files,
            &self.sub_folder,
            &types,
            &self.search,
            self.use_regex,
            &mut self.search_error,
        );
    }

    fn poll(&mut self, settings: &settings::Settings) {
        let mut finished = false;
        if let Some((_, rx)) = &self.job {
            while let Ok(event) = rx.try_recv() {
                match event {
                    compare::CompareEvent::Progress(p) => self.progress = p,
                    compare::CompareEvent::Completed(items) => {
                        self.files = items;
                        finished = true;
                    }
                    compare::CompareEvent::Cancelled => finished = true,
                }
            }
        }
        if finished {
            self.job = None;
            self.apply_filter(settings);
        }
    }

    fn counts(&self) -> (usize, usize, usize) {
        let (mut added, mut removed, mut changed) = (0, 0, 0);
        for f in &self.files {
            match f.type_ {
                compare::CompareType::Added => added += 1,
                compare::CompareType::Removed => removed += 1,
                compare::CompareType::Changed => changed += 1,
                compare::CompareType::Identical => {}
            }
        }
        (added, removed, changed)
    }
}

struct BrowserApp {
    settings: settings::Settings,
    /// All open archives (the tree's archive nodes reference these by path).
    archives: Vec<Archive>,
    /// Port of the tlvFolders roots: roots[0] is the "All" node.
    tree_roots: Vec<bsa_browser::archive_nodes::ArchiveNodeTree>,
    /// Port of `SelectedArchiveNode`.
    selected_node: Option<NodeSelection>,
    /// Port of `SelectedNodeFiles` — the files of the selected node.
    node_files: Vec<sharp_bsa_ba2::ArchiveEntry>,
    /// Port of `_pathsWithResults` — search-highlighted tree paths.
    paths_with_results: std::collections::HashSet<String>,
    /// Cached DoSearch result (sorted + filtered `node_files`). Recomputed
    /// only when its inputs change — cloning and sorting 9,500+ entries per
    /// frame would freeze the UI.
    visible_cache: Vec<sharp_bsa_ba2::ArchiveEntry>,
    /// The inputs `visible_cache` was computed from.
    visible_sig: Option<VisibleSig>,
    /// Background archive opens in flight (the C# opens via
    /// `await Task.Run(Common.OpenArchive)`; parsing on the UI thread would
    /// block the event loop).
    pending_opens: Vec<std::sync::mpsc::Receiver<OpenOutcome>>,
    /// Background update check (`IsUpdateAvailable` runs on the UI thread in
    /// the C# via WebClient + await; here on a thread so the UI stays free).
    pending_update: Option<std::sync::mpsc::Receiver<Result<bool, String>>>,
    /// Port of `UpdateMarker`: the Help menu caption gets "(!) " when an
    /// update was found.
    update_marker: bool,
    /// Pending tree Reload: the desired tree index and the node key to
    /// re-expand once the archive has been re-opened in the background.
    pending_reload: Option<(usize, String)>,
    /// Port of `_filterOneTexturePerFormat` (DEBUG tools).
    #[cfg(debug_assertions)]
    filter_one_texture_per_format: bool,
    /// Live state of the DEBUG `ShowProgressForm` demo viewport.
    #[cfg(debug_assertions)]
    progress_demo: Option<std::sync::Arc<ProgressDemo>>,
    /// Background drag-out extraction in flight.
    pending_drag: Option<std::sync::mpsc::Receiver<usize>>,
    /// Guards against starting multiple drags in one button press.
    drag_done_this_press: bool,
    /// Currently expanded folder paths.
    expanded: std::collections::HashSet<String>,
    selected_file: Option<usize>,
    /// Port of `lvFiles.SelectedIndices` (MultiSelect defaults to true in
    /// WinForms). BTreeSet keeps the ascending index order of SelectedIndices.
    selected_files: std::collections::BTreeSet<usize>,
    /// The focused row (WinForms `FocusedItem`) — the shift-click range anchor.
    selection_anchor: Option<usize>,
    /// Files matched by the current search filter (indices), or all when no
    /// filter is active.
    filter: String,
    status: String,
    error: Option<String>,
    last_browse_dir: Option<PathBuf>,
    extraction: Option<RunningExtraction>,
    view: View,
    compare_view: Option<CompareView>,
    /// Port of `Tools.CompareEntryWindow` (per-entry detail comparison).
    compare_entry: Option<bsa_browser::compare_entry::CompareEntryWindow>,
    previews: preview::PreviewManager,
    dialogs: dialogs::Dialogs,
    /// Extraction stashed while the unsupported-textures dialog is up.
    pending_extract: Option<(Vec<sharp_bsa_ba2::ArchiveEntry>, bool, String)>,
    /// What a Yes/No confirm applies to when answered.
    pending_confirm: Option<ConfirmAction>,
    /// Args forwarded by a second instance (port of the IPC file).
    incoming_args: Option<Receiver<Vec<String>>>,
    /// Supported archive paths from the command line, opened on first frame.
    /// Kept to read viewport info in `on_exit` (port of WindowStates.Save).
    egui_ctx: egui::Context,
    startup_archives: Vec<PathBuf>,
    /// Port of Program.SettingsReset → "Settings was reset to default."
    settings_reset_notice: bool,
}

enum ConfirmAction {
    EmptyRecentList,
    OpenUpdatePage,
    /// Port of `ShowConfirmAsync("Archive has an unknown version number…")`.
    OpenArchiveAnyway(PathBuf),
    /// Port of the Quick Extract "path doesn't exist anymore — create it?"
    /// dialog.
    CreateQuickExtractDir(bsa_browser::settings::QuickExtractPath, Vec<sharp_bsa_ba2::ArchiveEntry>),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum View {
    Browser,
    Compare,
}

impl BrowserApp {
    fn new(cc: &eframe::CreationContext<'_>, settings: settings::Settings) -> Self {
        Self {
            egui_ctx: cc.egui_ctx.clone(),
            settings,
            archives: Vec::new(),
            tree_roots: vec![bsa_browser::archive_nodes::ArchiveNodeTree::new(
                bsa_browser::archive_nodes::ArchiveNodeTreeType::All,
                None,
                "All",
                "",
                true,
            )],
            selected_node: None,
            node_files: Vec::new(),
            paths_with_results: Default::default(),
            visible_cache: Vec::new(),
            visible_sig: None,
            pending_opens: Vec::new(),
            pending_update: None,
            update_marker: false,
            pending_reload: None,
            #[cfg(debug_assertions)]
            filter_one_texture_per_format: false,
            #[cfg(debug_assertions)]
            progress_demo: None,
            pending_drag: None,
            drag_done_this_press: false,
            expanded: Default::default(),
            selected_file: None,
            selected_files: Default::default(),
            selection_anchor: None,
            filter: String::new(),
            status: "Ready.".to_string(),
            error: None,
            last_browse_dir: None,
            extraction: None,
            view: View::Browser,
            compare_view: None,
            compare_entry: None,
            previews: preview::PreviewManager::default(),
            dialogs: dialogs::Dialogs::default(),
            pending_extract: None,
            pending_confirm: None,
            incoming_args: None,
            startup_archives: Vec::new(),
            settings_reset_notice: false,
        }
    }

    /// Port of `OpenArchive` — opens the archive and adds it to the tree
    /// (selecting the new node), or just selects it when already open. The
    /// parse runs on a background thread (C# `await Task.Run`) so the UI
    /// never blocks on large archives.
    fn open_archive(&mut self, path: PathBuf) {
        let path_str = path.to_string_lossy().into_owned();
        // Port of TryIndexOfArchive: an already-loaded archive is selected
        // instead of re-opened; an unloaded (remembered) node is removed.
        if let Some(pos) = self.tree_roots.iter().position(|n| {
            n.node_type == bsa_browser::archive_nodes::ArchiveNodeTreeType::Archive
                && n.file_path == path_str
        }) {
            if self.tree_roots[pos].loaded {
                self.select_node(NodeSelection::Root(pos));
                return;
            }
            self.tree_roots.remove(pos);
        }

        self.status = format!("Opening {}...", path_str);
        let settings = self.settings.clone();
        let (tx, rx) = std::sync::mpsc::channel::<OpenOutcome>();
        let thread_path = path.clone();
        std::thread::spawn(move || {
            let outcome = match common::open_archive(&thread_path, &settings) {
                common::OpenArchiveResult::Ok(archive) => {
                    OpenOutcome::Ok(archive, thread_path)
                }
                common::OpenArchiveResult::UnsupportedVersion => {
                    OpenOutcome::UnsupportedVersion(thread_path)
                }
                common::OpenArchiveResult::Error(message) => OpenOutcome::Error(message),
            };
            let _ = tx.send(outcome);
        });
        self.pending_opens.push(rx);
    }

    /// Port of the tail of `OpenArchive` after the version check — also on a
    /// background thread.
    fn open_archive_anyway(&mut self, path: PathBuf) {
        self.status = format!("Opening {}...", path.display());
        let encoding = self.settings.encoding();
        let retrieve_real_size = self.settings.retrieve_real_size;
        let match_last_write_time = self.settings.match_last_write_time;
        let (tx, rx) = std::sync::mpsc::channel::<OpenOutcome>();
        let thread_path = path.clone();
        std::thread::spawn(move || {
            let outcome = match sharp_bsa_ba2::Archive::open_with(
                &thread_path,
                encoding,
                retrieve_real_size,
                match_last_write_time,
            ) {
                Ok(archive) => OpenOutcome::Ok(archive, thread_path),
                Err(e) => OpenOutcome::Error(format!(
                    "Error opening archive. Try changing Encoding in Options.\n\n{}",
                    e
                )),
            };
            let _ = tx.send(outcome);
        });
        self.pending_opens.push(rx);
    }

    /// Polls finished background opens (called each frame).
    fn poll_pending_opens(&mut self) {
        let mut finished = Vec::new();
        self.pending_opens.retain(|rx| match rx.try_recv() {
            Ok(outcome) => {
                finished.push(outcome);
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => true,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => false,
        });
        for outcome in finished {
            match outcome {
                OpenOutcome::Ok(archive, path) => {
                    self.add_archive(archive, &path);
                    // Port of the Reload tail: restore the tree position,
                    // expansion and select the new node.
                    if let Some((desired, key)) = self.pending_reload.take() {
                        let last = self.tree_roots.len() - 1;
                        if desired < last {
                            let node = self.tree_roots.remove(last);
                            self.tree_roots.insert(desired, node);
                            let last_a = self.archives.len() - 1;
                            let archive = self.archives.remove(last_a);
                            let idx = desired.min(self.archives.len());
                            self.archives.insert(idx, archive);
                        }
                        self.expanded.insert(key);
                        self.select_node(NodeSelection::Root(desired));
                    }
                }
                OpenOutcome::UnsupportedVersion(path) => {
                    self.pending_confirm = Some(ConfirmAction::OpenArchiveAnyway(path));
                    self.dialogs.show_confirm(
                        "Archive has an unknown version number.\nAttempt to open anyway?",
                    );
                }
                OpenOutcome::Error(message) => {
                    self.error = Some(message);
                    self.status = "Failed to open archive.".to_string();
                }
            }
        }
    }

    /// Port of the node-adding tail of `OpenArchive` (tooltip, tree node,
    /// AddArchiveToTree, select).
    fn add_archive(&mut self, archive: Archive, path: &PathBuf) {
        let path_str = path.to_string_lossy().into_owned();
        self.add_to_recent_files(path);

        let file_size = std::fs::metadata(path).map(|m| m.len() as i64).unwrap_or(0);
        let name = sharp_bsa_ba2::utils::path_utils::file_name_without_extension(&path_str);
        let mut node = bsa_browser::archive_nodes::ArchiveNodeTree::new(
            bsa_browser::archive_nodes::ArchiveNodeTreeType::Archive,
            None,
            format!("{}{}", name, bsa_browser::archive_nodes::detect_game(&path_str)),
            path_str.clone(),
            true,
        );
        node.tool_tip_text = format!(
            "Path: {}\nSize: {}",
            path_str,
            sharp_bsa_ba2::archive_entry::format_bytes(file_size)
        );
        self.tree_roots.push(node);
        self.archives.push(archive);

        // Port of AddArchiveToTree(archive, newNode).
        let archive_ref = self.archives.last().unwrap();
        let node_ref = self.tree_roots.last_mut().unwrap();
        bsa_browser::archive_nodes::add_archive_to_tree(archive_ref, node_ref);

        let idx = self.tree_roots.len() - 1;
        let count = self.archives.last().unwrap().file_count;
        self.status = format!("Loaded {} ({} files)", path_str, count);
        self.select_node(NodeSelection::Root(idx));
    }

    fn archive_index_of(&self, path: &str) -> Option<usize> {
        self.archives
            .iter()
            .position(|a| a.info.full_path.to_string_lossy() == path)
    }

    /// The archive of the selected node (None for the All node).
    fn selected_archive_index(&self) -> Option<usize> {
        let path = match &self.selected_node {
            Some(NodeSelection::Root(i)) => self.tree_roots.get(*i).map(|n| n.file_path.clone()),
            Some(NodeSelection::Directory { root, .. })
            | Some(NodeSelection::FilesNode { root, .. }) => {
                self.tree_roots.get(*root).map(|n| n.file_path.clone())
            }
            _ => None,
        }?;
        self.archive_index_of(&path)
    }

    /// Port of `tlvFolders_ItemSelectionChanged` — computes
    /// `SelectedNodeFiles` for the given node.
    fn select_node(&mut self, sel: NodeSelection) {
        let mut files: Vec<sharp_bsa_ba2::ArchiveEntry> = Vec::new();
        match &sel {
            NodeSelection::All => {
                // roots.Skip(1).Where(Loaded).SelectMany(x => x.Archive.Files)
                for node in self.tree_roots.iter().skip(1) {
                    if node.loaded {
                        if let Some(idx) = self.archive_index_of(&node.file_path) {
                            files.extend(self.archives[idx].files.iter().cloned());
                        }
                    }
                }
            }
            NodeSelection::Root(i) => {
                if let Some(idx) = self.archive_index_of(&self.tree_roots[*i].file_path) {
                    files = self.archives[idx].files.clone();
                }
            }
            NodeSelection::Directory { root, chain } | NodeSelection::FilesNode { root, chain } => {
                let is_files = matches!(sel, NodeSelection::FilesNode { .. });
                // rootNode.Archive — the archive node owns the subtree. Note:
                // the C# Files-node path ("dir\<Files>") never matches a
                // directory name, so a <Files> selection lists nothing —
                // shipped behavior preserved.
                let lower_path = bsa_browser::archive_nodes::sub_tree_path(
                    &self.tree_roots[*root],
                    chain,
                    is_files,
                )
                .to_lowercase();
                if let Some(idx) = self.archive_index_of(&self.tree_roots[*root].file_path) {
                    for x in &self.archives[idx].files {
                        let path = x.full_path.to_lowercase().replace('/', "\\");
                        let keep = if is_files {
                            // Port of Path.GetDirectoryName(path) == lowerPath
                            match path.rfind('\\') {
                                Some(pos) => path[..pos] == lower_path,
                                None => false,
                            }
                        } else {
                            path.starts_with(&format!("{}\\", lower_path))
                        };
                        if keep {
                            files.push(x.clone());
                        }
                    }
                }
            }
        }
        self.node_files = files;

        // Port of the per-root SortingConfig bookkeeping.
        let sorter = sorting::SortingConfig {
            descending: self.settings.sort_desc,
            order: match self.settings.sort_type {
                settings::ArchiveFileSortOrder::FilePath => sorting::SortOrder::FilePath,
                settings::ArchiveFileSortOrder::FileSize => sorting::SortOrder::FileSize,
                settings::ArchiveFileSortOrder::Archive => sorting::SortOrder::Archive,
                settings::ArchiveFileSortOrder::Extra => sorting::SortOrder::Extra,
            },
        };
        let root_idx = match &sel {
            NodeSelection::All => 0,
            NodeSelection::Root(i) => *i,
            NodeSelection::Directory { root, .. } | NodeSelection::FilesNode { root, .. } => *root,
        };
        if let Some(root_node) = self.tree_roots.get_mut(root_idx) {
            let update = root_node.node_type
                == bsa_browser::archive_nodes::ArchiveNodeTreeType::All
                || root_node.sorting_config.as_ref() != Some(&sorter);
            if update {
                root_node.sorting_config = Some(sorter);
            }
        }

        self.selected_node = Some(sel);
        self.selected_file = None;
    }

    /// Port of `CloseArchive`.
    fn close_archive(&mut self, root_index: usize) {
        // Clear the list when the closed node (or a node under it) was selected.
        let selected_gone = match &self.selected_node {
            Some(NodeSelection::Root(i)) => *i == root_index,
            Some(NodeSelection::Directory { root, .. })
            | Some(NodeSelection::FilesNode { root, .. }) => *root == root_index,
            _ => false,
        };
        if selected_gone {
            self.node_files.clear();
            self.selected_file = None;
            self.selected_files.clear();
            self.selection_anchor = None;
            self.selected_node = None;
        }

        let path = self.tree_roots[root_index].file_path.clone();
        if let Some(idx) = self.archive_index_of(&path) {
            self.archives.remove(idx);
        }
        self.tree_roots.remove(root_index);
    }

    /// Port of `CloseArchives(loadedOnly)`.
    fn close_archives(&mut self, loaded_only: bool) {
        // C#: if (!loadedOnly || SelectedArchiveNode.Loaded) ClearList()
        if !loaded_only || self.selected_node.is_some() {
            self.node_files.clear();
            self.selected_file = None;
            self.selected_files.clear();
            self.selection_anchor = None;
        }
        self.selected_node = None;

        // Remove archive roots backwards, stopping before the All node.
        let mut i = self.tree_roots.len();
        while i > 1 {
            i -= 1;
            if loaded_only && !self.tree_roots[i].loaded {
                continue;
            }
            let path = self.tree_roots[i].file_path.clone();
            if let Some(idx) = self.archive_index_of(&path) {
                self.archives.remove(idx);
            }
            self.tree_roots.remove(i);
        }
        self.expanded.clear();
    }

    /// Port of `AddRememberedArchivesToList` — remembered archives are added
    /// as unloaded nodes.
    fn add_remembered_archives_to_list(&mut self) {
        if !self.settings.remember_archives {
            return;
        }
        for archive_path in self.settings.remembered_archives.clone() {
            if archive_path.is_empty() {
                continue;
            }
            let filename =
                sharp_bsa_ba2::utils::path_utils::file_name_without_extension(&archive_path);
            let name = format!(
                "{}{}",
                filename,
                bsa_browser::archive_nodes::detect_game(&archive_path)
            );
            let mut node = bsa_browser::archive_nodes::ArchiveNodeTree::new(
                bsa_browser::archive_nodes::ArchiveNodeTreeType::Archive,
                None,
                name,
                archive_path.clone(),
                false,
            );
            node.tool_tip_text = format!("Path: {}\nSize: Unloaded", archive_path);
            self.tree_roots.push(node);
        }
    }

    /// Port of `DoSearch`: orders `SelectedNodeFiles` with the sorter, then
    /// applies the search filter (regex or wildcard).
    fn visible_files(&self) -> Vec<sharp_bsa_ba2::ArchiveEntry> {
        #[cfg(debug_assertions)]
        {
            let mut files = self.visible_files_inner();
            self.apply_debug_texture_filter(&mut files);
            files
        }
        #[cfg(not(debug_assertions))]
        {
            self.visible_files_inner()
        }
    }

    fn visible_files_inner(&self) -> Vec<sharp_bsa_ba2::ArchiveEntry> {
        let cfg = sorting::SortingConfig {
            descending: self.settings.sort_desc,
            order: match self.settings.sort_type {
                settings::ArchiveFileSortOrder::FilePath => sorting::SortOrder::FilePath,
                settings::ArchiveFileSortOrder::FileSize => sorting::SortOrder::FileSize,
                settings::ArchiveFileSortOrder::Archive => sorting::SortOrder::Archive,
                settings::ArchiveFileSortOrder::Extra => sorting::SortOrder::Extra,
            },
        };
        let mut files = self.node_files.clone();
        files.sort_by(|a, b| sorting::ArchiveFileSorter::compare(&cfg, a, b));

        if self.filter.is_empty() {
            return files;
        }
        if self.settings.search_use_regex {
            match regex::RegexBuilder::new(&self.filter)
                .case_insensitive(true)
                .build()
            {
                Ok(re) => files
                    .into_iter()
                    .filter(|f| re.is_match(&f.full_path))
                    .collect(),
                Err(_) => Vec::new(),
            }
        } else {
            let pattern = search::WildcardPattern::new(
                &format!("*{}*", self.filter),
                search::WildcardOptions::IGNORE_CASE,
            );
            files
                .into_iter()
                .filter(|f| pattern.is_match(&f.full_path))
                .collect()
        }
    }

    /// Port of `Common.ExtractFiles` (gui path): starts an ExtractOperation.
    fn extract_files(
        &mut self,
        files: Vec<sharp_bsa_ba2::ArchiveEntry>,
        use_folder_path: bool,
        destination: String,
    ) {
        if files.is_empty() {
            return;
        }

        self.extract_files_inner(files, use_folder_path, destination);
    }

    /// Port of `Common.CheckAndHandleUnsupportedTextures` — stash the batch
    /// and ask while unsupported textures are present.
    fn extract_files_inner(
        &mut self,
        files: Vec<sharp_bsa_ba2::ArchiveEntry>,
        use_folder_path: bool,
        destination: String,
    ) {
        let unsupported: Vec<(String, u8)> = files
            .iter()
            .filter(|e| e.kind_is_ba2_texture() && !e.is_format_supported())
            .map(|e| match &e.kind {
                sharp_bsa_ba2::EntryKind::Ba2Texture { format, .. } => (e.full_path.clone(), *format),
                _ => (e.full_path.clone(), 0),
            })
            .collect();

        if !unsupported.is_empty() {
            self.pending_extract = Some((files, use_folder_path, destination));
            self.dialogs.modal = Some(dialogs::Modal::UnsupportedTextures(
                dialogs::UnsupportedTexturesState {
                    entries: unsupported,
                    show_list: false,
                },
            ));
            return;
        }

        self.start_extract_op(files, use_folder_path, destination);
    }

    fn start_extract_op(
        &mut self,
        files: Vec<sharp_bsa_ba2::ArchiveEntry>,
        use_folder_path: bool,
        destination: String,
    ) {
        if files.is_empty() {
            self.status = "Nothing to extract.".to_string();
            return;
        }
        let op = extract::ExtractOperation::new(
            &destination,
            files,
            use_folder_path,
            common::SIMULATE,
        );
        self.extraction = Some(RunningExtraction {
            handle: op.start(),
            description: String::new(),
            footer: String::new(),
            progress: 0.0,
        });
        self.settings.last_unpack_path = destination;
        self.settings.save();
    }

    /// Runs after the unsupported-textures dialog is answered (port of the
    /// Skip / ExtractWithoutHeader branches).
    fn resume_pending_extract(&mut self, result: dialogs::UnsupportedTextureResult) {
        if let Some((files, use_folder_path, destination)) = self.pending_extract.take() {
            match result {
                dialogs::UnsupportedTextureResult::Skip => {
                    let filtered: Vec<sharp_bsa_ba2::ArchiveEntry> = files
                        .into_iter()
                        .filter(|e| !(e.kind_is_ba2_texture() && !e.is_format_supported()))
                        .collect();
                    self.start_extract_op(filtered, use_folder_path, destination);
                }
                dialogs::UnsupportedTextureResult::ExtractWithoutHeader => {
                    let mut files = files;
                    for entry in &mut files {
                        if entry.kind_is_ba2_texture() && !entry.is_format_supported() {
                            entry.set_generate_texture_header(false);
                        }
                    }
                    self.start_extract_op(files, use_folder_path, destination);
                }
                dialogs::UnsupportedTextureResult::Cancel => {
                    self.status = "Extraction canceled.".to_string();
                }
            }
        }
    }

    /// Opens archives forwarded by a second instance (port of the IPC file
    /// watcher in Program.Main).
    fn poll_incoming_args(&mut self) {
        let mut forwarded: Vec<PathBuf> = Vec::new();
        if let Some(rx) = &self.incoming_args {
            while let Ok(args) = rx.try_recv() {
                for arg in args {
                    if platform::is_supported_file(&arg) {
                        forwarded.push(PathBuf::from(arg));
                    }
                }
            }
        }
        for path in forwarded {
            self.open_archive(path);
        }
    }

    /// Port of `File_DragDrop` / the DragOver visual: overlay while hovering,
    /// validation + open on drop.
    fn draw_drag_drop(&mut self, ctx: &egui::Context) {
        // Drop overlay
        let hovered = ctx.input(|i| !i.raw.hovered_files.is_empty());
        if hovered {
            let screen = ctx.screen_rect();
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("drag_overlay"),
            ));
            painter.rect_filled(screen, 0.0, egui::Color32::from_black_alpha(100));
            painter.rect_stroke(screen, 0.0, egui::Stroke::new(3.0_f32, egui::Color32::WHITE), egui::StrokeKind::Outside);
            painter.text(
                screen.center(),
                egui::Align2::CENTER_CENTER,
                "Drop archives to open",
                egui::FontId::proportional(24.0),
                egui::Color32::WHITE,
            );
        }

        let dropped: Vec<egui::DroppedFile> =
            ctx.input(|i| i.raw.dropped_files.clone());
        if dropped.is_empty() {
            return;
        }
        let files: Vec<String> = dropped
            .iter()
            .filter_map(|f| f.path.as_ref().map(|p| p.to_string_lossy().into_owned()))
            .collect();
        if files.is_empty() {
            return;
        }

        // Port of: all files from the temp dir are ignored (dragging preview
        // extractions back in).
        if platform::all_in_temp_path(&files) {
            return;
        }

        // Port of the unsupported-format message.
        let unsupported = platform::unsupported_extensions(&files);
        if !unsupported.is_empty() {
            self.dialogs.show_message(format!(
                "One or more files not supported, only opening supported.\n\nUnsupported format(s): {}",
                unsupported.join(", ")
            ));
            return;
        }

        for path in files
            .iter()
            .filter(|f| platform::is_supported_file(f))
            .map(PathBuf::from)
        {
            self.open_archive(path);
        }
    }

    /// Port of `AddToRecentFiles` — call after a successful open.
    fn add_to_recent_files(&mut self, path: &PathBuf) {
        platform::add_to_recent_files(
            &mut self.settings.recent_files,
            &path.to_string_lossy(),
            self.settings.recent_files_max_files,
        );
        self.settings.save();
    }

    /// Port of `checkForUpdateMenuItem_Click` → `IsUpdateAvailable`: fetches
    /// the VERSION file (cache-buster appended like the C#) and compares it
    /// against the local version. Runs on a background thread.
    fn begin_update_check(&mut self) {
        let (tx, rx) = std::sync::mpsc::channel::<Result<bool, String>>();
        self.pending_update = Some(rx);
        std::thread::spawn(move || {
            let result = (|| -> Result<bool, String> {
                let nocache = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis())
                    .unwrap_or(0);
                let url = format!(
                    "https://raw.githubusercontent.com/AlexxEG/BSA_Browser/master/VERSION?nocache={}",
                    nocache
                );
                let body = ureq::get(&url)
                    .call()
                    .map_err(|e| e.to_string())?
                    .into_string()
                    .map_err(|e| e.to_string())?;
                let online = parse_version(body.trim());
                let local = parse_version(bsa_browser::APP_VERSION);
                Ok(local < online)
            })();
            let _ = tx.send(result);
        });
    }

    /// Polls the background update check and shows the C# message boxes.
    fn poll_pending_update(&mut self) {
        let done = match &self.pending_update {
            Some(rx) => match rx.try_recv() {
                Ok(Ok(available)) => {
                    if available {
                        self.update_marker = true;
                        self.pending_confirm = Some(ConfirmAction::OpenUpdatePage);
                        self.dialogs.show_confirm(
                            "Update available!\n\nDo you want to open the BSA Browser NexusMods page?",
                        );
                    } else {
                        self.dialogs
                            .show_message("You have the latest version.");
                    }
                    true
                }
                Ok(Err(message)) => {
                    self.dialogs.show_message(format!(
                        "Error checking for update.\n\nException: {}",
                        message
                    ));
                    true
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => false,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => true,
            },
            None => false,
        };
        if done {
            self.pending_update = None;
        }
    }

    /// Applies dialog results (confirm answers, Options OK, texture choice).
    fn poll_dialogs(&mut self) {
        // Confirm answers
        if let Some(answer) = self.dialogs.take_confirm_answer() {
            if let Some(action) = self.pending_confirm.take() {
                match action {
                    ConfirmAction::OpenArchiveAnyway(path) => {
                        if answer {
                            self.open_archive_anyway(path);
                        }
                    }
                    ConfirmAction::OpenUpdatePage => {
                        if answer {
                            platform::open_url(
                                "https://www.nexusmods.com/skyrimspecialedition/mods/1756",
                            );
                        }
                    }
                    ConfirmAction::EmptyRecentList => {
                        if answer {
                            self.settings.recent_files.clear();
                            self.settings.save();
                        }
                    }
                    ConfirmAction::CreateQuickExtractDir(path, files) => {
                        if answer {
                            if let Err(e) = std::fs::create_dir_all(&path.path) {
                                self.error = Some(e.to_string());
                                return;
                            }
                            self.begin_extract_files(files, path.use_folder_path);
                        }
                    }
                }
            }
        }

        // Options OK
        if let Some(state) = self.dialogs.applied_options.take() {
            state.save_into(&mut self.settings);
            self.settings.save();
            self.status = "Settings saved.".to_string();
        }

        // Port of extractArchivesMenuItem_Click: OK → flatten the selected
        // archives' files and extract with folder paths (ExtractFilesTo(true,
        // true, files)). Cancel extracts nothing.
        if let Some(selected) = self.dialogs.extract_archives_result.take() {
            // dialog.Selected.SelectMany(x => x.Files) — selected indices map
            // onto the LOADED archive nodes in tree order.
            let loaded: Vec<usize> = self
                .tree_roots
                .iter()
                .enumerate()
                .skip(1)
                .filter(|(_, n)| n.loaded)
                .map(|(i, _)| i)
                .collect();
            let mut files: Vec<sharp_bsa_ba2::ArchiveEntry> = Vec::new();
            for &i in &selected {
                if let Some(&root_idx) = loaded.get(i) {
                    if let Some(aidx) = self.archive_index_of(&self.tree_roots[root_idx].file_path)
                    {
                        files.extend(self.archives[aidx].files.iter().cloned());
                    }
                }
            }
            self.begin_extract_files(files, true);
        }

        // Unsupported textures choice
        if let Some(result) = dialogs::take_unsupported_result() {
            self.resume_pending_extract(result);
        }
    }

    fn poll_extraction(&mut self) {
        let mut done = false;
        let report_archive_name = self
            .selected_archive_index()
            .map(|i| self.archives[i].file_name())
            .unwrap_or_default();
        if let Some(run) = &mut self.extraction {
            while let Some(event) = run.handle.try_recv() {
                match event {
                    extract::ExtractEvent::StateChange { file_name, count, files_total } => {
                        run.description = format!(
                            "{}\n{}",
                            file_name,
                            common::format_time_remaining(0)
                        );
                        run.footer = format!("({}/{})", count, files_total);
                    }
                    extract::ExtractEvent::ProgressPercentageUpdate { progress_percentage, remaining_estimate_ms } => {
                        run.progress = progress_percentage as f32 / 100.0;
                        let first_line = run
                            .description
                            .split('\n')
                            .next()
                            .unwrap_or("")
                            .to_string();
                        run.description = format!(
                            "{}\n{}",
                            first_line,
                            common::format_time_remaining(remaining_estimate_ms)
                        );
                    }
                    extract::ExtractEvent::Error { .. } => {}
                    extract::ExtractEvent::Completed { successful, exceptions } => {
                        // Port of ExtractOperation_Completed: write _report.txt
                        if !exceptions.is_empty() {
                            let folder = self
                                .settings
                                .last_unpack_path
                                .clone();
                            if !folder.is_empty() {
                                let mut sb = String::new();
                                sb.push_str(&format!(
                                    "{} - RetrieveRealSize: {}\n\n",
                                    &report_archive_name,
                                    self.settings.retrieve_real_size
                                ));
                                for (path, message) in &exceptions {
                                    sb.push_str(&format!("{}\n{}\n\n", path, message));
                                }
                                let _ = std::fs::write(
                                    std::path::Path::new(&folder).join("_report.txt"),
                                    sb,
                                );
                                self.status = format!(
                                    "{} file(s) failed to extract. See _report.txt in destination.",
                                    exceptions.len()
                                );
                            }
                        } else {
                            self.status = format!("Extracted {} file(s).", successful);
                        }
                        done = true;
                    }
                    extract::ExtractEvent::Cancelled => {
                        self.status = "Extraction canceled.".to_string();
                        done = true;
                    }
                }
            }
        }
        if done {
            self.extraction = None;
        }
    }

    fn format_size(bytes: u32) -> String {
        sharp_bsa_ba2::archive_entry::format_bytes(bytes as i64)
    }

    /// Port of `OpeningSpeedAverage_Click`: opens a file dialog, then opens
    /// the picked archive 40 times, printing each elapsed ms and the average.
    #[cfg(debug_assertions)]
    fn debug_opening_speed_average(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Bethesda Archive", &["bsa", "ba2", "dat", "snd", "sav"])
            .pick_file()
        else {
            return;
        };
        let path_str = path.to_string_lossy().into_owned();
        let mut skipped = 0;
        let mut results: Vec<u128> = Vec::new();
        for count in 0..40 {
            let start = std::time::Instant::now();
            let extension = path
                .extension()
                .map(|e| e.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            let opened = match extension.as_str() {
                "bsa" | "dat" => {
                    // Port of the IsSupportedVersion goto-default quirk.
                    if !sharp_bsa_ba2::bsa::is_supported_version(&path).unwrap_or(false) {
                        skipped += 1;
                        false
                    } else {
                        sharp_bsa_ba2::Archive::open_with(
                            &path,
                            self.settings.encoding(),
                            self.settings.retrieve_real_size,
                            self.settings.match_last_write_time,
                        )
                        .is_ok()
                    }
                }
                "snd" | "sav" | "ba2" => sharp_bsa_ba2::Archive::open_with(
                    &path,
                    self.settings.encoding(),
                    self.settings.retrieve_real_size,
                    self.settings.match_last_write_time,
                )
                .is_ok(),
                _ => {
                    skipped += 1;
                    false
                }
            };
            if !opened && extension != "bsa" && extension != "dat" && extension != "snd"
                && extension != "sav" && extension != "ba2"
            {
                // counted above
            }
            let elapsed = start.elapsed().as_millis();
            results.push(elapsed);
            println!("{} - {}ms", count, elapsed);
        }
        let sum: u128 = results.iter().sum();
        println!(
            "Average: {}ms. {} skipped.",
            sum / results.len() as u128,
            skipped
        );
        let _ = path_str;
    }

    /// Port of `ExtractionSpeedAverage_Click`: reads the single selected
    /// entry 1000 times and prints the average.
    #[cfg(debug_assertions)]
    fn debug_extraction_speed_average(&mut self) {
        if self.selected_files.is_empty() {
            return;
        }
        if self.selected_files.len() > 1 {
            self.dialogs.show_message("Can only test one file at a time");
            return;
        }
        let index = *self.selected_files.iter().next().unwrap();
        let Some(entry) = self.visible_cache.get(index).cloned() else {
            return;
        };
        let mut results: Vec<u128> = Vec::new();
        for _ in 0..1000 {
            let start = std::time::Instant::now();
            let _ = entry.get_data_stream_owned();
            results.push(start.elapsed().as_millis());
        }
        let sum: u128 = results.iter().sum();
        println!("Average: {}ms", sum / results.len() as u128);
    }

    /// Port of `ExtractionSpeedAverageFiles_Click` (single-threaded) and
    /// `ExtractionSpeedAverageFilesMultiThreaded_Click` (4 chunks in
    /// threads): 50 runs over the visible files, per-run console lines and a
    /// final MessageBox with the average. The C# shares one reader per
    /// archive per task via SharedExtractParams; this port gives each
    /// thread its own reader (same observable output).
    #[cfg(debug_assertions)]
    fn debug_extraction_speed_files(&mut self, multi_threaded: bool) {
        if multi_threaded && self.visible_cache.is_empty() {
            return;
        }
        if !multi_threaded && self.selected_node.is_none() {
            return;
        }
        let visible = self.visible_cache.clone();
        let mut results: Vec<u128> = Vec::new();
        for count in 1..=50 {
            let start = std::time::Instant::now();
            if multi_threaded {
                // VisibleFiles.Split(4): quarter chunks.
                let chunk = visible.len().div_ceil(4);
                let chunks: Vec<&[sharp_bsa_ba2::ArchiveEntry]> =
                    visible.chunks(chunk.max(1)).collect();
                let handles: Vec<_> = chunks
                    .into_iter()
                    .map(|files| {
                        let files = files.to_vec();
                        std::thread::spawn(move || {
                            for file in &files {
                                let _ = file.get_data_stream_owned();
                            }
                        })
                    })
                    .collect();
                for handle in handles {
                    let _ = handle.join();
                }
            } else {
                for file in &visible {
                    let _ = file.get_data_stream_owned();
                }
            }
            results.push(start.elapsed().as_millis());
            let sum: u128 = results.iter().sum();
            println!("{} - Average: {}ms", count, sum / results.len() as u128);
        }
        let sum: u128 = results.iter().sum();
        self.dialogs
            .show_message(format!("Average: {}ms", sum / results.len() as u128));
    }

    /// Port of `CheckTextureFormats_Click`.
    #[cfg(debug_assertions)]
    fn debug_check_texture_formats(&mut self) {
        let start = std::time::Instant::now();
        let mut checked = 0usize;
        let mut unsupported = 0usize;
        for entry in &self.visible_cache {
            if entry.kind_is_ba2_texture() {
                checked += 1;
                if !entry.is_format_supported() {
                    unsupported += 1;
                }
            }
        }
        self.dialogs.show_message(format!(
            "Checked {} textures in {}ms, {} unsupported textures.",
            checked,
            start.elapsed().as_millis(),
            unsupported
        ));
    }

    /// Port of `ShowProgressForm_Click`: a separate always-on-top window
    /// (egui deferred viewport) with a progress bar and a Cancel button,
    /// driven by a background thread ticking 0..10 (one second apart).
    #[cfg(debug_assertions)]
    fn debug_show_progress_form(&mut self) {
        if self.progress_demo.is_some() {
            return;
        }
        let demo = std::sync::Arc::new(ProgressDemo::default());
        let thread_demo = demo.clone();
        std::thread::spawn(move || {
            for i in 0..10 {
                if thread_demo.canceled() {
                    break;
                }
                thread_demo.set_progress(i as f32 / 10.0 * 100.0);
                std::thread::sleep(std::time::Duration::from_secs(1));
                if thread_demo.canceled() {
                    break;
                }
            }
            thread_demo.set_progress(100.0);
            thread_demo.set_done();
        });
        self.progress_demo = Some(demo);
    }

    /// Port of `BenchmarkDoSearch_Click`: rebuilds the visible list 100
    /// times and reports avg/max/min/total.
    #[cfg(debug_assertions)]
    fn debug_benchmark_do_search(&mut self) {
        let mut elapsed: Vec<u128> = Vec::new();
        for _ in 0..100 {
            let start = std::time::Instant::now();
            let _ = self.visible_files();
            elapsed.push(start.elapsed().as_micros());
        }
        let sum: u128 = elapsed.iter().sum();
        self.dialogs.show_message(format!(
            "Average: {}ms\nMax: {}ms\nMin: {}ms\nTotal: {}ms",
            sum / 100,
            elapsed.iter().max().unwrap_or(&0) / 1000,
            elapsed.iter().min().unwrap_or(&0) / 1000,
            sum / 1000
        ));
    }

    /// Port of `CopyTextureFormats_Click`: one DXGI format name per visible
    /// texture entry, copied to the clipboard.
    #[cfg(debug_assertions)]
    fn debug_copy_texture_formats(&mut self) {
        let mut builder = String::new();
        for entry in &self.visible_cache {
            if let sharp_bsa_ba2::archive_entry::EntryKind::Ba2Texture { format, .. } =
                &entry.kind
            {
                // Port of Enum.Parse(typeof(DXGI_FORMAT), fe.format.ToString()):
                // undefined values throw and are swallowed by the C# catch.
                if let Some(name) = sharp_bsa_ba2::ba2::dds::dxgi_format_full_name(*format) {
                    builder.push_str(name);
                    builder.push('\n');
                }
            }
        }
        self.egui_ctx.copy_text(builder);
    }

    /// Port of `ExtractFilesFromFilelist_Click` — including the hardcoded
    /// `E:\Projects\BSA Browser\Verify\filelist.txt` path (quirk).
    #[cfg(debug_assertions)]
    fn debug_extract_files_from_filelist(&mut self) {
        let files = match std::fs::read_to_string("E:\\Projects\\BSA Browser\\Verify\\filelist.txt")
        {
            Ok(content) => content
                .lines()
                .map(|l| l.to_string())
                .collect::<Vec<String>>(),
            Err(e) => {
                println!("{}", e);
                return;
            }
        };
        let Some(folder) = rfd::FileDialog::new().pick_folder() else {
            return;
        };
        let mut count = 0usize;
        for file in &files {
            let entry = self
                .visible_cache
                .iter()
                .find(|x| x.full_path.eq_ignore_ascii_case(file));
            match entry {
                Some(entry) => {
                    let mut entry = entry.clone();
                    if let Ok(mut reader) = sharp_bsa_ba2::BinaryReader::new(
                        &entry.archive.full_path,
                        entry.archive.encoding,
                    ) {
                        let _ = entry.extract(
                            &mut reader,
                            &folder.to_string_lossy(),
                            true,
                        );
                    }
                    count += 1;
                    println!("Extracted file {} of {}...", count, files.len());
                }
                None => {
                    println!("Didn't find {}", file);
                }
            }
        }
        self.dialogs.show_message("Done");
    }

    /// Port of `GetArchive2SurfaceFlags_Click` — including the hardcoded
    /// `E:\Projects\BSA Browser\\Verify\\Archive2` base path (quirk).
    #[cfg(debug_assertions)]
    fn debug_get_surface_flags(&mut self) {
        let base_path = "E:\\Projects\\BSA Browser\\Verify\\Archive2";
        for entry in &self.visible_cache {
            let full_path = format!("{}/{}", base_path, entry.full_path);
            match std::fs::File::open(&full_path) {
                Ok(mut fs) => {
                    use std::io::{Read, Seek, SeekFrom};
                    if fs.seek(SeekFrom::Start(108)).is_ok() {
                        let mut bytes = [0u8; 4];
                        if fs.read_exact(&mut bytes).is_ok() {
                            let dw_surface_flags = i32::from_le_bytes(bytes);
                            println!(
                                "{} dwSurfaceFlags: {:X}",
                                sharp_bsa_ba2::utils::path_utils::file_name(&full_path),
                                dw_surface_flags
                            );
                        }
                    }
                }
                Err(e) => {
                    println!("{}", e);
                    return;
                }
            }
        }
    }

    /// Port of `GetTexturesWithMipMaps_Click`: all texture entries across
    /// every loaded archive with isCubemap == 1 && numMips > 1.
    #[cfg(debug_assertions)]
    fn debug_get_mipmaps_cubemaps(&mut self) {
        let mut matches: Vec<String> = Vec::new();
        for archive in &self.archives {
            for entry in &archive.files {
                if let sharp_bsa_ba2::archive_entry::EntryKind::Ba2Texture {
                    num_mips,
                    is_cubemap,
                    ..
                } = &entry.kind
                {
                    if *is_cubemap == 1 && *num_mips > 1 {
                        matches.push(entry.full_path.clone());
                    }
                }
            }
        }
        self.dialogs.show_message(format!(
            "Found {} textures with > 1 mip maps and cubemap.",
            matches.len()
        ));
        for path in &matches {
            println!("{}", path);
        }
    }
}

/// Shared state of the DEBUG `ShowProgressForm` demo.
#[cfg(debug_assertions)]
#[derive(Default)]
pub struct ProgressDemo {
    inner: std::sync::Mutex<ProgressDemoInner>,
}

#[cfg(debug_assertions)]
#[derive(Default)]
struct ProgressDemoInner {
    progress: f32,
    done: bool,
    canceled: bool,
}

#[cfg(debug_assertions)]
impl ProgressDemo {
    fn set_progress(&self, value: f32) {
        self.inner.lock().unwrap().progress = value;
    }
    fn set_done(&self) {
        self.inner.lock().unwrap().done = true;
    }
    fn canceled(&self) -> bool {
        self.inner.lock().unwrap().canceled
    }
    fn cancel(&self) {
        self.inner.lock().unwrap().canceled = true;
    }
    fn state(&self) -> (f32, bool) {
        let g = self.inner.lock().unwrap();
        (g.progress, g.done)
    }
}

impl eframe::App for BrowserApp {
    /// Port of `WindowStates.Save(this)` called from FormClosing: only the
    /// size/position of a Normal window is recorded; maximized windows keep
    /// their stored bounds.
    fn on_exit(&mut self) {
        // Port of FormClosing: store opened archives if the setting is
        // enabled (all archive nodes, loaded or remembered).
        self.settings.remembered_archives.clear();
        if self.settings.remember_archives {
            for node in self.tree_roots.iter().skip(1) {
                self.settings
                    .remembered_archives
                    .push(node.file_path.clone());
            }
        }

        let ctx = self.egui_ctx.clone();
        let (inner_rect, maximized) = ctx.input(|i| {
            let vp = i.viewport();
            (vp.inner_rect, vp.maximized.unwrap_or(false))
        });

        let key = "BSABrowser";
        if !self.settings.window_states.contains(key) {
            self.settings.window_states.set_state(
                key,
                settings::WindowState {
                    x: 0,
                    y: 0,
                    width: 0,
                    height: 0,
                    state: 0,
                    column_widths: Default::default(),
                },
            );
        }
        let ws = self.settings.window_states.get_mut(key).unwrap();

        ws.state = if maximized { 2 } else { 0 };
        if let Some(rect) = inner_rect {
            if !maximized {
                ws.x = rect.min.x as i32;
                ws.y = rect.min.y as i32;
                ws.width = rect.width() as i32;
                ws.height = rect.height() as i32;
            }
        }

        self.settings.save();
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        #[cfg(debug_assertions)]
        self.draw_progress_demo(ctx);
        self.poll_pending_opens();
        self.poll_pending_update();
        self.poll_pending_drag();
        self.poll_extraction();
        self.poll_incoming_args();

        // First-frame startup: command line archives + settings-reset notice.
        if !self.startup_archives.is_empty() {
            let paths = std::mem::take(&mut self.startup_archives);
            for path in paths {
                self.open_archive(path);
            }
        }
        if self.settings_reset_notice {
            self.settings_reset_notice = false;
            self.dialogs
                .show_message("Settings was reset to default.");
        }

        self.draw_drag_drop(ctx);

        self.draw_menu_bar(ctx);
        self.draw_toolbar(ctx);

        if let Some(err) = &self.error {
            egui::TopBottomPanel::bottom("error_bar").show(ctx, |ui| {
                ui.colored_label(egui::Color32::RED, err);
            });
        }

        // Progress strip (ports ProgressWindow; the dialog form comes later).
        if let Some(run) = &self.extraction {
            egui::TopBottomPanel::bottom("progress_strip").show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.add(egui::ProgressBar::new(run.progress).show_percentage());
                    ui.label(&run.footer);
                    if ui.button("Cancel").clicked() {
                        run.handle.cancel();
                    }
                });
                if !run.description.is_empty() {
                    ui.label(&run.description);
                }
            });
        }

        egui::TopBottomPanel::bottom("status_bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(&self.status);
                if let Some(idx) = self.selected_archive_index() {
                    let archive = &self.archives[idx];
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(format!(
                            "{}: {} files",
                            archive.file_name(),
                            archive.file_count
                        ));
                    });
                }
            });
        });

        match (&self.view, self.compare_view.is_some()) {
            (View::Compare, true) => self.draw_compare_view(ctx),
            _ => match self.tree_roots.len() > 1 {
                true => self.draw_browser_panes(ctx),
                false => {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        ui.centered_and_justified(|ui| {
                            ui.label("Open a .bsa / .ba2 / .dat archive to browse it.");
                        });
                    });
                }
            },
        }

        self.draw_compare_entry_window(ctx);
        self.previews.render(ctx);
        self.poll_dialogs();
        self.dialogs.draw(ctx);
    }

}

impl BrowserApp {
    fn draw_menu_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("menu_bar").show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                ui.menu_button("File", |ui| {
                    if ui.button("Open Archive...").clicked() {
                        ui.close_menu();
                        self.browse_for_archive();
                    }
                    // Port of closeSelectedArchiveMenuItem / closeAllArchivesMenuItem.
                    // C# quirk: closeSelected is enabled whenever the selected
                    // node is not the All node — including when nothing is
                    // selected (null != All evaluates true); the click handler
                    // guards.
                    if ui
                        .add_enabled(
                            self.selected_node.as_ref() != Some(&NodeSelection::All),
                            egui::Button::new("Close Selected Archive"),
                        )
                        .clicked()
                    {
                        ui.close_menu();
                        if let Some(sel) = self.selected_node.clone() {
                            if sel != NodeSelection::All {
                                match sel {
                                    NodeSelection::Root(i) => self.close_archive(i),
                                    NodeSelection::Directory { root, .. }
                                    | NodeSelection::FilesNode { root, .. } => {
                                        self.close_archive(root)
                                    }
                                    NodeSelection::All => {}
                                }
                                self.status = "Ready.".to_string();
                            }
                        }
                    }
                    if ui
                        .add_enabled(
                            self.tree_roots.len() > 1,
                            egui::Button::new("Close All Archives"),
                        )
                        .clicked()
                    {
                        ui.close_menu();
                        self.close_archives(false);
                        self.status = "Ready.".to_string();
                    }
                    ui.separator();
                    // Port of extractArchivesMenuItem (File → Extract
                    // Archives...), enabled while an archive is loaded.
                    if ui
                        .add_enabled(
                            self.tree_roots.iter().skip(1).any(|n| n.loaded),
                            egui::Button::new("Extract Archives..."),
                        )
                        .clicked()
                    {
                        ui.close_menu();
                        // Port of extractArchivesMenuItem_Click: all loaded
                        // archive nodes (roots.Skip(1).Where(x => x.Loaded)).
                        let names: Vec<String> = self
                            .tree_roots
                            .iter()
                            .skip(1)
                            .filter(|n| n.loaded)
                            .map(|n| {
                                std::path::Path::new(&n.file_path)
                                    .file_name()
                                    .map(|f| f.to_string_lossy().into_owned())
                                    .unwrap_or_else(|| n.file_path.clone())
                            })
                            .collect();
                        self.dialogs.modal = Some(dialogs::Modal::ExtractArchives(
                            dialogs::ExtractArchivesState::new(names),
                        ));
                    }
                    ui.separator();
                    ui.menu_button("Recent Files", |ui| {
                        let recent: Vec<String> = self.settings.recent_files.clone();
                        if recent.is_empty() {
                            ui.add_enabled(false, egui::Button::new("(empty)"));
                        } else {
                            for file in recent {
                                if ui.button(&file).clicked() {
                                    ui.close_menu();
                                    let path = PathBuf::from(&file);
                                    if path.exists() {
                                        self.open_archive(path);
                                    } else {
                                        self.dialogs.show_message(format!(
                                            "File not found:\n{}",
                                            file
                                        ));
                                    }
                                }
                            }
                            ui.separator();
                            if ui.button("Empty List").clicked() {
                                ui.close_menu();
                                // Port of emptyListMenuItem_Click: Yes/No
                                // "Are you sure?" confirmation first.
                                self.pending_confirm =
                                    Some(ConfirmAction::EmptyRecentList);
                                self.dialogs.show_confirm("Are you sure?");
                            }
                        }
                    });
                    ui.separator();
                    if ui.button("Exit").clicked() {
                        ui.close_menu();
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
                // Port of the Edit menu: Copy (Path / Folder Path / File
                // Name) of the selected file list rows + Select All.
                ui.menu_button("Edit", |ui| {
                    ui.menu_button("Copy", |ui| {
                        if ui.button("Path").clicked() {
                            ui.close_menu();
                            self.copy_selected(CopyWhat::Path);
                        }
                        if ui.button("Folder Path").clicked() {
                            ui.close_menu();
                            self.copy_selected(CopyWhat::FolderPath);
                        }
                        if ui.button("File Name").clicked() {
                            ui.close_menu();
                            self.copy_selected(CopyWhat::FileName);
                        }
                    });
                    if ui.button("Select All").clicked() {
                        ui.close_menu();
                        let n = self.visible_cache.len();
                        self.selected_files = (0..n).collect();
                        self.selection_anchor = None;
                    }
                });
                ui.menu_button("Tools", |ui| {
                    if ui
                        .add_enabled(
                            !self.archives.is_empty() || self.compare_view.is_some(),
                            egui::Button::new("Compare Archives…"),
                        )
                        .clicked()
                    {
                        ui.close_menu();
                        self.enter_compare_view();
                    }
                    if ui.button("Options…").clicked() {
                        ui.close_menu();
                        self.dialogs.show_options(&self.settings);
                    }
                });
                ui.menu_button("Help", |ui| {
                    let label = if self.update_marker {
                        "(!) Check for update"
                    } else {
                        "Check for update"
                    };
                    if ui.button(label).clicked() {
                        ui.close_menu();
                        self.update_marker = false;
                        self.begin_update_check();
                    }
                    ui.separator();
                    if ui.button("GitHub").clicked() {
                        ui.close_menu();
                        platform::open_url("https://github.com/AlexxEG/BSA_Browser");
                    }
                    if ui.button("Discord (Help/Discussion)").clicked() {
                        ui.close_menu();
                        platform::open_url("https://discord.gg/k97ACqK");
                    }
                    if ui.button("Fallout 4 Nexus Page").clicked() {
                        ui.close_menu();
                        platform::open_url("https://www.nexusmods.com/fallout4/mods/17061");
                    }
                    if ui.button("Skyrim SE Nexus Page").clicked() {
                        ui.close_menu();
                        platform::open_url("https://www.nexusmods.com/skyrimspecialedition/mods/1756");
                    }
                    ui.separator();
                    if ui.button("About BSA Browser").clicked() {
                        ui.close_menu();
                        self.dialogs.modal = Some(dialogs::Modal::About(dialogs::AboutState));
                    }
                });
                #[cfg(debug_assertions)]
                self.draw_debug_menu(ui);
            });
        });
    }

    /// Draws the DEBUG `ShowProgressForm` demo as a separate always-on-top
    /// window (egui deferred viewport = the C# ProgressForm window); closes
    /// itself when the background worker finishes or Cancel is clicked.
    #[cfg(debug_assertions)]
    fn draw_progress_demo(&mut self, ctx: &egui::Context) {
        if self.progress_demo.is_none() {
            return;
        }
        let demo = self.progress_demo.clone().unwrap();
        ctx.show_viewport_deferred(
            egui::ViewportId(egui::Id::new("progress_form")),
            egui::ViewportBuilder::default()
                .with_title("ProgressForm")
                .with_always_on_top()
                .with_inner_size([300.0, 100.0]),
            move |ctx, _class| {
                let (progress, done) = demo.state();
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.add(
                        egui::ProgressBar::new(progress / 100.0)
                            .show_percentage(),
                    );
                    if ui.button("Cancel").clicked() {
                        demo.cancel();
                    }
                });
                if done || demo.canceled() && progress >= 100.0 {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                ctx.request_repaint();
            },
        );
        let (_, done) = self.progress_demo.as_ref().unwrap().state();
        if done {
            self.progress_demo = None;
        }
    }

    /// Port of `SetupDebugTools` (`#if DEBUG`): the DEBUG menu with the 12
    /// dev tools, in the C# order.
    #[cfg(debug_assertions)]
    fn draw_debug_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("DEBUG", |ui| {
            if ui.button("Average opening speed of archive").clicked() {
                ui.close_menu();
                self.debug_opening_speed_average();
            }
            if ui.button("Average extraction speed of selected file").clicked() {
                ui.close_menu();
                self.debug_extraction_speed_average();
            }
            if ui.button("Average extraction speed of files").clicked() {
                ui.close_menu();
                self.debug_extraction_speed_files(false);
            }
            if ui
                .button("Average extraction speed of files (multi-threaded)")
                .clicked()
            {
                ui.close_menu();
                self.debug_extraction_speed_files(true);
            }
            if ui.button("Check if all textures formats are supported").clicked() {
                ui.close_menu();
                self.debug_check_texture_formats();
            }
            if ui.button("Show ProgressForm").clicked() {
                ui.close_menu();
                self.debug_show_progress_form();
            }
            if ui.button("Benchmark DoSearch").clicked() {
                ui.close_menu();
                self.debug_benchmark_do_search();
            }
            if ui
                .add(
                    egui::Button::new(if self.filter_one_texture_per_format {
                        "✓ Filter out one BA2 texture per format"
                    } else {
                        "Filter out one BA2 texture per format"
                    }),
                )
                .clicked()
            {
                ui.close_menu();
                // Port of FilterOneTexturePerFormat_Click: toggle + DoSearch
                // (the visible list recomputes via the signature reset).
                self.filter_one_texture_per_format = !self.filter_one_texture_per_format;
                self.visible_sig = None;
            }
            if ui.button("Copy texture formats").clicked() {
                ui.close_menu();
                self.debug_copy_texture_formats();
            }
            if ui.button("Extract files from a filelist").clicked() {
                ui.close_menu();
                self.debug_extract_files_from_filelist();
            }
            if ui
                .button("Get Archive2 dwSurfaceFlags for visible files")
                .clicked()
            {
                ui.close_menu();
                self.debug_get_surface_flags();
            }
            if ui
                .button("Get textures with > 1 mip maps and cubemap")
                .clicked()
            {
                ui.close_menu();
                self.debug_get_mipmaps_cubemaps();
            }
        });
    }

    fn draw_toolbar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button("📂 Open").clicked() {
                    self.browse_for_archive();
                }
                ui.add_enabled_ui(
                    self.selected_node.is_some() && self.extraction.is_none(),
                    |ui| {
                    // Port of btnExtractFiles/btnExtractFolders: both extract
                    // VisibleFiles — folders keeps the directory structure.
                    // Uses the cached visible list (invalidate → recompute
                    // next frame).
                    if ui.button("Extract Files").clicked() {
                        let files = std::mem::take(&mut self.visible_cache);
                        self.visible_sig = None;
                        self.begin_extract_files(files, false);
                    }
                    if ui.button("Extract Folders").clicked() {
                        let files = std::mem::take(&mut self.visible_cache);
                        self.visible_sig = None;
                        self.begin_extract_files(files, true);
                    }
                    let selected = self.selected_file;
                    if ui
                        .add_enabled(selected.is_some(), egui::Button::new("Extract Selected"))
                        .clicked()
                    {
                        let visible = self.visible_files();
                        if let Some(file) = visible.into_iter().nth(selected.unwrap()) {
                            self.begin_extract_files(vec![file], true);
                        }
                    }
                });
                ui.separator();
                let search = ui.add(
                    egui::TextEdit::singleline(&mut self.filter)
                        .hint_text("Search files…")
                        .desired_width(220.0),
                );
                if search.changed() {
                    self.selected_file = None;
                    self.update_search_highlights();
                }
                ui.checkbox(&mut self.settings.search_use_regex, "Regex");
            });
        });
    }

    /// Port of `HighlightContainingSearchResultsAsync` — collects the tree
    /// paths that contain search results. Synchronous here (the C# ran it on
    /// the thread pool); runs only when the search text changed.
    fn update_search_highlights(&mut self) {
        self.paths_with_results.clear();
        if self.filter.is_empty() {
            return;
        }

        // All files of all loaded archives (roots.Skip(1).Where(Loaded)).
        let all_files: Vec<sharp_bsa_ba2::ArchiveEntry> = self
            .tree_roots
            .iter()
            .skip(1)
            .filter(|n| n.loaded)
            .filter_map(|n| self.archive_index_of(&n.file_path))
            .flat_map(|idx| self.archives[idx].files.iter().cloned())
            .collect();

        let matching: Vec<&sharp_bsa_ba2::ArchiveEntry> = if self.settings.search_use_regex {
            match regex::RegexBuilder::new(&self.filter)
                .case_insensitive(true)
                .build()
            {
                Ok(re) => all_files
                    .iter()
                    .filter(|f| re.is_match(&f.full_path))
                    .collect(),
                Err(_) => return,
            }
        } else {
            let pattern = search::WildcardPattern::new(
                &format!("*{}*", self.filter),
                search::WildcardOptions::IGNORE_CASE,
            );
            all_files
                .iter()
                .filter(|f| pattern.is_match(&f.full_path))
                .collect()
        };

        for file in matching {
            // Prepend the archive name so only the node under it gets
            // highlighted (C# uses FileName without extension, lowercased —
            // which can mismatch nodes with a DetectGame suffix; preserved).
            let archive_name = file
                .archive
                .full_path
                .file_stem()
                .map(|s| s.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            // C# splits on Path.DirectorySeparatorChar only (no '/'
            // replacement here, unlike the file filter — quirk preserved).
            let parts: Vec<String> = file
                .full_path
                .to_lowercase()
                .split('\\')
                .map(|s| s.to_string())
                .collect();
            // The file name is the last part; folders are parts[..len-1].
            let folder_count = parts.len().saturating_sub(1);
            self.paths_with_results.insert(archive_name.clone());
            let mut path = archive_name.clone();
            for (index, part) in parts.iter().enumerate() {
                if index == folder_count {
                    // Second to last item: also mark the folder with
                    // "<Files>" appended (C# highlights the <Files> node).
                    self.paths_with_results
                        .insert(format!("{}\\<files>", path));
                    break;
                }
                path = format!(
                    "{}{}{}",
                    path,
                    if path.is_empty() { "" } else { "\\" },
                    part
                );
                self.paths_with_results.insert(path.clone());
            }
        }
    }

    /// Ask for the destination folder, then start the extraction.
    fn begin_extract_files(
        &mut self,
        files: Vec<sharp_bsa_ba2::ArchiveEntry>,
        use_folder_path: bool,
    ) {
        if files.is_empty() {
            return;
        }
        let mut dialog = rfd::FileDialog::new();
        if !self.settings.last_unpack_path.is_empty() {
            dialog = dialog.set_directory(&self.settings.last_unpack_path);
        }
        if let Some(folder) = dialog.pick_folder() {
            let destination = folder.to_string_lossy().into_owned();
            self.extract_files(files, use_folder_path, destination);
        }
    }

    fn draw_browser_panes(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("folder_tree")
            .default_width(240.0)
            .resizable(true)
            .show(ctx, |ui| {
                ui.label("Folders");
                ui.separator();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    // Port of the TreeListView roots: the "All" node first,
                    // then one node per archive (loaded or remembered).
                    self.draw_tree_node(ui, 0, Vec::new());
                    for i in 1..self.tree_roots.len() {
                        self.draw_tree_node(ui, i, Vec::new());
                    }
                });
            });

        egui::CentralPanel::default().show(ctx, |ui| {
            self.draw_file_list(ui);
        });
    }

    /// Port of the TreeListView rows: indent, expand toggle, label click =
    /// select, search highlighting (GrayText + strikeout when a search is
    /// active and the node has no results), tooltips.
    fn draw_tree_node(&mut self, ui: &mut egui::Ui, root: usize, chain: Vec<usize>) {
        let sel = if chain.is_empty() {
            if root == 0 {
                NodeSelection::All
            } else {
                NodeSelection::Root(root)
            }
        } else {
            NodeSelection::Directory {
                root,
                chain: chain.clone(),
            }
        };

        // Snapshot the node info; borrows end before any mutation below.
        let (name, node_type, loaded, should_have_files, tooltip, has_children) = {
            let node = match node_ref(&self.tree_roots, &sel) {
                Some(n) => n,
                None => return,
            };
            (
                node.name.clone(),
                node.node_type,
                node.loaded,
                node.should_have_files_node,
                node.tool_tip_text.clone(),
                !node.sub_nodes.is_empty() || node.should_have_files_node,
            )
        };
        let key = node_key(&sel);

        // Port of FormatCell: All node or no search → normal; in
        // _pathsWithResults → Highlight color; else GrayText + strikeout.
        let search_active = !self.filter.is_empty();
        let tree_path = if chain.is_empty() {
            name.clone()
        } else {
            format!(
                "{}\\{}",
                self.tree_roots[root].name,
                bsa_browser::archive_nodes::sub_tree_path(&self.tree_roots[root], &chain, false)
            )
        };
        let highlighted = search_active
            && node_type != bsa_browser::archive_nodes::ArchiveNodeTreeType::All
            && self.paths_with_results.contains(&tree_path.to_lowercase());

        ui.horizontal_wrapped(|ui| {
            ui.add_space((chain.len() as f32 + if root > 0 { 1.0 } else { 0.0 }) * 14.0);
            // Expand toggle (like the TreeListView [+]/[-] box).
            let expanded = self.expanded.contains(&key);
            if has_children {
                if ui
                    .small_button(if expanded { "-" } else { "+" })
                    .clicked()
                {
                    if expanded {
                        self.expanded.remove(&key);
                    } else {
                        self.expanded.insert(key.clone());
                    }
                }
            } else {
                ui.add_space(22.0);
            }

            let icon = if node_type == bsa_browser::archive_nodes::ArchiveNodeTreeType::All {
                "🌐 "
            } else if !loaded {
                "?. "
            } else if chain.is_empty() {
                "📦 "
            } else {
                "📁 "
            };
            let mut text = egui::RichText::new(format!("{}{}", icon, name));
            if highlighted {
                text = text.color(egui::Color32::from_rgb(0, 120, 215)); // SystemColors.Highlight
            } else if search_active
                && node_type != bsa_browser::archive_nodes::ArchiveNodeTreeType::All
            {
                text = text
                    .color(egui::Color32::GRAY)
                    .strikethrough(); // GrayText + strikeout
            }
            let selected = self.selected_node.as_ref() == Some(&sel);
            let response = ui.add(egui::Button::new(text).frame(selected).small());
            if response.clicked() {
                self.select_node(sel.clone());
            }
            // Port of archiveContextMenu + archiveContextMenu_Popup: the
            // visible items depend on the node type and load state.
            let ctx_sel = sel.clone();
            let _response = if tooltip.is_empty() {
                response.context_menu(|ui| {
                    self.draw_tree_context_menu(ui, ctx_sel.clone(), node_type, loaded)
                })
            } else {
                response
                    .on_hover_text(tooltip)
                    .context_menu(|ui| {
                        self.draw_tree_context_menu(ui, ctx_sel.clone(), node_type, loaded)
                    })
            };
        });

        // Children (the <Files> node is prepended when flagged, per
        // ChildrenGetter).
        if self.expanded.contains(&key) && has_children {
            if should_have_files {
                let files_sel = NodeSelection::FilesNode {
                    root,
                    chain: chain.clone(),
                };
                let selected = self.selected_node.as_ref() == Some(&files_sel);
                ui.horizontal_wrapped(|ui| {
                    ui.add_space((chain.len() as f32 + 2.0) * 14.0);
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("📄 <Files>").small(),
                            )
                            .frame(selected),
                        )
                        .clicked()
                    {
                        self.select_node(files_sel);
                    }
                });
            }
            let count = chain_len(&self.tree_roots[root], &chain);
            for i in 0..count {
                let mut child = chain.clone();
                child.push(i);
                self.draw_tree_node(ui, root, child);
            }
        }
    }

    /// Port of `archiveContextMenu_Popup` + its item handlers. Item
    /// visibility per node state: All node → Remove Loaded/Remove Unloaded;
    /// folder nodes → nothing; loaded archive → Extract All Files/Folders,
    /// Reload, Open Containing Folder, Close; unloaded archive → Open
    /// Containing Folder, Load, Remove.
    fn draw_tree_context_menu(
        &mut self,
        ui: &mut egui::Ui,
        sel: NodeSelection,
        node_type: bsa_browser::archive_nodes::ArchiveNodeTreeType,
        loaded: bool,
    ) {
        let root = match &sel {
            NodeSelection::Root(i) => *i,
            NodeSelection::Directory { root, .. } | NodeSelection::FilesNode { root, .. } => *root,
            NodeSelection::All => {
                // All node (or no node): only the remove actions.
                if ui.button("Remove Loaded").clicked() {
                    ui.close_menu();
                    self.close_archives(true);
                }
                if ui.button("Remove Unloaded").clicked() {
                    ui.close_menu();
                    self.remove_unloaded_archives();
                }
                return;
            }
        };

        if node_type != bsa_browser::archive_nodes::ArchiveNodeTreeType::Archive {
            // Folder nodes have no actions to perform.
            return;
        }

        if loaded {
            if ui.button("Extract All Files").clicked() {
                ui.close_menu();
                self.extract_whole_archive(root, false);
            }
            if ui.button("Extract All Folders").clicked() {
                ui.close_menu();
                self.extract_whole_archive(root, true);
            }
            ui.separator();
            if ui.button("Reload").clicked() {
                ui.close_menu();
                self.reload_archive(root);
            }
            if ui.button("Open Containing Folder").clicked() {
                ui.close_menu();
                let path = self.tree_roots[root].file_path.clone();
                platform::open_containing_folder(&path);
            }
            ui.separator();
            if ui.button("Close").clicked() {
                ui.close_menu();
                self.close_archive(root);
            }
        } else {
            if ui.button("Open Containing Folder").clicked() {
                ui.close_menu();
                let path = self.tree_roots[root].file_path.clone();
                platform::open_containing_folder(&path);
            }
            ui.separator();
            if ui.button("Load").clicked() {
                ui.close_menu();
                let path = self.tree_roots[root].file_path.clone();
                self.open_archive(PathBuf::from(path));
            }
            if ui.button("Remove").clicked() {
                ui.close_menu();
                self.close_archive(root);
            }
        }
    }

    /// Port of `extractAllFilesMenuItem_Click` / `extractAllFoldersMenuItem_Click`:
    /// extracts every file of the archive node.
    fn extract_whole_archive(&mut self, root: usize, keep_structure: bool) {
        let path = self.tree_roots[root].file_path.clone();
        if let Some(idx) = self.archive_index_of(&path) {
            let files = self.archives[idx].files.clone();
            self.begin_extract_files(files, keep_structure);
        }
    }

    /// Port of `reloadMenuItem_Click`: closes the archive and re-opens it in
    /// the background, preserving the tree position and the expanded state.
    fn reload_archive(&mut self, root: usize) {
        let key = node_key(&NodeSelection::Root(root));
        let path = self.tree_roots[root].file_path.clone();
        self.pending_reload = Some((root, key));
        self.close_archive(root);
        self.open_archive(PathBuf::from(path));
    }

    /// Port of `removeUnloadedMenuItem_Click`: removes unloaded archives
    /// backwards — the C# loop runs `for (i = len-1; i > 0; i--)` over the
    /// archive nodes, so the FIRST archive node is never removed (quirk).
    fn remove_unloaded_archives(&mut self) {
        // roots indices 2..len (nodes[1..] of Skip(1)); go backwards.
        let mut i = self.tree_roots.len();
        while i > 2 {
            i -= 1;
            if !self.tree_roots[i].loaded {
                self.close_archive(i);
            }
        }
    }

    fn draw_file_list(&mut self, ui: &mut egui::Ui) {
        if !ui.input(|i| i.pointer.primary_down()) {
            self.drag_done_this_press = false;
        }
        // Recompute the sorted+filtered list only when its inputs changed —
        // cloning and sorting 9,500+ entries per frame would freeze the UI.
        let sig = VisibleSig {
            sort_type: self.settings.sort_type,
            sort_desc: self.settings.sort_desc,
            filter: self.filter.clone(),
            regex: self.settings.search_use_regex,
            node: self.selected_node.clone(),
        };
        let visible = if self.visible_sig.as_ref() != Some(&sig) {
            let files = self.visible_files();
            self.visible_sig = Some(sig);
            // The C# virtual list resets SelectedIndices when VisibleFiles is
            // rebuilt (DoSearch / node change).
            self.selected_files.clear();
            self.selection_anchor = None;
            files
        } else {
            std::mem::take(&mut self.visible_cache)
        };
        self.visible_cache = visible.clone();

        ui.label(format!("Files ({})", visible.len()));
        ui.separator();

        let text_height = ui.text_style_height(&egui::TextStyle::Body);
        // Port of RestoreColumnWidths: the Size and Type ("archive")
        // columns start at the saved widths (floors 50/60 like the C#);
        // afterwards egui persistence keeps the user's widths across runs.
        let size_w = self.settings.file_list_column_size.max(50) as f32;
        let archive_w = self.settings.file_list_column_archive.max(60) as f32;
        let sort_desc = self.settings.sort_desc;
        let sort_type = self.settings.sort_type;
        let table = TableBuilder::new(ui)
            // Stable id so the resizable column widths persist across runs
            // (port of RestoreColumnWidths/SaveColumnWidths).
            .id_salt("file_list")
            .striped(true)
            .resizable(true)
            .column(Column::auto().at_least(60.0).resizable(true)) // Name
            .column(Column::auto().at_least(60.0).resizable(true)) // Folder
            .column(Column::initial(size_w).at_least(50.0)) // Size
            .column(Column::initial(archive_w).resizable(true)) // Type
            // Port of the DEBUG-only "Extra" column (SetupDebugTools adds it
            // with width 200; nothing ever fills it).
            .column(Column::initial(200.0).resizable(true)) // Extra (DEBUG)
            .min_scrolled_height(0.0);

        // Port of lvFiles_ColumnClick: clicking a column header toggles or
        // sets the sort order (persisted). Cell lets the header and body
        // closures share the click slot.
        let clicked_column = std::cell::Cell::new(None::<usize>);

        table
            .header(text_height, |mut header| {
                // Column → ArchiveFileSortOrder (the C# maps e.Column
                // directly: 0→FilePath, 1→FileSize, 2→Archive — the Rust
                // table's Type column maps to Extra; Folder is display-only
                // in this port).
                #[cfg(debug_assertions)]
                let columns: [(&str, Option<settings::ArchiveFileSortOrder>); 5] = [
                    ("Name", Some(settings::ArchiveFileSortOrder::FilePath)),
                    ("Folder", None),
                    ("Size", Some(settings::ArchiveFileSortOrder::FileSize)),
                    ("Type", Some(settings::ArchiveFileSortOrder::Extra)),
                    ("Extra", None),
                ];
                #[cfg(not(debug_assertions))]
                let columns: [(&str, Option<settings::ArchiveFileSortOrder>); 4] = [
                    ("Name", Some(settings::ArchiveFileSortOrder::FilePath)),
                    ("Folder", None),
                    ("Size", Some(settings::ArchiveFileSortOrder::FileSize)),
                    ("Type", Some(settings::ArchiveFileSortOrder::Extra)),
                ];
                for (col, (title, order)) in columns.iter().enumerate() {
                    header.col(|ui| {
                        let active = *order == Some(sort_type);
                        // C# parity: SetSortIcon(col, SortDesc ? Ascending :
                        // Descending) — the original shows the Ascending icon
                        // when SortDesc is true (inverted-looking quirk,
                        // preserved here): ▲ for SortDesc, ▼ otherwise.
                        let arrow = if active {
                            if sort_desc { " \u{25B2}" } else { " \u{25BC}" }
                        } else {
                            ""
                        };
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new(format!("{}{}", title, arrow)).strong(),
                                )
                                .small(),
                            )
                            .clicked()
                        {
                            clicked_column.set(Some(col));
                        }
                    });
                }
            })
            .body(|body| {
                // Virtualized rows: only the on-screen rows are materialized
                // (body.row in a loop over 9,500+ entries froze the UI).
                body.rows(text_height, visible.len(), |mut row| {
                    let i = row.index();
                    let (name, folder, size_text, badge) = {
                        let entry = &visible[i];
                        (
                            entry.file_name(),
                            entry.folder(),
                            Self::format_size(entry.display_size()),
                            bsa_browser::archive_nodes::file_type_badge(&entry.full_path),
                        )
                    };
                    let selected = self.selected_files.contains(&i);
                    row.set_selected(selected);
                    row.col(|ui| {
                        let response = ui.selectable_label(selected, &name);
                        if response.clicked() {
                            // Port of WinForms ListView selection: plain click
                            // selects one, ctrl-click toggles, shift-click
                            // selects the focused..clicked range.
                            let modifiers = ui.input(|i| i.modifiers);
                            if modifiers.shift {
                                let anchor = self.selection_anchor.unwrap_or(i);
                                let (lo, hi) = if anchor <= i { (anchor, i) } else { (i, anchor) };
                                self.selected_files = (lo..=hi).collect();
                            } else if modifiers.ctrl || modifiers.command {
                                if !self.selected_files.remove(&i) {
                                    self.selected_files.insert(i);
                                }
                                self.selection_anchor = Some(i);
                            } else {
                                self.selected_files.clear();
                                self.selected_files.insert(i);
                                self.selection_anchor = Some(i);
                            }
                            self.selected_file = Some(i);
                        }
                        if response.double_clicked() {
                            // Port of PreviewSelected: uses SelectedIndices[0].
                            self.preview_selected();
                        }
                        // Port of lvFiles_ItemDrag: a press on a selected row
                        // that moves beyond the drag threshold starts the
                        // drag (WinForms fires ItemDrag on MouseMove with the
                        // button held; selectable labels do not sense drag,
                        // so the gesture is detected from the press origin).
                        if selected {
                            let press_origin = ui.input(|i| i.pointer.press_origin());
                            if let Some(origin) = press_origin {
                                if response.rect.contains(origin)
                                    && ui.input(|i| i.pointer.primary_down())
                                {
                                    let now = ui
                                        .input(|i| i.pointer.latest_pos())
                                        .unwrap_or(origin);
                                    let dx = now.x - origin.x;
                                    let dy = now.y - origin.y;
                                    if dx * dx + dy * dy > 36.0
                                        && !self.drag_done_this_press
                                    {
                                        self.drag_done_this_press = true;
                                        self.begin_drag_out();
                                    }
                                }
                            }
                        }
                        response.context_menu(|ui| {
                            self.draw_file_context_menu(ui, &folder, &name);
                        });
                    });
                    row.col(|ui| {
                        ui.label(folder);
                    });
                    row.col(|ui| {
                        ui.label(size_text);
                    });
                    row.col(|ui| {
                        // Port of FileTypeIcon: colored badge
                        let bg = egui::Color32::from_rgb(
                            badge.background.0,
                            badge.background.1,
                            badge.background.2,
                        );
                        let fg = egui::Color32::from_rgb(
                            badge.foreground.0,
                            badge.foreground.1,
                            badge.foreground.2,
                        );
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(badge.label)
                                    .text_style(egui::TextStyle::Small)
                                    .color(fg)
                                    .background_color(bg),
                            ),
                        );
                    });
                    #[cfg(debug_assertions)]
                    row.col(|ui| {
                        ui.label("");
                    });
                });
            });

        // Port of lvFiles_ColumnClick: apply the clicked sort column.
        if let Some(column) = clicked_column.take() {
            self.on_column_click(column);
        }
    }

    /// Port of `lvFiles_ColumnClick`: same column toggles direction, a new
    /// column starts descending; persists to Settings.
    fn on_column_click(&mut self, column: usize) {
        let order = match column {
            0 => Some(settings::ArchiveFileSortOrder::FilePath),
            2 => Some(settings::ArchiveFileSortOrder::FileSize),
            3 => Some(settings::ArchiveFileSortOrder::Extra),
            _ => None, // Folder column is display-only in this port
        };
        if let Some(order) = order {
            if self.settings.sort_type == order {
                // Reverse order
                self.settings.sort_desc = !self.settings.sort_desc;
            } else {
                self.settings.sort_type = order;
                self.settings.sort_desc = true;
            }
            self.settings.save();
        }
    }

    fn draw_compare_entry_window(&mut self, ctx: &egui::Context) {
        let mut window = match self.compare_entry.take() {
            Some(w) => w,
            None => return,
        };

        // Poll the background diff worker (port of the DoCompare Invoke
        // callbacks); repaint while it runs so results stream in.
        let running = window.is_running();
        if window.poll() {
            ctx.request_repaint();
        }
        if running {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }

        let status_text = |status: bsa_browser::compare_entry::CompareEntryStatus| {
            (
                match status {
                    bsa_browser::compare_entry::CompareEntryStatus::Pending => "-",
                    bsa_browser::compare_entry::CompareEntryStatus::Same => "Same",
                    bsa_browser::compare_entry::CompareEntryStatus::Diff => "Diff",
                    bsa_browser::compare_entry::CompareEntryStatus::Error => "Error",
                },
                match status {
                    bsa_browser::compare_entry::CompareEntryStatus::Pending => {
                        egui::Color32::LIGHT_GRAY
                    }
                    bsa_browser::compare_entry::CompareEntryStatus::Same => egui::Color32::GREEN,
                    bsa_browser::compare_entry::CompareEntryStatus::Diff => egui::Color32::RED,
                    bsa_browser::compare_entry::CompareEntryStatus::Error => {
                        egui::Color32::from_rgb(211, 211, 211) // Color.LightGray
                    }
                },
            )
        };

        let mut open = true;
        egui::Window::new("Compare")
            .open(&mut open)
            .resizable(true)
            .default_width(660.0)
            .show(ctx, |ui| {
                // label1.Text = Entry.FullPath
                if let Some(source) = &window.source {
                    ui.label(&source.full_path);
                }
                ui.add_space(4.0);

                ui.columns(2, |columns| {
                    // lvEntries (File | Status)
                    columns[0].label(egui::RichText::new("File").strong());
                    egui::ScrollArea::vertical()
                        .id_salt("compare_entry_list")
                        .show(&mut columns[0], |ui| {
                            for i in 0..window.rows.len() {
                                let (name, status) = {
                                    let row = &window.rows[i];
                                    (row.entry.full_path_original.clone(), row.status)
                                };
                                let (text, color) = status_text(status);
                                let label = egui::RichText::new(format!("{}  {}", name, text))
                                    .color(color);
                                let selected = window.selected_row == Some(i);
                                if ui.selectable_label(selected, label).clicked() {
                                    window.selected_row = Some(i);
                                }
                            }
                            if window.rows.is_empty() {
                                ui.label("Select files and use \"Compare...\" to add them.");
                            }
                        });

                    // lvCompare (Property | Value | Value)
                    columns[1].label(egui::RichText::new("Property").strong());
                    egui::ScrollArea::vertical()
                        .id_salt("compare_entry_properties")
                        .show(&mut columns[1], |ui| {
                            let Some(selected) = window.selected_row else {
                                return;
                            };
                            let Some(properties) = window.properties.get(&selected) else {
                                return;
                            };
                            // Group headers in first-appearance order; rows
                            // alternate White/Gainsboro backgrounds.
                            let mut current_group = String::new();
                            for (i, prop) in properties.iter().enumerate() {
                                if !prop.custom_group.is_empty()
                                    && prop.custom_group != current_group
                                {
                                    current_group = prop.custom_group.clone();
                                    ui.label(egui::RichText::new(&current_group).strong());
                                }
                                let background = if i % 2 == 0 {
                                    egui::Color32::WHITE
                                } else {
                                    egui::Color32::from_rgb(220, 220, 220) // Color.Gainsboro
                                };
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(&prop.name)
                                                .background_color(background),
                                        ),
                                    );
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(&prop.right)
                                                    .background_color(background),
                                            ),
                                        );
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(&prop.left)
                                                    .background_color(background),
                                            ),
                                        );
                                    });
                                });
                            }
                            if properties.is_empty() {
                                ui.label("-");
                            }
                        });
                });
            });

        if !open {
            // C# window Disposed → compareCancelMenuItem.PerformClick()
            // (clears the compare source and closes the window).
            return;
        }
        self.compare_entry = Some(window);
    }

    /// Port of the `#if DEBUG` step in the DoSearch tail: when enabled the
    /// visible list keeps only BA2 texture entries, one per DXGI format
    /// (GroupBy(format).Select(first) — first occurrence wins).
    #[cfg(debug_assertions)]
    fn apply_debug_texture_filter(&self, files: &mut Vec<sharp_bsa_ba2::ArchiveEntry>) {
        if self.filter_one_texture_per_format {
            let mut seen = std::collections::HashSet::new();
            files.retain(|e| match &e.kind {
                sharp_bsa_ba2::archive_entry::EntryKind::Ba2Texture { format, .. } => {
                    seen.insert(*format)
                }
                _ => false,
            });
        }
    }

    /// Port of `lvFiles_ItemDrag`: extracts the selected entries into a
    /// fresh temp directory (C# `Program.CreateTempDirectory`), then offers
    /// the file list through the clipboard file-transfer convention (the C#
    /// uses `DoDragDrop` with a FileDropList; egui/winit has no drag-out
    /// hook, so the same files reach a file manager via paste).
    fn begin_drag_out(&mut self) {
        if self.selected_files.is_empty() {
            return;
        }
        let entries = self.get_selected_entries();
        if entries.is_empty() {
            return;
        }
        let dest = platform::create_temp_directory();
        self.status = format!("Preparing drag of {} file(s)...", entries.len());
        let (tx, rx) = std::sync::mpsc::channel::<usize>();
        self.pending_drag = Some(rx);
        std::thread::spawn(move || {
            // One reader per archive (the C# shares readers per archive via
            // SharedExtractParams).
            let mut readers: std::collections::HashMap<
                std::path::PathBuf,
                sharp_bsa_ba2::BinaryReader,
            > = std::collections::HashMap::new();
            let mut paths = Vec::new();
            let mut done = 0usize;
            for entry in entries {
                let mut entry = entry;
                let reader = readers.entry(entry.archive.full_path.clone());
                let count = match reader {
                    std::collections::hash_map::Entry::Occupied(occupied) => {
                        entry
                            .extract(occupied.into_mut(), &dest.to_string_lossy(), true)
                            .is_ok()
                    }
                    std::collections::hash_map::Entry::Vacant(vacant) => {
                        match sharp_bsa_ba2::BinaryReader::new(
                            &entry.archive.full_path,
                            entry.archive.encoding,
                        ) {
                            Ok(reader) => entry
                                .extract(vacant.insert(reader), &dest.to_string_lossy(), true)
                                .is_ok(),
                            Err(_) => false,
                        }
                    }
                };
                if count {
                    paths.push(
                        dest.join(&entry.full_path).to_string_lossy().into_owned(),
                    );
                    done += 1;
                }
            }
            platform::offer_files(paths);
            let _ = tx.send(done);
        });
    }

    /// Polls the finished drag preparation and updates the status line.
    fn poll_pending_drag(&mut self) {
        if let Some(rx) = &self.pending_drag {
            if let Ok(count) = rx.try_recv() {
                self.status =
                    format!("{} file(s) ready to paste into a file manager.", count);
                self.pending_drag = None;
            }
        }
    }

    /// Port of `GetSelectedEntries` — the selected rows of VisibleFiles.
    fn get_selected_entries(&self) -> Vec<sharp_bsa_ba2::ArchiveEntry> {
        self.selected_files
            .iter()
            .filter_map(|&i| self.visible_cache.get(i).cloned())
            .collect()
    }

    /// Port of `PreviewSelected`: nothing selected → no-op; more than one →
    /// error box; otherwise previews SelectedIndices[0] (the lowest index).
    fn preview_selected(&mut self) {
        if self.selected_files.is_empty() {
            return;
        }
        if self.selected_files.len() > 1 {
            self.dialogs
                .show_message("Can only preview one file at a time");
            return;
        }
        let index = *self.selected_files.iter().next().unwrap();
        if let Some(entry) = self.visible_cache.get(index).cloned() {
            self.preview_entry(entry);
        }
    }

    /// Port of `copyPathMenuItem_Click` / `copyFolderPathMenuItem_Click` /
    /// `copyFileNameMenuItem_Click`: the selected paths joined with
    /// Environment.NewLine (\n on Linux .NET).
    fn copy_selected(&mut self, what: CopyWhat) {
        let mut builder = String::new();
        for &index in &self.selected_files {
            if let Some(entry) = self.visible_cache.get(index) {
                if !builder.is_empty() {
                    builder.push('\n');
                }
                match what {
                    CopyWhat::Path => builder.push_str(&entry.full_path),
                    CopyWhat::FolderPath => {
                        let full = &entry.full_path;
                        match full.rfind('/') {
                            Some(pos) => builder.push_str(&full[..pos]),
                            None => {}
                        }
                    }
                    CopyWhat::FileName => builder.push_str(&sharp_bsa_ba2::utils::path_utils::file_name(
                        &entry.full_path,
                    )),
                }
            }
        }
        self.egui_ctx.clone().copy_text(builder);
    }

    /// Port of `contextMenu1` (file list) with the `contextMenu1_Popup`
    /// enable/disable rules: Extract / Extract Folders / Preview / Quick
    /// extract... / Copy / Compare are enabled only with a selection; the
    /// compare caption swaps to "Compare to <name>" while a source is set.
    fn draw_file_context_menu(&mut self, ui: &mut egui::Ui, folder: &str, name: &str) {
        let has_selection = !self.selected_files.is_empty();

        if ui
            .add_enabled(has_selection, egui::Button::new("Extract"))
            .clicked()
        {
            ui.close_menu();
            // Port of extractMenuItem_Click: ExtractFilesTo(false, true, selected).
            let entries = self.get_selected_entries();
            self.begin_extract_files(entries, false);
        }
        if ui
            .add_enabled(has_selection, egui::Button::new("Extract Folders"))
            .clicked()
        {
            ui.close_menu();
            // Port of extractFoldersMenuItem_Click: ExtractFilesTo(true, true, selected).
            let entries = self.get_selected_entries();
            self.begin_extract_files(entries, true);
        }
        if ui
            .add_enabled(has_selection, egui::Button::new("Preview"))
            .clicked()
        {
            ui.close_menu();
            self.preview_selected();
        }
        ui.separator();
        // Port of quickExtractsMenuItem: the configured paths are child menu
        // items; clicking the item itself with no children opens Options.
        ui.menu_button("Quick extract...", |ui| {
            if self.settings.quick_extract_paths.is_empty() {
                if ui.button("Add paths in Options...").clicked() {
                    ui.close_menu();
                    self.dialogs.show_options(&self.settings);
                }
            } else {
                let paths: Vec<bsa_browser::settings::QuickExtractPath> =
                    self.settings.quick_extract_paths.clone();
                for path in paths {
                    if ui.button(&path.name).clicked() {
                        ui.close_menu();
                        let entries = self.get_selected_entries();
                        self.quick_extract_entries(path, entries);
                    }
                }
            }
        });
        ui.separator();
        ui.menu_button("Copy", |ui| {
            if ui.button("Path").clicked() {
                ui.close_menu();
                self.copy_selected(CopyWhat::Path);
            }
            if ui.button("Folder Path").clicked() {
                ui.close_menu();
                self.copy_selected(CopyWhat::FolderPath);
            }
            if ui.button("File Name").clicked() {
                ui.close_menu();
                self.copy_selected(CopyWhat::FileName);
            }
        });
        if ui.button("Select All").clicked() {
            ui.close_menu();
            // Port of lvFiles.SelectAllItems().
            let n = self.visible_cache.len();
            self.selected_files = (0..n).collect();
            self.selection_anchor = None;
        }
        ui.separator();
        // Port of compareMenuItem / compareCancelMenuItem: caption swaps to
        // "Compare to <file name>" while a source is set; Cancel clears it.
        let source_name = self
            .compare_entry
            .as_ref()
            .and_then(|w| w.source.clone())
            .map(|s| s.file_name());
        if let Some(source) = &source_name {
            if ui
                .add_enabled(has_selection, egui::Button::new(format!("Compare to {}", source)))
                .clicked()
            {
                ui.close_menu();
                let entries = self.get_selected_entries();
                if let Some(window) = self.compare_entry.as_mut() {
                    window.set_entries(entries);
                }
            }
            if ui.button("Cancel").clicked() {
                ui.close_menu();
                self.compare_entry = None;
            }
        } else if ui
            .add_enabled(has_selection, egui::Button::new("Compare..."))
            .clicked()
        {
            ui.close_menu();
            let entries = self.get_selected_entries();
            let mut window = bsa_browser::compare_entry::CompareEntryWindow::new();
            if let Some(first) = entries.into_iter().next() {
                window.set_source(first);
            }
            self.compare_entry = Some(window);
        }
        let _ = (folder, name);
    }

    /// Port of the quick extract child-item click (extracts every selected
    /// entry into the configured path).
    fn quick_extract_entries(
        &mut self,
        path: bsa_browser::settings::QuickExtractPath,
        files: Vec<sharp_bsa_ba2::ArchiveEntry>,
    ) {
        if !std::path::Path::new(&path.path).exists() {
            let name = path.name.clone();
            self.pending_confirm = Some(ConfirmAction::CreateQuickExtractDir(path, files));
            self.dialogs.show_confirm(format!(
                "{} path doesn't exist anymore. Do you want to create it?",
                name
            ));
            return;
        }
        self.begin_extract_files(files, path.use_folder_path);
    }

    /// Port of `Common.PreviewTexture(owner, entry)`.
    fn preview_entry(&mut self, entry: sharp_bsa_ba2::ArchiveEntry) {
        match common::preview_texture(&entry, &self.settings) {
            common::PreviewAction::Message(message) => {
                self.error = Some(message);
            }
            common::PreviewAction::Text(entry) => {
                if let Err(e) = self.previews.open_text(entry) {
                    self.error = Some(e);
                }
            }
            common::PreviewAction::Image { file_name, data } => {
                if let Err(e) = self.previews.open_image(
                    &file_name,
                    data,
                    self.settings.preview_max_width.max(0) as u32,
                    self.settings.preview_max_height.max(0) as u32,
                ) {
                    self.error = Some(e);
                }
            }
            common::PreviewAction::External { file_name, data } => {
                match common::create_temp_directory() {
                    Ok(dest) => {
                        let dest_file =
                            std::path::Path::new(&dest).join(&file_name);
                        match std::fs::write(&dest_file, &data) {
                            Ok(_) => preview::open_externally(&dest_file.to_string_lossy()),
                            Err(e) => self.error = Some(e.to_string()),
                        }
                    }
                    Err(e) => self.error = Some(e.to_string()),
                }
            }
        }
    }

    fn browse_for_archive(&mut self) {
        let mut dialog = rfd::FileDialog::new()
            .add_filter("Archive files", &["bsa", "ba2", "dat"]);
        if !self.settings.open_archive_dialog.is_empty() {
            dialog = dialog.set_directory(&self.settings.open_archive_dialog);
        }
        if let Some(path) = dialog.pick_file() {
            if let Some(dir) = path.parent() {
                self.settings.open_archive_dialog = dir.to_string_lossy().into_owned();
                self.settings.save();
            }
            self.last_browse_dir = path.parent().map(|p| p.to_path_buf());
            self.open_archive(path);
        }
    }
}


// Keep the ArchiveTypes import used (type shown in the status bar).
#[allow(dead_code)]
fn _type_name(t: ArchiveTypes) -> &'static str {
    match t {
        ArchiveTypes::BA2_DX10 => "",
        _ => "",
    }
}

// Keep Arc imported for parity with future compare-form plumbing.
#[allow(dead_code)]
fn _arc_used(_: Arc<()>) {}

fn self_compare_extract(app: &mut BrowserApp, left: bool, items: Vec<compare::CompareItem>) {
    app.compare_extract(left, items);
}

impl BrowserApp {
    /// Port of opening `CompareForm` with the currently open archives.
    fn enter_compare_view(&mut self) {
        let archives: Vec<Archive> = self
            .compare_view
            .take()
            .map(|cv| cv.archives)
            .unwrap_or_else(|| self.archives.clone());
        let mut cv = CompareView::new(archives);
        cv.use_regex = self.settings.search_use_regex;
        self.compare_view = Some(cv);
        self.view = View::Compare;
        self.status = "Compare — pick archive A and B.".to_string();
    }

    fn draw_compare_view(&mut self, ctx: &egui::Context) {
        if self.compare_view.is_none() {
            self.view = View::Browser;
            return;
        }
        // Temporarily take the view out of `self` so egui closures can borrow
        // both the view state and the app independently.
        let mut cv = self.compare_view.take().unwrap();

        cv.poll(&self.settings);

        egui::TopBottomPanel::top("compare_header").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button("⬅ Back").clicked() {
                    self.view = View::Browser;
                }
                if ui.button("➕ Add Archive…").clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("Archive files", &["bsa", "ba2", "dat"])
                        .pick_file()
                    {
                        match common::open_archive(&path, &self.settings) {
                            common::OpenArchiveResult::Ok(archive) => {
                                cv.add_archive(archive);
                            }
                            common::OpenArchiveResult::UnsupportedVersion
                            | common::OpenArchiveResult::Error(_) => {
                                self.error =
                                    Some("Archive could not be added to the comparison.".to_string());
                            }
                        }
                    }
                }

                // Port of cbArchiveA / cbArchiveB combo boxes.
                let names: Vec<String> =
                    cv.archives.iter().map(|a| a.file_name()).collect();
                ui.label("A:");
                egui::ComboBox::from_id_salt("compare_a")
                    .selected_text(cv.sel_a.map(|i| names[i].clone()).unwrap_or_else(|| "-".into()))
                    .show_ui(ui, |ui| {
                        for (i, name) in names.iter().enumerate() {
                            if ui.selectable_label(cv.sel_a == Some(i), name).clicked() {
                                cv.sel_a = Some(i);
                                cv.maybe_start_compare(&self.settings);
                            }
                        }
                    });
                ui.label("B:");
                egui::ComboBox::from_id_salt("compare_b")
                    .selected_text(cv.sel_b.map(|i| names[i].clone()).unwrap_or_else(|| "-".into()))
                    .show_ui(ui, |ui| {
                        for (i, name) in names.iter().enumerate() {
                            if ui.selectable_label(cv.sel_b == Some(i), name).clicked() {
                                cv.sel_b = Some(i);
                                cv.maybe_start_compare(&self.settings);
                            }
                        }
                    });

                // Title progress while the compare runs.
                if cv.job.is_some() {
                    ui.label(format!("Comparing… {}%", cv.progress));
                }
            });
            ui.horizontal(|ui| {
                // Port of contextMenu1: extract left/right (all), extract
                // selected left/right, preview left/right (preview ports with
                // the preview panes).
                let has_sel = !cv.selected.is_empty();
                let sel_types: Vec<compare::CompareType> = cv
                    .selected
                    .iter()
                    .filter_map(|&r| cv.filtered.get(r).map(|&fi| cv.files[fi].type_))
                    .collect();
                let sel_has_removed = sel_types.iter().any(|t| *t == compare::CompareType::Removed);
                let sel_has_added = sel_types.iter().any(|t| *t == compare::CompareType::Added);
                let sel_has_unique_or_identical = sel_types
                    .iter()
                    .any(|t| matches!(t, compare::CompareType::Changed | compare::CompareType::Identical));

                ui.add_enabled_ui(cv.sel_a.is_some() && cv.job.is_none(), |ui| {
                    if ui.button("⬅ Extract Left (all)").clicked() {
                        let items: Vec<compare::CompareItem> = cv
                            .filtered
                            .iter()
                            .map(|&fi| cv.files[fi].clone())
                            .filter(|i| i.type_ != compare::CompareType::Added)
                            .collect();
                        self_compare_extract(self, true, items);
                    }
                    if ui
                        .add_enabled(has_sel && (sel_has_removed || sel_has_unique_or_identical), egui::Button::new("⬅ Extract Selected"))
                        .clicked()
                    {
                        let items: Vec<compare::CompareItem> = cv
                            .selected
                            .iter()
                            .filter_map(|&r| cv.filtered.get(r).map(|&fi| cv.files[fi].clone()))
                            .filter(|i| i.type_ != compare::CompareType::Added)
                            .collect();
                        self_compare_extract(self, true, items);
                    }
                });
                ui.add_enabled_ui(cv.sel_b.is_some() && cv.job.is_none(), |ui| {
                    if ui.button("Extract Right (all) ➡").clicked() {
                        let items: Vec<compare::CompareItem> = cv
                            .filtered
                            .iter()
                            .map(|&fi| cv.files[fi].clone())
                            .filter(|i| i.type_ != compare::CompareType::Removed)
                            .collect();
                        self_compare_extract(self, false, items);
                    }
                    if ui
                        .add_enabled(has_sel && (sel_has_added || sel_has_unique_or_identical), egui::Button::new("Extract Selected ➡"))
                        .clicked()
                    {
                        let items: Vec<compare::CompareItem> = cv
                            .selected
                            .iter()
                            .filter_map(|&r| cv.filtered.get(r).map(|&fi| cv.files[fi].clone()))
                            .filter(|i| i.type_ != compare::CompareType::Removed)
                            .collect();
                        self_compare_extract(self, false, items);
                    }
                });
                ui.separator();
                ui.checkbox(&mut self.settings.compare_directory_tree, "Directory tree");

                // Port of lAdded/lRemoved/lChanged labels.
                let (added, removed, changed) = cv.counts();
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.colored_label(egui::Color32::GREEN, format!("Added: {}", added));
                    ui.colored_label(egui::Color32::RED, format!("Removed: {}", removed));
                    ui.colored_label(egui::Color32::BLUE, format!("Changed: {}", changed));
                });
            });
            ui.separator();

            // Per-archive info labels (type/version/file count), colored like
            // SetCompareColor: red for A and green for B when they differ.
            if let (Some(a), Some(b)) = (cv.sel_a, cv.sel_b) {
                let (a, b) = (&cv.archives[a], &cv.archives[b]);
                let type_diff = a.payload_archive_type() != b.payload_archive_type();
                let version_diff = a.version_string != b.version_string;
                let count_diff = a.file_count != b.file_count;
                let red = egui::Color32::RED;
                let green = egui::Color32::GREEN;
                let normal = ui.visuals().text_color();
                ui.horizontal(|ui| {
                    ui.colored_label(
                        if type_diff { red } else { normal },
                        format!("Type: {}", compare::format_type(a.payload_archive_type())),
                    );
                    ui.colored_label(
                        if type_diff { green } else { normal },
                        format!("Type: {}", compare::format_type(b.payload_archive_type())),
                    );
                });
                ui.horizontal(|ui| {
                    ui.colored_label(
                        if version_diff { red } else { normal },
                        format!("Version: {}", a.version_string),
                    );
                    ui.colored_label(
                        if version_diff { green } else { normal },
                        format!("Version: {}", b.version_string),
                    );
                });
                ui.horizontal(|ui| {
                    ui.colored_label(
                        if count_diff { red } else { normal },
                        format!("Files: {}", a.file_count),
                    );
                    ui.colored_label(
                        if count_diff { green } else { normal },
                        format!("Files: {}", b.file_count),
                    );
                });
            }

            // Filter row: port of chbFilter* + txtSearch + cbRegex.
            ui.horizontal(|ui| {
                let mut changed = false;
                if ui
                    .checkbox(&mut self.settings.compare_filter_unique, "Unique")
                    .changed()
                {
                    changed = true;
                }
                if ui
                    .checkbox(&mut self.settings.compare_filter_different, "Changed")
                    .changed()
                {
                    changed = true;
                }
                if ui
                    .checkbox(&mut self.settings.compare_filter_identical, "Identical")
                    .changed()
                {
                    changed = true;
                }
                ui.separator();
                let search = ui.add(
                    egui::TextEdit::singleline(&mut cv.search)
                        .hint_text("Search term...")
                        .desired_width(220.0)
                        .text_color(if cv.search_error {
                            egui::Color32::RED
                        } else {
                            ui.visuals().text_color()
                        }),
                );
                if search.changed() {
                    changed = true;
                }
                if ui.checkbox(&mut cv.use_regex, "Regex").changed() {
                    changed = true;
                }
                if changed {
                    cv.apply_filter(&self.settings);
                    self.settings.save();
                }
            });
            ui.separator();
        });

        // Optional directory tree (ports CompareDirectoryTree).
        if self.settings.compare_directory_tree && !cv.files.is_empty() {
            egui::SidePanel::left("compare_tree")
                .default_width(220.0)
                .resizable(true)
                .show(ctx, |ui| {
                    ui.label("Directories");
                    ui.separator();
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        let select = if cv.sub_folder.is_empty() {
                            None
                        } else {
                            Some(cv.sub_folder.clone())
                        };
                        if ui.selectable_label(cv.sub_folder.is_empty(), "(all)").clicked() {
                            cv.sub_folder.clear();
                            cv.apply_filter(&self.settings);
                        }
                        for folder in compare::folders_from_items(&cv.files) {
                            let selected = select.as_deref() == Some(folder.as_str());
                            if ui.selectable_label(selected, &folder).clicked() {
                                cv.sub_folder = folder.clone();
                                cv.apply_filter(&self.settings);
                            }
                        }
                    });
                });
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.label(format!("Files ({})", cv.filtered.len()));
            ui.separator();

            let text_height = ui.text_style_height(&egui::TextStyle::Body);
            TableBuilder::new(ui)
                .striped(true)
                .resizable(false)
                .column(Column::remainder()) // left path
                .column(Column::remainder()) // right path
                .min_scrolled_height(0.0)
                .header(text_height, |mut header| {
                    header.col(|ui| {
                        ui.strong("A");
                    });
                    header.col(|ui| {
                        ui.strong("B");
                    });
                })
                .body(|mut body| {
                    for (row_index, &file_index) in cv.filtered.iter().enumerate() {
                        let item = &cv.files[file_index];
                        body.row(text_height, |mut row| {
                            let selected = cv.selected.contains(&row_index);
                            row.set_selected(selected);
                            let color = match item.type_ {
                                compare::CompareType::Added => egui::Color32::GREEN,
                                compare::CompareType::Removed => egui::Color32::RED,
                                compare::CompareType::Changed => egui::Color32::BLUE,
                                compare::CompareType::Identical => egui::Color32::GRAY,
                            };
                            let text =
                                egui::RichText::new(item.full_path.clone()).color(color);
                            match item.type_ {
                                compare::CompareType::Removed => {
                                    row.col(|ui| {
                                        if ui
                                            .selectable_label(selected, text.clone())
                                            .clicked()
                                        {
                                            cv.selected = vec![row_index];
                                        }
                                    });
                                    row.col(|ui| {
                                        ui.label("");
                                    });
                                }
                                compare::CompareType::Added => {
                                    row.col(|ui| {
                                        ui.label("");
                                    });
                                    row.col(|ui| {
                                        if ui
                                            .selectable_label(selected, text.clone())
                                            .clicked()
                                        {
                                            cv.selected = vec![row_index];
                                        }
                                    });
                                }
                                _ => {
                                    row.col(|ui| {
                                        if ui
                                            .selectable_label(selected, text.clone())
                                            .clicked()
                                        {
                                            cv.selected = vec![row_index];
                                        }
                                    });
                                    row.col(|ui| {
                                        if ui
                                            .selectable_label(selected, text.clone())
                                            .clicked()
                                        {
                                            cv.selected = vec![row_index];
                                        }
                                    });
                                }
                            }
                        });
                    }
                });
        });

        self.compare_view = Some(cv);
    }

    /// Port of `CompareForm.ExtractFiles(left, items)`.
    fn compare_extract(&mut self, left: bool, items: Vec<compare::CompareItem>) {
        let Some(cv) = self.compare_view.as_ref() else { return };
        let index = if left { cv.sel_a } else { cv.sel_b };
        let Some(index) = index else { return };
        let archive = &cv.archives[index];
        let mut files: Vec<sharp_bsa_ba2::ArchiveEntry> = Vec::new();
        for item in items {
            let lower = item.full_path.to_lowercase();
            if let Some(entry) = archive
                .files
                .iter()
                .find(|f| f.full_path.to_lowercase() == lower)
            {
                // C# adds null for missing entries (skipped via NRE risk); the
                // port skips missing entries.
                files.push(entry.clone());
            }
        }
        self.begin_extract_files(files, true);
    }
}

/// Port of `new Version(text)` comparison: numeric dot segments, missing
/// segments are zero.
fn parse_version(text: &str) -> Vec<u64> {
    let trimmed = text.trim();
    let digits: String = trimmed
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let mut parts: Vec<u64> = digits
        .split('.')
        .map(|p| p.parse::<u64>().unwrap_or(0))
        .collect();
    while parts.len() < 3 {
        parts.push(0);
    }
    parts
}
