//! Extraction and data-stream logic, port of the `WriteDataToStream` /
//! `GetDataStream` / `Extract` methods of `ArchiveEntry` and its subclasses.
//!
//! The C# code mutates `this.BytesWritten` / `this.RealSize` through `this`;
//! here the writers take `&mut self` for the same effect. Streams are
//! `Write + Seek` because the Xbox-tiled texture path rewrites a size field
//! mid-stream (`BinaryWriter.WriteAt`).

use crate::archive_entry::{ArchiveEntry, EntryKind};
use crate::ba2::dds;
use crate::binary::BinaryReader;
use crate::enums::ArchiveTypes;
use crate::error::{ArchiveError, Result};
use crate::utils::compression as compression_utils;
use crate::utils::path_utils;
use crate::utils::stream_utils::write_section_to_stream;
use std::io::{Seek, Write};

/// Object-safe stream used by all writers (`Stream` in the C# signatures).
pub trait WriteSeek: Write + Seek {}
impl<T: Write + Seek> WriteSeek for T {}
pub type DynStream = dyn WriteSeek;

impl ArchiveEntry {
    /// Port of `GetDataStream`: decompresses and returns the bytes.
    pub fn get_data_stream(&self, reader: &mut BinaryReader) -> Result<Vec<u8>> {
        let mut cursor = std::io::Cursor::new(Vec::new());
        let mut entry = self.clone();
        entry.write_data_to_stream(reader, &mut cursor, true)?;
        Ok(cursor.into_inner())
    }

    /// Port of `GetRawDataStream`: raw (possibly compressed) bytes.
    pub fn get_raw_data_stream(&self, reader: &mut BinaryReader) -> Result<Vec<u8>> {
        let mut cursor = std::io::Cursor::new(Vec::new());
        let mut entry = self.clone();
        entry.write_data_to_stream(reader, &mut cursor, false)?;
        Ok(cursor.into_inner())
    }

    /// Port of `WriteDataToStream` (virtual dispatch over the entry kind).
    /// Takes `&mut self` because the writers update `BytesWritten` (and
    /// `RealSize` for XnGine records), as the C# does.
    pub fn write_data_to_stream(
        &mut self,
        reader: &mut BinaryReader,
        stream: &mut DynStream,
        decompress: bool,
    ) -> Result<()> {
        match self.kind {
            EntryKind::Bsa { .. } => self.write_bsa_data(reader, stream, decompress),
            EntryKind::Xng { .. } => self.write_xng_data(reader, stream, decompress),
            EntryKind::Ba2General { .. } => self.write_ba2_general_data(reader, stream, decompress),
            EntryKind::Ba2Texture { .. } => self.write_ba2_texture_data(reader, stream, decompress),
            EntryKind::Ba2Gnf { .. } => self.write_ba2_gnf_data(reader, stream, decompress),
        }
    }

    fn write_bsa_data(
        &mut self,
        reader: &mut BinaryReader,
        stream: &mut DynStream,
        decompress: bool,
    ) -> Result<()> {
        let decompress = decompress && self.compressed;
        reader.set_position(self.offset);
        // Reset at start since value might still be used for a bit after
        self.bytes_written = 0;

        if self.archive.archive_type == ArchiveTypes::BSA_SE {
            // Separate Skyrim Special Edition extraction
            let mut filesz = (self.size & 0x3fff_ffff) as u64;
            if self.archive.contains_file_name_blobs {
                let len = reader.read_u8()? as u64;
                filesz -= len + 1;
                reader.set_position(self.offset + 1 + len);
            }

            let mut filesize = filesz as u32;
            if self.size > 0 && self.compressed {
                filesize = reader.read_u32()?;
                filesz -= 4;
            }

            if !decompress {
                let mut progress = |n: u64| self.bytes_written = n;
                write_section_to_stream(
                    reader,
                    filesz,
                    stream,
                    Some(&mut progress),
                )?;
            } else {
                let mut progress = |n: u64| self.bytes_written = n;
                compression_utils::decompress_lz4(
                    reader,
                    filesz as u32,
                    filesize,
                    stream,
                    Some(&mut progress),
                )?;
            }
        } else {
            // Skip ahead
            if self.archive.contains_file_name_blobs {
                let len = reader.read_u8()?;
                // C# `Position += ReadByte() + 1` resolves against the
                // position BEFORE the byte was read: offset + len + 1.
                reader.set_position(self.offset + len as u64 + 1);
            }

            if !decompress {
                let mut progress = |n: u64| self.bytes_written = n;
                write_section_to_stream(
                    reader,
                    self.size as u64,
                    stream,
                    Some(&mut progress),
                )?;
            } else {
                if self.compressed {
                    reader.read_u32()?; // Skip
                }

                let mut progress = |n: u64| self.bytes_written = n;
                compression_utils::decompress(
                    reader,
                    self.size - 4,
                    stream,
                    Some(&mut progress),
                )?;
            }
        }
        Ok(())
    }

