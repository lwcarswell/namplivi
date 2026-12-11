//! The tuner, from Chooner: its settings, kept in the settings file, and what it says. The engine
//! detects the pitch, locks the nearest note and plays the tone (`engine/tuner.h`); the
//! application turns it on and off, sends it these settings, and says each note locked when the
//! speech is on.

use crate::settings::Settings;
use crate::text::{fill, t};

/// The waveform of the tuner's tone, in the engine's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wave {
    Square,
    Sawtooth,
    Sine,
    Triangle,
}

impl Wave {
    pub const ALL: [Wave; 4] = [Wave::Square, Wave::Sawtooth, Wave::Sine, Wave::Triangle];

    /// Its number in `NampliviTunerSettings`.
    pub fn index(self) -> u32 {
        match self {
            Wave::Square => 0,
            Wave::Sawtooth => 1,
            Wave::Sine => 2,
            Wave::Triangle => 3,
        }
    }

    /// Its word in the settings file.
    fn word(self) -> &'static str {
        match self {
            Wave::Square => "square",
            Wave::Sawtooth => "sawtooth",
            Wave::Sine => "sine",
            Wave::Triangle => "triangle",
        }
    }

    pub fn name(self) -> String {
        match self {
            Wave::Square => t("Square"),
            Wave::Sawtooth => t("Sawtooth"),
            Wave::Sine => t("Sine"),
            Wave::Triangle => t("Triangle"),
        }
    }
}

/// A number setting's limits, its default and its step, as the engine takes them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Range {
    pub min: f64,
    pub max: f64,
    pub default: f64,
    pub step: f64,
}

impl Range {
    pub fn clamp(self, value: f64) -> f64 {
        if value.is_finite() {
            value.clamp(self.min, self.max)
        } else {
            self.default
        }
    }
}

pub const REFERENCE_HZ: Range = Range {
    min: 400.0,
    max: 480.0,
    default: 440.0,
    step: 0.1,
};
pub const THRESHOLD_CENTS: Range = Range {
    min: 1.0,
    max: 25.0,
    default: 6.0,
    step: 0.1,
};
pub const HYSTERESIS_MS: Range = Range {
    min: 50.0,
    max: 500.0,
    default: 100.0,
    step: 1.0,
};
pub const TONE_DB: Range = Range {
    min: -60.0,
    max: 6.0,
    default: -6.0,
    step: 0.5,
};
pub const BASE_DB: Range = Range {
    min: -60.0,
    max: 0.0,
    default: -12.0,
    step: 0.5,
};
pub const OCTAVE_ONE_DB: Range = Range {
    min: -60.0,
    max: 0.0,
    default: -8.0,
    step: 0.5,
};
pub const OCTAVE_TWO_DB: Range = Range {
    min: -60.0,
    max: 0.0,
    default: -6.0,
    step: 0.5,
};

/// The tuner's settings. By default its tone is heard over the chain, 6 dB down, and it says
/// nothing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TunerSettings {
    /// Each note locked is said.
    pub speech: bool,
    /// The dry input is heard under the tone in place of the chain.
    pub bypass_chain: bool,
    pub wave: Wave,
    pub reference_hz: f64,
    /// How close a note must be to count as in tune, where the second octave is heard whole.
    pub threshold_cents: f64,
    /// How long a new note must hold before it is locked.
    pub hysteresis_ms: f64,
    pub tone_db: f64,
    pub base_db: f64,
    pub octave_one_db: f64,
    pub octave_two_db: f64,
}

impl Default for TunerSettings {
    fn default() -> Self {
        TunerSettings {
            speech: false,
            bypass_chain: false,
            wave: Wave::Sawtooth,
            reference_hz: REFERENCE_HZ.default,
            threshold_cents: THRESHOLD_CENTS.default,
            hysteresis_ms: HYSTERESIS_MS.default,
            tone_db: TONE_DB.default,
            base_db: BASE_DB.default,
            octave_one_db: OCTAVE_ONE_DB.default,
            octave_two_db: OCTAVE_TWO_DB.default,
        }
    }
}

const SPEECH: &str = "tuner.speech";
const BYPASS: &str = "tuner.bypass_chain";
const WAVE: &str = "tuner.wave";
const NUMBERS: [(&str, Range); 7] = [
    ("tuner.reference_hz", REFERENCE_HZ),
    ("tuner.threshold_cents", THRESHOLD_CENTS),
    ("tuner.hysteresis_ms", HYSTERESIS_MS),
    ("tuner.tone_db", TONE_DB),
    ("tuner.base_db", BASE_DB),
    ("tuner.octave_one_db", OCTAVE_ONE_DB),
    ("tuner.octave_two_db", OCTAVE_TWO_DB),
];

impl TunerSettings {
    /// The settings as `settings` keeps them: a value missing, unreadable or out of its range
    /// takes its default or its nearest limit.
    pub fn read(settings: &Settings) -> TunerSettings {
        let defaults = TunerSettings::default();
        let flag = |key: &str, default: bool| match settings.value(key) {
            Some("on") => true,
            Some("off") => false,
            _ => default,
        };
        let mut read = TunerSettings {
            speech: flag(SPEECH, defaults.speech),
            bypass_chain: flag(BYPASS, defaults.bypass_chain),
            wave: settings
                .value(WAVE)
                .and_then(|w| Wave::ALL.into_iter().find(|wave| wave.word() == w))
                .unwrap_or(defaults.wave),
            ..defaults
        };
        for (i, (key, range)) in NUMBERS.into_iter().enumerate() {
            if let Some(value) = settings.value(key).and_then(|v| v.parse::<f64>().ok()) {
                *read.number_mut(i) = range.clamp(value);
            }
        }
        read
    }

