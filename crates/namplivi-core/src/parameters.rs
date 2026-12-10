//! The settings of a node: each parameter describes itself once, here — its limits, its fine and
//! coarse steps, its default, its unit and how it is written.
//!
//! A parameter is designated by its node's identifier and its own `id`, which survive moves,
//! saves and undo: never by a position in the pane.

use std::collections::BTreeMap;

use crate::chain::{Node, NodeKind, Processor};
use crate::commands::{CommandId, standard_chord};
use crate::dialog_keys::{self, DialogKey};
use crate::impulse::ImpulseResponseAsset;
use crate::model::decimal;
use crate::platform::Platform;
use crate::text::{fill, t};

pub const GAIN: &str = "gain.db";
pub const BOOST_TYPE: &str = "boost.type";
pub const TONE_BASS: &str = "nam.tone.bass";
pub const TONE_MIDDLE: &str = "nam.tone.middle";
pub const TONE_TREBLE: &str = "nam.tone.treble";
pub const OUTPUT_MODE: &str = "nam.output.mode";
pub const OUTPUT_GAIN: &str = "nam.output.gain.db";
pub const DELAY_TIME: &str = "delay.time.ms";
pub const DELAY_FEEDBACK: &str = "delay.feedback.percent";
pub const DELAY_MIX: &str = "delay.mix.percent";
pub const DELAY_MODE: &str = "delay.mode";
pub const DELAY_WIDTH: &str = "delay.width.percent";
pub const DELAY_RIGHT_FIRST: &str = "delay.right.first";
pub const DELAY_SPREAD: &str = "delay.spread.ms";
pub const DELAY_RIGHT_AHEAD: &str = "delay.right.ahead";
pub const DELAY_PRESET: &str = "delay.preset";
pub const DELAY_SYNC: &str = "delay.sync";
pub const DELAY_DIVISION: &str = "delay.division";
pub const DELAY_TEMPO: &str = "delay.tempo.bpm";
pub const DELAY_LOW_CUT: &str = "delay.lowcut.hz";
pub const DELAY_HIGH_CUT: &str = "delay.highcut.hz";
pub const DELAY_LOW_FREQUENCY: &str = "delay.low.hz";
pub const DELAY_LOW_GAIN: &str = "delay.low.db";
pub const DELAY_MID_FREQUENCY: &str = "delay.mid.hz";
pub const DELAY_MID_GAIN: &str = "delay.mid.db";
pub const DELAY_MID_Q: &str = "delay.mid.q";
pub const DELAY_HIGH_FREQUENCY: &str = "delay.high.hz";
pub const DELAY_HIGH_GAIN: &str = "delay.high.db";
pub const DELAY_MODEL_DRIVE: &str = "delay.model.input.db";
pub const DELAY_MODEL_LEVEL: &str = "delay.model.output.db";
pub const REVERB_DECAY: &str = "reverb.decay.percent";
pub const REVERB_DAMPING: &str = "reverb.damping.percent";
pub const REVERB_MIX: &str = "reverb.mix.percent";
pub const REVERB_TYPE: &str = "reverb.type";
pub const REVERB_WIDTH: &str = "reverb.width.percent";
pub const COMPRESSOR_THRESHOLD: &str = "compressor.threshold.db";
pub const COMPRESSOR_RATIO: &str = "compressor.ratio";
pub const COMPRESSOR_ATTACK: &str = "compressor.attack.ms";
pub const COMPRESSOR_RELEASE: &str = "compressor.release.ms";
pub const COMPRESSOR_OUTPUT_GAIN: &str = "compressor.output.gain.db";
pub const COMPRESSOR_MIX: &str = "compressor.mix.percent";
pub const COMPRESSOR_PRESET: &str = "compressor.preset";
pub const COMPRESSOR_TYPE: &str = "compressor.type";
pub const GATE_THRESHOLD: &str = "gate.threshold.db";
pub const GATE_RELEASE: &str = "gate.release.ms";
pub const GATE_HOLD: &str = "gate.hold.ms";
pub const GATE_RANGE: &str = "gate.range.db";
pub const PEDAL_SUSTAIN: &str = "pedal.compressor.sustain";
pub const PEDAL_ATTACK: &str = "pedal.compressor.attack";
pub const PEDAL_MIX: &str = "pedal.compressor.mix.percent";
pub const PEDAL_LEVEL: &str = "pedal.compressor.level.db";
pub const CONVOLUTION_LEVEL: &str = "convolution.level.db";
pub const CONVOLUTION_MIX: &str = "convolution.mix.percent";
pub const PAN: &str = "lane.pan";
pub const INVERT: &str = "lane.invert";
pub const MUTE: &str = "lane.mute";
pub const SOLO: &str = "lane.solo";
pub const LANE_DELAY: &str = "lane.delay.ms";
pub const COMPENSATE: &str = "parallel.compensate";

/// The output modes of a NAM block, as the engine numbers them.
pub const RAW: f64 = 0.0;
pub const NORMALIZED: f64 = 1.0;

/// The boost's types, as the engine numbers them.
pub const CLEAN: f64 = 0.0;
pub const TREBLE: f64 = 1.0;
pub const MID: f64 = 2.0;

/// The delay's modes, as the engine numbers them.
pub const NORMAL: f64 = 0.0;
pub const PING_PONG: f64 = 1.0;
pub const OFFSET: f64 = 2.0;

/// The note values a synced delay plays, as the engine numbers them, from the whole note to the
/// thirty-second.
pub const DIVISIONS: [f64; 14] = [
    0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 13.0,
];
pub const QUARTER: f64 = 5.0;
pub const DOTTED_EIGHTH: f64 = 7.0;
pub const EIGHTH: f64 = 8.0;

/// The delay's presets. Custom is whatever the values say; the others set the delay's character.
pub const DELAY_CUSTOM: f64 = 0.0;
pub const SLAPBACK: f64 = 1.0;
pub const DOTTED_EIGHTHS: f64 = 2.0;
pub const QUARTER_NOTES: f64 = 3.0;
pub const TAPE_ECHO: f64 = 4.0;
pub const ANALOG: f64 = 5.0;
pub const PING_PONG_EIGHTHS: f64 = 6.0;
pub const AMBIENT: f64 = 7.0;
const DELAY_PRESETS: [f64; 8] = [
    DELAY_CUSTOM,
    SLAPBACK,
    DOTTED_EIGHTHS,
    QUARTER_NOTES,
    TAPE_ECHO,
    ANALOG,
    PING_PONG_EIGHTHS,
    AMBIENT,
];

/// The values a delay preset sets, in this order; the others (tempo, width, the loop model's
/// drive and level) stay as they are.
const DELAY_PROFILED: [&str; 15] = [
    DELAY_MODE,
    DELAY_SYNC,
    DELAY_TIME,
    DELAY_DIVISION,
    DELAY_FEEDBACK,
    DELAY_MIX,
    DELAY_LOW_CUT,
    DELAY_HIGH_CUT,
    DELAY_LOW_FREQUENCY,
    DELAY_LOW_GAIN,
    DELAY_MID_FREQUENCY,
    DELAY_MID_GAIN,
    DELAY_MID_Q,
    DELAY_HIGH_FREQUENCY,
    DELAY_HIGH_GAIN,
];

/// Each delay preset's values, in the order of `DELAY_PROFILED`. A tape darkens and thickens its
/// repeats; a bucket-brigade chip darkens them more; the synced ones follow the tempo.
fn delay_profile(preset: f64) -> Option<[f64; 15]> {
    const FLAT: [f64; 9] = [20.0, 20000.0, 200.0, 0.0, 1000.0, 0.0, 0.7, 4000.0, 0.0];
    let (head, eq): ([f64; 6], [f64; 9]) = match preset {
        SLAPBACK => (
            [NORMAL, 0.0, 110.0, QUARTER, 10.0, 30.0],
            [120.0, 6000.0, 200.0, 0.0, 1000.0, 0.0, 0.7, 4000.0, 0.0],
        ),
        DOTTED_EIGHTHS => (
            [NORMAL, 1.0, 400.0, DOTTED_EIGHTH, 35.0, 30.0],
            [150.0, 8000.0, 200.0, 0.0, 1000.0, 0.0, 0.7, 4000.0, 0.0],
        ),
        QUARTER_NOTES => ([NORMAL, 1.0, 400.0, QUARTER, 30.0, 25.0], FLAT),
        TAPE_ECHO => (
            [NORMAL, 0.0, 330.0, QUARTER, 45.0, 30.0],
            [150.0, 4000.0, 200.0, -2.0, 1500.0, 3.0, 0.7, 4000.0, 0.0],
        ),
        ANALOG => (
            [NORMAL, 0.0, 300.0, QUARTER, 40.0, 30.0],
            [100.0, 2500.0, 200.0, 0.0, 800.0, 2.0, 0.7, 4000.0, 0.0],
        ),
        PING_PONG_EIGHTHS => (
            [PING_PONG, 1.0, 400.0, EIGHTH, 40.0, 30.0],
            [20.0, 9000.0, 200.0, 0.0, 1000.0, 0.0, 0.7, 4000.0, 0.0],
        ),
        AMBIENT => (
            [OFFSET, 0.0, 600.0, QUARTER, 70.0, 35.0],
            [250.0, 5000.0, 200.0, 0.0, 1000.0, 0.0, 0.7, 4000.0, 0.0],
        ),
        _ => return None,
    };
    let mut values = [0.0; 15];
    values[..6].copy_from_slice(&head);
    values[6..].copy_from_slice(&eq);
    Some(values)
}

/// The reverb's types, as the engine numbers them.
pub const DIGITAL: f64 = 0.0;
pub const ROOM: f64 = 1.0;
pub const PLATE: f64 = 2.0;
pub const SPRING: f64 = 3.0;

/// The compressor's types: a pedal's few settings, or a studio compressor's.
pub const PEDAL: f64 = 0.0;
pub const STUDIO: f64 = 1.0;

/// The compressor's presets. Custom is whatever the five values say; the others are profiles.
pub const CUSTOM: f64 = 0.0;
pub const LIGHT: f64 = 1.0;
pub const SUSTAIN: f64 = 2.0;
pub const SQUASH: f64 = 3.0;
pub const LIMITER: f64 = 4.0;

/// The pedal compressor's attacks, as the engine numbers them.
pub const FAST: f64 = 0.0;
pub const SLOW: f64 = 1.0;

/// The five values a compressor profile sets, in this order.
const PROFILED: [&str; 5] = [
    COMPRESSOR_THRESHOLD,
    COMPRESSOR_RATIO,
    COMPRESSOR_ATTACK,
    COMPRESSOR_RELEASE,
    COMPRESSOR_OUTPUT_GAIN,
];

/// Each profile's threshold (dBFS), ratio, attack (ms), release (ms) and output gain (dB).
fn profile(preset: f64) -> Option<[f64; 5]> {
    match preset {
        LIGHT => Some([-24.0, 2.0, 20.0, 200.0, 4.0]),
        SUSTAIN => Some([-30.0, 6.0, 5.0, 500.0, 10.0]),
        SQUASH => Some([-40.0, 12.0, 1.0, 300.0, 18.0]),
        LIMITER => Some([-6.0, 20.0, 0.1, 50.0, 0.0]),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    None,
    Decibels,
    /// Decibels relative to full scale: a level, not a change of level.
    DecibelsFullScale,
    Milliseconds,
    Hertz,
    BeatsPerMinute,
    Percent,
    /// A place between left and right, from -1 (all left) to 1 (all right), written as a
    /// percentage with its side.
    Side,
}

impl Unit {
    /// How a value is written after its number.
    fn symbol(self) -> &'static str {
        match self {
            Unit::None => "",
            Unit::Decibels => "dB",
            Unit::DecibelsFullScale => "dBFS",
            Unit::Milliseconds => "ms",
            Unit::Hertz => "Hz",
            Unit::BeatsPerMinute => "BPM",
            Unit::Percent | Unit::Side => "%",
        }
    }

    /// How the unit is said in the field's name.
    fn spoken(self) -> Option<String> {
        match self {
            Unit::None | Unit::Side => None,
            Unit::Decibels => Some(t("decibels")),
            Unit::DecibelsFullScale => Some(t("decibels full scale")),
            Unit::Milliseconds => Some(t("milliseconds")),
            Unit::Hertz => Some(t("hertz")),
            Unit::BeatsPerMinute => Some(t("beats per minute")),
            Unit::Percent => Some(t("percent")),
        }
    }
}

/// How a value is set: typed in a field, ticked in a box, or chosen in a list.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Continuous,
    /// Typed in a field like a continuous value, in whole numbers only.
    Whole,
    Boolean,
    /// One of these values.
    Choice(&'static [f64]),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Descriptor {
    pub id: &'static str,
    pub unit: Unit,
    pub minimum: f64,
    pub maximum: f64,
    pub default: f64,
    pub fine: f64,
    pub coarse: f64,
    pub kind: Kind,
    pub activity: Activity,
    /// What holds the setting: a lane's gain and a boost's share the id `gain.db` with a NAM
    /// block's input gain, which the engine and saved projects read, but a lane's acts after the
    /// lane's blocks and a boost's sets how much it boosts.
    holder: Holder,
}

