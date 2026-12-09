//! Integration tests: build synthetic BSA / BA2 / DAT archives in memory and
//! verify the Rust port parses and extracts them identically to the C# code.

use sharp_bsa_ba2::{Archive, ArchiveTypes, EntryKind};
use std::io::Write as _;

fn zlib_deflate(data: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(data).unwrap();
    encoder.finish().unwrap()
}

fn write_le32(v: &mut Vec<u8>, x: u32) {
    v.extend_from_slice(&x.to_le_bytes());
}
fn write_le64(v: &mut Vec<u8>, x: u64) {
    v.extend_from_slice(&x.to_le_bytes());
}

#[test]
fn oblivion_bsa_uncompressed() {
    // Build an Oblivion-style BSA with 1 folder, 1 uncompressed file.
    let file_data = b"hello bsa world";
    let folder = "textures";
    let name = "test.dds";

    let mut b = Vec::new();
    write_le32(&mut b, 0x0041_5342); // "BSA\0"
    write_le32(&mut b, 0x67); // version = Oblivion
    write_le32(&mut b, 0); // folder record offset
    write_le32(&mut b, 0x3); // archive flags: has folder names + file names (not compressed)
    write_le32(&mut b, 1); // folder count
    write_le32(&mut b, 1); // file count
    write_le32(&mut b, 20); // folder name length
    write_le32(&mut b, 20); // file name length
    write_le32(&mut b, 0x1); // file flags

    // Folder record: hash, fileCount, offset (u32, non-SSE)
    write_le64(&mut b, 0xDEADBEEF);
    write_le32(&mut b, 1);
    write_le32(&mut b, 0); // offset — not used by the port's Open

    // Folder name: length byte (incl NUL) + name + NUL
    b.push(folder.len() as u8 + 1);
    b.extend_from_slice(folder.as_bytes());
    b.push(0);

    // File record: hash u64, size u32, offset u32
    write_le64(&mut b, 0x1234);
    write_le32(&mut b, file_data.len() as u32);
    let data_offset_pos = b.len();
    write_le32(&mut b, 0); // placeholder offset

    // Name table
    let name_table_pos = b.len() as u32;
    b.extend_from_slice(name.as_bytes());
    b.push(0);

    // Data block
    let data_offset = b.len() as u32;
    b.extend_from_slice(file_data);

    // Patch the file record offset
    b[data_offset_pos..data_offset_pos + 4].copy_from_slice(&data_offset.to_le_bytes());
    let _ = name_table_pos;

    let path = std::env::temp_dir().join("test_oblivion.bsa");
    std::fs::write(&path, &b).unwrap();

    let archive = Archive::open(&path).unwrap();
    assert_eq!(archive.file_count, 1);
    assert_eq!(archive.payload_archive_type(), ArchiveTypes::BSA);
    assert_eq!(archive.version_string, "103");
    assert_eq!(archive.files.len(), 1);

    let entry = &archive.files[0];
    // The C# normalizes archive paths to Path.DirectorySeparatorChar
    // (NormalizePath) — on Windows that is a backslash.
    let sep = std::path::MAIN_SEPARATOR;
    assert_eq!(entry.full_path, format!("textures{sep}test.dds"));
    assert!(!entry.compressed);
    assert_eq!(entry.size, file_data.len() as u32);

    // Extract and compare byte-for-byte
    let mut reader = sharp_bsa_ba2::BinaryReader::new(&path, sharp_bsa_ba2::TextEncoding::Utf7).unwrap();
    let out = entry.get_data_stream(&mut reader).unwrap();
    assert_eq!(out, file_data);
}

