//! Spoken trigger phrases (Labs › Stop phrase and Labs › Clipboard phrase):
//! the words a phrase is matched by, and the rules a saved phrase must pass.
//!
//! Matching is word-aligned and case-insensitive. Apostrophes and hyphens
//! inside a word are ignored when comparing, and punctuation otherwise
//! separates words: "re-write this" matches "rewrite this", while "write
//! this", "overwrite this", and "this's" do not. A hyphen joins a word, so
//! "Rewrite-this" is one word and doesn't match the two-word phrase.

/// The fewest letters a trigger phrase needs, counted after normalization.
const MINIMUM_LETTERS: usize = 6;

/// Why a phrase can't be a trigger phrase.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PhraseProblem {
    /// Fewer than two words.
    TooFewWords,
    /// Fewer than six letters, counted after normalization.
    TooFewLetters,
}

impl PhraseProblem {
    /// The reason the window and `appa settings` show.
    pub const fn message(self) -> &'static str {
        match self {
            Self::TooFewWords => "Use at least two words",
            Self::TooFewLetters => "Use at least six letters",
        }
    }
}

/// Why `phrase` can't be a trigger phrase, or `None` when it can: at least
/// two words and at least six letters, counted after normalization, so a
/// single common word never triggers one.
pub fn phrase_problem(phrase: &str) -> Option<PhraseProblem> {
    let words = words(phrase);
    if words.len() < 2 {
        return Some(PhraseProblem::TooFewWords);
    }
    let letters: usize = words
        .iter()
        .flat_map(|word| word.key.chars())
        .filter(|character| character.is_alphabetic())
        .count();
    if letters < MINIMUM_LETTERS {
        return Some(PhraseProblem::TooFewLetters);
    }
    None
}

/// `phrase` as the runtime should hold it: trimmed when valid, else
/// `default`, so an invalid saved value never turns matching off.
pub(crate) fn accepted_phrase_or(phrase: &str, default: &str) -> String {
    let phrase = phrase.trim();
    if phrase_problem(phrase).is_none() {
        phrase.to_owned()
    } else {
        default.to_owned()
    }
}

/// [`text`] without the whitespace and joining marks that only set a phrase
/// off, so the words' own final sentence punctuation stays.
pub(crate) fn trim_joining_end(text: &str) -> &str {
    text.trim_end_matches(is_joining)
}

/// A word of a transcript or phrase and where its bytes sit in the original.
pub(crate) struct Word {
    /// Letters and digits, lowercased, with apostrophes and hyphens dropped.
    pub(crate) key: String,
    pub(crate) start: usize,
    pub(crate) end: usize,
}

/// The words of `text` at their byte offsets. Letters, digits, apostrophes,
/// and hyphens make a word; everything else separates words. Apostrophes
/// and hyphens stay in the span but leave the key, so "don't" and "dont"
/// compare equal while "this's" stays different from "this".
pub(crate) fn words(text: &str) -> Vec<Word> {
    let mut words = Vec::new();
    let mut current: Option<(String, usize, usize)> = None;
    for (index, character) in text.char_indices() {
        if character.is_alphanumeric() || is_word_joiner(character) {
            match &mut current {
                Some((key, _, end)) => {
                    if character.is_alphanumeric() {
                        key.extend(character.to_lowercase());
                    }
                    *end = index + character.len_utf8();
                }
                None => {
                    let key = if character.is_alphanumeric() {
                        character.to_lowercase().collect()
                    } else {
                        String::new()
                    };
                    current = Some((key, index, index + character.len_utf8()));
                }
            }
        } else if let Some((key, start, end)) = current.take()
            && !key.is_empty()
        {
            words.push(Word { key, start, end });
        }
    }
    if let Some((key, start, end)) = current
        && !key.is_empty()
    {
        words.push(Word { key, start, end });
    }
    words
}

/// Characters that stay inside a word so its apostrophes and hyphens can be
/// ignored: `re-write`, `don't`, and `don’t` are single words.
fn is_word_joiner(character: char) -> bool {
    matches!(character, '\'' | '’' | '-')
}

/// What sits between a word and the phrase: whitespace and the marks that
/// join a phrase to the words around it.
fn is_joining(character: char) -> bool {
    character.is_whitespace() || matches!(character, ',' | ';' | ':' | '–' | '—')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_phrase_needs_two_words_and_six_letters() {
        assert_eq!(phrase_problem("rewrite this"), None);
        assert_eq!(phrase_problem("  Re-write this!  "), None);
        assert_eq!(phrase_problem("don't do that"), None);
        assert_eq!(phrase_problem("okay go"), None, "six letters in two words");
        assert_eq!(phrase_problem("héllo wörld"), None);
        assert_eq!(
            phrase_problem("one two 3"),
            None,
            "digits don't add letters"
        );
        for phrase in ["", "   ", "rewrite", "please", "a b c", "to be 2"] {
            assert!(
                phrase_problem(phrase).is_some(),
                "{phrase:?} should be invalid"
            );
        }
        assert_eq!(phrase_problem("rewrite"), Some(PhraseProblem::TooFewWords));
        assert_eq!(phrase_problem("a b c"), Some(PhraseProblem::TooFewLetters));
        assert_eq!(
            phrase_problem("to be 2"),
            Some(PhraseProblem::TooFewLetters)
        );
        assert_eq!(
            PhraseProblem::TooFewLetters.message(),
            "Use at least six letters"
        );
    }

    #[test]
    fn an_invalid_phrase_falls_back_to_the_default() {
        assert_eq!(
            accepted_phrase_or(" stop now please ", "x y"),
            "stop now please"
        );
        assert_eq!(
            accepted_phrase_or("nope", "stop recording"),
            "stop recording"
        );
        assert_eq!(accepted_phrase_or("", "stop recording"), "stop recording");
    }
}
