# BSA Browser → Rust port — HANDOFF (session 1)

## What exists
`rust/` Cargo workspace, committed to git:
- `crates/sharp-bsa-ba2` — byte-for-byte port of the C# `Sharp.BSA.BA2` library.
  All formats: BSA (Oblivion 0x67 / F3 0x68 / SSE 0x69), Morrowind BSA (+mw_hash_table.bin
  embedded, `utils/morrowind_name_table.rs`), XnGine BSA/SND/SAV, BA2 GNRL/DX10/GNMF,
  Fallout 2 DAT. 13 tests pass (`cargo test -p sharp-bsa-ba2`).
- `crates/bsa-browser` — eframe/egui **wgpu** renderer GUI shell: menu bar, toolbar,
  folder tree, file-list table, search filter, status bar. Builds clean
  (`cargo build -p bsa-browser`); not yet run under a display in this env.

## Key fidelity decisions (do not regress)
- `binary.rs` reproduces .NET `UTF7Encoding` decode: bytes <0x80 except '+' are direct
  (NUL passes through — name tables need it), base64 alphabet uses '+'/'/' as 62/63,
  terminating '-' is consumed, `?` fallback for invalid. Source-verified against
  referencesource.microsoft.com utf7encoding.cs.
- `bsa/mod.rs` folder loop preserves the C# quirk `this.Files[j].Index = j;`
  (indices of earlier folders get overwritten; later folders keep -1). Test:
  `folder_index_quirk_is_preserved`.
- `archive_entry.rs::format_bytes` keeps C# strict `>`: exactly 1 MiB → "1024 KB".
- Name-blob skip is `offset + len + 1` (C# `Position += ReadByte() + 1` resolves from
  the pre-read position) — this bit us once, tests now cover it.