#[test]
fn oblivion_bsa_compressed_with_name_blobs() {
    // F3/SSE-style: prefix full filenames flag + compressed entries + LZ4.
    // Use F3 version 0x68 so ContainsFileNameBlobs is true.
    let file_data = b"compressed skyrim data".repeat(10);
    let folder = "meshes";
    let name = "clutter.nif";

    let zlib = zlib_deflate(&file_data);

    let mut b = Vec::new();
    write_le32(&mut b, 0x0041_5342);
    write_le32(&mut b, 0x68); // version = Fallout 3/SSE family
    write_le32(&mut b, 0); // folder record offset
    write_le32(&mut b, 0x101); // flags: has names + PREFIXFULLFILENAMES (0x100)
    write_le32(&mut b, 1); // folder count
    write_le32(&mut b, 1); // file count
    write_le32(&mut b, 0);
    write_le32(&mut b, 0);
    write_le32(&mut b, 0x1);

    write_le64(&mut b, 0xCAFE);
    write_le32(&mut b, 1);
    write_le32(&mut b, 0);

    b.push(folder.len() as u8 + 1);
    b.extend_from_slice(folder.as_bytes());
    b.push(0);

    write_le64(&mut b, 0x9999);
    // size: zlib length + 4 (size prefix) with bit 30 set (inverts compression)
    let size = (zlib.len() + 4) as u32 | (1 << 30);
    write_le32(&mut b, size);
    let off_pos = b.len();
    write_le32(&mut b, 0);

    b.extend_from_slice(name.as_bytes());
    b.push(0);

    let data_offset = b.len() as u32;
    // Data block: name blob (len byte + name + NUL) + u32 real size + zlib
    b.push(name.len() as u8 + 1);
    b.extend_from_slice(name.as_bytes());
    b.push(0);
    write_le32(&mut b, file_data.len() as u32);
    b.extend_from_slice(&zlib);

    b[off_pos..off_pos + 4].copy_from_slice(&data_offset.to_le_bytes());

    let path = std::env::temp_dir().join("test_f3.bsa");
    std::fs::write(&path, &b).unwrap();

    let archive = Archive::open(&path).unwrap();
    assert_eq!(archive.payload_archive_type(), ArchiveTypes::BSA);
    assert!(archive.files[0].compressed);

    let mut reader = sharp_bsa_ba2::BinaryReader::new(&path, sharp_bsa_ba2::TextEncoding::Utf7).unwrap();
    let out = archive.files[0].get_data_stream(&mut reader).unwrap();
    assert_eq!(out, file_data);
}

#[test]
fn folder_index_quirk_is_preserved() {
    // The C# `BSA.Open` assigns `this.Files[j].Index = j` per folder, so
    // entries from later folders never get an index (earlier ones get
    // overwritten). The port reproduces this exactly.
    let mut b = Vec::new();
    write_le32(&mut b, 0x0041_5342);
    write_le32(&mut b, 0x67);
    write_le32(&mut b, 0); // folder record offset
    write_le32(&mut b, 0x3);
    write_le32(&mut b, 2); // folder count
    write_le32(&mut b, 4); // file count (2 per folder)
    write_le32(&mut b, 0);
    write_le32(&mut b, 0);
    write_le32(&mut b, 0x1);

    for _ in 0..2 {
        write_le64(&mut b, 1);
        write_le32(&mut b, 2);
        write_le32(&mut b, 0);
    }

    for folder in ["aaa", "bbb"] {
        b.push(folder.len() as u8 + 1);
        b.extend_from_slice(folder.as_bytes());
        b.push(0);
        for _ in 0..2 {
            write_le64(&mut b, 1);
            write_le32(&mut b, 0); // size 0
            write_le32(&mut b, 0); // offset 0
        }
    }

    for name in ["f1", "f2", "f3", "f4"] {
        b.extend_from_slice(name.as_bytes());
        b.push(0);
    }

    let path = std::env::temp_dir().join("test_index_quirk.bsa");
    std::fs::write(&path, &b).unwrap();

    let archive = Archive::open(&path).unwrap();
    assert_eq!(archive.files.len(), 4);
    // Quirk: folder 1's loop wrote Index=j into Files[0..2] again.
    let sep = std::path::MAIN_SEPARATOR;
    assert_eq!(archive.files[0].index, 0);
    assert_eq!(archive.files[1].index, 1);
    assert_eq!(archive.files[2].index, -1);
    assert_eq!(archive.files[3].index, -1);
    // Paths still combine folder + name table in order.
    assert_eq!(archive.files[0].full_path, format!("aaa{sep}f1"));
    assert_eq!(archive.files[3].full_path, format!("bbb{sep}f4"));
}

#[test]
fn ba2_gnrl_uncompressed() {
    let file_data = b"ba2 general payload";
    let mut b = Vec::new();
    b.extend_from_slice(b"BTDX");
    write_le32(&mut b, 1); // version
    b.extend_from_slice(b"GNRL");
    write_le32(&mut b, 1); // num files
    write_le64(&mut b, 0); // name table offset — patched later

    write_le32(&mut b, 0xABCDEF01); // name hash
    b.extend_from_slice(b"dds\0");
    write_le32(&mut b, 0x11223344); // dir hash
    write_le32(&mut b, 0); // flags
    let off_pos = b.len();
    write_le64(&mut b, 0); // offset
    write_le32(&mut b, 0); // size (0 = not compressed)
    write_le32(&mut b, file_data.len() as u32); // real size
    write_le32(&mut b, 0); // align

    let name_table_offset = b.len() as u64;
    let full = "0011223344_ABCDEF01.dds";
    write_le16(&mut b, full.len() as i16);
    b.extend_from_slice(full.as_bytes());

    let data_offset = b.len() as u64;
    b.extend_from_slice(file_data);

    b[off_pos..off_pos + 8].copy_from_slice(&data_offset.to_le_bytes());
    b[16..24].copy_from_slice(&name_table_offset.to_le_bytes());

    let path = std::env::temp_dir().join("test_gnrl.ba2");
    std::fs::write(&path, &b).unwrap();

    let archive = Archive::open(&path).unwrap();
    assert_eq!(archive.payload_archive_type(), ArchiveTypes::BA2_GNRL);
    assert_eq!(archive.files[0].full_path, full);
    assert!(!archive.files[0].compressed);
    assert_eq!(archive.files[0].real_size, file_data.len() as u32);

    let mut reader = sharp_bsa_ba2::BinaryReader::new(&path, sharp_bsa_ba2::TextEncoding::Utf7).unwrap();
    let out = archive.files[0].get_data_stream(&mut reader).unwrap();
    assert_eq!(out, file_data);
}

