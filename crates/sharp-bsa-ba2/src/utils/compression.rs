//! Port of `Sharp.BSA.BA2/Utils/CompressionUtils.cs` and `Inflater.cs`.

use super::stream_utils::ProgressCallback;
use crate::binary::BinaryReader;
use crate::error::Result;
use std::io::{Read, Write};

const BUFFER_SIZE: usize = 4096 * 10;

/// Port of `CompressionUtils.Decompress`: reads `length` bytes from the
/// reader's current position, inflates them (zlib) into `output`.
pub fn decompress(
    reader: &mut BinaryReader,
    length: u32,
    output: &mut dyn Write,
    mut progress: ProgressCallback<'_>,
) -> Result<u64> {
    let raw = reader.read_bytes_short(length as usize)?;
    let mut decoder = flate2::read::ZlibDecoder::new(&raw[..]);

    let mut buffer = [0u8; BUFFER_SIZE];
    let mut written: u64 = 0;
    loop {
        let count = decoder.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        output.write_all(&buffer[..count])?;
        written += count as u64;
        if let Some(cb) = &mut progress {
            cb(written);
        }
    }
    if let Some(cb) = &mut progress {
        cb(written);
    }
    Ok(written)
}

/// Port of `CompressionUtils.DecompressLZ4` (K4os `LZ4Codec.Decode`).
pub fn decompress_lz4(
    reader: &mut BinaryReader,
    length: u32,
    uncompressed_length: u32,
    output: &mut dyn Write,
    progress: ProgressCallback<'_>,
) -> Result<u64> {
    let data = reader.read_bytes_short(length as usize)?;
    let mut decompressed = vec![0u8; uncompressed_length as usize];

    let written = lz4_flex::block::decompress_into(&data, &mut decompressed)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;

    output.write_all(&decompressed[..written])?;

    if let Some(cb) = progress {
        cb(written as u64);
    }
    Ok(written as u64)
}

/// Port of `CompressionUtils.DecompressBattlespireLzss` (XnGine LZSS).
pub fn decompress_battlespire_lzss(input: &[u8]) -> Vec<u8> {
    let mut window = [0u8; 4096];

    for b in window.iter_mut().take(4078) {
        *b = 0x20;
    }

    let mut window_pos: usize = 4078;
    let mut pos: usize = 0;
    let mut output: Vec<u8> = Vec::with_capacity(input.len() * 2);

    while pos < input.len() {
        let marker = input[pos];
        pos += 1;

        for bit in 0..8 {
            let raw_byte = ((marker >> bit) & 0x1) != 0;

            if raw_byte {
                if pos >= input.len() {
                    return output;
                }
                let value = input[pos];
                pos += 1;
                window[window_pos] = value;
                window_pos = (window_pos + 1) & 0x0FFF;
                output.push(value);
            } else {
                if pos + 1 >= input.len() {
                    return output;
                }
                let b0 = input[pos] as usize;
                let b1 = input[pos + 1] as usize;
                pos += 2;
                let offset = b0 | ((b1 & 0xF0) << 4);
                let length = (b1 & 0x0F) + 3;

                for i in 0..length {
                    let value = window[(offset + i) & 0x0FFF];
                    window[window_pos] = value;
                    window_pos = (window_pos + 1) & 0x0FFF;
                    output.push(value);
                }
            }
        }
    }

    output
}

/// Port of `StreamUtils.WriteSectionToStream`: writes `length` bytes from
/// the reader's current position to `output`, invoking `progress` with the
/// amount of bytes written.
pub fn write_section(
    reader: &mut BinaryReader,
    length: u64,
    output: &mut dyn Write,
    mut progress: ProgressCallback<'_>,
) -> Result<u64> {
    let mut written: u64 = 0;
    let buffer = [0u8; BUFFER_SIZE];

    while written < length {
        let want = ((length - written) as usize).min(buffer.len());
        let chunk = reader.read_bytes(want)?;
        if chunk.is_empty() {
            break;
        }
        output.write_all(&chunk)?;
        written += chunk.len() as u64;
        if let Some(cb) = &mut progress {
            cb(written);
        }
    }

    if let Some(cb) = &mut progress {
        cb(written);
    }
    Ok(written)
}


