//! End-to-end extraction test: synthetic BSA → ExtractOperation → files on
//! disk, verifying the ported engine (dedup naming, folder preservation).

use bsa_browser::extract::{ExtractEvent, ExtractOperation};
use sharp_bsa_ba2::{Archive, TextEncoding};

fn write_le32(v: &mut Vec<u8>, x: u32) {
    v.extend_from_slice(&x.to_le_bytes());
}
fn write_le64(v: &mut Vec<u8>, x: u64) {
    v.extend_from_slice(&x.to_le_bytes());
}

/// Oblivion-style uncompressed BSA with two folders, two files each.
fn build_bsa() -> Vec<u8> {
    let mut b = Vec::new();
    write_le32(&mut b, 0x0041_5342);
    write_le32(&mut b, 0x67);
    write_le32(&mut b, 0); // folder record offset
    write_le32(&mut b, 0x3); // archive flags
    write_le32(&mut b, 2); // folder count
    write_le32(&mut b, 4); // file count
    write_le32(&mut b, 0);
    write_le32(&mut b, 0);
    write_le32(&mut b, 0x1);

    for _ in 0..2 {
        write_le64(&mut b, 1);
        write_le32(&mut b, 2);
        write_le32(&mut b, 0);
    }

    let mut data_blocks: Vec<Vec<u8>> = Vec::new();

    let mut name_table = Vec::new();
    let mut file_records = Vec::new();

    for folder in ["aaa", "bbb"] {
        b.push(folder.len() as u8 + 1);
        b.extend_from_slice(folder.as_bytes());
        b.push(0);
        for name in ["one.txt", "two.txt"] {
            let payload = format!("{}/{}", folder, name).into_bytes();
            data_blocks.push(payload.clone());

            write_le64(&mut b, 1);
            write_le32(&mut b, payload.len() as u32);
            file_records.push(b.len());
            write_le32(&mut b, 0); // offset placeholder

            name_table.extend_from_slice(name.as_bytes());
            name_table.push(0);
        }
    }

    b.extend_from_slice(&name_table);

    for payload in &data_blocks {
        b.extend_from_slice(payload);
    }

    // Patch file record offsets (data blocks are sequential in write order)
    let data_start = (b.len() - data_blocks.iter().map(|d| d.len()).sum::<usize>()) as u32;
    let mut running = data_start;
    for (idx, payload) in data_blocks.iter().enumerate() {
        b[file_records[idx]..file_records[idx] + 4].copy_from_slice(&running.to_le_bytes());
        running += payload.len() as u32;
    }
    b
}

#[test]
fn extract_operation_writes_files_with_folder_structure() {
    let bytes = build_bsa();
    let dir = tempfile::tempdir().unwrap();
    let archive_path = dir.path().join("test.bsa");
    std::fs::write(&archive_path, &bytes).unwrap();

    let archive = Archive::open_with(&archive_path, TextEncoding::Utf7, false, false).unwrap();
    assert_eq!(archive.files.len(), 4);

    let out_dir = dir.path().join("out");
    let files: Vec<sharp_bsa_ba2::ArchiveEntry> = archive.files.clone();

    let handle = ExtractOperation::new(
        &out_dir.to_string_lossy(),
        files,
        true, // useFolderPath
        false,
    )
    .start();

    let mut completed = false;
    let mut successful = 0;
    while let Some(event) = handle.try_recv() {
        match event {
            ExtractEvent::Completed { successful: s, exceptions } => {
                completed = true;
                successful = s;
                assert!(exceptions.is_empty(), "exceptions: {:?}", exceptions);
            }
            ExtractEvent::Cancelled => panic!("unexpected cancel"),
            _ => {}
        }
        // The worker runs concurrently; poll briefly.
        if !completed {
            std::thread::sleep(std::time::Duration::from_millis(10));
            continue;
        }
        break;
    }
    // Drain until completed (loop above may exit early); poll until done.
    while !completed {
        match handle.try_recv() {
            Some(ExtractEvent::Completed { successful: s, exceptions }) => {
                completed = true;
                successful = s;
                assert!(exceptions.is_empty(), "exceptions: {:?}", exceptions);
            }
            Some(ExtractEvent::Cancelled) => panic!("unexpected cancel"),
            _ => std::thread::sleep(std::time::Duration::from_millis(10)),
        }
    }
    assert_eq!(successful, 4);

    assert_eq!(
        std::fs::read(out_dir.join("aaa/one.txt")).unwrap(),
        b"aaa/one.txt"
    );
    assert_eq!(
        std::fs::read(out_dir.join("bbb/two.txt")).unwrap(),
        b"bbb/two.txt"
    );
}

#[test]
fn extract_dedups_identical_file_names() {
    // Same folder name in two archives isn't needed to trigger dedup: the
    // counter keys on FileName only, so two files named one.txt in different
    // folders (extracted flat) become one.txt and "one (1).txt".
    let bytes = build_bsa();
    let dir = tempfile::tempdir().unwrap();
    let archive_path = dir.path().join("test.bsa");
    std::fs::write(&archive_path, &bytes).unwrap();

    let archive = Archive::open_with(&archive_path, TextEncoding::Utf7, false, false).unwrap();
    let files: Vec<sharp_bsa_ba2::ArchiveEntry> = archive
        .files
        .iter()
        .filter(|f| f.file_name() == "one.txt")
        .cloned()
        .collect();
    assert_eq!(files.len(), 2);

    let out_dir = dir.path().join("out_flat");
    let handle = ExtractOperation::new(
        &out_dir.to_string_lossy(),
        files,
        false, // flat
        false,
    )
    .start();

    let mut completed = false;
    while !completed {
        match handle.try_recv() {
            Some(ExtractEvent::Completed { successful, exceptions }) => {
                completed = true;
                assert_eq!(successful, 2);
                assert!(exceptions.is_empty(), "exceptions: {:?}", exceptions);
            }
            Some(ExtractEvent::Cancelled) => panic!("unexpected cancel"),
            _ => std::thread::sleep(std::time::Duration::from_millis(10)),
        }
    }

    assert!(out_dir.join("one.txt").exists());
    assert!(out_dir.join("one (1).txt").exists());
}
