//! Port of `BSA Browser CLI/Program.cs` — the `bsab` command line tool
//! (list or extract files inside .bsa/.snd/.sav/.dat/.ba2 archives).

mod arguments;
mod filtering;

use arguments::{Arguments, ExtractOptions, ListOptions, ParseError};
use filtering::{
    apply_predicates, FilterPredicateRegex, FilterPredicateSimple,
    FilterPredicateSimpleExclude, FilteringTypes, IFilterPredicate,
};
use sharp_bsa_ba2::{Archive, ArchiveEntry, BinaryReader};
use std::io::IsTerminal;
use std::io::Write;
use std::path::Path;

const ERROR_INVALID_FUNCTION: i32 = 1;
const ERROR_FILE_NOT_FOUND: i32 = 2;
const ERROR_PATH_NOT_FOUND: i32 = 3;
const ERROR_BAD_ARGUMENTS: i32 = 160;

fn main() {
    // Portability fix: the Rust runtime ignores SIGPIPE, so `bsab ... | head`
    // would panic with "failed printing to stdout: Broken pipe" instead of
    // exiting quietly like a normal Unix tool (the C# dies on the IOException
    // — equally noisy). Restore the default disposition.
    #[cfg(unix)]
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }

    let argv: Vec<String> = std::env::args().skip(1).collect();
    std::process::exit(run(&argv));
}

/// Port of `Main` — returns the process exit code (`Environment.ExitCode`
/// assignments preserved; note the C# continues to the extract step even
/// after a failed list run).
fn run(argv: &[String]) -> i32 {
    // Parse arguments. Go to exit if null, errors has occurred and been handled
    let (arguments, parse_exit_code) = parse_arguments(argv);
    let mut exit_code = parse_exit_code;
    let arguments = match arguments {
        Some(a) => a,
        None => return exit_code,
    };

    // Print help screen. Ignore other arguments
    if argv.is_empty() || arguments.help {
        print_help();
        return exit_code;
    }

    if arguments.inputs.is_empty() {
        println!("No input file(s) found");
        return ERROR_FILE_NOT_FOUND;
    }

    // Setup filters
    let mut filters: Vec<Box<dyn IFilterPredicate>> = Vec::new();
    for filter in &arguments.filters {
        match filter.type_ {
            FilteringTypes::Simple => {
                filters.push(Box::new(FilterPredicateSimple::new(&filter.pattern)))
            }
            FilteringTypes::SimpleExclude => filters.push(Box::new(
                FilterPredicateSimpleExclude::new(&filter.pattern),
            )),
            FilteringTypes::Regex => match FilterPredicateRegex::new(&filter.pattern) {
                Ok(p) => filters.push(Box::new(p)),
                Err(_) => {
                    println!("Invalid regex filter string");
                    return ERROR_BAD_ARGUMENTS;
                }
            },
            FilteringTypes::None => {
                panic!("Unknown filter type: {:?}", filter.type_)
            }
        }
    }

    // Default to list if no other options have been given
    if arguments.list || (!arguments.list && !arguments.extract && !arguments.help) {
        if let Err(message) = print_file_list(&arguments, &filters) {
            println!("An error occured opening archive:");
            println!("{}", message);
            exit_code = ERROR_INVALID_FUNCTION;
        }
    }

    if arguments.extract {
        if let Err(message) = extract_files(&arguments, &filters) {
            println!("An error occured opening archive:");
            println!("{}", message);
            exit_code = ERROR_INVALID_FUNCTION;
        }
    }

    exit_code
}

/// Port of `ParseArguments` — returns the parsed arguments or the exit code
/// to use after printing the error.
fn parse_arguments(args: &[String]) -> (Option<Arguments>, i32) {
    match Arguments::parse(args) {
        Ok(a) => (Some(a), 0),
        Err(ParseError::BadArgument(message)) => {
            println!("{}", message);
            (None, ERROR_BAD_ARGUMENTS)
        }
        Err(ParseError::FileNotFound(file)) => {
            println!("Input file not found: {}", file);
            (None, ERROR_FILE_NOT_FOUND)
        }
        Err(ParseError::DirectoryNotFound(message)) => {
            println!("{}", message);
            (None, ERROR_PATH_NOT_FOUND)
        }
    }
}

