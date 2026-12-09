//! The user's remembered settings, as `key=value` lines. Unknown lines are kept as they are, so a
//! later version's settings survive a run of this one.

use std::path::PathBuf;

use crate::text::{fill, system_words, t};

/// The settings file's name, in the data folder (`launch::data_folder`). The VST3 plugin reads
/// its `language=` line itself, without this crate (`engine/text/text.cpp`, `applicationLanguage`).
pub const FILE_NAME: &str = "settings.txt";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    /// A gettext code, such as `"fr"`: the language the user chose.
    pub language: Option<String>,
    other: Vec<String>,
}

impl Settings {
    pub fn parse(text: &str) -> Self {
        let mut settings = Settings::default();
        for line in text.lines() {
            match line.split_once('=') {
                Some((key, value)) if key.trim() == "language" => {
                    let value = value.trim();
                    settings.language = (!value.is_empty()).then(|| value.to_string());
                }
                _ if line.trim().is_empty() => {}
                _ => settings.other.push(line.to_string()),
            }
        }
        settings
    }

    /// The value of a setting this type does not name, such as one a module keeps itself.
    pub fn value(&self, key: &str) -> Option<&str> {
        self.other.iter().find_map(|line| {
            let (k, v) = line.split_once('=')?;
            (k.trim() == key).then(|| v.trim())
        })
    }

    /// Sets such a setting, in place when it is already there.
    pub fn set_value(&mut self, key: &str, value: &str) {
        let line = format!("{key}={value}");
        match self
            .other
            .iter_mut()
            .find(|l| l.split_once('=').is_some_and(|(k, _)| k.trim() == key))
        {
            Some(existing) => *existing = line,
            None => self.other.push(line),
        }
    }

    /// Forgets such a setting.
    pub fn remove_value(&mut self, key: &str) {
        self.other
            .retain(|l| !l.split_once('=').is_some_and(|(k, _)| k.trim() == key));
    }

    pub fn to_text(&self) -> String {
        let mut text = String::new();
        if let Some(language) = &self.language {
            text.push_str(&format!("language={language}\n"));
        }
        for line in &self.other {
            text.push_str(line);
            text.push('\n');
        }
        text
    }
}

/// Why the settings could not be saved.
#[derive(Debug)]
pub enum NotSaved {
    /// The data folder (`launch::data_folder`) could not be found at start.
    NoFolder,
    Write {
        path: PathBuf,
        error: std::io::Error,
    },
}

impl NotSaved {
    /// For the log: the path and the system's error in full.
    pub fn log_text(&self) -> String {
        match self {
            NotSaved::NoFolder => "settings not saved: no settings folder".to_string(),
            NotSaved::Write { path, error } => format!("{}: {error}", path.display()),
        }
    }

    /// For the user: the reason, without the path or the system's code.
    pub fn text(&self) -> String {
        match self {
            NotSaved::NoFolder => t("Settings not saved: the application's folder is unknown."),
            NotSaved::Write { error, .. } => fill(
                &t("Settings not saved: {0}"),
                &[&system_words(&error.to_string())],
            ),
        }
    }

