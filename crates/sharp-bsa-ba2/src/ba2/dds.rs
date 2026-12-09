//! Port of `DDS.cs` (dds.h constants + DXGI enums) and the
//! `BA2TextureEntry.WriteHeader` / `BA2GNFEntry.WriteHeader` methods.

use crate::archive_entry::{ArchiveEntry, EntryKind};
use crate::error::{ArchiveError, Result};
use std::io::{SeekFrom, Write};

pub const DDS_MAGIC: u32 = 0x2053_4444; // "DDS "

pub const DDS_FOURCC: u32 = 0x0000_0004; // DDPF_FOURCC
pub const DDS_RGB: u32 = 0x0000_0040; // DDPF_RGB
pub const DDS_RGBA: u32 = 0x0000_0041; // DDPF_RGB | DDPF_ALPHAPIXELS

pub const DDS_HEADER_FLAGS_TEXTURE: u32 = 0x0000_1007;
pub const DDS_HEADER_FLAGS_MIPMAP: u32 = 0x0002_0000;
pub const DDS_HEADER_FLAGS_LINEARSIZE: u32 = 0x0008_0000;

pub const DDS_SURFACE_FLAGS_TEXTURE: u32 = 0x1000;
pub const DDS_SURFACE_FLAGS_COMPLEX: u32 = 0x8;
pub const DDS_SURFACE_FLAGS_MIPMAP: u32 = 0x400_000;

pub const DDS_ALPHA_MODE_UNKNOWN: u32 = 0x0;
pub const DDS_RESOURCE_MISC_TEXTURECUBE: u32 = 0x4;

/// Port of `DDS.MAKEFOURCC`.
pub const fn make_fourcc(ch0: u8, ch1: u8, ch2: u8, ch3: u8) -> u32 {
    (ch0 as u32) | ((ch1 as u32) << 8) | ((ch2 as u32) << 16) | ((ch3 as u32) << 24)
}

/// Port of `DDSCAPS2` flags.
pub mod ddscaps2 {
    pub const CUBEMAP: u32 = 0x200;
    pub const CUBEMAP_POSITIVEX: u32 = 0x400;
    pub const CUBEMAP_NEGATIVEX: u32 = 0x800;
    pub const CUBEMAP_POSITIVEY: u32 = 0x1000;
    pub const CUBEMAP_NEGATIVEY: u32 = 0x2000;
    pub const CUBEMAP_POSITIVEZ: u32 = 0x4000;
    pub const CUBEMAP_NEGATIVEZ: u32 = 0x8000;
    pub const CUBEMAP_ALLFACES: u32 = 0xFC00;
}

/// Port of `DXT10_RESOURCE_DIMENSION`.
pub const DIMENSION_TEXTURE2D: u32 = 3;

/// Port of `DDS_HEADER.GetSize()` = 124.
pub const DDS_HEADER_SIZE: u32 = 9 * 4 + 8 * 4 + 14 * 4;
/// Port of `DDS_PIXELFORMAT.GetSize()` = 32.
pub const DDS_PIXELFORMAT_SIZE: u32 = 8 * 4;
/// Port of `DDS_HEADER_DXT10.GetSize()` = 20.
pub const DDS_HEADER_DXT10_SIZE: u32 = 5 * 4;

/// Port of `DXGI_FORMAT` (supported subset). Values are the raw format ints.
pub fn is_dxgi_format_defined(format: u8) -> bool {
    matches!(
        format,
        2 | 10 | 11 | 28 | 29 | 31 | 61 | 71 | 72 | 74 | 77 | 78 | 80 | 83 | 84 | 85 | 87 | 88
            | 95 | 98 | 99
    )
}

