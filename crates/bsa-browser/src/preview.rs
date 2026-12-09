//! Port of `BSA Browser/Preview/*` — the preview window manager.
//!
//! The C# previews are separate OS windows; here they are egui floating
//! windows (same behavior: closable, movable, tiled checkerboard background,
//! find bar with yellow match markers, "reached end of file" flash).

use crate::preview_decode::DecodedImage;
use sharp_bsa_ba2::{ArchiveEntry, BinaryReader};
use std::time::{Duration, Instant};

/// DetectHighlighting: ".json" → JavaScript, ".xml" → XML, else Default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Highlighting {
    JavaScript,
    Xml,
    Default,
}

pub fn detect_highlighting(file_name: &str) -> Highlighting {
    match sharp_bsa_ba2::utils::path_utils::extension(file_name)
        .to_lowercase()
        .as_str()
    {
        ".json" => Highlighting::JavaScript,
        ".xml" => Highlighting::Xml,
        _ => Highlighting::Default,
    }
}

pub enum PreviewKind {
    Image {
        image: DecodedImage,
        texture: Option<egui::TextureHandle>,
    },
    Text {
        content: String,
        highlighting: Highlighting,
        find: String,
        case_sensitive: bool,
        /// Caret position (char offset) after the last match, for Find Next.
        last_match_end: Option<usize>,
        /// "Reached end of file" flash visibility (`ReachedEOD`).
        reached_eod_until: Option<Instant>,
        /// Row to scroll to after a find.
        scroll_to_row: Option<usize>,
    },
}

pub struct PreviewWindow {
    pub id: egui::Id,
    pub title: String,
    pub open: bool,
    pub kind: PreviewKind,
    /// Entry for the text viewer's File → Extract.
    pub entry: Option<ArchiveEntry>,
}

/// "Open with the system shell" (`Process.Start` with UseShellExecute /
/// `ShellExecute.OpenWith`).
pub fn open_externally(path: &str) {
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("cmd")
        .args(["/C", "start", "", path])
        .spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(path).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(path).spawn();
}

pub struct PreviewManager {
    next_id: u64,
    pub windows: Vec<PreviewWindow>,
}

impl Default for PreviewManager {
    fn default() -> Self {
        Self {
            next_id: 0,
            windows: Vec::new(),
        }
    }
}

impl PreviewManager {
    /// Port of `DDSViewer` construction: decode, downscale to
    /// PreviewMaxResolution, build the title
    /// `"{filename} - {format} - {W}x{H}[- Scaled WxH]"`.
    pub fn open_image(
        &mut self,
        filename: &str,
        data: Vec<u8>,
        max_w: u32,
        max_h: u32,
    ) -> Result<(), String> {
        let ext = sharp_bsa_ba2::utils::path_utils::extension(filename).to_lowercase();
        let decoded = if ext == ".dds" {
            crate::preview_decode::decode_dds(&data)
        } else {
            crate::preview_decode::decode_image(&data)
        }
        .map_err(|e| e.to_string())?;

        let original = (decoded.width, decoded.height);
        let resized = crate::preview_decode::resize_to_max(&decoded, max_w, max_h);
        let scaled = resized.width != original.0 || resized.height != original.1;

        let mut title = filename.to_string();
        if !resized.format_name.is_empty() {
            title += &format!(" - {}", resized.format_name);
        }
        title += &format!(" - {}x{}", original.0, original.1);
        if scaled {
            title += &format!(" - Scaled {}x{}", resized.width, resized.height);
        }

        self.next_id += 1;
        self.windows.push(PreviewWindow {
            id: egui::Id::new(("preview", self.next_id)),
            title,
            open: true,
            kind: PreviewKind::Image {
                image: resized,
                texture: None,
            },
            entry: None,
        });
        Ok(())
    }

    /// Port of `new TextViewer(entry)`.
    pub fn open_text(&mut self, entry: ArchiveEntry) -> Result<(), String> {
        let mut reader = BinaryReader::new(
            &entry.archive.full_path,
            entry.archive.encoding_hint(),
        )
        .map_err(|e| e.to_string())?;
        let content = entry
            .get_data_stream(&mut reader)
            .map_err(|e| e.to_string())?;
        // The C# uses StreamReader (default UTF-8 detection); decode lossily.
        let content = String::from_utf8_lossy(&content).into_owned();

        let highlighting = detect_highlighting(&entry.file_name());
        let title = entry.file_name();

        self.next_id += 1;
        self.windows.push(PreviewWindow {
            id: egui::Id::new(("preview", self.next_id)),
            title,
            open: true,
            kind: PreviewKind::Text {
                content,
                highlighting,
                find: String::new(),
                case_sensitive: false,
                last_match_end: None,
                reached_eod_until: None,
                scroll_to_row: None,
            },
            entry: Some(entry),
        });
        Ok(())
    }

