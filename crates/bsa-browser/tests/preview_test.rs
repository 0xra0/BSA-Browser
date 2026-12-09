//! Preview decode tests: synthetic DDS files (DXT10 RGBA8 + legacy RGB24),
//! the downscale rule, and the `Common.PreviewTexture` dispatch.

use bsa_browser::preview_decode::{decode_dds, resize_to_max, DecodedImage};

fn u32le(v: &mut Vec<u8>, x: u32) {
    v.extend_from_slice(&x.to_le_bytes());
}

/// Builds a minimal DDS with a DXT10 header for R8G8B8A8_UNORM (id 28).
fn build_dds_rgba8_dxt10(width: u32, height: u32, pixels: &[(u8, u8, u8, u8)]) -> Vec<u8> {
    let mut d = Vec::new();
    u32le(&mut d, 0x2053_4444); // "DDS "
    u32le(&mut d, 124); // dwSize
    u32le(&mut d, 0x1007 | 0x1000); // flags CAPS|HEIGHT|WIDTH|PIXELFORMAT|LINEARSIZE
    u32le(&mut d, height);
    u32le(&mut d, width);
    u32le(&mut d, 0); // pitch
    u32le(&mut d, 0); // depth
    u32le(&mut d, 0); // mipMapCount
    for _ in 0..11 {
        u32le(&mut d, 0); // reserved1
    }
    // DDS_PIXELFORMAT: fourCC "DX10"
    u32le(&mut d, 32);
    u32le(&mut d, 0x4); // DDPF_FOURCC
    let dx10 = b"DX10";
    d.extend_from_slice(dx10);
    u32le(&mut d, 0);
    u32le(&mut d, 0);
    u32le(&mut d, 0);
    u32le(&mut d, 0);
    u32le(&mut d, 0);
    // caps/reserved
    u32le(&mut d, 0x1000); // surface flags texture
    u32le(&mut d, 0); // cubemap flags
    for _ in 0..3 {
        u32le(&mut d, 0); // reserved2
    }
    // DDS_HEADER_DXT10
    u32le(&mut d, 28); // DXGI_R8G8B8A8_UNORM
    u32le(&mut d, 3); // DIMENSION_TEXTURE2D
    u32le(&mut d, 0); // miscFlag
    u32le(&mut d, 1); // arraySize
    u32le(&mut d, 0); // miscFlags2
    // pixel data
    for (r, g, b, a) in pixels {
        d.extend_from_slice(&[*r, *g, *b, *a]);
    }
    d
}

#[test]
fn decode_rgba8_dxt10_dds() {
    let pixels = [(255u8, 0, 0, 255), (0, 255, 0, 128), (0, 0, 255, 0), (255, 255, 255, 255)];
    let dds = build_dds_rgba8_dxt10(2, 2, &pixels);
    let img = decode_dds(&dds).unwrap();
    assert_eq!((img.width, img.height), (2, 2));
    assert_eq!(img.format_name, "R8G8B8A8_UNORM");
    assert_eq!(img.rgba, [255, 0, 0, 255, 0, 255, 0, 128, 0, 0, 255, 0, 255, 255, 255, 255]);
}

#[test]
fn decode_legacy_rgb24_dds() {
    // Legacy header: DDPF_RGB, 24bpp, BGR order (like Pfim's Rgb24).
    let mut d = Vec::new();
    u32le(&mut d, 0x2053_4444);
    u32le(&mut d, 124);
    u32le(&mut d, 0x1007 | 0x8); // + DDSD_PITCH
    u32le(&mut d, 2); // height
    u32le(&mut d, 2); // width
    u32le(&mut d, 2 * 3); // pitch
    u32le(&mut d, 0);
    u32le(&mut d, 0);
    for _ in 0..11 {
        u32le(&mut d, 0);
    }
    u32le(&mut d, 32); // pf size
    u32le(&mut d, 0x40); // DDPF_RGB
    u32le(&mut d, 0); // fourCC
    u32le(&mut d, 24); // rgbBitCount
    u32le(&mut d, 0x00FF0000); // R mask
    u32le(&mut d, 0x0000FF00); // G mask
    u32le(&mut d, 0x000000FF); // B mask
    u32le(&mut d, 0); // A mask
    u32le(&mut d, 0x1000);
    u32le(&mut d, 0);
    for _ in 0..3 {
        u32le(&mut d, 0);
    }
    // BGR pixels: (255,0,0) red → B,G,R
    d.extend_from_slice(&[0, 0, 255]);
    d.extend_from_slice(&[0, 255, 0]);
    d.extend_from_slice(&[255, 0, 0]);
    d.extend_from_slice(&[255, 255, 255]);

    let img = decode_dds(&d).unwrap();
    assert_eq!((img.width, img.height), (2, 2));
    // Red pixel decodes to RGB(255,0,0), alpha opaque
    assert_eq!(&img.rgba[..4], &[255, 0, 0, 255]);
}

