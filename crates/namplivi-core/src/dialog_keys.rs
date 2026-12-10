//! The chords of the dialogs and of the system's own controls, which no command of the registry
//! carries, for the texts that name them: a text writes a chord from here or from the registry,
//! never by hand, so that a Mac reads it with Apple's names.

use crate::chord::Chord;
use crate::platform::Platform;
use crate::text::{fill, t};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogKey {
    /// Back to the previous control of a window.
    PreviousControl,
    /// The file browsers: to the folder field from anywhere in the window.
    FolderField,
    /// The file browsers: to the search field.
    Search,
    /// The file browsers: the folder read again.
    ReadAgain,
    /// TONE3000's list of tones: the selected tone into the favorites or out of them.
    Favorite,
    /// A read-only text: the selection copied.
    Copy,
}

impl DialogKey {
    /// The chord, Ctrl standing for Command on a Mac.
    pub fn chord(self) -> Chord {
        let text = match self {
            DialogKey::PreviousControl => "Shift+Tab",
            DialogKey::FolderField => "Ctrl+L",
            DialogKey::Search => "Ctrl+F",
            DialogKey::ReadAgain => "Ctrl+R",
            DialogKey::Favorite => "Ctrl+D",
            DialogKey::Copy => "Ctrl+C",
        };
        Chord::parse(text).expect("a dialog chord")
    }

    pub fn written(self, platform: Platform) -> String {
        self.chord().written(platform)
    }
}

/// The chords Namplivi itself takes on a drop-down list to open it, beside the keys that move in
/// it: F4 and Alt+Up or Down, as Windows' own lists. None on a Mac, where a list opens by the
/// system's own keys and an Option-arrow or a function key stays the system's.
pub fn list_openers(platform: Platform) -> Vec<Chord> {
    match platform {
        Platform::Windows => ["F4", "Alt+Down", "Alt+Up"]
            .into_iter()
            .map(|text| Chord::parse(text).expect("a chord"))
            .collect(),
        Platform::Mac => Vec::new(),
    }
}

/// The keys that open a drop-down list, as a text names them: F4 or Alt+Down on Windows. `None`
/// on a Mac, where a list opens by the system's own keys and Namplivi names none.
pub fn open_list(platform: Platform) -> Option<String> {
    match list_openers(platform).as_slice() {
        [f4, alt_down, ..] => Some(fill(
            &t("{0} or {1}"),
            &[&f4.written(platform), &alt_down.written(platform)],
        )),
        _ => None,
    }
}

/// The sentence that names the keys opening a drop-down list, on Windows only (`open_list`).
pub fn open_list_sentence(platform: Platform) -> Option<String> {
    open_list(platform).map(|keys| fill(&t("{0} opens the list."), &[&keys]))
}

/// The key that reaches the menu bar, as a text names it: Alt on Windows. `None` on a Mac, where
/// the screen reader has its own.
pub fn menu_bar(platform: Platform) -> Option<String> {
    match platform {
        Platform::Windows => Some(t("Alt")),
        Platform::Mac => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::with_locale;

    #[test]
    fn a_dialog_chord_is_written_as_each_system_names_it() {
        with_locale("en", || {
            assert_eq!(DialogKey::FolderField.written(Platform::Windows), "Ctrl+L");
            assert_eq!(DialogKey::FolderField.written(Platform::Mac), "Command-L");
            assert_eq!(
                DialogKey::PreviousControl.written(Platform::Mac),
                "Shift-Tab"
            );
        });
        with_locale("fr", || {
            assert_eq!(DialogKey::Copy.written(Platform::Windows), "Ctrl+C");
            assert_eq!(DialogKey::Copy.written(Platform::Mac), "Commande + C");
            assert_eq!(
                DialogKey::PreviousControl.written(Platform::Windows),
                "Maj+Tab"
            );
        });
    }

    #[test]
    fn a_list_opens_by_f4_or_alt_down_on_windows_and_by_no_key_namplivi_names_on_a_mac() {
        with_locale("en", || {
            assert_eq!(
                open_list(Platform::Windows).as_deref(),
                Some("F4 or Alt+Down")
            );
            assert_eq!(open_list(Platform::Mac), None);
            assert_eq!(menu_bar(Platform::Windows).as_deref(), Some("Alt"));
            assert_eq!(menu_bar(Platform::Mac), None);
        });
    }

    #[test]
    fn namplivi_takes_f4_and_alt_up_or_down_on_a_windows_list_and_no_chord_on_a_mac_list() {
        let chord = |text: &str| Chord::parse(text).expect("a chord");
        assert_eq!(
            list_openers(Platform::Windows),
            vec![chord("F4"), chord("Alt+Down"), chord("Alt+Up")]
        );
        assert_eq!(list_openers(Platform::Mac), Vec::<Chord>::new());
    }
}
