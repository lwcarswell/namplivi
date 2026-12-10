//! The sound's transport: whether the device is open and the sound passes, what F5 does about it,
//! and what the application says.
//!
//! The transport decides; the engine binding does. Each request returns the work to hand to the
//! engine's worker, tagged with a generation: a reply from an older generation is stale and
//! ignored. Nothing here starts the sound by itself: a new transport is stopped.

use std::time::Duration;

pub mod devices;

use crate::announcements::{Announcement, Priority};
use crate::chord::Chord;
use crate::platform::Platform;
use crate::settings::Settings;
use crate::text::{fill, t};

/// The device, rate, period and channels the user chose in "Audio configuration…": the machine's,
/// kept in the application's settings, never in a project. Channels count from 0 here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioConfiguration {
    /// Windows: the installed ASIO driver's name, the input and the output at once. macOS: the
    /// output device, and the input device too unless `input_device` names another. Empty: no
    /// device was found at the first launch.
    pub driver: String,
    /// macOS: the device the guitar comes in on, when it is not `driver`. Always `None` on
    /// Windows, where an ASIO driver is its own input.
    pub input_device: Option<String>,
    /// `None`: the driver's current rate, until the user chooses one.
    pub sample_rate: Option<u32>,
    /// `None`: the driver's preferred size, until the user chooses one.
    pub requested_frames: Option<u32>,
    pub input_channel: u8,
    pub output_left: u8,
    pub output_right: u8,
    /// The WASAPI render endpoint the sound goes to, by its friendly name, opened in shared mode,
    /// instead of the ASIO driver's outputs, which then stay silent. `None`: the driver's outputs.
    pub wasapi_output: Option<String>,
}

impl Default for AudioConfiguration {
    /// No driver: F5 says that none is installed.
    fn default() -> Self {
        AudioConfiguration {
            driver: String::new(),
            input_device: None,
            sample_rate: None,
            requested_frames: None,
            input_channel: 0,
            output_left: 0,
            output_right: 1,
            wasapi_output: None,
        }
    }
}

/// How many channels the engine accepts.
pub const CHANNELS: u8 = 64;

/// The settings' keys of a configuration.
const ASIO_DRIVER: &str = "audio_asio_driver";
const INPUT_DEVICE: &str = "audio_input_device";
const SAMPLE_RATE: &str = "audio_sample_rate";
const REQUESTED_FRAMES: &str = "audio_requested_frames";
const INPUT_CHANNEL: &str = "audio_input_channel";
const OUTPUT_LEFT: &str = "audio_output_left";
const OUTPUT_RIGHT: &str = "audio_output_right";
const WASAPI_OUTPUT: &str = "audio_wasapi_output";

impl AudioConfiguration {
    /// The configuration of a first launch, given the devices that play and those that record, in
    /// the system's order (on Windows, the ASIO drivers installed, in both): the first that
    /// records, playing through itself when it plays, otherwise through the first that plays; on
    /// its first input channel and the first two outputs, at the output's own rate and preferred
    /// size. Without any device that plays, none.
    pub fn first_launch(outputs: &[String], inputs: &[String]) -> AudioConfiguration {
        let input = inputs.first();
        let driver = input
            .filter(|name| outputs.contains(name))
            .or(outputs.first())
            .cloned()
            .unwrap_or_default();
        AudioConfiguration {
            input_device: input.filter(|name| **name != driver).cloned(),
            driver,
            ..AudioConfiguration::default()
        }
    }

    /// The device named in the configuration that is not among those that play, or record, now:
    /// the output first.
    pub fn absent_device(&self, outputs: &[String], inputs: &[String]) -> Option<&str> {
        if !self.has_driver() {
            return None;
        }
        if !outputs.contains(&self.driver) {
            return Some(&self.driver);
        }
        self.input_device
            .as_deref()
            .filter(|name| !inputs.iter().any(|i| i == name))
    }

    /// The configuration the settings hold, or `None` when they hold none: the first launch, one
    /// that names no driver, or one they hold damaged. A number missing or unreadable takes its
    /// default, the driver's own. What the system has not is ignored, as in settings copied from
    /// the other one: an input device apart on Windows, a WASAPI output on macOS.
    pub fn from_settings(settings: &Settings, platform: Platform) -> Option<AudioConfiguration> {
        let default = AudioConfiguration::default();
        fn number<T: std::str::FromStr>(settings: &Settings, key: &str) -> Option<T> {
            settings.value(key).and_then(|v| v.parse().ok())
        }
        let configuration = AudioConfiguration {
            driver: settings.value(ASIO_DRIVER).unwrap_or_default().to_string(),
            input_device: settings
                .value(INPUT_DEVICE)
                .filter(|name| !name.is_empty() && platform == Platform::Mac)
                .map(str::to_string),
            sample_rate: number(settings, SAMPLE_RATE),
            requested_frames: number(settings, REQUESTED_FRAMES),
            input_channel: number(settings, INPUT_CHANNEL).unwrap_or(default.input_channel),
            output_left: number(settings, OUTPUT_LEFT).unwrap_or(default.output_left),
            output_right: number(settings, OUTPUT_RIGHT).unwrap_or(default.output_right),
            wasapi_output: settings
                .value(WASAPI_OUTPUT)
                .filter(|name| !name.is_empty() && platform == Platform::Windows)
                .map(str::to_string),
        };
        if configuration.driver.is_empty() {
            return None;
        }
        configuration.validate().ok()?;
        Some(configuration)
    }

    pub fn write_to(&self, settings: &mut Settings) {
        let number = |value: Option<u32>| value.map(|v| v.to_string()).unwrap_or_default();
        settings.set_value(ASIO_DRIVER, &self.driver);
        settings.set_value(
            INPUT_DEVICE,
            self.input_device.as_deref().unwrap_or_default(),
        );
        settings.set_value(SAMPLE_RATE, &number(self.sample_rate));
        settings.set_value(REQUESTED_FRAMES, &number(self.requested_frames));
        settings.set_value(INPUT_CHANNEL, &self.input_channel.to_string());
        settings.set_value(OUTPUT_LEFT, &self.output_left.to_string());
        settings.set_value(OUTPUT_RIGHT, &self.output_right.to_string());
        settings.set_value(
            WASAPI_OUTPUT,
            self.wasapi_output.as_deref().unwrap_or_default(),
        );
    }

    /// Takes the rate and period a device restarted with by itself, where the configuration names
    /// its own: one left to the driver stays the driver's, and a period the engine would refuse is
    /// left to the driver. Whether the configuration changed, to be written to the settings.
    pub fn follow_device(&mut self, rate: u32, frames: u32) -> bool {
        let before = self.clone();
        if self.sample_rate.is_some() && ENGINE_RATES.contains(&rate) {
            self.sample_rate = Some(rate);
        }
        if self.requested_frames.is_some() {
            self.requested_frames = ENGINE_PERIODS.contains(&frames).then_some(frames);
        }
        *self != before
    }

    /// Whether F5 has a driver to open.
    pub fn has_driver(&self) -> bool {
        !self.driver.is_empty()
    }

    /// The engine's own bounds on channels, sample rate and period, and a length limit on the
    /// driver's name, checked before anything is sent to it.
    pub fn validate(&self) -> Result<(), String> {
        let valid = self.driver.len() <= 1024
            && self
                .input_device
                .as_ref()
                .is_none_or(|name| name.len() <= 1024)
            && self
                .wasapi_output
                .as_ref()
                .is_none_or(|name| name.len() <= 1024)
            && self
                .sample_rate
                .is_none_or(|rate| ENGINE_RATES.contains(&rate))
            && self
                .requested_frames
                .is_none_or(|frames| ENGINE_PERIODS.contains(&frames))
            && self.input_channel < CHANNELS
            && self.output_left < CHANNELS
            && self.output_right < CHANNELS;
        if valid {
            Ok(())
        } else {
            Err("invalid audio configuration".into())
        }
    }
}

/// Said by F5 when the configured device `name`, an ASIO driver on Windows, is not there.
pub fn absent_driver_text(name: &str, platform: Platform) -> String {
    let text = match platform {
        Platform::Windows => {
            t("Configured ASIO driver absent: {0}. Choose another one in Audio configuration.")
        }
        Platform::Mac => {
            t("Configured audio device absent: {0}. Choose another one in Audio configuration.")
        }
    };
    fill(&text, &[name])
}

/// The engine's bounds on the device's rate and period.
const ENGINE_RATES: std::ops::RangeInclusive<u32> = 8_000..=192_000;
const ENGINE_PERIODS: std::ops::RangeInclusive<u32> = 32..=2048;

/// The rates offered for an ASIO driver: those it accepts, as JUCE reads them, that the engine
/// accepts too, in the driver's order.
pub fn asio_rate_choices(driver: &[u32]) -> Vec<u32> {
    within(driver, &ENGINE_RATES)
}

/// The buffer sizes offered for an ASIO driver: those JUCE lists from it, its preferred one among
/// them, that the engine accepts too, in the driver's order.
pub fn asio_period_choices(driver: &[u32]) -> Vec<u32> {
    within(driver, &ENGINE_PERIODS)
}

fn within(values: &[u32], bounds: &std::ops::RangeInclusive<u32>) -> Vec<u32> {
    let mut kept = Vec::new();
    for &value in values {
        if bounds.contains(&value) && !kept.contains(&value) {
            kept.push(value);
        }
    }
    kept
}

/// While waiting for a device lost, how often it is tried without Windows announcing a device, in
/// milliseconds.
pub const RETRY_MS: u64 = 2000;

/// How long an ordinary stop waits between asking the engine to fade out and closing the device:
/// the engine's 5 ms fade, two device periods for it to reach the speakers, and a margin. The
/// emergency mute never waits.
pub fn stop_ramp(sample_rate: f64, frames: u32) -> Duration {
    let periods = if sample_rate > 0.0 {
        2.0 * f64::from(frames) / sample_rate
    } else {
        0.0
    };
    Duration::from_secs_f64(0.015 + periods).min(Duration::from_millis(250))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// No device open. The application starts here, and only F5 or a request to start leaves it.
    Stopped,
    /// Opening the device or resuming, and publishing the chain.
    Starting,
    /// The sound passes.
    Running,
    /// The output is cut, after a fault or the emergency mute, and the device is open: only F5
    /// lets the sound back in.
    Muted,
    /// Fading out, then closing.
    Stopping,
    /// The device stopped or failed by itself (unplugged, the driver's error): it is opened again
    /// until it comes back, and the sound with it, unless the emergency mute came. F5 lifts that
    /// mute; without it, F5 ends the wait as an ordinary stop.
    Waiting,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    /// F5: start, resume or stop, as the state asks. Under the emergency mute it lets the sound
    /// back in, even while the device lost is awaited.
    Toggle,
    /// The emergency mute: the output falls to zero at once, with no fade, and stays there.
    Mute,
    /// The emergency mute's chord past its delay: the sound cut comes back, unsaid by the
    /// transport. Stopped, or with sound passing, nothing changes.
    Restore,
}

