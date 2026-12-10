//! Where a key pressed in the application goes, decided before the menu bar or the focused
//! control sees it: to a command, to the help, to the focused control, or on its way.

use crate::chord::{Chord, Key};
use crate::commands::{CommandId, Registry, Role, Scope};
use crate::platform::Platform;

/// The window a key is pressed in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// The main window, with what has the focus there.
    Main(Focus),
    /// Another window of the application that gives a help on F1.
    WithHelp,
    /// Any other window of the application.
    Other,
}

/// What has the focus in the main window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Focus {
    /// A setting of the settings pane; `drafting` while text typed there waits to be accepted.
    Setting { drafting: bool },
    /// Anything else: the chain, the tabs, a button.
    Elsewhere,
}

/// What becomes of a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fate {
    /// It goes on its way: the menu bar's shortcuts, then the focused control.
    Pass,
    /// The command runs; nothing else receives the key.
    Run(CommandId),
    /// The help's chord, F1: the help of what has the focus, in the window it is pressed in.
    Help,
    /// The focused control receives it as one of its own keys, past the menu bar's shortcuts.
    ToControl,
}

/// The keys a text field moves its caret and selection with, alone or with modifiers.
pub const EDITING_KEYS: [Key; 8] = [
    Key::Left,
    Key::Right,
    Key::Up,
    Key::Down,
    Key::Home,
    Key::End,
    Key::PageUp,
    Key::PageDown,
];

/// What becomes of `chord` pressed in `place`, on the registry's platform.
///
/// On Windows, the menu bar's accelerators belong to the main window, a text field keeps its
/// editing chords from them, and a chain command's chord pressed in a setting does nothing (its
/// menu event is ignored while the chord is held): only the keys a field moves with need sending
/// past the accelerators, and only the chords outside the menu bar need answering here.
///
/// On a Mac, the menu bar answers its shortcuts in every window, from a text field too, and
/// never one without a modifier: every chord of a command is answered here, and a key that
/// belongs to the focused control is sent to it.
pub fn fate(registry: &Registry, chord: Chord, place: Place) -> Fate {
    // The help's chord gives the help of every window that has one, not only the main window's.
    if registry
        .find_chord(chord)
        .is_some_and(|command| command.id == CommandId::Help)
    {
        return match place {
            Place::Main(_) | Place::WithHelp => Fate::Help,
            Place::Other => Fate::Pass,
        };
    }
    match registry.platform() {
        Platform::Windows => windows_fate(registry, chord, place),
        Platform::Mac => mac_fate(registry, chord, place),
    }
}

fn windows_fate(registry: &Registry, chord: Chord, place: Place) -> Fate {
    let Place::Main(focus) = place else {
        return Fate::Pass;
    };
    if let Some(command) = registry.find_chord(chord)
        && command.menu.is_some()
        && EDITING_KEYS.contains(&chord.key)
        && typing_takes(registry, command.id, focus)
    {
        return Fate::ToControl;
    }
    match registry.unlisted_chord(chord) {
        Some(command) if command.scope == Scope::Everywhere => Fate::Run(command.id),
        _ => Fate::Pass,
    }
}

fn mac_fate(registry: &Registry, chord: Chord, place: Place) -> Fate {
    let Some(command) = registry.find_chord(chord) else {
        return if text_action(chord, Platform::Mac).is_some() {
            Fate::ToControl
        } else {
            Fate::Pass
        };
    };
    let Place::Main(focus) = place else {
        // Quit stays the system's, which closes the main window and so answers the dialog first.
        return if command.role == Some(Role::Quit) {
            Fate::Pass
        } else {
            Fate::ToControl
        };
    };
    if typing_takes(registry, command.id, focus) {
        Fate::ToControl
    } else if command.menu.is_none() && command.scope == Scope::Chain {
        // Space, the bypass: the chain answers it itself.
        Fate::Pass
    } else {
        Fate::Run(command.id)
    }
}

/// Whether a setting has the focus and keeps `id`'s chord from the chain: a chain command does
/// nothing from there, except Undo and Redo, which undo a parameter's step while no text waits
/// to be accepted.
pub fn typing_takes(registry: &Registry, id: CommandId, focus: Focus) -> bool {
    let Focus::Setting { drafting } = focus else {
        return false;
    };
    if registry.get(id).scope == Scope::Everywhere {
        return false;
    }
    let parameter_step = matches!(id, CommandId::Undo | CommandId::Redo) && !drafting;
    !parameter_step
}