/// Port of `Enum.GetName(typeof(DXGI_FORMAT_FULL), format)` — the full table.
pub fn dxgi_format_full_name(format: u8) -> Option<&'static str> {
    Some(match format {
        0 => "UNKNOWN",
        1 => "R32G32B32A32_TYPELESS",
        2 => "R32G32B32A32_FLOAT",
        3 => "R32G32B32A32_UINT",
        4 => "R32G32B32A32_SINT",
        5 => "R32G32B32_TYPELESS",
        6 => "R32G32B32_FLOAT",
        7 => "R32G32B32_UINT",
        8 => "R32G32B32_SINT",
        9 => "R16G16B16A16_TYPELESS",
        10 => "R16G16B16A16_FLOAT",
        11 => "R16G16B16A16_UNORM",
        12 => "R16G16B16A16_UINT",
        13 => "R16G16B16A16_SNORM",
        14 => "R16G16B16A16_SINT",
        15 => "R32G32_TYPELESS",
        16 => "R32G32_FLOAT",
        17 => "R32G32_UINT",
        18 => "R32G32_SINT",
        19 => "R32G8X24_TYPELESS",
        20 => "D32_FLOAT_S8X24_UINT",
        21 => "R32_FLOAT_X8X24_TYPELESS",
        22 => "X32_TYPELESS_G8X24_UINT",
        23 => "R10G10B10A2_TYPELESS",
        24 => "R10G10B10A2_UNORM",
        25 => "R10G10B10A2_UINT",
        26 => "R11G11B10_FLOAT",
        27 => "R8G8B8A8_TYPELESS",
        28 => "R8G8B8A8_UNORM",
        29 => "R8G8B8A8_UNORM_SRGB",
        30 => "R8G8B8A8_UINT",
        31 => "R8G8B8A8_SNORM",
        32 => "R8G8B8A8_SINT",
        33 => "R16G16_TYPELESS",
        34 => "R16G16_FLOAT",
        35 => "R16G16_UNORM",
        36 => "R16G16_UINT",
        37 => "R16G16_SNORM",
        38 => "R16G16_SINT",
        39 => "R32_TYPELESS",
        40 => "D32_FLOAT",
        41 => "R32_FLOAT",
        42 => "R32_UINT",
        43 => "R32_SINT",
        44 => "R24G8_TYPELESS",
        45 => "D24_UNORM_S8_UINT",
        46 => "R24_UNORM_X8_TYPELESS",
        47 => "X24_TYPELESS_G8_UINT",
        48 => "R8G8_TYPELESS",
        49 => "R8G8_UNORM",
        50 => "R8G8_UINT",
        51 => "R8G8_SNORM",
        52 => "R8G8_SINT",
        53 => "R16_TYPELESS",
        54 => "R16_FLOAT",
        55 => "D16_UNORM",
        56 => "R16_UNORM",
        57 => "R16_UINT",
        58 => "R16_SNORM",
        59 => "R16_SINT",
        60 => "R8_TYPELESS",
        61 => "R8_UNORM",
        62 => "R8_UINT",
        63 => "R8_SNORM",
        64 => "R8_SINT",
        65 => "A8_UNORM",
        66 => "R1_UNORM",
        67 => "R9G9B9E5_SHAREDEXP",
        68 => "R8G8_B8G8_UNORM",
        69 => "G8R8_G8B8_UNORM",
        70 => "BC1_TYPELESS",
        71 => "BC1_UNORM",
        72 => "BC1_UNORM_SRGB",
        73 => "BC2_TYPELESS",
        74 => "BC2_UNORM",
        75 => "BC2_UNORM_SRGB",
        76 => "BC3_TYPELESS",
        77 => "BC3_UNORM",
        78 => "BC3_UNORM_SRGB",
        79 => "BC4_TYPELESS",
        80 => "BC4_UNORM",
        81 => "BC4_SNORM",
        82 => "BC5_TYPELESS",
        83 => "BC5_UNORM",
        84 => "BC5_SNORM",
        85 => "B5G6R5_UNORM",
        86 => "B5G5R5A1_UNORM",
        87 => "B8G8R8A8_UNORM",
        88 => "B8G8R8X8_UNORM",
        89 => "R10G10B10_XR_BIAS_A2_UNORM",
        90 => "B8G8R8A8_TYPELESS",
        91 => "B8G8R8A8_UNORM_SRGB",
        92 => "B8G8R8X8_TYPELESS",
        93 => "B8G8R8X8_UNORM_SRGB",
        94 => "BC6H_TYPELESS",
        95 => "BC6H_UF16",
        96 => "BC6H_SF16",
        97 => "BC7_TYPELESS",
        98 => "BC7_UNORM",
        99 => "BC7_UNORM_SRGB",
        100 => "AYUV",
        101 => "Y410",
        102 => "Y416",
        103 => "NV12",
        104 => "P010",
        105 => "P016",
        106 => "_420_OPAQUE",
        107 => "YUY2",
        108 => "Y210",
        109 => "Y216",
        110 => "NV11",
        111 => "AI44",
        112 => "IA44",
        113 => "P8",
        114 => "A8P8",
        115 => "B4G4R4A4_UNORM",
        130 => "P208",
        131 => "V208",
        132 => "V408",
        0xFF => "FORCE_UINT", // 0xffffffff
        _ => return None,
    })
}