fn write_le16(v: &mut Vec<u8>, x: i16) {
    v.extend_from_slice(&x.to_le_bytes());
}

#[test]
fn fallout2_dat() {
    let file_data = b"dat2 file content";
    let mut b = Vec::new();
    b.extend_from_slice(b"JUNKJUNK"); // not BSA magic

    // Data block first; the directory tree sits at the end (before footer).
    let data_offset = b.len() as u32;
    b.extend_from_slice(file_data);

    // Tree: i32 count + entry (4 + 10 + 1 + 4 + 4 + 4 = 27)
    write_le32(&mut b, 1); // count
    write_le32(&mut b, 10); // filename size
    b.extend_from_slice(b"data\\x.bin"); // 10 chars
    b.push(0); // not compressed
    write_le32(&mut b, file_data.len() as u32); // real size
    write_le32(&mut b, file_data.len() as u32); // packed size
    write_le32(&mut b, data_offset); // absolute offset

    let tree_size: u32 = 4 + 27;

    // Footer: treeSize, dataSize (dataSize == full file length)
    let tree_size_pos = b.len();
    write_le32(&mut b, tree_size);
    write_le32(&mut b, 0); // dataSize — patched to full length below
    let data_size = b.len() as u32;
    b[tree_size_pos + 4..tree_size_pos + 8].copy_from_slice(&data_size.to_le_bytes());

    let path = std::env::temp_dir().join("test.dat");
    std::fs::write(&path, &b).unwrap();

    let archive = Archive::open(&path).unwrap();
    assert_eq!(archive.payload_archive_type(), ArchiveTypes::DAT_F2);
    assert_eq!(archive.files.len(), 1);
    assert_eq!(archive.files[0].full_path, "data\\x.bin");

    let mut reader = sharp_bsa_ba2::BinaryReader::new(&path, sharp_bsa_ba2::TextEncoding::Utf7).unwrap();
    let out = archive.files[0].get_data_stream(&mut reader).unwrap();
    assert_eq!(out, file_data);
}

#[test]
fn battlespire_lzss_roundtrip_reference() {
    // Reference vector: all raw bytes (marker 0xFF = 8 literal bytes).
    let input = [0xFFu8, b'a', b'b', b'c', b'd', b'e', b'f', b'g', b'h'];
    let out = sharp_bsa_ba2::utils::compression::decompress_battlespire_lzss(&input);
    assert_eq!(out, b"abcdefgh");

    // Marker 0x01: bit0=1 → literal 'x', remaining bits are back-references
    // (offset 0, length 3 → three spaces from the 0x20-initialized window).
    let input = [0x01u8, b'x', 0x00, 0x00];
    let out = sharp_bsa_ba2::utils::compression::decompress_battlespire_lzss(&input);
    assert_eq!(out, vec![b'x', 0x20, 0x20, 0x20]);
}

#[test]
fn format_bytes_matches_csharp() {
    use sharp_bsa_ba2::archive_entry::format_bytes;
    assert_eq!(format_bytes(0), "0 Bytes");
    assert_eq!(format_bytes(512), "512 Bytes");
    assert_eq!(format_bytes(1024), "1024 Bytes");
    assert_eq!(format_bytes(1536), "1.5 KB");
    // .NET strict `>`: exactly 1 MiB shows as "1024 KB"
    assert_eq!(format_bytes(1024 * 1024), "1024 KB");
    assert_eq!(format_bytes(3 * 1024 * 1024 * 1024), "3 GB");
}