/// Port of `PrintHelp` — byte-for-byte text.
fn print_help() {
    println!("BSA Browser CLI - {}", env!("CARGO_PKG_VERSION"));
    println!("Extract or list files inside .bsa, .snd, .sav and .ba2 archives.");
    println!();
    println!("bsab [OPTIONS] FILE [FILE...] [DESTINATION]");
    println!();
    println!("  -h, --help             Display this help page");
    println!("  -i                     Ignore errors with opening archives or extracting files");
    println!("  -e:[OPTIONS]           Extract files");
    println!("     options               N   Extract files directly into destination, without directories");
    println!("  -l:[OPTIONS]           List files");
    println!("     options               A   Prepend each line with archive filename");
    println!("                           F   Prepend each line with full archive file path");
    println!("                           N   Display filename only");
    println!("                           S   Display file size (bytes)");
    println!("                           X   Display file size (humanize)");
    println!("  -o, --overwrite        Overwrite existing files");
    println!("  -f FILTER              Simple filtering. Wildcard supported. Case-insensitive");
    println!("  --exclude FILTER       Exclude using simple filtering. Wildcard supported. Case-insensitive");
    println!("  --regex REGEX          Regex filtering. Case-sensitive");
    println!("  --encoding ENCODING    Set encoding to use");
    println!("     encodings             utf7     (Default)");
    println!("                           system   Use system default encoding");
    println!("                           ascii");
    println!("                           unicode");
    println!("                           utf32");
    println!("                           utf8");
    println!("  --noheaders            Extract unsupported textures without DDS header instead of skipping");
    println!("  --mtc                  Match time changed on extracted files with archive");
    println!();
    println!("Multiple filters can be defined and mixed. Filters are matched from first to last.");
    println!();
}

/// Port of `PrintFileList`.
fn print_file_list(
    args: &Arguments,
    filters: &[Box<dyn IFilterPredicate>],
) -> Result<(), String> {
    for archive_path in &args.inputs {
        // If there are multiple archives print archive filename to differentiate
        if args.inputs.len() > 1 {
            println!("{}:", path_file_name(archive_path));
        }

        let archive = match open_archive(archive_path, args) {
            Ok(archive) => Some(archive),
            Err(message) => {
                if !args.ignore_errors {
                    return Err(message);
                }
                println!(
                    "An error occured opening '{}'. Skipping...",
                    path_file_name(archive_path)
                );
                None
            }
        };

        // C# quirk: with IgnoreErrors the null archive NullReferenceExceptions
        // on `archive.Files` right after the skip message; the outer Main
        // catch then prints the NRE message. Preserved.
        let archive = match archive {
            Some(archive) => archive,
            None => {
                return Err(
                    "Object reference not set to an instance of an object.".to_string(),
                )
            }
        };

        let filename = args.list_options.has(ListOptions::FILENAME);
        let filesize = args.list_options.has(ListOptions::FILE_SIZE);
        let filesize_format = args.list_options.has(ListOptions::FILE_SIZE_FORMAT);
        let prefix = format_prefix(&args.list_options, &archive);
        let indent = if prefix.is_empty() && args.inputs.len() > 1 {
            "\t"
        } else {
            ""
        };

        for entry in archive
            .files
            .iter()
            .filter(|x| apply_predicates(filters, &x.full_path))
        {
            let filesize_string = if filesize_format {
                format!(
                    "{:>12}\t",
                    format_bytes(entry.real_size().max(entry.size()) as i64)
                )
            } else if filesize {
                format!("{:>12}\t", format_n0(entry.real_size().max(entry.size())))
            } else {
                String::new()
            };

            let name = if filename {
                entry.file_name()
            } else {
                entry.full_path.clone()
            };

            println!(
                "{}{}{}",
                indent,
                filesize_string,
                path_combine(&prefix, &name)
            );
        }

        println!();
    }

    Ok(())
}

