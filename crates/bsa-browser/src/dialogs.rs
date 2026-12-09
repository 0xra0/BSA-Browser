//! Port of the BSA Browser dialogs: `OptionsForm`, `QuickExtractDialog`,
//! `UnsupportedTexturesDialog`, `AboutBox`, `MessageDialog`/`ConfirmDialog`,
//! `ExtractArchivesDialog`, plus `Classes/FileAssociation.cs`.

use crate::settings::{QuickExtractPath, Settings};

/// Port of `Dialogs.UnsupportedTextureResult`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnsupportedTextureResult {
    Skip,
    ExtractWithoutHeader,
    Cancel,
}

// ---------------------------------------------------------------------------
// FileAssociation (Linux paths implemented; Windows registry paths are
// out of scope for the Linux-first port and report disabled)
// ---------------------------------------------------------------------------

pub struct FileAssociation;

impl FileAssociation {
    /// Port of `HasAdminPrivileges` (Linux: root check).
    pub fn has_admin_privileges() -> bool {
        if cfg!(windows) {
            // Windows elevation check ports with a winreg-based pass.
            false
        } else {
            std::env::var("USER").map(|u| u == "root").unwrap_or(false)
                || std::env::var("EUID").map(|e| e == "0").unwrap_or(false)
        }
    }

    /// Port of `GetFileAssociationEnabled` (Linux: xdg-mime query).
    pub fn get_file_association_enabled() -> bool {
        if cfg!(windows) {
            return false;
        }
        let output = std::process::Command::new("xdg-mime")
            .args(["query", "default", "application/x-bsa"])
            .output();
        match output {
            Ok(out) => String::from_utf8_lossy(&out.stdout)
                .to_lowercase()
                .contains("bsa-browser"),
            Err(_) => false,
        }
    }

    /// Port of `GetShellIntegrationEnabled` (always false on Linux).
    pub fn get_shell_integration_enabled() -> bool {
        false
    }

    /// Port of `ToggleLinux`: write the .desktop file and register MIME types.
    pub fn toggle_association(enable: bool) -> bool {
        if cfg!(windows) {
            return false;
        }
        let home = match std::env::var("HOME") {
            Ok(h) => h,
            Err(_) => return false,
        };
        let desktop_dir = std::path::Path::new(&home)
            .join(".local")
            .join("share")
            .join("applications");
        let desktop_file = desktop_dir.join("bsa-browser.desktop");

        if enable {
            if std::fs::create_dir_all(&desktop_dir).is_err() {
                return false;
            }
            let exe = std::env::current_exe()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_else(|_| "bsa-browser".to_string());
            let content = format!(
                "[Desktop Entry]\nName=BSA Browser\nExec=\"{}\" %f\nType=Application\nMimeType=application/x-bsa;application/x-ba2;\nCategories=Utility;\n",
                exe
            );
            if std::fs::write(&desktop_file, content).is_err() {
                return false;
            }
            let _ = run("xdg-mime", &["default", "bsa-browser.desktop", "application/x-bsa"]);
            let _ = run("xdg-mime", &["default", "bsa-browser.desktop", "application/x-ba2"]);
            let _ = run("update-desktop-database", &[desktop_dir.to_string_lossy().as_ref()]);
            true
        } else {
            let _ = std::fs::remove_file(&desktop_file);
            true
        }
    }
}

fn run(program: &str, args: &[&str]) -> std::io::Result<std::process::Output> {
    std::process::Command::new(program).args(args).output()
}

// ---------------------------------------------------------------------------
// Modal state
// ---------------------------------------------------------------------------

/// Options dialog state (port of `OptionsForm` fields). The previewing
/// extension checkboxes use the default extension list.
#[derive(Debug, Clone)]
pub struct OptionsState {
    pub recent_files_max_files: i32,
    pub check_for_updates: bool,
    pub remember_archives: bool,
    pub sort_bsa_directories: bool,
    pub retrieve_real_size: bool,
    pub encoding_index: usize,
    pub icons_file_list: bool,
    pub icons_folder_tree: bool,
    pub match_last_write_time: bool,
    pub replace_gnf_ext: bool,
    pub quick_extract_paths: Vec<QuickExtractPath>,
    pub preview_max_w: i32,
    pub preview_max_h: i32,
    /// (extension, checked)
    pub previewing: Vec<(String, bool)>,
    pub associate_files: bool,
    pub shell_integration: bool,
}