    fn write_xng_data(
        &mut self,
        reader: &mut BinaryReader,
        stream: &mut DynStream,
        decompress: bool,
    ) -> Result<()> {
        reader.set_position(self.offset);
        self.bytes_written = 0;

        if !decompress || !self.compressed {
            let mut progress = |n: u64| self.bytes_written = n;
            write_section_to_stream(
                reader,
                self.size as u64,
                stream,
                Some(&mut progress),
            )?;
            return Ok(());
        }

        if self.size > i32::MAX as u32 {
            return Err(ArchiveError::XnGineTooLarge);
        }

        let data = reader.read_bytes(self.size as usize)?;
        if data.len() as u32 != self.size {
            return Err(ArchiveError::XnGineUnexpectedEof);
        }

        let decompressed = compression_utils::decompress_battlespire_lzss(&data);
        stream.write_all(&decompressed)?;
        self.real_size = decompressed.len() as u32;
        self.bytes_written = decompressed.len() as u64;
        Ok(())
    }

    fn write_ba2_general_data(
        &mut self,
        reader: &mut BinaryReader,
        stream: &mut DynStream,
        decompress: bool,
    ) -> Result<()> {
        let len = if self.compressed { self.size } else { self.real_size };
        reader.set_position(self.offset);
        // Reset at start since value might still be used for a bit after
        self.bytes_written = 0;

        if !decompress || !self.compressed {
            let mut progress = |n: u64| self.bytes_written = n;
            write_section_to_stream(
                reader,
                len as u64,
                stream,
                Some(&mut progress),
            )?;
        } else {
            let mut progress = |n: u64| self.bytes_written = n;
            compression_utils::decompress(
                reader,
                len,
                stream,
                Some(&mut progress),
            )?;
        }
        Ok(())
    }

    fn write_ba2_texture_data(
        &mut self,
        reader: &mut BinaryReader,
        stream: &mut DynStream,
        decompress: bool,
    ) -> Result<()> {
        // Reset at start since value might still be used for a bit after
        self.bytes_written = 0;

        if decompress && self.texture_generate_header() {
            dds::write_texture_header(self, stream)?;
        }

        let chunks = match &self.kind {
            EntryKind::Ba2Texture { chunks, .. } => chunks.clone(),
            _ => return Ok(()),
        };

        for chunk in &chunks {
            let is_compressed = chunk.pack_sz != 0;
            let prev = self.bytes_written;

            reader.set_position(chunk.offset);

            if !decompress || !is_compressed {
                let mut progress = |n: u64| self.bytes_written = prev + n;
                write_section_to_stream(
                    reader,
                    chunk.full_sz as u64,
                    stream,
                    Some(&mut progress),
                )?;
            } else if self.archive.ba2_compression_format == crate::ba2::CompressionFormat::LZ4 {
                let mut progress = |n: u64| self.bytes_written = prev + n;
                compression_utils::decompress_lz4(
                    reader,
                    chunk.pack_sz,
                    chunk.full_sz,
                    stream,
                    Some(&mut progress),
                )?;
            } else {
                let mut progress = |n: u64| self.bytes_written = prev + n;
                compression_utils::decompress(
                    reader,
                    chunk.pack_sz,
                    stream,
                    Some(&mut progress),
                )?;
            }
        }

        // Port of the trailing `bw.WriteAt(dataSizePosition, length - 164)`
        // for Xbox-tiled textures (no-op when there is no Xbox footer).
        dds::finalize_texture_header(self, stream)?;

        Ok(())
    }

