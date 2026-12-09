//! Port of `BSA Browser CLI/Arguments.cs` — flag parsing with sub-options,
//! last-arg-is-destination when extracting, and the C# exception types mapped
//! to a `ParseError` carrying the same messages.

use crate::filtering::{Filter, FilteringTypes};
use sharp_bsa_ba2::TextEncoding;
use std::path::Path;

/// Port of `ExtractOptions`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExtractOptions(pub u8);

impl ExtractOptions {
    /// Unused by the CLI binary; kept for the full C# flag surface.
    #[allow(dead_code)]
    pub const NONE: Self = Self(0);
    /// Extract into destination with directory.
    pub const DIRECTORY: Self = Self(1);
    /// Extract into destination without directory.
    pub const NO_DIRECTORY: Self = Self(2);

    pub fn has(&self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}

/// Port of `ListOptions`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListOptions(pub u8);

impl ListOptions {
    pub const NONE: Self = Self(0);
    pub const ARCHIVE: Self = Self(1);
    pub const FULL_PATH: Self = Self(2);
    pub const FILENAME: Self = Self(4);
    pub const FILE_SIZE: Self = Self(8);
    pub const FILE_SIZE_FORMAT: Self = Self(16);

    pub fn has(&self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}

/// Port of the `ArgumentException` / `FileNotFoundException` /
/// `DirectoryNotFoundException` catches in `ParseArguments`. `FileNotFound`
/// carries `ex.FileName` (the caller composes the console message).
#[derive(Debug, Clone)]
pub enum ParseError {
    BadArgument(String),
    FileNotFound(String),
    DirectoryNotFound(String),
}

/// Port of the `Arguments` class.
#[derive(Debug, Clone)]
pub struct Arguments {
    pub extract: bool,
    pub help: bool,
    pub list: bool,
    pub overwrite: bool,
    pub ignore_errors: bool,
    pub match_time_changed: bool,
    pub no_headers: bool,

    pub extract_options: ExtractOptions,
    pub list_options: ListOptions,

    pub destination: Option<String>,

    pub encoding: TextEncoding,

