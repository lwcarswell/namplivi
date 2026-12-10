//! What the loaded engine says it can play (`namplivi_features`, `engine/api.h`). A command
//! that adds a block the engine cannot play is unavailable.

pub use crate::block_types::added_processor;
use crate::chain::Processor;
use crate::commands::CommandId;

/// The engine's feature bits, as `api.h` numbers them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Features(pub u32);

impl Features {
    pub const DELAY: u32 = 64;
    pub const REVERB: u32 = 128;
    pub const COMPRESSOR: u32 = 256;
    pub const NOISE_GATE: u32 = 1024;
    pub const PEDAL_COMPRESSOR: u32 = 2048;
    pub const CONVOLUTION: u32 = 4096;
    pub const MODULATION: u32 = 32768;

    /// Whether the engine plays blocks of the kind `processor`. NAM and gain blocks need no
    /// feature; a compressor needs both of its types', which the engine plays as two processors.
    pub fn plays(self, processor: Processor) -> bool {
        let bits = match processor {
            Processor::Nam | Processor::Gain => return true,
            Processor::Delay => Features::DELAY,
            Processor::Reverb => Features::REVERB,
            Processor::Modulation => Features::MODULATION,
            Processor::Compressor => Features::COMPRESSOR | Features::PEDAL_COMPRESSOR,
            Processor::NoiseGate => Features::NOISE_GATE,
            Processor::Convolution => Features::CONVOLUTION,
        };
        self.0 & bits == bits
    }

    /// Whether `command` may run with this engine: a command adding an effect needs the
    /// engine's feature for it; every other command is the session's to decide.
    pub fn permits(self, command: CommandId) -> bool {
        added_processor(command).is_none_or(|p| self.plays(p))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_effect_command_needs_the_engines_feature_for_it() {
        let none = Features(0);
        for command in [
            CommandId::AddDelay,
            CommandId::AddReverb,
            CommandId::AddCompressor,
            CommandId::AddNoiseGate,
            CommandId::AddConvolution,
        ] {
            assert!(!none.permits(command), "{command:?}");
        }
        for command in [CommandId::Add, CommandId::AddGain, CommandId::Undo] {
            assert!(none.permits(command), "{command:?}");
        }
        // The bits of api.h: delay 64, reverb 128, compressor 256, noise gate 1024, pedal
        // compressor 2048.
        let delay_only = Features(64);
        assert!(delay_only.permits(CommandId::AddDelay));
        assert!(!delay_only.permits(CommandId::AddReverb));
        assert!(Features(128).permits(CommandId::AddReverb));
        // A compressor plays as the engine's compressor or its pedal compressor, by its type.
        assert!(Features(256 | 2048).permits(CommandId::AddCompressor));
        assert!(!Features(256).permits(CommandId::AddCompressor));
        assert!(!Features(2048).permits(CommandId::AddCompressor));
        assert!(!Features(1 | 2 | 4 | 8 | 16 | 32).permits(CommandId::AddCompressor));
        assert!(Features(1024).permits(CommandId::AddNoiseGate));
        assert!(!Features(1 | 256).permits(CommandId::AddNoiseGate));
        // A convolution has its own bit, 4096: an engine with the NAM block's IR alone (8)
        // cannot play it.
        assert!(Features(4096).permits(CommandId::AddConvolution));
        assert!(!Features(8).permits(CommandId::AddConvolution));
    }

    #[test]
    fn each_add_command_names_the_kind_it_adds() {
        assert_eq!(added_processor(CommandId::Add), Some(Processor::Nam));
        assert_eq!(added_processor(CommandId::AddGain), Some(Processor::Gain));
        assert_eq!(added_processor(CommandId::AddDelay), Some(Processor::Delay));
        assert_eq!(
            added_processor(CommandId::AddReverb),
            Some(Processor::Reverb)
        );
        assert_eq!(
            added_processor(CommandId::AddCompressor),
            Some(Processor::Compressor)
        );
        assert_eq!(
            added_processor(CommandId::AddNoiseGate),
            Some(Processor::NoiseGate)
        );
        assert_eq!(added_processor(CommandId::Paste), None);
    }
}
