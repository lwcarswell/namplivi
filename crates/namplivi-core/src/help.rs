//! The F1 help: one press says the help of the focused element; two open it, followed by every
//! command with its chords, whether it is available, and what it does.

use std::time::{Duration, Instant};

use crate::chord::Chord;
use crate::commands::{Command, CommandId, Menu, Registry};
use crate::platform::Platform;
use crate::text::{command_help, command_label, fill, plain, t};

/// What a press of F1 comes to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HelpPress {
    /// The help of the focused element, said.
    Say(String),
    /// The help a first press just said, to open with the list of commands.
    Open(String),
}

/// F1 said once, opened twice: a first press says the help at once, without waiting to know
/// whether a second follows; a second press on the same help within the system's double-click
/// time opens it. A pair opens once: a third quick press says the help again. A press on another
/// help, the focus moved, is a first press.
#[derive(Debug, Default)]
pub struct HelpPresses {
    first: Option<(Instant, String)>,
}

impl HelpPresses {
    /// F1 pressed at `at` on an element whose help is `help`, `delay` the double-click time.
    pub fn press(&mut self, at: Instant, delay: Duration, help: String) -> HelpPress {
        match self.first.take() {
            Some((first, said)) if said == help && at.saturating_duration_since(first) <= delay => {
                HelpPress::Open(said)
            }
            _ => {
                self.first = Some((at, help.clone()));
                HelpPress::Say(help)
            }
        }
    }
}

/// What F1 pressed twice opens: `help`, the help of the focused element, then every command.
pub fn help_text(registry: &Registry, help: &str, available: impl Fn(CommandId) -> bool) -> String {
    let mut sections = vec![help.to_string()];
    for command in registry.commands() {
        sections.push(command_entry(
            command,
            available(command.id),
            registry.platform(),
        ));
    }
    sections.join("\n\n")
}

/// The help of the block `name`, of the type `kind`: what it is, then the keys that act on it
/// now, from the registry: the block's menu, the edits of the block itself, and its bypass.
pub fn block_help(
    registry: &Registry,
    name: &str,
    kind: &str,
    available: impl Fn(CommandId) -> bool,
) -> String {
    let on_the_block = |command: &&Command| {
        command.menu == Some(Menu::Block)
            || matches!(
                command.id,
                CommandId::Bypass
                    | CommandId::Cut
                    | CommandId::Copy
                    | CommandId::Duplicate
                    | CommandId::Delete
                    | CommandId::Rename
            )
    };
    let keys: Vec<String> = registry
        .commands()
        .iter()
        .filter(on_the_block)
        .filter(|command| available(command.id))
        .filter_map(|command| {
            let chord = command.chord?;
            Some(format!(
                "{} — {}",
                plain(&command_label(command.id)),
                chord.written(registry.platform())
            ))
        })
        .collect();
    let mut help = fill(&t("Block {0}, of type {1}."), &[name, kind]);
    if !keys.is_empty() {
        help.push(' ');
        help.push_str(&fill(&t("Its keys: {0}."), &[&keys.join(", ")]));
    }
    help
}

