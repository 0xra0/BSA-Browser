//! Compare engine tests: synthetic BSAs classified into Removed / Added /
//! Changed / Identical, filtered and sorted as the C# `CompareForm` does.

use bsa_browser::compare::{self, CompareEvent, CompareType};
use bsa_browser::sorting::natural_compare;
use sharp_bsa_ba2::{Archive, TextEncoding};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

/// Builds an Oblivion-style uncompressed BSA from (folder, name, content)
/// triples, with folder names + name table.
fn build_bsa(files: &[(&str, &str, &[u8])]) -> Vec<u8> {
    let mut b = Vec::new();
    let w32 = |v: &mut Vec<u8>, x: u32| v.extend_from_slice(&x.to_le_bytes());
    w32(&mut b, 0x0041_5342);
    w32(&mut b, 0x67);
    w32(&mut b, 0); // folder record offset
    w32(&mut b, 0x3); // archive flags
    // Distinct folders
    let mut folders: Vec<&str> = Vec::new();
    for (folder, _, _) in files {
        if !folders.contains(folder) {
            folders.push(folder);
        }
    }
    w32(&mut b, folders.len() as u32);
    w32(&mut b, files.len() as u32);
    w32(&mut b, 0);
    w32(&mut b, 0);
    w32(&mut b, 0x1);

    // Folder records: hash, fileCount, offset (u32, non-SSE)
    for folder in &folders {
        let count = files.iter().filter(|(f, _, _)| f == folder).count() as u32;
        b.extend_from_slice(&1u64.to_le_bytes()); // hash
        w32(&mut b, count);
        w32(&mut b, 0); // offset
    }

    // Layout: per folder → name byte+NUL, then all its file records.
    let mut name_table = Vec::new();
    let mut record_positions = Vec::new();
    let mut data_blocks: Vec<Vec<u8>> = Vec::new();

    for folder in &folders {
        b.push(folder.len() as u8 + 1);
        b.extend_from_slice(folder.as_bytes());
        b.push(0);

        for (folder_i, name, content) in files {
            if folder_i != folder {
                continue;
            }
            b.extend_from_slice(&1u64.to_le_bytes()); // hash
            w32(&mut b, content.len() as u32);
            record_positions.push(b.len());
            w32(&mut b, 0); // offset placeholder

            name_table.extend_from_slice(name.as_bytes());
            name_table.push(0);
            data_blocks.push(content.to_vec());
        }
    }

    b.extend_from_slice(&name_table);
    for payload in &data_blocks {
        b.extend_from_slice(payload);
    }

    let data_start = (b.len() - data_blocks.iter().map(|d| d.len()).sum::<usize>()) as u32;
    let mut running = data_start;
    for (idx, payload) in data_blocks.iter().enumerate() {
        b[record_positions[idx]..record_positions[idx] + 4]
            .copy_from_slice(&running.to_le_bytes());
        running += payload.len() as u32;
    }
    b
}

fn write_and_open(dir: &tempfile::TempDir, name: &str, bytes: &[u8]) -> Archive {
    let path = dir.path().join(name);
    std::fs::write(&path, bytes).unwrap();
    Archive::open_with(&path, TextEncoding::Utf7, false, false).unwrap()
}

fn run_compare(a: &Archive, b: &Archive) -> Vec<compare::CompareItem> {
    let rx = compare::start_compare(a, b, Arc::new(AtomicBool::new(false)));
    loop {
        match rx.recv().unwrap() {
            CompareEvent::Completed(items) => return items,
            CompareEvent::Cancelled => panic!("unexpected cancel"),
            CompareEvent::Progress(_) => {}
        }
    }
}

#[test]
fn classify_added_removed_changed_identical() {
    let dir = tempfile::tempdir().unwrap();

    let a_bytes = build_bsa(&[
        ("textures", "same.dds", b"identical-bytes"),
        ("textures", "changed.dds", b"version-A"),
        ("textures", "onlyA.dds", b"only-in-a"),
    ]);
    let b_bytes = build_bsa(&[
        ("textures", "same.dds", b"identical-bytes"),
        ("textures", "changed.dds", b"version-B-longer"),
        ("textures", "onlyB.dds", b"only-in-b"),
    ]);

    let a = write_and_open(&dir, "a.bsa", &a_bytes);
    let b = write_and_open(&dir, "b.bsa", &b_bytes);

    // Union of both archives: same, changed, onlyA, onlyB.
    let files = run_compare(&a, &b);
    assert_eq!(files.len(), 4);

    // Sorted by type ordinal (Removed=1, Added=2, Changed=3, Identical=4),
    // then natural path order. Archive paths carry the platform separator
    // (C# NormalizePath quirk).
    let sep = std::path::MAIN_SEPARATOR;
    assert_eq!(files[0].type_, CompareType::Removed);
    assert_eq!(files[0].full_path, format!("textures{sep}onlyA.dds"));
    assert_eq!(files[1].type_, CompareType::Added);
    assert_eq!(files[1].full_path, format!("textures{sep}onlyB.dds"));
    assert_eq!(files[2].type_, CompareType::Changed);
    assert_eq!(files[2].full_path, format!("textures{sep}changed.dds"));
    assert_eq!(files[3].type_, CompareType::Identical);
    assert_eq!(files[3].full_path, format!("textures{sep}same.dds"));
}

