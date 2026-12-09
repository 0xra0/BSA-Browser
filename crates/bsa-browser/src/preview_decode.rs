//! Port of `BSA Browser/Preview/DDSViewer.cs` + `Common.PreviewTexture` —
//! image decoding (DDS incl. BC1–BC7 via `texture2ddecoder`, plus PNG/BMP/JPG
//! through the `image` crate) and the size-preserving downscale.
//!
//! The chunk loops mirror the C# byte-walking directly; the `as_chunks`
//! style is a pure readability preference (clippy::chunks_exact_to_as_chunks).
#![allow(clippy::chunks_exact_to_as_chunks)]

/// A decoded RGBA8 image ready to display.
#[derive(Debug, Clone)]
pub struct DecodedImage {
    pub width: usize,
    pub height: usize,
    /// RGBA8, row-major.
    pub rgba: Vec<u8>,
    /// The pixel format name shown in the title (Pfim's FourCC string).
    pub format_name: String,
}

#[derive(Debug)]
pub enum DecodeError {
    UnsupportedFormat(String),
    Decode(String),
    Io(std::io::Error),
}

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnsupportedFormat(s) => write!(f, "Unsupported Pfim format: {}", s),
            Self::Decode(s) => write!(f, "{}", s),
            Self::Io(e) => write!(f, "{}", e),
        }
    }
}

impl From<std::io::Error> for DecodeError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

// -- DDS header parsing (matches the DDS layout the BA2 lib generates) -------

const DDS_MAGIC: u32 = 0x2053_4444;
const DDPF_FOURCC: u32 = 0x4;
const DDPF_RGB: u32 = 0x40;
/// Single-channel uncompressed data (Pfim decodes 8-bit luminance as `Rgb8`).
const DDPF_LUMINANCE: u32 = 0x20000;

#[derive(Debug, Clone, Copy)]
struct DdsPixelFormat {
    dw_flags: u32,
    four_cc: u32,
    rgb_bit_count: u32,
    r_mask: u32,
    g_mask: u32,
    b_mask: u32,
    a_mask: u32,
}

#[derive(Debug, Clone, Copy)]
struct DdsHeader {
    height: u32,
    width: u32,
    #[allow(dead_code)] // parsed for parity with the DDS layout; decode uses mip 0
    mip_map_count: u32,
    pixel_format: DdsPixelFormat,
}

#[derive(Debug, Clone, Copy)]
struct DdsDxt10Header {
    dxgi_format: u32,
}

fn read_u32(data: &[u8], pos: usize) -> Option<u32> {
    if pos + 4 > data.len() {
        return None;
    }
    Some(u32::from_le_bytes([
        data[pos],
        data[pos + 1],
        data[pos + 2],
        data[pos + 3],
    ]))
}

fn parse_dds(data: &[u8]) -> Option<(DdsHeader, Option<DdsDxt10Header>, usize)> {
    if data.len() < 4 + 124 || read_u32(data, 0)? != DDS_MAGIC {
        return None;
    }
    let h = 4; // header start
    let header = DdsHeader {
        // Offsets from the magic: dwSize 0, dwFlags 4, dwHeight 8, dwWidth 12,
        // dwPitchOrLinearSize 16, dwDepth 20, dwMipMapCount 24.
        height: read_u32(data, h + 8)?,
        width: read_u32(data, h + 12)?,
        mip_map_count: read_u32(data, h + 24)?,
        // DDS_PIXELFORMAT lives at header offset 72 (file offset 76):
        // dwSize 72, dwFlags 76, dwFourCC 80, dwRGBBitCount 84, masks 88..104.
        pixel_format: DdsPixelFormat {
            dw_flags: read_u32(data, h + 76)?,
            four_cc: read_u32(data, h + 80)?,
            rgb_bit_count: read_u32(data, h + 84)?,
            r_mask: read_u32(data, h + 88)?,
            g_mask: read_u32(data, h + 92)?,
            b_mask: read_u32(data, h + 96)?,
            a_mask: read_u32(data, h + 100)?,
        },
    };
    let mut dxt10 = None;
    let mut data_offset = 4 + 124;
    // FourCC "DX10" → extended header (20 bytes)
    if header.pixel_format.dw_flags & DDPF_FOURCC != 0 && header.pixel_format.four_cc == fourcc(b'D', b'X', b'1', b'0') {
        dxt10 = Some(DdsDxt10Header {
            dxgi_format: read_u32(data, data_offset)?,
        });
        data_offset += 20;
    }
    Some((header, dxt10, data_offset))
}