/// Port of `ExtractFiles`.
fn extract_files(
    args: &Arguments,
    filters: &[Box<dyn IFilterPredicate>],
) -> Result<(), String> {
    for archive_path in &args.inputs {
        let archive = match open_archive(archive_path, args) {
            Ok(archive) => Some(archive),
            Err(message) => {
                if !args.ignore_errors {
                    return Err(message);
                }
                println!(
                    "An error occured opening '{}'. Skipping...",
                    path_file_name(archive_path)
                );
                None
            }
        };
        // Same C# null-archive quirk as in PrintFileList.
        let archive = match archive {
            Some(archive) => archive,
            None => {
                return Err(
                    "Object reference not set to an instance of an object.".to_string(),
                )
            }
        };
        let destination = args.destination.clone().unwrap_or_default();

        let mut files: Vec<ArchiveEntry> = archive
            .files
            .iter()
            .filter(|x| apply_predicates(filters, &x.full_path))
            .cloned()
            .collect();

        handle_unsupported_textures(args, &mut files);

        // Some Console properties might not be available in certain
        // situations, e.g. when redirecting stdout. The C# catches the
        // IOException from Console.CursorTop; the port checks for a terminal.
        let interactive = std::io::stdout().is_terminal();

        let mut reader = BinaryReader::new(Path::new(archive_path), args.encoding)
            .map_err(|e| e.to_string())?;

        let total = files.len();
        let mut count = 0usize;
        let mut prev_length = 0usize;
        let mut skipped = 0usize;

        for entry in &mut files {
            count += 1;
            let mut output =
                format!("Extracting: {}/{} - {}", count, total, entry.full_path);
            // PadRight: pad with spaces to the previous length.
            while output.chars().count() < prev_length {
                output.push(' ');
            }

            if interactive {
                print!("\r{}", output);
                let _ = std::io::stdout().flush();
            } else {
                println!("{}", output);
            }
            prev_length = output.chars().count();

            let exists = std::path::Path::new(&destination)
                .join(&entry.full_path)
                .exists();
            if !args.overwrite && exists {
                skipped += 1;
            } else {
                match entry.extract(
                    &mut reader,
                    &destination,
                    args.extract_options.has(ExtractOptions::DIRECTORY),
                ) {
                    Ok(_) => {}
                    Err(_) => {
                        if !args.ignore_errors {
                            // The C# rethrows the original exception; the
                            // outer catch prints its message.
                            return Err(format!(
                                "Extracting '{}' failed.",
                                entry.full_path
                            ));
                        }
                        println!(
                            "An error occured extracting '{}'. Skipping...",
                            entry.full_path
                        );
                    }
                }
            }
        }

        println!();

        if skipped > 0 {
            println!("Skipped {} existing files", skipped);
        }
    }

    Ok(())
}

/// Port of `OpenArchive` — extension dispatch (the port's `Archive::open_with`
/// dispatches on file content; the extension check gates unknown types like
/// the C#).
fn open_archive(file: &str, args: &Arguments) -> Result<Archive, String> {
    let extension = sharp_bsa_ba2::utils::path_utils::extension(file).to_lowercase();

    match extension.as_str() {
        ".bsa" | ".dat" | ".snd" | ".sav" | ".ba2" => {}
        _ => {
            return Err(format!(
                "Unrecognized archive file type ({}).",
                extension
            ))
        }
    }

    let mut archive = Archive::open_with(
        Path::new(file),
        args.encoding,
        false,
        args.match_time_changed,
    )
    .map_err(|e| e.to_string())?;

    // MatchLastWriteTime is passed at open time (the C# sets it right after
    // construction).
    archive
        .files
        .sort_by(|a, b| a.lower_path().cmp(&b.lower_path())); // CompareOrdinal
    Ok(archive)
}

/// Port of `HandleUnsupportedTextures` — with NoHeaders unsupported textures
/// extract without their DDS header, otherwise they are removed (skipped).
fn handle_unsupported_textures(args: &Arguments, files: &mut Vec<ArchiveEntry>) {
    let mut i = files.len();
    while i > 0 {
        i -= 1;
        if files[i].kind_is_ba2_texture() && files[i].is_format_supported() == false {
            if args.no_headers {
                files[i].set_generate_texture_header(false);
            } else {
                files.remove(i); // Remove unsupported textures to skip them
            }
        }
    }
}

