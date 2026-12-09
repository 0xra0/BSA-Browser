//! Port of `Classes/WildcardPattern.cs` (the PowerShell-style wildcard
//! matcher, backtick escape included).

/// Port of `WildcardOptions`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WildcardOptions(pub u32);

impl WildcardOptions {
    pub const NONE: Self = Self(0);
    pub const COMPILED: Self = Self(1);
    pub const IGNORE_CASE: Self = Self(2);
    pub const CULTURE_INVARIANT: Self = Self(4);
}

impl std::ops::BitOr for WildcardOptions {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

/// Port of `WildcardPattern` — converts the wildcard pattern to a regex
/// anchored with ^...$ using the exact same escaping rules.
pub struct WildcardPattern {
    regex: regex::Regex,
}

impl WildcardPattern {
    pub fn new(pattern: &str, options: WildcardOptions) -> Self {
        let mut builder = String::with_capacity(pattern.len() + 8);
        builder.push('^');
        builder.push_str(&wildcard_to_regex(pattern));
        builder.push('$');

        let mut regex_builder = regex::RegexBuilder::new(&builder);
        if (options.0 & WildcardOptions::IGNORE_CASE.0) != 0 {
            regex_builder.case_insensitive(true);
        }
        // Compiled / CultureInvariant have no Rust equivalent beyond the
        // default compiled-once Regex.
        let regex = regex_builder.build().expect("valid wildcard regex");
        Self { regex }
    }

    pub fn is_match(&self, input: &str) -> bool {
        self.regex.is_match(input)
    }

    /// Port of `WildcardPattern.Escape` (backtick-escapes wildcards).
    pub fn escape(pattern: &str) -> String {
        let mut sb = String::with_capacity(pattern.len());
        for c in pattern.chars() {
            match c {
                '*' | '?' | '[' | ']' => sb.push('`'),
                _ => {}
            }
            sb.push(c);
        }
        sb
    }
}

fn wildcard_to_regex(pattern: &str) -> String {
    let mut sb = String::with_capacity(pattern.len());
    for c in pattern.chars() {
        match c {
            '*' => sb.push_str(".*"),
            '?' => sb.push('.'),
            '.' | '^' | '$' | '+' | '{' | '}' | '[' | ']' | '|' | '(' | ')' | '\\' => {
                sb.push('\\');
                sb.push(c);
            }
            _ => sb.push(c),
        }
    }
    sb
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_wildcards() {
        let p = WildcardPattern::new("*.dds", WildcardOptions::IGNORE_CASE);
        assert!(p.is_match("texture.DDS"));
        assert!(!p.is_match("texture.png"));

        let q = WildcardPattern::new("file?.txt", WildcardOptions::NONE);
        assert!(q.is_match("file1.txt"));
        assert!(!q.is_match("file12.txt"));
    }

    #[test]
    fn escape_uses_backtick() {
        assert_eq!(WildcardPattern::escape("a*b?c[d]"), "a`*b`?c`[d`]");
    }

    #[test]
    fn regex_metacharacters_escaped() {
        let p = WildcardPattern::new("a.b(c)", WildcardOptions::NONE);
        assert!(p.is_match("a.b(c)"));
        assert!(!p.is_match("axb(c)"));
    }
}
