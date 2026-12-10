//! Keyboard chords: what a command is bound to, parsed from the written form the menu bar uses
//! (`"Ctrl+Shift+P"`), written for the user the way their system names keys, and which keys
//! belong to the screen reader.

use std::fmt;

use crate::platform::Platform;
use crate::text::{fill, t};

/// A key that can end a chord.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    /// `'A'` to `'Z'` or `'0'` to `'9'`, upper case, or a printable ASCII sign other than `+`.
    Char(char),
    /// F1 to F24.
    F(u8),
    Up,
    Down,
    Left,
    Right,
    Space,
    Enter,
    Escape,
    Tab,
    /// The key that deletes forward: Delete on Windows, Forward Delete on a Mac.
    Delete,
    /// The key that deletes backward: Backspace on Windows, the Mac's Delete key.
    Back,
    Home,
    End,
    PageUp,
    PageDown,
    Insert,
    CapsLock,
    /// Any key of the numeric keypad, digits and operators alike.
    Numpad,
}

/// One chord: modifiers plus a key. `Ctrl` alone is not a chord, so it cannot be written.
///
/// `ctrl` is the modifier wxWidgets calls Ctrl: Ctrl on Windows, Command on a Mac. `mac_control`
/// is the Mac's physical Control key, which wxWidgets calls RawCtrl; Windows has no such
/// separate key, and its registry refuses it. `alt` is Alt on Windows, Option on a Mac.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Chord {
    pub ctrl: bool,
    pub mac_control: bool,
    pub alt: bool,
    pub shift: bool,
    pub key: Key,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChordError {
    Empty,
    UnknownKey(String),
    /// Modifiers only, such as `"Ctrl"`, or a modifier written twice.
    NoKey(String),
}

impl Chord {
    /// Parses `"RawCtrl+Ctrl+Alt+Shift+Key"`; the modifiers may come in any order, case does not
    /// matter.
    pub fn parse(text: &str) -> Result<Self, ChordError> {
        let text = text.trim();
        if text.is_empty() {
            return Err(ChordError::Empty);
        }
        let parts: Vec<&str> = text.split('+').map(str::trim).collect();
        let (last, modifiers) = parts.split_last().expect("split yields at least one part");
        let mut chord = Chord {
            ctrl: false,
            mac_control: false,
            alt: false,
            shift: false,
            key: Key::Space,
        };
        for modifier in modifiers {
            let flag = match modifier.to_ascii_uppercase().as_str() {
                "CTRL" => &mut chord.ctrl,
                "RAWCTRL" => &mut chord.mac_control,
                "ALT" => &mut chord.alt,
                "SHIFT" => &mut chord.shift,
                _ => return Err(ChordError::UnknownKey((*modifier).to_string())),
            };
            if *flag {
                return Err(ChordError::NoKey(text.to_string()));
            }
            *flag = true;
        }
        chord.key = parse_key(last).ok_or_else(|| match last.to_ascii_uppercase().as_str() {
            "CTRL" | "RAWCTRL" | "ALT" | "SHIFT" => ChordError::NoKey(text.to_string()),
            _ => ChordError::UnknownKey((*last).to_string()),
        })?;
        Ok(chord)
    }

    /// Whether the chord takes a key the screen reader needs: Insert, Caps Lock or the keypad.
    pub fn is_reserved_for_screen_reader(&self) -> bool {
        matches!(self.key, Key::Insert | Key::CapsLock | Key::Numpad)
    }

    /// The written form wxWidgets parses after the tab of a menu label, always in English.
    pub fn accelerator(&self) -> String {
        self.accelerator_with_raw_control()
    }

    /// The form spoken and shown to the user on `platform`, with the key names of the interface's
    /// language: `Ctrl+Shift+Z` on Windows; on a Mac, Apple's names in Apple's order (Control,
    /// Option, Shift, Command), joined as the language joins them: `Shift-Command-Z`.
    pub fn written(&self, platform: Platform) -> String {
        match platform {
            Platform::Windows => self.compose(spoken_name),
            Platform::Mac => self.mac_written(),
        }
    }