    /// For the user, when an agreement to an unknown model rate (`model::Consents`) could not be
    /// kept for the next run: the reason, and that the agreement still holds for this one.
    pub fn agreement_text(&self) -> String {
        match self {
            NotSaved::NoFolder => t(
                "Agreement not saved: the application's folder is unknown. It holds until the application closes.",
            ),
            NotSaved::Write { error, .. } => fill(
                &t("Agreement not saved: {0} It holds until the application closes."),
                &[&system_words(&error.to_string())],
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_language_round_trips_and_unknown_lines_survive() {
        let settings = Settings::parse("future=1\nlanguage=fr\n\n");
        assert_eq!(settings.language.as_deref(), Some("fr"));
        assert_eq!(settings.to_text(), "language=fr\nfuture=1\n");
        assert_eq!(Settings::parse(&settings.to_text()), settings);
    }

    #[test]
    fn a_missing_or_empty_language_means_none_was_chosen() {
        assert_eq!(Settings::parse("").language, None);
        assert_eq!(Settings::parse("language= ").language, None);
    }

    #[test]
    fn unsaved_settings_say_the_reason_and_leave_the_path_to_the_log() {
        let failure = NotSaved::Write {
            path: PathBuf::from("C:/Réglages/settings.txt"),
            error: std::io::Error::from_raw_os_error(5),
        };
        let logged = failure.log_text();
        assert!(
            logged.starts_with("C:/Réglages/settings.txt: ") && logged.ends_with("(os error 5)"),
            "the log keeps the path and the system's code: {logged}"
        );
        let denied = || NotSaved::Write {
            path: PathBuf::from("C:/settings.txt"),
            error: std::io::Error::new(std::io::ErrorKind::PermissionDenied, "Access is denied."),
        };
        crate::text::with_locale("en", || {
            assert_eq!(denied().text(), "Settings not saved: Access is denied.");
            let text = failure.text();
            assert!(text.starts_with("Settings not saved: "), "{text}");
            assert!(!text.contains("settings.txt"), "{text}");
            assert!(!text.contains("(os error"), "{text}");
            assert!(text.ends_with('.') && !text.ends_with(".."), "{text}");
        });
        crate::text::with_locale("fr", || {
            assert_eq!(
                denied().text(),
                "Réglages non enregistrés : Access is denied."
            );
        });
    }

    #[test]
    fn without_a_settings_folder_the_reason_is_said_in_the_users_language() {
        crate::text::with_locale("en", || {
            assert_eq!(
                NotSaved::NoFolder.text(),
                "Settings not saved: the application's folder is unknown."
            );
        });
        crate::text::with_locale("fr", || {
            assert_eq!(
                NotSaved::NoFolder.text(),
                "Réglages non enregistrés : le dossier de l’application est inconnu."
            );
        });
    }

    #[test]
    fn an_agreement_not_saved_says_the_reason_and_that_it_holds_until_the_application_closes() {
        let denied = || NotSaved::Write {
            path: PathBuf::from("C:/Namplivi/consents.txt"),
            error: std::io::Error::new(std::io::ErrorKind::PermissionDenied, "Access is denied."),
        };
        let coded = NotSaved::Write {
            path: PathBuf::from("C:/Namplivi/consents.txt"),
            error: std::io::Error::from_raw_os_error(5),
        };
        crate::text::with_locale("en", || {
            assert_eq!(
                denied().agreement_text(),
                "Agreement not saved: Access is denied. It holds until the application closes."
            );
            assert_eq!(
                NotSaved::NoFolder.agreement_text(),
                "Agreement not saved: the application's folder is unknown. It holds until the application closes."
            );
            let text = coded.agreement_text();
            assert!(!text.contains("consents.txt"), "{text}");
            assert!(!text.contains("(os error"), "{text}");
            assert!(!text.contains(".."), "{text}");
        });
        crate::text::with_locale("fr", || {
            assert_eq!(
                denied().agreement_text(),
                "Accord non enregistré : Access is denied. Il vaut jusqu’à la fermeture de l’application."
            );
            assert_eq!(
                NotSaved::NoFolder.agreement_text(),
                "Accord non enregistré : le dossier de l’application est inconnu. Il vaut jusqu’à la fermeture de l’application."
            );
        });
    }

    /// The plugin reads the language from `settings.txt` in the user's data folder, on a line
    /// `language=<code>`, key and value trimmed: a change here must change it too.
    #[test]
    fn the_language_is_written_where_and_as_the_plugin_reads_it() {
        assert_eq!(FILE_NAME, "settings.txt");
        let settings = Settings {
            language: Some("pt_BR".into()),
            ..Settings::parse("future=1\n")
        };
        assert!(
            settings
                .to_text()
                .lines()
                .any(|line| line == "language=pt_BR")
        );
    }
}
