# BSA Browser (Rust port)

A cross-platform Bethesda archive browser and extractor — a byte-for-byte
Rust port of [AlexxEG's BSA Browser](https://github.com/AlexxEG/BSA_Browser)
(C#/WinForms) and its `SharpBSABA2` library.

Opens, lists, previews and extracts **Morrowind `.bsa` / `.dat` / `.snd` /
`.sav`** and **Bethesda `.ba2`** (GNRL, DX10 textures, GNF) archives.

## Contents

- [`sharp-bsa-ba2`](crates/sharp-bsa-ba2) — the archive library (mmap-backed
  BSA/BA2/DAT/XNG reader, LZ4/zlib decompression, DDS texture header writer)
- [`bsa-browser`](crates/bsa-browser) — the GUI (eframe/egui + wgpu)
- [`bsa-browser-cli`](crates/bsa-browser-cli) — the `bsab` command line

## Building

```sh
cargo build --workspace --release
# binaries: target/release/bsa-browser (GUI), target/release/bsab (CLI)
```

Linux, Windows and macOS build from the same workspace. Linux needs the
usual GTK dev packages only for the file-dialog dependency; the app itself
renders through wgpu.

## GUI

- Open multiple archives, folder tree with search highlighting
- Sortable, multi-select file list (click / ctrl-click / shift-click)
- Texture preview for every DDS layout the game ships (BC1–BC7, R8
  luminance, RGBA, GNF), text preview for scripts/configs
- Extract selected / visible / whole archives, Quick Extract paths,
  compare archives, drag-out to the file manager, Recent Files, window and
  column persistence, update check

## CLI

```
bsab [OPTIONS] FILE [FILE...] [DESTINATION]

  /l:[AFNSX]        list files (A archive name, F full path, N filename,
                    S size bytes, X human-readable size)
  /e:[N]            extract files (N = flat, without directories)
  /f FILTER         simple wildcard filter (case-insensitive)
  --exclude FILTER  exclude with simple filtering
  --regex REGEX     case-sensitive regex filter
  /enc ENCODING     utf7 (default) | system | ascii | unicode | utf32 | utf8
  /o                overwrite existing files
  /mtc              match extracted file times with the archive
  /i                ignore opening/extracting errors
  /noheaders        extract unsupported textures without the DDS header

Examples:
  bsab /l:sfx MyMod.ba2
  bsab /e /f "*.dds" MyMod.ba2 out/
  bsab /l /regex "QF_.*\.pex$" Scripts.bsa
```

## Fidelity

The port targets byte-for-byte behavioral parity with the C# original —
including its quirks (19 of them are documented and preserved, from the
inverted sort-icon mapping to the CLI's `decimal` rounding). The full
ledger, plus the few deliberate deviations with their rationale, is in
[PORT_NOTES.md](PORT_NOTES.md). Verified against the real C# binaries:

- CLI listing: **17/17 matrix cases byte-identical**
- Bulk extract: **9,508 files, 0 byte diffs** (including `/mtc` timestamps)
- Tests: **62 passing**

## Performance

| Operation (526 MB, 9,508 entries) | C# | Rust |
|---|---|---|
| Full listing | 0.15 s | **0.040 s** |
| Full bulk extract | 1 m 19 s | **2.1 s** |

## Credits

Original BSA Browser by [AlexxEG](https://github.com/AlexxEG/BSA_Browser).
This repository contains only the Rust port.