    fn mac_written(&self) -> String {
        let mut parts: Vec<String> = [
            (self.mac_control, "Control"),
            (self.alt, "Option"),
            (self.shift, "Shift"),
            (self.ctrl, "Command"),
        ]
        .into_iter()
        .filter(|(held, _)| *held)
        .map(|(_, modifier)| mac_modifier_name(modifier))
        .collect();
        parts.push(mac_key_name(self.key));
        // TRANSLATORS: Joins the keys of a Mac shortcut, as Apple writes them in this language:
        // "Shift-Command-Z" in English, "Maj + Commande + Z" in French.
        let join = t("{0}-{1}");
        let mut parts = parts.into_iter();
        let first = parts.next().expect("a chord has a key");
        parts.fold(first, |text, part| fill(&join, &[&text, &part]))
    }

    fn compose(&self, name: impl Fn(Part) -> String) -> String {
        let mut text = String::new();
        for (held, modifier) in [
            (self.ctrl || self.mac_control, Part::Ctrl),
            (self.alt, Part::Alt),
            (self.shift, Part::Shift),
        ] {
            if held {
                text.push_str(&name(modifier));
                text.push('+');
            }
        }
        match self.key {
            Key::Char(c) => text.push(c),
            Key::F(n) => text.push_str(&format!("F{n}")),
            key => text.push_str(&name(Part::Key(key))),
        }
        text
    }

    /// The written form wxWidgets parses after the tab of a menu label, the Mac's Control key
    /// included, which a Windows chord never holds.
    fn accelerator_with_raw_control(&self) -> String {
        if self.mac_control {
            let rest = Chord {
                mac_control: false,
                ..*self
            };
            format!("RawCtrl+{}", rest.compose(english_name))
        } else {
            self.compose(english_name)
        }
    }
}

/// The name Apple gives a modifier, `"Control"`, `"Option"`, `"Shift"` or `"Command"`, in the
/// interface's language.
fn mac_modifier_name(modifier: &str) -> String {
    match modifier {
        "Control" => t("Control"),
        "Option" => t("Option"),
        "Shift" => t("Shift"),
        _ => t("Command"),
    }
}

/// The name Apple gives a key, in the interface's language. Where Apple's English name is the
/// one Windows uses, the string is shared.
fn mac_key_name(key: Key) -> String {
    match key {
        Key::Char(',') => t("Comma"),
        Key::Char('[') => t("Left Bracket"),
        Key::Char(']') => t("Right Bracket"),
        Key::Char(c) => c.to_string(),
        Key::F(n) => format!("F{n}"),
        Key::Up => t("Up Arrow"),
        Key::Down => t("Down Arrow"),
        Key::Left => t("Left Arrow"),
        Key::Right => t("Right Arrow"),
        Key::Space => t("Space bar"),
        Key::Enter => t("Return"),
        Key::Delete => t("Forward Delete"),
        // The key Windows calls Backspace is labelled Delete on a Mac.
        Key::Back => t("Delete"),
        key => spoken_name(Part::Key(key)),
    }
}

impl fmt::Display for Chord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.accelerator())
    }
}

fn parse_key(text: &str) -> Option<Key> {
    let upper = text.to_ascii_uppercase();
    let mut chars = upper.chars();
    if let (Some(c), None) = (chars.next(), chars.next())
        && (c.is_ascii_alphanumeric() || (c.is_ascii_punctuation() && c != '+'))
    {
        return Some(Key::Char(c));
    }
    if let Some(n) = upper.strip_prefix('F').and_then(|n| n.parse::<u8>().ok())
        && (1..=24).contains(&n)
    {
        return Some(Key::F(n));
    }
    Some(match upper.as_str() {
        "UP" => Key::Up,
        "DOWN" => Key::Down,
        "LEFT" => Key::Left,
        "RIGHT" => Key::Right,
        "SPACE" => Key::Space,
        "ENTER" | "RETURN" => Key::Enter,
        "ESCAPE" | "ESC" => Key::Escape,
        "TAB" => Key::Tab,
        "DELETE" | "DEL" => Key::Delete,
        "BACK" | "BACKSPACE" => Key::Back,
        "HOME" => Key::Home,
        "END" => Key::End,
        "PAGEUP" | "PGUP" => Key::PageUp,
        "PAGEDOWN" | "PGDN" => Key::PageDown,
        "INSERT" | "INS" => Key::Insert,
        "CAPSLOCK" | "CAPITAL" => Key::CapsLock,
        _ if upper.starts_with("NUM") || upper.starts_with("KP_") => Key::Numpad,
        "MULTIPLY" | "DIVIDE" | "ADD" | "SUBTRACT" | "DECIMAL" | "SEPARATOR" => Key::Numpad,
        _ => return None,
    })
}

