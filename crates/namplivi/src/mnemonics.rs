//! The Alt letters of the window's and the dialogs' labels, checked in every language: two
//! labels of one window sharing a letter would leave one of them out of reach.

use std::fmt::Debug;

use namplivi_core::text::{languages, with_locale};

/// The letter Alt reaches `label` with, lowercased: the one after its `&`, "&&" being a literal
/// ampersand.
pub fn mnemonic(label: &str) -> Option<String> {
    let label = label.replace("&&", "");
    let (_, rest) = label.split_once('&')?;
    rest.chars().next().map(|c| c.to_lowercase().to_string())
}

/// Panics, naming `language`, when two of `labels` share an Alt letter, or when one has none
/// while `every_label_has_one`.
pub fn assert_unique<S: AsRef<str> + Debug>(
    language: &str,
    labels: &[S],
    every_label_has_one: bool,
) {
    let letters: Vec<Option<String>> = labels.iter().map(|l| mnemonic(l.as_ref())).collect();
    if every_label_has_one {
        assert!(
            letters.iter().all(Option::is_some),
            "{language}: a label without a letter in {labels:?}"
        );
    }
    let mut found: Vec<String> = letters.into_iter().flatten().collect();
    let count = found.len();
    found.sort();
    found.dedup();
    assert_eq!(
        found.len(),
        count,
        "{language}: a letter repeated in {labels:?}"
    );
}

/// [`assert_unique`] for the labels `labels` builds, in every shipped language, each label with
/// its letter.
pub fn assert_unique_in_every_language(labels: impl Fn() -> Vec<String>) {
    for language in languages() {
        with_locale(&language.code, || {
            assert_unique(&language.code, &labels(), true);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_letter_follows_the_ampersand_and_a_double_one_is_literal() {
        assert_eq!(mnemonic("Re&fresh devices").as_deref(), Some("f"));
        assert_eq!(mnemonic("Rock && &Roll").as_deref(), Some("r"));
        assert_eq!(mnemonic("Cancel"), None);
    }

    #[test]
    #[should_panic(expected = "a letter repeated")]
    fn two_labels_sharing_a_letter_fail() {
        assert_unique("en", &["&Load", "&load again"], true);
    }

    #[test]
    #[should_panic(expected = "a label without a letter")]
    fn a_label_without_a_letter_fails_when_each_needs_one() {
        assert_unique("en", &["&Load", "Cancel"], true);
    }
}
