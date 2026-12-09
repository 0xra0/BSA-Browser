//! Port of `BSA Browser/Sorting/*` — natural string comparison, sorting
//! config, and the archive file sorter.

use sharp_bsa_ba2::{ArchiveEntry, EntryKind};

/// Port of `ArchiveFileSortOrder` (mirrors the settings enum).
pub use crate::settings::ArchiveFileSortOrder as SortOrder;

/// Port of `NaturalStringComparer` (the managed `NaturalCompare` fallback is
/// used on all platforms; Windows' native `StrCmpLogicalW` is not linked).
pub struct NaturalStringComparer;

impl NaturalStringComparer {
    pub fn compare(a: &str, b: &str) -> std::cmp::Ordering {
        natural_compare(a, b)
    }
}

fn is_digit(c: char) -> bool {
    c.is_ascii_digit()
}

/// Faithful port of `NaturalStringComparer.NaturalCompare`.
pub fn natural_compare(a: &str, b: &str) -> std::cmp::Ordering {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    let (mut ia, mut ib) = (0usize, 0usize);

    while ia < ab.len() && ib < bb.len() {
        let a_is_digit = is_digit(ab[ia] as char);
        let b_is_digit = is_digit(bb[ib] as char);

        if a_is_digit && b_is_digit {
            let num_start = ia;
            while ia < ab.len() && is_digit(ab[ia] as char) {
                ia += 1;
            }
            let num_start_b = ib;
            while ib < bb.len() && is_digit(bb[ib] as char) {
                ib += 1;
            }

            let num_a = &a[num_start..ia];
            let num_b = &b[num_start_b..ib];

            // int lenDiff = numA.Length.CompareTo(numB.Length);
            let len_diff = num_a.len().cmp(&num_b.len());
            if len_diff != std::cmp::Ordering::Equal {
                return len_diff;
            }

            // string.Compare(..., StringComparison.Ordinal)
            let cmp = num_a.cmp(num_b);
            if cmp != std::cmp::Ordering::Equal {
                return cmp;
            }
        } else {
            // string.Compare(a, ia, b, ib, 1, OrdinalIgnoreCase) — single
            // char, case-insensitive.
            let ca = (ab[ia] as char).to_ascii_lowercase();
            let cb = (bb[ib] as char).to_ascii_lowercase();
            if ca != cb {
                return ca.cmp(&cb);
            }
            ia += 1;
            ib += 1;
        }
    }

    (ab.len()).cmp(&bb.len())
}

/// Port of `SortingConfig`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SortingConfig {
    pub descending: bool,
    pub order: SortOrder,
}

impl Default for SortingConfig {
    fn default() -> Self {
        // new SortingConfig(true, 0) — descending by file path
        Self {
            descending: true,
            order: SortOrder::FilePath,
        }
    }
}

/// Port of `ArchiveFileSorter` (static `SortingConfig` becomes an explicit
/// parameter, threading-friendly).
pub struct ArchiveFileSorter;

impl ArchiveFileSorter {
    /// Port of `Compare(ArchiveEntry a, ArchiveEntry b)`.
    pub fn compare(cfg: &SortingConfig, a: &ArchiveEntry, b: &ArchiveEntry) -> std::cmp::Ordering {
        match cfg.order {
            SortOrder::FilePath => {
                let a_named = a.archive.has_name_table
                    || (a.had_hash_translated && b.had_hash_translated);
                if a_named {
                    // string.Compare(a, b, OrdinalIgnoreCase), possibly reversed
                    let cmp = a.full_path.to_lowercase().cmp(&b.full_path.to_lowercase());
                    if cfg.descending { cmp } else { cmp.reverse() }
                } else if a.had_hash_translated != b.had_hash_translated {
                    // Only one was translated, sort hash last always
                    if a.had_hash_translated {
                        std::cmp::Ordering::Less
                    } else {
                        std::cmp::Ordering::Greater
                    }
                } else {
                    // a.Index.CompareTo(b.Index), possibly reversed
                    let cmp = a.index.cmp(&b.index);
                    if cfg.descending { cmp } else { cmp.reverse() }
                }
            }
            SortOrder::FileSize => {
                let cmp = a.display_size().cmp(&b.display_size());
                if cfg.descending { cmp } else { cmp.reverse() }
            }
            SortOrder::Archive => {
                let cmp = a
                    .archive
                    .file_name()
                    .to_lowercase()
                    .cmp(&b.archive.file_name().to_lowercase());
                if cfg.descending { cmp } else { cmp.reverse() }
            }
            SortOrder::Extra => {
                if let (EntryKind::Ba2Texture { format: af, .. }, EntryKind::Ba2Texture { format: bf, .. }) =
                    (&a.kind, &b.kind)
                {
                    // string.CompareOrdinal(Enum.GetName(DXGI_FORMAT, ...), ...)
                    let an = sharp_bsa_ba2::ba2::dds::dxgi_format_full_name(*af)
                        .unwrap_or("")
                        .to_string();
                    let bn = sharp_bsa_ba2::ba2::dds::dxgi_format_full_name(*bf)
                        .unwrap_or("")
                        .to_string();
                    let cmp = an.cmp(&bn);
                    if cfg.descending { cmp } else { cmp.reverse() }
                } else {
                    // Sort by file path since Extra will be empty
                    let cmp = a.full_path.to_lowercase().cmp(&b.full_path.to_lowercase());
                    if cfg.descending { cmp } else { cmp.reverse() }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_order() {
        let mut v = vec!["file10.txt", "file2.txt", "file1.txt"];
        v.sort_by(|a, b| natural_compare(a, b));
        assert_eq!(v, vec!["file1.txt", "file2.txt", "file10.txt"]);
    }

    #[test]
    fn natural_case_insensitive_chars() {
        assert_eq!(natural_compare("ABC", "abc"), std::cmp::Ordering::Equal);
        assert_eq!(natural_compare("a2", "a10"), std::cmp::Ordering::Less);
        // Numeric comparison: shorter number length sorts first
        assert_eq!(natural_compare("9", "10"), std::cmp::Ordering::Less);
    }
}
