//! Port of `SharedExtractParams.cs`.
//!
//! In C# this bundles a (possibly fresh) `BinaryReader` and `Inflater` for
//! multi-threaded extraction. In Rust the decompressors are created per call,
//! so this wraps a `BinaryReader` — `reader: true` opens a fresh handle on
//! the same file, `reader: false` reuses the archive's reader.

use crate::binary::{BinaryReader, TextEncoding};
use std::path::Path;

pub struct SharedExtractParams {
    pub reader: BinaryReader,
}

impl SharedExtractParams {
    /// Port of `SharedExtractParams(archive, reader, inflater)`.
    pub fn new(
        archive_full_path: &Path,
        encoding: TextEncoding,
        reader: bool,
    ) -> std::io::Result<Self> {
        let r = if reader {
            BinaryReader::new(archive_full_path, encoding)?
        } else {
            // Caller passes the archive's reader in via `with_reader`.
            unreachable!("use SharedExtractParams::with_reader for shared readers")
        };
        Ok(Self { reader: r })
    }

    pub fn with_reader(reader: BinaryReader) -> Self {
        Self { reader }
    }
}