/// What a text field does with a chord of its own that, on a Mac, only an Edit menu would
/// otherwise send it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextAction {
    SelectAll,
    Cut,
    Copy,
    Paste,
    Undo,
    Redo,
}

/// The text field's action of `chord` on `platform`, if it is one. On Windows the field takes
/// these keys itself.
pub fn text_action(chord: Chord, platform: Platform) -> Option<TextAction> {
    if platform != Platform::Mac || !chord.ctrl || chord.alt || chord.mac_control {
        return None;
    }
    match (chord.key, chord.shift) {
        (Key::Char('A'), false) => Some(TextAction::SelectAll),
        (Key::Char('X'), false) => Some(TextAction::Cut),
        (Key::Char('C'), false) => Some(TextAction::Copy),
        (Key::Char('V'), false) => Some(TextAction::Paste),
        (Key::Char('Z'), false) => Some(TextAction::Undo),
        (Key::Char('Z'), true) => Some(TextAction::Redo),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chord(written: &str) -> Chord {
        Chord::parse(written).unwrap()
    }

    const FIELD: Place = Place::Main(Focus::Setting { drafting: false });
    const CHAIN: Place = Place::Main(Focus::Elsewhere);

    #[test]
    fn on_a_mac_command_v_pastes_text_in_a_setting_and_a_block_in_the_chain() {
        let mac = Registry::standard(2, Platform::Mac);
        assert_eq!(fate(&mac, chord("Ctrl+V"), FIELD), Fate::ToControl);
        assert_eq!(
            fate(&mac, chord("Ctrl+V"), CHAIN),
            Fate::Run(CommandId::Paste)
        );
    }

    #[test]
    fn on_windows_the_fates_stay_those_of_the_keyboard_hook() {
        let windows = Registry::standard(2, Platform::Windows);
        // The field keeps its own editing chords from the accelerators.
        assert_eq!(fate(&windows, chord("Ctrl+V"), FIELD), Fate::Pass);
        assert_eq!(fate(&windows, chord("Ctrl+V"), CHAIN), Fate::Pass);
        assert_eq!(
            fate(&windows, chord("Ctrl+Shift+Left"), FIELD),
            Fate::ToControl
        );
        assert_eq!(fate(&windows, chord("Ctrl+Shift+Left"), CHAIN), Fate::Pass);
        assert_eq!(fate(&windows, chord("F2"), FIELD), Fate::Pass);
        for place in [FIELD, CHAIN] {
            assert_eq!(
                fate(&windows, chord("Ctrl+Tab"), place),
                Fate::Run(CommandId::NextTab)
            );
            assert_eq!(
                fate(&windows, chord("Ctrl+F4"), place),
                Fate::Run(CommandId::CloseTab)
            );
        }
        assert_eq!(fate(&windows, chord("Ctrl+Tab"), Place::Other), Fate::Pass);
        assert_eq!(fate(&windows, chord("Space"), CHAIN), Fate::Pass);
    }

    #[test]
    fn on_a_mac_the_tab_chords_change_the_tab_from_the_chain_and_from_a_setting() {
        let mac = Registry::standard(2, Platform::Mac);
        for place in [FIELD, CHAIN] {
            for (written, id) in [
                ("RawCtrl+Tab", CommandId::NextTab),
                ("Ctrl+Shift+]", CommandId::NextTab),
                ("RawCtrl+Shift+Tab", CommandId::PreviousTab),
                ("Ctrl+Shift+[", CommandId::PreviousTab),
                ("Ctrl+1", CommandId::GoToTab(1)),
                ("Ctrl+W", CommandId::CloseTab),
            ] {
                assert_eq!(
                    fate(&mac, chord(written), place),
                    Fate::Run(id),
                    "{written}"
                );
            }
        }
    }

    #[test]
    fn a_function_key_answers_within_the_scope_of_its_command_on_both_systems() {
        let mac = Registry::standard(2, Platform::Mac);
        assert_eq!(fate(&mac, chord("F2"), FIELD), Fate::ToControl);
        assert_eq!(fate(&mac, chord("F2"), CHAIN), Fate::Run(CommandId::Rename));
        assert_eq!(
            fate(&mac, chord("F5"), FIELD),
            Fate::Run(CommandId::AudioToggle)
        );
        // Windows: F2's menu event is ignored while the key is held in a setting.
        let windows = Registry::standard(2, Platform::Windows);
        assert!(typing_takes(
            &windows,
            CommandId::Rename,
            Focus::Setting { drafting: false }
        ));
        assert!(!typing_takes(
            &windows,
            CommandId::AudioToggle,
            Focus::Setting { drafting: false }
        ));
    }

    #[test]
    fn f1_gives_the_help_in_every_window_that_has_one_on_both_systems() {
        for platform in [Platform::Windows, Platform::Mac] {
            let registry = Registry::standard(2, platform);
            for place in [FIELD, CHAIN, Place::WithHelp] {
                assert_eq!(fate(&registry, chord("F1"), place), Fate::Help);
            }
            assert_eq!(fate(&registry, chord("F1"), Place::Other), Fate::Pass);
        }
    }

    #[test]
    fn the_help_answers_the_chord_the_registry_gives_it() {
        use crate::commands::{Command, Menu};
        for platform in [Platform::Windows, Platform::Mac] {
            let registry = Registry::new(
                vec![Command::new(CommandId::Help, Menu::Help, Scope::Everywhere).chord("F12")],
                platform,
            )
            .unwrap();
            assert_eq!(fate(&registry, chord("F12"), Place::WithHelp), Fate::Help);
            assert_eq!(fate(&registry, chord("F1"), Place::WithHelp), Fate::Pass);
        }
    }

    #[test]
    fn on_a_mac_a_command_chord_pressed_in_another_window_stays_that_windows() {
        let mac = Registry::standard(2, Platform::Mac);
        for place in [Place::WithHelp, Place::Other] {
            // The text of a dialog's field, its own F5 and Control-Shift-Space.
            for written in ["Ctrl+V", "Ctrl+B", "F5", "RawCtrl+Shift+Space", "Ctrl+A"] {
                assert_eq!(
                    fate(&mac, chord(written), place),
                    Fate::ToControl,
                    "{written}"
                );
            }
            assert_eq!(fate(&mac, chord("Ctrl+Q"), place), Fate::Pass);
            assert_eq!(fate(&mac, chord("Ctrl+Shift+K"), place), Fate::Pass);
        }
    }

    #[test]
    fn on_a_mac_undo_in_a_setting_undoes_a_step_until_text_is_typed() {
        let mac = Registry::standard(2, Platform::Mac);
        assert_eq!(
            fate(&mac, chord("Ctrl+Z"), FIELD),
            Fate::Run(CommandId::Undo)
        );
        assert_eq!(
            fate(&mac, chord("Ctrl+Shift+Z"), FIELD),
            Fate::Run(CommandId::Redo)
        );
        let drafting = Place::Main(Focus::Setting { drafting: true });
        assert_eq!(fate(&mac, chord("Ctrl+Z"), drafting), Fate::ToControl);
        assert_eq!(fate(&mac, chord("Ctrl+Shift+Z"), drafting), Fate::ToControl);
    }

    #[test]
    fn on_a_mac_the_chain_keys_reach_their_commands_and_space_stays_the_chains() {
        let mac = Registry::standard(2, Platform::Mac);
        for (written, id) in [
            ("Back", CommandId::Delete),
            ("Ctrl+Back", CommandId::Delete),
            ("Alt+Up", CommandId::MoveUp),
            ("Ctrl+Shift+Down", CommandId::CentrePan),
            ("Ctrl+Shift+Left", CommandId::PanLeft),
            ("Ctrl+Q", CommandId::Exit),
        ] {
            assert_eq!(
                fate(&mac, chord(written), CHAIN),
                Fate::Run(id),
                "{written}"
            );
        }
        assert_eq!(fate(&mac, chord("Space"), CHAIN), Fate::Pass);
        for written in ["Back", "Alt+Up", "Ctrl+Shift+Left", "Space"] {
            assert_eq!(
                fate(&mac, chord(written), FIELD),
                Fate::ToControl,
                "{written}"
            );
        }
        assert_eq!(fate(&mac, chord("Ctrl+Shift+K"), CHAIN), Fate::Pass);
    }

    #[test]
    fn the_text_field_actions_are_the_macs_only() {
        assert_eq!(
            text_action(chord("Ctrl+V"), Platform::Mac),
            Some(TextAction::Paste)
        );
        assert_eq!(
            text_action(chord("Ctrl+Shift+Z"), Platform::Mac),
            Some(TextAction::Redo)
        );
        assert_eq!(text_action(chord("RawCtrl+V"), Platform::Mac), None);
        assert_eq!(text_action(chord("Ctrl+V"), Platform::Windows), None);
    }
}