/// When a setting acts on the sound. An inactive setting keeps its value; the pane shows it
/// unavailable.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Activity {
    Always,
    /// Only while the setting `id` of the same node holds one of these values.
    While(&'static str, &'static [f64]),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Holder {
    Block,
    Boost,
    Lane,
}

/// A typed value that is not a number within the limits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refused;

const fn continuous(
    id: &'static str,
    unit: Unit,
    (minimum, maximum, default): (f64, f64, f64),
    (fine, coarse): (f64, f64),
) -> Descriptor {
    Descriptor {
        id,
        unit,
        minimum,
        maximum,
        default,
        fine,
        coarse,
        kind: Kind::Continuous,
        activity: Activity::Always,
        holder: Holder::Block,
    }
}

const fn boolean(id: &'static str) -> Descriptor {
    Descriptor {
        id,
        unit: Unit::None,
        minimum: 0.0,
        maximum: 1.0,
        default: 0.0,
        fine: 1.0,
        coarse: 1.0,
        kind: Kind::Boolean,
        activity: Activity::Always,
        holder: Holder::Block,
    }
}

const fn tone(id: &'static str) -> Descriptor {
    continuous(id, Unit::None, (0.0, 10.0, 5.0), (0.1, 1.0))
}

const INPUT_GAIN: Descriptor = continuous(GAIN, Unit::Decibels, (-60.0, 24.0, 0.0), (0.1, 1.0));

/// A boost's type, which sets its character, then the gain it doses: the NAM block's input
/// gain, so a boost given a model keeps its gain. A new boost starts at +6 dB, to be heard.
static BOOST: [Descriptor; 2] = [
    Descriptor {
        id: BOOST_TYPE,
        unit: Unit::None,
        minimum: CLEAN,
        maximum: MID,
        default: CLEAN,
        fine: 1.0,
        coarse: 1.0,
        kind: Kind::Choice(&[CLEAN, TREBLE, MID]),
        activity: Activity::Always,
        holder: Holder::Block,
    },
    Descriptor {
        default: 6.0,
        holder: Holder::Boost,
        ..INPUT_GAIN
    },
];

/// `descriptor`, acting only while the setting `id` of its node holds one of `values`.
const fn acting_while(
    descriptor: Descriptor,
    id: &'static str,
    values: &'static [f64],
) -> Descriptor {
    Descriptor {
        activity: Activity::While(id, values),
        ..descriptor
    }
}

/// A delay's EQ band's gain, from -12 to +12 dB.
const fn band_gain(id: &'static str) -> Descriptor {
    continuous(id, Unit::Decibels, (-12.0, 12.0, 0.0), (0.1, 1.0))
}

/// The delay's preset first, which sets the others; then its mode, which says which stereo
/// settings act; its time, by hand or synced to the tempo; then the EQ of its repeats and its loop
/// model's drive and level.
static DELAY: [Descriptor; 23] = [
    Descriptor {
        id: DELAY_PRESET,
        unit: Unit::None,
        minimum: DELAY_CUSTOM,
        maximum: AMBIENT,
        default: DELAY_CUSTOM,
        fine: 1.0,
        coarse: 1.0,
        kind: Kind::Choice(&DELAY_PRESETS),
        activity: Activity::Always,
        holder: Holder::Block,
    },
    Descriptor {
        id: DELAY_MODE,
        unit: Unit::None,
        minimum: NORMAL,
        maximum: OFFSET,
        default: NORMAL,
        fine: 1.0,
        coarse: 1.0,
        kind: Kind::Choice(&[NORMAL, PING_PONG, OFFSET]),
        activity: Activity::Always,
        holder: Holder::Block,
    },
    boolean(DELAY_SYNC),
    acting_while(
        continuous(
            DELAY_TIME,
            Unit::Milliseconds,
            (1.0, 2000.0, 400.0),
            (1.0, 10.0),
        ),
        DELAY_SYNC,
        &[0.0],
    ),
    acting_while(
        Descriptor {
            id: DELAY_DIVISION,
            unit: Unit::None,
            minimum: 0.0,
            maximum: 13.0,
            default: QUARTER,
            fine: 1.0,
            coarse: 1.0,
            kind: Kind::Choice(&DIVISIONS),
            activity: Activity::Always,
            holder: Holder::Block,
        },
        DELAY_SYNC,
        &[1.0],
    ),
    acting_while(
        continuous(
            DELAY_TEMPO,
            Unit::BeatsPerMinute,
            (20.0, 300.0, 120.0),
            (0.1, 1.0),
        ),
        DELAY_SYNC,
        &[1.0],
    ),
    continuous(DELAY_FEEDBACK, Unit::Percent, (0.0, 95.0, 25.0), (0.1, 1.0)),
    continuous(DELAY_MIX, Unit::Percent, (0.0, 100.0, 25.0), (0.1, 1.0)),
    acting_while(
        continuous(DELAY_WIDTH, Unit::Percent, (0.0, 100.0, 100.0), (0.1, 1.0)),
        DELAY_MODE,
        &[PING_PONG, OFFSET],
    ),
    acting_while(boolean(DELAY_RIGHT_FIRST), DELAY_MODE, &[PING_PONG]),
    acting_while(
        Descriptor {
            kind: Kind::Whole,
            ..continuous(
                DELAY_SPREAD,
                Unit::Milliseconds,
                (0.0, 1000.0, 20.0),
                (1.0, 10.0),
            )
        },
        DELAY_MODE,
        &[OFFSET],
    ),
    acting_while(boolean(DELAY_RIGHT_AHEAD), DELAY_MODE, &[OFFSET]),
    continuous(
        DELAY_LOW_CUT,
        Unit::Hertz,
        (20.0, 1000.0, 20.0),
        (1.0, 10.0),
    ),
    continuous(
        DELAY_HIGH_CUT,
        Unit::Hertz,
        (1000.0, 20000.0, 20000.0),
        (10.0, 100.0),
    ),
    continuous(
        DELAY_LOW_FREQUENCY,
        Unit::Hertz,
        (50.0, 500.0, 200.0),
        (1.0, 10.0),
    ),
    band_gain(DELAY_LOW_GAIN),
    continuous(
        DELAY_MID_FREQUENCY,
        Unit::Hertz,
        (200.0, 5000.0, 1000.0),
        (10.0, 100.0),
    ),
    band_gain(DELAY_MID_GAIN),
    continuous(DELAY_MID_Q, Unit::None, (0.3, 4.0, 0.7), (0.1, 0.5)),
    continuous(
        DELAY_HIGH_FREQUENCY,
        Unit::Hertz,
        (1000.0, 10000.0, 4000.0),
        (10.0, 100.0),
    ),
    band_gain(DELAY_HIGH_GAIN),
    continuous(
        DELAY_MODEL_DRIVE,
        Unit::Decibels,
        (-24.0, 24.0, 0.0),
        (0.1, 1.0),
    ),
    continuous(
        DELAY_MODEL_LEVEL,
        Unit::Decibels,
        (-24.0, 24.0, 0.0),
        (0.1, 1.0),
    ),
];

static REVERB: [Descriptor; 5] = [
    Descriptor {
        id: REVERB_TYPE,
        unit: Unit::None,
        minimum: DIGITAL,
        maximum: SPRING,
        default: DIGITAL,
        fine: 1.0,
        coarse: 1.0,
        kind: Kind::Choice(&[DIGITAL, ROOM, PLATE, SPRING]),
        activity: Activity::Always,
        holder: Holder::Block,
    },
    continuous(REVERB_DECAY, Unit::Percent, (0.0, 100.0, 50.0), (0.1, 1.0)),
    continuous(
        REVERB_DAMPING,
        Unit::Percent,
        (0.0, 100.0, 50.0),
        (0.1, 1.0),
    ),
    continuous(REVERB_MIX, Unit::Percent, (0.0, 100.0, 25.0), (0.1, 1.0)),
    continuous(REVERB_WIDTH, Unit::Percent, (0.0, 100.0, 100.0), (0.1, 1.0)),
];

/// A compressor's type, which chooses the settings it shows after it.
const COMPRESSOR_KIND: Descriptor = Descriptor {
    id: COMPRESSOR_TYPE,
    unit: Unit::None,
    minimum: PEDAL,
    maximum: STUDIO,
    default: PEDAL,
    fine: 1.0,
    coarse: 1.0,
    kind: Kind::Choice(&[PEDAL, STUDIO]),
    activity: Activity::Always,
    holder: Holder::Block,
};

const STUDIO_PRESET: Descriptor = Descriptor {
    id: COMPRESSOR_PRESET,
    unit: Unit::None,
    minimum: CUSTOM,
    maximum: LIMITER,
    default: CUSTOM,
    fine: 1.0,
    coarse: 1.0,
    kind: Kind::Choice(&[CUSTOM, LIGHT, SUSTAIN, SQUASH, LIMITER]),
    activity: Activity::Always,
    holder: Holder::Block,
};
const STUDIO_THRESHOLD: Descriptor = continuous(
    COMPRESSOR_THRESHOLD,
    Unit::DecibelsFullScale,
    (-60.0, 0.0, -18.0),
    (0.1, 1.0),
);
const STUDIO_RATIO: Descriptor =
    continuous(COMPRESSOR_RATIO, Unit::None, (1.0, 20.0, 4.0), (0.1, 1.0));
const STUDIO_ATTACK: Descriptor = continuous(
    COMPRESSOR_ATTACK,
    Unit::Milliseconds,
    (0.1, 100.0, 10.0),
    (0.1, 1.0),
);
const STUDIO_RELEASE: Descriptor = continuous(
    COMPRESSOR_RELEASE,
    Unit::Milliseconds,
    (10.0, 2000.0, 100.0),
    (1.0, 10.0),
);
const STUDIO_OUTPUT_GAIN: Descriptor = continuous(
    COMPRESSOR_OUTPUT_GAIN,
    Unit::Decibels,
    (-24.0, 24.0, 0.0),
    (0.1, 1.0),
);
const STUDIO_MIX: Descriptor = continuous(
    COMPRESSOR_MIX,
    Unit::Percent,
    (0.0, 100.0, 100.0),
    (0.1, 1.0),
);

/// A compressor set like a pedal: the engine derives threshold, ratio, times and makeup from these.
const PEDAL_SUSTAIN_SETTING: Descriptor =
    continuous(PEDAL_SUSTAIN, Unit::None, (0.0, 10.0, 5.0), (0.1, 1.0));
const PEDAL_ATTACK_SETTING: Descriptor = Descriptor {
    id: PEDAL_ATTACK,
    unit: Unit::None,
    minimum: FAST,
    maximum: SLOW,
    default: FAST,
    fine: 1.0,
    coarse: 1.0,
    kind: Kind::Choice(&[FAST, SLOW]),
    activity: Activity::Always,
    holder: Holder::Block,
};
const PEDAL_MIX_SETTING: Descriptor =
    continuous(PEDAL_MIX, Unit::Percent, (0.0, 100.0, 100.0), (0.1, 1.0));
const PEDAL_LEVEL_SETTING: Descriptor =
    continuous(PEDAL_LEVEL, Unit::Decibels, (-24.0, 24.0, 0.0), (0.1, 1.0));

/// `first` then `then`, in one array of their two lengths.
const fn joined<const N: usize>(first: &[Descriptor], then: &[Descriptor]) -> [Descriptor; N] {
    assert!(first.len() + then.len() == N);
    let mut all = [COMPRESSOR_KIND; N];
    let mut i = 0;
    while i < N {
        all[i] = if i < first.len() {
            first[i]
        } else {
            then[i - first.len()]
        };
        i += 1;
    }
    all
}

const PEDAL_SETTINGS: [Descriptor; 4] = [
    PEDAL_SUSTAIN_SETTING,
    PEDAL_ATTACK_SETTING,
    PEDAL_MIX_SETTING,
    PEDAL_LEVEL_SETTING,
];

const STUDIO_SETTINGS: [Descriptor; 7] = [
    STUDIO_PRESET,
    STUDIO_THRESHOLD,
    STUDIO_RATIO,
    STUDIO_ATTACK,
    STUDIO_RELEASE,
    STUDIO_OUTPUT_GAIN,
    STUDIO_MIX,
];

/// What a compressor of the type Pedal shows.
static COMPRESSOR_PEDAL: [Descriptor; 5] = joined(&[COMPRESSOR_KIND], &PEDAL_SETTINGS);

/// What a compressor of the type Studio shows.
static COMPRESSOR_STUDIO: [Descriptor; 8] = joined(&[COMPRESSOR_KIND], &STUDIO_SETTINGS);

/// Every setting a compressor holds, whichever its type: each type keeps its values while the
/// other is shown.
static COMPRESSOR_HELD: [Descriptor; 12] = joined(&COMPRESSOR_STUDIO, &PEDAL_SETTINGS);

static NOISE_GATE: [Descriptor; 4] = [
    continuous(
        GATE_THRESHOLD,
        Unit::DecibelsFullScale,
        (-100.0, 0.0, -80.0),
        (0.1, 1.0),
    ),
    continuous(
        GATE_RELEASE,
        Unit::Milliseconds,
        (5.0, 500.0, 50.0),
        (1.0, 10.0),
    ),
    continuous(
        GATE_HOLD,
        Unit::Milliseconds,
        (0.0, 200.0, 20.0),
        (1.0, 10.0),
    ),
    continuous(GATE_RANGE, Unit::Decibels, (20.0, 80.0, 80.0), (0.1, 1.0)),
];