/// Port of the `_encodings` list: UTF-7 (65000), Default (65001 on .NET 8),
/// ASCII (20127), Unicode (1200), UTF-32 (12000), UTF-8 (65001).
pub const ENCODING_LABELS: [&str; 6] = [
    "UTF-7 (Default)",
    "System Default (utf-8)",
    "ASCII",
    "Unicode",
    "UTF-32",
    "UTF-8",
];

pub const ENCODING_CODE_PAGES: [i32; 6] = [65000, 65001, 20127, 1200, 12000, 65001];

impl OptionsState {
    pub fn from_settings(settings: &Settings) -> Self {
        let encoding_index = ENCODING_CODE_PAGES
            .iter()
            .position(|&cp| cp == settings.encoding_code_page)
            .unwrap_or(1);
        Self {
            recent_files_max_files: settings.recent_files_max_files,
            check_for_updates: settings.check_for_updates,
            remember_archives: settings.remember_archives,
            sort_bsa_directories: settings.sort_archive_directories,
            retrieve_real_size: settings.retrieve_real_size,
            encoding_index,
            icons_file_list: settings.icons.contains(crate::settings::Icons::FILE_LIST),
            icons_folder_tree: settings.icons.contains(crate::settings::Icons::FOLDER_TREE),
            match_last_write_time: settings.match_last_write_time,
            replace_gnf_ext: settings.replace_gnf_ext,
            quick_extract_paths: settings.quick_extract_paths.clone(),
            preview_max_w: settings.preview_max_width,
            preview_max_h: settings.preview_max_height,
            previewing: default_preview_extensions()
                .iter()
                .map(|ext| {
                    (
                        ext.to_string(),
                        settings.built_in_previewing.iter().any(|e| e == ext),
                    )
                })
                .collect(),
            associate_files: FileAssociation::get_file_association_enabled(),
            shell_integration: FileAssociation::get_shell_integration_enabled(),
        }
    }

    /// Port of `OptionsForm.SaveChanges` (without the Windows admin elevation
    /// flow, which reports unavailable on Linux).
    pub fn save_into(&self, settings: &mut Settings) {
        settings.recent_files_max_files = self.recent_files_max_files;
        settings.check_for_updates = self.check_for_updates;
        settings.remember_archives = self.remember_archives;
        settings.sort_archive_directories = self.sort_bsa_directories;
        settings.retrieve_real_size = self.retrieve_real_size;
        settings.encoding_code_page = ENCODING_CODE_PAGES[self.encoding_index];

        let mut icons = crate::settings::Icons::NONE;
        if self.icons_file_list {
            icons = icons | crate::settings::Icons::FILE_LIST;
        }
        if self.icons_folder_tree {
            icons = icons | crate::settings::Icons::FOLDER_TREE;
        }
        settings.icons = icons;

        settings.match_last_write_time = self.match_last_write_time;
        settings.replace_gnf_ext = self.replace_gnf_ext;

        settings.quick_extract_paths = self.quick_extract_paths.clone();

        settings.preview_max_width = self.preview_max_w;
        settings.preview_max_height = self.preview_max_h;

        settings.built_in_previewing = self
            .previewing
            .iter()
            .filter(|(_, checked)| *checked)
            .map(|(ext, _)| ext.clone())
            .collect();

        // File association changes (no admin elevation prompt ported; on
        // Linux the .desktop registration usually needs no root).
        let current = FileAssociation::get_file_association_enabled();
        if self.associate_files != current {
            FileAssociation::toggle_association(self.associate_files);
        }
    }

    /// Port of the per-tab "Reset to default" buttons.
    pub fn reset_general(&mut self) {
        let fresh = Settings::default();
        self.recent_files_max_files = fresh.recent_files_max_files;
        self.check_for_updates = fresh.check_for_updates;
        self.remember_archives = fresh.remember_archives;
        self.sort_bsa_directories = fresh.sort_archive_directories;
        self.retrieve_real_size = fresh.retrieve_real_size;
        self.encoding_index = ENCODING_CODE_PAGES
            .iter()
            .position(|&cp| cp == fresh.encoding_code_page)
            .unwrap_or(1);
        self.icons_file_list = fresh.icons.contains(crate::settings::Icons::FILE_LIST);
        self.icons_folder_tree = fresh.icons.contains(crate::settings::Icons::FOLDER_TREE);
    }

