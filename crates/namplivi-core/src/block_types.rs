//! The kinds of block the chain can add, described once: the "Type" list of the add dialogs, the
//! command that adds each kind from the menu and the palette, and the name each proposes. A new
//! [`Processor`] must say here how it is added before the code compiles, and then appears in the
//! list and has its command.

use crate::chain::Processor;
use crate::commands::CommandId;
use crate::features::Features;
use crate::text::t;

/// The command that adds a block of the kind `processor`, its type already chosen in the dialog.
pub fn add_command(processor: Processor) -> CommandId {
    match processor {
        Processor::Nam => CommandId::Add,
        Processor::Gain => CommandId::AddGain,
        Processor::Delay => CommandId::AddDelay,
        Processor::Reverb => CommandId::AddReverb,
        Processor::Modulation => CommandId::AddModulation,
        Processor::Compressor => CommandId::AddCompressor,
        Processor::NoiseGate => CommandId::AddNoiseGate,
        Processor::Convolution => CommandId::AddConvolution,
    }
}

/// The kind of block `command` adds, for `Add` and the commands that add an effect; `None` for
/// any other command, `AddParallel` included: its type is chosen in its dialog.
pub fn added_processor(command: CommandId) -> Option<Processor> {
    Processor::ALL
        .into_iter()
        .find(|p| add_command(*p) == command)
}

/// The kind's entry in the "Type" list.
pub fn type_label(processor: Processor) -> String {
    match processor {
        Processor::Nam => t("NAM"),
        Processor::Gain => t("Boost"),
        Processor::Delay => t("Delay"),
        Processor::Reverb => t("Reverb"),
        Processor::Modulation => t("Modulation"),
        Processor::Compressor => t("Compressor"),
        Processor::NoiseGate => t("Noise gate"),
        Processor::Convolution => t("Convolution"),
    }
}

/// The name the add dialog proposes for a new block of the kind `processor`: its type's.
pub fn proposed_name(processor: Processor) -> String {
    type_label(processor)
}

/// The kinds the "Type" list offers, in its order: every kind the chain can add, less those the
/// loaded engine says it cannot play. Before an engine is loaded, nothing is denied.
pub fn addable(features: Option<Features>) -> Vec<Processor> {
    Processor::ALL
        .into_iter()
        .filter(|p| features.is_none_or(|f| f.plays(*p)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::{Menu, Registry};
    use crate::platform::Platform;
    use crate::text::with_locale;

    #[test]
    fn the_type_list_and_the_add_commands_come_from_one_description() {
        let listed = addable(None);
        assert_eq!(
            listed,
            [
                Processor::Nam,
                Processor::Gain,
                Processor::Delay,
                Processor::Reverb,
                Processor::Modulation,
                Processor::Compressor,
                Processor::NoiseGate,
                Processor::Convolution,
            ]
        );
        // Every listed type has its command, which adds that type.
        for processor in &listed {
            assert_eq!(added_processor(add_command(*processor)), Some(*processor));
        }
        // Every command of the Chain menu that adds a block names a listed type, and every
        // listed type has its command in that menu.
        let registry = Registry::standard(1, Platform::Windows);
        let in_menu: Vec<Processor> = registry
            .commands()
            .iter()
            .filter(|c| c.menu == Some(Menu::Chain))
            .filter_map(|c| added_processor(c.id))
            .collect();
        assert_eq!(in_menu, listed);
        assert_eq!(added_processor(CommandId::AddParallel), None);
        assert_eq!(added_processor(CommandId::Paste), None);
    }

    #[test]
    fn each_type_is_listed_and_proposes_the_name_its_command_proposed() {
        with_locale("fr", || {
            let entries: Vec<(String, String)> = addable(None)
                .into_iter()
                .map(|p| (type_label(p), proposed_name(p)))
                .collect();
            let expected = [
                ("NAM", "NAM"),
                ("Boost", "Boost"),
                ("Delay", "Delay"),
                ("Réverbération", "Réverbération"),
                ("Modulation", "Modulation"),
                ("Compresseur", "Compresseur"),
                ("Noise gate", "Noise gate"),
                ("Convolution", "Convolution"),
            ];
            assert_eq!(
                entries,
                expected.map(|(a, b)| (a.to_string(), b.to_string()))
            );
        });
    }

    #[test]
    fn a_type_the_engine_cannot_play_is_not_offered() {
        // The bits of api.h: reverb 128, noise gate 1024.
        assert_eq!(
            addable(Some(Features(128 | 1024))),
            [
                Processor::Nam,
                Processor::Gain,
                Processor::Reverb,
                Processor::NoiseGate,
            ]
        );
    }
}