fn fourcc(a: u8, b: u8, c: u8, d: u8) -> u32 {
    (a as u32) | ((b as u32) << 8) | ((c as u32) << 16) | ((d as u32) << 24)
}

// DXGI format ids (subset used by the archive lib's DDS writer)
const DXGI_R8G8B8A8_UNORM: u32 = 28;
const DXGI_R8G8B8A8_UNORM_SRGB: u32 = 29;
const DXGI_R8G8B8A8_SNORM: u32 = 31;
const DXGI_R16G16B16A16_FLOAT: u32 = 10;
const DXGI_R16G16B16A16_UNORM: u32 = 11;
const DXGI_R32G32B32A32_FLOAT: u32 = 2;
const DXGI_R8_UNORM: u32 = 61;
const DXGI_B5G6R5_UNORM: u32 = 85;
const DXGI_B8G8R8A8_UNORM: u32 = 87;
const DXGI_B8G8R8X8_UNORM: u32 = 88;
const DXGI_BC1_UNORM: u32 = 71;
const DXGI_BC1_UNORM_SRGB: u32 = 72;
const DXGI_BC2_UNORM: u32 = 74;
const DXGI_BC3_UNORM: u32 = 77;
const DXGI_BC3_UNORM_SRGB: u32 = 78;
const DXGI_BC4_UNORM: u32 = 80;
const DXGI_BC5_UNORM: u32 = 83;
const DXGI_BC5_SNORM: u32 = 84;
const DXGI_BC6H_UF16: u32 = 95;
const DXGI_BC7_UNORM: u32 = 98;
const DXGI_BC7_UNORM_SRGB: u32 = 99;

/// Block-compressed and uncompressed DDS decoding. Mip level 0 is decoded
/// (Pfim decodes the full chain; the viewer only shows the base image).
pub fn decode_dds(data: &[u8]) -> Result<DecodedImage, DecodeError> {
    let (header, dxt10, data_offset) =
        parse_dds(data).ok_or_else(|| DecodeError::Decode("Invalid DDS header".into()))?;
    let (width, height) = (header.width as usize, header.height as usize);
    if width == 0 || height == 0 {
        return Err(DecodeError::Decode("Invalid DDS dimensions".into()));
    }

    let pf = header.pixel_format;
    let body = &data[data_offset.min(data.len())..];

    // Resolve the format name (Pfim uses the FourCC as DDSFormat string).
    let four_cc_str = |cc: u32| -> String {
        let bytes = cc.to_le_bytes();
        bytes.iter().map(|&b| b as char).collect::<String>().trim_end_matches('\0').to_string()
    };

    if let Some(dxt10) = dxt10 {
        let dxgi = dxt10.dxgi_format;
        let format_name = format_name_dxgi(dxgi);
        let rgba = decode_dxgi(dxgi, body, width, height)?;
        return Ok(DecodedImage {
            width,
            height,
            rgba,
            format_name: format_name.to_string(),
        });
    }

    // Legacy FourCC formats
    if pf.dw_flags & DDPF_FOURCC != 0 {
        let cc = pf.four_cc;
        let rgba = match cc {
            c if c == fourcc(b'D', b'X', b'T', b'1') => decode_bc(body, width, height, BlockFormat::BC1)?,
            c if c == fourcc(b'D', b'X', b'T', b'2') || c == fourcc(b'D', b'X', b'T', b'3') => {
                decode_bc(body, width, height, BlockFormat::BC2)?
            }
            c if c == fourcc(b'D', b'X', b'T', b'4') || c == fourcc(b'D', b'X', b'T', b'5') => {
                decode_bc(body, width, height, BlockFormat::BC3)?
            }
            c if c == fourcc(b'B', b'C', b'4', b'U') => decode_bc(body, width, height, BlockFormat::BC4)?,
            c if c == fourcc(b'B', b'C', b'5', b'U') || c == fourcc(b'B', b'C', b'5', b'S') => {
                decode_bc(body, width, height, BlockFormat::BC5)?
            }
            0x71 => return decode_r16g16b16a16_float(body, width, height),
            0x24 => return decode_r16g16b16a16_unorm(body, width, height),
            other => {
                return Err(DecodeError::UnsupportedFormat(format!(
                    "Unsupported Pfim image format: {}",
                    four_cc_str(other)
                )))
            }
        };
        let format_name = four_cc_str(cc);
        return Ok(DecodedImage {
            width,
            height,
            rgba,
            format_name,
        });
    }

    // Uncompressed single-channel (luminance) data — Pfim decodes 8-bit
    // luminance as `Rgb8`; the C# DDSViewer then throws
    // NotImplementedException for it. This port expands it to grayscale RGBA
    // so R8_UNORM masks (AO/roughness) preview (documented improvement).
    if pf.dw_flags & DDPF_LUMINANCE != 0 && pf.dw_flags & DDPF_FOURCC == 0 {
        match pf.rgb_bit_count {
            8 => {
                let rgba = decode_r8(body, width, height)?;
                return Ok(DecodedImage {
                    width,
                    height,
                    rgba,
                    format_name: "Rgb8".to_string(),
                });
            }
            _ => {
                return Err(DecodeError::UnsupportedFormat(format!(
                    "Unsupported Pfim image format: luminance {} bit",
                    pf.rgb_bit_count
                )))
            }
        }
    }

    // Uncompressed pixel formats (Pfim: Rgb24 / Rgba32)
    if pf.dw_flags & DDPF_RGB != 0 {
        match pf.rgb_bit_count {
            24 => {
                let rgba = decode_rgb24(body, width, height)?;
                return Ok(DecodedImage {
                    width,
                    height,
                    rgba,
                    format_name: "RGB".to_string(),
                });
            }
            32 => {
                let rgba = decode_masked32(body, width, height, &pf)?;
                let name = if pf.a_mask != 0 { "RGBA" } else { "RGBX" };
                return Ok(DecodedImage {
                    width,
                    height,
                    rgba,
                    format_name: name.to_string(),
                });
            }
            16 => {
                // B5G6R5_UNORM style
                let rgba = decode_b5g6r5(body, width, height)?;
                return Ok(DecodedImage {
                    width,
                    height,
                    rgba,
                    format_name: "B5G6R5".to_string(),
                });
            }
            _ => {}
        }
    }

    Err(DecodeError::UnsupportedFormat("unknown DDS layout".into()))
}