#[test]
fn compare_streams_detects_difference() {
    let dir = tempfile::tempdir().unwrap();
    let s1 = dir.path().join("s1.bin");
    let s2 = dir.path().join("s2.bin");
    let s3 = dir.path().join("s3.bin");
    let content = [b'a'; 66];
    std::fs::write(&s1, &content).unwrap();
    std::fs::write(&s2, &content).unwrap();
    let mut last_diff = content;
    last_diff[65] = b'b'; // differs only in the last byte
    std::fs::write(&s3, &last_diff).unwrap();

    let mut ra = sharp_bsa_ba2::BinaryReader::new(&s1, TextEncoding::Utf7).unwrap();
    let mut rb = sharp_bsa_ba2::BinaryReader::new(&s2, TextEncoding::Utf7).unwrap();
    assert!(compare::compare_streams(&mut ra, &mut rb, 66).unwrap());

    // Same prefix, different final byte → false at full length
    let mut ra2 = sharp_bsa_ba2::BinaryReader::new(&s1, TextEncoding::Utf7).unwrap();
    let mut rc = sharp_bsa_ba2::BinaryReader::new(&s3, TextEncoding::Utf7).unwrap();
    assert!(!compare::compare_streams(&mut ra2, &mut rc, 66).unwrap());

    // Ignoring the last byte → identical
    let mut ra3 = sharp_bsa_ba2::BinaryReader::new(&s1, TextEncoding::Utf7).unwrap();
    let mut rc2 = sharp_bsa_ba2::BinaryReader::new(&s3, TextEncoding::Utf7).unwrap();
    assert!(compare::compare_streams(&mut ra3, &mut rc2, 65).unwrap());
}

#[test]
fn filter_by_type_and_search() {
    let items = vec![
        compare::CompareItem { full_path: "a/one.dds".into(), type_: CompareType::Removed },
        compare::CompareItem { full_path: "a/two.dds".into(), type_: CompareType::Added },
        compare::CompareItem { full_path: "b/three.nif".into(), type_: CompareType::Changed },
        compare::CompareItem { full_path: "b/four.nif".into(), type_: CompareType::Identical },
    ];

    // Only unique (Added+Removed)
    let mut err = false;
    let out = compare::filter_files(&items, "", &compare::get_filtered_types(true, false, false), "", false, &mut err);
    assert_eq!(out.len(), 2);

    // Search wildcard (with the C# escape + `*` unescape round-trip)
    let mut err = false;
    let out = compare::filter_files(&items, "", &compare::get_filtered_types(true, true, true), "three", false, &mut err);
    assert_eq!(out, vec![2]);

    // Search regex
    let out = compare::filter_files(&items, "", &compare::get_filtered_types(true, true, true), r"\.dds$", true, &mut err);
    assert_eq!(out.len(), 2);

    // Subfolder prefix (case-insensitive like OrdinalIgnoreCase StartsWith)
    let out = compare::filter_files(&items, "B/", &compare::get_filtered_types(true, true, true), "", false, &mut err);
    assert_eq!(out.len(), 2);

    // Invalid regex → red text state, no results
    let out = compare::filter_files(&items, "", &compare::get_filtered_types(true, true, true), "([", true, &mut err);
    assert!(err);
    assert!(out.is_empty());
}

#[test]
fn natural_sort_still_works_for_same_archive() {
    let mut items = vec![
        compare::CompareItem { full_path: "f10".into(), type_: CompareType::Identical },
        compare::CompareItem { full_path: "f2".into(), type_: CompareType::Identical },
    ];
    items.sort_by(|x, y| natural_compare(&x.full_path, &y.full_path));
    assert_eq!(items[0].full_path, "f2");
}