/// Port of the CLI's own `FormatBytes` — strict `>` scale checks (1 MiB
/// formats as "1024.00 KB"), "{0:#.00} {1}" and the "0 Bytes" fallthrough
/// (note: exactly 1 byte also prints "0 Bytes").
///
/// `decimal.Divide` is exact decimal arithmetic, and `{0:#.00}` always shows
/// two decimals rounding halves away from zero (30.625 → "30.63") — f64
/// `{:.2}` would round half-to-even and print "30.62". The scaled value
/// `bytes * 100 / max` is exact in f64 because max is a power of two, so the
/// rounding is done on the integer cent value instead.
fn format_bytes(bytes: i64) -> String {
    const SCALE: i64 = 1024;
    let orders = ["GB", "MB", "KB", " B"];
    let mut max: i64 = SCALE.pow(orders.len() as u32 - 1);

    for order in orders {
        if bytes > max {
            return format!("{} {}", format_dot00(bytes, max), order);
        }
        max /= SCALE;
    }

    "0 Bytes".to_string()
}

/// `string.Format("{0:#.00}", decimal.Divide(bytes, max))` — exactly two
/// decimals, halves rounded away from zero.
fn format_dot00(bytes: i64, max: i64) -> String {
    // bytes * 100 / max is exact in f64 (max is a power of two; the product
    // of a u32 size and 100 stays below 2^53).
    let cents = ((bytes as f64) * 100.0 / max as f64 + 0.5).floor() as i64;
    format!("{}.{:02}", cents / 100, (cents % 100) as u32)
}

/// `value.ToString("N0")` — thousands-separated integer format.
fn format_n0(value: u32) -> String {
    let digits = value.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// Port of `FormatPrefix`.
fn format_prefix(options: &ListOptions, archive: &Archive) -> String {
    let mut prefix = String::new();

    if options.has(ListOptions::ARCHIVE) {
        prefix = path_file_name(&archive.info.full_path.to_string_lossy());
    }

    if options.has(ListOptions::FULL_PATH) {
        // Path.GetFullPath resolves relative paths against the current
        // directory (the C# CLI is typically started with a relative path).
        prefix = get_full_path(&archive.info.full_path.to_string_lossy());
    }

    prefix
}

/// Port of `Path.GetFullPath` for the cases the CLI hits: relative paths are
/// resolved against the current directory and "." / "x/.." segments are
/// collapsed lexically.
fn get_full_path(path: &str) -> String {
    let absolute = std::path::Path::new(path).is_absolute();
    let joined = if absolute {
        path.to_string()
    } else {
        match std::env::current_dir() {
            Ok(cwd) => {
                let mut s = cwd.to_string_lossy().into_owned();
                if !s.ends_with('/') {
                    s.push('/');
                }
                s.push_str(path);
                s
            }
            Err(_) => path.to_string(),
        }
    };

    let mut out = String::new();
    for (i, part) in joined.split('/').enumerate() {
        match part {
            "" | "." if i > 0 => {}
            ".." => {
                // Pop the last non-.. component; .. above the root stays.
                let rooted = out.ends_with('/') || out.is_empty();
                match out.trim_end_matches('/').rfind('/') {
                    Some(pos) if !(rooted && pos == 0 && out.len() <= 1) => {
                        out.truncate(pos);
                    }
                    _ if rooted => out.push_str(".."),
                    _ => {}
                }
                if !out.is_empty() && !out.ends_with('/') {
                    out.push('/');
                }
            }
            part => {
                if i > 0 && !out.ends_with('/') {
                    out.push('/');
                }
                out.push_str(part);
            }
        }
    }
    out
}

fn path_file_name(path: &str) -> String {
    sharp_bsa_ba2::utils::path_utils::file_name(path)
}

fn path_combine(a: &str, b: &str) -> String {
    sharp_bsa_ba2::utils::path_utils::path_combine(a, b)
}