- Xbox tile-mode textures: `dds::finalize_texture_header` rewrites `len-164` at
  `dataSizePosition`; DDS reserved fields write 0 (they were uninitialized in C#).
- Entry model: `ArchiveEntry` + `EntryKind` enum + `Arc<ArchiveInfo>` (shared archive
  flags). Writers take `&mut self` (BytesWritten/RealSize mutation) and
  `&mut (dyn Write + Seek)` streams (`archive_extract::DynStream`).

## Architecture map (C# → Rust)
- Archive.cs → archive.rs (+ ArchivePayload::Bsa/Ba2 state enums in bsa/mod.rs, ba2/state.rs)
- ArchiveEntry.cs + subclasses → archive_entry.rs (fields/tooltip/sizes) +
  archive_extract.rs (WriteDataToStream/Extract)
- BinaryReader/UTF7 → binary.rs; Inflater/SharpZipLib → flate2 ZlibDecoder;
  K4os LZ4 → lz4_flex; battlespire LZSS → utils/compression.rs
- mw_hash_table.bin embedded via include_bytes! (also loadable from disk)

## Session 2 progress (commit b57c519)
- extract.rs: ExtractOperation port (worker thread, mpsc ExtractEvent channel,
  cancel via AtomicBool, speed monitor 5-sample average, dedup "name (n).ext",
  _report.txt on failures, simulate mode). End-to-end tests pass.
- common.rs: OpenArchive dispatch + UnsupportedVersion confirm result,
  FormatTimeRemaining, ReplaceGNFExtensions, CreateTempDirectory.
- settings.rs: full Settings port — same keys/defaults/JSON path as C#
  (%APPDATA%\BSA Browser or ~/.config/BSA Browser), QuickExtractPath,
  WindowStates, Icons. Loads/saves in the GUI.
- search.rs (WildcardPattern), sorting.rs (NaturalStringComparer,
  SortingConfig, ArchiveFileSorter). File list sorted via the sorter.
- main.rs: Open Archive goes through Common::OpenArchive (incl. the
  "unknown version, open anyway?" confirm dialog), Extract All/Selected run
  ExtractOperation with a progress strip + Cancel button, regex/wildcard
  search toggle persisted.
- bsa-browser is now lib + bin (tests import bsa_browser::*).

## Session 3 progress (compare tool)
- compare.rs: full CompareForm engine port — background compare with the same
  classification (Removed=1/Added=2/Changed=3/Identical=4), CompareStreams
  (10240 buffer, exact reduce logic), filter (subfolder prefix, type
  checkboxes, regex | escaped wildcard with `*` unescape), same-archive mode,
  FormatType strings. 4 tests.
- main.rs: Compare view — A/B dropdowns, red/green mismatch info, counters,
  filter row, directory list panel, colored rows (green/red/blue/gray),
  Extract Left/Right (+selected) reusing ExtractOperation. Archive derives
  Clone; the view is `take()`n during draw to satisfy egui borrows.
- Note: the C# ToDictionary crashes on duplicate lower-cased paths; port keeps
  last-wins (documented in compare.rs).
- Note: compare renders as an in-app view (Back button), not a separate OS
  window; egui viewports can be added later if wanted.

## Session 4 progress (preview panes)
- preview_decode.rs: full DDS decode (legacy FourCC + DXT10 paths; BC1-BC7 via
  texture2ddecoder 0.1 — note its API fills `&mut [u32]` with LE [B,G,R,A];
  uncompressed RGBA8/BGRA8/R8/B5G6R5/RGB24/RGBA16F/RGBA16/RGBA32F), plus
  PNG/BMP/JPG via `image`. Downscale = `image::imageops::resize` Triangle.
- preview.rs: egui floating windows (C# used OS windows — documented
  deviation); checkerboard bg, Zoom/CenterImage, title format with
  "Scaled WxH"; text viewer: find next/prev with yellow background markers,
  EOD flash, File→Extract via rfd save dialog, JSON/XML token coloring.
- common.rs: PreviewTexture dispatch (PreviewAction enum).
- main.rs: double-click on a file row opens the preview.
- Gotcha: DDS header offsets — pf.dwFlags at file offset 80 (header offset 76).

## Session 5 progress (dialogs)
- dialogs.rs: full modal set — Options (general/extraction/preview + Quick
  Extract list editing via the QuickExtract sub-dialog, encoding combo with
  .NET labels, per-tab reset-to-default, file association checkboxes),
  QuickExtractDialog ("Please fill all fields."), UnsupportedTextures
  (Skip/ExtractWithoutHeader/Cancel + show-list), AboutBox, MessageDialog,
  ConfirmDialog (generic take_confirm_answer flow), ExtractArchivesDialog.
- FileAssociation: xdg-mime + .desktop registration on Linux (Windows
  registry path reports disabled — noted deviation).
- main.rs: Tools>Options, Help>About wired; extract path stashes the batch
  while the textures dialog is up and resumes with Skip/ExtractWithoutHeader;
  file-row context menu with Extract Selected / Copy Path / Copy Folder Path
  / Open Containing Folder / Quick Extract menu (with the create-missing-dir
  confirm).
- egui borrow pattern used throughout: modals are `take()`n before drawing and
  put back, draw helpers return outcome values.

## Session 6 progress (platform shell)
- platform.rs: single-instance via Unix domain socket (args forwarded to the
  first instance over the socket; replaces the mutex + IPC temp file),
  command-line archive opening, "/s" settings reset notice, drag & drop
  (overlay + File_DragDrop validation incl. temp-path skip and the
  unsupported-extensions message), Recent Files MRU menu with Clear list,
  --associate/--associate-disable args.
- 4 platform tests. Windows named-mutex path documented as pending
  (SingleInstanceResult::Unavailable → acts as first instance).

## Session 7 progress (tree model + file types + filters)
- archive_nodes.rs: ArchiveNodeTree/ArchiveNode (folder tree model),
  FileListEntry wrapper, FileTypeIcon (26-extension color map with
  luminance fg choice — NOTE: (74,144,217) → lum 131.4 > 128 → BLACK text),
  NaturalFileInfoNameComparer, TreeNodeSorter, build_folder_tree/flatten.
- filter.rs: the CLI filter predicate system (FilteringTypes, Filter,
  IFilterPredicate, Regex/Simple/SimpleExclude predicates,
  build_predicates/apply_predicates).
- main.rs: file list Type column renders real FileTypeIcon colored badges.
- 8 new tests; workspace at 43 tests, zero warnings.

## Session 8 progress (sort UI + window state + column widths)
- File-list headers clickable (lvFiles_ColumnClick port): same column
  toggles direction, new column starts descending, saved to Settings each
  change. Mapping: Name→FilePath, Size→FileSize, Type→Extra; Folder column
  display-only (not in the C# table).
- Sort icon quirk preserved: C# SetSortIcon(col, SortDesc ? Ascending :
  Descending) — ▲ shown when SortDesc=true.
- Window state: restore in main() from window_states["BSABrowser"]
  (size>0, position always, maximized only); on_exit saves bounds only for
  Normal windows (WindowStates.Save port).
- Column widths: first-run seeds from file_list_column_size/archive with
  50/60 floors; eframe "persistence" + egui_extras "serde" features now
  enabled and the table has id_salt("file_list") so TableState (private
  type) persists widths via egui storage. Deviation: C# writes widths back
  into Settings; we rely on egui storage instead (fields still seed run 1).

## Session 9 progress (File > Extract Archives flow)
- dialogs.rs: ExtractArchivesDialog now reports its DialogResult —
  draw_extract_archives returns Option<ExtractArchivesResult>
  (Ok(selected indices) on OK, Cancelled on Cancel/X); Dialogs gained
  extract_archives_result consumed by the app (applied_options pattern).
- main.rs: File menu "Extract Archives..." in the C# order (after Close
  Archive, before Recent Files), enabled while an archive is loaded; OK →
  flatten selected archives' files → begin_extract_files(files, true).
