//! Port of the platform shell bits: `Program.cs` (single-instance mutex +
//! IPC, temp path, args), the drag-drop handlers (`File_DragOver` /
//! `File_DragDrop`) and `AddToRecentFiles` / `IsSupportedFile`.

use std::path::{Path, PathBuf};

/// Port of `Program.TempPath`.
pub fn temp_path() -> PathBuf {
    std::env::temp_dir().join("bsa_browser")
}

/// Port of `BSABrowser.IsSupportedFile`.
pub fn is_supported_file(file: &str) -> bool {
    matches!(
        sharp_bsa_ba2::utils::path_utils::extension(file).to_lowercase().as_str(),
        ".bsa" | ".ba2" | ".dat" | ".snd" | ".sav"
    )
}

/// Port of `AddToRecentFiles` — move-to-front MRU capped at `max_files`.
pub fn add_to_recent_files(recent: &mut Vec<String>, file: &str, max_files: i32) {
    if file.is_empty() {
        return;
    }
    // RecentListContains + Remove + Add(2, item): move to the front.
    recent.retain(|f| !f.eq_ignore_ascii_case(file));
    recent.insert(0, file.to_string());
    let max = max_files.max(0) as usize;
    if recent.len() > max {
        recent.truncate(max);
    }
}

/// Port of the File_DragDrop validation: returns the unsupported extensions
/// (for the message) when any file is unsupported.
pub fn unsupported_extensions(files: &[String]) -> Vec<String> {
    let mut exts: Vec<String> = Vec::new();
    for file in files {
        if !is_supported_file(file) {
            let ext = sharp_bsa_ba2::utils::path_utils::extension(file).to_lowercase();
            if !exts.contains(&ext) {
                exts.push(ext);
            }
        }
    }
    exts
}

/// Port of `if (files.All(x => x.StartsWith(Program.TempPath))) return;`
pub fn all_in_temp_path(files: &[String]) -> bool {
    let temp = temp_path();
    files
        .iter()
        .all(|f| Path::new(f).starts_with(&temp))
}

// ---------------------------------------------------------------------------
// Single-instance enforcement
// ---------------------------------------------------------------------------

pub enum SingleInstanceResult {
    /// This process is the first instance; received args are delivered via
    /// the returned receiver.
    First(std::sync::mpsc::Receiver<Vec<String>>),
    /// Another instance is running; the args were forwarded to it.
    Forwarded,
    /// Enforcement unavailable (proceed as first instance).
    Unavailable,
}

/// Port of `Program.Main`'s named mutex + IPC: on Unix a domain socket in the
/// temp dir takes the mutex's role; a second instance forwards its args over
/// the socket instead of writing the `bsa_browser_ipc.txt` temp file.
// On Windows the named-mutex enforcement lands with the windows-sys pass;
    // the stub path never reads args (clippy::unused_variables).
    #[cfg_attr(windows, allow(unused_variables))]
    pub fn enforce_single_instance(args: &[String]) -> SingleInstanceResult {
    #[cfg(unix)]
    {
        let sock_path = std::env::temp_dir().join("bsa_browser.sock");
        let _ = std::fs::remove_file(&sock_path); // stale socket from a crash

        match std::os::unix::net::UnixListener::bind(&sock_path) {
            Ok(listener) => {
                let (tx, rx) = std::sync::mpsc::channel::<Vec<String>>();
                std::thread::spawn(move || {
                    for stream in listener.incoming().flatten() {
                        // Each connection forwards one newline-separated arg list.
                        use std::io::Read;
                        let mut stream = stream;
                        let mut buf = String::new();
                        if stream.read_to_string(&mut buf).is_ok() {
                            let args: Vec<String> =
                                buf.lines().map(|l| l.to_string()).collect();
                            if !args.is_empty() {
                                let _ = tx.send(args);
                            }
                        }
                    }
                });
                let _ = args;
                SingleInstanceResult::First(rx)
            }
            Err(_) => {
                // Another instance holds the socket — forward the args.
                if args.is_empty() {
                    return SingleInstanceResult::Forwarded;
                }
                use std::io::Write;
                if let Ok(mut stream) =
                    std::os::unix::net::UnixStream::connect(&sock_path)
                {
                    let payload = args.join("\n");
                    let _ = stream.write_all(payload.as_bytes());
                }
                SingleInstanceResult::Forwarded
            }
        }
    }
    #[cfg(windows)]
    {
        // Windows named-mutex enforcement ports with the windows-sys pass;
        // behave as the first instance meanwhile.
        SingleInstanceResult::Unavailable
    }
}