    pub fn is_empty(&self) -> bool {
        self.windows.is_empty()
    }

    /// Renders all open preview windows; closed ones are removed.
    pub fn render(&mut self, ctx: &egui::Context) {
        for i in (0..self.windows.len()).rev() {
            let mut window = self.windows.swap_remove(i);
            let mut open = window.open;
            let id = window.id;

            egui::Window::new(window.title.clone())
                .id(id)
                .open(&mut open)
                .resizable(true)
                .collapsible(false)
                .default_size([700.0, 600.0])
                .show(ctx, |ui| match &mut window.kind {
                    PreviewKind::Image { image, texture } => {
                        draw_image_viewer(ui, image, texture);
                    }
                    PreviewKind::Text {
                        content,
                        highlighting,
                        find,
                        case_sensitive,
                        last_match_end,
                        reached_eod_until,
                        scroll_to_row,
                    } => {
                        draw_text_viewer(
                            ui,
                            content,
                            *highlighting,
                            find,
                            case_sensitive,
                            last_match_end,
                            reached_eod_until,
                            scroll_to_row,
                            window.entry.as_ref(),
                        );
                    }
                });

            window.open = open;
            if open {
                self.windows.insert(i, window);
            }
        }
    }
}

/// Port of `DDSViewer.CreateBackground` — 16px white/light-gray checkerboard
/// tiled behind the image.
fn draw_checkerboard(ui: &mut egui::Ui) {
    let painter = ui.painter();
    let rect = ui.clip_rect();
    let size = 16.0;
    let white = egui::Color32::WHITE;
    let gray = egui::Color32::LIGHT_GRAY;
    let start_col = (rect.left() / size).floor() as i32;
    let start_row = (rect.top() / size).floor() as i32;
    let cols = (rect.width() / size).ceil() as i32 + 2;
    let rows = (rect.height() / size).ceil() as i32 + 2;
    for row in start_row..(start_row + rows) {
        for col in start_col..(start_col + cols) {
            let even = (col + row).rem_euclid(2) == 0;
            let color = if even { white } else { gray };
            let x = col as f32 * size;
            let y = row as f32 * size;
            painter.rect_filled(
                egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(size, size)),
                0.0,
                color,
            );
        }
    }
}

/// Image body: checkerboard + Zoom (fit) or CenterImage, port of the
/// `DDSViewer_Resize` logic.
fn draw_image_viewer(ui: &mut egui::Ui, image: &DecodedImage, texture: &mut Option<egui::TextureHandle>) {
    draw_checkerboard(ui);

    let inner = egui::Vec2::new(image.width as f32, image.height as f32);
    let available = ui.available_size();
    let zoom = available.x < inner.x || available.y < inner.y;
    let draw_size = if zoom {
        let scale = (available.x / inner.x).min(available.y / inner.y).min(1.0);
        inner * scale
    } else {
        inner
    };

    let texture = texture.get_or_insert_with(|| {
        let color =
            egui::ColorImage::from_rgba_unmultiplied([image.width, image.height], &image.rgba);
        ui.ctx().load_texture("preview", color, egui::TextureOptions::NEAREST)
    });

    let tex_id = texture.id();
    let shown = egui::Image::new(egui::load::SizedTexture::new(tex_id, texture.size_vec2()))
        .fit_to_exact_size(draw_size);
    ui.centered_and_justified(|ui| {
        ui.add(shown);
    });
}