/// A convolution's level, in the steps of a block's gain, then its mix, by the reverb's and the
/// delay's law. At 0 dB the response plays as loud as on a NAM block. The mix's default fits a
/// cabinet; a new block with a longer response starts at [`start_convolution_mix`].
static CONVOLUTION: [Descriptor; 2] = [
    continuous(
        CONVOLUTION_LEVEL,
        Unit::Decibels,
        (-24.0, 24.0, 0.0),
        (0.1, 1.0),
    ),
    continuous(
        CONVOLUTION_MIX,
        Unit::Percent,
        (0.0, 100.0, 100.0),
        (0.1, 1.0),
    ),
];

/// A NAM block's settings, in the order they are read and tabbed through.
static NAM: [Descriptor; 6] = [
    INPUT_GAIN,
    continuous(OUTPUT_GAIN, Unit::Decibels, (-40.0, 40.0, 0.0), (0.1, 1.0)),
    tone(TONE_BASS),
    tone(TONE_MIDDLE),
    tone(TONE_TREBLE),
    Descriptor {
        id: OUTPUT_MODE,
        unit: Unit::None,
        minimum: 0.0,
        maximum: 1.0,
        default: RAW,
        fine: 1.0,
        coarse: 1.0,
        kind: Kind::Choice(&[RAW, NORMALIZED]),
        activity: Activity::Always,
        holder: Holder::Block,
    },
];

const fn on_lane(descriptor: Descriptor) -> Descriptor {
    Descriptor {
        holder: Holder::Lane,
        ..descriptor
    }
}

/// A lane's settings, applied after its blocks, in reading order.
static LANE: [Descriptor; 6] = [
    on_lane(continuous(
        GAIN,
        Unit::Decibels,
        (-60.0, 24.0, 0.0),
        (0.1, 1.0),
    )),
    on_lane(continuous(PAN, Unit::Side, (-1.0, 1.0, 0.0), (0.01, 0.1))),
    on_lane(boolean(INVERT)),
    on_lane(boolean(MUTE)),
    on_lane(boolean(SOLO)),
    on_lane(continuous(
        LANE_DELAY,
        Unit::Milliseconds,
        (0.0, 250.0, 0.0),
        (0.1, 1.0),
    )),
];

/// A parallel section's setting: its lanes' latencies are aligned unless it is turned off.
static SECTION: [Descriptor; 1] = [Descriptor {
    default: 1.0,
    ..boolean(COMPENSATE)
}];

/// The settings `node` shows, in reading order: a block's follow its processor, and a
/// compressor's its type.
pub fn for_node(node: &Node) -> &'static [Descriptor] {
    match node.kind {
        NodeKind::Block => match node.processor {
            Processor::Nam => &NAM,
            Processor::Gain => &BOOST,
            Processor::Delay => &DELAY,
            Processor::Reverb => &REVERB,
            Processor::Compressor if is_studio_compressor(node) => &COMPRESSOR_STUDIO,
            Processor::Compressor => &COMPRESSOR_PEDAL,
            Processor::NoiseGate => &NOISE_GATE,
            Processor::Convolution => &CONVOLUTION,
        },
        NodeKind::Section => &SECTION,
        NodeKind::Lane => &LANE,
    }
}

/// Whether `node` is a compressor block of the type Studio, which the engine plays as its
/// compressor; one of the type Pedal plays as its pedal compressor.
pub fn is_studio_compressor(node: &Node) -> bool {
    node.kind == NodeKind::Block
        && node.processor == Processor::Compressor
        && node.parameters.value(&COMPRESSOR_KIND) == STUDIO
}

/// The mix a new convolution block playing `response` starts at: the descriptor's default for a
/// cabinet, which replaces the sound, the reverb block's default for a room or a reverb, which adds
/// to it.
fn convolution_mix(response: &ImpulseResponseAsset) -> f64 {
    if response.cabinet {
        described(&CONVOLUTION, CONVOLUTION_MIX)
    } else {
        // A room's response starts like the Reverb block: one default for both.
        described(&REVERB, REVERB_MIX)
    }
    .expect("a described mix")
    .default
}

/// Sets the mix of `block`, a new convolution block, to the one `response` starts at.
pub fn start_convolution_mix(block: &mut Node, response: &ImpulseResponseAsset) {
    let mix = find(block, CONVOLUTION_MIX).expect("a convolution block holds a mix");
    block.parameters.set(mix, convolution_mix(response));
}

/// Every setting `node` holds: those it shows, and a compressor's of its other type too.
fn held(node: &Node) -> &'static [Descriptor] {
    match (node.kind, node.processor) {
        (NodeKind::Block, Processor::Compressor) => &COMPRESSOR_HELD,
        _ => for_node(node),
    }
}

/// The descriptor `id` of `node`, if `node` holds that setting, shown or not.
pub fn find(node: &Node, id: &str) -> Option<&'static Descriptor> {
    described(held(node), id)
}