/// Port of the `--associate` / `--associate-disable` / `--integration` /
/// `--integration-disable` argument handling (`FileAssociation.ParseArgs`).
/// Returns true when the args were association flags and the process should
/// exit after toggling.
pub fn handle_association_args(args: &[String]) -> bool {
    let mut associate = false;
    let mut associate_disable = false;
    for arg in args {
        match arg.to_lowercase().as_str() {
            "--associate" => associate = true,
            "--associate-disable" => associate_disable = true,
            _ => {}
        }
    }
    if !associate && !associate_disable {
        return false;
    }
    crate::dialogs::FileAssociation::toggle_association(associate && !associate_disable);
    true
}

/// Spawns a helper with its stdio detached: desktop helpers (xdg-open
/// dispatching to KDE's Qt binaries, portal services) print noise like
/// `qt.qpa.services: Failed to register with host portal ...` that must not
/// land in the app's terminal.
#[cfg(not(target_os = "windows"))]
fn spawn_quiet(cmd: &mut std::process::Command) -> bool {
    use std::process::Stdio;
    let result = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    result.is_ok()
}

/// Port of `Process.Start(url)` — opens the URL in the default browser.
/// Tries the standard openers in turn; every child runs stdio-detached.
pub fn open_url(url: &str) {
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        for opener in [
            ["xdg-open", url],
            ["gio", "open"],
            ["kde-open", url],
        ] {
            if spawn_quiet(
                std::process::Command::new(opener[0]).args(&opener[1..]),
            ) {
                return;
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        let _ = spawn_quiet(std::process::Command::new("open").arg(url));
    }
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("explorer").arg(url).spawn();
    }
}

/// Port of `Common.OpenContainingDirectory` / `ShellExecute.OpenContainingFolder`:
/// reveals the containing folder of `path` in the desktop's file manager
/// (stdio-detached, like `open_url`).
pub fn open_containing_folder(path: &str) {
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        for opener in [
            ["xdg-open", path],
            ["gio", "open"],
            ["kde-open", path],
        ] {
            if spawn_quiet(
                std::process::Command::new(opener[0]).args(&opener[1..]),
            ) {
                return;
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        let _ = spawn_quiet(std::process::Command::new("open").arg(path));
    }
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("explorer").arg(path).spawn();
    }
}

/// Port of `Program.CreateTempDirectory`: the first free numbered directory
/// under TempPath, created and returned with a trailing separator.
pub fn create_temp_directory() -> std::path::PathBuf {
    let base = temp_path();
    let _ = std::fs::create_dir_all(&base);
    for i in 0..32000 {
        let tmp = base.join(i.to_string());
        if !tmp.exists() {
            let _ = std::fs::create_dir_all(&tmp);
            return tmp;
        }
    }
    base
}

/// Percent-encodes a path for a `file://` URI (the RFC 1738 reserved set,
/// matching what file managers emit for `text/uri-list`).
pub fn uri_encode_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len() + 8);
    for b in path.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'!' | b'~'
            | b'*' | b'\'' | b'(' | b')' | b'/' => out.push(b as char),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

#[cfg(feature = "x11-clipboard")]
mod x11_clipboard {
    use super::uri_encode_path;
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{
        ConnectionExt as _, CreateWindowAux, EventMask, PropMode, SelectionNotifyEvent,
        WindowClass, SELECTION_NOTIFY_EVENT,
    };
    use x11rb::protocol::Event;

    /// Offers a file list on the X CLIPBOARD selection (the way file
    /// managers consume copied files): owns the selection from a background
    /// connection and serves `TARGETS`, `text/uri-list`,
    /// `text/x-special/gnome-copied-files` and plain-text targets until the
    /// ownership is taken away or the process exits. The C# passes the file
    /// list through `DoDragDrop` (OLE); egui/winit has no drag-out hook, so
    /// this is the documented port of the same user outcome.
    pub fn offer_files(paths: Vec<String>) {
        std::thread::spawn(move || {
            if run_owner(paths).is_err() {
                // No X server (or clipboard failure): nothing to offer.
            }
        });
    }