/// Working copy of the `DDS_HEADER` struct fields used by `WriteHeader`.
#[derive(Debug, Clone, Copy)]
pub struct DdsHeader {
    pub dw_size: u32,
    pub dw_header_flags: u32,
    pub dw_height: u32,
    pub dw_width: u32,
    pub dw_pitch_or_linear_size: u32,
    pub dw_depth: u32,
    pub dw_mip_map_count: u32,
    pub pf_dw_size: u32,
    pub pf_dw_flags: u32,
    pub pf_dw_four_cc: u32,
    pub pf_dw_rgb_bit_count: u32,
    pub pf_dw_r_bit_mask: u32,
    pub pf_dw_g_bit_mask: u32,
    pub pf_dw_b_bit_mask: u32,
    pub pf_dw_a_bit_mask: u32,
    pub dw_surface_flags: u32,
    pub dw_cubemap_flags: u32,
}

impl Default for DdsHeader {
    fn default() -> Self {
        Self {
            dw_size: 0,
            dw_header_flags: 0,
            dw_height: 0,
            dw_width: 0,
            dw_pitch_or_linear_size: 0,
            dw_depth: 0,
            dw_mip_map_count: 0,
            pf_dw_size: 0,
            pf_dw_flags: 0,
            pf_dw_four_cc: 0,
            pf_dw_rgb_bit_count: 0,
            pf_dw_r_bit_mask: 0,
            pf_dw_g_bit_mask: 0,
            pf_dw_b_bit_mask: 0,
            pf_dw_a_bit_mask: 0,
            dw_surface_flags: 0,
            dw_cubemap_flags: 0,
        }
    }
}

impl DdsHeader {
    /// Port of `DDS_HEADER.Write`.
    pub fn write(&self, w: &mut dyn Write) -> std::io::Result<()> {
        w.write_all(&self.dw_size.to_le_bytes())?;
        w.write_all(&self.dw_header_flags.to_le_bytes())?;
        w.write_all(&self.dw_height.to_le_bytes())?;
        w.write_all(&self.dw_width.to_le_bytes())?;
        w.write_all(&self.dw_pitch_or_linear_size.to_le_bytes())?;
        w.write_all(&self.dw_depth.to_le_bytes())?;
        w.write_all(&self.dw_mip_map_count.to_le_bytes())?;

        // Just write it multiple times, since it's never assigned a value anyway
        // (dwReserved1 defaults to 0 in C#)
        for _ in 0..11 {
            w.write_all(&0u32.to_le_bytes())?;
        }

        // DDS_PIXELFORMAT
        w.write_all(&self.pf_dw_size.to_le_bytes())?;
        w.write_all(&self.pf_dw_flags.to_le_bytes())?;
        w.write_all(&self.pf_dw_four_cc.to_le_bytes())?;
        w.write_all(&self.pf_dw_rgb_bit_count.to_le_bytes())?;
        w.write_all(&self.pf_dw_r_bit_mask.to_le_bytes())?;
        w.write_all(&self.pf_dw_g_bit_mask.to_le_bytes())?;
        w.write_all(&self.pf_dw_b_bit_mask.to_le_bytes())?;
        w.write_all(&self.pf_dw_a_bit_mask.to_le_bytes())?;

        w.write_all(&self.dw_surface_flags.to_le_bytes())?;
        w.write_all(&self.dw_cubemap_flags.to_le_bytes())?;

        // Just write it multiple times, since it's never assigned a value anyway
        // (dwReserved2 defaults to 0 in C#)
        for _ in 0..3 {
            w.write_all(&0u32.to_le_bytes())?;
        }

        Ok(())
    }
}

