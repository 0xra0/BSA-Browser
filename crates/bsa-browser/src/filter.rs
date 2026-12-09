//! Port of the `BSA Browser CLI/Filtering/*` predicate system:
//! `FilteringTypes`, `IFilterPredicate`, `FilterPredicateRegex`,
//! `FilterPredicateSimple` and `FilterPredicateSimpleExclude`. The GUI's
//! search (`search.rs`) reuses the same wildcard escape semantics.

use crate::search::WildcardPattern;
use crate::search::WildcardOptions;

/// Port of `FilteringTypes`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilteringTypes {
    None,
    Simple,
    SimpleExclude,
    Regex,
}

/// Port of `Filter` (struct with Type + Pattern).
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

/// Port of `FilterPredicateRegex` (Compiled | Singleline → a normal regex).
pub struct FilterPredicateRegex {
    pattern: regex::Regex,
}

impl FilterPredicateRegex {
    pub fn new(pattern: &str) -> Result<Self, regex::Error> {
        Ok(Self {
            pattern: regex::RegexBuilder::new(pattern)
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

/// Builds the simple wildcard pattern shared by Simple/SimpleExclude:
/// `*{Escape(pattern).Replace("`*", "*")}*` with IgnoreCase.
fn simple_pattern(pattern: &str) -> WildcardPattern {
    let escaped = WildcardPattern::escape(pattern).replace("`*", "*");
    WildcardPattern::new(
        &format!("*{}*", escaped),
        WildcardOptions::COMPILED | WildcardOptions::IGNORE_CASE,
    )
}

/// Port of `FilterPredicateSimple`.
pub struct FilterPredicateSimple {
    pattern: WildcardPattern,
}

impl FilterPredicateSimple {
    pub fn new(pattern: &str) -> Self {
        Self {
            pattern: simple_pattern(pattern),
        }
    }
}

impl IFilterPredicate for FilterPredicateSimple {
    fn matches(&self, value: &str) -> bool {
        self.pattern.is_match(value)
    }
}

/// Port of `FilterPredicateSimpleExclude` — matches when the pattern does NOT
/// match.
pub struct FilterPredicateSimpleExclude {
    pattern: WildcardPattern,
}

impl FilterPredicateSimpleExclude {
    pub fn new(pattern: &str) -> Self {
        Self {
            pattern: simple_pattern(pattern),
        }
    }
}

impl IFilterPredicate for FilterPredicateSimpleExclude {
    fn matches(&self, value: &str) -> bool {
        self.pattern.is_match(value) == false
    }
}

/// Builds the predicate list from `Filter`s, mirroring the CLI's setup loop
/// (`FilterPredicateRegex` construction failures are surfaced as `Err`).
pub fn build_predicates(filters: &[Filter]) -> Result<Vec<Box<dyn IFilterPredicate>>, String> {
    let mut predicates: Vec<Box<dyn IFilterPredicate>> = Vec::new();
    for filter in filters {
        match filter.type_ {
            FilteringTypes::Simple => {
                predicates.push(Box::new(FilterPredicateSimple::new(&filter.pattern)));
            }
            FilteringTypes::SimpleExclude => {
                predicates.push(Box::new(FilterPredicateSimpleExclude::new(
                    &filter.pattern,
                )));
            }
            FilteringTypes::Regex => {
                match FilterPredicateRegex::new(&filter.pattern) {
                    Ok(p) => predicates.push(Box::new(p)),
                    Err(_) => return Err("Invalid regex filter string".to_string()),
                }
            }
            FilteringTypes::None => {
                return Err(format!("Unknown filter type: {:?}", filter.type_));
            }
        }
    }
    Ok(predicates)
}

/// Port of `Program.Filter(input)` — all predicates must match.
pub fn apply_predicates(predicates: &[Box<dyn IFilterPredicate>], input: &str) -> bool {
    predicates.iter().all(|p| p.matches(input))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simple_predicate_matches_wildcards_case_insensitive() {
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
    fn regex_predicate_case_sensitive() {
        let p = FilterPredicateRegex::new(r"\.dds$").unwrap();
        assert!(p.matches("a.dds"));
        assert!(!p.matches("A.DDS")); // case-sensitive like the C#
    }

    #[test]
    fn build_and_apply_chain() {
        let filters = vec![
            Filter::new(FilteringTypes::Simple, "*.dds"),
            Filter::new(FilteringTypes::SimpleExclude, "*_n.dds"),
        ];
        let preds = build_predicates(&filters).unwrap();
        assert!(apply_predicates(&preds, "stone.dds"));
        assert!(!apply_predicates(&preds, "stone_n.dds"));
        assert!(!apply_predicates(&preds, "stone.png"));
    }

    #[test]
    fn invalid_regex_reported() {
        let filters = vec![Filter::new(FilteringTypes::Regex, "([")];
        match build_predicates(&filters) {
            Ok(_) => panic!("expected invalid regex error"),
            Err(err) => assert_eq!(err, "Invalid regex filter string"),
        }
    }
}