#[test]
fn resize_preserves_aspect_and_limits() {
    let image = DecodedImage {
        width: 2000,
        height: 1000,
        rgba: vec![0; 2000 * 1000 * 4],
        format_name: "BC1_UNORM".into(),
    };
    let resized = resize_to_max(&image, 1024, 1024);
    assert_eq!((resized.width, resized.height), (1024, 512));
    assert_eq!(resized.format_name, "BC1_UNORM");

    // Small image stays untouched
    let small = DecodedImage {
        width: 64,
        height: 64,
        rgba: vec![0; 64 * 64 * 4],
        format_name: String::new(),
    };
    let same = resize_to_max(&small, 1024, 1024);
    assert_eq!((same.width, same.height), (64, 64));
}

#[test]
fn decode_rejects_garbage() {
    assert!(decode_dds(b"not a dds file").is_err());
}

#[test]
fn decode_bc1_dds() {
    // Legacy DXT1 block: 2x2 texels using the endpoint-only mode.
    // Color0 = max, Color1 = 0, selectors all 0 → all texels = color0.
    let mut block = Vec::new();
    let c0: u16 = 0xF800; // red 5-bit max
    block.extend_from_slice(&c0.to_le_bytes());
    block.extend_from_slice(&0u16.to_le_bytes());
    block.extend_from_slice(&0u32.to_le_bytes());

    // Replace the DXT10 path with plain DXT1: simpler — patch the fourCC.
    let mut legacy = Vec::new();
    u32le(&mut legacy, 0x2053_4444);
    u32le(&mut legacy, 124);
    u32le(&mut legacy, 0x1007 | 0x1000);
    u32le(&mut legacy, 4); // height
    u32le(&mut legacy, 4); // width
    u32le(&mut legacy, 8); // linear size (BC1: 8 bytes per 4x4 block)
    u32le(&mut legacy, 0);
    u32le(&mut legacy, 0);
    for _ in 0..11 {
        u32le(&mut legacy, 0);
    }
    u32le(&mut legacy, 32);
    u32le(&mut legacy, 0x4);
    legacy.extend_from_slice(b"DXT1");
    u32le(&mut legacy, 0);
    u32le(&mut legacy, 0);
    u32le(&mut legacy, 0);
    u32le(&mut legacy, 0);
    u32le(&mut legacy, 0);
    u32le(&mut legacy, 0x1000);
    u32le(&mut legacy, 0);
    for _ in 0..3 {
        u32le(&mut legacy, 0);
    }
    legacy.extend_from_slice(&block);

    let img = decode_dds(&legacy).unwrap();
    assert_eq!((img.width, img.height), (4, 4));
    assert_eq!(img.format_name, "DXT1");
    // All texels decode to the c0 color (red), fully opaque.
    for px in img.rgba.chunks_exact(4) {
        assert_eq!(px[0], 255); // R
        assert_eq!(px[1], 0);
        assert_eq!(px[2], 0);
        assert_eq!(px[3], 255);
    }
}


/// DDS with a legacy DDPF_LUMINANCE 8-bit header — what the ported
/// BA2TextureEntry writer produces for DXGI R8_UNORM (GetHeaderSize adds no
/// DXT10 header for it). Pfim decodes this as `Rgb8`; the C# DDSViewer throws
/// NotImplementedException for it. This port expands it to grayscale RGBA
/// (documented improvement — real StarbornPrime AO/roughness masks preview).
#[test]
fn dds_legacy_luminance_r8() {
    let mut d = Vec::new();
    d.extend_from_slice(b"DDS ");
    d.extend_from_slice(&124u32.to_le_bytes()); // dwSize
    d.extend_from_slice(&0x0002100fu32.to_le_bytes()); // flags: CAPS|HEIGHT|WIDTH|PITCH|PIXELFORMAT|MIPMAP
    d.extend_from_slice(&16u32.to_le_bytes()); // height
    d.extend_from_slice(&16u32.to_le_bytes()); // width
    d.extend_from_slice(&16u32.to_le_bytes()); // pitch
    d.extend_from_slice(&0u32.to_le_bytes()); // depth
    d.extend_from_slice(&1u32.to_le_bytes()); // mip count
    d.extend_from_slice(&[0u8; 44]); // reserved
    d.extend_from_slice(&32u32.to_le_bytes()); // pf size
    d.extend_from_slice(&0x00020000u32.to_le_bytes()); // DDPF_LUMINANCE
    d.extend_from_slice(&[0u8; 4]); // fourCC
    d.extend_from_slice(&8u32.to_le_bytes()); // bit count
    d.extend_from_slice(&0xffu32.to_le_bytes()); // R mask (luminance)
    d.extend_from_slice(&[0u8; 12]); // G/B/A masks
    d.extend_from_slice(&[0u8; 20]); // caps + reserved2 (header total = 124)
    let body: Vec<u8> = (0..256u32).map(|i| (i % 251) as u8).collect();
    d.extend_from_slice(&body);

    let img = bsa_browser::preview_decode::decode_dds(&d).expect("decode luminance dds");
    assert_eq!((img.width, img.height), (16, 16));
    assert_eq!(img.format_name, "Rgb8");
    // grayscale expansion: R == G == B, alpha 255
    for (i, px) in img.rgba.chunks_exact(4).enumerate() {
        assert_eq!(px[0], body[i]);
        assert_eq!(px[0], px[1]);
        assert_eq!(px[1], px[2]);
        assert_eq!(px[3], 255);
    }
}