/// Decodes a DXGI-format DDS body (DXT10 extended header path).
fn decode_dxgi(dxgi: u32, body: &[u8], width: usize, height: usize) -> Result<Vec<u8>, DecodeError> {
    match dxgi {
        DXGI_BC1_UNORM | DXGI_BC1_UNORM_SRGB => decode_bc(body, width, height, BlockFormat::BC1),
        DXGI_BC2_UNORM => decode_bc(body, width, height, BlockFormat::BC2),
        DXGI_BC3_UNORM | DXGI_BC3_UNORM_SRGB => decode_bc(body, width, height, BlockFormat::BC3),
        DXGI_BC4_UNORM => decode_bc(body, width, height, BlockFormat::BC4),
        DXGI_BC5_UNORM | DXGI_BC5_SNORM => decode_bc(body, width, height, BlockFormat::BC5),
        DXGI_BC6H_UF16 => decode_bc(body, width, height, BlockFormat::BC6H),
        DXGI_BC7_UNORM | DXGI_BC7_UNORM_SRGB => decode_bc(body, width, height, BlockFormat::BC7),
        DXGI_R8G8B8A8_UNORM
        | DXGI_R8G8B8A8_UNORM_SRGB
        | DXGI_R8G8B8A8_SNORM => decode_rgba8(body, width, height),
        DXGI_R8_UNORM => decode_r8(body, width, height),
        DXGI_B8G8R8A8_UNORM => decode_bgra8(body, width, height, true),
        DXGI_B8G8R8X8_UNORM => decode_bgra8(body, width, height, false),
        DXGI_B5G6R5_UNORM => decode_b5g6r5(body, width, height),
        DXGI_R16G16B16A16_FLOAT => Ok(decode_r16g16b16a16_float(body, width, height)?.rgba),
        DXGI_R16G16B16A16_UNORM => Ok(decode_r16g16b16a16_unorm(body, width, height)?.rgba),
        DXGI_R32G32B32A32_FLOAT => decode_rgba32float(body, width, height),
        other => Err(DecodeError::UnsupportedFormat(format!(
            "Unsupported Pfim format: {}",
            format_name_dxgi(other)
        ))),
    }
}