/// What the engine is asked to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Work {
    /// Open the device, publish the chain, then, if `let_in`, let the sound in by a short ramp.
    Open { let_in: bool },
    /// Publish the chain again, then, if `let_in`, let the sound in by a short ramp.
    Resume { let_in: bool },
    /// Fade out, then close the device.
    Stop,
    /// Send the chain's parameter values to the plan in place: no reload, no fade, no
    /// generation of its own.
    Parameters,
    /// Not the worker's: cut the output now, from the thread that asks, with no fade, and keep
    /// every job of this generation or older from letting the sound back in.
    Cut,
    /// Open the configured device again after it was lost, publish the chain and, if `let_in`,
    /// let the sound in by the short ramp.
    Reopen { let_in: bool },
}

/// What the application says about the sound.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Say {
    /// F5 or a request to start with no ASIO driver configured: none was installed.
    NoDriver,
    Loading,
    Ready,
    Stopped,
    Busy,
    Configured,
    DeviceFault,
    Muted,
    /// The emergency mute's chord brought the sound back.
    Restored,
    /// The system-wide mute chord, as written to the user, could not be registered.
    ShortcutUnavailable(String),
    /// The engine's or the binding's words, untranslated: the engine writes its own in French.
    Error(String),
    EngineUnavailable(String),
    DevicesUnavailable(String),
    /// F5 failed because the configured ASIO driver, named, is not installed.
    DriverAbsent(String),
    /// The device stopped or failed by itself, for the reason its driver gave.
    DriverLost(String),
    /// The device lost came back; `muted`: the output stays cut.
    DriverBack {
        muted: bool,
    },
    /// The device restarted by itself with other settings.
    DriverSettings {
        rate: u32,
        frames: u32,
    },
    /// The device lost has not come back yet.
    Waiting,
}

impl Say {
    pub fn announcement(&self) -> Announcement {
        match self {
            Say::NoDriver => Announcement::NoDriver,
            Say::Loading => Announcement::AudioLoading,
            Say::Ready => Announcement::AudioReady,
            Say::Stopped => Announcement::AudioStopped,
            Say::Busy => Announcement::AudioBusy,
            Say::Configured => Announcement::AudioConfigured,
            Say::DeviceFault => Announcement::AudioFault,
            Say::Muted => Announcement::EmergencyMute,
            Say::Restored => Announcement::SoundRestored,
            Say::ShortcutUnavailable(_) => Announcement::ShortcutUnavailable,
            Say::Error(_) => Announcement::AudioError,
            Say::EngineUnavailable(_) => Announcement::EngineUnavailable,
            Say::DevicesUnavailable(_) => Announcement::DevicesUnavailable,
            Say::DriverAbsent(_) => Announcement::DriverAbsent,
            Say::DriverLost(_) => Announcement::DriverLost,
            Say::DriverBack { .. } => Announcement::DriverBack,
            Say::DriverSettings { .. } => Announcement::DriverSettings,
            Say::Waiting => Announcement::DriverAwaited,
        }
    }

    pub fn priority(&self) -> Priority {
        match self {
            Say::DeviceFault
            | Say::Muted
            | Say::Restored
            | Say::ShortcutUnavailable(_)
            | Say::Error(_)
            | Say::EngineUnavailable(_)
            | Say::DevicesUnavailable(_)
            | Say::DriverAbsent(_)
            | Say::DriverLost(_) => Priority::Urgent,
            _ => Priority::Ordinary,
        }
    }

    /// What is said, in the words of `platform`: a driver on Windows, a device on the Mac.
    pub fn text(&self, platform: Platform) -> String {
        let mac = platform == Platform::Mac;
        match self {
            Say::NoDriver if mac => t(
                "No audio device plays on this Mac. Connect your audio interface, then choose it in Audio configuration.",
            ),
            Say::NoDriver => t(
                "No ASIO driver installed. Install your audio interface's driver, or failing that FlexASIO or ASIO4ALL, then choose it in Audio configuration.",
            ),
            Say::Loading => t("Preparing the audio chain…"),
            Say::Ready => t("Chain applied; audio started."),
            Say::Stopped => t("Audio stopped."),
            Say::Busy => t("An audio operation is already in progress."),
            Say::Configured => t("Audio configuration applied."),
            Say::DeviceFault => t("Audio fault. Output muted."),
            Say::Muted => t("Emergency mute enabled. Explicit resume required."),
            Say::Restored => t("Sound restored."),
            Say::ShortcutUnavailable(chord) => fill(
                &t(
                    "The system mute shortcut {0} is unavailable. Use Emergency mute from the menu or palette. Another application may intercept this shortcut even in this window.",
                ),
                &[chord],
            ),
            Say::Error(error) => fill(&t("Audio muted. Error: {0}"), &[error]),
            Say::EngineUnavailable(error) => fill(&t("Audio engine unavailable: {0}"), &[error]),
            Say::DevicesUnavailable(error) => fill(&t("Audio devices unavailable: {0}"), &[error]),
            Say::DriverAbsent(name) => absent_driver_text(name, platform),
            Say::DriverLost(reason) if mac => fill(
                &t("Audio device interrupted: {0} The sound will come back by itself."),
                &[&sentence(reason)],
            ),
            Say::DriverLost(reason) => fill(
                &t("Audio driver interrupted: {0} The sound will come back by itself."),
                &[&sentence(reason)],
            ),
            Say::DriverBack { muted: false } if mac => t("Audio device back; the sound resumes."),
            Say::DriverBack { muted: true } if mac => t("Audio device back; output still muted."),
            Say::DriverBack { muted: false } => t("Audio driver back; the sound resumes."),
            Say::DriverBack { muted: true } => t("Audio driver back; output still muted."),
            Say::DriverSettings { rate, frames } => fill(
                &if mac {
                    t("Audio device settings changed: {0} Hz, {1} samples.")
                } else {
                    t("Audio driver settings changed: {0} Hz, {1} samples.")
                },
                &[&rate.to_string(), &frames.to_string()],
            ),
            Say::Waiting if mac => t("Waiting for the audio device to come back."),
            Say::Waiting => t("Waiting for the audio driver to come back."),
        }
    }
}

/// A reason as a sentence: ended by a full stop unless it ends a sentence already.
fn sentence(reason: &str) -> String {
    let reason = reason.trim();
    if reason.ends_with(['.', '!', '?', '…']) {
        reason.to_string()
    } else {
        format!("{reason}.")
    }
}

/// How the registration of a system chord, a chord that answers while another application has
/// the focus, went at start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Registration {
    Registered,
    Failed,
    /// `--no-system-shortcut` was on the command line.
    NotAsked,
}

/// What the application does about a system chord's registration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChordEffect {
    /// A line in the Journal, nothing said.
    Journal(String),
    /// Said urgently: a mute chord that silently does nothing is worse than one that says why.
    Say(Say),
}

/// The effect of `chord`'s registration on `platform`: only a failure is said, so that a start
/// where the chord is held says nothing about it.
pub fn system_chord_effect(
    chord: Chord,
    registration: Registration,
    platform: Platform,
) -> ChordEffect {
    let written = chord.written(platform);
    match registration {
        Registration::Registered => {
            ChordEffect::Journal(fill(&t("System mute shortcut: {0}."), &[&written]))
        }
        Registration::Failed => ChordEffect::Say(Say::ShortcutUnavailable(written)),
        Registration::NotAsked => ChordEffect::Journal(fill(
            &t("System mute shortcut: {0}."),
            &["--no-system-shortcut"],
        )),
    }
}

/// Written to the Journal only: the device restarted by itself, its settings unchanged.
pub fn driver_reset_text(platform: Platform) -> String {
    match platform {
        Platform::Windows => t("Audio driver reset; settings unchanged."),
        Platform::Mac => t("Audio device reset; settings unchanged."),
    }
}

/// What a request does in the transport's current state.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Plan {
    Mute,
    Open,
    Resume,
    Stop,
    /// The device lost is awaited under the emergency mute: its return will let the sound in.
    LiftCut,
    /// The start in flight under the emergency mute lets the sound in after all.
    LetStartIn,
    /// Nothing changes, and nothing is said.
    Keep,
    /// Nothing changes, for this reason.
    Refuse(Say),
}

/// What a request or an engine event leads to: work for the worker, under `generation`, and
/// something to say.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub work: Option<Work>,
    pub generation: u64,
    pub say: Option<Say>,
}

#[derive(Debug)]
pub struct Transport {
    state: State,
    generation: u64,
    /// The engine's fault count, faults and audio-thread allocations together, last seen.
    faults: u64,
    /// The emergency mute came while starting, or before or while waiting for the device lost:
    /// the start, or the device's return, ends muted.
    cut: bool,
    /// A try at opening the device lost is in flight.
    retrying: bool,
    /// When the last try at opening the device lost was asked, `None` before the first of a wait.
    last_try: Option<u64>,
    /// Windows announced a device arriving while a try was in flight: the next try comes at once.
    arrived: bool,
    /// The start in flight is the device's own, after it restarted: the sound comes back unsaid.
    quiet: bool,
    /// The start in flight opens the device: work that replaces it may find the device closed.
    opening: bool,
}

impl Default for Transport {
    fn default() -> Self {
        Transport {
            state: State::Stopped,
            generation: 0,
            faults: 0,
            cut: false,
            retrying: false,
            last_try: None,
            arrived: false,
            quiet: false,
            opening: false,
        }
    }
}

impl Transport {
    pub fn state(&self) -> State {
        self.state
    }

    /// What `request` does in the current state.
    fn plan(&self, request: Request) -> Plan {
        use State::*;
        match (request, self.state) {
            (Request::Mute, _) => Plan::Mute,
            (Request::Restore, Muted) => Plan::Resume,
            (Request::Restore, Waiting) if self.cut => Plan::LiftCut,
            (Request::Restore, Starting) if self.cut => Plan::LetStartIn,
            (Request::Restore, _) => Plan::Keep,
            (Request::Toggle, Stopped) => Plan::Open,
            (Request::Toggle, Muted) => Plan::Resume,
            (Request::Toggle, Waiting) if self.cut => Plan::LiftCut,
            (Request::Toggle, Starting) if self.cut => Plan::LetStartIn,
            (Request::Toggle, Starting | Running | Waiting) => Plan::Stop,
            (Request::Toggle, Stopping) => Plan::Refuse(Say::Busy),
        }
    }

