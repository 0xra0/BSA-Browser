//! Platform shell tests: `IsSupportedFile`, the MRU recent-files list, and
//! the drag-drop validation helpers.

use bsa_browser::platform;

#[test]
fn supported_file_extensions() {
    assert!(platform::is_supported_file("game.bsa"));
    assert!(platform::is_supported_file("texture.BA2"));
    assert!(platform::is_supported_file("fallout.dat"));
    assert!(platform::is_supported_file("audio.snd"));
    assert!(platform::is_supported_file("save.sav"));
    assert!(!platform::is_supported_file("readme.txt"));
    assert!(!platform::is_supported_file("archive.zip"));
}

#[test]
fn recent_files_mru_moves_to_front_and_caps() {
    let mut recent: Vec<String> = Vec::new();

    platform::add_to_recent_files(&mut recent, "a.bsa", 3);
    platform::add_to_recent_files(&mut recent, "b.bsa", 3);
    platform::add_to_recent_files(&mut recent, "c.bsa", 3);
    assert_eq!(recent, ["c.bsa", "b.bsa", "a.bsa"]);

    // Re-adding an existing entry moves it to the front (C# Add(2, item)).
    platform::add_to_recent_files(&mut recent, "a.bsa", 3);
    assert_eq!(recent, ["a.bsa", "c.bsa", "b.bsa"]);

    // Cap trims the oldest entry.
    platform::add_to_recent_files(&mut recent, "d.bsa", 3);
    assert_eq!(recent, ["d.bsa", "a.bsa", "c.bsa"]);

    // Case-insensitive dedup (StringComparer.OrdinalIgnoreCase behavior).
    platform::add_to_recent_files(&mut recent, "D.BSA", 3);
    assert_eq!(recent, ["D.BSA", "a.bsa", "c.bsa"]);

    // Empty paths are ignored.
    platform::add_to_recent_files(&mut recent, "", 3);
    assert_eq!(recent.len(), 3);
}

#[test]
fn drag_drop_validation() {
    let files = vec![
        "mod.bsa".to_string(),
        "textures.BA2".to_string(),
        "junk.txt".to_string(),
        "junk.ZIP".to_string(),
        "other.7z".to_string(),
    ];
    // Distinct unsupported extensions, lower-cased like the C# message.
    assert_eq!(
        platform::unsupported_extensions(&files),
        [".txt", ".zip", ".7z"]
    );

    let all_good = vec!["a.bsa".to_string(), "b.ba2".to_string()];
    assert!(platform::unsupported_extensions(&all_good).is_empty());
}

#[test]
fn temp_path_files_are_ignored_on_drop() {
    let temp = platform::temp_path().join("0").join("preview.png");
    let files = vec![temp.to_string_lossy().into_owned()];
    assert!(platform::all_in_temp_path(&files));

    let outside = vec!["/tmp/other.bsa".to_string()];
    assert!(!platform::all_in_temp_path(&outside));
}

#[test]
fn open_url_runs_quiet_and_falls_back() {
    // The helpers spawn detached (their stdio is silenced); a missing opener
    // falls through to the next candidate.
    bsa_browser::platform::open_url("https://example.invalid");
    bsa_browser::platform::open_containing_folder("/tmp");
}