/// Port of `BA2TextureEntry.GetHeaderSize()`.
pub fn texture_header_size(format: u8) -> u32 {
    let mut size: u32 = 0;

    // DDS.DDS_MAGIC
    size += 4;
    size += DDS_HEADER_SIZE;

    // If DXT10 add that size too
    match dds_dxgi(format) {
        Some(Dxgi::BC1_UNORM_SRGB)
        | Some(Dxgi::BC3_UNORM_SRGB)
        | Some(Dxgi::BC4_UNORM)
        | Some(Dxgi::BC5_SNORM)
        | Some(Dxgi::BC7_UNORM)
        | Some(Dxgi::BC7_UNORM_SRGB) => {
            size += DDS_HEADER_DXT10_SIZE;
        }
        _ => {}
    }
    size
}

/// Typed port of the `DXGI_FORMAT` enum values used by the header writer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(non_camel_case_types)]
pub enum Dxgi {
    R32G32B32A32_FLOAT = 2,
    R16G16B16A16_FLOAT = 10,
    R16G16B16A16_UNORM = 11,
    R8G8B8A8_UNORM = 28,
    R8G8B8A8_UNORM_SRGB = 29,
    R8G8B8A8_SNORM = 31,
    R8_UNORM = 61,
    BC1_UNORM = 71,
    BC1_UNORM_SRGB = 72,
    BC2_UNORM = 74,
    BC3_UNORM = 77,
    BC3_UNORM_SRGB = 78,
    BC4_UNORM = 80,
    BC5_UNORM = 83,
    BC5_SNORM = 84,
    B5G6R5_UNORM = 85,
    B8G8R8A8_UNORM = 87,
    B8G8R8X8_UNORM = 88,
    BC6H_UF16 = 95,
    BC7_UNORM = 98,
    BC7_UNORM_SRGB = 99,
}

pub fn dds_dxgi(format: u8) -> Option<Dxgi> {
    Some(match format {
        2 => Dxgi::R32G32B32A32_FLOAT,
        10 => Dxgi::R16G16B16A16_FLOAT,
        11 => Dxgi::R16G16B16A16_UNORM,
        28 => Dxgi::R8G8B8A8_UNORM,
        29 => Dxgi::R8G8B8A8_UNORM_SRGB,
        31 => Dxgi::R8G8B8A8_SNORM,
        61 => Dxgi::R8_UNORM,
        71 => Dxgi::BC1_UNORM,
        72 => Dxgi::BC1_UNORM_SRGB,
        74 => Dxgi::BC2_UNORM,
        77 => Dxgi::BC3_UNORM,
        78 => Dxgi::BC3_UNORM_SRGB,
        80 => Dxgi::BC4_UNORM,
        83 => Dxgi::BC5_UNORM,
        84 => Dxgi::BC5_SNORM,
        85 => Dxgi::B5G6R5_UNORM,
        87 => Dxgi::B8G8R8A8_UNORM,
        88 => Dxgi::B8G8R8X8_UNORM,
        95 => Dxgi::BC6H_UF16,
        98 => Dxgi::BC7_UNORM,
        99 => Dxgi::BC7_UNORM_SRGB,
        _ => return None,
    })
}

const TILE_MODE_DEFAULT: u32 = 0x08;
const XBOX_BASE_ALIGNMENT: u32 = 256;
const XBOX_XDK_VERSION: u32 = 13202;

