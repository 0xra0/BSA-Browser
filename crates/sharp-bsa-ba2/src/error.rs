//! Error types, keeping the C# exception messages verbatim where they are
//! observable behavior (shown in GUI error dialogs).

use thiserror::Error;

#[derive(Debug, Error)]
pub enum ArchiveError {
    #[error("File is not a valid bsa archive.")]
    NotValidBsa,

    #[error("Unknown BA2HeaderType value: {0}")]
    UnknownBa2HeaderType(String),

    #[error("Unknown BA2Header.Magic value: ${0}")]
    UnknownBa2Magic(String),

    #[error("Unknown BA2Header.Type value: ${0}")]
    UnknownBa2Type(String),

    #[error("Unable to convert value '{0}' to ArchiveTypes")]
    UnableToConvertType(String),

    #[error("Error reading name table. Try different encoding.")]
    NameTableRead,

    #[error("Compressed XnGine record is too large to extract in memory.")]
    XnGineTooLarge,

    #[error("Unexpected end of stream while reading compressed XnGine record.")]
    XnGineUnexpectedEof,

    #[error("Unsupported DDS header format. File: {0}")]
    UnsupportedDds(String),

    #[error("Couldn't decompress zlib texture data. Size: {size}, RealSize: {real_size}")]
    ZlibTexture {
        size: u32,
        real_size: u32,
        #[source]
        source: Option<std::io::Error>,
    },

    #[error("Unsupported BA2 version for extraction: {0}")]
    UnsupportedBa2Version(i64),

    #[error(transparent)]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, ArchiveError>;