    fn intern(conn: &impl Connection, name: &str) -> Result<u32, String> {
        conn.intern_atom(false, name.as_bytes())
            .map_err(|e| e.to_string())?
            .reply()
            .map(|r| r.atom)
            .map_err(|e| e.to_string())
    }

    fn run_owner(paths: Vec<String>) -> Result<(), String> {
        let (conn, screen_num) = x11rb::connect(None).map_err(|e| e.to_string())?;
        let screen = &conn.setup().roots[screen_num];
        let win = conn
            .generate_id()
            .map_err(|e| e.to_string())?;
        conn.create_window(
            screen.root_depth,
            win,
            screen.root,
            -1,
            -1,
            1,
            1,
            0,
            WindowClass::INPUT_OUTPUT,
            screen.root_visual,
            &CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE),
        )
        .map_err(|e| e.to_string())?;
        conn.flush().map_err(|e| e.to_string())?;
        conn.flush().map_err(|e| e.to_string())?;

        let clipboard = intern(&conn, "CLIPBOARD")?;
        let targets = intern(&conn, "TARGETS")?;
        let uri_list = intern(&conn, "text/uri-list")?;
        let gnome = intern(&conn, "text/x-special/gnome-copied-files")?;
        let utf8 = intern(&conn, "UTF8_STRING")?;
        let string = intern(&conn, "STRING")?;
        let text = intern(&conn, "TEXT")?;
        let compound = intern(&conn, "COMPOUND_TEXT")?;

        conn.set_selection_owner(win, clipboard, x11rb::CURRENT_TIME)
            .map_err(|e| e.to_string())?;
        conn.flush().map_err(|e| e.to_string())?;

        // The payload variants.
        let uris: Vec<String> = paths
            .iter()
            .map(|p| format!("file://{}", uri_encode_path(p)))
            .collect();
        let uri_data = uris.join("\r\n");
        let gnome_data = format!("copy\n{}", uris.join("\n"));
        let plain = paths.join("\n");

        loop {
            let event = conn.wait_for_event().map_err(|e| e.to_string())?;
            match event {
                Event::SelectionRequest(req) => {
                    let (target, data): (u32, Vec<u8>) = if req.target == targets {
                        (
                            targets,
                            [uri_list, gnome, utf8, string, text, compound, targets]
                                .iter()
                                .flat_map(|a| a.to_ne_bytes())
                                .collect(),
                        )
                    } else if req.target == uri_list {
                        (uri_list, uri_data.as_bytes().to_vec())
                    } else if req.target == gnome {
                        (gnome, gnome_data.as_bytes().to_vec())
                    } else if req.target == utf8
                        || req.target == string
                        || req.target == text
                        || req.target == compound
                    {
                        (utf8, plain.as_bytes().to_vec())
                    } else {
                        (0, Vec::new())
                    };
                    let _ = conn.change_property(
                        PropMode::REPLACE,
                        req.requestor,
                        req.property,
                        target,
                        8,
                        data.len() as u32,
                        &data,
                    );
                    let _ = conn
                        .send_event(
                            false,
                            req.requestor,
                            EventMask::NO_EVENT,
                            SelectionNotifyEvent {
                                response_type: SELECTION_NOTIFY_EVENT,
                                sequence: req.sequence,
                                time: req.time,
                                requestor: req.requestor,
                                selection: req.selection,
                                target: req.target,
                                property: if data.is_empty() { 0 } else { req.property },
                            },
                        )
                        .map_err(|e| e.to_string());
                    conn.flush().map_err(|e| e.to_string())?;
                }
                Event::SelectionClear(_) => {
                    // Ownership taken by another application.
                    return Ok(());
                }
                _ => {}
            }
        }
    }
}

#[cfg(feature = "x11-clipboard")]
pub use x11_clipboard::offer_files;

#[cfg(not(feature = "x11-clipboard"))]
/// No-op on platforms without the clipboard file offer.
pub fn offer_files(_paths: Vec<String>) {}
