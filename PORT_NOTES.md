# PORT NOTES — BSA Browser, C# → Rust

Status: **feature-complete**. 44 commits across 23 sessions. This document is
the fidelity ledger: what was preserved byte-for-byte, where the C# had
quirks we kept on purpose, and the few places we deliberately diverged (with
the reason for each).

## What was ported

| C# project | Rust crate | Contents |
|---|---|---|
| `Sharp.BSA.BA2` | `crates/sharp-bsa-ba2` | BSA (Morrowind `.bsa`/`.dat`/`.snd`/`.sav`, XNG) and Bethesda BA2 (GNRL/DX10/GNF) readers, DDS texture header writer, LZ4/zlib decompression, Morrowind name tables |
| `BSA Browser` (WinForms) | `crates/bsa-browser` | The full GUI on eframe/egui: tree, file list, preview, compare, extract, dialogs, settings, drag & drop |
| `BSA_Browser_CLI` | `crates/bsa-browser-cli` | The `/l`, `/e`, `/f`, `/regex`, `--exclude`, `/enc`, `/mtc`, `/o`, `/i`, `/noheaders` CLI |

## Verification (all against the real C# binaries)

- **62 workspace tests, 0 failed**; debug and release build with zero warnings.
- **CLI listing parity**: 9,509 lines byte-identical on the 526 MB /
  9,508-entry `StarbornPrime - Main.ba2`; 17/17 matrix cases identical
  (all `/l` option combinations, `/noheaders`, simple/exclude/regex
  filters, multi-filter AND chains, `/enc`).
- **Extraction parity**: full bulk extract of Main.ba2 — 9,508 files,
  `diff -r` clean, `cmp` on every file: 0 byte diffs; `/mtc` timestamps
  identical on all files; `/e:n` flat mode and filtered extracts identical.
- **Preview**: all four DDS layouts in the test archive decode
  (R8 luminance, R8G8B8A8_UNORM_SRGB, BC5_SNORM), verified in the GUI
  under Xvfb and through the CLI extract path.
- **GUI end-to-end** under Xvfb (xdotool + framebuffer analysis): open,
  sort arrows, column widths, window state, multi-select, Edit → Select
  All, context menus, drag-out to clipboard, DEBUG menu.

## Preserved C# quirks (on purpose)

The C# original has a number of behaviors that look like bugs but are part
of how the app actually behaves. All are ported and annotated in code:

- **Inverted sort icon mapping** (`SetSortIcon(col, SortDesc ? Ascending :
  Descending)`): the arrow shows ▲ when `SortDesc` is true. Ported as-is in
  the header cells.
- **Sort toggle**: clicking the active column again flips `SortDesc`
  (`SortDesc = !SortDesc`); a new column sets `SortDesc = true`.
- **`lvFiles_ColumnClick` cast semantics**: `ColumnClickEventArgs` →
  `ArchiveFileSortOrder` by column index; the Folder column has no order.
- **`FileListColumnPath = -1` sentinel** in settings and the
  `ColumnDefinitions[3]/[5]` width mapping.
- **`removeUnloadedMenuItem_Click` loop**: `for (i = len-1; i > 0; i--)`
  over the archives after `Skip(1)` — the FIRST archive node is never
  removed.
- **`closeSelectedArchiveMenuItem` enabled state**: enabled whenever the
  selected node is not the All node — including when nothing is selected
  (`null != All` evaluates true); the handler guards.
- **`ArchiveEntry.Index` quirk**: BSA folder file entries get `Index = j`
  assigned per-folder (reset for every folder), preserved.
- **`ShouldHaveFilesNode` order-dependence**: the `<Files>` marker appears
  only where the C#'s tree walk creates it, including the quirk where a
  directory created while walking a file changes the outcome.
- **`Path.GetDirectoryName("f.dds")` → `""` → `"".Split('\\')`** produces a
  one-element array in .NET — the tree path splitting relies on it.
- **Game-detection regexes** require `(Fallout|F)` immediately followed by
  the version digits (`Fallout 3` matches a folder but `FalloutNV` does
  not parse the same way).
- **`WildcardPattern.Escape` PowerShell escaping** with the
  `` Escape(...).Replace("`*", "*") `` un-escape — the CLI's simple filter
  wraps the pattern in `*...*` exactly like `FilterPredicateSimple`.