/// A modifier or a named key, as a chord writes it.
#[derive(Clone, Copy)]
enum Part {
    Ctrl,
    Alt,
    Shift,
    Key(Key),
}

/// The names wxWidgets understands in a menu label. `CapsLock` and `Numpad` are not among
/// them: the command registry refuses those keys, which the screen reader needs.
fn english_name(part: Part) -> String {
    match part {
        Part::Ctrl => "Ctrl",
        Part::Alt => "Alt",
        Part::Shift => "Shift",
        Part::Key(Key::Up) => "Up",
        Part::Key(Key::Down) => "Down",
        Part::Key(Key::Left) => "Left",
        Part::Key(Key::Right) => "Right",
        Part::Key(Key::Space) => "Space",
        Part::Key(Key::Enter) => "Enter",
        Part::Key(Key::Escape) => "Escape",
        Part::Key(Key::Tab) => "Tab",
        Part::Key(Key::Delete) => "Delete",
        Part::Key(Key::Back) => "Back",
        Part::Key(Key::Home) => "Home",
        Part::Key(Key::End) => "End",
        Part::Key(Key::PageUp) => "PageUp",
        Part::Key(Key::PageDown) => "PageDown",
        Part::Key(Key::Insert) => "Insert",
        Part::Key(Key::CapsLock) => "CapsLock",
        Part::Key(Key::Numpad) => "Numpad",
        Part::Key(Key::Char(_) | Key::F(_)) => unreachable!("written without a name"),
    }
    .to_string()
}

/// Declares [`NAMED_KEYS`] from one list, beside a match that must cover every [`Key`] with that
/// list and the keys written without a name: a new key fails to compile until it joins one or the
/// other.
macro_rules! named_keys {
    ($($key:ident),+ $(,)?) => {
        /// The keys a chord writes by name.
        const NAMED_KEYS: &[Key] = &[$(Key::$key),+];

        const _: fn(Key) = |key| match key {
            $(Key::$key)|+ => {}
            Key::Char(_) | Key::F(_) => {}
        };
    };
}

named_keys!(
    Up, Down, Left, Right, Space, Enter, Escape, Tab, Delete, Back, Home, End, PageUp, PageDown,
    Insert, CapsLock, Numpad,
);

/// Each name wxWidgets writes in a menu item's accelerator text, as the msgid it translates under
/// the context `"keyboard key"` of its catalogue `wxstd`, paired with the name a chord writes for
/// the same modifier or key in the interface's language. wxWidgets rewrites the text after a menu
/// label's tab with these translations; the build script gives them Namplivi's names, so that the
/// menu writes a chord as [`Chord::written`] does.
///
/// Two cases still differ, and the test of the running application that reads every menu label
/// fails as soon as a menu shortcut meets either. wxWidgets writes the modifiers in the order Ctrl,
/// Shift, Alt, where a chord writes Ctrl, Alt, Shift, so a chord holding both Alt and Shift reads
/// otherwise in the menu. In English no catalogue is staged, so the menu keeps wxWidgets' English
/// names: `Esc` where a chord writes `Escape`.
pub fn wx_key_names() -> Vec<(&'static str, String)> {
    [Part::Ctrl, Part::Alt, Part::Shift]
        .into_iter()
        .chain(NAMED_KEYS.iter().copied().map(Part::Key))
        .filter_map(|part| Some((wx_name(part)?, spoken_name(part))))
        .collect()
}