    pub fn reset_extraction(&mut self) {
        let fresh = Settings::default();
        self.match_last_write_time = fresh.match_last_write_time;
        self.replace_gnf_ext = fresh.replace_gnf_ext;
    }

    pub fn reset_preview(&mut self) {
        let fresh = Settings::default();
        self.preview_max_w = fresh.preview_max_width;
        self.preview_max_h = fresh.preview_max_height;
        for (ext, checked) in &mut self.previewing {
            *checked = fresh.built_in_previewing.iter().any(|e| e == ext);
        }
    }
}

fn default_preview_extensions() -> &'static [&'static str] {
    &[".dds", ".bmp", ".png", ".jpg", ".txt", ".bat", ".xml", ".lst", ".psc", ".json"]
}

/// Port of `QuickExtractDialog`.
#[derive(Debug, Clone, Default)]
pub struct QuickExtractState {
    pub name: String,
    pub path: String,
    pub use_folder_path: bool,
    pub editing_index: Option<usize>,
    pub error: Option<String>,
}

/// Port of `AboutBox`.
pub struct AboutState;

/// Port of `ExtractArchivesDialog` (checkbox archive list).
#[derive(Debug, Clone)]
pub struct ExtractArchivesState {
    pub names: Vec<String>,
    pub checked: Vec<bool>,
}

/// Outcome of `ExtractArchivesDialog`: the C# checks
/// `dialog.DialogResult != DialogResult.OK` before extracting.
pub enum ExtractArchivesResult {
    Ok(Vec<usize>),
    Cancelled,
}

impl ExtractArchivesState {
    pub fn new(names: Vec<String>) -> Self {
        let checked = vec![true; names.len()];
        Self { names, checked }
    }

    pub fn selected(&self) -> Vec<usize> {
        self.checked
            .iter()
            .enumerate()
            .filter(|(_, &c)| c)
            .map(|(i, _)| i)
            .collect()
    }
}

/// Port of `UnsupportedTexturesDialog` / `UnsupportedTexturesMessageBox`.
pub struct UnsupportedTexturesState {
    /// (full path, format id)
    pub entries: Vec<(String, u8)>,
    pub show_list: bool,
}

// ---------------------------------------------------------------------------
// ---------------------------------------------------------------------------
// Modal rendering (egui windows; `Dialogs::draw` is called from the app loop)
// ---------------------------------------------------------------------------

thread_local! {
    static UNSUPPORTED_RESULT: std::cell::Cell<Option<UnsupportedTextureResult>> =
        const { std::cell::Cell::new(None) };
}

/// Slot bridging the unsupported-textures modal's choice to the extraction
/// caller (`Common.CheckAndHandleUnsupportedTextures`).
pub fn unsupported_result_slot(value: Option<UnsupportedTextureResult>) {
    UNSUPPORTED_RESULT.with(|slot| slot.set(value));
}

pub fn take_unsupported_result() -> Option<UnsupportedTextureResult> {
    UNSUPPORTED_RESULT.with(|slot| slot.take())
}

thread_local! {
    static QUICK_EXTRACT_REQUEST: std::cell::Cell<Option<QuickExtractState>> =
        const { std::cell::Cell::new(None) };
}

/// Requests opening the QuickExtract sub-dialog from within the Options draw.
pub fn open_quick_extract_request(state: Option<QuickExtractState>) {
    QUICK_EXTRACT_REQUEST.with(|slot| slot.set(state));
}

fn take_quick_extract_request() -> Option<QuickExtractState> {
    QUICK_EXTRACT_REQUEST.with(|slot| slot.take())
}

/// The currently open modal.
pub enum Modal {
    Options(OptionsState),
    QuickExtract(QuickExtractState),
    UnsupportedTextures(UnsupportedTexturesState),
    About(AboutState),
    ExtractArchives(ExtractArchivesState),
}

