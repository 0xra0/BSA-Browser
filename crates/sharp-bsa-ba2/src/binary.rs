//! Port of the `BinaryReader` used throughout `Sharp.BSA.BA2`.
//!
//! The C# code constructs `BinaryReader` over `Encoding.UTF7` by default
//! (`new BinaryReader(stream, Encoding.UTF7)`), which affects how filenames
//! and extension fields are decoded. This module reproduces the observable
//! .NET `UTF7Encoding` decoder behavior (direct chars, `+-` → `+`, modified
//! base64 runs, `?` replacement for invalid sequences) so extracted paths
//! match byte-for-byte.

/// Text encoding used for string reads, mirroring the `Encoding` parameter of
/// the C# `Archive` constructors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextEncoding {
    /// Default: `Encoding.UTF7` (see `Archive(string filePath)`).
    Utf7,
    /// Any single-byte / ASCII-superset .NET codepage the GUI may select
    /// (decoded as Latin-1, which round-trips all bytes).
    SingleByte,
    /// `Encoding.UTF8`.
    Utf8,
}

fn is_base64_utf7(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'+' || b == b'/'
}

fn base64_value(b: u8) -> u32 {
    match b {
        b'A'..=b'Z' => (b - b'A') as u32,
        b'a'..=b'z' => (b - b'a') as u32 + 26,
        b'0'..=b'9' => (b - b'0') as u32 + 52,
        b'+' => 62,
        b'/' => 63,
        _ => 0,
    }
}

/// Decode the next `char` from `bytes` starting at `pos`, returning
/// `(ch, bytes_consumed)`. Mirrors .NET's `UTF7Encoding` per-character
/// decoding: direct chars, `+-` → `+`, modified base64 runs terminated by a
/// non-base64 byte, `?` for invalid sequences. Surplus code units of a run
/// (only possible with surrogate pairs, which valid archive names never
/// contain) decode on subsequent calls.
pub fn utf7_decode_char(bytes: &[u8], pos: usize) -> (char, usize) {
    let start = pos;
    let b = bytes[pos];

    // .NET UTF7Encoding.GetChars: every byte < 0x80 except '+' decodes
    // directly as (char)b (this includes NUL, which the archive name-table
    // readers rely on); bytes >= 0x80 hit the decoder fallback ('?').
    if b < 0x80 && b != b'+' {
        return (b as char, 1);
    }

    if b != b'+' {
        // Not direct, not a shift start → invalid byte, .NET emits '?'
        return ('?', 1);
    }

    // '+' at end of input: lone '+' is invalid → '?'
    if pos + 1 >= bytes.len() {
        return ('?', 1);
    }

    // "+-" encodes the literal plus sign.
    if bytes[pos + 1] == b'-' {
        return ('+', 2);
    }

    // Collect base64 run until first non-base64 char ('-' terminates).
    let mut run: Vec<u8> = Vec::new();
    let mut i = pos + 1;
    while i < bytes.len() && is_base64_utf7(bytes[i]) {
        run.push(bytes[i]);
        i += 1;
    }

    // .NET consumes the terminating '-' as part of the sequence.
    let mut consumed = i - start;
    if i < bytes.len() && bytes[i] == b'-' {
        consumed += 1;
    }

    if run.is_empty() {
        // "+X" where X is neither base64 nor '-': invalid → '?'
        return ('?', 2);
    }

    // Decode modified base64 bits into UTF-16 code units.
    let mut bits: u32 = 0;
    let mut nbits: u32 = 0;
    let mut units: Vec<u16> = Vec::new();
    for &c in &run {
        bits = (bits << 6) | base64_value(c);
        nbits += 6;
        if nbits >= 16 {
            nbits -= 16;
            units.push(((bits >> nbits) & 0xFFFF) as u16);
        }
    }

    // Final quantum: 2 chars encode 1 byte (8 bits), 3 chars encode 2 bytes
    // (16 bits); pad the remaining low bits with zeros (RFC 2152).
    if nbits >= 8 {
        units.push(((bits >> (nbits - 8)) & 0xFF) as u16);
    }

    if units.is_empty() {
        // Truncated sequence → '?', whole run consumed.
        return ('?', consumed);
    }

    let u = units[0] as u32;
    let ch = match char::from_u32(u) {
        Some(c) => c,
        // Surrogates can't stand alone; .NET would try to pair them with the
        // next run — archive name tables don't produce these, mirror with '?'
        None => '?',
    };
    (ch, consumed)
}