/// Port of `BA2TextureEntry.WriteHeader(bw)`.
pub fn write_texture_header(entry: &mut ArchiveEntry, stream: &mut crate::archive_extract::DynStream) -> Result<()> {
    let (height, width, num_mips, format, is_cubemap, tile_mode) = match &entry.kind {
        EntryKind::Ba2Texture {
            height,
            width,
            num_mips,
            format,
            is_cubemap,
            tile_mode,
            ..
        } => (*height, *width, *num_mips, *format, *is_cubemap, *tile_mode),
        _ => return Ok(()),
    };

    let mut dds_header = DdsHeader::default();

    dds_header.dw_size = DDS_HEADER_SIZE;
    dds_header.dw_header_flags =
        DDS_HEADER_FLAGS_TEXTURE | DDS_HEADER_FLAGS_LINEARSIZE | DDS_HEADER_FLAGS_MIPMAP;
    dds_header.dw_height = height as u32;
    dds_header.dw_width = width as u32;
    dds_header.dw_depth = 1;
    dds_header.dw_mip_map_count = num_mips as u32;
    dds_header.pf_dw_size = DDS_PIXELFORMAT_SIZE;
    dds_header.dw_cubemap_flags = if is_cubemap == 1 {
        ddscaps2::CUBEMAP
            | ddscaps2::CUBEMAP_NEGATIVEX
            | ddscaps2::CUBEMAP_POSITIVEX
            | ddscaps2::CUBEMAP_NEGATIVEY
            | ddscaps2::CUBEMAP_POSITIVEY
            | ddscaps2::CUBEMAP_NEGATIVEZ
            | ddscaps2::CUBEMAP_POSITIVEZ
            | ddscaps2::CUBEMAP_ALLFACES
    } else {
        0
    };

    let dxgi = match dds_dxgi(format) {
        Some(d) => d,
        None => return Err(ArchiveError::UnsupportedDds(entry.full_path.clone())),
    };

    match dxgi {
        Dxgi::BC1_UNORM => {
            dds_header.pf_dw_flags = DDS_FOURCC;
            dds_header.pf_dw_four_cc = make_fourcc(b'D', b'X', b'T', b'1');
            dds_header.dw_pitch_or_linear_size = (width as u32 * height as u32 / 2) as u32; // 4bpp
        }
        Dxgi::BC2_UNORM => {
            dds_header.pf_dw_flags = DDS_FOURCC;
            dds_header.pf_dw_four_cc = make_fourcc(b'D', b'X', b'T', b'3');
            dds_header.dw_pitch_or_linear_size = (width as u32 * height as u32) as u32; // 8bpp
        }
        Dxgi::BC5_UNORM => {
            dds_header.pf_dw_flags = DDS_FOURCC;
            dds_header.pf_dw_four_cc = make_fourcc(b'B', b'C', b'5', b'U');
            dds_header.dw_pitch_or_linear_size = (width as u32 * height as u32) as u32; // 8bpp
        }
        Dxgi::BC1_UNORM_SRGB => {
            dds_header.pf_dw_flags = DDS_FOURCC;
            dds_header.pf_dw_four_cc = make_fourcc(b'D', b'X', b'1', b'0');
            dds_header.dw_pitch_or_linear_size = (width as u32 * height as u32 / 2) as u32; // 4bpp
        }
        Dxgi::BC3_UNORM_SRGB | Dxgi::BC7_UNORM_SRGB | Dxgi::R32G32B32A32_FLOAT => {
            dds_header.pf_dw_flags = DDS_FOURCC;
            dds_header.pf_dw_four_cc = make_fourcc(b'D', b'X', b'1', b'0');
            dds_header.dw_pitch_or_linear_size = (width as u32 * height as u32) as u32; // 8bpp
        }
        Dxgi::R8G8B8A8_UNORM => {
            dds_header.dw_header_flags = 0x2100F;
            dds_header.pf_dw_flags = DDS_RGBA;
            dds_header.pf_dw_rgb_bit_count = 32;
            dds_header.pf_dw_r_bit_mask = 0x000000FF;
            dds_header.pf_dw_g_bit_mask = 0x0000FF00;
            dds_header.pf_dw_b_bit_mask = 0x00FF0000;
            dds_header.pf_dw_a_bit_mask = 0xFF000000;
            dds_header.dw_pitch_or_linear_size = width as u32 * 4;
        }
        Dxgi::B5G6R5_UNORM => {
            dds_header.pf_dw_flags = DDS_RGB;
            dds_header.pf_dw_rgb_bit_count = 16;
            dds_header.pf_dw_r_bit_mask = 0x0000f800;
            dds_header.pf_dw_g_bit_mask = 0x000007e0;
            dds_header.pf_dw_b_bit_mask = 0x0000001f;
            dds_header.dw_pitch_or_linear_size = width as u32 * height as u32 * 2; // 16bpp
        }
        Dxgi::B8G8R8X8_UNORM => {
            dds_header.pf_dw_flags = DDS_RGBA;
            dds_header.pf_dw_rgb_bit_count = 32;
            dds_header.pf_dw_r_bit_mask = 0x00FF0000;
            dds_header.pf_dw_g_bit_mask = 0x0000FF00;
            dds_header.pf_dw_b_bit_mask = 0x000000FF;
            dds_header.pf_dw_a_bit_mask = 0xFF000000;
            dds_header.dw_pitch_or_linear_size = width as u32 * height as u32 * 4; // 32bpp
        }
        Dxgi::R16G16B16A16_FLOAT => {
            dds_header.dw_header_flags = 0x2100F;
            dds_header.dw_depth = 1;
            dds_header.pf_dw_flags = DDS_FOURCC;
            dds_header.pf_dw_four_cc = 0x71;
            dds_header.dw_pitch_or_linear_size = width as u32 * 8;
        }
        Dxgi::R16G16B16A16_UNORM => {
            dds_header.dw_header_flags = 0x2100F;
            dds_header.dw_depth = 1;
            dds_header.pf_dw_flags = DDS_FOURCC;
            dds_header.pf_dw_four_cc = 0x24;
            dds_header.dw_pitch_or_linear_size = width as u32 * 8;
        }
        Dxgi::R8G8B8A8_UNORM_SRGB => {
            dds_header.dw_header_flags = 0x2100F;
            dds_header.pf_dw_flags = DDS_FOURCC;
            dds_header.pf_dw_four_cc = make_fourcc(b'D', b'X', b'1', b'0');
            dds_header.dw_pitch_or_linear_size = width as u32 * 4;
        }
        Dxgi::R8_UNORM => {
            dds_header.dw_header_flags = 0x2100F;
            dds_header.pf_dw_flags = 0x20000;
            dds_header.pf_dw_rgb_bit_count = 8;
            dds_header.pf_dw_r_bit_mask = 0xFF;
            dds_header.dw_pitch_or_linear_size = width as u32;
        }
        Dxgi::R8G8B8A8_SNORM => {
            dds_header.dw_header_flags = 0x2100F;
            dds_header.pf_dw_flags = 0x00080000;
            dds_header.pf_dw_rgb_bit_count = 32;
            dds_header.pf_dw_r_bit_mask = 0x000000FF;
            dds_header.pf_dw_g_bit_mask = 0x0000FF00;
            dds_header.pf_dw_b_bit_mask = 0x00FF0000;
            dds_header.pf_dw_a_bit_mask = 0xFF000000;
            dds_header.dw_pitch_or_linear_size = width as u32 * 4;
        }
        Dxgi::BC3_UNORM => {
            dds_header.pf_dw_flags = DDS_FOURCC;
            dds_header.pf_dw_four_cc = make_fourcc(b'D', b'X', b'T', b'5');
            dds_header.dw_pitch_or_linear_size = (width as u32 * height as u32) as u32; // 8bpp
        }
        Dxgi::BC4_UNORM => {
            dds_header.dw_header_flags = 0xA1007;
            dds_header.pf_dw_flags = DDS_FOURCC;
            dds_header.pf_dw_four_cc = make_fourcc(b'B', b'C', b'4', b'U');
            dds_header.dw_pitch_or_linear_size =
                ((width / 4) * (height / 4) * 8) as u32;
        }
        Dxgi::BC5_SNORM => {
            dds_header.pf_dw_flags = DDS_FOURCC;
            dds_header.pf_dw_four_cc = make_fourcc(b'B', b'C', b'5', b'S');
            dds_header.dw_pitch_or_linear_size = (width as u32 * height as u32) as u32; // 8bpp
        }
        Dxgi::B8G8R8A8_UNORM => {
            dds_header.dw_header_flags = 0x2100F;
            dds_header.pf_dw_flags = DDS_RGBA;
            dds_header.pf_dw_rgb_bit_count = 32;
            dds_header.pf_dw_r_bit_mask = 0x00FF0000;
            dds_header.pf_dw_g_bit_mask = 0x0000FF00;
            dds_header.pf_dw_b_bit_mask = 0x000000FF;
            dds_header.pf_dw_a_bit_mask = 0xFF000000;
            dds_header.dw_pitch_or_linear_size = width as u32 * 4;
        }
        Dxgi::BC6H_UF16 => {
            dds_header.pf_dw_flags = DDS_FOURCC;
            dds_header.pf_dw_four_cc = make_fourcc(b'D', b'X', b'1', b'0');
            dds_header.dw_pitch_or_linear_size =
                (ceil_div4(width) * ceil_div4(height) * 16) as u32;
        }
        Dxgi::BC7_UNORM => {
            dds_header.pf_dw_flags = DDS_FOURCC;
            dds_header.pf_dw_four_cc = make_fourcc(b'D', b'X', b'1', b'0');
            dds_header.dw_pitch_or_linear_size =
                (ceil_div4(width) * ceil_div4(height) * 16) as u32;
        }
    }

    dds_header.dw_surface_flags = DDS_SURFACE_FLAGS_TEXTURE;

    if num_mips > 1 {
        dds_header.dw_surface_flags |= DDS_SURFACE_FLAGS_COMPLEX | DDS_SURFACE_FLAGS_MIPMAP;
    } else if is_cubemap == 1 {
        dds_header.dw_surface_flags |= DDS_SURFACE_FLAGS_COMPLEX;
    }

    // Version 7 has 0xFE00 added to surface flags when files have multiple
    // mipmaps and are cubemaps. Unknown what 0xFE00 means currently.
    if entry.archive.ba2_version == 7 && num_mips > 1 && is_cubemap == 1 {
        dds_header.dw_surface_flags |= 0xFE00;
        dds_header.dw_cubemap_flags = 0x0; // This is also reset for some reason
    }

    // If tileMode is NOT TILE_MODE_DEFAULT assume Xbox format
    if tile_mode as u32 != TILE_MODE_DEFAULT {
        match dxgi {
            Dxgi::BC1_UNORM
            | Dxgi::BC1_UNORM_SRGB
            | Dxgi::BC2_UNORM
            | Dxgi::BC3_UNORM
            | Dxgi::BC3_UNORM_SRGB
            | Dxgi::BC4_UNORM
            | Dxgi::BC5_SNORM
            | Dxgi::BC5_UNORM
            | Dxgi::BC7_UNORM
            | Dxgi::BC7_UNORM_SRGB => {
                dds_header.pf_dw_four_cc = make_fourcc(b'X', b'B', b'O', b'X');
            }
            _ => {}
        }
    }

    stream.write_all(&DDS_MAGIC.to_le_bytes())?;
    dds_header.write(stream)?;

    let needs_dxt10 = match dxgi {
        Dxgi::BC1_UNORM_SRGB
        | Dxgi::BC3_UNORM_SRGB
        | Dxgi::BC6H_UF16
        | Dxgi::BC7_UNORM
        | Dxgi::BC7_UNORM_SRGB
        | Dxgi::R32G32B32A32_FLOAT
        | Dxgi::R8G8B8A8_UNORM_SRGB => true,
        _ => false,
    };

    if needs_dxt10 {
        write_dxt10(stream, format, is_cubemap)?;
    } else if tile_mode as u32 != TILE_MODE_DEFAULT {
        write_dxt10(stream, format, is_cubemap)?;
    }

    // If tileMode is NOT TILE_MODE_DEFAULT assume Xbox format
    if tile_mode as u32 != TILE_MODE_DEFAULT {
        stream.write_all(&tile_mode.to_le_bytes())?;
        stream.write_all(&XBOX_BASE_ALIGNMENT.to_le_bytes())?;
        let pos = std::io::Seek::seek(stream, std::io::SeekFrom::Current(0))?;
        set_data_size_position(entry, pos as i64);
        stream.write_all(&0u32.to_le_bytes())?;
        stream.write_all(&XBOX_XDK_VERSION.to_le_bytes())?;
    }

    Ok(())
}