- Compare list sort parity verified (CompareType ordinal + natural
  compare) — HANDOFF step 2 resolved, no interactive sorter in the C#.
- 44 tests, zero warnings. Single-archive note: the port holds one archive
  (C# tree holds many), so the dialog lists one entry — enablement and
  flow match the C# for n=1.

## Session 10 progress (CompareEntryWindow)
- compare_entry.rs: CompareProperty (4 ctor overloads; True/False strings),
  CompareProperties (File Size uses the RAW Size field — "0 bytes" for
  uncompressed GNRL, verified in BA2FileEntry.cs; texture props incl. the
  preserved "DXIGI_FORMAT" typo; GNF props), Diff (40960 chunks; identity
  via path+Arc::ptr_eq on archive; compare-data-longer-than-source → Err →
  "Error" row, matching the C# IndexOutOfRange fault), DoCompare (batches
  of 5 threads, 100 ms gaps, Done event; source read failure → no events,
  rows stay "-"), full DXGI_FORMAT_FULL table (116-129 undefined → None).
- main.rs: context menu Compare.../"Compare to X"/Cancel; egui floating
  window (File|Status list colored Same green/Diff red/Error LightGray;
  Property|Value|Value grouped, White/Gainsboro stripes); window close
  clears the source (C# Disposed → compareCancel).
- Gotchas hit: test fixtures must use the exact BA2 layouts from
  port_tests.rs (GNRL: size field 0 = uncompressed; DX10 chunk = offset u64,
  packSz u32, fullSz u32, startMip u16, endMip u16, align u32 = 24 bytes).
- 4 new tests; 48 total, zero warnings.

## Session 11 progress (multi-archive browser tree)
- main.rs reworked: archives: Vec<Archive> + tree_roots (roots[0]="All") +
  selected_node (All/Root/Directory/FilesNode) + node_files
  (SelectedNodeFiles). Selection semantics ported exactly — incl. the
  <Files> node listing NOTHING (its C# GetTreePath is "dir\\<Files>" which
  never equals a GetDirectoryName) and empty-named dir nodes for
  archive-root files. visible_files = DoSearch port (sort THEN filter).
- archive_nodes.rs: add_archive_to_tree (lookup + ShouldHaveFilesNode
  order-dependent quirk), detect_game (name-prefix gate + regex quirks:
  "Fallout - New Vegas" does NOT match its own NV regex; "fallout3.bsa"
  lacks the "fallout -" prefix), sub_tree_path.
- Tree panel: expand toggles, <Files> prepending, tooltips, search
  highlighting (GrayText+strikeout for non-matches; _pathsWithResults keys
  use archive FILE STEM, mismatching DetectGame-suffixed node names — C#
  bug preserved).
- Close Selected/All Archives (C# enablement quirk kept), remembered
  archives (unloaded nodes at startup, saved on exit), Extract Archives
  dialog over all loaded roots, toolbar Extract Files/Folders on
  VisibleFiles (useFolderPath false/true).
- 5 new tests; 53 total, zero warnings.

## Session 12 progress (the CLI tool)
- New crate crates/bsa-browser-cli (binary "bsab"): filtering.rs (the CLI's
  OWN WildcardPattern + predicates, incl. the String.Replace backtick
  quirk), arguments.rs (flag parsing, sub-options, exit codes; --enc takes
  a separate arg), main.rs (help text byte-for-byte, list/extract modes,
  the skip-then-null-archive NRE quirk, FormatBytes/N0, HandleUnsupported-
  Textures, ordinal sort, TTY \r progress). End-to-end smoke tested.
- Quirks preserved: Unix absolute paths hit the flag branch (C#-on-Linux
  behavior); --enc=UTF7 does NOT work (C# reads args[++i]); <Files>/NRE/
  FormatBytes strictness as before.
- Deviation: --encoding system/ascii/unicode/utf32 all map to the port's
  SingleByte decoding (Latin-1 round-trip).
- Workspace: 60 tests, zero warnings.

## Session 13 progress (GUI smoke run — verified rendering)
- cargo-built binary runs under Xvfb :99 with wgpu: window "BSA Browser"
  maps, egui DarkMode background renders (RGB(27,27,27) exact), menu bar
  (File/Tools/Help), toolbar with disabled Extract buttons, centered
  empty-state message, and status bar all present in a pixel-level ASCII
  map of the frame. Zero stderr across multiple 6-12 s runs, no crashes.
- ENVIRONMENT GOTCHA (not an app bug): eframe is built with BOTH wayland
  and x11; winit prefers Wayland when WAYLAND_DISPLAY is set, so under
  Xvfb the window maps onto the host Wayland session and the Xvfb screen
  stays black. Run with:
    env -u WAYLAND_DISPLAY -u WAYLAND_SOCKET DISPLAY=:99 cargo run -p bsa-browser
  (window-state restore from settings.json even applied a saved 461x241
  geometry — the session-8 persistence works end to end).

## Session 14 progress (real-data validation — StarbornPrime .ba2)
- Tested against real Fallout 76-era BA2s: Main.ba2 (v2 GNRL, 9508 files,
  526 MB) and Textures.ba2 (v3 DX10 + LZ4, 4 face textures). Both open and
  list correctly; entry stride 36 bytes (v2/v3 header unknowns), names from
  the name table, byte-identical extraction.
- THREE fixes found by real data: (1) CLI absolute-path args hit the C#'s
  '/'-flag branch on Linux — the port now treats existing files as inputs;
  (2) CLI listing used raw Size/RealSize fields (0 for textures) instead of
  the real_size()/size() overrides — C# Math.Max(RealSize, Size) semantics;
  (3) SIGPIPE restored so `bsab | head` exits 141 instead of a Rust panic.
- New test: DX10 v3 + real LZ4 chunk + unsupported format (200) →
  --noheaders writes raw decompressed data without a DDS header. Gotcha:
  a "compressed" chunk (packSz != 0) must contain real LZ4/zlib data or
  decompression fails (the C# fails identically on such fixtures).
- GROUND TRUTH: built the C# CLI (dotnet, DOTNET_ROLL_FORWARD=LatestMajor
  for net8-on-net10). Diffed: full 9509-line Main listing IDENTICAL,
  Textures listings IDENTICAL (-l:sx too), filter chains IDENTICAL,
  error messages + exit codes IDENTICAL, extraction trees IDENTICAL
  (diff -r, 105 files). C# cannot take absolute paths on Linux at all
  (inputs AND destination hit the flag branch) — use relative paths.
- GUI: opens the real 526 MB archive via command line under Xvfb, renders
  the populated file list, DDS preview decodes (badge color 0x4A90D9 and
  checkerboard/decoded-texture grays visible in the framebuffer).
- C#-on-Linux quirk (not ported): redirected extraction stdout is one
  giant line (Console.CursorTop returns 0 instead of throwing); the port
  prints one line per file = C#-on-Windows behavior.

## Session 15 progress (preview fix: R8_UNORM luminance DDS)
- Real-data bug: StarbornPrime Textures.ba2's two R8_UNORM textures
  (000010C9_ao/rough.dds) failed to open in the preview ("unknown DDS
  layout") — the ported writer emits them as legacy DDPF_LUMINANCE 8-bit
  (no DXT10 header, per the C# GetHeaderSize), and the decoder had no
  luminance path.
- Fidelity check: Pfim 0.11.3 DOES decode them (scratch dotnet app:
  format=Rgb8), but the C# DDSViewer only handles Rgb24/Rgba32 and throws
  NotImplementedException for Rgb8 — the original app fails too. Fixed as
  a documented improvement: 8-bit luminance expands to grayscale RGBA
  (same mapping as the DX10 R8 path), name "Rgb8".
- Also: dxgi 29 got a proper constant + "R8G8B8A8_UNORM_SRGB" name
  (decoded fine before, displayed "UNKNOWN").
- Verified end to end: all 4 real DDS decode; GUI double-click on the
  failing ao.dds renders the AO map (Xvfb framebuffer check). Synthetic
  luminance-header test added. 62 tests, zero warnings.

## Next steps (in order)
1. DONE — multi-archive browser tree ported (session 11).
2. DONE — CompareEntryWindow ported (session 10).
3. Remaining WinForms-only items (SafeNativeMethods, VisualStyleExtensions,
   ListViewExtensions, Reorderable* controls) are UI-specific and do not
   need ports — the egui table handles those behaviors natively.
4. The portable surface is complete: library, GUI, CLI. Remaining polish:
   GUI smoke run under a real display; optional Windows-only paths
   (named-mutex single instance, registry file association).

## Build/run
- `cargo test -p sharp-bsa-ba2` (from rust/)
- `cargo run -p bsa-browser` (needs a display; wgpu feature enabled in eframe)