/// Sequential binary reader over a file, mirroring `System.IO.BinaryReader`
/// (little-endian, position-based seeks, .NET string decoding).
pub struct BinaryReader {
    /// Memory-mapped archive contents (the C# reads from a FileStream; the
    /// port maps the file so 10k-entry name tables parse in milliseconds
    /// instead of doing a seek+read syscall per field).
    map: Option<memmap2::Mmap>,
    len: u64,
    pos: u64,
    encoding: TextEncoding,
}

impl BinaryReader {
    pub fn new(path: &std::path::Path, encoding: TextEncoding) -> std::io::Result<Self> {
        let file = std::fs::File::open(path)?;
        let len = file.metadata()?.len();
        // memmap2 rejects zero-length mappings; fall back to no map (reads
        // then fail with the same UnexpectedEof as reading a 0-byte stream).
        let map = if len > 0 {
            Some(unsafe { memmap2::Mmap::map(&file)? })
        } else {
            None
        };
        Ok(Self {
            map,
            len,
            pos: 0,
            encoding,
        })
    }

    pub fn encoding(&self) -> TextEncoding {
        self.encoding
    }

    /// `BinaryReader.BaseStream.Length`
    pub fn base_stream_len(&self) -> u64 {
        self.len
    }

    /// `BinaryReader.BaseStream.Position`
    pub fn position(&self) -> u64 {
        self.pos
    }

    pub fn set_position(&mut self, pos: u64) {
        self.pos = pos;
    }

    pub fn seek(&mut self, pos: u64) {
        self.pos = pos;
    }