pub struct Dialogs {
    pub modal: Option<Modal>,
    /// Pending message (MessageDialog port).
    pub message: Option<String>,
    /// Pending confirmation (ConfirmDialog port) — answer is stored here.
    pub confirm: Option<(String, Option<bool>)>,
    /// Options state kept alive while the QuickExtract sub-dialog is open.
    options_state: Option<OptionsState>,
    /// Set when the Options modal closes with OK; the app merges it into its
    /// settings and clears it.
    pub applied_options: Option<OptionsState>,
    /// Completed ExtractArchivesDialog result awaiting the app (port of
    /// `dialog.DialogResult == DialogResult.OK` + `dialog.Selected`).
    pub extract_archives_result: Option<Vec<usize>>,
}

impl Default for Dialogs {
    fn default() -> Self {
        Self {
            modal: None,
            message: None,
            confirm: None,
            options_state: None,
            applied_options: None,
            extract_archives_result: None,
        }
    }
}

impl Dialogs {
    /// Port of `Common.ShowMessage`.
    pub fn show_message(&mut self, text: impl Into<String>) {
        self.message = Some(text.into());
    }

    /// Port of `Common.ShowConfirmAsync` — the caller polls
    /// `take_confirm_answer`.
    pub fn show_confirm(&mut self, text: impl Into<String>) {
        self.confirm = Some((text.into(), None));
    }

    /// Returns `Some(true/false)` once the confirm dialog is answered.
    pub fn take_confirm_answer(&mut self) -> Option<bool> {
        if let Some((_, answer)) = &mut self.confirm {
            if answer.is_some() {
                return answer.take();
            }
        }
        None
    }

    /// Opens the Options modal (port of `ShowOptions`).
    pub fn show_options(&mut self, settings: &Settings) {
        self.modal = Some(Modal::Options(OptionsState::from_settings(settings)));
    }

    /// Renders all open dialogs; call once per frame. The modal is taken out
    /// while drawing so closures can borrow the dialog state freely.
    pub fn draw(&mut self, ctx: &egui::Context) {
        // Message dialog
        if let Some(text) = self.message.clone() {
            let mut open = true;
            egui::Window::new("BSA Browser")
                .id(egui::Id::new("dialog_message"))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(&text);
                    ui.add_space(8.0);
                    if ui.button("OK").clicked() {
                        self.message = None;
                    }
                });
            if !open {
                self.message = None;
            }
        }

        // Confirm dialog
        if let Some((text, _)) = &mut self.confirm {
            let text = text.clone();
            let mut open = true;
            egui::Window::new("BSA Browser")
                .id(egui::Id::new("dialog_confirm"))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(&text);
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("Yes").clicked() {
                            if let Some((_, answer)) = &mut self.confirm {
                                *answer = Some(true);
                            }
                        }
                        if ui.button("No").clicked() {
                            if let Some((_, answer)) = &mut self.confirm {
                                *answer = Some(false);
                            }
                        }
                    });
                });
            if !open {
                self.confirm = None;
            }
        }

        if self.modal.is_some() {
            let modal = self.modal.take().unwrap();
            match modal {
                Modal::Options(mut state) => match draw_options(ctx, &mut state) {
                    Some(apply) => self.close_options_with(apply),
                    // A QuickExtract sub-dialog was requested from Options
                    None => {
                        if let Some(qs) = take_quick_extract_request() {
                            self.options_state = Some(state);
                            self.modal = Some(Modal::QuickExtract(qs));
                        } else {
                            self.modal = Some(Modal::Options(state));
                        }
                    }
                },
                Modal::QuickExtract(mut state) => {
                    self.draw_quick_extract_and_apply(ctx, &mut state)
                }
                Modal::UnsupportedTextures(mut state) => {
                    if let Some(result) = draw_unsupported_textures(ctx, &mut state) {
                        unsupported_result_slot(Some(result));
                    } else {
                        self.modal = Some(Modal::UnsupportedTextures(state));
                    }
                }
                Modal::About(_) => {
                    if draw_about(ctx) {
                        self.modal = None;
                    } else {
                        self.modal = Some(Modal::About(AboutState));
                    }
                }
                Modal::ExtractArchives(mut state) => {
                    match draw_extract_archives(ctx, &mut state) {
                        Some(ExtractArchivesResult::Ok(selected)) => {
                            self.modal = None;
                            self.extract_archives_result = Some(selected);
                        }
                        Some(ExtractArchivesResult::Cancelled) => {
                            self.modal = None;
                        }
                        None => {
                            self.modal = Some(Modal::ExtractArchives(state));
                        }
                    }
                }
            }
        }
    }

    /// QuickExtract sub-dialog: applies the result back into the saved
    /// Options state (port of `btnAdd_Click` / `btnEdit_Click`).
    fn draw_quick_extract_and_apply(&mut self, ctx: &egui::Context, state: &mut QuickExtractState) {
        let result = draw_quick_extract(ctx, state);
        if let Some((name, path, use_folder_path)) = result {
            if let Some(options) = &mut self.options_state {
                match state.editing_index {
                    Some(i) if i < options.quick_extract_paths.len() => {
                        options.quick_extract_paths[i] = QuickExtractPath {
                            name,
                            path,
                            use_folder_path,
                        };
                    }
                    _ => options.quick_extract_paths.push(QuickExtractPath {
                        name,
                        path,
                        use_folder_path,
                    }),
                }
            }
            // Return to Options
            if let Some(options) = self.options_state.take() {
                self.modal = Some(Modal::Options(options));
            } else {
                self.modal = None;
            }
        } else if !self.modal.is_some() {
            // canceled/closed: return to Options if it was open before
            if let Some(options) = self.options_state.take() {
                self.modal = Some(Modal::Options(options));
            }
        }
    }

    /// The Options modal's OK/Cancel handling: `apply` merges into settings.
    pub fn close_options_with(&mut self, apply: bool) {
        if let Some(Modal::Options(state)) = self.modal.take() {
            if apply {
                self.applied_options = Some(state);
            }
        }
        self.options_state = None;
    }

    /// Whether any dialog is currently visible.
    pub fn is_open(&self) -> bool {
        self.modal.is_some() || self.message.is_some() || self.confirm.is_some()
    }
}