/// The descriptor `id` among `settings`.
fn described(settings: &'static [Descriptor], id: &str) -> Option<&'static Descriptor> {
    settings.iter().find(|d| d.id == id)
}

/// Whether `descriptor`, a setting of `node`, acts on the sound with the node's other values.
pub fn is_active(node: &Node, descriptor: &Descriptor) -> bool {
    match descriptor.activity {
        Activity::Always => true,
        Activity::While(id, values) => find(node, id)
            .is_some_and(|governing| values.contains(&node.parameters.value(governing))),
    }
}

/// What setting `id` of `node` to `value` brings with it, `value` already stored: a compressor
/// profile sets its five values, and touching one of them makes the preset Custom.
pub fn follow(node: &mut Node, id: &str, value: f64) {
    if let Some(preset) = find(node, DELAY_PRESET) {
        if id == DELAY_PRESET {
            if let Some(values) = delay_profile(value) {
                for (id, value) in DELAY_PROFILED.into_iter().zip(values) {
                    let descriptor = find(node, id).expect("a delay's setting");
                    node.parameters.set(descriptor, value);
                }
            }
        } else if DELAY_PROFILED.contains(&id) {
            node.parameters.set(preset, DELAY_CUSTOM);
        }
        return;
    }
    let Some(preset) = find(node, COMPRESSOR_PRESET) else {
        return;
    };
    if id == COMPRESSOR_PRESET {
        if let Some(values) = profile(value) {
            for (id, value) in PROFILED.into_iter().zip(values) {
                let descriptor = find(node, id).expect("a compressor's setting");
                node.parameters.set(descriptor, value);
            }
        }
    } else if PROFILED.contains(&id) {
        node.parameters.set(preset, CUSTOM);
    }
}

/// Rounds away the binary noise of a sum of decimal steps; typed digits up to the ninth decimal
/// are kept.
fn decimal_round(value: f64) -> f64 {
    // Adding zero turns -0 into 0, which is written without a sign.
    (value * 1e9).round() / 1e9 + 0.0
}

impl Descriptor {
    pub fn is_valid(&self, value: f64) -> bool {
        value.is_finite()
            && value >= self.minimum
            && value <= self.maximum
            && match self.kind {
                Kind::Continuous => true,
                Kind::Whole => value.fract() == 0.0,
                Kind::Boolean => value == 0.0 || value == 1.0,
                Kind::Choice(values) => values.contains(&value),
            }
    }

    /// The value one fine step, or one coarse step, from `value` in `direction` (1 up, -1
    /// down), within the limits. A box or a list goes to its next value.
    pub fn step(&self, value: f64, direction: i32, coarse: bool) -> f64 {
        let up = direction > 0;
        match self.kind {
            Kind::Continuous | Kind::Whole => {
                let step = if coarse { self.coarse } else { self.fine };
                let next = decimal_round(value + f64::from(direction.signum()) * step);
                next.clamp(self.minimum, self.maximum)
            }
            Kind::Boolean => {
                if up {
                    1.0
                } else {
                    0.0
                }
            }
            Kind::Choice(values) => {
                let next = if up {
                    values.iter().copied().find(|v| *v > value)
                } else {
                    values.iter().rev().copied().find(|v| *v < value)
                };
                next.unwrap_or(value)
            }
        }
    }

    /// What the setting is for, in one sentence: the start of its help, with the chords of
    /// `platform`.
    pub fn purpose(&self, platform: Platform) -> String {
        match (self.id, self.holder) {
            (GAIN, Holder::Lane) => t("Sets the lane's level in the mix of its parallel section."),
            (GAIN, Holder::Boost) => {
                t("Sets how much the boost raises the level, to push what follows it.")
            }
            (GAIN, Holder::Block) => {
                t("Sets how hard the signal drives the model: the more gain, the more saturation.")
            }
            (OUTPUT_GAIN, _) => t(
                "Sets the block's level after the model and its impulse response, to match it with the other blocks.",
            ),
            (TONE_BASS, _) => t("Raises or lowers the low frequencies of the model's sound."),
            (TONE_MIDDLE, _) => t("Raises or lowers the middle frequencies of the model's sound."),
            (TONE_TREBLE, _) => t("Raises or lowers the high frequencies of the model's sound."),
            (OUTPUT_MODE, _) => t(
                "Raw plays the model at the level it was recorded at; Normalized brings its loudness to a common level, so that models can be compared.",
            ),
            (BOOST_TYPE, _) => t(
                "Sets the boost's character: Clean only raises the level; Treble cuts the bass and Middle stresses the middle frequencies, both saturating softly.",
            ),
            (DELAY_TIME, _) => t("Sets the time between a note and its echo."),
            (DELAY_FEEDBACK, _) => t(
                "Sets how much of each echo comes back as a new one: the more, the longer the repeats last.",
            ),
            (DELAY_MIX, _) => t(
                "Sets the balance between the original sound and the echoes: at the minimum the original alone, at the maximum the echoes alone.",
            ),
            (DELAY_MODE, _) => t(
                "Chooses how the echoes use the two sides: Normal leaves the sound where it is; Ping-pong sends the echoes from one side to the other; Offset delays one side a little more than the other.",
            ),
            (DELAY_WIDTH, _) => t(
                "Sets how far apart the echoes of the two sides sit, in Ping-pong and Offset: at the minimum they meet in the middle.",
            ),
            (DELAY_RIGHT_FIRST, _) => {
                t("In Ping-pong, starts the echoes on the right instead of the left.")
            }
            (DELAY_SPREAD, _) => t(
                "In Offset, sets how much later the echo of one side comes than the other's: a little widens the echo, more splits it in two.",
            ),
            (DELAY_RIGHT_AHEAD, _) => t(
                "In Offset, makes the echo on the right come first instead of the one on the left.",
            ),
            (DELAY_PRESET, _) => t(
                "Sets the delay's mode, time and EQ at once, for a known sound: touching one of them makes it Custom settings again.",
            ),
            (DELAY_SYNC, _) => t(
                "Makes the time a note value at the tempo: the music software's when the delay plays in it, otherwise the delay's own.",
            ),
            (DELAY_DIVISION, _) => {
                t("Chooses the note value the echoes follow, synced to the tempo.")
            }
            (DELAY_TEMPO, _) => {
                t("Sets the tempo the synced echoes follow when no music software gives its own.")
            }
            (DELAY_LOW_CUT, _) => t(
                "Removes the low frequencies under this one from the echoes, a little more at each repeat; at 20 Hz it is off.",
            ),
            (DELAY_HIGH_CUT, _) => t(
                "Removes the high frequencies over this one from the echoes, a little more at each repeat, as on a tape or an analog delay; at 20000 Hz it is off.",
            ),
            (DELAY_LOW_FREQUENCY, _) => {
                t("Sets where the echoes' low shelf starts: it acts under this frequency.")
            }
            (DELAY_LOW_GAIN, _) => t(
                "Raises or lowers the echoes' low frequencies, again at each repeat; at 0 dB it is off.",
            ),
            (DELAY_MID_FREQUENCY, _) => t("Sets the center of the echoes' middle band."),
            (DELAY_MID_GAIN, _) => t(
                "Raises or lowers the echoes' middle frequencies, again at each repeat; at 0 dB it is off.",
            ),
            (DELAY_MID_Q, _) => {
                t("Sets how narrow the middle band is: low is wide and gentle, high is narrow.")
            }
            (DELAY_HIGH_FREQUENCY, _) => {
                t("Sets where the echoes' high shelf starts: it acts over this frequency.")
            }
            (DELAY_HIGH_GAIN, _) => t(
                "Raises or lowers the echoes' high frequencies, again at each repeat; at 0 dB it is off.",
            ),
            (DELAY_MODEL_DRIVE, _) => t(
                "Sets how hard the echoes drive the delay's loop model, a NAM model they pass through at each repeat: the more, the more it saturates.",
            ),
            (DELAY_MODEL_LEVEL, _) => t(
                "Raises or lowers the echoes after the loop model, which already plays them back at the level they went in.",
            ),
            (REVERB_TYPE, _) => {
                t("Chooses the character of the reverb: digital, a room, a plate or a spring.")
            }
            (REVERB_DECAY, _) => t("Sets how long the reverb lasts."),
            (REVERB_DAMPING, _) => t(
                "Sets how fast the high frequencies fade in the reverb: the more, the darker it sounds.",
            ),
            (REVERB_MIX, _) => t("Sets the balance between the original sound and the reverb."),
            (REVERB_WIDTH, _) => t(
                "Sets how far the reverb spreads to the left and right: at the minimum it stays in the centre; the original sound does not move.",
            ),
            (COMPRESSOR_TYPE, _) => t(
                "Chooses between a pedal compressor, with a few simple settings, and a studio compressor, with all of them; the settings that follow change with it, and each type keeps its values.",
            ),
            (PEDAL_SUSTAIN, _) => {
                t("Sets how much the compressor evens out the level and holds the notes.")
            }
            (PEDAL_ATTACK, _) => {
                t("Fast catches the start of each note; Slow lets the attack of the pick through.")
            }
            (PEDAL_MIX, _) | (COMPRESSOR_MIX, _) => {
                t("Sets the balance between the original sound and the compressed one.")
            }
            (PEDAL_LEVEL, _) => t(
                "Sets the compressor's output level, to make up for the level the compression takes away.",
            ),
            (COMPRESSOR_PRESET, _) => t(
                "Sets the threshold, the ratio, the attack, the release and the output gain at once from a profile; changing one of them by hand makes it Custom settings.",
            ),
            (COMPRESSOR_THRESHOLD, _) => {
                t("Sets the level above which the compressor starts lowering the sound.")
            }
            (COMPRESSOR_RATIO, _) => t(
                "Sets how strongly the level over the threshold is reduced: at 4, 4 dB over the threshold come out as 1 dB.",
            ),
            (COMPRESSOR_ATTACK, _) => {
                t("Sets how fast the compressor reacts once the level goes over the threshold.")
            }
            (COMPRESSOR_RELEASE, _) => t(
                "Sets how fast the compressor lets go once the level falls back under the threshold.",
            ),
            (COMPRESSOR_OUTPUT_GAIN, _) => t(
                "Raises or lowers the level after the compression, to make up for the level it takes away.",
            ),
            (GATE_THRESHOLD, _) => t(
                "Sets the level the signal must reach for the gate to open; under it, the gate closes and silences the noise.",
            ),
            (GATE_RELEASE, _) => {
                t("Sets how fast the gate closes once the signal falls under the threshold.")
            }
            (GATE_HOLD, _) => t(
                "Sets how long the gate stays open after the signal falls under the threshold, so that the ends of notes are not cut.",
            ),
            (GATE_RANGE, _) => t("Sets how much the gate lowers the sound while it is closed."),
            (CONVOLUTION_LEVEL, _) => t(
                "Raises or lowers the level of the impulse response alone; the original sound does not change.",
            ),
            (CONVOLUTION_MIX, _) => t(
                "Sets the balance between the original sound and the impulse response: at the minimum the original alone, at the maximum the response alone.",
            ),
            (PAN, _) => {
                let written = |id: CommandId| {
                    standard_chord(id, platform)
                        .expect("a pan chord")
                        .written(platform)
                };
                fill(
                    &t(
                        "At the centre, both sides play at full volume. Towards one side, the other side gets quieter, down to silence at 100%. The lane's stereo sound is kept. {0} and {1} move it from the chain, {2} brings it back to the centre.",
                    ),
                    &[
                        &written(CommandId::PanLeft),
                        &written(CommandId::PanRight),
                        &written(CommandId::CentrePan),
                    ],
                )
            }
            (INVERT, _) => t(
                "Turns the lane's waveform upside down, for two lanes that cancel each other out.",
            ),
            (MUTE, _) => t("Silences this lane without removing it."),
            (SOLO, _) => t("Silences the lanes of the section that are not in solo."),
            (LANE_DELAY, _) => t("Delays the lane's sound, to shift it against the other lanes."),
            (COMPENSATE, _) => t(
                "Delays the faster lanes so that all the lanes of the section stay in time with each other.",
            ),
            (other, _) => other.to_string(),
        }
    }

    /// The setting's name, as the screen reader says it with its field: the unit spoken after a
    /// comma.
    pub fn label(&self) -> String {
        let name = self.name();
        match (self.kind, self.unit.spoken()) {
            (Kind::Continuous | Kind::Whole, Some(unit)) => fill(&t("{0}, {1}"), &[&name, &unit]),
            _ => name,
        }
    }

    /// The setting's name alone, without its unit.
    pub fn name(&self) -> String {
        match self.id {
            GAIN if self.holder == Holder::Lane => t("Lane volume"),
            GAIN => t("Input gain"),
            TONE_BASS => t("Bass"),
            TONE_MIDDLE => t("Middle"),
            TONE_TREBLE => t("Treble"),
            OUTPUT_MODE => t("NAM output mode"),
            OUTPUT_GAIN => t("Output volume"),
            DELAY_TIME => t("Time"),
            DELAY_FEEDBACK => t("Feedback"),
            DELAY_MIX | REVERB_MIX | COMPRESSOR_MIX | PEDAL_MIX | CONVOLUTION_MIX => t("Mix"),
            // TRANSLATORS: How a delay places its echoes: Normal, Ping-pong or Offset.
            DELAY_MODE => t("Mode"),
            DELAY_RIGHT_FIRST => t("First echo on the right"),
            // TRANSLATORS: In a delay's Offset mode, how much later one side's echo comes.
            DELAY_SPREAD => t("Spread"),
            DELAY_RIGHT_AHEAD => t("Right side ahead"),
            // TRANSLATORS: Whether a delay's time follows the tempo, as a note value.
            DELAY_SYNC => t("Sync to tempo"),
            // TRANSLATORS: The note value a delay synced to the tempo plays: quarter, dotted eighth…
            DELAY_DIVISION => t("Note value"),
            DELAY_TEMPO => t("Tempo"),
            DELAY_LOW_CUT => t("Repeats low cut"),
            DELAY_HIGH_CUT => t("Repeats high cut"),
            DELAY_LOW_FREQUENCY => t("Low shelf frequency"),
            DELAY_LOW_GAIN => t("Low shelf gain"),
            DELAY_MID_FREQUENCY => t("Middle band frequency"),
            DELAY_MID_GAIN => t("Middle band gain"),
            // TRANSLATORS: How narrow the delay EQ's middle band is: the more, the narrower.
            DELAY_MID_Q => t("Middle band width (Q)"),
            DELAY_HIGH_FREQUENCY => t("High shelf frequency"),
            DELAY_HIGH_GAIN => t("High shelf gain"),
            // TRANSLATORS: How hard a delay drives the NAM model its repeats pass through.
            DELAY_MODEL_DRIVE => t("Loop model drive"),
            DELAY_MODEL_LEVEL => t("Loop model level"),
            REVERB_DECAY => t("Decay"),
            REVERB_DAMPING => t("High-frequency damping"),
            // TRANSLATORS: The stereo width of a reverb's tail, or how far apart a delay's echoes
            // sit between left and right, in percent.
            REVERB_WIDTH | DELAY_WIDTH => t("Width"),
            // TRANSLATORS: The kind of a reverb block (Digital, Room, Plate or Spring), of a boost
            // (Clean, Treble or Middle), or of a compressor (Pedal or Studio).
            REVERB_TYPE | BOOST_TYPE | COMPRESSOR_TYPE => t("Type"),
            // TRANSLATORS: The compressor's list of profiles: Custom settings, Light, Sustain, Squash, Limiter.
            COMPRESSOR_PRESET | DELAY_PRESET => t("Preset"),
            COMPRESSOR_THRESHOLD | GATE_THRESHOLD => t("Threshold"),
            COMPRESSOR_RATIO => t("Ratio"),
            COMPRESSOR_ATTACK | PEDAL_ATTACK => t("Attack"),
            // TRANSLATORS: How long a pedal compressor holds a note, from 0 to 10.
            PEDAL_SUSTAIN => t("Sustain"),
            // TRANSLATORS: A pedal compressor's output volume, or the volume of a convolution
            // block's impulse response.
            PEDAL_LEVEL | CONVOLUTION_LEVEL => t("Level"),
            COMPRESSOR_RELEASE | GATE_RELEASE => t("Release"),
            GATE_HOLD => t("Hold"),
            GATE_RANGE => t("Range"),
            COMPRESSOR_OUTPUT_GAIN => t("Output gain"),
            // TRANSLATORS: A lane's place between left and right, the word a mixing desk uses.
            PAN => t("Pan"),
            INVERT => t("Invert polarity"),
            MUTE => t("Mute this lane"),
            SOLO => t("Solo this lane"),
            LANE_DELAY => t("Lane delay"),
            COMPENSATE => t("Compensate latency differences"),
            other => other.to_string(),
        }
    }

    /// The name of the choice `value`, as its list shows it.
    pub fn choice_label(&self, value: f64) -> String {
        match (self.id, value) {
            (OUTPUT_MODE, RAW) => t("Raw"),
            (OUTPUT_MODE, NORMALIZED) => t("Normalized"),
            // TRANSLATORS: A boost's type: Clean only raises the level, as the gain block did.
            (BOOST_TYPE, CLEAN) => t("Clean"),
            (BOOST_TYPE, TREBLE) => t("Treble"),
            (BOOST_TYPE, MID) => t("Middle"),
            // TRANSLATORS: A delay's modes. Normal leaves the sound where it is; Ping-pong sends
            // the echoes from one side to the other; Offset delays one side more than the other.
            (DELAY_MODE, NORMAL) => t("Normal"),
            (DELAY_MODE, PING_PONG) => t("Ping-pong"),
            (DELAY_MODE, OFFSET) => t("Offset"),
            // TRANSLATORS: The note values a delay synced to the tempo plays.
            (DELAY_DIVISION, 0.0) => t("Whole note"),
            (DELAY_DIVISION, 1.0) => t("Dotted half note"),
            (DELAY_DIVISION, 2.0) => t("Half note"),
            (DELAY_DIVISION, 3.0) => t("Half note triplet"),
            (DELAY_DIVISION, 4.0) => t("Dotted quarter note"),
            (DELAY_DIVISION, 5.0) => t("Quarter note"),
            (DELAY_DIVISION, 6.0) => t("Quarter note triplet"),
            (DELAY_DIVISION, 7.0) => t("Dotted eighth note"),
            (DELAY_DIVISION, 8.0) => t("Eighth note"),
            (DELAY_DIVISION, 9.0) => t("Eighth note triplet"),
            (DELAY_DIVISION, 10.0) => t("Dotted sixteenth note"),
            (DELAY_DIVISION, 11.0) => t("Sixteenth note"),
            (DELAY_DIVISION, 12.0) => t("Sixteenth note triplet"),
            (DELAY_DIVISION, 13.0) => t("32nd note"),
            // TRANSLATORS: The delay's presets. Slapback: one short echo; Tape echo and Analog
            // darken their repeats like a tape or a bucket-brigade chip.
            (DELAY_PRESET, DELAY_CUSTOM) => t("Custom settings"),
            (DELAY_PRESET, SLAPBACK) => t("Slapback"),
            (DELAY_PRESET, DOTTED_EIGHTHS) => t("Dotted eighths"),
            (DELAY_PRESET, QUARTER_NOTES) => t("Quarter notes"),
            (DELAY_PRESET, TAPE_ECHO) => t("Tape echo"),
            (DELAY_PRESET, ANALOG) => t("Analog"),
            (DELAY_PRESET, PING_PONG_EIGHTHS) => t("Ping-pong eighths"),
            (DELAY_PRESET, AMBIENT) => t("Ambient"),
            // TRANSLATORS: The four kinds of reverb; Digital is the one it always had.
            (REVERB_TYPE, DIGITAL) => t("Digital"),
            (REVERB_TYPE, ROOM) => t("Room"),
            (REVERB_TYPE, PLATE) => t("Plate"),
            (REVERB_TYPE, SPRING) => t("Spring"),
            // TRANSLATORS: A compressor's types: Pedal has a pedal's few settings (sustain,
            // attack, mix, level); Studio those of a studio compressor (threshold, ratio, times).
            (COMPRESSOR_TYPE, PEDAL) => t("Pedal"),
            (COMPRESSOR_TYPE, STUDIO) => t("Studio"),
            // TRANSLATORS: The compressor's presets. Custom settings: the values set by hand. Light smooths
            // a clean sound; Sustain holds the notes; Squash compresses hard (funk, country);
            // Limiter only holds back the peaks.
            (COMPRESSOR_PRESET, CUSTOM) => t("Custom settings"),
            (COMPRESSOR_PRESET, LIGHT) => t("Light"),
            (COMPRESSOR_PRESET, SUSTAIN) => t("Sustain"),
            (COMPRESSOR_PRESET, SQUASH) => t("Squash"),
            (COMPRESSOR_PRESET, LIMITER) => t("Limiter"),
            // TRANSLATORS: A pedal compressor's attack, the feminine "attaque" in French: Slow lets
            // the pick through.
            (PEDAL_ATTACK, FAST) => t("Fast"),
            (PEDAL_ATTACK, SLOW) => t("Slow"),
            _ => decimal(value),
        }
    }

    /// `value` as its field shows it: the language's decimal separator, then the unit.
    pub fn format(&self, value: f64) -> String {
        if self.unit == Unit::Side {
            return side_text(value);
        }
        let number = decimal(value);
        match self.unit.symbol() {
            "" => number,
            unit => format!("{number} {unit}"),
        }
    }

    /// The value typed in the field: a number with a decimal comma or point, the unit optional.
    pub fn parse(&self, text: &str) -> Result<f64, Refused> {
        if self.unit == Unit::Side {
            return parse_side(text)
                .filter(|v| self.is_valid(*v))
                .ok_or(Refused);
        }
        let mut text = text.trim();
        let unit = self.unit.symbol();
        if !unit.is_empty()
            && text.len() >= unit.len()
            && text.is_char_boundary(text.len() - unit.len())
            && text[text.len() - unit.len()..].eq_ignore_ascii_case(unit)
        {
            text = text[..text.len() - unit.len()].trim_end();
        }
        let value: f64 = text.replace(',', ".").parse().map_err(|_| Refused)?;
        if self.is_valid(value) {
            Ok(value)
        } else {
            Err(Refused)
        }
    }

    /// What is said when a typed value is refused: the limits, with the unit.
    pub fn refusal_text(&self) -> String {
        fill(
            &t("Enter a value between {0} and {1}. The unit is optional."),
            &[&self.format(self.minimum), &self.format(self.maximum)],
        )
    }
}

/// The values a node was given, by parameter id. A value equal to its default is not stored, so
/// that two nodes with the same settings compare equal.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parameters(BTreeMap<String, f64>);

/// Every stored value is finite: equality is total.
impl Eq for Parameters {}

impl Parameters {
    pub fn value(&self, descriptor: &Descriptor) -> f64 {
        self.0
            .get(descriptor.id)
            .copied()
            .unwrap_or(descriptor.default)
    }

    /// Stores `value`, which the caller has checked with [`Descriptor::is_valid`].
    pub fn set(&mut self, descriptor: &Descriptor, value: f64) {
        debug_assert!(descriptor.is_valid(value));
        if value == descriptor.default {
            self.0.remove(descriptor.id);
        } else {
            self.0.insert(descriptor.id.to_string(), value);
        }
    }

    /// The stored values, by id.
    pub fn iter(&self) -> impl Iterator<Item = (&str, f64)> {
        self.0.iter().map(|(id, value)| (id.as_str(), *value))
    }
}

/// A step of `descriptor` with its unit.
fn step_text(descriptor: &Descriptor, value: f64) -> String {
    match descriptor.unit {
        Unit::Side => format!("{} %", decimal(percent(value))),
        _ => match descriptor.unit.symbol() {
            "" => decimal(value),
            unit => format!("{} {unit}", decimal(value)),
        },
    }
}

/// A place from -1 to 1 as a percentage, without its sign.
fn percent(value: f64) -> f64 {
    decimal_round(value.abs() * 100.0)
}

/// A place from -1 (all left) to 1 (all right) as the user reads it: the centre, or a
/// percentage and its side.
fn side_text(value: f64) -> String {
    let template = if value < 0.0 {
        t("{0}% left")
    } else if value > 0.0 {
        t("{0}% right")
    } else {
        // TRANSLATORS: A lane's pan in the middle, between left and right.
        return t("Centre");
    };
    fill(&template, &[&decimal(percent(value))])
}

/// `text` lowered, without its spaces: what is compared when a side is typed.
fn squeezed(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect()
}

/// A place typed as a percentage: its side given by a letter before or after it, by its written
/// form, or by a sign, minus for the left. Without any, the right. A sign and a side together
/// are refused.
fn parse_side(text: &str) -> Option<f64> {
    let text = squeezed(text);
    if text == squeezed(&t("Centre")) {
        return Some(0.0);
    }
    let written = |template: String| {
        let (before, after) = template.split_once("{0}").unwrap_or_default();
        (squeezed(before), squeezed(after))
    };
    // TRANSLATORS: The letter typed before or after a pan's percentage for the left side, as
    // "25 l" or "l25".
    let left_letter = squeezed(&t("l"));
    // TRANSLATORS: The letter typed before or after a pan's percentage for the right side.
    let right_letter = squeezed(&t("r"));
    let sides = [
        (-1.0, written(t("{0}% left"))),
        (1.0, written(t("{0}% right"))),
        (-1.0, (String::new(), left_letter.clone())),
        (-1.0, (left_letter, String::new())),
        (1.0, (String::new(), right_letter.clone())),
        (1.0, (right_letter, String::new())),
    ];
    let (side, number) = sides
        .iter()
        .find_map(|(side, (before, after))| {
            let inner = text
                .strip_prefix(before.as_str())?
                .strip_suffix(after.as_str())?;
            (!inner.is_empty() && inner.len() < text.len()).then_some((Some(*side), inner))
        })
        .unwrap_or((None, text.as_str()));
    let number = number.strip_suffix('%').unwrap_or(number);
    let signed = number.starts_with(['-', '+']);
    if side.is_some() && signed {
        return None;
    }
    let value: f64 = number.replace(',', ".").parse().ok()?;
    if !value.is_finite() {
        return None;
    }
    Some(decimal_round(side.unwrap_or(1.0) * value / 100.0))
}

/// How far the pan commands move a lane's pan: its setting's coarse step.
pub fn pan_step_text() -> String {
    let pan = LANE.iter().find(|d| d.id == PAN).expect("a lane has a pan");
    step_text(pan, pan.coarse)
}

/// What a pan command says: the lane's name and its pan, `value`; `changed` false when the pan
/// stayed where it was, at a limit or already in the centre.
pub fn pan_result_text(lane: &str, value: f64, changed: bool) -> String {
    let template = if changed {
        t("{0}: {1}.")
    } else {
        // TRANSLATORS: A lane's name, then its pan, which a pan command left where it was.
        t("{0}: {1}, no change.")
    };
    fill(&template, &[lane, &side_text(value)])
}

/// What F1 says of the setting `descriptor` in the parameters pane: what it is for, its name,
/// then its keys, steps and limits, with the keys of `platform`.
pub fn setting_help(descriptor: &Descriptor, platform: Platform) -> String {
    format!(
        "{} {}. {}",
        descriptor.purpose(platform),
        descriptor.label(),
        help_text(descriptor, platform)
    )
}

/// The keys, steps and limits of the setting `descriptor`, in the parameters pane, with the keys
/// of `platform`.
pub fn help_text(descriptor: &Descriptor, platform: Platform) -> String {
    let step = |value: f64| step_text(descriptor, value);
    let keys = match descriptor.kind {
        Kind::Continuous | Kind::Whole => fill(
            &t(
                "Up and Down change the value by {0}; Page Up and Page Down by {1}. The limits go from {2} to {3}. Type an exact value, the unit optional, then Enter. Holding a key makes one change, undone in one step.",
            ),
            &[
                &step(descriptor.fine),
                &step(descriptor.coarse),
                &descriptor.format(descriptor.minimum),
                &descriptor.format(descriptor.maximum),
            ],
        ),
        Kind::Boolean => t("Space turns this setting on or off."),
        Kind::Choice(_) => match dialog_keys::open_list_sentence(platform) {
            Some(list) => format!("{} {list}", t("Up and Down choose a value.")),
            None => t("Up and Down choose a value."),
        },
    };
    let written = |id: CommandId| {
        standard_chord(id, platform)
            .expect("an undo chord")
            .written(platform)
    };
    let around = fill(
        &t(
            "Each change can be undone: {0} and {1} undo and redo it when no typed text waits. Tab and {2}: the other settings, then the journal or the chain. Escape goes back to the block.",
        ),
        &[
            &written(CommandId::Undo),
            &written(CommandId::Redo),
            &DialogKey::PreviousControl.written(platform),
        ],
    );
    format!("{keys} {around}")
}

/// What F1 says of the setting `descriptor` in the compact row: what it is for, its
/// name, then its keys, steps and limits; the chords those of `platform`.
pub fn compact_help(descriptor: &Descriptor, platform: Platform) -> String {
    let name = descriptor.name();
    let keys = match descriptor.kind {
        Kind::Continuous | Kind::Whole => fill(
            &t(
                "{0}, from {1} to {2}. Up and Down change it by {3}, Page Up and Page Down by {4}; Home and End go to its limits.",
            ),
            &[
                &name,
                &descriptor.format(descriptor.minimum),
                &descriptor.format(descriptor.maximum),
                &step_text(descriptor, descriptor.fine),
                &step_text(descriptor, descriptor.coarse),
            ],
        ),
        Kind::Boolean => fill(&t("{0}. Up ticks it, Down clears it."), &[&name]),
        Kind::Choice(_) => fill(
            &t(
                "{0}. Up and Down go through its values; Home and End go to the first and the last.",
            ),
            &[&name],
        ),
    };
    format!(
        "{} {keys} {}",
        descriptor.purpose(platform),
        t("Left and Right: the other settings. Escape goes back to the block.")
    )
}

/// Whether a NAM block may play normalized: the engine moves the model's reference loudness to
/// -18 dB, by a correction it accepts within ±60 dB.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Normalization {
    Available { correction: f64 },
    NoModel,
    LoudnessUnknown,
    OutOfRange,
}

