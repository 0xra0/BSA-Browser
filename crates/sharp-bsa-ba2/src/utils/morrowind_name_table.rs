//! Port of `Sharp.BSA.BA2/Utils/MorrowindNameTable.cs`.
//!
//! The C# static constructor loads `mw_hash_table.bin` from the *current
//! working directory*; the Rust port takes an explicit path (the GUI resolves
//! it next to the executable, matching the packaged layout) and falls back to
//! the embedded copy shipped with this crate.

use std::collections::HashMap;
use std::sync::OnceLock;

static NAME_TABLE: OnceLock<HashMap<u64, String>> = OnceLock::new();

/// Loads the name table from `path` (port of the static constructor, which
/// reads from offset 12: `u32 count`, then `count` pairs of `u64 hash` +
/// NUL-terminated string).
pub fn load_from_file(path: &std::path::Path) -> std::io::Result<()> {
    let data = std::fs::read(path)?;
    let table = parse(&data).unwrap_or_default();
    let _ = NAME_TABLE.set(table);
    Ok(())
}

/// Loads the embedded copy of `mw_hash_table.bin` shipped with the crate
/// (used when no file sits next to the executable).
pub fn load_embedded() {
    const BYTES: &[u8] = include_bytes!("../../resources/mw_hash_table.bin");
    let _ = NAME_TABLE.set(parse(BYTES).unwrap_or_default());
}

fn parse(data: &[u8]) -> Option<HashMap<u64, String>> {
    if data.len() < 16 {
        return None;
    }
    let count = u32::from_le_bytes([data[12], data[13], data[14], data[15]]) as usize;
    let mut table = HashMap::with_capacity(count);
    let mut pos = 16usize;
    for _ in 0..count {
        if pos + 8 > data.len() {
            break;
        }
        let hash = u64::from_le_bytes(data[pos..pos + 8].try_into().unwrap());
        pos += 8;
        let end = data[pos..].iter().position(|&b| b == 0).map(|i| pos + i);
        let name = match end {
            Some(e) => {
                let s = String::from_utf8_lossy(&data[pos..e]).into_owned();
                pos = e + 1;
                s
            }
            None => {
                let s = String::from_utf8_lossy(&data[pos..]).into_owned();
                pos = data.len();
                s
            }
        };
        table.insert(hash, name);
    }
    Some(table)
}

/// Port of `MorrowindNameTable.Contains(hash)`.
pub fn contains(hash: u64) -> bool {
    NAME_TABLE.get().map_or(false, |t| t.contains_key(&hash))
}

/// Port of `MorrowindNameTable.Get(hash)`.
pub fn get(hash: u64) -> Option<&'static str> {
    NAME_TABLE.get().and_then(|t| t.get(&hash).map(|s| s.as_str()))
}