fn dialog_window<'a>(id: &str, title: &str) -> egui::Window<'a> {
    egui::Window::new(title.to_string())
        .id(egui::Id::new(id))
        .collapsible(false)
        .resizable(false)
}

/// Returns `Some(apply)` when the dialog closes (OK → true, Cancel/X → false).
fn draw_options(ctx: &egui::Context, state: &mut OptionsState) -> Option<bool> {
    let mut outcome: Option<bool> = None;
    let mut show = true;
    dialog_window("dialog_options", "Options")
        .open(&mut show)
        .default_size([560.0, 560.0])
        .show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.heading("General");
                ui.add_space(4.0);
                egui::Grid::new("options_general").num_columns(2).show(ui, |ui| {
                    ui.label("Max recent files:");
                    ui.add(egui::DragValue::new(&mut state.recent_files_max_files).range(0..=100));
                    ui.end_row();
                    ui.checkbox(&mut state.check_for_updates, "Check for updates");
                    ui.end_row();
                    ui.checkbox(&mut state.remember_archives, "Remember open archives");
                    ui.end_row();
                    ui.checkbox(&mut state.sort_bsa_directories, "Sort BSA directories");
                    ui.end_row();
                    ui.checkbox(
                        &mut state.retrieve_real_size,
                        "Retrieve real (uncompressed) size",
                    );
                    ui.end_row();
                    ui.label("Encoding:");
                    egui::ComboBox::from_id_salt("options_encoding")
                        .selected_text(ENCODING_LABELS[state.encoding_index])
                        .show_ui(ui, |ui| {
                            for (i, label) in ENCODING_LABELS.iter().enumerate() {
                                ui.selectable_value(&mut state.encoding_index, i, *label);
                            }
                        });
                    ui.end_row();
                    ui.checkbox(&mut state.icons_file_list, "Show file type icons (file list)");
                    ui.end_row();
                    ui.checkbox(
                        &mut state.icons_folder_tree,
                        "Show file type icons (folder tree)",
                    );
                    ui.end_row();
                });
                if ui.button("Reset to default").clicked() {
                    state.reset_general();
                }

                ui.separator();
                ui.heading("Extraction");
                egui::Grid::new("options_extraction").num_columns(2).show(ui, |ui| {
                    ui.checkbox(&mut state.match_last_write_time, "Match last write time");
                    ui.end_row();
                    ui.checkbox(
                        &mut state.replace_gnf_ext,
                        "Replace GNF extensions (.dds → .gnf)",
                    );
                    ui.end_row();
                });
                if ui.button("Reset to default").clicked() {
                    state.reset_extraction();
                }

                ui.separator();
                ui.heading("Quick Extract paths");
                let rows: Vec<(usize, String, String, bool)> = state
                    .quick_extract_paths
                    .iter()
                    .enumerate()
                    .map(|(i, p)| {
                        (
                            i,
                            p.name.clone(),
                            p.path.clone(),
                            p.use_folder_path,
                        )
                    })
                    .collect();
                for (i, name, path, use_folder) in rows {
                    ui.horizontal(|ui| {
                        ui.label(format!(
                            "{} — {} ({})",
                            name,
                            path,
                            if use_folder { "Yes" } else { "No" }
                        ));
                        if ui.small_button("Edit").clicked() {
                            open_quick_extract_request(Some(QuickExtractState {
                                name,
                                path,
                                use_folder_path: use_folder,
                                editing_index: Some(i),
                                error: None,
                            }));
                        }
                        if ui.small_button("Remove").clicked() {
                            state.quick_extract_paths.remove(i);
                        }
                    });
                }
                if ui.button("Add...").clicked() {
                    open_quick_extract_request(Some(QuickExtractState::default()));
                }

                ui.separator();
                ui.heading("Preview");
                egui::Grid::new("options_preview").num_columns(2).show(ui, |ui| {
                    ui.label("Max resolution:");
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::DragValue::new(&mut state.preview_max_w)
                                .range(16..=4096)
                                .suffix("×"),
                        );
                        ui.add(egui::DragValue::new(&mut state.preview_max_h).range(16..=4096));
                    });
                    ui.end_row();
                });
                ui.label("Built-in previewing:");
                for (ext, checked) in state.previewing.iter_mut() {
                    ui.checkbox(checked, ext.clone());
                }
                if ui.button("Reset to default").clicked() {
                    state.reset_preview();
                }

                ui.separator();
                ui.heading("Integration");
                ui.checkbox(&mut state.associate_files, "Associate .bsa / .ba2 files");
                ui.add_enabled(
                    state.associate_files,
                    egui::Checkbox::new(
                        &mut state.shell_integration,
                        "Shell integration (extract here)",
                    ),
                );

                ui.add_space(8.0);
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("OK").clicked() {
                        outcome = Some(true);
                    }
                    if ui.button("Cancel").clicked() {
                        outcome = Some(false);
                    }
                });
            });
        });
    if outcome.is_none() && show {
        return None;
    }
    outcome.or(Some(false))
}