    /// `configured`: an ASIO driver is configured.
    pub fn request(&mut self, request: Request, configured: bool) -> Outcome {
        match self.plan(request) {
            Plan::Mute => self.mute(),
            Plan::Open if !configured => say(Say::NoDriver),
            Plan::Open => self.work(State::Starting, Work::Open { let_in: true }),
            Plan::Resume if request == Request::Restore => {
                let mut outcome = self.work(State::Starting, Work::Resume { let_in: true });
                self.quiet = true;
                outcome.say = None;
                outcome
            }
            Plan::Resume => self.work(State::Starting, Work::Resume { let_in: true }),
            Plan::LetStartIn => {
                // A resume cannot open the device the replaced work may not have opened yet.
                let work = if self.opening {
                    Work::Open { let_in: true }
                } else {
                    Work::Resume { let_in: true }
                };
                let mut outcome = self.work(State::Starting, work);
                // The emergency chord says the sound is back itself; F5 is heard as a start.
                if request == Request::Restore {
                    self.quiet = true;
                    outcome.say = None;
                }
                outcome
            }
            Plan::Keep => Outcome::default(),
            Plan::Stop => {
                let mut outcome = self.work(State::Stopping, Work::Stop);
                outcome.say = None;
                outcome
            }
            Plan::LiftCut => {
                // An explicit request lifts the mute: the device's return lets the sound in.
                self.generation += 1;
                self.cut = false;
                self.retrying = false;
                if request == Request::Restore {
                    Outcome::default()
                } else {
                    say(Say::Waiting)
                }
            }
            Plan::Refuse(reason) => say(reason),
        }
    }

    /// No sound passes, nor will without a request: stopped or stopping, muted, or starting or
    /// awaiting the device lost under the emergency mute.
    pub fn is_cut(&self) -> bool {
        match self.state {
            State::Stopped | State::Stopping | State::Muted => true,
            State::Starting | State::Waiting => self.cut,
            State::Running => false,
        }
    }

    /// Whatever the state: the sound let in so far is cut, and the user hears it confirmed.
    fn mute(&mut self) -> Outcome {
        match self.state {
            State::Running => self.state = State::Muted,
            State::Starting | State::Waiting => self.cut = true,
            State::Stopped | State::Muted | State::Stopping => {}
        }
        Outcome {
            work: Some(Work::Cut),
            generation: self.generation,
            say: Some(Say::Muted),
        }
    }

    fn work(&mut self, state: State, work: Work) -> Outcome {
        self.state = state;
        self.generation += 1;
        self.cut = false;
        self.quiet = false;
        self.retrying = false;
        self.opening = matches!(work, Work::Open { .. });
        Outcome {
            work: Some(work),
            generation: self.generation,
            say: (work != Work::Stop).then_some(Say::Loading),
        }
    }

    fn current(&self, generation: u64, state: State) -> bool {
        generation == self.generation && self.state == state
    }

    /// The worker opened the device or resumed: the sound passes, unless the emergency mute came
    /// while starting, which leaves it cut. `faults` is the engine's count at that moment, so
    /// older faults are not taken for new ones.
    pub fn started(&mut self, generation: u64, faults: u64) -> Option<Say> {
        if self.current(generation, State::Waiting) {
            // The device lost is back.
            self.faults = faults;
            self.retrying = false;
            let muted = std::mem::take(&mut self.cut);
            self.state = if muted { State::Muted } else { State::Running };
            return Some(Say::DriverBack { muted });
        }
        if !self.current(generation, State::Starting) {
            return None;
        }
        self.opening = false;
        self.faults = faults;
        if std::mem::take(&mut self.cut) {
            // Open, and muted: the mute was said when it was asked for.
            self.state = State::Muted;
            self.quiet = false;
            return None;
        }
        self.state = State::Running;
        if std::mem::take(&mut self.quiet) {
            return None;
        }
        Some(Say::Ready)
    }

    /// The worker failed and closed the device.
    pub fn failed(&mut self, generation: u64, error: &str) -> Option<Say> {
        if self.current(generation, State::Waiting) {
            // Not back yet: the wait goes on, unsaid.
            self.retrying = false;
            return None;
        }
        if generation != self.generation || self.state == State::Stopped {
            return None;
        }
        self.state = State::Stopped;
        Some(Say::Error(error.to_string()))
    }

    /// The engine refused the preview's chain published under `generation`, and the worker closed
    /// the device: it is opened again, unsaid, for the chain that silences what the engine
    /// refused. The emergency mute that came meanwhile keeps the output cut.
    pub fn trial_refused(&mut self, generation: u64) -> Outcome {
        if !self.current(generation, State::Starting) {
            return Outcome::default();
        }
        let let_in = !self.cut;
        let mut outcome = self.work(State::Starting, Work::Open { let_in });
        self.cut = !let_in;
        outcome.say = None;
        outcome
    }

    /// The worker failed to open because the configured ASIO driver `name` is not installed: as
    /// [`Transport::failed`], said by naming it.
    pub fn driver_absent(&mut self, generation: u64, name: String) -> Option<Say> {
        self.failed(generation, "").map(|_| Say::DriverAbsent(name))
    }

    /// The worker gave up stale work: a try at opening the device lost may be made again.
    pub fn cancelled(&mut self, generation: u64) {
        if self.current(generation, State::Waiting) {
            self.retrying = false;
        }
    }

    /// The chain changed in a way the engine must load again. While the sound passes, or is
    /// about to, the new chain is published and let in, unless the emergency mute came while it
    /// was about to; muted or stopped, the next start or resume publishes it.
    pub fn chain_changed(&mut self) -> Outcome {
        match self.state {
            State::Running => self.work(State::Starting, Work::Resume { let_in: true }),
            State::Starting => {
                let let_in = !self.cut;
                // A resume cannot open the device the replaced work may not have opened yet.
                let work = if self.opening {
                    Work::Open { let_in }
                } else {
                    Work::Resume { let_in }
                };
                let mut outcome = self.work(State::Starting, work);
                self.cut = !let_in;
                // "Preparing" was already said for the work this one replaces.
                outcome.say = None;
                outcome
            }
            _ => Outcome::default(),
        }
    }

    /// Only parameter values changed: the engine takes them into the plan it plays, or is about
    /// to, without loading anything. Stopped, the next start publishes them with the chain.
    pub fn parameters_changed(&mut self) -> Outcome {
        match self.state {
            State::Starting | State::Running | State::Muted => Outcome {
                work: Some(Work::Parameters),
                generation: self.generation,
                say: None,
            },
            State::Stopped | State::Stopping | State::Waiting => Outcome::default(),
        }
    }

    /// The worker closed the device. Only an explicit stop is announced on completion.
    pub fn stopped(&mut self, generation: u64) -> Option<Say> {
        if !self.current(generation, State::Stopping) {
            return None;
        }
        self.state = State::Stopped;
        Some(Say::Stopped)
    }

    /// The engine's own fault count while the device is open: a new fault leaves the device open
    /// and the output muted by the engine until an explicit request. The device's own events come
    /// by [`Transport::device_lost`] and [`Transport::device_restarted`].
    pub fn telemetry(&mut self, faults: u64) -> Outcome {
        if !matches!(self.state, State::Running | State::Muted) {
            return Outcome::default();
        }
        let new_fault = faults > self.faults;
        self.faults = faults;
        if new_fault && self.state == State::Running {
            self.state = State::Muted;
            return say(Say::DeviceFault);
        }
        Outcome::default()
    }

    /// The device stopped or failed by itself, for `reason`: it is closed, then opened again
    /// ([`Transport::retry`]) until it comes back. The emergency mute or F7 before it keeps the
    /// output cut at its return. While the chain is being published on the open device, the
    /// start in flight gives way to the wait.
    pub fn device_lost(&mut self, reason: &str) -> Outcome {
        let muted = match self.state {
            State::Running => false,
            State::Muted => true,
            State::Starting => self.cut,
            State::Stopped | State::Stopping | State::Waiting => return Outcome::default(),
        };
        let mut outcome = self.work(State::Waiting, Work::Stop);
        self.cut = muted;
        self.last_try = None;
        self.arrived = false;
        outcome.say = Some(Say::DriverLost(reason.to_string()));
        outcome
    }

    /// While waiting for the device lost, at `now` in milliseconds, a try at opening it: the first
    /// at once, then one whenever Windows announced a device `arrived`, and every [`RETRY_MS`] for
    /// a driver that comes back without one; never while a try is in flight. Every try of one wait
    /// has the wait's generation: an emergency mute during it covers them all.
    pub fn retry(&mut self, now: u64, arrived: bool) -> Outcome {
        if self.state != State::Waiting {
            return Outcome::default();
        }
        self.arrived |= arrived;
        let due = self
            .last_try
            .is_none_or(|last| now.saturating_sub(last) >= RETRY_MS);
        if self.retrying || !(due || self.arrived) {
            return Outcome::default();
        }
        self.retrying = true;
        self.arrived = false;
        self.last_try = Some(now);
        Outcome {
            work: Some(Work::Reopen { let_in: !self.cut }),
            generation: self.generation,
            say: None,
        }
    }

    /// The device restarted by itself, and the engine took its new settings. `replan`: the
    /// chain's block changed and the plan was dropped, so the chain is published again where the
    /// sound passes, unsaid; muted, the explicit resume publishes it.
    pub fn device_restarted(&mut self, replan: bool) -> Outcome {
        if !replan {
            return Outcome::default();
        }
        match self.state {
            State::Running | State::Starting => {
                let quiet = self.state == State::Running || self.quiet;
                let let_in = !self.cut;
                let mut outcome = self.work(State::Starting, Work::Resume { let_in });
                self.cut = !let_in;
                self.quiet = quiet;
                outcome.say = None;
                outcome
            }
            _ => Outcome::default(),
        }
    }

    /// A project replaced the chain: as any change of the chain, under the project's
    /// announcement. A chain the engine refuses, a model whose rate was never agreed to or a file
    /// missing, fails the start, which closes the device and says why.
    pub fn project_opened(&mut self) -> Outcome {
        let mut outcome = self.chain_changed();
        outcome.say = None;
        outcome
    }

    /// A new configuration was applied. An open device is opened again with it, and the sound
    /// comes back unless it was cut; a device lost is tried again at once with it. Stopped, or
    /// stopping, nothing starts.
    pub fn configured(&mut self) -> Outcome {
        let let_in = match self.state {
            State::Stopped | State::Stopping => return say(Say::Configured),
            State::Waiting => {
                // The try in flight has the former configuration: it becomes stale.
                self.generation += 1;
                self.retrying = false;
                self.last_try = None;
                return say(Say::Configured);
            }
            State::Running => true,
            State::Muted => false,
            State::Starting => !self.cut,
        };
        let mut outcome = self.work(State::Starting, Work::Open { let_in });
        self.cut = !let_in;
        outcome.say = Some(Say::Configured);
        outcome
    }
}