/// Port of the TextViewer body.
#[allow(clippy::too_many_arguments)]
fn draw_text_viewer(
    ui: &mut egui::Ui,
    content: &str,
    highlighting: Highlighting,
    find: &mut String,
    case_sensitive: &mut bool,
    last_match_end: &mut Option<usize>,
    reached_eod_until: &mut Option<Instant>,
    scroll_to_row: &mut Option<usize>,
    entry: Option<&ArchiveEntry>,
) {
    ui.horizontal(|ui| {
        // Port of the menu: File → Extract.
        ui.menu_button("File", |ui| {
            if let Some(entry) = entry {
                if ui.button("Extract...").clicked() {
                    ui.close_menu();
                    if let Some(dest) = rfd::FileDialog::new()
                        .set_file_name(entry.file_name())
                        .save_file()
                    {
                        let dest = dest.to_string_lossy().into_owned();
                        let folder = sharp_bsa_ba2::utils::path_utils::directory_name(&dest)
                            .unwrap_or_default();
                        let name = sharp_bsa_ba2::utils::path_utils::file_name(&dest);
                        let mut entry = entry.clone();
                        if let Ok(mut reader) = BinaryReader::new(
                            &entry.archive.full_path,
                            entry.archive.encoding_hint(),
                        ) {
                            let _ = entry.extract_as(&mut reader, &folder, false, &name);
                        }
                    }
                }
            }
            if ui.button("Exit").clicked() {
                ui.close_menu();
            }
        });
    });
    ui.separator();

    // Find bar (txtFind + chbCaseSensitive + Find Next/Previous + EOD label).
    let mut do_next = false;
    let mut do_prev = false;
    ui.horizontal(|ui| {
        ui.label("Find:");
        ui.add(egui::TextEdit::singleline(find).desired_width(220.0));
        ui.checkbox(case_sensitive, "Match case");
        do_next = ui.button("Next").clicked();
        do_prev = ui.button("Previous").clicked();
        if let Some(until) = reached_eod_until {
            if Instant::now() < *until {
                ui.colored_label(egui::Color32::ORANGE, "Reached end of file");
            } else {
                *reached_eod_until = None;
            }
        }
    });
    ui.separator();

    if do_next {
        match find_from(content, find, *case_sensitive, *last_match_end, false) {
            Some((offset, end)) => {
                *last_match_end = Some(end);
                *scroll_to_row = Some(line_of_offset(content, offset));
                *reached_eod_until = None;
            }
            None => {
                // ReachedEOD: flash the label for 2 seconds.
                *reached_eod_until = Some(Instant::now() + DURATION_EOD_FLASH);
                *last_match_end = None;
            }
        }
    }
    if do_prev {
        match find_from(content, find, *case_sensitive, *last_match_end, true) {
            Some((offset, end)) => {
                *last_match_end = Some(end);
                *scroll_to_row = Some(line_of_offset(content, offset));
                *reached_eod_until = None;
            }
            None => {
                *reached_eod_until = Some(Instant::now() + DURATION_EOD_FLASH);
                *last_match_end = None;
            }
        }
    }

    // Text lines, virtualized; monospace; syntax colors + yellow markers.
    let line_height = ui.text_style_height(&egui::TextStyle::Monospace);
    let total_lines = content.lines().count().max(1);
    let needle = if find.is_empty() {
        None
    } else {
        Some(if *case_sensitive {
            find.clone()
        } else {
            find.to_lowercase()
        })
    };

    let mut area = egui::ScrollArea::both().auto_shrink([false, false]);
    if let Some(row) = scroll_to_row {
        area = area.vertical_scroll_offset(*row as f32 * line_height);
    }
    area.show(ui, |ui| {
        for line in content.lines() {
            let job = build_line_job(line, highlighting, needle.as_deref(), *case_sensitive);
            ui.add(egui::Label::new(job).wrap_mode(egui::TextWrapMode::Extend));
        }
        // Preserve trailing-newline content height.
        if content.ends_with('\n') {
            ui.add_space(line_height);
        }
        let _ = total_lines;
    });
}

fn line_of_offset(content: &str, offset: usize) -> usize {
    content[..offset.min(content.len())].matches('\n').count()
}

/// Port of `findNextMenuItem_Click` / `findPreviousMenuItem_Click`.
fn find_from(
    content: &str,
    find: &str,
    case_sensitive: bool,
    last_match_end: Option<usize>,
    backwards: bool,
) -> Option<(usize, usize)> {
    if find.is_empty() {
        return None;
    }
    let (hay, needle) = if case_sensitive {
        (content.to_string(), find.to_string())
    } else {
        (content.to_lowercase(), find.to_lowercase())
    };

    if backwards {
        let end = last_match_end
            .unwrap_or(hay.len())
            .saturating_sub(needle.len());
        hay[..end].rfind(&needle).map(|rel| (rel, rel + needle.len()))
    } else {
        let start = last_match_end.unwrap_or(0);
        hay[start..]
            .find(&needle)
            .map(|rel| (start + rel, start + rel + needle.len()))
    }
}

const DURATION_EOD_FLASH: Duration = Duration::from_millis(2000);

/// Byte range of each search match in `line` (for yellow markers).
fn match_ranges(line: &str, needle: Option<&str>, case_sensitive: bool) -> Vec<(usize, usize)> {
    let Some(needle) = needle else { return Vec::new() };
    if needle.is_empty() {
        return Vec::new();
    }
    let hay = if case_sensitive {
        line.to_string()
    } else {
        line.to_lowercase()
    };
    let mut ranges = Vec::new();
    let mut start = 0usize;
    while let Some(rel) = hay[start..].find(needle) {
        ranges.push((start + rel, start + rel + needle.len()));
        start += rel + needle.len();
    }
    ranges
}

