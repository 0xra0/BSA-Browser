//! Port of `Sharp.BSA.BA2/Utils/PathUtils.cs`.

/// Returns the path with the directory separator character normalized to the
/// platform's default.
pub fn normalize_path(path: &str) -> String {
    normalize_path_char(path, std::path::MAIN_SEPARATOR)
}

/// Returns the path with the directory separator character normalized to the
/// specified character. Mirrors the C# double replace (first `/` → sep, then
/// `\\` → sep).
pub fn normalize_path_char(path: &str, directory_separator_char: char) -> String {
    path.replace('/', &directory_separator_char.to_string())
        .replace('\\', &directory_separator_char.to_string())
}

/// Port of `Path.GetFileName`: the component after the last separator.
pub fn file_name(path: &str) -> String {
    path.rsplit(['/', '\\']).next().unwrap_or("").to_string()
}

/// Port of `Path.GetDirectoryName`: everything before the last separator
/// (`None` mirrors the C# `null` case).
pub fn directory_name(path: &str) -> Option<String> {
    let idx = path.rfind(['/', '\\'])?;
    if idx == 0 {
        return Some(path[..1].to_string());
    }
    Some(path[..idx].to_string())
}

/// Port of `Path.Combine(a, b)`: if `b` is rooted (absolute path or Windows
/// drive-qualified), `b` wins.
pub fn path_combine(a: &str, b: &str) -> String {
    if b.is_empty() {
        return a.to_string();
    }
    if is_path_rooted(b) {
        return b.to_string();
    }
    if a.is_empty() {
        return b.to_string();
    }
    // .NET: only append a separator if `a` doesn't already end with one.
    let last = a.chars().last().unwrap();
    if last == '/' || last == '\\' {
        format!("{}{}", a, b)
    } else {
        format!("{}{}{}", a, std::path::MAIN_SEPARATOR, b)
    }
}

/// Port of `Path.GetExtension` (includes the dot; empty when none).
pub fn extension(path: &str) -> &str {
    let start = path
        .rfind(['/', '\\'])
        .map(|i| i + 1)
        .unwrap_or(0);
    let name = &path[start..];
    match name.rfind('.') {
        Some(i) => &name[i..],
        None => "",
    }
}

/// Port of `Path.GetFileNameWithoutExtension`.
pub fn file_name_without_extension(path: &str) -> &str {
    let start = path
        .rfind(['/', '\\'])
        .map(|i| i + 1)
        .unwrap_or(0);
    let name = &path[start..];
    match name.rfind('.') {
        Some(i) => &name[..i],
        None => name,
    }
}

/// .NET `Path.IsPathRooted` approximation covering Unix roots and Windows
/// drive letters / UNC paths.
pub fn is_path_rooted(path: &str) -> bool {
    if path.starts_with('/') || path.starts_with('\\') {
        return true;
    }
    // Windows drive letter: "C:\" or "C:/"
    let bytes = path.as_bytes();
    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
}