fn write_dxt10(
    stream: &mut dyn Write,
    format: u8,
    is_cubemap: u8,
) -> std::io::Result<()> {
    // new DDS_HEADER_DXT10 { dxgiFormat = format, resourceDimension =
    // DIMENSION_TEXTURE2D, miscFlag = cubemap ? TEXTURECUBE : 0, arraySize = 1,
    // miscFlags2 = DDS_ALPHA_MODE_UNKNOWN }
    stream.write_all(&(format as u32).to_le_bytes())?;
    stream.write_all(&DIMENSION_TEXTURE2D.to_le_bytes())?;
    stream.write_all(&(if is_cubemap == 1 { DDS_RESOURCE_MISC_TEXTURECUBE } else { 0 }).to_le_bytes())?;
    stream.write_all(&1u32.to_le_bytes())?;
    stream.write_all(&DDS_ALPHA_MODE_UNKNOWN.to_le_bytes())?;
    Ok(())
}

fn ceil_div4(v: u16) -> u32 {
    // Math.Ceiling(width / 4m)
    ((v as u32 + 3) / 4) as u32
}

fn set_data_size_position(entry: &mut ArchiveEntry, pos: i64) {
    if let EntryKind::Ba2Texture { data_size_position, .. } = &mut entry.kind {
        *data_size_position = pos;
    }
}