    fn write_ba2_gnf_data(
        &mut self,
        reader: &mut BinaryReader,
        stream: &mut DynStream,
        decompress: bool,
    ) -> Result<()> {
        reader.set_position(self.offset);
        // Reset at start since value might still be used for a bit after
        self.bytes_written = 0;

        if !decompress {
            let mut progress = |n: u64| self.bytes_written = n;
            write_section_to_stream(
                reader,
                self.size.max(self.real_size) as u64,
                stream,
                Some(&mut progress),
            )?;
        } else {
            dds::write_gnf_header(self, stream)?;

            compression_utils::decompress(reader, self.size, stream, None).map_err(|e| {
                ArchiveError::ZlibTexture {
                    size: self.size,
                    real_size: self.real_size,
                    source: Some(to_io_error(e)),
                }
            })?;
        }

        self.write_gnf_chunks(reader, stream, decompress)
    }

    fn write_gnf_chunks(
        &mut self,
        reader: &mut BinaryReader,
        stream: &mut DynStream,
        decompress: bool,
    ) -> Result<()> {
        let chunks = match &self.kind {
            EntryKind::Ba2Gnf { chunks, .. } => chunks.clone(),
            _ => return Ok(()),
        };

        for chunk in &chunks {
            reader.set_position(chunk.offset);

            if !decompress {
                let prev = self.bytes_written;
                let mut progress = |n: u64| self.bytes_written = prev + n;
                write_section_to_stream(
                    reader,
                    chunk.pack_sz.max(chunk.full_sz) as u64,
                    stream,
                    Some(&mut progress),
                )?;
            } else {
                let prev = self.bytes_written;
                let mut progress = |n: u64| self.bytes_written = prev + n;
                compression_utils::decompress(
                    reader,
                    chunk.pack_sz,
                    stream,
                    Some(&mut progress),
                )?;
            }
        }
        Ok(())
    }

    // -- Archive-level accessors used by the writers -------------------------

    pub fn texture_generate_header(&self) -> bool {
        match &self.kind {
            EntryKind::Ba2Texture { generate_texture_header, .. } => *generate_texture_header,
            _ => true,
        }
    }

    pub fn set_generate_texture_header(&mut self, value: bool) {
        if let EntryKind::Ba2Texture { generate_texture_header, .. } = &mut self.kind {
            *generate_texture_header = value;
        }
    }

    pub fn texture_header_size(&self) -> u32 {
        match &self.kind {
            EntryKind::Ba2Texture { format, .. } => dds::texture_header_size(*format),
            _ => 0,
        }
    }

    /// Port of `Extract(destination, preserveFolder)` with a default name.
    /// Takes `&mut self` so `BytesWritten` updates land on the caller's copy
    /// (the C# mutates `this.BytesWritten`).
    pub fn extract(
        &mut self,
        reader: &mut BinaryReader,
        destination: &str,
        preserve_folder: bool,
    ) -> Result<std::path::PathBuf> {
        self.extract_as(reader, destination, preserve_folder, &self.file_name())
    }

    /// Port of `Extract(destination, preserveFolder, newName, extractParams)`.
    pub fn extract_as(
        &mut self,
        reader: &mut BinaryReader,
        destination: &str,
        preserve_folder: bool,
        new_name: &str,
    ) -> Result<std::path::PathBuf> {
        let folder = if preserve_folder { self.folder() } else { String::new() };

        let mut path = path_utils::path_combine(&folder, new_name);

        if !destination.is_empty() {
            path = path_utils::path_combine(destination, &path);
        }

        if let Some(dir) = path_utils::directory_name(&path) {
            if !dir.is_empty() && !std::path::Path::new(&dir).exists() {
                std::fs::create_dir_all(&dir)?;
            }
        }

        let file = std::fs::File::create(&path)?;
        let mut writer = std::io::BufWriter::new(file);
        self.write_data_to_stream(reader, &mut writer, true)?;
        writer.flush()?;

        if self.archive.match_last_write_time {
            set_last_write_time(&path, self.archive.last_write_time)?;
        }

        Ok(std::path::PathBuf::from(path))
    }
}

/// Sets the file's modification time (port of `File.SetLastWriteTime`).
pub fn set_last_write_time(path: &str, time: std::time::SystemTime) -> std::io::Result<()> {
    let file = std::fs::OpenOptions::new().write(true).open(path)?;
    file.set_modified(time)
}

fn to_io_error(e: ArchiveError) -> std::io::Error {
    match e {
        ArchiveError::Io(io) => io,
        other => std::io::Error::new(std::io::ErrorKind::Other, other.to_string()),
    }
}