fn say(say: Say) -> Outcome {
    Outcome {
        say: Some(say),
        ..Outcome::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::with_locale;

    fn started(transport: &mut Transport) -> u64 {
        let outcome = transport.request(Request::Toggle, true);
        let (Some(Work::Open { let_in: true }), generation) = (outcome.work, outcome.generation)
        else {
            panic!("{outcome:?}");
        };
        assert_eq!(transport.started(generation, 0), Some(Say::Ready));
        generation
    }

    #[test]
    fn a_new_transport_is_stopped() {
        assert_eq!(Transport::default().state(), State::Stopped);
    }

    #[test]
    fn f5_without_an_asio_driver_says_none_is_installed_and_does_nothing() {
        let mut transport = Transport::default();
        let outcome = transport.request(Request::Toggle, false);
        assert_eq!(outcome.work, None);
        assert_eq!(outcome.say, Some(Say::NoDriver));
        assert_eq!(transport.state(), State::Stopped);
        with_locale("fr", || {
            assert_eq!(
                Say::NoDriver.text(Platform::Windows),
                "Aucun pilote ASIO installé. Installez celui de votre interface audio, ou à défaut FlexASIO ou ASIO4ALL, puis choisissez-le dans Configuration audio."
            );
        });
    }

    #[test]
    fn f5_starts_then_stops() {
        let mut transport = Transport::default();
        let outcome = transport.request(Request::Toggle, true);
        assert_eq!(outcome.work, Some(Work::Open { let_in: true }));
        assert_eq!(outcome.say, Some(Say::Loading));
        assert_eq!(transport.state(), State::Starting);
        assert_eq!(transport.started(outcome.generation, 0), Some(Say::Ready));
        assert_eq!(transport.state(), State::Running);

        let outcome = transport.request(Request::Toggle, true);
        assert_eq!(outcome.work, Some(Work::Stop));
        assert_eq!(outcome.say, None);
        assert_eq!(transport.state(), State::Stopping);
        assert_eq!(transport.stopped(outcome.generation), Some(Say::Stopped));
        assert_eq!(transport.state(), State::Stopped);
        with_locale("fr", || {
            assert_eq!(Say::Stopped.text(Platform::Windows), "Audio arrêté.")
        });
    }

    #[test]
    fn f5_while_starting_stops_and_the_late_start_is_ignored() {
        let mut transport = Transport::default();
        let start = transport.request(Request::Toggle, true);
        let stop = transport.request(Request::Toggle, true);
        assert_eq!(stop.work, Some(Work::Stop));
        assert_eq!(transport.started(start.generation, 0), None);
        assert_eq!(transport.state(), State::Stopping);
        assert_eq!(transport.stopped(stop.generation), Some(Say::Stopped));
    }

    #[test]
    fn a_request_while_stopping_is_busy() {
        let mut transport = Transport::default();
        started(&mut transport);
        transport.request(Request::Toggle, true);
        let outcome = transport.request(Request::Toggle, true);
        assert_eq!(outcome.work, None);
        assert_eq!(outcome.say, Some(Say::Busy));
        assert_eq!(transport.state(), State::Stopping);
    }

    #[test]
    fn a_failed_start_says_why_and_leaves_audio_stopped() {
        let mut transport = Transport::default();
        let outcome = transport.request(Request::Toggle, true);
        let say = transport.failed(outcome.generation, "ASIO driver missing.");
        assert_eq!(say, Some(Say::Error("ASIO driver missing.".into())));
        assert_eq!(transport.state(), State::Stopped);
        with_locale("fr", || {
            assert_eq!(
                Say::Error("x".into()).text(Platform::Windows),
                "Audio coupé. Erreur : x"
            );
        });
        assert_eq!(Say::Error("x".into()).priority(), Priority::Urgent);
        // A failure that comes once audio is stopped says nothing.
        assert_eq!(transport.failed(outcome.generation, "late"), None);
    }

    #[test]
    fn a_device_that_disappears_is_waited_for_and_its_return_plays_without_f5() {
        let mut transport = Transport::default();
        started(&mut transport);
        assert_eq!(transport.telemetry(0), Outcome::default());
        let lost = transport.device_lost("No device is connected to the PC.");
        // Closed, without any cut decided here: the sound comes back by itself.
        assert_eq!(lost.work, Some(Work::Stop));
        let say = lost.say.clone().unwrap();
        assert_eq!(
            say,
            Say::DriverLost("No device is connected to the PC.".into())
        );
        assert_eq!(say.priority(), Priority::Urgent);
        assert_eq!(transport.state(), State::Waiting);
        // The close is silent; the wait goes on through failed tries, unsaid.
        assert_eq!(transport.stopped(lost.generation), None);
        let first = transport.retry(0, false);
        assert_eq!(first.work, Some(Work::Reopen { let_in: true }));
        assert_eq!(first.generation, lost.generation);
        assert_eq!(
            transport.retry(RETRY_MS, true),
            Outcome::default(),
            "one try at a time"
        );
        assert_eq!(transport.failed(first.generation, "still absent"), None);
        assert_eq!(transport.state(), State::Waiting);
        // Ctrl+I says the wait; nothing loads.
        assert_eq!(transport.chain_changed(), Outcome::default());
        let again = transport.retry(RETRY_MS, false);
        assert_eq!(again.generation, lost.generation);
        // Back: playing again with no command, and said.
        assert_eq!(
            transport.started(again.generation, 0),
            Some(Say::DriverBack { muted: false })
        );
        assert_eq!(transport.state(), State::Running);
        with_locale("fr", || {
            assert_eq!(
                say.text(Platform::Windows),
                "Pilote audio interrompu : No device is connected to the PC. Le son reviendra de lui-même."
            );
            assert_eq!(
                Say::DriverLost("Sample clock lost".into()).text(Platform::Windows),
                "Pilote audio interrompu : Sample clock lost. Le son reviendra de lui-même."
            );
            assert_eq!(
                Say::DriverBack { muted: false }.text(Platform::Windows),
                "Pilote audio revenu ; le son reprend."
            );
            assert_eq!(
                Say::DriverBack { muted: true }.text(Platform::Windows),
                "Pilote audio revenu ; sortie toujours coupée."
            );
            assert_eq!(
                Say::Waiting.text(Platform::Windows),
                "En attente du retour du pilote audio."
            );
        });
        // Nothing to wait for while stopped or stopping.
        let mut transport = Transport::default();
        assert_eq!(transport.device_lost("x"), Outcome::default());
        assert_eq!(transport.retry(0, true), Outcome::default());
    }

    #[test]
    fn a_device_lost_is_tried_at_once_then_at_each_arrival_and_every_retry_interval() {
        let mut transport = Transport::default();
        started(&mut transport);
        let lost = transport.device_lost("gone");
        // The first try comes with no pause, behind the close.
        let first = transport.retry(10_000, false);
        assert_eq!(first.work, Some(Work::Reopen { let_in: true }));
        assert_eq!(transport.failed(first.generation, "still gone"), None);
        // Then none before the interval, unless Windows announces a device.
        assert_eq!(transport.retry(10_001, false), Outcome::default());
        let arrival = transport.retry(10_002, true);
        assert_eq!(arrival.work, Some(Work::Reopen { let_in: true }));
        // An arrival while a try is in flight is kept for the next one.
        assert_eq!(transport.retry(10_003, true), Outcome::default());
        transport.failed(arrival.generation, "still gone");
        assert_eq!(
            transport.retry(10_004, false).work,
            Some(Work::Reopen { let_in: true })
        );
        transport.failed(lost.generation, "still gone");
        assert_eq!(
            transport.retry(10_004 + RETRY_MS - 1, false),
            Outcome::default()
        );
        assert_eq!(
            transport.retry(10_004 + RETRY_MS, false).work,
            Some(Work::Reopen { let_in: true })
        );
        // A new wait tries at once again.
        transport.started(lost.generation, 0);
        transport.device_lost("gone again");
        assert_eq!(
            transport.retry(10_004 + RETRY_MS + 1, false).work,
            Some(Work::Reopen { let_in: true })
        );
    }

    #[test]
    fn a_trial_chain_the_engine_refuses_opens_the_device_again_without_a_word() {
        // The preview's chain is published as any chain; the engine refuses it and closes.
        let mut transport = Transport::default();
        started(&mut transport);
        let trial = transport.chain_changed();
        let again = transport.trial_refused(trial.generation);
        assert_eq!(again.work, Some(Work::Open { let_in: true }));
        assert_eq!(again.say, None, "nothing is said");
        assert!(again.generation > trial.generation);
        assert_eq!(transport.state(), State::Starting);
        assert_eq!(transport.started(again.generation, 0), Some(Say::Ready));
        // A stale refusal changes nothing.
        assert_eq!(
            transport.trial_refused(trial.generation),
            Outcome::default()
        );
        assert_eq!(transport.state(), State::Running);
        // Muted while the trial loaded: the device opens again, the output still cut.
        let trial = transport.chain_changed();
        transport.request(Request::Mute, true);
        let again = transport.trial_refused(trial.generation);
        assert_eq!(again.work, Some(Work::Open { let_in: false }));
        assert_eq!(transport.started(again.generation, 0), None);
        assert_eq!(transport.state(), State::Muted);
    }

    #[test]
    fn a_device_lost_while_the_chain_is_published_is_waited_for_and_comes_back() {
        // A chain change while the sound passes: the device goes while the chain loads.
        let mut transport = Transport::default();
        started(&mut transport);
        let reload = transport.chain_changed();
        assert_eq!(transport.state(), State::Starting);
        let lost = transport.device_lost("gone");
        assert_eq!(lost.work, Some(Work::Stop));
        assert_eq!(lost.say, Some(Say::DriverLost("gone".into())));
        assert_eq!(transport.state(), State::Waiting);
        // The start the loss interrupted is stale.
        assert_eq!(transport.failed(reload.generation, "stopped"), None);
        assert_eq!(transport.started(reload.generation, 0), None);
        let back = transport.retry(0, false);
        assert_eq!(back.work, Some(Work::Reopen { let_in: true }));
        assert_eq!(
            transport.started(back.generation, 0),
            Some(Say::DriverBack { muted: false })
        );
        // Muted while starting: the return stays muted.
        let mut transport = Transport::default();
        let start = transport.request(Request::Toggle, true);
        transport.request(Request::Mute, true);
        transport.device_lost("gone");
        assert_eq!(transport.state(), State::Waiting);
        let back = transport.retry(0, false);
        assert_eq!(back.work, Some(Work::Reopen { let_in: false }));
        assert!(back.generation > start.generation);
    }

    #[test]
    fn an_emergency_mute_before_or_during_the_absence_stays_and_f5_ends_the_wait() {
        // During: every try of the wait is covered by the cut, and the return stays muted.
        let mut transport = Transport::default();
        started(&mut transport);
        let lost = transport.device_lost("gone");
        let mute = transport.request(Request::Mute, true);
        assert_eq!((mute.work, mute.say), (Some(Work::Cut), Some(Say::Muted)));
        assert_eq!(mute.generation, lost.generation);
        let back = transport.retry(0, false);
        assert_eq!(back.work, Some(Work::Reopen { let_in: false }));
        assert_eq!(
            transport.started(back.generation, 0),
            Some(Say::DriverBack { muted: true })
        );
        assert_eq!(transport.state(), State::Muted);

        // Before: muted when the device went, muted at its return.
        let mut transport = Transport::default();
        started(&mut transport);
        transport.request(Request::Mute, true);
        transport.device_lost("gone");
        let back = transport.retry(0, false);
        assert_eq!(back.work, Some(Work::Reopen { let_in: false }));
        assert_eq!(
            transport.started(back.generation, 0),
            Some(Say::DriverBack { muted: true })
        );
        assert_eq!(transport.state(), State::Muted);

        // F5 while waiting under the mute lifts the mute for the return.
        let mut transport = Transport::default();
        started(&mut transport);
        transport.request(Request::Mute, true);
        transport.device_lost("gone");
        assert_eq!(
            transport.request(Request::Toggle, true).say,
            Some(Say::Waiting)
        );
        assert_eq!(
            transport.retry(0, false).work,
            Some(Work::Reopen { let_in: true })
        );

        // F5 while waiting stops it, as an ordinary stop: a late return is stale.
        let mut transport = Transport::default();
        started(&mut transport);
        let lost = transport.device_lost("gone");
        let late = transport.retry(0, false);
        let stop = transport.request(Request::Toggle, true);
        assert_eq!((stop.work, stop.say.clone()), (Some(Work::Stop), None));
        assert_eq!(transport.state(), State::Stopping);
        assert_eq!(transport.started(late.generation, 0), None);
        assert_eq!(transport.stopped(stop.generation), Some(Say::Stopped));
        assert_eq!(transport.state(), State::Stopped);
        assert!(late.generation == lost.generation);
    }

    #[test]
    fn a_device_that_restarts_with_another_block_gets_its_chain_again_unsaid() {
        let mut transport = Transport::default();
        started(&mut transport);
        // The same block: the engine goes on alone.
        assert_eq!(transport.device_restarted(false), Outcome::default());
        let again = transport.device_restarted(true);
        assert_eq!(
            (again.work, again.say),
            (Some(Work::Resume { let_in: true }), None)
        );
        assert_eq!(
            transport.started(again.generation, 0),
            None,
            "not said again"
        );
        assert_eq!(transport.state(), State::Running);
        // Muted, the explicit resume publishes it.
        transport.request(Request::Mute, true);
        assert_eq!(transport.device_restarted(true), Outcome::default());
        // During F5's start, the start is replaced and still said.
        let mut transport = Transport::default();
        let start = transport.request(Request::Toggle, true);
        let again = transport.device_restarted(true);
        assert!(again.generation > start.generation);
        assert_eq!(transport.started(again.generation, 0), Some(Say::Ready));
    }

    #[test]
    fn a_driver_that_changes_its_settings_updates_the_configuration_and_is_said() {
        let mut configuration = AudioConfiguration {
            driver: "FlexASIO".into(),
            sample_rate: Some(48_000),
            requested_frames: Some(256),
            ..AudioConfiguration::default()
        };
        assert!(!configuration.follow_device(48_000, 256), "nothing changed");
        assert!(configuration.follow_device(44_100, 882));
        assert_eq!(
            (configuration.sample_rate, configuration.requested_frames),
            (Some(44_100), Some(882))
        );
        let mut settings = Settings::default();
        configuration.write_to(&mut settings);
        assert_eq!(
            AudioConfiguration::from_settings(&settings, Platform::Windows),
            Some(configuration.clone())
        );
        // A size the engine refuses leaves it to the driver.
        assert!(configuration.follow_device(44_100, 4096));
        assert_eq!(configuration.requested_frames, None);
        // The driver's own settings stay its own.
        let mut own = AudioConfiguration::first_launch(&["FlexASIO".into()], &["FlexASIO".into()]);
        assert!(!own.follow_device(96_000, 64));
        let say = Say::DriverSettings {
            rate: 44_100,
            frames: 882,
        };
        assert_eq!(say.priority(), Priority::Ordinary);
        with_locale("fr", || {
            assert_eq!(
                say.text(Platform::Windows),
                "Réglages du pilote audio changés : 44100 Hz, 882 échantillons."
            );
            assert_eq!(
                driver_reset_text(Platform::Windows),
                "Pilote audio réinitialisé ; réglages inchangés."
            );
        });
    }

    #[test]
    fn the_asio_lists_offer_what_the_driver_and_the_engine_both_accept() {
        // JUCE's list for a granularity of 32 between 32 and 4096, the preferred 96 among them.
        let positive: Vec<u32> = (1..=128).map(|n| n * 32).collect();
        let offered = asio_period_choices(&positive);
        assert_eq!(offered.first(), Some(&32));
        assert_eq!(offered.last(), Some(&2048));
        assert_eq!(offered.len(), 64);
        assert!(offered.iter().all(|f| f % 32 == 0));
        // JUCE's list for a negative granularity: the powers of two from 16 to 8192, and the
        // preferred 441 added.
        let mut negative: Vec<u32> = (4..=13).map(|n| 1u32 << n).collect();
        negative.push(441);
        negative.sort();
        assert_eq!(
            asio_period_choices(&negative),
            [32, 64, 128, 256, 441, 512, 1024, 2048]
        );
        assert_eq!(
            asio_rate_choices(&[4_000, 44_100, 48_000, 384_000]),
            [44_100, 48_000]
        );
    }

    #[test]
    fn a_fault_while_running_mutes_and_f5_resumes() {
        let mut transport = Transport::default();
        let generation = started(&mut transport);
        assert!(
            transport.started(generation, 3).is_none(),
            "already running"
        );
        let outcome = transport.telemetry(1);
        assert_eq!(outcome.work, None);
        assert_eq!(outcome.say, Some(Say::DeviceFault));
        assert_eq!(transport.state(), State::Muted);
        // The same count again is no new fault.
        assert_eq!(transport.telemetry(1), Outcome::default());

        let resume = transport.request(Request::Toggle, true);
        assert_eq!(resume.work, Some(Work::Resume { let_in: true }));
        assert_eq!(resume.say, Some(Say::Loading));
        assert_eq!(transport.started(resume.generation, 1), Some(Say::Ready));
        assert_eq!(transport.state(), State::Running);
        assert_eq!(transport.telemetry(1), Outcome::default());
    }

    #[test]
    fn the_emergency_mute_cuts_at_once_and_stays_until_an_explicit_resume() {
        let mut transport = Transport::default();
        let generation = started(&mut transport);
        let mute = transport.request(Request::Mute, true);
        assert_eq!(mute.work, Some(Work::Cut));
        // The cut covers the sound let in so far: nothing older may let it back in.
        assert_eq!(mute.generation, generation);
        assert_eq!(mute.say, Some(Say::Muted));
        assert_eq!(Say::Muted.priority(), Priority::Urgent);
        assert_eq!(transport.state(), State::Muted);
        // Nothing that comes back from the engine brings the sound back by itself.
        assert_eq!(transport.started(generation, 0), None);
        assert_eq!(transport.telemetry(0), Outcome::default());
        assert_eq!(transport.state(), State::Muted);

        let resume = transport.request(Request::Toggle, true);
        assert_eq!(resume.work, Some(Work::Resume { let_in: true }));
        assert!(resume.generation > generation);
        assert_eq!(transport.started(resume.generation, 0), Some(Say::Ready));
        assert_eq!(transport.state(), State::Running);
        with_locale("fr", || {
            assert_eq!(
                Say::Muted.text(Platform::Windows),
                "Coupure d’urgence activée. Reprise explicite nécessaire."
            );
        });
    }

    #[test]
    fn f5_lifts_the_emergency_mute_while_the_card_is_awaited() {
        let mut transport = Transport::default();
        started(&mut transport);
        transport.device_lost("unplugged");
        transport.request(Request::Mute, true);
        assert_eq!(transport.state(), State::Waiting);
        // F5 keeps waiting for the card, the mute lifted: nothing stops, and its return plays.
        let f5 = transport.request(Request::Toggle, true);
        assert_eq!((f5.work, f5.say), (None, Some(Say::Waiting)));
        assert_eq!(transport.state(), State::Waiting);
        let back = transport.retry(0, false);
        assert_eq!(back.work, Some(Work::Reopen { let_in: true }));
        assert_eq!(
            transport.started(back.generation, 0),
            Some(Say::DriverBack { muted: false })
        );
        assert_eq!(transport.state(), State::Running);
    }

    #[test]
    fn f5_after_the_emergency_mute_resumes() {
        let mut transport = Transport::default();
        started(&mut transport);
        transport.request(Request::Mute, true);
        let resume = transport.request(Request::Toggle, true);
        assert_eq!(resume.work, Some(Work::Resume { let_in: true }));
    }

    /// The emergency mute's chord past its delay: the sound comes back as F5 would bring it, the
    /// start unsaid, for the chord says the sound is back itself.
    #[test]
    fn the_restore_resumes_after_the_emergency_mute_and_says_nothing_of_the_start() {
        let mut transport = Transport::default();
        let generation = started(&mut transport);
        transport.request(Request::Mute, true);
        assert!(transport.is_cut());
        let restore = transport.request(Request::Restore, true);
        assert_eq!(restore.work, Some(Work::Resume { let_in: true }));
        assert!(restore.generation > generation);
        assert_eq!(restore.say, None);
        assert_eq!(transport.started(restore.generation, 0), None);
        assert_eq!(transport.state(), State::Running);
        assert!(!transport.is_cut());
        with_locale("fr", || {
            assert_eq!(Say::Restored.text(Platform::Windows), "Son rétabli.")
        });
        assert_eq!(Say::Restored.priority(), Priority::Urgent);
    }

    #[test]
    fn the_restore_lifts_a_mute_that_came_while_starting_or_waiting() {
        // While starting: the start lets the sound in after all.
        let mut transport = Transport::default();
        let start = transport.request(Request::Toggle, true);
        transport.request(Request::Mute, true);
        assert!(transport.is_cut());
        let restore = transport.request(Request::Restore, true);
        assert_eq!(restore.work, Some(Work::Open { let_in: true }));
        assert!(restore.generation > start.generation);
        assert_eq!(restore.say, None);
        assert_eq!(transport.started(restore.generation, 0), None);
        assert_eq!(transport.state(), State::Running);

        // While the device lost is awaited: its return lets the sound in.
        let mut transport = Transport::default();
        started(&mut transport);
        transport.device_lost("gone");
        assert!(!transport.is_cut());
        transport.request(Request::Mute, true);
        assert!(transport.is_cut());
        let restore = transport.request(Request::Restore, true);
        assert_eq!((restore.work, restore.say), (None, None));
        assert!(!transport.is_cut());
        assert_eq!(
            transport.retry(0, false).work,
            Some(Work::Reopen { let_in: true })
        );
    }

    /// Stopped, nothing plays and the restore starts nothing; playing, it has nothing to lift.
    #[test]
    fn the_restore_starts_nothing_and_leaves_the_sound_that_passes() {
        let mut transport = Transport::default();
        assert!(transport.is_cut());
        assert_eq!(
            transport.request(Request::Restore, true),
            Outcome::default()
        );
        assert_eq!(transport.state(), State::Stopped);
        started(&mut transport);
        assert!(!transport.is_cut());
        assert_eq!(
            transport.request(Request::Restore, true),
            Outcome::default()
        );
        assert_eq!(transport.state(), State::Running);
    }

    #[test]
    fn a_mute_while_starting_keeps_the_start_from_letting_the_sound_in() {
        let mut transport = Transport::default();
        let start = transport.request(Request::Toggle, true);
        let mute = transport.request(Request::Mute, true);
        assert_eq!(mute.work, Some(Work::Cut));
        assert_eq!(mute.generation, start.generation);
        // The device opened, muted: said once already, by the mute.
        assert_eq!(transport.started(start.generation, 0), None);
        assert_eq!(transport.state(), State::Muted);
        assert_eq!(
            transport.request(Request::Toggle, true).work,
            Some(Work::Resume { let_in: true })
        );
    }

    #[test]
    fn a_chain_edit_after_a_mute_while_reloading_loads_the_chain_and_keeps_the_output_cut() {
        let mut transport = Transport::default();
        started(&mut transport);
        let reload = transport.chain_changed();
        assert_eq!(reload.work, Some(Work::Resume { let_in: true }));
        let mute = transport.request(Request::Mute, true);
        assert_eq!(mute.generation, reload.generation);
        // The edit still loads the new chain, without letting the sound in.
        let edit = transport.chain_changed();
        assert_eq!(edit.work, Some(Work::Resume { let_in: false }));
        assert!(edit.generation > mute.generation);
        assert_eq!(edit.say, None);
        assert_eq!(transport.started(reload.generation, 0), None);
        assert_eq!(transport.started(edit.generation, 0), None);
        assert_eq!(transport.state(), State::Muted);
        // The explicit resume lets the sound in with the new chain.
        let resume = transport.request(Request::Toggle, true);
        assert_eq!(resume.work, Some(Work::Resume { let_in: true }));
        assert!(resume.generation > edit.generation);
        assert_eq!(transport.started(resume.generation, 0), Some(Say::Ready));
        assert_eq!(transport.state(), State::Running);
    }

    #[test]
    fn a_chain_edit_after_a_mute_while_the_device_first_opens_opens_it_with_the_output_cut() {
        let mut transport = Transport::default();
        let start = transport.request(Request::Toggle, true);
        transport.request(Request::Mute, true);
        // The device may not be open yet: the edit opens it, and keeps the output cut.
        let edit = transport.chain_changed();
        assert_eq!(edit.work, Some(Work::Open { let_in: false }));
        assert_eq!(edit.say, None);
        assert_eq!(transport.started(start.generation, 0), None);
        assert_eq!(transport.started(edit.generation, 0), None);
        assert_eq!(transport.state(), State::Muted);
        let resume = transport.request(Request::Toggle, true);
        assert_eq!(resume.work, Some(Work::Resume { let_in: true }));
        assert_eq!(transport.started(resume.generation, 0), Some(Say::Ready));
    }

    #[test]
    fn a_device_restart_after_a_mute_while_reloading_keeps_the_output_cut() {
        let mut transport = Transport::default();
        started(&mut transport);
        transport.chain_changed();
        transport.request(Request::Mute, true);
        let again = transport.device_restarted(true);
        assert_eq!(again.work, Some(Work::Resume { let_in: false }));
        assert_eq!(transport.started(again.generation, 0), None);
        assert_eq!(transport.state(), State::Muted);
    }

    #[test]
    fn a_mute_while_starting_then_a_failed_start_says_why() {
        let mut transport = Transport::default();
        let start = transport.request(Request::Toggle, true);
        transport.request(Request::Mute, true);
        assert_eq!(
            transport.failed(start.generation, "ASIO driver missing."),
            Some(Say::Error("ASIO driver missing.".into()))
        );
        assert_eq!(transport.state(), State::Stopped);
    }

    #[test]
    fn the_emergency_mute_is_said_whatever_the_state() {
        // Stopped: nothing plays, the cut is still confirmed, and F5 starts as before.
        let mut transport = Transport::default();
        let mute = transport.request(Request::Mute, false);
        assert_eq!((mute.work, mute.say), (Some(Work::Cut), Some(Say::Muted)));
        assert_eq!(transport.state(), State::Stopped);
        assert_eq!(
            transport.request(Request::Toggle, true).work,
            Some(Work::Open { let_in: true })
        );

        // Stopping: the fade is cut short, the device still closes.
        let mut transport = Transport::default();
        started(&mut transport);
        let stop = transport.request(Request::Toggle, true);
        let mute = transport.request(Request::Mute, true);
        assert_eq!((mute.work, mute.say), (Some(Work::Cut), Some(Say::Muted)));
        assert_eq!(transport.state(), State::Stopping);
        assert_eq!(transport.stopped(stop.generation), Some(Say::Stopped));

        // Muted already: cut and said again.
        let mut transport = Transport::default();
        started(&mut transport);
        transport.request(Request::Mute, true);
        let again = transport.request(Request::Mute, true);
        assert_eq!((again.work, again.say), (Some(Work::Cut), Some(Say::Muted)));
    }

    /// Each state, and whether Start, Stop and Resume act in it: the request does exactly what
    /// its availability says, and a refused request leaves the transport as it was.
    #[test]
    fn a_system_shortcut_that_could_not_be_registered_is_said_urgently() {
        let say = Say::ShortcutUnavailable("Ctrl+Maj+Espace".into());
        assert_eq!(say.priority(), Priority::Urgent);
        assert_eq!(say.announcement(), Announcement::ShortcutUnavailable);
        with_locale("fr", || {
            assert_eq!(
                say.text(Platform::Windows),
                "Le raccourci système de coupure Ctrl+Maj+Espace n’est pas disponible. Utilisez \
                 Coupure d’urgence dans le menu ou la palette. Une autre application peut \
                 intercepter cet accord même dans cette fenêtre."
            );
        });
    }

    /// The emergency mute's system chord, registered or not, on each system: a registered chord
    /// is only journaled, a failure is said; the chord is written as the system writes it.
    #[test]
    fn a_registered_system_shortcut_is_journaled_and_only_a_failure_is_said() {
        use crate::commands::{CommandId, Registry};
        let cases = [
            (Platform::Windows, "Ctrl+Maj+Espace"),
            (Platform::Mac, "Contrôle + Maj + Barre d’espace"),
        ];
        with_locale("fr", || {
            for (platform, written) in cases {
                let registry = Registry::standard(1, platform);
                let (chord, id) = registry.system_chords().next().expect("a system chord");
                assert_eq!(id, CommandId::EmergencyMute);
                assert_eq!(
                    system_chord_effect(chord, Registration::Registered, platform),
                    ChordEffect::Journal(format!("Raccourci système de coupure : {written}.")),
                    "{platform:?}"
                );
                assert_eq!(
                    system_chord_effect(chord, Registration::Failed, platform),
                    ChordEffect::Say(Say::ShortcutUnavailable(written.into())),
                    "{platform:?}"
                );
                assert_eq!(
                    system_chord_effect(chord, Registration::NotAsked, platform),
                    ChordEffect::Journal(
                        "Raccourci système de coupure : --no-system-shortcut.".into()
                    ),
                    "{platform:?}"
                );
            }
        });
    }

    #[test]
    fn faults_before_the_start_are_not_new() {
        let mut transport = Transport::default();
        let outcome = transport.request(Request::Toggle, true);
        transport.started(outcome.generation, 5);
        assert_eq!(transport.telemetry(5), Outcome::default());
    }

    #[test]
    fn telemetry_matters_only_while_the_device_is_open() {
        let mut transport = Transport::default();
        assert_eq!(transport.telemetry(9), Outcome::default());
        transport.request(Request::Toggle, true);
        assert_eq!(transport.telemetry(9), Outcome::default());
    }

    #[test]
    fn applying_a_configuration_while_the_sound_plays_reopens_the_device_and_the_sound_comes_back()
    {
        let mut transport = Transport::default();
        started(&mut transport);
        let outcome = transport.configured();
        assert_eq!(outcome.work, Some(Work::Open { let_in: true }));
        assert_eq!(outcome.say, Some(Say::Configured));
        assert_eq!(transport.state(), State::Starting);
        // The usual start announcement follows.
        assert_eq!(transport.started(outcome.generation, 0), Some(Say::Ready));
        assert_eq!(transport.state(), State::Running);
        with_locale("fr", || {
            assert_eq!(
                Say::Configured.text(Platform::Windows),
                "Configuration audio appliquée."
            );
        });
    }

    #[test]
    fn applying_a_configuration_while_the_sound_is_stopped_leaves_it_stopped() {
        let mut transport = Transport::default();
        let outcome = transport.configured();
        assert_eq!(outcome, say(Say::Configured));
        assert_eq!(transport.state(), State::Stopped);

        // Stopped by F5, or stopping.
        started(&mut transport);
        let stop = transport.request(Request::Toggle, true);
        assert_eq!(transport.configured(), say(Say::Configured));
        assert_eq!(transport.stopped(stop.generation), Some(Say::Stopped));
        assert_eq!(transport.state(), State::Stopped);
    }

    #[test]
    fn a_device_that_refuses_to_reopen_with_the_new_configuration_leaves_audio_stopped_and_says_why()
     {
        let mut transport = Transport::default();
        started(&mut transport);
        let outcome = transport.configured();
        let say = transport.failed(outcome.generation, "Le pilote refuse 22050 Hz.");
        assert_eq!(say, Some(Say::Error("Le pilote refuse 22050 Hz.".into())));
        assert_eq!(transport.state(), State::Stopped);
        with_locale("fr", || {
            assert_eq!(
                say.unwrap().text(Platform::Windows),
                "Audio coupé. Erreur : Le pilote refuse 22050 Hz."
            );
        });
    }

    #[test]
    fn applying_a_configuration_under_the_emergency_mute_reopens_the_device_with_the_output_cut() {
        let mut transport = Transport::default();
        started(&mut transport);
        transport.request(Request::Mute, true);
        let outcome = transport.configured();
        assert_eq!(outcome.work, Some(Work::Open { let_in: false }));
        assert_eq!(outcome.say, Some(Say::Configured));
        assert_eq!(transport.started(outcome.generation, 0), None);
        assert_eq!(transport.state(), State::Muted);
        // Only the explicit request lets the sound back in.
        let resume = transport.request(Request::Toggle, true);
        assert_eq!(resume.work, Some(Work::Resume { let_in: true }));

        // The mute that came while starting holds too.
        let mut transport = Transport::default();
        transport.request(Request::Toggle, true);
        transport.request(Request::Mute, true);
        let outcome = transport.configured();
        assert_eq!(outcome.work, Some(Work::Open { let_in: false }));
        assert_eq!(transport.started(outcome.generation, 0), None);
        assert_eq!(transport.state(), State::Muted);
    }

    #[test]
    fn f5_while_the_device_reopens_under_the_emergency_mute_lets_the_sound_in_at_its_end() {
        let mut transport = Transport::default();
        started(&mut transport);
        transport.request(Request::Mute, true);
        let reopen = transport.configured();
        assert_eq!(reopen.work, Some(Work::Open { let_in: false }));
        let f5 = transport.request(Request::Toggle, true);
        // The device may not be open yet: the work that replaces the reopening opens it.
        assert_eq!(f5.work, Some(Work::Open { let_in: true }));
        assert!(f5.generation > reopen.generation);
        assert_eq!(f5.say, Some(Say::Loading));
        assert_eq!(transport.state(), State::Starting);
        assert!(!transport.is_cut());
        // The reopening's own end is stale; the end of the work F5 asked for lets the sound in.
        assert_eq!(transport.started(reopen.generation, 0), None);
        assert_eq!(transport.started(f5.generation, 0), Some(Say::Ready));
        assert_eq!(transport.state(), State::Running);
        assert!(!transport.is_cut());
    }

    #[test]
    fn f5_while_the_device_reopens_without_the_emergency_mute_stops_the_audio() {
        let mut transport = Transport::default();
        started(&mut transport);
        let reopen = transport.configured();
        assert_eq!(reopen.work, Some(Work::Open { let_in: true }));
        let f5 = transport.request(Request::Toggle, true);
        assert_eq!((f5.work, f5.say), (Some(Work::Stop), None));
        assert_eq!(transport.state(), State::Stopping);
        assert_eq!(transport.started(reopen.generation, 0), None);
        assert_eq!(transport.stopped(f5.generation), Some(Say::Stopped));
        assert_eq!(transport.state(), State::Stopped);
    }

    #[test]
    fn applying_a_configuration_while_the_device_lost_is_awaited_tries_it_at_once() {
        let mut transport = Transport::default();
        started(&mut transport);
        let lost = transport.device_lost("gone");
        let late = transport.retry(0, false);
        let outcome = transport.configured();
        assert_eq!(outcome, say(Say::Configured));
        assert_eq!(transport.state(), State::Waiting);
        // The try in flight had the former configuration: it is stale, and a new one comes at once.
        assert_eq!(transport.started(late.generation, 0), None);
        let again = transport.retry(1, false);
        assert_eq!(again.work, Some(Work::Reopen { let_in: true }));
        assert!(again.generation > lost.generation);
        assert_eq!(
            transport.started(again.generation, 0),
            Some(Say::DriverBack { muted: false })
        );
    }

    #[test]
    fn opening_a_project_while_the_sound_plays_publishes_its_chain_and_the_sound_comes_back() {
        let mut transport = Transport::default();
        started(&mut transport);
        let outcome = transport.project_opened();
        assert_eq!(outcome.work, Some(Work::Resume { let_in: true }));
        assert_eq!(outcome.say, None, "the project's announcement says it");
        assert_eq!(transport.state(), State::Starting);
        assert_eq!(transport.started(outcome.generation, 0), Some(Say::Ready));
        assert_eq!(transport.state(), State::Running);
    }

    #[test]
    fn opening_a_project_while_the_sound_is_stopped_leaves_it_stopped() {
        let mut transport = Transport::default();
        assert_eq!(transport.project_opened(), Outcome::default());
        assert_eq!(transport.state(), State::Stopped);
    }

    #[test]
    fn a_project_whose_model_has_an_unknown_rate_leaves_audio_stopped_and_says_why() {
        // The engine refuses the chain it is asked to publish, in its own words, and closes the
        // device: a model whose rate is unknown and was never agreed to, or a file missing.
        let mut transport = Transport::default();
        started(&mut transport);
        let outcome = transport.project_opened();
        let refusal = "Fréquence inconnue pour mystere.nam : accord requis.";
        let say = transport.failed(outcome.generation, refusal);
        assert_eq!(say, Some(Say::Error(refusal.into())));
        assert_eq!(say.unwrap().priority(), Priority::Urgent);
        assert_eq!(transport.state(), State::Stopped);
    }

    #[test]
    fn the_settings_keep_the_configuration_and_hold_none_at_the_first_launch() {
        assert_eq!(
            AudioConfiguration::from_settings(&Settings::default(), Platform::Windows),
            None
        );
        let configuration = AudioConfiguration {
            driver: "Pilote = salon".into(),
            input_device: None,
            sample_rate: Some(44_100),
            requested_frames: Some(256),
            input_channel: 1,
            output_left: 2,
            output_right: 3,
            wasapi_output: Some("Casque de test (Exemple USB)".into()),
        };
        let mut settings = Settings::parse("language=fr\n");
        configuration.write_to(&mut settings);
        let text = settings.to_text();
        assert_eq!(
            text,
            "language=fr\n\
             audio_asio_driver=Pilote = salon\n\
             audio_input_device=\n\
             audio_sample_rate=44100\n\
             audio_requested_frames=256\n\
             audio_input_channel=1\n\
             audio_output_left=2\n\
             audio_output_right=3\n\
             audio_wasapi_output=Casque de test (Exemple USB)\n"
        );
        assert_eq!(
            AudioConfiguration::from_settings(&Settings::parse(&text), Platform::Windows),
            Some(configuration.clone())
        );
        // Applied again: each key in its place, once; the driver's outputs chosen again.
        let changed = AudioConfiguration {
            requested_frames: Some(512),
            wasapi_output: None,
            ..configuration
        };
        changed.write_to(&mut settings);
        assert_eq!(
            settings.to_text().matches("audio_requested_frames").count(),
            1
        );
        assert_eq!(
            AudioConfiguration::from_settings(&settings, Platform::Windows),
            Some(changed)
        );
    }

    #[test]
    fn a_driver_alone_takes_the_default_numbers_and_a_later_key_is_kept() {
        // A key of a later version is left as it is for the version that reads it.
        let settings = Settings::parse("audio_asio_driver=FlexASIO\naudio_later=1\n");
        assert_eq!(
            AudioConfiguration::from_settings(&settings, Platform::Windows),
            Some(AudioConfiguration::first_launch(
                &["FlexASIO".into()],
                &["FlexASIO".into()]
            ))
        );
        assert!(settings.to_text().contains("audio_later=1"));
        // A number unreadable takes its default, the driver's own; one out of the engine's bounds
        // drops the whole.
        let unreadable = Settings::parse("audio_asio_driver=FlexASIO\naudio_sample_rate=vite\n");
        assert_eq!(
            AudioConfiguration::from_settings(&unreadable, Platform::Windows)
                .map(|c| c.sample_rate),
            Some(None)
        );
        let bounds = Settings::parse("audio_asio_driver=FlexASIO\naudio_output_left=200\n");
        assert_eq!(
            AudioConfiguration::from_settings(&bounds, Platform::Windows),
            None
        );
    }

    #[test]
    fn the_settings_keep_the_asio_driver_and_hold_none_without_one() {
        let configuration = AudioConfiguration {
            driver: "FlexASIO".into(),
            input_device: None,
            sample_rate: Some(96_000),
            requested_frames: Some(256),
            input_channel: 1,
            output_left: 1,
            output_right: 0,
            wasapi_output: None,
        };
        assert!(configuration.has_driver());
        let mut settings = Settings::default();
        configuration.write_to(&mut settings);
        let text = settings.to_text();
        assert!(text.contains("audio_asio_driver=FlexASIO\n"), "{text}");
        assert_eq!(
            AudioConfiguration::from_settings(&Settings::parse(&text), Platform::Windows),
            Some(configuration.clone())
        );
        // The driver's own rate and size, kept as its own.
        let own = AudioConfiguration::first_launch(&["FlexASIO".into()], &["FlexASIO".into()]);
        let mut settings = Settings::default();
        own.write_to(&mut settings);
        assert_eq!(
            AudioConfiguration::from_settings(
                &Settings::parse(&settings.to_text()),
                Platform::Windows
            ),
            Some(own)
        );
        // Settings that name no driver hold no configuration: the launch is a first one.
        for text in ["", "audio_asio_driver=\naudio_sample_rate=48000\n"] {
            assert_eq!(
                AudioConfiguration::from_settings(&Settings::parse(text), Platform::Windows),
                None,
                "{text}"
            );
        }
    }

    #[test]
    fn a_first_launch_takes_the_first_asio_driver_and_without_one_has_none() {
        let drivers = ["FlexASIO".to_string(), "SSL ASIO Driver 1".to_string()];
        let first = AudioConfiguration::first_launch(&drivers, &drivers);
        assert_eq!(
            first,
            AudioConfiguration {
                driver: "FlexASIO".into(),
                input_device: None,
                sample_rate: None,
                requested_frames: None,
                input_channel: 0,
                output_left: 0,
                output_right: 1,
                wasapi_output: None,
            }
        );
        assert!(first.has_driver());
        assert_eq!(first.validate(), Ok(()));
        // Nothing starts by itself: a first launch, configured or not, is stopped.
        assert_eq!(Transport::default().state(), State::Stopped);
        let none = AudioConfiguration::first_launch(&[], &[]);
        assert_eq!(none, AudioConfiguration::default());
        assert!(!none.has_driver());
        let mut transport = Transport::default();
        let outcome = transport.request(Request::Toggle, none.has_driver());
        assert_eq!((outcome.work, outcome.say), (None, Some(Say::NoDriver)));
    }

    #[test]
    fn f5_with_the_configured_asio_driver_absent_names_it_and_points_to_the_configuration() {
        let mut transport = Transport::default();
        let start = transport.request(Request::Toggle, true);
        assert_eq!(
            transport.driver_absent(start.generation, "FlexASIO".into()),
            Some(Say::DriverAbsent("FlexASIO".into()))
        );
        assert_eq!(transport.state(), State::Stopped);
        assert_eq!(
            transport.driver_absent(start.generation, "FlexASIO".into()),
            None
        );
        let say = Say::DriverAbsent("FlexASIO".into());
        assert_eq!(say.announcement(), Announcement::DriverAbsent);
        assert_eq!(say.priority(), Priority::Urgent);
        with_locale("fr", || {
            assert_eq!(
                say.text(Platform::Windows),
                "Pilote ASIO configuré absent : FlexASIO. Choisissez-en un autre dans Configuration audio."
            );
        });
    }

    #[test]
    fn a_driver_that_refuses_to_open_is_said_in_its_own_words() {
        let mut transport = Transport::default();
        let start = transport.request(Request::Toggle, true);
        let words = "No device is connected to the PC.";
        let say = transport.failed(start.generation, words);
        assert_eq!(say, Some(Say::Error(words.into())));
        assert_eq!(transport.state(), State::Stopped);
        with_locale("fr", || {
            assert_eq!(
                say.unwrap().text(Platform::Windows),
                "Audio coupé. Erreur : No device is connected to the PC."
            );
        });
    }

    #[test]
    fn every_message_has_a_key_and_ordinary_ones_are_ordinary() {
        for say in [
            Say::NoDriver,
            Say::Loading,
            Say::Ready,
            Say::Stopped,
            Say::Busy,
            Say::Configured,
        ] {
            assert_eq!(say.priority(), Priority::Ordinary, "{say:?}");
            assert!(
                say.announcement().key().as_str().starts_with("audio:"),
                "{say:?}"
            );
            assert!(
                with_locale("en", || !say.text(Platform::Windows).is_empty()),
                "{say:?}"
            );
        }
    }

    #[test]
    fn a_chain_change_reloads_only_while_the_sound_passes_or_is_coming() {
        let mut transport = Transport::default();
        assert_eq!(transport.chain_changed(), Outcome::default());
        let start = transport.request(Request::Toggle, true);
        let again = transport.chain_changed();
        assert_eq!(again.work, Some(Work::Open { let_in: true }));
        assert_eq!(again.say, None);
        assert_eq!(transport.started(start.generation, 0), None);
        assert_eq!(transport.started(again.generation, 0), Some(Say::Ready));
        let reload = transport.chain_changed();
        assert_eq!(reload.work, Some(Work::Resume { let_in: true }));
        assert_eq!(reload.say, Some(Say::Loading));
        assert_eq!(transport.state(), State::Starting);
        transport.started(reload.generation, 0);
        transport.request(Request::Mute, true);
        assert_eq!(transport.chain_changed(), Outcome::default());
    }

    #[test]
    fn a_parameter_change_goes_to_the_engine_without_reloading_whenever_a_chain_is_there() {
        let mut transport = Transport::default();
        assert_eq!(transport.parameters_changed(), Outcome::default());
        let start = transport.request(Request::Toggle, true);
        // Queued behind the start: the worker sends it once the chain is published.
        let queued = transport.parameters_changed();
        assert_eq!((queued.work, queued.say), (Some(Work::Parameters), None));
        assert_eq!(queued.generation, start.generation);
        assert_eq!(transport.started(start.generation, 0), Some(Say::Ready));
        let running = transport.parameters_changed();
        assert_eq!(running.work, Some(Work::Parameters));
        assert_eq!(transport.state(), State::Running);
        transport.request(Request::Mute, true);
        assert_eq!(transport.parameters_changed().work, Some(Work::Parameters));
        let resume = transport.request(Request::Toggle, true);
        transport.started(resume.generation, 0);
        transport.request(Request::Toggle, true);
        assert_eq!(transport.state(), State::Stopping);
        assert_eq!(transport.parameters_changed(), Outcome::default());
    }

    #[test]
    fn the_stop_ramp_waits_for_the_fade_and_two_periods() {
        // 5 ms of fade, two periods of 128 frames at 48 kHz (2.67 ms each), 10 ms of margin.
        assert_eq!(stop_ramp(48_000.0, 128).as_micros(), 20_333);
        // A device that reported nothing still waits for the fade and the margin.
        assert_eq!(stop_ramp(0.0, 0).as_millis(), 15);
        // Never more than a quarter of a second, whatever the period.
        assert_eq!(stop_ramp(8_000.0, 8192).as_millis(), 250);
    }

    #[test]
    fn the_default_configuration_has_no_driver_and_is_valid() {
        let configuration = AudioConfiguration::default();
        assert!(!configuration.has_driver());
        assert_eq!(configuration.validate(), Ok(()));
        assert_eq!(
            (configuration.sample_rate, configuration.requested_frames),
            (None, None)
        );
        assert_eq!(
            (
                configuration.input_channel,
                configuration.output_left,
                configuration.output_right
            ),
            (0, 0, 1)
        );
    }

    #[test]
    fn a_configuration_out_of_bounds_is_refused() {
        let good = AudioConfiguration {
            driver: "FlexASIO".into(),
            sample_rate: Some(48_000),
            requested_frames: Some(128),
            ..AudioConfiguration::default()
        };
        assert!(good.has_driver());
        assert_eq!(good.validate(), Ok(()));
        for bad in [
            AudioConfiguration {
                sample_rate: Some(7_999),
                ..good.clone()
            },
            AudioConfiguration {
                sample_rate: Some(192_001),
                ..good.clone()
            },
            AudioConfiguration {
                requested_frames: Some(31),
                ..good.clone()
            },
            AudioConfiguration {
                requested_frames: Some(2_049),
                ..good.clone()
            },
            AudioConfiguration {
                input_channel: 64,
                ..good.clone()
            },
            AudioConfiguration {
                output_right: 64,
                ..good.clone()
            },
            AudioConfiguration {
                driver: "x".repeat(1025),
                ..good.clone()
            },
        ] {
            assert!(bad.validate().is_err(), "{bad:?}");
        }
        // The driver's own rate and size.
        let own = AudioConfiguration {
            sample_rate: None,
            requested_frames: None,
            ..good
        };
        assert_eq!(own.validate(), Ok(()));
    }

    #[test]
    fn a_first_launch_on_the_mac_records_through_the_first_input_and_plays_through_it_if_it_can() {
        let speakers = "MacBook Pro Speakers".to_string();
        let microphone = "MacBook Pro Microphone".to_string();
        let interface = "Scarlett 2i2".to_string();
        // The built-in microphone does not play: the speakers do.
        let built_in = AudioConfiguration::first_launch(
            std::slice::from_ref(&speakers),
            std::slice::from_ref(&microphone),
        );
        assert_eq!(
            (built_in.driver.as_str(), built_in.input_device.as_deref()),
            ("MacBook Pro Speakers", Some("MacBook Pro Microphone"))
        );
        // An interface that records and plays is both.
        let both = AudioConfiguration::first_launch(
            &[speakers.clone(), interface.clone()],
            &[interface.clone(), microphone.clone()],
        );
        assert_eq!(
            (both.driver.as_str(), both.input_device),
            ("Scarlett 2i2", None)
        );
        // Nothing records: the first that plays, with silence in.
        let silent = AudioConfiguration::first_launch(std::slice::from_ref(&speakers), &[]);
        assert_eq!(
            (silent.driver.as_str(), silent.input_device),
            ("MacBook Pro Speakers", None)
        );
    }

    #[test]
    fn each_system_ignores_in_the_settings_what_it_has_not() {
        let copied = Settings::parse(
            "audio_asio_driver=Scarlett 2i2\naudio_input_device=MacBook Pro Microphone\naudio_wasapi_output=Casque\n",
        );
        let mac = AudioConfiguration::from_settings(&copied, Platform::Mac).unwrap();
        assert_eq!(
            (mac.input_device.as_deref(), mac.wasapi_output.as_deref()),
            (Some("MacBook Pro Microphone"), None)
        );
        let windows = AudioConfiguration::from_settings(&copied, Platform::Windows).unwrap();
        assert_eq!(
            (windows.input_device, windows.wasapi_output.as_deref()),
            (None, Some("Casque"))
        );
        // Written and read again on the Mac, the input device stays.
        let mut settings = Settings::default();
        mac.write_to(&mut settings);
        assert_eq!(
            AudioConfiguration::from_settings(&settings, Platform::Mac),
            Some(mac)
        );
    }

    #[test]
    fn the_device_absent_is_the_output_first_then_the_input() {
        let configuration = AudioConfiguration {
            driver: "MacBook Pro Speakers".into(),
            input_device: Some("Scarlett 2i2".into()),
            ..AudioConfiguration::default()
        };
        let speakers = ["MacBook Pro Speakers".to_string()];
        let inputs = ["MacBook Pro Microphone".to_string()];
        assert_eq!(
            configuration.absent_device(&[], &inputs),
            Some("MacBook Pro Speakers")
        );
        assert_eq!(
            configuration.absent_device(&speakers, &inputs),
            Some("Scarlett 2i2")
        );
        assert_eq!(
            configuration.absent_device(&speakers, &["Scarlett 2i2".into()]),
            None
        );
        assert_eq!(AudioConfiguration::default().absent_device(&[], &[]), None);
    }

    /// Everything the transport says, and the Journal's lines of the device.
    fn every_text(platform: Platform) -> Vec<String> {
        let says = [
            Say::NoDriver,
            Say::Loading,
            Say::Ready,
            Say::Stopped,
            Say::Busy,
            Say::Configured,
            Say::DeviceFault,
            Say::Muted,
            Say::Restored,
            Say::ShortcutUnavailable("Ctrl+Shift+Space".into()),
            Say::Error("x".into()),
            Say::EngineUnavailable("x".into()),
            Say::DevicesUnavailable("x".into()),
            Say::DriverAbsent("Scarlett 2i2".into()),
            Say::DriverLost("x".into()),
            Say::DriverBack { muted: false },
            Say::DriverBack { muted: true },
            Say::DriverSettings {
                rate: 48_000,
                frames: 128,
            },
            Say::Waiting,
        ];
        let mut texts: Vec<String> = says.iter().map(|say| say.text(platform)).collect();
        texts.push(driver_reset_text(platform));
        texts.push(absent_driver_text("Scarlett 2i2", platform));
        texts
    }

    #[test]
    fn nothing_the_mac_says_of_the_sound_speaks_of_asio_or_a_driver_in_any_language() {
        use devices::tests::{in_every_language, windows_words};
        let spoken: Vec<_> = in_every_language(|| every_text(Platform::Mac))
            .into_iter()
            .filter(|(_, text)| !windows_words(text).is_empty())
            .collect();
        assert!(spoken.is_empty(), "{spoken:#?}");
        // Windows says what it said.
        with_locale("fr", || {
            assert_eq!(
                Say::Waiting.text(Platform::Windows),
                "En attente du retour du pilote audio."
            );
            assert_eq!(
                Say::Waiting.text(Platform::Mac),
                "En attente du retour du périphérique audio."
            );
        });
    }
}
