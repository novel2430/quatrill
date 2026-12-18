//! One fuzzy matching policy for Library and Scores. Callers own candidate
//! metadata, scope, grouping and ordering; a query owns reusable scratch space.
use nucleo_matcher::{
    Config, Matcher, Utf32Str,
    pattern::{CaseMatching, Normalization, Pattern},
};

pub(super) struct FuzzyQuery {
    matcher: Matcher,
    pattern: Pattern,
    scratch: Vec<char>,
}
impl FuzzyQuery {
    pub(super) fn new(query: &str) -> Self {
        Self {
            matcher: Matcher::new(Config::DEFAULT),
            pattern: Pattern::parse(query, CaseMatching::Ignore, Normalization::Smart),
            scratch: Vec::new(),
        }
    }
    pub(super) fn score(&mut self, text: &str) -> Option<u32> {
        self.pattern
            .score(Utf32Str::new(text, &mut self.scratch), &mut self.matcher)
    }
    pub(super) fn matches(&mut self, text: &str) -> bool {
        self.score(text).is_some()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_matching_preserves_nucleo_policy_and_reuses_scratch() {
        for query in ["mornng lght", "LIGHT", "cafe", "東京", "zzzz", ""] {
            let mut q = FuzzyQuery::new(query);
            let p = Pattern::parse(query, CaseMatching::Ignore, Normalization::Smart);
            let mut matcher = Matcher::new(Config::DEFAULT);
            let mut scratch = Vec::new();
            for text in ["Morning Light", "Café 東京", "light", "", "Morning Light"] {
                let expected = p.score(Utf32Str::new(text, &mut scratch), &mut matcher);
                assert_eq!(q.score(text), expected);
                assert_eq!(q.matches(text), expected.is_some());
            }
        }
    }
}