/// The name wxWidgets writes for a key code: the first entry of its key table for that code, its
/// display name when it has one. Not always the name a chord writes in English: `Esc`, not
/// `Escape`. The keypad has one name per key and none for them all.
fn wx_name(part: Part) -> Option<&'static str> {
    Some(match part {
        Part::Ctrl => "Ctrl",
        Part::Alt => "Alt",
        Part::Shift => "Shift",
        Part::Key(Key::Up) => "Up",
        Part::Key(Key::Down) => "Down",
        Part::Key(Key::Left) => "Left",
        Part::Key(Key::Right) => "Right",
        Part::Key(Key::Space) => "Space",
        Part::Key(Key::Enter) => "Enter",
        Part::Key(Key::Escape) => "Esc",
        Part::Key(Key::Tab) => "Tab",
        Part::Key(Key::Delete) => "Delete",
        Part::Key(Key::Back) => "Back",
        Part::Key(Key::Home) => "Home",
        Part::Key(Key::End) => "End",
        Part::Key(Key::PageUp) => "Page Up",
        Part::Key(Key::PageDown) => "Page Down",
        Part::Key(Key::Insert) => "Insert",
        Part::Key(Key::CapsLock) => "Capital",
        Part::Key(Key::Numpad | Key::Char(_) | Key::F(_)) => return None,
    })
}