fn decode_rgba8(body: &[u8], width: usize, height: usize) -> Result<Vec<u8>, DecodeError> {
    let needed = width * height * 4;
    if body.len() < needed {
        return Err(DecodeError::Decode("DDS data truncated".into()));
    }
    Ok(body[..needed].to_vec())
}

fn decode_r8(body: &[u8], width: usize, height: usize) -> Result<Vec<u8>, DecodeError> {
    let needed = width * height;
    if body.len() < needed {
        return Err(DecodeError::Decode("DDS data truncated".into()));
    }
    let mut rgba = vec![0u8; width * height * 4];
    for (i, px) in rgba.chunks_exact_mut(4).enumerate() {
        px[0] = body[i];
        px[1] = body[i];
        px[2] = body[i];
        px[3] = 255;
    }
    Ok(rgba)
}

fn decode_bgra8(body: &[u8], width: usize, height: usize, has_alpha: bool) -> Result<Vec<u8>, DecodeError> {
    let needed = width * height * 4;
    if body.len() < needed {
        return Err(DecodeError::Decode("DDS data truncated".into()));
    }
    let mut rgba = vec![0u8; width * height * 4];
    for (i, px) in rgba.chunks_exact_mut(4).enumerate() {
        px[0] = body[i * 4 + 2];
        px[1] = body[i * 4 + 1];
        px[2] = body[i * 4];
        px[3] = if has_alpha { body[i * 4 + 3] } else { 255 };
    }
    Ok(rgba)
}

