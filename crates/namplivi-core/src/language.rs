//! The interface language: the first the application speaks among the one a test forces with
//! `--lang`, the one the user chose (remembered) and the system's; English otherwise.
//! Languages are gettext codes, such as `"fr"` or `"pt_BR"`.

/// The language to use among `available`: the first of `wanted` (in order of precedence) that
/// the application speaks, exactly or by its primary language, otherwise English.
pub fn choose(wanted: &[Option<&str>], available: &[&str]) -> String {
    wanted
        .iter()
        .flatten()
        .find_map(|code| matching(code, available))
        .unwrap_or("en")
        .to_string()
}

/// The code of `available` that serves `code`: the same code, or the bare language ("fr" for
/// "fr-CA"). Case, `-` and `_` do not matter.
fn matching<'a>(code: &str, available: &[&'a str]) -> Option<&'a str> {
    let normal = |c: &str| c.trim().replace('-', "_").to_ascii_lowercase();
    let code = normal(code);
    let primary = code.split('_').next().unwrap_or_default().to_string();
    available
        .iter()
        .find(|a| normal(a) == code)
        .or_else(|| available.iter().find(|a| normal(a) == primary))
        .copied()
}

/// The value of `--lang <code>` in `args`, if present.
pub fn command_line_language<S: AsRef<str>>(args: &[S]) -> Option<&str> {
    let index = args.iter().position(|a| a.as_ref() == "--lang")?;
    args.get(index + 1).map(AsRef::as_ref)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPOKEN: [&str; 3] = ["en", "fr", "pt_BR"];

    #[test]
    fn the_command_line_wins_then_the_remembered_choice_then_the_system() {
        assert_eq!(choose(&[Some("en"), Some("fr"), Some("fr")], &SPOKEN), "en");
        assert_eq!(choose(&[None, Some("en"), Some("fr")], &SPOKEN), "en");
        assert_eq!(choose(&[None, None, Some("fr")], &SPOKEN), "fr");
    }

    #[test]
    fn a_regional_system_language_finds_its_language() {
        for system in ["fr-FR", "fr_CA", "FR-be", "fr"] {
            assert_eq!(
                choose(&[None, None, Some(system)], &SPOKEN),
                "fr",
                "{system}"
            );
        }
        assert_eq!(choose(&[Some("pt-br")], &SPOKEN), "pt_BR");
        assert_eq!(
            choose(&[Some("pt-PT")], &SPOKEN),
            "en",
            "no bare Portuguese shipped"
        );
    }

    #[test]
    fn a_language_not_spoken_falls_through_to_the_next_then_english() {
        assert_eq!(
            choose(&[Some("klingon"), None, Some("fr-FR")], &SPOKEN),
            "fr"
        );
        assert_eq!(choose(&[None, Some("de"), Some("de-DE")], &SPOKEN), "en");
        assert_eq!(choose(&[], &SPOKEN), "en");
    }

    /// The Mac gives its preferred languages in the user's order, each with its region or script;
    /// Windows gives one. The catalogues shipped are the ones the application really offers.
    #[test]
    fn the_first_of_the_systems_preferred_languages_that_namplivi_speaks_wins() {
        let shipped: Vec<String> = crate::text::languages()
            .into_iter()
            .map(|l| l.code)
            .collect();
        let shipped: Vec<&str> = shipped.iter().map(String::as_str).collect();
        let with_system = |system: &[&str]| {
            let wanted: Vec<Option<&str>> = [None, None]
                .into_iter()
                .chain(system.iter().copied().map(Some))
                .collect();
            choose(&wanted, &shipped)
        };
        assert_eq!(with_system(&["fr-FR"]), "fr");
        assert_eq!(with_system(&["ko-KR", "fr-FR", "en-US"]), "fr");
        assert_eq!(with_system(&["zh-Hans-CN", "pt-BR"]), "pt_BR");
        assert_eq!(
            with_system(&["en-US", "fr-FR"]),
            "en",
            "English put first stays first"
        );
        assert_eq!(with_system(&["en-GB", "fr-FR"]), "en");
        assert_eq!(with_system(&["ko-KR"]), "en");
        assert_eq!(with_system(&[]), "en");
    }

    #[test]
    fn lang_is_read_from_the_arguments() {
        assert_eq!(
            command_line_language(&["namplivi", "--lang", "fr"]),
            Some("fr")
        );
        assert_eq!(command_line_language(&["namplivi", "--lang"]), None);
        assert_eq!(command_line_language::<&str>(&[]), None);
    }
}
