//! Port of `Sharp.BSA.BA2/Utils/StreamUtils.cs` (stream copy with progress).

/// Progress callback: invoked at interval with the amount of bytes written.
/// `None` mirrors `progressReport: null`.
pub type ProgressCallback<'a> = Option<&'a mut dyn FnMut(u64)>;

/// Writes `length` bytes from `input`'s current position to `output` with
/// progress reports (the reader variant used by entries; the C# signature
/// takes a `Stream` — here `BinaryReader` stands in for it).
pub fn write_section_to_stream(
    reader: &mut crate::binary::BinaryReader,
    length: u64,
    output: &mut dyn std::io::Write,
    progress: ProgressCallback<'_>,
) -> crate::error::Result<u64> {
    super::compression::write_section(reader, length, output, progress)
}