- **CLI `/f` parses its value from the NEXT argv** (`args[++i]`), ignoring
  the `:` suffix — `/f:.pex` silently uses the following argument.
- **CLI `FormatBytes`** uses `decimal.Divide` + `{0:#.00}` (always two
  decimals, halves rounded away from zero: `30.625` → `30.63`), with the
  `" B"` order string carrying its own leading space and the strict
  `bytes > max` threshold (a 1-byte file prints `0 Bytes`).
- **CLI `/l:f` prefix** goes through `Path.GetFullPath` (cwd resolution).
- **CLI `IgnoreErrors` NRE quirk**: with a skipped archive the null
  `archive.Files` throws `NullReferenceException` right after the skip
  message; preserved with the same message text.
- **`Program.CreateTempDirectory`**: numbered directories
  `temp/bsa_browser/<i>` from 0, trailing separator handling identical.
- **DEBUG dev tools**: hardcoded `E:\Projects\BSA Browser\Verify\...` paths
  and the `IsSupportedVersion` goto-default counting are kept exactly.
- **Update check**: VERSION file fetch with the `?nocache=` tick-count
  query, `(!) ` marker on the Help caption, Yes/No → Skyrim SE Nexus page.

## Documented deviations (each with the reason in code)

1. **R8 luminance DDS preview** (`preview_decode.rs`): the original's
   DDSViewer throws `NotImplementedException("Unsupported Pfim image
   format: Rgb8")` — verified against Pfim 0.11.3 and the C# app. The port
   decodes 8-bit luminance to grayscale RGBA (same mapping as the DX10 R8
   path). The C# app genuinely cannot show these textures.
2. **Drag-out to the file manager** (`platform.rs`, feature
   `x11-clipboard`, default on): the C# uses `DoDragDrop` (OLE
   FileDropList). XDND replies are `XSendEvent`-ed with an empty event
   mask, delivered only to the client that owns the source window —
   winit's connection — so a second-connection XDND source cannot work
   inside eframe. The port keeps the exact drag semantics (press on a
   selected row + move → extract the selection into a fresh
   `temp/bsa_browser/<i>`) and offers the files through the X clipboard
   file-transfer convention (`text/uri-list`,
   `text/x-special/gnome-copied-files`, plain text), which real file
   managers consume. Windows OLE drag-out remains future work.
3. **Absolute `/`-paths as CLI inputs** (`bsa-browser-cli/arguments.rs`):
   the C# CLI treats every argument starting with `/` as a flag, so on
   Linux it rejects `/tmp/dest` ("Unrecognized argument", exit 160 —
   verified). The port treats an existing filesystem path as an input.
   Pure portability fix; Windows behavior is unchanged.
4. **Compare duplicate paths** (`compare.rs`): the C# `ToDictionary`
   throws on duplicate lower-cased paths; the port keeps the last
   duplicate instead of crashing.
5. **Latin-1 vs codepage decoding** (`binary.rs` `TextEncoding::SingleByte`):
   .NET's codepage 1252 maps some bytes differently; the port's
   single-byte decoding is documented where names use bytes ≥ 0x80.
6. **Multi-threaded extraction readers** (DEBUG benchmark): the C# shares
   one reader per archive per task via `SharedExtractParams`; the port
   gives each thread its own reader. Same observable output.

## Performance

All numbers on the 526 MB / 9,508-entry `StarbornPrime - Main.ba2`:

| Operation | C# | Rust (release) |
|---|---|---|
| Full listing (CLI) | 0.15 s | **0.040 s** |
| Full bulk extract (9,508 files) | 1 m 19 s | **2.1 s** |
| Visible-list recompute (clone + natural sort) | — | ~15 ms per sort/filter change |
| Per-frame list cost | — | 0 (signature-cached + virtualized rows) |

The parser reads through a single `memmap2::Mmap` instead of per-read
syscalls; the GUI recomputes the sorted/filtered list only when its inputs
change and materializes only on-screen rows.

## Build

```
cargo build --workspace --release        # library, GUI (bsa-browser), CLI (bsab)
cargo test --workspace                   # 62 tests
```

C# ground truth lives in `BSA Browser/`, `BSA Browser CLI/` and
`Sharp.BSA.BA2/`. Session history: `HANDOFF.md`.