    pub fn write(&self, settings: &mut Settings) {
        let word = |on: bool| if on { "on" } else { "off" };
        settings.set_value(SPEECH, word(self.speech));
        settings.set_value(BYPASS, word(self.bypass_chain));
        settings.set_value(WAVE, self.wave.word());
        let mut copy = *self;
        for (i, (key, range)) in NUMBERS.into_iter().enumerate() {
            let value = range.clamp(*copy.number_mut(i));
            settings.set_value(key, &format!("{value}"));
        }
    }

    fn number_mut(&mut self, i: usize) -> &mut f64 {
        match i {
            0 => &mut self.reference_hz,
            1 => &mut self.threshold_cents,
            2 => &mut self.hysteresis_ms,
            3 => &mut self.tone_db,
            4 => &mut self.base_db,
            5 => &mut self.octave_one_db,
            _ => &mut self.octave_two_db,
        }
    }
}

/// What the tuner's command says.
pub fn switched_text(on: bool, settings: &TunerSettings) -> String {
    match (on, settings.bypass_chain) {
        (true, true) => t("Tuner on, chain bypassed."),
        (true, false) => t("Tuner on."),
        (false, _) => t("Tuner off."),
    }
}

/// A MIDI note's name as it is said: its letter, "sharp" for a black key, and its octave, middle
/// C being C4.
pub fn note_name(note: i32) -> String {
    const LETTERS: [(&str, bool); 12] = [
        ("C", false),
        ("C", true),
        ("D", false),
        ("D", true),
        ("E", false),
        ("F", false),
        ("F", true),
        ("G", false),
        ("G", true),
        ("A", false),
        ("A", true),
        ("B", false),
    ];
    let (letter, sharp) = LETTERS[note.rem_euclid(12) as usize];
    let octave = note.div_euclid(12) - 1;
    let letter = if sharp {
        // TRANSLATORS: A note on a black key, said by the tuner: {0} is its letter, C to B.
        fill(&t("{0} sharp"), &[letter])
    } else {
        letter.to_string()
    };
    format!("{letter} {octave}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::with_locale;

    #[test]
    fn notes_are_named_by_letter_sharp_and_octave() {
        with_locale("en", || {
            assert_eq!(note_name(69), "A 4");
            assert_eq!(note_name(40), "E 2");
            assert_eq!(note_name(60), "C 4");
            assert_eq!(note_name(61), "C sharp 4");
            assert_eq!(note_name(47), "B 2");
            assert_eq!(note_name(11), "B -1");
        });
    }

    #[test]
    fn the_defaults_keep_the_chain_with_the_tone_6_db_down_without_speech() {
        let read = TunerSettings::read(&Settings::default());
        assert_eq!(read, TunerSettings::default());
        assert!(!read.bypass_chain);
        assert_eq!(read.tone_db, -6.0);
        assert!(!read.speech);
        assert_eq!(read.wave, Wave::Sawtooth);
        assert_eq!(read.reference_hz, 440.0);
    }

    #[test]
    fn the_settings_are_written_and_read_back() {
        let chosen = TunerSettings {
            speech: true,
            bypass_chain: false,
            wave: Wave::Sine,
            reference_hz: 432.0,
            threshold_cents: 3.5,
            hysteresis_ms: 250.0,
            tone_db: -6.0,
            base_db: -20.0,
            octave_one_db: -10.5,
            octave_two_db: -3.0,
        };
        let mut settings = Settings::default();
        chosen.write(&mut settings);
        assert_eq!(settings.value("tuner.speech"), Some("on"));
        assert_eq!(settings.value("tuner.wave"), Some("sine"));
        assert_eq!(TunerSettings::read(&settings), chosen);
    }

    #[test]
    fn values_out_of_range_or_unreadable_are_brought_back() {
        let settings = Settings::parse(
            "tuner.reference_hz=1000\ntuner.tone_db=-500\ntuner.hysteresis_ms=soon\ntuner.wave=noise\ntuner.speech=maybe\n",
        );
        let read = TunerSettings::read(&settings);
        assert_eq!(read.reference_hz, 480.0);
        assert_eq!(read.tone_db, -60.0);
        assert_eq!(read.hysteresis_ms, 100.0);
        assert_eq!(read.wave, Wave::Sawtooth);
        assert!(!read.speech);
    }

    #[test]
    fn the_command_says_whether_the_chain_is_bypassed() {
        with_locale("en", || {
            let mut s = TunerSettings::default();
            assert_eq!(switched_text(true, &s), "Tuner on.");
            s.bypass_chain = true;
            assert_eq!(switched_text(true, &s), "Tuner on, chain bypassed.");
            s.bypass_chain = false;
            assert_eq!(switched_text(true, &s), "Tuner on.");
            assert_eq!(switched_text(false, &s), "Tuner off.");
        });
    }
}