/// Returns `Some((name, path, useFolderPath))` when OK was pressed with valid
/// fields (port of `btnOK_Click`).
fn draw_quick_extract(
    ctx: &egui::Context,
    state: &mut QuickExtractState,
) -> Option<(String, String, bool)> {
    let mut result = None;
    let mut show = true;
    let mut done = false;
    dialog_window("dialog_quick_extract", "Quick Extract path")
        .open(&mut show)
        .show(ctx, |ui| {
            egui::Grid::new("quick_extract_grid").num_columns(3).show(ui, |ui| {
                ui.label("Name:");
                ui.add(egui::TextEdit::singleline(&mut state.name).desired_width(240.0));
                ui.end_row();
                ui.label("Path:");
                ui.add(egui::TextEdit::singleline(&mut state.path).desired_width(240.0));
                if ui.button("Browse...").clicked() {
                    let mut dialog = rfd::FileDialog::new();
                    if !state.path.is_empty() {
                        dialog = dialog.set_directory(&state.path);
                    }
                    if let Some(folder) = dialog.pick_folder() {
                        state.path = folder.to_string_lossy().into_owned();
                    }
                }
                ui.end_row();
                ui.checkbox(&mut state.use_folder_path, "Preserve folder structure");
                ui.end_row();
            });
            if let Some(error) = &state.error {
                ui.colored_label(egui::Color32::RED, error);
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("OK").clicked() {
                    // Port of btnOK_Click validation
                    if state.name.is_empty() || state.path.is_empty() {
                        state.error = Some("Please fill all fields.".to_string());
                    } else {
                        result = Some((
                            state.name.clone(),
                            state.path.clone(),
                            state.use_folder_path,
                        ));
                        done = true;
                    }
                }
                if ui.button("Cancel").clicked() {
                    done = true;
                }
            });
        });
    if done || !show {
        state.error = None;
    }
    if show && result.is_none() {
        return None;
    }
    result
}