/// `model`: none for a block without a model, else the loudness its file declares, if any.
pub fn normalization(model: Option<Option<f64>>) -> Normalization {
    match model {
        None => Normalization::NoModel,
        Some(None) => Normalization::LoudnessUnknown,
        Some(Some(loudness)) => {
            let correction = -18.0 - loudness;
            if (-60.0..=60.0).contains(&correction) {
                Normalization::Available { correction }
            } else {
                Normalization::OutOfRange
            }
        }
    }
}

impl Normalization {
    /// Why Normalized is refused, or nothing when it is available.
    pub fn refusal_text(self) -> Option<String> {
        let reason = match self {
            Normalization::Available { .. } => return None,
            Normalization::NoModel => t("No NAM model is set on this block."),
            Normalization::LoudnessUnknown => t("The model does not give its reference loudness."),
            Normalization::OutOfRange => {
                t("The normalization correction falls outside −60 to +60 dB.")
            }
        };
        Some(fill(&t("Normalized is unavailable: {0}"), &[&reason]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chain::Node;
    use crate::text::with_locale;

    fn nam(id: &str) -> &'static Descriptor {
        for_node(&Node::block("amp"))
            .iter()
            .find(|d| d.id == id)
            .unwrap()
    }

    #[test]
    fn a_nam_block_has_its_gains_then_its_three_bands_and_output_mode_in_reading_order_and_no_switch()
     {
        let ids: Vec<&str> = for_node(&Node::block("amp")).iter().map(|d| d.id).collect();
        assert_eq!(
            ids,
            [
                GAIN,
                OUTPUT_GAIN,
                TONE_BASS,
                TONE_MIDDLE,
                TONE_TREBLE,
                OUTPUT_MODE
            ]
        );
        for gone in [
            "nam.tone.enabled",
            "nam.gate.enabled",
            "nam.gate.threshold.db",
        ] {
            assert_eq!(find(&Node::block("amp"), gone), None);
        }
    }

    #[test]
    fn a_lane_has_its_gain_balance_polarity_mute_solo_and_delay_and_a_section_its_compensation() {
        let lane = Node::lane("A", vec![]);
        let ids: Vec<&str> = for_node(&lane).iter().map(|d| d.id).collect();
        assert_eq!(ids, [GAIN, PAN, INVERT, MUTE, SOLO, LANE_DELAY]);
        let section = Node::section("par", vec![lane.clone()]);
        let compensate = find(&section, COMPENSATE).unwrap();
        // Latency compensation is on until the user turns it off.
        assert_eq!((compensate.kind, compensate.default), (Kind::Boolean, 1.0));
        assert_eq!(for_node(&section).len(), 1);
        let pan = find(&lane, PAN).unwrap();
        assert_eq!((pan.minimum, pan.maximum, pan.default), (-1.0, 1.0, 0.0));
        assert_eq!(pan.step(0.0, 1, false), 0.01);
        assert_eq!(pan.step(0.0, -1, true), -0.1);
        let delay = find(&lane, LANE_DELAY).unwrap();
        assert_eq!(
            (delay.minimum, delay.maximum, delay.default),
            (0.0, 250.0, 0.0)
        );
        assert_eq!(find(&lane, MUTE).unwrap().kind, Kind::Boolean);
        assert_eq!(find(&lane, OUTPUT_GAIN), None);
        assert_eq!(find(&Node::block("amp"), PAN), None);
    }

    #[test]
    fn the_lane_settings_are_named_in_french_with_their_unit() {
        with_locale("fr", || {
            let lane = Node::lane("A", vec![]);
            let labels: Vec<String> = for_node(&lane).iter().map(|d| d.label()).collect();
            assert_eq!(
                labels,
                [
                    "Volume de la voie, décibels",
                    "Panoramique",
                    "Inverser la polarité",
                    "Couper cette voie",
                    "Écouter cette voie seule",
                    "Retard de la voie, millisecondes",
                ]
            );
            let delay = find(&lane, LANE_DELAY).unwrap();
            assert_eq!(delay.format(12.5), "12,5 ms");
            assert_eq!(delay.parse("12,5 ms"), Ok(12.5));
            assert_eq!(find(&lane, PAN).unwrap().format(-0.25), "25 % à gauche");
            let section = Node::section("par", vec![lane]);
            assert_eq!(
                find(&section, COMPENSATE).unwrap().label(),
                "Compenser les différences de latence"
            );
        });
    }

    fn pan() -> &'static Descriptor {
        find(&Node::lane("A", vec![]), PAN).unwrap()
    }

    #[test]
    fn a_lanes_pan_is_read_with_its_side_in_french_and_in_english() {
        with_locale("fr", || {
            assert_eq!(pan().label(), "Panoramique");
            assert_eq!(pan().format(0.0), "Centre");
            assert_eq!(pan().format(-0.3), "30 % à gauche");
            assert_eq!(pan().format(1.0), "100 % à droite");
            assert_eq!(pan().format(0.125), "12,5 % à droite");
        });
        with_locale("en", || {
            assert_eq!(pan().label(), "Pan");
            assert_eq!(pan().format(0.0), "Centre");
            assert_eq!(pan().format(-0.3), "30% left");
            assert_eq!(pan().format(1.0), "100% right");
            assert_eq!(pan().format(0.125), "12.5% right");
        });
    }

    #[test]
    fn a_typed_pan_takes_its_side_from_a_letter_a_sign_or_its_written_form() {
        with_locale("fr", || {
            for (typed, value) in [
                ("25 g", -0.25),
                ("g25", -0.25),
                ("25 d", 0.25),
                ("d25", 0.25),
                ("-25", -0.25),
                ("25", 0.25),
                ("12,5 G", -0.125),
                ("25 %", 0.25),
                ("30 % à gauche", -0.3),
                ("100 % à droite", 1.0),
                ("Centre", 0.0),
                ("0", 0.0),
            ] {
                assert_eq!(pan().parse(typed), Ok(value), "{typed:?}");
            }
            for refused in ["101", "101 g", "abc", "25 x", "-25 g", "g", "", "25 l"] {
                assert_eq!(pan().parse(refused), Err(Refused), "{refused:?}");
            }
            assert_eq!(
                pan().refusal_text(),
                "Saisissez une valeur comprise entre 100 % à gauche et 100 % à droite. L’unité est facultative."
            );
        });
        with_locale("en", || {
            for (typed, value) in [
                ("25 l", -0.25),
                ("l25", -0.25),
                ("25 R", 0.25),
                ("r25", 0.25),
                ("12.5% left", -0.125),
                ("centre", 0.0),
            ] {
                assert_eq!(pan().parse(typed), Ok(value), "{typed:?}");
            }
            assert_eq!(pan().parse("25 g"), Err(Refused));
        });
    }

    #[test]
    fn the_pans_help_says_what_is_heard_then_its_steps_and_limits_with_their_side() {
        with_locale("fr", || {
            let help = setting_help(pan(), Platform::Windows);
            assert!(
                help.starts_with(
                    "Au centre, les deux côtés jouent à plein volume. Vers un côté, l’autre côté baisse, jusqu’au silence à 100 %. \
                     Le son stéréo de la voie est conservé. Ctrl+Maj+gauche et Ctrl+Maj+droite le déplacent depuis la chaîne, \
                     Ctrl+Maj+Origine le remet au centre. Panoramique. Haut et Bas changent la valeur de 1 % ; \
                     Page précédente et Page suivante de 10 %. Les limites vont de 100 % à gauche à 100 % à droite."
                ),
                "{help}"
            );
        });
    }

    #[test]
    fn a_pan_command_says_the_lane_and_its_pan_and_when_nothing_changed() {
        with_locale("fr", || {
            assert_eq!(
                pan_result_text("Voie 2", -0.3, true),
                "Voie 2 : 30 % à gauche."
            );
            assert_eq!(
                pan_result_text("Voie 2", -1.0, false),
                "Voie 2 : 100 % à gauche, pas de changement."
            );
        });
        with_locale("en", || {
            assert_eq!(pan_result_text("Lane 2", 0.0, true), "Lane 2: Centre.");
        });
    }

    /// `(id, minimum, maximum, default, fine, coarse)` of each setting `node` shows.
    fn described_node(node: &Node) -> Vec<(&'static str, f64, f64, f64, f64, f64)> {
        for_node(node)
            .iter()
            .map(|d| (d.id, d.minimum, d.maximum, d.default, d.fine, d.coarse))
            .collect()
    }

    /// `(id, minimum, maximum, default, fine, coarse)` of each setting of a new `processor`.
    fn described(processor: Processor) -> Vec<(&'static str, f64, f64, f64, f64, f64)> {
        described_node(&Node::block_of(processor, "fx"))
    }

    /// A new compressor of the type Studio.
    fn studio() -> Node {
        let mut node = Node::block_of(Processor::Compressor, "fx");
        let kind = find(&node, COMPRESSOR_TYPE).unwrap();
        node.parameters.set(kind, STUDIO);
        node
    }

    #[test]
    fn each_effect_has_its_settings_in_reading_order() {
        assert_eq!(
            described(Processor::Gain),
            [
                ("boost.type", 0.0, 2.0, 0.0, 1.0, 1.0),
                ("gain.db", -60.0, 24.0, 6.0, 0.1, 1.0),
            ]
        );
        assert_eq!(
            described(Processor::Delay),
            [
                ("delay.preset", 0.0, 7.0, 0.0, 1.0, 1.0),
                ("delay.mode", 0.0, 2.0, 0.0, 1.0, 1.0),
                ("delay.sync", 0.0, 1.0, 0.0, 1.0, 1.0),
                ("delay.time.ms", 1.0, 2000.0, 400.0, 1.0, 10.0),
                ("delay.division", 0.0, 13.0, 5.0, 1.0, 1.0),
                ("delay.tempo.bpm", 20.0, 300.0, 120.0, 0.1, 1.0),
                ("delay.feedback.percent", 0.0, 95.0, 25.0, 0.1, 1.0),
                ("delay.mix.percent", 0.0, 100.0, 25.0, 0.1, 1.0),
                ("delay.width.percent", 0.0, 100.0, 100.0, 0.1, 1.0),
                ("delay.right.first", 0.0, 1.0, 0.0, 1.0, 1.0),
                ("delay.spread.ms", 0.0, 1000.0, 20.0, 1.0, 10.0),
                ("delay.right.ahead", 0.0, 1.0, 0.0, 1.0, 1.0),
                ("delay.lowcut.hz", 20.0, 1000.0, 20.0, 1.0, 10.0),
                ("delay.highcut.hz", 1000.0, 20000.0, 20000.0, 10.0, 100.0),
                ("delay.low.hz", 50.0, 500.0, 200.0, 1.0, 10.0),
                ("delay.low.db", -12.0, 12.0, 0.0, 0.1, 1.0),
                ("delay.mid.hz", 200.0, 5000.0, 1000.0, 10.0, 100.0),
                ("delay.mid.db", -12.0, 12.0, 0.0, 0.1, 1.0),
                ("delay.mid.q", 0.3, 4.0, 0.7, 0.1, 0.5),
                ("delay.high.hz", 1000.0, 10000.0, 4000.0, 10.0, 100.0),
                ("delay.high.db", -12.0, 12.0, 0.0, 0.1, 1.0),
                ("delay.model.input.db", -24.0, 24.0, 0.0, 0.1, 1.0),
                ("delay.model.output.db", -24.0, 24.0, 0.0, 0.1, 1.0),
            ]
        );
        assert_eq!(
            described(Processor::Reverb),
            [
                ("reverb.type", 0.0, 3.0, 0.0, 1.0, 1.0),
                ("reverb.decay.percent", 0.0, 100.0, 50.0, 0.1, 1.0),
                ("reverb.damping.percent", 0.0, 100.0, 50.0, 0.1, 1.0),
                ("reverb.mix.percent", 0.0, 100.0, 25.0, 0.1, 1.0),
                ("reverb.width.percent", 0.0, 100.0, 100.0, 0.1, 1.0),
            ]
        );
        // A new compressor is of the type Pedal.
        assert_eq!(
            described(Processor::Compressor),
            [
                ("compressor.type", 0.0, 1.0, 0.0, 1.0, 1.0),
                ("pedal.compressor.sustain", 0.0, 10.0, 5.0, 0.1, 1.0),
                ("pedal.compressor.attack", 0.0, 1.0, 0.0, 1.0, 1.0),
                ("pedal.compressor.mix.percent", 0.0, 100.0, 100.0, 0.1, 1.0),
                ("pedal.compressor.level.db", -24.0, 24.0, 0.0, 0.1, 1.0),
            ]
        );
        assert_eq!(
            described_node(&studio()),
            [
                ("compressor.type", 0.0, 1.0, 0.0, 1.0, 1.0),
                ("compressor.preset", 0.0, 4.0, 0.0, 1.0, 1.0),
                ("compressor.threshold.db", -60.0, 0.0, -18.0, 0.1, 1.0),
                ("compressor.ratio", 1.0, 20.0, 4.0, 0.1, 1.0),
                ("compressor.attack.ms", 0.1, 100.0, 10.0, 0.1, 1.0),
                ("compressor.release.ms", 10.0, 2000.0, 100.0, 1.0, 10.0),
                ("compressor.output.gain.db", -24.0, 24.0, 0.0, 0.1, 1.0),
                ("compressor.mix.percent", 0.0, 100.0, 100.0, 0.1, 1.0),
            ]
        );
        assert_eq!(
            described(Processor::NoiseGate),
            [
                ("gate.threshold.db", -100.0, 0.0, -80.0, 0.1, 1.0),
                ("gate.release.ms", 5.0, 500.0, 50.0, 1.0, 10.0),
                ("gate.hold.ms", 0.0, 200.0, 20.0, 1.0, 10.0),
                ("gate.range.db", 20.0, 80.0, 80.0, 0.1, 1.0),
            ]
        );
        // The level in a block gain's steps, the mix at 100 % to play the response alone.
        assert_eq!(
            described(Processor::Convolution),
            [
                ("convolution.level.db", -24.0, 24.0, 0.0, 0.1, 1.0),
                ("convolution.mix.percent", 0.0, 100.0, 100.0, 0.1, 1.0),
            ]
        );
        let all = [
            Node::block_of(Processor::Gain, "fx"),
            Node::block_of(Processor::Delay, "fx"),
            Node::block_of(Processor::Reverb, "fx"),
            Node::block_of(Processor::Compressor, "fx"),
            studio(),
            Node::block_of(Processor::NoiseGate, "fx"),
            Node::block_of(Processor::Convolution, "fx"),
        ];
        for node in &all {
            assert!(for_node(node).iter().all(|d| {
                d.kind == Kind::Continuous
                    || [
                        BOOST_TYPE,
                        REVERB_TYPE,
                        COMPRESSOR_TYPE,
                        COMPRESSOR_PRESET,
                        PEDAL_ATTACK,
                        DELAY_MODE,
                        DELAY_PRESET,
                        DELAY_SYNC,
                        DELAY_DIVISION,
                        DELAY_RIGHT_FIRST,
                        DELAY_SPREAD,
                        DELAY_RIGHT_AHEAD,
                    ]
                    .contains(&d.id)
            }));
        }
    }

    #[test]
    fn a_delay_chooses_its_mode_among_normal_ping_pong_and_offset_normal_by_default() {
        let delay = Node::block_of(Processor::Delay, "fx");
        let mode = find(&delay, DELAY_MODE).unwrap();
        assert_eq!(mode.kind, Kind::Choice(&[0.0, 1.0, 2.0]));
        assert_eq!(delay.parameters.value(mode), NORMAL);
        assert!(!mode.is_valid(0.5));
        assert!(!mode.is_valid(3.0));
        let names = |locale| {
            with_locale(locale, || {
                let mut all = vec![mode.label()];
                all.extend([NORMAL, PING_PONG, OFFSET].map(|v| mode.choice_label(v)));
                all
            })
        };
        assert_eq!(names("en"), ["Mode", "Normal", "Ping-pong", "Offset"]);
        assert_eq!(names("fr"), ["Mode", "Normal", "Ping-pong", "Décalage"]);
        // The spread is a whole number of milliseconds, stepped by 1 and by 10.
        let spread = find(&delay, DELAY_SPREAD).unwrap();
        assert_eq!(spread.kind, Kind::Whole);
        assert_eq!(spread.parse("35 ms"), Ok(35.0));
        assert_eq!(spread.parse("20.5"), Err(Refused));
        assert_eq!(spread.parse("1001"), Err(Refused));
        assert_eq!(spread.step(20.0, 1, false), 21.0);
        assert_eq!(spread.step(20.0, -1, true), 10.0);
        assert_eq!(spread.step(0.0, -1, false), 0.0);
    }

    /// A delay preset sets the delay's mode, time and EQ; touching one of them makes it Custom,
    /// and the others (tempo, width, the loop model's drive and level) stay as they are.
    #[test]
    fn a_delay_preset_sets_its_values_and_a_touch_makes_it_custom() {
        let mut delay = Node::block_of(Processor::Delay, "fx");
        let value = |node: &Node, id| node.parameters.value(find(node, id).unwrap());
        let set = |node: &mut Node, id, v| {
            let d = find(node, id).unwrap();
            node.parameters.set(d, v);
            follow(node, id, v);
        };
        set(&mut delay, DELAY_TEMPO, 96.0);
        set(&mut delay, DELAY_MODEL_DRIVE, 6.0);
        set(&mut delay, DELAY_PRESET, TAPE_ECHO);
        assert_eq!(value(&delay, DELAY_TIME), 330.0);
        assert_eq!(value(&delay, DELAY_HIGH_CUT), 4000.0);
        assert_eq!(value(&delay, DELAY_MID_GAIN), 3.0);
        assert_eq!(value(&delay, DELAY_SYNC), 0.0);
        assert_eq!(
            value(&delay, DELAY_TEMPO),
            96.0,
            "the tempo is the player's"
        );
        assert_eq!(value(&delay, DELAY_MODEL_DRIVE), 6.0, "so is the drive");
        set(&mut delay, DELAY_PRESET, PING_PONG_EIGHTHS);
        assert_eq!(value(&delay, DELAY_MODE), PING_PONG);
        assert_eq!(value(&delay, DELAY_SYNC), 1.0);
        assert_eq!(value(&delay, DELAY_DIVISION), EIGHTH);
        assert_eq!(value(&delay, DELAY_PRESET), PING_PONG_EIGHTHS);
        set(&mut delay, DELAY_WIDTH, 50.0);
        assert_eq!(
            value(&delay, DELAY_PRESET),
            PING_PONG_EIGHTHS,
            "width is not the preset's"
        );
        set(&mut delay, DELAY_HIGH_CUT, 5000.0);
        assert_eq!(value(&delay, DELAY_PRESET), DELAY_CUSTOM);
        // Every preset's values are within their settings' limits.
        for preset in DELAY_PRESETS.into_iter().skip(1) {
            for (id, v) in DELAY_PROFILED
                .into_iter()
                .zip(delay_profile(preset).unwrap())
            {
                assert!(find(&delay, id).unwrap().is_valid(v), "{preset} {id} {v}");
            }
        }
        // The compressor's presets are not the delay's.
        assert!(find(&delay, COMPRESSOR_PRESET).is_none());
    }

    /// Which of a delay's settings act, in each of its modes.
    #[test]
    fn a_delays_settings_act_according_to_its_mode_and_keep_their_values_while_they_do_not() {
        let mut delay = Node::block_of(Processor::Delay, "fx");
        let mode = find(&delay, DELAY_MODE).unwrap();
        let spread = find(&delay, DELAY_SPREAD).unwrap();
        delay.parameters.set(spread, 150.0);
        let active = |node: &Node| -> Vec<&str> {
            for_node(node)
                .iter()
                .filter(|d| is_active(node, d))
                .map(|d| d.id)
                .collect()
        };
        // The EQ and the loop model's drive and level always act.
        const TAIL: [&str; 11] = [
            DELAY_LOW_CUT,
            DELAY_HIGH_CUT,
            DELAY_LOW_FREQUENCY,
            DELAY_LOW_GAIN,
            DELAY_MID_FREQUENCY,
            DELAY_MID_GAIN,
            DELAY_MID_Q,
            DELAY_HIGH_FREQUENCY,
            DELAY_HIGH_GAIN,
            DELAY_MODEL_DRIVE,
            DELAY_MODEL_LEVEL,
        ];
        let with_tail = |head: &[&'static str]| -> Vec<&'static str> {
            head.iter().copied().chain(TAIL).collect()
        };
        assert_eq!(
            active(&delay),
            with_tail(&[
                DELAY_PRESET,
                DELAY_MODE,
                DELAY_SYNC,
                DELAY_TIME,
                DELAY_FEEDBACK,
                DELAY_MIX
            ])
        );
        delay.parameters.set(mode, PING_PONG);
        assert_eq!(
            active(&delay),
            with_tail(&[
                DELAY_PRESET,
                DELAY_MODE,
                DELAY_SYNC,
                DELAY_TIME,
                DELAY_FEEDBACK,
                DELAY_MIX,
                DELAY_WIDTH,
                DELAY_RIGHT_FIRST
            ])
        );
        delay.parameters.set(mode, OFFSET);
        assert_eq!(
            active(&delay),
            with_tail(&[
                DELAY_PRESET,
                DELAY_MODE,
                DELAY_SYNC,
                DELAY_TIME,
                DELAY_FEEDBACK,
                DELAY_MIX,
                DELAY_WIDTH,
                DELAY_SPREAD,
                DELAY_RIGHT_AHEAD
            ])
        );
        // Synced, the note value and the tempo take the time's place.
        delay.parameters.set(mode, NORMAL);
        let sync = find(&delay, DELAY_SYNC).unwrap();
        delay.parameters.set(sync, 1.0);
        assert_eq!(
            active(&delay),
            with_tail(&[
                DELAY_PRESET,
                DELAY_MODE,
                DELAY_SYNC,
                DELAY_DIVISION,
                DELAY_TEMPO,
                DELAY_FEEDBACK,
                DELAY_MIX
            ])
        );
        delay.parameters.set(sync, 0.0);
        // Every mode shows all the settings, and an inactive one keeps its value.
        assert_eq!(for_node(&delay).len(), 23);
        assert_eq!(delay.parameters.value(spread), 150.0);
        // The other blocks' settings always act.
        for node in [
            Node::block("amp"),
            Node::block_of(Processor::Reverb, "fx"),
            studio(),
            Node::block_of(Processor::Compressor, "fx"),
        ] {
            assert!(for_node(&node).iter().all(|d| is_active(&node, d)));
        }
    }

    #[test]
    fn a_new_boost_has_a_gain_of_6_db_and_a_new_nam_block_an_input_gain_of_0_db() {
        let gain = |processor| {
            let node = Node::block_of(processor, "fx");
            node.parameters.value(find(&node, GAIN).unwrap())
        };
        assert_eq!(gain(Processor::Gain), 6.0);
        assert_eq!(gain(Processor::Nam), 0.0);
    }

    #[test]
    fn a_boost_chooses_its_type_among_clean_treble_and_mid_clean_by_default() {
        let boost = Node::block_of(Processor::Gain, "fx");
        let kind = find(&boost, BOOST_TYPE).unwrap();
        assert_eq!(kind.kind, Kind::Choice(&[0.0, 1.0, 2.0]));
        assert_eq!(boost.parameters.value(kind), CLEAN);
        assert_eq!(kind.step(CLEAN, 1, false), TREBLE);
        assert_eq!(kind.step(MID, 1, false), MID);
        assert!(!kind.is_valid(0.5));
        assert!(!kind.is_valid(3.0));
        let names = |locale| {
            with_locale(locale, || {
                let mut all = vec![kind.label()];
                all.extend([CLEAN, TREBLE, MID].map(|v| kind.choice_label(v)));
                all
            })
        };
        assert_eq!(names("en"), ["Type", "Clean", "Treble", "Middle"]);
        assert_eq!(names("fr"), ["Type", "Propre", "Aigus", "Médiums"]);
        // The NAM block keeps its input gain and has no type.
        let nam = Node::block_of(Processor::Nam, "amp");
        assert_eq!(find(&nam, BOOST_TYPE), None);
        with_locale("fr", || {
            assert_eq!(find(&nam, GAIN).unwrap().label(), "Gain d’entrée, décibels")
        });
    }

    #[test]
    fn a_reverb_chooses_its_type_among_digital_room_plate_and_spring_digital_by_default() {
        let reverb = Node::block_of(Processor::Reverb, "fx");
        let kind = find(&reverb, REVERB_TYPE).unwrap();
        assert_eq!(kind.kind, Kind::Choice(&[0.0, 1.0, 2.0, 3.0]));
        assert_eq!(reverb.parameters.value(kind), DIGITAL);
        assert_eq!(kind.step(DIGITAL, 1, false), ROOM);
        assert_eq!(kind.step(SPRING, 1, false), SPRING);
        assert!(!kind.is_valid(1.5));
        assert!(!kind.is_valid(4.0));
        let names = |locale| {
            with_locale(locale, || {
                let mut all = vec![kind.label()];
                all.extend([DIGITAL, ROOM, PLATE, SPRING].map(|v| kind.choice_label(v)));
                all
            })
        };
        assert_eq!(names("en"), ["Type", "Digital", "Room", "Plate", "Spring"]);
        assert_eq!(
            names("fr"),
            ["Type", "Numérique", "Pièce", "Plaque", "Ressort"]
        );
    }

    #[test]
    fn a_compressor_chooses_its_type_between_pedal_and_studio_pedal_by_default() {
        let compressor = Node::block_of(Processor::Compressor, "fx");
        let kind = find(&compressor, COMPRESSOR_TYPE).unwrap();
        assert_eq!(kind.kind, Kind::Choice(&[0.0, 1.0]));
        assert_eq!(compressor.parameters.value(kind), PEDAL);
        assert_eq!(kind.step(PEDAL, 1, false), STUDIO);
        assert_eq!(kind.step(STUDIO, 1, false), STUDIO);
        assert!(!kind.is_valid(0.5));
        assert!(!kind.is_valid(2.0));
        let names = |locale| {
            with_locale(locale, || {
                let mut all = vec![kind.label()];
                all.extend([PEDAL, STUDIO].map(|v| kind.choice_label(v)));
                all
            })
        };
        assert_eq!(names("en"), ["Type", "Pedal", "Studio"]);
        assert_eq!(names("fr"), ["Type", "Pédale", "Studio"]);
    }

    #[test]
    fn a_compressor_keeps_the_values_of_the_type_it_does_not_show() {
        let mut node = Node::block_of(Processor::Compressor, "fx");
        let sustain = find(&node, PEDAL_SUSTAIN).unwrap();
        node.parameters.set(sustain, 7.5);
        let kind = find(&node, COMPRESSOR_TYPE).unwrap();
        node.parameters.set(kind, STUDIO);
        // Studio shows none of Pedal's settings, but holds them, and they stay settable.
        assert!(for_node(&node).iter().all(|d| d.id != PEDAL_SUSTAIN));
        assert_eq!(find(&node, PEDAL_SUSTAIN), Some(sustain));
        let ratio = find(&node, COMPRESSOR_RATIO).unwrap();
        node.parameters.set(ratio, 8.0);
        node.parameters.set(kind, PEDAL);
        assert!(for_node(&node).iter().all(|d| d.id != COMPRESSOR_RATIO));
        assert_eq!(node.parameters.value(sustain), 7.5);
        node.parameters.set(kind, STUDIO);
        assert_eq!(node.parameters.value(ratio), 8.0);
        // Another block holds neither.
        assert_eq!(
            find(&Node::block_of(Processor::Delay, "fx"), PEDAL_SUSTAIN),
            None
        );
    }

    #[test]
    fn effect_settings_say_their_units_in_french() {
        with_locale("fr", || {
            let labels = |processor| -> Vec<(String, String)> {
                for_node(&Node::block_of(processor, "fx"))
                    .iter()
                    .map(|d| (d.label(), d.format(d.default)))
                    .collect()
            };
            let pairs = |list: &[(&str, &str)]| -> Vec<(String, String)> {
                list.iter()
                    .map(|(a, b)| (a.to_string(), b.to_string()))
                    .collect()
            };
            assert_eq!(
                labels(Processor::Gain),
                pairs(&[("Type", "0"), ("Gain d’entrée, décibels", "6 dB")])
            );
            assert_eq!(
                labels(Processor::Delay),
                pairs(&[
                    ("Préréglage", "0"),
                    ("Mode", "0"),
                    ("Synchro au tempo", "0"),
                    ("Durée, millisecondes", "400 ms"),
                    ("Valeur de note", "5"),
                    ("Tempo, battements par minute", "120 BPM"),
                    ("Réinjection, pour cent", "25 %"),
                    ("Mélange, pour cent", "25 %"),
                    ("Largeur, pour cent", "100 %"),
                    ("Premier écho à droite", "0"),
                    ("Écart, millisecondes", "20 ms"),
                    ("Droite en avance", "0"),
                    ("Coupe-bas des répétitions, hertz", "20 Hz"),
                    ("Coupe-haut des répétitions, hertz", "20000 Hz"),
                    ("Fréquence du plateau grave, hertz", "200 Hz"),
                    ("Gain du plateau grave, décibels", "0 dB"),
                    ("Fréquence de la bande médium, hertz", "1000 Hz"),
                    ("Gain de la bande médium, décibels", "0 dB"),
                    ("Largeur de la bande médium (Q)", "0,7"),
                    ("Fréquence du plateau aigu, hertz", "4000 Hz"),
                    ("Gain du plateau aigu, décibels", "0 dB"),
                    ("Gain d’entrée du modèle de boucle, décibels", "0 dB"),
                    ("Niveau du modèle de boucle, décibels", "0 dB"),
                ])
            );
            assert_eq!(
                labels(Processor::Reverb),
                pairs(&[
                    ("Type", "0"),
                    ("Persistance, pour cent", "50 %"),
                    ("Amortissement des aigus, pour cent", "50 %"),
                    ("Mélange, pour cent", "25 %"),
                    ("Largeur, pour cent", "100 %"),
                ])
            );
            let shown = |node: &Node| -> Vec<(String, String)> {
                for_node(node)
                    .iter()
                    .map(|d| (d.label(), d.format(d.default)))
                    .collect()
            };
            assert_eq!(
                shown(&studio()),
                pairs(&[
                    ("Type", "0"),
                    ("Préréglage", "0"),
                    ("Seuil, décibels pleine échelle", "-18 dBFS"),
                    ("Ratio", "4"),
                    ("Attaque, millisecondes", "10 ms"),
                    ("Relâchement, millisecondes", "100 ms"),
                    ("Gain de sortie, décibels", "0 dB"),
                    ("Mélange, pour cent", "100 %"),
                ])
            );
            let preset = find(
                &Node::block_of(Processor::Compressor, "fx"),
                COMPRESSOR_PRESET,
            );
            let preset = preset.unwrap();
            assert_eq!(
                [CUSTOM, LIGHT, SUSTAIN, SQUASH, LIMITER].map(|v| preset.choice_label(v)),
                ["Personnalisé", "Léger", "Sustain", "Squash", "Limiteur"]
            );
            assert_eq!(
                labels(Processor::NoiseGate),
                pairs(&[
                    ("Seuil, décibels pleine échelle", "-80 dBFS"),
                    ("Relâchement, millisecondes", "50 ms"),
                    ("Maintien, millisecondes", "20 ms"),
                    ("Plage, décibels", "80 dB"),
                ])
            );
            assert_eq!(
                labels(Processor::Compressor),
                pairs(&[
                    ("Type", "0"),
                    ("Sustain", "5"),
                    ("Attaque", "0"),
                    ("Mélange, pour cent", "100 %"),
                    ("Niveau, décibels", "0 dB"),
                ])
            );
            assert_eq!(
                labels(Processor::Convolution),
                pairs(&[
                    ("Niveau, décibels", "0 dB"),
                    ("Mélange, pour cent", "100 %")
                ])
            );
            let attack = find(&Node::block_of(Processor::Compressor, "fx"), PEDAL_ATTACK).unwrap();
            assert_eq!(
                [FAST, SLOW].map(|v| attack.choice_label(v)),
                ["Rapide", "Lente"]
            );
            let time = find(&Node::block_of(Processor::Delay, "fx"), DELAY_TIME).unwrap();
            assert_eq!(time.parse("250 ms"), Ok(250.0));
            assert_eq!(time.parse("0,5"), Err(Refused));
            let mix = find(&Node::block_of(Processor::Delay, "fx"), DELAY_MIX).unwrap();
            assert_eq!(mix.parse("12,5 %"), Ok(12.5));
            let threshold = &for_node(&studio())[2];
            assert_eq!(threshold.parse("-20 dBFS"), Ok(-20.0));
            assert_eq!(
                threshold.refusal_text(),
                "Saisissez une valeur comprise entre -60 dBFS et 0 dBFS. L’unité est facultative."
            );
        });
    }

    #[test]
    fn the_output_gain_describes_its_limits_steps_and_default() {
        let gain = nam(OUTPUT_GAIN);
        assert_eq!(
            (gain.minimum, gain.maximum, gain.default),
            (-40.0, 40.0, 0.0)
        );
        assert_eq!(gain.step(0.0, 1, false), 0.1);
        assert_eq!(gain.step(0.0, -1, true), -1.0);
        // Steps add up in decimal: no 0.30000000000000004.
        let three = (0..3).fold(0.0, |v, _| gain.step(v, 1, false));
        assert_eq!(three, 0.3);
        // An exact value typed off the grid keeps its digits.
        assert_eq!(gain.step(1.234, 1, false), 1.334);
        assert_eq!(gain.step(39.95, 1, true), 40.0);
        assert_eq!(gain.step(-40.0, -1, false), -40.0);
        assert_eq!(gain.step(40.0, 1, true), 40.0);
        assert_eq!(gain.step(-39.5, -1, true), -40.0);
        assert_eq!(gain.step(-40.0, -1, true), -40.0);
    }

    #[test]
    fn booleans_and_choices_step_through_their_values() {
        let mute = find(&Node::lane("A", vec![]), MUTE).unwrap();
        assert_eq!(mute.kind, Kind::Boolean);
        assert_eq!(mute.step(0.0, 1, false), 1.0);
        assert_eq!(mute.step(1.0, 1, true), 1.0);
        let mode = nam(OUTPUT_MODE);
        assert_eq!(mode.step(0.0, 1, false), 1.0);
        assert_eq!(mode.step(1.0, -1, false), 0.0);
        assert!(mode.is_valid(1.0));
        assert!(!mode.is_valid(0.5));
        assert!(!mute.is_valid(2.0));
        assert!(!nam(GAIN).is_valid(f64::NAN));
    }

    #[test]
    fn values_are_written_and_read_with_the_languages_separator() {
        with_locale("fr", || {
            let gain = nam(OUTPUT_GAIN);
            assert_eq!(gain.format(-17.9), "-17,9 dB");
            assert_eq!(gain.format(0.0), "0 dB");
            assert_eq!(nam(TONE_BASS).format(5.5), "5,5");
            assert_eq!(gain.label(), "Volume de sortie, décibels");
            assert_eq!(nam(TONE_BASS).label(), "Basses");
            assert_eq!(gain.parse("-17,9"), Ok(-17.9));
            assert_eq!(gain.parse(" 3,5 dB "), Ok(3.5));
            assert_eq!(gain.parse("+2db"), Ok(2.0));
            // A point is no thousands separator here: it is taken for a decimal one too.
            assert_eq!(gain.parse("1.5"), Ok(1.5));
            assert_eq!(nam(OUTPUT_MODE).choice_label(1.0), "Normalisé");
        });
    }

    #[test]
    fn values_are_written_and_read_with_the_languages_separator_in_english() {
        with_locale("en", || {
            let gain = nam(OUTPUT_GAIN);
            assert_eq!(gain.format(-17.9), "-17.9 dB");
            assert_eq!(gain.label(), "Output volume, decibels");
            assert_eq!(nam(OUTPUT_MODE).choice_label(0.0), "Raw");
        });
    }

    #[test]
    fn a_typed_value_out_of_limits_or_not_a_number_is_refused_and_says_the_limits() {
        with_locale("fr", || {
            let gain = nam(OUTPUT_GAIN);
            assert_eq!(gain.parse("41"), Err(Refused));
            assert_eq!(gain.parse("abc"), Err(Refused));
            assert_eq!(gain.parse("inf"), Err(Refused));
            assert_eq!(gain.parse(""), Err(Refused));
            assert_eq!(
                gain.refusal_text(),
                "Saisissez une valeur comprise entre -40 dB et 40 dB. L’unité est facultative."
            );
        });
    }

    #[test]
    fn a_node_reads_its_default_until_a_value_is_set_and_a_default_is_not_stored() {
        let mut parameters = Parameters::default();
        let gain = nam(OUTPUT_GAIN);
        assert_eq!(parameters.value(gain), 0.0);
        parameters.set(gain, 6.0);
        assert_eq!(parameters.value(gain), 6.0);
        parameters.set(gain, 0.0);
        assert_eq!(parameters, Parameters::default());
    }

    #[test]
    fn the_help_of_a_setting_gives_its_steps_and_limits_from_its_descriptor() {
        with_locale("fr", || {
            let help = setting_help(nam(OUTPUT_GAIN), Platform::Windows);
            assert!(
                help.contains(
                    ". Volume de sortie, décibels. Haut et Bas changent la valeur de 0,1 dB ; Page précédente et Page suivante de 1 dB. \
                     Les limites vont de -40 dB à 40 dB."
                ),
                "{help}"
            );
            assert!(help.ends_with("Échap revient au bloc."), "{help}");
            assert!(!help.contains("F6"), "{help}");
            let mute = find(&Node::lane("A", vec![]), MUTE).unwrap();
            assert!(help_text(mute, Platform::Windows).starts_with("Espace"));
        });
    }

    #[test]
    fn no_setting_help_names_f6_in_any_language() {
        for language in std::iter::once("en").chain(crate::lexicon::LANGUAGES) {
            with_locale(language, || {
                for descriptor in every_setting() {
                    let help = setting_help(descriptor, Platform::Windows);
                    assert!(!help.contains("F6"), "{language} {}: {help}", descriptor.id);
                }
            });
        }
    }

    /// Every setting of every node, both compressor types included.
    fn every_setting() -> Vec<&'static Descriptor> {
        [
            &NAM[..],
            &BOOST,
            &DELAY,
            &REVERB,
            &COMPRESSOR_HELD,
            &NOISE_GATE,
            &CONVOLUTION,
            &LANE,
            &SECTION,
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    #[test]
    fn every_setting_says_what_it_is_for_then_its_name_and_keys_in_every_language() {
        for language in ["en", "fr"] {
            with_locale(language, || {
                for descriptor in every_setting() {
                    let purpose = descriptor.purpose(Platform::Windows);
                    assert!(
                        purpose.len() > 1 && purpose.ends_with('.'),
                        "{language} {}: {purpose:?}",
                        descriptor.id
                    );
                    let help = setting_help(descriptor, Platform::Windows);
                    assert!(
                        help.starts_with(&format!("{purpose} {}. ", descriptor.label())),
                        "{language}: {help}"
                    );
                    assert!(
                        help.ends_with(&help_text(descriptor, Platform::Windows)),
                        "{help}"
                    );
                }
            });
        }
        for descriptor in every_setting() {
            let english = with_locale("en", || descriptor.purpose(Platform::Windows));
            let french = with_locale("fr", || descriptor.purpose(Platform::Windows));
            assert_ne!(english, french, "{} untranslated", descriptor.id);
        }
    }

    /// A boost's gain, a NAM block's input gain and a lane's volume share the id `gain.db`.
    #[test]
    fn a_boosts_gain_a_nam_blocks_input_gain_and_a_lanes_volume_each_say_their_own_purpose() {
        with_locale("en", || {
            let boost = BOOST[1].purpose(Platform::Windows);
            let input = nam(GAIN).purpose(Platform::Windows);
            let lane = LANE[0].purpose(Platform::Windows);
            assert_ne!(boost, input);
            assert_ne!(lane, input);
            assert_ne!(lane, boost);
        });
    }

    /// F1 in the compact row: the setting's purpose, then its keys by its kind, then the way back to
    /// the block.
    #[test]
    fn the_compact_help_of_a_setting_gives_its_purpose_then_its_keys_by_its_kind() {
        with_locale("fr", || {
            assert_eq!(
                compact_help(nam(OUTPUT_GAIN), Platform::Windows),
                "Règle le niveau du bloc après le modèle et sa réponse impulsionnelle, pour l’accorder aux autres blocs. \
                 Volume de sortie, de -40 dB à 40 dB. Haut et Bas le changent de 0,1 dB, Page précédente et Page suivante de 1 dB ; \
                 Origine et Fin le mettent à ses limites. Gauche et Droite : les autres réglages. Échap ramène au bloc."
            );
            let mute = LANE.iter().find(|d| d.id == MUTE).unwrap();
            assert!(
                compact_help(mute, Platform::Windows).ends_with(
                    "Couper cette voie. Haut le coche, Bas le décoche. Gauche et Droite : les autres réglages. Échap ramène au bloc."
                ),
                "{}",
                compact_help(mute, Platform::Windows)
            );
            assert!(
                compact_help(nam(OUTPUT_MODE), Platform::Windows).contains(
                    "Mode de sortie NAM. Haut et Bas parcourent ses valeurs ; Origine et Fin vont à la première et à la dernière."
                ),
                "{}",
                compact_help(nam(OUTPUT_MODE), Platform::Windows)
            );
        });
    }

    #[test]
    fn normalization_needs_a_model_its_loudness_and_a_correction_within_60_db() {
        assert_eq!(normalization(None), Normalization::NoModel);
        assert_eq!(normalization(Some(None)), Normalization::LoudnessUnknown);
        assert_eq!(
            normalization(Some(Some(-20.0))),
            Normalization::Available { correction: 2.0 }
        );
        assert_eq!(normalization(Some(Some(50.0))), Normalization::OutOfRange);
    }

    #[test]
    fn a_lists_help_names_f4_and_alt_down_on_windows_and_no_key_to_open_it_on_a_mac() {
        let mode = nam(OUTPUT_MODE);
        with_locale("en", || {
            let windows = help_text(mode, Platform::Windows);
            let mac = help_text(mode, Platform::Mac);
            assert!(
                windows.starts_with("Up and Down choose a value. F4 or Alt+Down opens the list. "),
                "{windows}"
            );
            assert!(
                windows.contains("Ctrl+Z and Ctrl+Y undo and redo it"),
                "{windows}"
            );
            assert!(
                mac.starts_with("Up and Down choose a value. Each change"),
                "{mac}"
            );
            assert!(
                mac.contains("Command-Z and Shift-Command-Z undo and redo it"),
                "{mac}"
            );
            assert!(
                mac.contains("Tab and Shift-Tab: the other settings"),
                "{mac}"
            );
            let pan = setting_help(LANE.iter().find(|d| d.id == PAN).unwrap(), Platform::Mac);
            assert!(
                pan.contains("Shift-Command-Left Arrow and Shift-Command-Right Arrow move it"),
                "{pan}"
            );
        });
    }
}