/// What the help says of one command: its name, its chords, whether it is available, what it
/// does. The palette's help mode shows the same text.
pub fn command_entry(command: &Command, available: bool, platform: Platform) -> String {
    let mut entry = plain(&command_label(command.id));
    let everywhere = |chord: Chord| {
        fill(
            &t("{0}, also outside the window"),
            &[&chord.written(platform)],
        )
    };
    let system = command.other_system_chord();
    if let Some(chord) = command.chord {
        entry.push_str(" — ");
        if command.system == Some(chord) {
            entry.push_str(&everywhere(chord));
        } else {
            entry.push_str(&chord.written(platform));
        }
        for alias in &command.aliases {
            entry.push_str(" / ");
            entry.push_str(&alias.written(platform));
        }
    }
    if let Some(system) = system {
        entry.push_str(if command.chord.is_some() {
            " / "
        } else {
            " — "
        });
        entry.push_str(&everywhere(system));
    }
    entry.push_str(". ");
    entry.push_str(&if available {
        t("Available.")
    } else {
        t("Unavailable.")
    });
    entry.push(' ');
    entry.push_str(&command_help(command.id, platform));
    entry
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::Platform;

    const DELAY: Duration = Duration::from_millis(500);

    fn after(start: Instant, ms: u64) -> Instant {
        start + Duration::from_millis(ms)
    }

    fn say(text: &str) -> HelpPress {
        HelpPress::Say(text.into())
    }

    #[test]
    fn one_press_says_the_help() {
        let mut presses = HelpPresses::default();
        assert_eq!(
            presses.press(Instant::now(), DELAY, "Gain".into()),
            say("Gain")
        );
    }

    #[test]
    fn a_second_press_on_the_same_help_within_the_delay_opens_it() {
        let mut presses = HelpPresses::default();
        let start = Instant::now();
        presses.press(start, DELAY, "Gain".into());
        assert_eq!(
            presses.press(after(start, 500), DELAY, "Gain".into()),
            HelpPress::Open("Gain".into())
        );
    }

    #[test]
    fn a_second_press_past_the_delay_says_it_again_and_starts_a_pair() {
        let mut presses = HelpPresses::default();
        let start = Instant::now();
        presses.press(start, DELAY, "Gain".into());
        assert_eq!(
            presses.press(after(start, 501), DELAY, "Gain".into()),
            say("Gain")
        );
        assert_eq!(
            presses.press(after(start, 800), DELAY, "Gain".into()),
            HelpPress::Open("Gain".into())
        );
    }

    #[test]
    fn a_third_quick_press_says_the_help_without_opening() {
        let mut presses = HelpPresses::default();
        let start = Instant::now();
        presses.press(start, DELAY, "Gain".into());
        presses.press(after(start, 200), DELAY, "Gain".into());
        assert_eq!(
            presses.press(after(start, 400), DELAY, "Gain".into()),
            say("Gain")
        );
    }

    #[test]
    fn a_press_on_another_help_is_said_and_starts_a_pair() {
        let mut presses = HelpPresses::default();
        let start = Instant::now();
        presses.press(start, DELAY, "Gain".into());
        assert_eq!(
            presses.press(after(start, 100), DELAY, "Mix".into()),
            say("Mix")
        );
        assert_eq!(
            presses.press(after(start, 300), DELAY, "Mix".into()),
            HelpPress::Open("Mix".into())
        );
    }

    /// Space bypasses, Alt+Up moves, Delete removes; Ctrl+Z acts on the chain, not on the block.
    #[test]
    fn a_block_says_its_type_then_the_keys_that_act_on_it_now() {
        let registry = Registry::standard(2, Platform::Windows);
        let help = with_locale("fr", || {
            block_help(&registry, "ampli", "NAM", |id| id != CommandId::MoveDown)
        });
        assert!(
            help.starts_with("Bloc ampli, de type NAM. Ses touches : "),
            "{help}"
        );
        for key in [
            "Contourner / réactiver — Espace",
            "Déplacer vers le haut — Alt+haut",
            "Supprimer — Suppr",
        ] {
            assert!(help.contains(key), "{key} in {help}");
        }
        assert!(!help.contains("Déplacer vers le bas"), "{help}");
        assert!(!help.contains("Ctrl+Z"), "{help}");
    }

    use crate::commands::Scope;
    use crate::text::with_locale;

    #[test]
    fn the_opened_help_starts_with_the_element_then_each_command_with_its_chords_and_availability()
    {
        let registry = Registry::new(
            vec![
                Command::new(CommandId::Help, Menu::Help, Scope::Everywhere)
                    .chord("F1")
                    .alias("Shift+F1"),
                Command::new(CommandId::Exit, Menu::File, Scope::Everywhere),
            ],
            Platform::Windows,
        )
        .unwrap();
        let help = with_locale("fr", || {
            help_text(&registry, "Chaîne vide. Tab : la chaîne.", |id| {
                id == CommandId::Help
            })
        });
        assert_eq!(
            help,
            "Chaîne vide. Tab : la chaîne.\n\n\
             Aide clavier — F1 / Maj+F1. Disponible. Afficher les touches et les commandes disponibles là où vous êtes. Texte sélectionnable et copiable.\n\n\
             Quitter. Indisponible. Fermer Namplivi."
        );
    }

    #[test]
    fn the_emergency_mute_writes_its_one_chord_once_and_says_its_delays() {
        let registry = Registry::standard(2, Platform::Windows);
        let help = with_locale("fr", || help_text(&registry, "", |_| true));
        assert!(
            help.contains(
                "Coupure d’urgence — Ctrl+Maj+Espace, aussi hors de la fenêtre. Disponible. \
                 Couper tout de suite, sans fondu, le son de l’onglet local et de chaque instance \
                 du plugin reliée à Namplivi, depuis Namplivi ou depuis n’importe quelle \
                 application. Utilisée de nouveau moins d’une seconde et demie après la dernière \
                 fois, elle ne peut que couper. Ensuite, elle rend le son. Pendant trois dixièmes \
                 de seconde après le retour du son, elle ne fait rien. La maintenir enfoncée revient \
                 à l’utiliser encore et encore. F5 rend aussi le son, à l’onglet local et à chaque \
                 instance reliée."
            ),
            "{help}"
        );
        // Space alone bypasses a block, outside the menu bar.
        assert!(
            help.contains("Contourner / réactiver — Espace. Disponible. "),
            "{help}"
        );
    }

    #[test]
    fn every_command_of_the_registry_is_in_the_help() {
        let registry = Registry::standard(2, Platform::Windows);
        for language in ["en", "fr"] {
            with_locale(language, || {
                let help = help_text(&registry, "", |_| true);
                for command in registry.commands() {
                    assert!(
                        help.contains(&plain(&command_label(command.id))),
                        "{language}: {:?}",
                        command.id
                    );
                }
            });
        }
    }

    /// Whether `text` holds the word Ctrl or Alt, alone or in a chord.
    fn says_ctrl_or_alt(text: &str) -> bool {
        text.split(|c: char| !c.is_alphanumeric())
            .any(|word| word == "Ctrl" || word == "Alt")
    }

    #[test]
    fn on_a_mac_the_help_names_the_keys_as_apple_does_and_never_says_ctrl_nor_alt() {
        let mac = Registry::standard(2, Platform::Mac);
        for locale in ["en", "fr"] {
            let (help, block) = with_locale(locale, || {
                (
                    help_text(&mac, "", |_| true),
                    block_help(&mac, "ampli", "NAM", |_| true),
                )
            });
            assert!(!says_ctrl_or_alt(&help), "{locale}: {help}");
            assert!(!says_ctrl_or_alt(&block), "{locale}: {block}");
        }
        let (redo, mute) = with_locale("fr", || {
            (
                command_entry(mac.get(CommandId::Redo), true, Platform::Mac),
                command_entry(mac.get(CommandId::EmergencyMute), true, Platform::Mac),
            )
        });
        assert!(redo.contains(" — Maj + Commande + Z. "), "{redo}");
        assert!(
            mute.contains(" — Contrôle + Maj + Barre d’espace, aussi hors de la fenêtre. "),
            "{mute}"
        );
        let windows = Registry::standard(2, Platform::Windows);
        let redo = with_locale("fr", || {
            command_entry(windows.get(CommandId::Redo), true, Platform::Windows)
        });
        assert!(redo.contains(" — Ctrl+Y. "), "{redo}");
    }
}
