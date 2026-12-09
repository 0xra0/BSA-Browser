//! Port of the CLI's own filtering stack: `BSA Browser CLI/WildcardPattern.cs`
//! (a self-contained PowerShell-style wildcard implementation in the
//! `System.Management.Automation` namespace — separate from the GUI's
//! `Classes/WildcardPattern.cs`) and `BSA Browser CLI/Filtering/*`.

use regex::{Regex, RegexBuilder};

/// Port of `WildcardOptions` (only the flags the CLI uses are meaningful;
/// `Compiled` is a no-op for the regex crate).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WildcardOptions(pub u8);

impl std::ops::BitOr for WildcardOptions {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

impl WildcardOptions {
    /// Unused by the CLI binary; kept for the full C# flag surface.
    #[allow(dead_code)]
    pub const NONE: Self = Self(0);
    pub const COMPILED: Self = Self(1);
    pub const IGNORE_CASE: Self = Self(2);
    /// Unused by the CLI binary; kept for the full C# flag surface.
    #[allow(dead_code)]
    pub const CULTURE_INVARIANT: Self = Self(4);
}

/// Port of `WildcardPattern` — the whole pattern is converted to a regex
/// anchored with ^...$.
pub struct WildcardPattern {
    regex: Regex,
}

impl WildcardPattern {
    /// The C# regex construction can't fail (every metacharacter is escaped
    /// by `WildcardToRegex`), so `unwrap` mirrors the C# contract.
    pub fn new(pattern: &str, options: WildcardOptions) -> Self {
        let mut builder =
            RegexBuilder::new(&format!("^{}$", wildcard_to_regex(pattern)));
        if options.0 & WildcardOptions::IGNORE_CASE.0 != 0 {
            builder.case_insensitive(true);
        }
        Self {
            regex: builder.build().unwrap(),
        }
    }

    pub fn is_match(&self, input: &str) -> bool {
        self.regex.is_match(input)
    }

    /// Port of `WildcardPattern.Escape` — escapes `* ? [ ]` with a backtick.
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

/// Port of `WildcardToRegex` — `*` → `.*`, `?` → `.`, regex metacharacters
/// escaped, everything else copied.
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

/// Port of `FilteringTypes`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)] // None exists in the C# enum; the CLI never builds it
pub enum FilteringTypes {
    None,
    Simple,
    SimpleExclude,
    Regex,
}

/// Port of `Filter`.
#[derive(Debug, Clone)]
pub struct Filter {
    pub type_: FilteringTypes,
    pub pattern: String,
}

impl Filter {
    pub fn new(type_: FilteringTypes, pattern: impl Into<String>) -> Self {
        Self {
            type_,
            pattern: pattern.into(),
        }
    }
}

/// Port of `IFilterPredicate`.
pub trait IFilterPredicate {
    fn matches(&self, value: &str) -> bool;
}

/// Port of `FilterPredicateRegex` (Compiled | Singleline).
pub struct FilterPredicateRegex {
    pattern: Regex,
}

impl FilterPredicateRegex {
    pub fn new(pattern: &str) -> Result<Self, regex::Error> {
        Ok(Self {
            pattern: RegexBuilder::new(pattern)
                .dot_matches_new_line(true)
                .build()?,
        })
    }
}

impl IFilterPredicate for FilterPredicateRegex {
    fn matches(&self, value: &str) -> bool {
        self.pattern.is_match(value)
    }
}

/// Port of `FilterPredicateSimple`:
/// `*{Escape(pattern).Replace("`*", "*")}*` with Compiled | IgnoreCase.
pub struct FilterPredicateSimple {
    pattern: WildcardPattern,
}

impl FilterPredicateSimple {
    pub fn new(pattern: &str) -> Self {
        Self {
            pattern: WildcardPattern::new(
                &format!(
                    "*{}*",
                    WildcardPattern::escape(pattern).replace("`*", "*")
                ),
                WildcardOptions::COMPILED | WildcardOptions::IGNORE_CASE,
            ),
        }
    }
}

impl IFilterPredicate for FilterPredicateSimple {
    fn matches(&self, value: &str) -> bool {
        self.pattern.is_match(value)
    }
}

/// Port of `FilterPredicateSimpleExclude` — matches when the pattern does
/// NOT match.
pub struct FilterPredicateSimpleExclude {
    pattern: WildcardPattern,
}

impl FilterPredicateSimpleExclude {
    pub fn new(pattern: &str) -> Self {
        Self {
            pattern: WildcardPattern::new(
                &format!(
                    "*{}*",
                    WildcardPattern::escape(pattern).replace("`*", "*")
                ),
                WildcardOptions::COMPILED | WildcardOptions::IGNORE_CASE,
            ),
        }
    }
}

impl IFilterPredicate for FilterPredicateSimpleExclude {
    fn matches(&self, value: &str) -> bool {
        self.pattern.is_match(value) == false
    }
}

/// Port of `Program.Filter` — all predicates must match.
pub fn apply_predicates(predicates: &[Box<dyn IFilterPredicate>], input: &str) -> bool {
    predicates.iter().all(|p| p.matches(input))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wildcard_matches_and_escapes() {
        assert_eq!(WildcardPattern::escape("a*b[c]?"), "a`*b`[c`]`?");
        // Quirk (C# String.Replace semantics): Escape("a`*b") yields
        // "a``*b", and Replace("`*", "*") collapses the SECOND backtick + star
        // back into a wildcard, leaving one literal backtick: "a`*b".
        assert_eq!(
            WildcardPattern::escape("a`*b").replace("`*", "*"),
            "a`*b"
        );
        let p = WildcardPattern::new("*a`*b*", WildcardOptions::IGNORE_CASE);
        assert!(p.is_match("xa`yb")); // ` is literal, * is a wildcard
        assert!(!p.is_match("xa*b"));
    }

    #[test]
    fn simple_predicate_case_insensitive_substring() {
        let p = FilterPredicateSimple::new("*.dds");
        assert!(p.matches("texture.DDS"));
        assert!(p.matches("a/b/c.dds"));
        assert!(!p.matches("texture.png"));
    }

    #[test]
    fn simple_exclude_inverts() {
        let p = FilterPredicateSimpleExclude::new("*.dds");
        assert!(!p.matches("texture.DDS"));
        assert!(p.matches("texture.png"));
    }

    #[test]
    fn regex_predicate_case_sensitive_singleline() {
        let p = FilterPredicateRegex::new(r"\.dds$").unwrap();
        assert!(p.matches("a.dds"));
        assert!(!p.matches("A.DDS")); // case-sensitive like the C#
        // Singleline: . matches newlines
        let p2 = FilterPredicateRegex::new(r"a.b").unwrap();
        assert!(p2.matches("a\nb"));
    }
}
