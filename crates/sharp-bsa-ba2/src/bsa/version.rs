//! Port of the `BSAFileVersion` enum from `BSAFileEntry.cs`.

/// Port of `BSAFileVersion` (BSA, Morrowind, Fallout2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BSAFileVersion {
    Bsa,
    Morrowind,
    Fallout2,
}

impl std::fmt::Display for BSAFileVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Bsa => write!(f, "BSA"),
            Self::Morrowind => write!(f, "Morrowind"),
            Self::Fallout2 => write!(f, "Fallout2"),
        }
    }
}