/// Builds one monospace `LayoutJob` for a text line: syntax colors plus yellow
/// background blocks on search matches (port of `HighlightText` + AvaloniaEdit
/// highlighting). Works on byte offsets so colors and markers compose.
fn build_line_job(
    line: &str,
    highlighting: Highlighting,
    needle: Option<&str>,
    case_sensitive: bool,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let markers = match_ranges(line, needle, case_sensitive);

    let spans = tokenize_line(line, highlighting);
    for (start, end, color) in spans {
        // Split the span on match boundaries to overlay markers.
        let mut pos = start;
        loop {
            if pos >= end {
                break;
            }
            if let Some(&(m_start, m_end)) = markers
                .iter()
                .find(|(ms, me)| *ms < end && *me > pos && *ms <= pos)
                .or_else(|| markers.iter().find(|(ms, _)| *ms > pos && *ms < end))
            {
                let seg_start = m_start.max(pos);
                let seg_end = m_end.min(end);
                if seg_start > pos {
                    push_span(&mut job, &line[pos..seg_start], color, false);
                }
                push_span(&mut job, &line[seg_start..seg_end], color, true);
                pos = seg_end;
            } else {
                push_span(&mut job, &line[pos..end], color, false);
                pos = end;
            }
        }
    }
    job
}

fn push_span(job: &mut egui::text::LayoutJob, text: &str, color: Option<egui::Color32>, highlighted: bool) {
    if text.is_empty() {
        return;
    }
    let mut fmt = egui::TextFormat::simple(
        egui::FontId::monospace(13.0),
        color.unwrap_or(egui::Color32::from_rgb(220, 220, 220)),
    );
    if highlighted {
        fmt.background = egui::Color32::YELLOW;
        // Solid block style: black text on yellow, like the C# TextMarker.
        fmt.color = egui::Color32::BLACK;
    }
    job.append(text, 0.0, fmt);
}

/// Simple per-line token coloring for JSON/XML; returns (start, end, color).
fn tokenize_line(line: &str, highlighting: Highlighting) -> Vec<(usize, usize, Option<egui::Color32>)> {
    let mut out: Vec<(usize, usize, Option<egui::Color32>)> = Vec::new();
    match highlighting {
        Highlighting::JavaScript => {
            // JSON: keys (before ':') in light blue, strings in orange,
            // numbers/booleans/null in cyan.
            let key_color = egui::Color32::from_rgb(156, 220, 254);
            let string_color = egui::Color32::from_rgb(206, 145, 120);
            let number_color = egui::Color32::from_rgb(181, 206, 168);
            let bytes = line.as_bytes();
            let mut i = 0usize;
            while i < bytes.len() {
                if bytes[i] == b'"' {
                    if let Some(end_rel) = line[i + 1..].find('"') {
                        let end = i + end_rel + 2;
                        let after_key = line[end..].trim_start().starts_with(':');
                        out.push((i, end, Some(if after_key { key_color } else { string_color })));
                        i = end;
                    } else {
                        out.push((i, line.len(), Some(string_color)));
                        i = line.len();
                    }
                } else {
                    // Plain run until next quote
                    let start = i;
                    while i < bytes.len() && bytes[i] != b'"' {
                        i += 1;
                    }
                    let text = &line[start..i];
                    let t = text.trim();
                    let colored = if !t.is_empty()
                        && (t.parse::<f64>().is_ok() || t == "true" || t == "false" || t == "null")
                    {
                        Some(number_color)
                    } else {
                        None
                    };
                    out.push((start, i, colored));
                }
            }
        }
        Highlighting::Xml => {
            // Tags in blue, quoted attribute values in orange.
            let tag_color = egui::Color32::from_rgb(128, 191, 225);
            let string_color = egui::Color32::from_rgb(206, 145, 120);
            let bytes = line.as_bytes();
            let mut i = 0usize;
            let mut in_tag = false;
            while i < bytes.len() {
                if bytes[i] == b'<' {
                    let start = i;
                    i += 1;
                    in_tag = true;
                    while i < bytes.len() {
                        if bytes[i] == b'>' {
                            i += 1;
                            out.push((start, i, Some(tag_color)));
                            in_tag = false;
                            break;
                        } else if bytes[i] == b'"' {
                            if let Some(end_rel) = line[i + 1..].find('"') {
                                i += end_rel + 2;
                                out.push((start, i, Some(string_color)));
                                // continue scanning inside the tag
                                continue;
                            } else {
                                i = line.len();
                                out.push((start, i, Some(string_color)));
                                break;
                            }
                        } else {
                            i += 1;
                        }
                    }
                } else {
                    let start = i;
                    while i < bytes.len() && bytes[i] != b'<' {
                        i += 1;
                    }
                    out.push((start, i, None));
                }
            }
            let _ = in_tag;
        }
        Highlighting::Default => {
            out.push((0, line.len(), None));
        }
    }
    out
}
