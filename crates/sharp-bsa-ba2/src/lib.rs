//! Rust port of `Sharp.BSA.BA2` — Bethesda archive reader (BSA / BSA MW / BSA SE /
//! BSA XnGine / BA2 GNRL-DX10-GNMF / Fallout 2 DAT).
//!
//! Ported byte-for-byte from the C# sources of BSA Browser (Avalonia fork):
//! structure layouts, field orders, quirks (e.g. the per-folder `Index = j`
//! assignment in `BSA.Open`) and error messages are preserved.

pub mod archive;
pub mod archive_extract;
pub mod archive_entry;
pub mod ba2;
pub mod binary;
pub mod bsa;
pub mod enums;
pub mod error;
pub mod shared_extract_params;
pub mod utils;

pub use archive::{Archive, ArchivePayload};
pub use archive_entry::{ArchiveEntry, ArchiveInfo, EntryKind};
pub use ba2::{BA2Header, BA2HeaderType, BA2TextureChunk, CompressionFormat};
pub use ba2::dds::{Dxgi, DdsHeader};
pub use bsa::{
    BSAFileVersion, BSAFolderInfo, BSAFileInfo, BSAHeader, BSAHeaderMW, BsaHeader, BsaState,
    DAT2FileEntry, XnGineDescriptor, XnGineIndexType,
};
pub use binary::{BinaryReader, TextEncoding};
pub use enums::ArchiveTypes;
pub use error::{ArchiveError, Result};
pub use shared_extract_params::SharedExtractParams;

/// Byte-for-byte archive library — open an archive file of any supported type.
pub fn open(path: &std::path::Path) -> Result<Archive> {
    Archive::open(path)
}