#[test]
fn entry_kind_and_tooltip() {
    // Sanity check on the DisplaySize rules per kind (BSA: RealSize>0?Real:Size).
    let mut b = Vec::new();
    write_le32(&mut b, 0x0041_5342);
    write_le32(&mut b, 0x67);
    write_le32(&mut b, 0); // folder record offset
    write_le32(&mut b, 0x3);
    write_le32(&mut b, 1);
    write_le32(&mut b, 1);
    write_le32(&mut b, 0);
    write_le32(&mut b, 0);
    write_le32(&mut b, 0x1);
    write_le64(&mut b, 1);
    write_le32(&mut b, 1);
    write_le32(&mut b, 0);
    b.push(4);
    b.extend_from_slice(b"dir\x00");
    write_le64(&mut b, 1);
    write_le32(&mut b, 5);
    write_le32(&mut b, 0);
    b.extend_from_slice(b"e.nif");
    b.push(0);

    let path = std::env::temp_dir().join("test_tooltip.bsa");
    std::fs::write(&path, &b).unwrap();

    let archive = Archive::open(&path).unwrap();
    assert!(matches!(archive.files[0].kind, EntryKind::Bsa { .. }));
    assert!(archive.files[0].get_tool_tip_text().contains("Version:"));
}

#[test]
fn ba2_dx10_noheader_unsupported_format() {
    // DX10 v3 fixture with a real LZ4-compressed chunk (packSz != 0) and an
    // unsupported format (200) — exercises the --noheaders path.
    use lz4_flex::block::compress as lz4_compress;
    let payload: Vec<u8> = (0..512u32).map(|i| (i % 251) as u8).collect();
    let packed = lz4_compress(&payload);

    let mut b: Vec<u8> = Vec::new();
    b.extend_from_slice(b"BTDX");
    b.extend_from_slice(&3u32.to_le_bytes());
    b.extend_from_slice(b"DX10");
    b.extend_from_slice(&1u32.to_le_bytes());
    b.extend_from_slice(&0u64.to_le_bytes()); // name table offset — patched
    b.extend_from_slice(&1u32.to_le_bytes()); // v3 unknown1 = 1 (LZ4)
    b.extend_from_slice(&0u32.to_le_bytes());
    b.extend_from_slice(&3u32.to_le_bytes());
    // entry
    b.extend_from_slice(&0xABCDEF01u32.to_le_bytes());
    b.extend_from_slice(b"dds\0");
    b.extend_from_slice(&0x11223344u32.to_le_bytes());
    b.extend_from_slice(&[0u8, 1u8]); // unk1, numChunks
    b.extend_from_slice(&24u16.to_le_bytes()); // chunkHdrLen
    b.extend_from_slice(&16u16.to_le_bytes()); // height
    b.extend_from_slice(&16u16.to_le_bytes()); // width
    b.extend_from_slice(&[1u8, 200u8, 0u8, 0u8]); // mips, format=200 (unsupported), cubemap, tile
    let chunk_off_pos = b.len();
    b.extend_from_slice(&0u64.to_le_bytes()); // chunk offset — patched
    b.extend_from_slice(&(packed.len() as u32).to_le_bytes()); // packSz
    b.extend_from_slice(&(payload.len() as u32).to_le_bytes()); // fullSz
    b.extend_from_slice(&0u16.to_le_bytes());
    b.extend_from_slice(&0u16.to_le_bytes());
    b.extend_from_slice(&0u32.to_le_bytes());
    let nto = b.len() as u64;
    let name = "0011223344_ABCDEF01.dds";
    b.extend_from_slice(&(name.len() as i16).to_le_bytes());
    b.extend_from_slice(name.as_bytes());
    let data_offset = b.len() as u64;
    b.extend_from_slice(&packed);
    b[16..24].copy_from_slice(&nto.to_le_bytes());
    b[chunk_off_pos..chunk_off_pos + 8].copy_from_slice(&data_offset.to_le_bytes());

    let path = std::env::temp_dir().join("noheader_test.ba2");
    std::fs::write(&path, &b).unwrap();

    let archive = Archive::open(&path).expect("open");
    let mut reader =
        sharp_bsa_ba2::BinaryReader::new(&path, sharp_bsa_ba2::TextEncoding::Utf7).unwrap();
    let mut entry = archive.files[0].clone();
    assert!(!entry.is_format_supported());
    let dest = std::env::temp_dir().join("noheader_out");
    let _ = std::fs::remove_dir_all(&dest);

    // Without --noheaders the C# removes the entry; with it, GenerateTextureHeader
    // is false and the raw decompressed chunk data is written with no DDS header.
    entry.set_generate_texture_header(false);
    let out = entry.extract(&mut reader, &dest.to_string_lossy(), false).expect("extract");
    let written = std::fs::read(&out).unwrap();
    assert_eq!(written, payload, "raw chunk data without DDS header");
    assert_ne!(&written[..4], b"DDS ");
}