fn decode_rgba32float(body: &[u8], width: usize, height: usize) -> Result<Vec<u8>, DecodeError> {
    let needed = width * height * 16;
    if body.len() < needed {
        return Err(DecodeError::Decode("DDS data truncated".into()));
    }
    let mut rgba = vec![0u8; width * height * 4];
    for (i, px) in rgba.chunks_exact_mut(4).enumerate() {
        for (c, dst) in px.iter_mut().enumerate() {
            let f = f32::from_le_bytes([
                body[i * 16 + c * 4],
                body[i * 16 + c * 4 + 1],
                body[i * 16 + c * 4 + 2],
                body[i * 16 + c * 4 + 3],
            ]);
            *dst = (f.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }
    Ok(rgba)
}

fn format_name_dxgi(dxgi: u32) -> &'static str {
    match dxgi {
        DXGI_R8G8B8A8_UNORM => "R8G8B8A8_UNORM",
        DXGI_R8G8B8A8_UNORM_SRGB => "R8G8B8A8_UNORM_SRGB",
        DXGI_R8G8B8A8_SNORM => "R8G8B8A8_SNORM",
        DXGI_R16G16B16A16_FLOAT => "R16G16B16A16_FLOAT",
        DXGI_R16G16B16A16_UNORM => "R16G16B16A16_UNORM",
        DXGI_R32G32B32A32_FLOAT => "R32G32B32A32_FLOAT",
        DXGI_R8_UNORM => "R8_UNORM",
        DXGI_B5G6R5_UNORM => "B5G6R5_UNORM",
        DXGI_B8G8R8A8_UNORM => "B8G8R8A8_UNORM",
        DXGI_B8G8R8X8_UNORM => "B8G8R8X8_UNORM",
        DXGI_BC1_UNORM => "BC1_UNORM",
        DXGI_BC1_UNORM_SRGB => "BC1_UNORM_SRGB",
        DXGI_BC2_UNORM => "BC2_UNORM",
        DXGI_BC3_UNORM => "BC3_UNORM",
        DXGI_BC3_UNORM_SRGB => "BC3_UNORM_SRGB",
        DXGI_BC4_UNORM => "BC4_UNORM",
        DXGI_BC5_UNORM => "BC5_UNORM",
        DXGI_BC5_SNORM => "BC5_SNORM",
        DXGI_BC6H_UF16 => "BC6H_UF16",
        DXGI_BC7_UNORM => "BC7_UNORM",
        DXGI_BC7_UNORM_SRGB => "BC7_UNORM_SRGB",
        _ => "UNKNOWN",
    }
}

#[derive(Debug, Clone, Copy)]
enum BlockFormat {
    BC1,
    BC2,
    BC3,
    BC4,
    BC5,
    BC6H,
    BC7,
}

fn decode_bc(
    body: &[u8],
    width: usize,
    height: usize,
    format: BlockFormat,
) -> Result<Vec<u8>, DecodeError> {
    let mut out = vec![0u32; width * height];
    let result = match format {
        BlockFormat::BC1 => texture2ddecoder::decode_bc1(body, width, height, &mut out),
        BlockFormat::BC2 => texture2ddecoder::decode_bc2(body, width, height, &mut out),
        BlockFormat::BC3 => texture2ddecoder::decode_bc3(body, width, height, &mut out),
        BlockFormat::BC4 => texture2ddecoder::decode_bc4(body, width, height, &mut out),
        BlockFormat::BC5 => texture2ddecoder::decode_bc5(body, width, height, &mut out),
        BlockFormat::BC6H => texture2ddecoder::decode_bc6(body, width, height, &mut out, false),
        BlockFormat::BC7 => texture2ddecoder::decode_bc7(body, width, height, &mut out),
    };
    result.map_err(|e| DecodeError::Decode(e.to_string()))?;

    // texture2ddecoder's u32 pixels are LE bytes [B, G, R, A]; convert to RGBA8.
    let mut rgba = vec![0u8; width * height * 4];
    for (dst, src) in rgba.chunks_exact_mut(4).zip(out.iter()) {
        let v = src.to_le_bytes();
        dst[0] = v[2];
        dst[1] = v[1];
        dst[2] = v[0];
        dst[3] = v[3];
    }
    Ok(rgba)
}

fn half_to_f32(h: u16) -> f32 {
    // IEEE 754 half precision → f32
    let sign = ((h >> 15) & 1) as u32;
    let exp = ((h >> 10) & 0x1F) as u32;
    let frac = (h & 0x3FF) as u32;
    if exp == 0 {
        if frac == 0 {
            f32::from_bits(sign << 31)
        } else {
            // Subnormal
            let e = 127u32.saturating_sub(15 + 10);
            f32::from_bits((sign << 31) | (e << 23) | (frac << 13))
        }
    } else if exp == 0x1F {
        f32::from_bits((sign << 31) | 0x7F80_0000 | (frac << 13))
    } else {
        let e = exp + 127 - 15;
        f32::from_bits((sign << 31) | (e << 23) | (frac << 13))
    }
}

fn decode_r16g16b16a16_float(
    body: &[u8],
    width: usize,
    height: usize,
) -> Result<DecodedImage, DecodeError> {
    let needed = width * height * 8;
    if body.len() < needed {
        return Err(DecodeError::Decode("DDS data truncated".into()));
    }
    let mut rgba = vec![0u8; width * height * 4];
    for (i, px) in rgba.chunks_exact_mut(4).enumerate() {
        for (c, dst) in px.iter_mut().enumerate() {
            let h = u16::from_le_bytes([body[i * 8 + c * 2], body[i * 8 + c * 2 + 1]]);
            let v = half_to_f32(h).clamp(0.0, 1.0);
            *dst = (v * 255.0).round() as u8;
        }
    }
    Ok(DecodedImage {
        width,
        height,
        rgba,
        format_name: "R16G16B16A16_FLOAT".into(),
    })
}

fn decode_r16g16b16a16_unorm(
    body: &[u8],
    width: usize,
    height: usize,
) -> Result<DecodedImage, DecodeError> {
    let needed = width * height * 8;
    if body.len() < needed {
        return Err(DecodeError::Decode("DDS data truncated".into()));
    }
    let mut rgba = vec![0u8; width * height * 4];
    for (i, px) in rgba.chunks_exact_mut(4).enumerate() {
        for (c, dst) in px.iter_mut().enumerate() {
            let v = u16::from_le_bytes([body[i * 8 + c * 2], body[i * 8 + c * 2 + 1]]);
            *dst = (v >> 8) as u8;
        }
    }
    Ok(DecodedImage {
        width,
        height,
        rgba,
        format_name: "R16G16B16A16_UNORM".into(),
    })
}

fn decode_rgb24(body: &[u8], width: usize, height: usize) -> Result<Vec<u8>, DecodeError> {
    let needed = width * height * 3;
    if body.len() < needed {
        return Err(DecodeError::Decode("DDS data truncated".into()));
    }
    let mut rgba = vec![0u8; width * height * 4];
    for (i, px) in rgba.chunks_exact_mut(4).enumerate() {
        // Pfim Rgb24 → BMP order BGR
        px[0] = body[i * 3 + 2];
        px[1] = body[i * 3 + 1];
        px[2] = body[i * 3];
        px[3] = 255;
    }
    Ok(rgba)
}

fn decode_masked32(
    body: &[u8],
    width: usize,
    height: usize,
    pf: &DdsPixelFormat,
) -> Result<Vec<u8>, DecodeError> {
    let needed = width * height * 4;
    if body.len() < needed {
        return Err(DecodeError::Decode("DDS data truncated".into()));
    }
    let extract = |v: u32, mask: u32| -> u8 {
        if mask == 0 {
            return 0;
        }
        let shift = mask.trailing_zeros();
        let bits = 32 - mask.leading_zeros() - shift; // count of set bits
        let value = (v & mask) >> shift;
        if bits >= 8 {
            (value >> (bits - 8)) as u8
        } else {
            (value << (8 - bits)) as u8
        }
    };
    let mut rgba = vec![0u8; width * height * 4];
    for (i, px) in rgba.chunks_exact_mut(4).enumerate() {
        let v = u32::from_le_bytes([
            body[i * 4],
            body[i * 4 + 1],
            body[i * 4 + 2],
            body[i * 4 + 3],
        ]);
        px[0] = extract(v, pf.r_mask);
        px[1] = extract(v, pf.g_mask);
        px[2] = extract(v, pf.b_mask);
        px[3] = if pf.a_mask != 0 {
            extract(v, pf.a_mask)
        } else {
            255
        };
    }
    Ok(rgba)
}

fn decode_b5g6r5(body: &[u8], width: usize, height: usize) -> Result<Vec<u8>, DecodeError> {
    let needed = width * height * 2;
    if body.len() < needed {
        return Err(DecodeError::Decode("DDS data truncated".into()));
    }
    let mut rgba = vec![0u8; width * height * 4];
    for (i, px) in rgba.chunks_exact_mut(4).enumerate() {
        let v = u16::from_le_bytes([body[i * 2], body[i * 2 + 1]]);
        let r = ((v >> 11) & 0x1F) as u8;
        let g = ((v >> 5) & 0x3F) as u8;
        let b = (v & 0x1F) as u8;
        px[0] = (r << 3) | (r >> 2);
        px[1] = (g << 2) | (g >> 4);
        px[2] = (b << 3) | (b >> 2);
        px[3] = 255;
    }
    Ok(rgba)
}

/// Decodes non-DDS images (PNG/BMP/JPG) through the `image` crate.
pub fn decode_image(data: &[u8]) -> Result<DecodedImage, DecodeError> {
    let img = image::load_from_memory(data).map_err(|e| DecodeError::Decode(e.to_string()))?;
    let rgba = img.to_rgba8().into_raw();
    Ok(DecodedImage {
        width: img.width() as usize,
        height: img.height() as usize,
        rgba,
        format_name: String::new(),
    })
}

/// Port of `DDSViewer.ResizeBitmap` / `CalculateNewSize`: aspect-preserving
/// downscale to fit within `max_w`×`max_h`.
pub fn resize_to_max(image: &DecodedImage, max_w: u32, max_h: u32) -> DecodedImage {
    if image.width as u32 <= max_w && image.height as u32 <= max_h {
        return image.clone();
    }
    let ratio_x = max_w as f64 / image.width as f64;
    let ratio_y = max_h as f64 / image.height as f64;
    let ratio = ratio_x.min(ratio_y);
    let new_w = ((image.width as f64 * ratio).round() as u32).max(1);
    let new_h = ((image.height as f64 * ratio).round() as u32).max(1);
    let img = image::RgbaImage::from_raw(
        image.width as u32,
        image.height as u32,
        image.rgba.clone(),
    )
    .expect("rgba buffer matches dimensions");
    let resized = image::imageops::resize(&img, new_w, new_h, image::imageops::FilterType::Triangle);
    DecodedImage {
        width: resized.width() as usize,
        height: resized.height() as usize,
        rgba: resized.into_raw(),
        format_name: image.format_name.clone(),
    }
}