fn spoken_name(part: Part) -> String {
    match part {
        Part::Ctrl => t("Ctrl"),
        Part::Alt => t("Alt"),
        Part::Shift => t("Shift"),
        Part::Key(Key::Up) => t("Up"),
        Part::Key(Key::Down) => t("Down"),
        Part::Key(Key::Left) => t("Left"),
        Part::Key(Key::Right) => t("Right"),
        Part::Key(Key::Space) => t("Space"),
        Part::Key(Key::Enter) => t("Enter"),
        Part::Key(Key::Escape) => t("Escape"),
        Part::Key(Key::Tab) => t("Tab"),
        Part::Key(Key::Delete) => t("Delete"),
        Part::Key(Key::Back) => t("Backspace"),
        Part::Key(Key::Home) => t("Home"),
        Part::Key(Key::End) => t("End"),
        Part::Key(Key::PageUp) => t("Page Up"),
        Part::Key(Key::PageDown) => t("Page Down"),
        Part::Key(Key::Insert) => t("Insert"),
        Part::Key(Key::CapsLock) => t("Caps Lock"),
        Part::Key(Key::Numpad) => t("numeric keypad"),
        Part::Key(Key::Char(_) | Key::F(_)) => unreachable!("written without a name"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chord(text: &str) -> Chord {
        Chord::parse(text).unwrap()
    }

    #[test]
    fn parses_modifiers_in_any_order_and_any_case() {
        assert_eq!(chord("Ctrl+Shift+P"), chord("shift+CTRL+p"));
        assert_eq!(
            chord("Ctrl+Shift+P"),
            Chord {
                ctrl: true,
                mac_control: false,
                alt: false,
                shift: true,
                key: Key::Char('P')
            }
        );
        assert_eq!(chord("F1").key, Key::F(1));
        assert_eq!(chord("Alt+Up").key, Key::Up);
    }

    #[test]
    fn ctrl_alone_is_not_a_chord() {
        assert_eq!(Chord::parse("Ctrl"), Err(ChordError::NoKey("Ctrl".into())));
        assert_eq!(
            Chord::parse("Ctrl+Ctrl+A"),
            Err(ChordError::NoKey("Ctrl+Ctrl+A".into()))
        );
        assert_eq!(Chord::parse(""), Err(ChordError::Empty));
        assert!(matches!(
            Chord::parse("Ctrl+Banana"),
            Err(ChordError::UnknownKey(_))
        ));
    }

    #[test]
    fn insert_caps_lock_and_the_keypad_belong_to_the_screen_reader() {
        for text in [
            "Insert",
            "Ctrl+Insert",
            "CapsLock",
            "Shift+CapsLock",
            "Numpad5",
            "NumLock",
            "Ctrl+Add",
            "Multiply",
        ] {
            assert!(chord(text).is_reserved_for_screen_reader(), "{text}");
        }
        for text in ["Ctrl+N", "F1", "Alt+Up", "Delete", "Ctrl+Space"] {
            assert!(!chord(text).is_reserved_for_screen_reader(), "{text}");
        }
    }

    #[test]
    fn the_accelerator_is_english_and_the_written_form_follows_the_language() {
        crate::text::with_locale("fr", || {
            assert_eq!(chord("shift+ctrl+p").accelerator(), "Ctrl+Shift+P");
            assert_eq!(
                chord("Ctrl+Shift+P").written(Platform::Windows),
                "Ctrl+Maj+P"
            );
            assert_eq!(chord("Alt+Up").written(Platform::Windows), "Alt+haut");
            assert_eq!(chord("F12").accelerator(), "F12");
        });
        crate::text::with_locale("en", || {
            assert_eq!(
                chord("Ctrl+Shift+P").written(Platform::Windows),
                "Ctrl+Shift+P"
            )
        });
    }

    #[test]
    fn the_macs_control_key_is_a_modifier_of_its_own() {
        let control_m = chord("RawCtrl+M");
        assert!(control_m.mac_control && !control_m.ctrl);
        assert_ne!(control_m, chord("Ctrl+M"));
        assert_eq!(control_m.accelerator(), "RawCtrl+M");
        assert_eq!(
            chord("rawctrl+shift+space").accelerator(),
            "RawCtrl+Shift+Space"
        );
        assert_eq!(
            Chord::parse("RawCtrl"),
            Err(ChordError::NoKey("RawCtrl".into()))
        );
    }

    #[test]
    fn the_macs_keys_and_signs_can_end_a_chord() {
        assert_eq!(chord("Ctrl+Back").key, Key::Back);
        assert_eq!(chord("Ctrl+,").key, Key::Char(','));
        assert_eq!(chord("Ctrl+Shift+]").key, Key::Char(']'));
        assert_eq!(chord("Ctrl+Shift+[").accelerator(), "Ctrl+Shift+[");
        assert_eq!(chord("Back").accelerator(), "Back");
    }

    #[test]
    fn on_a_mac_a_chord_is_written_as_apple_writes_it() {
        let cases = [
            ("Ctrl+Shift+Z", "Shift-Command-Z", "Maj + Commande + Z"),
            ("RawCtrl+M", "Control-M", "Contrôle + M"),
            (
                "RawCtrl+Shift+Space",
                "Control-Shift-Space bar",
                "Contrôle + Maj + Barre d’espace",
            ),
            ("Alt+Up", "Option-Up Arrow", "Option + Flèche vers le haut"),
            ("Ctrl+,", "Command-Comma", "Commande + Virgule"),
            (
                "Ctrl+Shift+]",
                "Shift-Command-Right Bracket",
                "Maj + Commande + Crochet droit",
            ),
            ("Back", "Delete", "Suppr"),
            ("Ctrl+Back", "Command-Delete", "Commande + Suppr"),
            ("Delete", "Forward Delete", "Suppression avant"),
            (
                "RawCtrl+Shift+Tab",
                "Control-Shift-Tab",
                "Contrôle + Maj + Tab",
            ),
            (
                "Ctrl+Shift+Home",
                "Shift-Command-Home",
                "Maj + Commande + Origine",
            ),
            ("F5", "F5", "F5"),
            ("Enter", "Return", "Retour"),
        ];
        for (text, english, french) in cases {
            let chord = chord(text);
            crate::text::with_locale("en", || {
                assert_eq!(chord.written(Platform::Mac), english, "{text}")
            });
            crate::text::with_locale("fr", || {
                assert_eq!(chord.written(Platform::Mac), french, "{text}")
            });
        }
    }

    #[test]
    fn a_mac_chord_never_says_ctrl_nor_alt() {
        for text in ["Ctrl+Alt+Shift+A", "RawCtrl+Alt+F2", "Ctrl+Tab"] {
            for locale in ["en", "fr"] {
                let written =
                    crate::text::with_locale(locale, || chord(text).written(Platform::Mac));
                assert!(
                    !written.contains("Ctrl") && !written.contains("Alt"),
                    "{written}"
                );
            }
        }
    }
}
