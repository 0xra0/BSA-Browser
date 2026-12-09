//! Port of `Sharp.BSA.BA2/Enums/ArchiveTypes.cs`.

/// Port of `SharpBSABA2.Enums.ArchiveTypes` (order matters: values are matched
/// by name against `"BA2_" + type` in `BA2.ConvertType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[allow(non_camel_case_types)]
pub enum ArchiveTypes {
    BA2_DX10,
    BA2_GNRL,
    BA2_GNMF,
    BSA,
    BSA_XN,
    BSA_MW,
    BSA_SE,
    DAT_F2,
}

impl ArchiveTypes {
    /// Mirrors `Enum.TryParse("BA2_" + type, out ...)` in `BA2.ConvertType`.
    pub fn from_ba2_header_type(type_name: &str) -> Option<Self> {
        match type_name {
            "GNRL" => Some(Self::BA2_GNRL),
            "DX10" => Some(Self::BA2_DX10),
            "GNMF" => Some(Self::BA2_GNMF),
            _ => None,
        }
    }
}

impl std::fmt::Display for ArchiveTypes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            Self::BA2_DX10 => "BA2_DX10",
            Self::BA2_GNRL => "BA2_GNRL",
            Self::BA2_GNMF => "BA2_GNMF",
            Self::BSA => "BSA",
            Self::BSA_XN => "BSA_XN",
            Self::BSA_MW => "BSA_MW",
            Self::BSA_SE => "BSA_SE",
            Self::DAT_F2 => "DAT_F2",
        };
        f.write_str(s)
    }
}