/// Port of the trailing `bw.WriteAt(dataSizePosition, (uint)bw.BaseStream.Length - 164)`
/// in `BA2TextureEntry.WriteDataToStream` (no-op when there is no Xbox footer).
pub fn finalize_texture_header(entry: &mut ArchiveEntry, stream: &mut crate::archive_extract::DynStream) -> Result<()> {
    let data_size_position = match &entry.kind {
        EntryKind::Ba2Texture { data_size_position, .. } => *data_size_position,
        _ => return Ok(()),
    };

    if data_size_position > -1 {
        let end = stream.stream_position()? as u32;
        std::io::Seek::seek(stream, SeekFrom::Start(data_size_position as u64))?;
        stream.write_all(&(end - 164).to_le_bytes())?;
        // WriteAt with returnPosition: true restores the position
        std::io::Seek::seek(stream, SeekFrom::Start(end as u64))?;
    }
    Ok(())
}

const GNF_HEADER_MAGIC: u32 = 0x2046_4E47;
const GNF_HEADER_CONTENT_SIZE: u32 = 248;

/// Port of `BA2GNFEntry.WriteHeader(stream)`.
pub fn write_gnf_header(entry: &ArchiveEntry, stream: &mut dyn Write) -> Result<()> {
    let gnf_header = match &entry.kind {
        EntryKind::Ba2Gnf { gnf_header, .. } => gnf_header.clone(),
        _ => return Ok(()),
    };
    let real_size = entry.real_size;

    stream.write_all(&GNF_HEADER_MAGIC.to_le_bytes())?; // 'GNF ' magic
    stream.write_all(&GNF_HEADER_CONTENT_SIZE.to_le_bytes())?; // Content-size. Seems to be either 4 or 8 bytes

    stream.write_all(&[0x2])?; // Version
    stream.write_all(&[0x1])?; // Texture Count
    stream.write_all(&[0x8])?; // Alignment
    stream.write_all(&[0x0])?; // Unused

    // BitConverter.GetBytes(RealSize + 256).Reverse() → big-endian u32
    stream.write_all(&(real_size.wrapping_add(256)).to_be_bytes())?;
    stream.write_all(&gnf_header)?;

    for _ in 0..208 {
        stream.write_all(&[0x0])?; // Padding
    }

    Ok(())
}