/// Returns `Some(result)` when a choice button was pressed.
fn draw_unsupported_textures(
    ctx: &egui::Context,
    state: &mut UnsupportedTexturesState,
) -> Option<UnsupportedTextureResult> {
    let mut result = None;
    let mut show = true;
    dialog_window("dialog_unsupported_textures", "Unsupported textures")
        .open(&mut show)
        .default_size([480.0, 200.0])
        .show(ctx, |ui| {
            ui.label(
                "The selection contains textures in unsupported DDS formats.\n\
                 They can be skipped, or extracted without a generated DDS header.",
            );
            if ui
                .button(format!("Show list ({})", state.entries.len()))
                .clicked()
            {
                state.show_list = !state.show_list;
            }
            if state.show_list {
                egui::ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
                    for (path, format) in &state.entries {
                        ui.label(format!("{} — format {}", path, format));
                    }
                });
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Skip files").clicked() {
                    result = Some(UnsupportedTextureResult::Skip);
                }
                if ui.button("Extract without header").clicked() {
                    result = Some(UnsupportedTextureResult::ExtractWithoutHeader);
                }
                if ui.button("Cancel").clicked() {
                    result = Some(UnsupportedTextureResult::Cancel);
                }
            });
        });
    if !show {
        return result;
    }
    if result.is_some() {
        return result;
    }
    None
}

/// Returns true when the dialog closes.
fn draw_about(ctx: &egui::Context) -> bool {
    let mut show = true;
    let mut done = false;
    dialog_window("dialog_about", "About BSA Browser")
        .open(&mut show)
        .show(ctx, |ui| {
            ui.heading("BSA Browser");
            // Port of Application.ProductVersion (the repo VERSION file).
            ui.label(format!("Version {}", crate::APP_VERSION));
            ui.add_space(6.0);
            ui.label("A cross-platform Bethesda Archive browser and extractor.");
            ui.add_space(6.0);
            ui.hyperlink_to(
                "GitHub — AlexxEG/BSA_Browser",
                "https://github.com/AlexxEG/BSA_Browser",
            );
            ui.hyperlink_to("Fallout 4 Nexus", "https://www.nexusmods.com/fallout4/mods/17061");
            ui.hyperlink_to(
                "Skyrim SE Nexus",
                "https://www.nexusmods.com/skyrimspecialedition/mods/1756",
            );
            ui.add_space(6.0);
            ui.label("Licensed under the GNU GPL v3.");
            ui.add_space(8.0);
            if ui.button("OK").clicked() {
                done = true;
            }
        });
    if done {
        show = false;
    }
    !show
}

/// Returns true when the dialog closes.
/// Returns `None` while the dialog is open, otherwise the outcome (OK → the
/// checked indices; Cancel or the X button → `Cancelled`, mirroring the C#
/// `DialogResult`).
fn draw_extract_archives(
    ctx: &egui::Context,
    state: &mut ExtractArchivesState,
) -> Option<ExtractArchivesResult> {
    let mut show = true;
    let mut result = None;
    dialog_window("dialog_extract_archives", "Extract archives")
        .open(&mut show)
        .show(ctx, |ui| {
            ui.label("Select the archives to extract:");
            egui::ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
                for (i, name) in state.names.iter().enumerate() {
                    ui.checkbox(&mut state.checked[i], name.clone());
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("OK").clicked() {
                    result = Some(ExtractArchivesResult::Ok(state.selected()));
                }
                if ui.button("Cancel").clicked() {
                    result = Some(ExtractArchivesResult::Cancelled);
                }
            });
        });
    if result.is_some() {
        show = false;
    }
    if show {
        None
    } else {
        result.or(Some(ExtractArchivesResult::Cancelled))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Port of ExtractArchivesDialog: every archive starts checked and
    /// `Selected` returns the checked items in list order.
    #[test]
    fn extract_archives_selection() {
        let mut state = ExtractArchivesState::new(vec!["a.bsa".to_string(), "b.ba2".into(), "c.bsa".into()]);
        assert_eq!(state.checked, vec![true, true, true]);
        state.checked[1] = false;
        assert_eq!(state.selected(), vec![0, 2]);
        state.checked[0] = false;
        state.checked[2] = false;
        // OK with nothing checked → empty selection (C# extracts nothing)
        assert!(state.selected().is_empty());
    }
}