    fn fill(&self, pos: u64, count: usize) -> std::io::Result<Vec<u8>> {
        // C# BinaryReader throws EndOfStreamException past the end.
        let end = pos
            .checked_add(count as u64)
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidData, "OffsetOutOfBounds"))?;
        if end > self.len {
            if pos > self.len {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "OffsetOutOfBounds",
                ));
            }
            let have = (self.len - pos) as usize;
            let map = self.map.as_ref().ok_or_else(|| {
                std::io::Error::new(std::io::ErrorKind::UnexpectedEof,
                    "Attempted to read past the end of the stream.")
            })?;
            let mut buf = vec![0u8; have];
            buf.copy_from_slice(&map[pos as usize..pos as usize + have]);
            return Ok(buf);
        }
        let map = self.map.as_ref().ok_or_else(|| {
            std::io::Error::new(std::io::ErrorKind::UnexpectedEof,
                "Attempted to read past the end of the stream.")
        })?;
        let mut buf = vec![0u8; count];
        buf.copy_from_slice(&map[pos as usize..pos as usize + count]);
        Ok(buf)
    }

    /// Port of `BinaryReader.ReadBytes(count)`.
    pub fn read_bytes(&mut self, count: usize) -> std::io::Result<Vec<u8>> {
        let buf = self.fill(self.pos, count)?;
        self.pos += buf.len() as u64;
        Ok(buf)
    }

    /// Port of `StreamExtensions.ReadBytes` on a bare `Stream`: returns only
    /// what could be read, no exception on short reads.
    pub fn read_bytes_short(&mut self, count: usize) -> std::io::Result<Vec<u8>> {
        self.read_bytes(count)
    }

    pub fn read_u8(&mut self) -> std::io::Result<u8> {
        Ok(self.read_bytes(1)?[0])
    }

    pub fn read_i16(&mut self) -> std::io::Result<i16> {
        let b = self.read_bytes(2)?;
        Ok(i16::from_le_bytes([b[0], b[1]]))
    }

    pub fn read_u16(&mut self) -> std::io::Result<u16> {
        let b = self.read_bytes(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    pub fn read_i32(&mut self) -> std::io::Result<i32> {
        let b = self.read_bytes(4)?;
        Ok(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub fn read_u32(&mut self) -> std::io::Result<u32> {
        let b = self.read_bytes(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub fn read_u64(&mut self) -> std::io::Result<u64> {
        let b = self.read_bytes(8)?;
        Ok(u64::from_le_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    /// Port of `BinaryReader.ReadChar` (one character under the archive
    /// encoding). UTF-7 may consume multiple bytes per char.
    pub fn read_char(&mut self) -> std::io::Result<char> {
        match self.encoding {
            TextEncoding::Utf7 => {
                // Feed a growing window until one char decodes. A UTF-7 shift
                // run is unbounded in theory, but archive names are tiny; 64
                // bytes is far beyond anything real.
                let window = self.fill(self.pos, 64)?;
                let (ch, consumed) = utf7_decode_char(&window, 0);
                self.pos += consumed as u64;
                Ok(ch)
            }
            TextEncoding::SingleByte => {
                let b = self.read_u8()?;
                Ok(b as char)
            }
            TextEncoding::Utf8 => {
                let first = self.read_u8()?;
                if first < 0x80 {
                    return Ok(first as char);
                }
                let len = if first >= 0xF0 {
                    4
                } else if first >= 0xE0 {
                    3
                } else {
                    2
                };
                let mut full = vec![first];
                full.extend_from_slice(&self.read_bytes(len - 1)?);
                let s = String::from_utf8_lossy(&full);
                Ok(s.chars().next().unwrap_or('\u{FFFD}'))
            }
        }
    }

    /// Port of `BinaryReader.ReadChars(count)` + `new string(...)`
    /// (`BinaryStreamExtensions.ReadString`).
    pub fn read_chars(&mut self, char_count: usize) -> std::io::Result<String> {
        let mut s = String::with_capacity(char_count);
        for _ in 0..char_count {
            s.push(self.read_char()?);
        }
        Ok(s)
    }

    /// Port of `BinaryStreamExtensions.ReadStringTo(endChar)`.
    pub fn read_string_to(&mut self, end_char: char) -> std::io::Result<String> {
        let mut sb = String::new();
        loop {
            let c = self.read_char()?;
            if c == end_char {
                break;
            }
            sb.push(c);
        }
        Ok(sb)
    }

    /// Port of `BinaryStreamExtensions.ReadUInt32From(offset)`: read a `u32`
    /// at `offset` and restore the previous position.
    pub fn read_u32_from(&mut self, offset: u64) -> std::io::Result<u32> {
        let position = self.pos;
        self.pos = offset;
        let value = self.read_u32();
        self.pos = position;
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf7_ascii_passthrough() {
        let bytes = &b"texture.dds"[..];
        let mut pos = 0;
        let mut out = String::new();
        while pos < bytes.len() {
            let (c, n) = utf7_decode_char(bytes, pos);
            out.push(c);
            pos += n;
        }
        assert_eq!(out, "texture.dds");
    }

    #[test]
    fn utf7_plus_then_base64_char_is_incomplete() {
        // '+' followed by a single base64 char yields fewer than 16 bits → '?'
        let bytes = b"a+b";
        assert_eq!(utf7_decode_char(bytes, 0).0, 'a');
        assert_eq!(utf7_decode_char(bytes, 1).0, '?');
    }

    #[test]
    fn utf7_plus_minus() {
        assert_eq!(utf7_decode_char(b"+-", 0).0, '+');
        assert_eq!(utf7_decode_char(b"a+-b", 1).0, '+');
    }

    #[test]
    fn utf7_encoded_sequence() {
        // 'A' (0x41) encoded as UTF-7 shift: "+AEE-" decodes 'A'
        let (c, n) = utf7_decode_char(b"+AEE-a", 0);
        assert_eq!(c, 'A');
        assert_eq!(n, 5);
        // '<' (0x3C): "+ADw-" — the canonical RFC 2152 example
        let (c, _) = utf7_decode_char(b"+ADw-", 0);
        assert_eq!(c, '<');
        // 'a' (0x61): "+AGE-"
        let (c, _) = utf7_decode_char(b"+AGE-", 0);
        assert_eq!(c, 'a');
    }

    #[test]
    fn utf7_invalid_lone_plus() {
        assert_eq!(utf7_decode_char(b"+", 0).0, '?');
        assert_eq!(utf7_decode_char(b"+z", 0).0, '?'); // invalid: '+' then non-base64, non '-'
    }
}