    pub inputs: Vec<String>,
    pub filters: Vec<Filter>,
}

impl Arguments {
    /// Port of the `Arguments(string[] args)` constructor.
    pub fn parse(args: &[String]) -> Result<Self, ParseError> {
        let mut input = Vec::new();
        let mut filters = Vec::new();

        let mut this = Self {
            extract: false,
            help: false,
            list: false,
            overwrite: false,
            ignore_errors: false,
            match_time_changed: false,
            no_headers: false,
            extract_options: ExtractOptions::DIRECTORY,
            list_options: ListOptions::NONE,
            destination: None,
            encoding: TextEncoding::Utf7,
            inputs: Vec::new(),
            filters: Vec::new(),
        };

        let mut i = 0usize;
        while i < args.len() {
            let arg = &args[i];

            // Portability fix (documented deviation): on Linux an absolute
            // path starts with '/' and would be mistaken for a flag (the C#
            // CLI only ever ran on Windows, where no path does). An existing
            // filesystem path is always treated as an input.
            let is_flag = (arg.starts_with('-')
                || (arg.starts_with('/') && !Path::new(arg).exists()))
                && !Path::new(arg).is_file();
            if is_flag {
                let lowered = arg.to_lowercase();
                let key = lowered.split([':', '=']).next().unwrap();
                match key {
                    "/?" | "-h" | "--help" => this.help = true,
                    "/e" | "-e" => {
                        this.extract = true;
                        this.extract_options = parse_extract_options(arg)?;
                    }
                    "/f" | "-f" => {
                        i += 1;
                        let pattern = args.get(i).cloned().ok_or_else(|| {
                            // C# args[++i] throws
                            // IndexOutOfRangeException (unhandled); the port
                            // surfaces it as a bad argument.
                            ParseError::BadArgument(
                                "Index was outside the bounds of the array.".to_string(),
                            )
                        })?;
                        filters.push(Filter::new(FilteringTypes::Simple, pattern));
                    }
                    "/i" | "-i" => this.ignore_errors = true,
                    "/l" | "-l" => {
                        this.list = true;
                        this.list_options = parse_list_options(arg)?;
                    }
                    "/regex" | "--regex" => {
                        i += 1;
                        let pattern = args.get(i).cloned().ok_or_else(|| {
                            ParseError::BadArgument(
                                "Index was outside the bounds of the array.".to_string(),
                            )
                        })?;
                        filters.push(Filter::new(FilteringTypes::Regex, pattern));
                    }
                    "/enc" | "--enc" | "/encoding" | "--encoding" => {
                        i += 1;
                        let encoding = args.get(i).cloned().ok_or_else(|| {
                            ParseError::BadArgument(
                                "Index was outside the bounds of the array.".to_string(),
                            )
                        })?;
                        this.encoding = parse_encoding(&encoding)?;
                    }
                    "--exclude" | "/exclude" => {
                        i += 1;
                        let pattern = args.get(i).cloned().ok_or_else(|| {
                            ParseError::BadArgument(
                                "Index was outside the bounds of the array.".to_string(),
                            )
                        })?;
                        filters.push(Filter::new(FilteringTypes::SimpleExclude, pattern));
                    }
                    "/mtc" | "--mtc" => this.match_time_changed = true,
                    "/noheaders" | "--noheaders" => this.no_headers = true,
                    "/o" | "-o" | "/overwrite" | "--overwrite" => this.overwrite = true,
                    _ => {
                        return Err(ParseError::BadArgument(format!(
                            "Unrecognized argument: {}",
                            arg
                        )));
                    }
                }
                i += 1;
                continue;
            }

            if i == args.len() - 1 && this.extract {
                // Last item is destination when extracting
                if Path::new(arg).is_dir() {
                    this.destination = Some(arg.clone());
                } else {
                    return Err(ParseError::DirectoryNotFound(
                        "Destination directory not found.".to_string(),
                    ));
                }
            } else if Path::new(arg).is_file() {
                input.push(arg.clone());
            } else {
                return Err(ParseError::FileNotFound(arg.clone()));
            }

            i += 1;
        }

        this.inputs = input;
        this.filters = filters;
        Ok(this)
    }
}

/// Port of `ParseExtractOptions` — allowed sub option: N (no directory).
fn parse_extract_options(arg: &str) -> Result<ExtractOptions, ParseError> {
    const ALLOWED_OPTIONS: &str = "n";

    // Check if there is any sub options
    if !arg.contains(':') && !arg.contains('=') {
        return Ok(ExtractOptions::DIRECTORY);
    }

    // Get chars after : or =
    let options: Vec<char> = arg
        .split([':', '='])
        .next_back()
        .unwrap()
        .to_lowercase()
        .chars()
        .collect();

    // Check that all sub options are valid
    if options
        .iter()
        .any(|x| !ALLOWED_OPTIONS.contains(*x))
    {
        return Err(ParseError::BadArgument(format!(
            "Unknown -e sub options: {}\nSee --help page for valid options.",
            options.iter().collect::<String>()
        )));
    }

    let mut value = ExtractOptions::DIRECTORY;
    if options.contains(&'n') {
        value = ExtractOptions::NO_DIRECTORY;
    }

    Ok(value)
}

/// Port of `ParseListOptions` — allowed sub options: A F N S X.
fn parse_list_options(arg: &str) -> Result<ListOptions, ParseError> {
    const ALLOWED_OPTIONS: &str = "afnsx";

    // Check if there is any sub options
    if !arg.contains(':') && !arg.contains('=') {
        return Ok(ListOptions::NONE);
    }

    // Get chars after : or =
    let options: Vec<char> = arg
        .split([':', '='])
        .next_back()
        .unwrap()
        .to_lowercase()
        .chars()
        .collect();

    // Check that all sub options are valid
    if options
        .iter()
        .any(|x| !ALLOWED_OPTIONS.contains(*x))
    {
        return Err(ParseError::BadArgument(format!(
            "Unknown -l sub options: {}\nSee --help page for valid options.",
            options.iter().collect::<String>()
        )));
    }

    let mut value = ListOptions::NONE;
    for c in options {
        match c {
            'a' => value.0 |= ListOptions::ARCHIVE.0,
            'f' => value.0 |= ListOptions::FULL_PATH.0,
            'n' => value.0 |= ListOptions::FILENAME.0,
            's' => value.0 |= ListOptions::FILE_SIZE.0,
            'x' => value.0 |= ListOptions::FILE_SIZE_FORMAT.0,
            _ => {}
        }
    }

    Ok(value)
}

/// Port of `ParseEncoding` — maps the .NET encoding names onto the port's
/// `TextEncoding`. Deviation: the port's `SingleByte` decoding (Latin-1
/// round-trip) stands in for system/ascii/unicode/utf32, which the port's
/// binary reader does not distinguish.
fn parse_encoding(encoding: &str) -> Result<TextEncoding, ParseError> {
    match encoding.to_lowercase().as_str() {
        "utf7" => Ok(TextEncoding::Utf7),
        "system" => Ok(TextEncoding::SingleByte),
        "ascii" => Ok(TextEncoding::SingleByte),
        "unicode" => Ok(TextEncoding::SingleByte),
        "utf32" => Ok(TextEncoding::SingleByte),
        "utf8" => Ok(TextEncoding::Utf8),
        _ => Err(ParseError::BadArgument(format!(
            "Unrecognized encoding: {}",
            encoding
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn flags_and_sub_options() {
        let a = Arguments::parse(&v(&["-e:n", "-l:afx", "--mtc", "-i", "-o", "--noheaders"]))
            .unwrap();
        assert!(a.extract && a.list && a.match_time_changed);
        assert!(a.ignore_errors && a.overwrite && a.no_headers);
        assert_eq!(a.extract_options, ExtractOptions::NO_DIRECTORY);
        // a=A(f), f=F(ullPath), x=FileSizeFORMAT
        assert_eq!(
            a.list_options.0,
            ListOptions::ARCHIVE.0 | ListOptions::FULL_PATH.0 | ListOptions::FILE_SIZE_FORMAT.0
        );
        // -e without sub options defaults to Directory
        let a = Arguments::parse(&v(&["-e"])).unwrap();
        assert_eq!(a.extract_options, ExtractOptions::DIRECTORY);
        // -l without sub options defaults to None
        let a = Arguments::parse(&v(&["-l"])).unwrap();
        assert_eq!(a.list_options, ListOptions::NONE);
    }

    #[test]
    fn unrecognized_and_unknown_sub_options() {
        let err = Arguments::parse(&v(&["--bogus"])).unwrap_err();
        match err {
            ParseError::BadArgument(msg) => {
                assert_eq!(msg, "Unrecognized argument: --bogus")
            }
            _ => panic!("wrong error"),
        }
        let err = Arguments::parse(&v(&["-e:x"])).unwrap_err();
        match err {
            ParseError::BadArgument(msg) => assert_eq!(
                msg,
                "Unknown -e sub options: x\nSee --help page for valid options."
            ),
            _ => panic!("wrong error"),
        }
        let err = Arguments::parse(&v(&["-l:q"])).unwrap_err();
        match err {
            ParseError::BadArgument(msg) => assert_eq!(
                msg,
                "Unknown -l sub options: q\nSee --help page for valid options."
            ),
            _ => panic!("wrong error"),
        }
    }

    #[test]
    fn encodings() {
        assert!(Arguments::parse(&v(&["--encoding", "utf8"])).is_ok());
        // The encoding is a SEPARATE argument in the C# (args[++i]); the
        // "=" form only applies to -e/-l sub-options.
        assert!(Arguments::parse(&v(&["--enc", "utf7"])).is_ok());
        let err = Arguments::parse(&v(&["--encoding", "sjis"])).unwrap_err();
        match err {
            ParseError::BadArgument(msg) => {
                assert_eq!(msg, "Unrecognized encoding: sjis")
            }
            _ => panic!("wrong error"),
        }
    }
}
