//! The NAM numeric meter (Ctrl+L) and the audio status (Ctrl+I): measurements read on demand,
//! never spoken continuously.
//!
//! [`Meter`] owns the one request of the meter window: which engine request it is, for which
//! block and which published chain, and what the window says about it. A request made stale by a
//! change of selection, chain or audio state is retired: its terminal result stays readable,
//! marked historical, and never revives.

use crate::audio::AudioConfiguration;
use crate::chain::NodeId;
use crate::dialog_keys::DialogKey;
use crate::model::ModelAsset;
use crate::platform::Platform;
use crate::text::{fill, t};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeterState {
    Idle,
    Waiting,
    Measuring,
    Completed,
    Cancelled,
    Unavailable,
}

impl MeterState {
    pub fn from_code(code: u64) -> Option<MeterState> {
        use MeterState::*;
        [Idle, Waiting, Measuring, Completed, Cancelled, Unavailable]
            .get(usize::try_from(code).ok()?)
            .copied()
    }

    pub fn terminal(self) -> bool {
        matches!(
            self,
            MeterState::Completed | MeterState::Cancelled | MeterState::Unavailable
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MeterReason {
    None,
    UserCancelled,
    Replaced,
    StructureChanged,
    ParametersChanged,
    Stopped,
    ConfigurationChanged,
    DeviceChanged,
    DeviceFault,
    NonFinite,
    ProcessingFault,
    InputUnavailable,
    FrameCounterOverflow,
}

impl MeterReason {
    pub fn from_code(code: u64) -> Option<MeterReason> {
        use MeterReason::*;
        [
            None,
            UserCancelled,
            Replaced,
            StructureChanged,
            ParametersChanged,
            Stopped,
            ConfigurationChanged,
            DeviceChanged,
            DeviceFault,
            NonFinite,
            ProcessingFault,
            InputUnavailable,
            FrameCounterOverflow,
        ]
        .get(usize::try_from(code).ok()?)
        .copied()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceKind {
    None,
    Offline,
    /// The plugin's engine, in its host.
    Host,
    Asio,
    /// The application's engine on macOS, which the engine reports as it reports ASIO.
    CoreAudio,
}

impl SourceKind {
    pub fn from_code(code: u64) -> Option<SourceKind> {
        [
            SourceKind::None,
            SourceKind::Offline,
            SourceKind::Host,
            SourceKind::Asio,
        ]
        .get(usize::try_from(code).ok()?)
        .copied()
    }

    /// The source as `platform` has it: the engine's own device is Core Audio on macOS.
    pub fn on(self, platform: Platform) -> SourceKind {
        match (self, platform) {
            (SourceKind::Asio, Platform::Mac) => SourceKind::CoreAudio,
            (source, _) => source,
        }
    }
}

/// Where in the block the meter listens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tap {
    EngineInput,
    NamInput,
    BlockOutput,
}

impl Tap {
    pub fn from_code(code: u64) -> Option<Tap> {
        [Tap::EngineInput, Tap::NamInput, Tap::BlockOutput]
            .get(usize::try_from(code).ok()?)
            .copied()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Availability {
    Available,
    Bypassed,
    ModelNotPrepared,
    InputUnavailable,
    NotObserved,
    Incomplete,
}

impl Availability {
    pub fn from_code(code: u64) -> Option<Availability> {
        use Availability::*;
        [
            Available,
            Bypassed,
            ModelNotPrepared,
            InputUnavailable,
            NotObserved,
            Incomplete,
        ]
        .get(usize::try_from(code).ok()?)
        .copied()
    }
}

/// One channel of a tap. Unpaired non-finite values were seen beyond the common complete-channel
/// prefix: they never count as samples.
#[derive(Clone, Debug, PartialEq)]
pub struct Channel {
    pub count: u64,
    pub peak: Option<f64>,
    pub rms: Option<f64>,
    pub full_scale_count: u64,
    pub non_finite_count: u64,
    pub unpaired_non_finite_count: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TapResult {
    pub tap: Tap,
    pub availability: Availability,
    pub channels: Vec<Channel>,
}

/// What `namplivi_nam_meter_poll` says, field for field.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub request_id: u64,
    pub state: MeterState,
    pub reason: MeterReason,
    pub configuration_revision: u64,
    pub structure_revision: u64,
    pub parameter_sequence: u64,
    pub source: SourceKind,
    pub node_id: Option<String>,
    pub model_sha256: Option<String>,
    pub sample_rate: Option<f64>,
    pub target_frames: u64,
    pub first_frame: Option<u64>,
    pub frames_observed: u64,
    pub taps: Vec<TapResult>,
}

/// `value` with at most `places` decimals, trailing zeros dropped when `trim`, and the decimal
/// separator of the interface's language.
fn number(value: f64, places: usize, trim: bool) -> String {
    let mut written = format!("{value:.places$}");
    if trim && written.contains('.') {
        written = written
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string();
    }
    if written == "-0" {
        written = "0".into();
    }
    match written.split_once('.') {
        Some((whole, fraction)) => fill(&t("{0}.{1}"), &[whole, fraction]),
        None => written,
    }
}

/// A level from `count` samples whose amplitude is `amplitude` (1 is full scale): unknown without
/// a usable sample, digital silence at zero, otherwise in dBFS.
pub fn level(count: u64, amplitude: Option<f64>) -> String {
    match amplitude {
        Some(value) if count > 0 && value.is_finite() && value >= 0.0 => {
            if value == 0.0 {
                t("Digital silence")
            } else {
                format!("{} dBFS", number(20.0 * value.log10(), 3, true))
            }
        }
        _ => t("Unknown, no usable measurement"),
    }
}

fn state_text(state: MeterState) -> String {
    match state {
        MeterState::Idle => t("No request admitted."),
        MeterState::Waiting => t("Waiting for the audio window to begin."),
        MeterState::Measuring => t("Measurement in progress."),
        MeterState::Completed => {
            t("Measurement window completed. Review each point’s availability separately.")
        }
        MeterState::Cancelled => t("Measurement cancelled; the full window is not valid."),
        MeterState::Unavailable => t("Measurement unavailable."),
    }
}

fn reason_text(reason: MeterReason) -> String {
    match reason {
        MeterReason::None => String::new(),
        MeterReason::UserCancelled => t("Cancellation requested."),
        MeterReason::Replaced => t("Another request replaced this measurement."),
        MeterReason::StructureChanged => t("The chain structure changed."),
        MeterReason::ParametersChanged => t("Published parameters changed."),
        MeterReason::Stopped => t("The engine was stopped."),
        MeterReason::ConfigurationChanged => t("Audio configuration changed."),
        MeterReason::DeviceChanged => t("The device changed."),
        MeterReason::DeviceFault => t("The device reported a fault."),
        MeterReason::NonFinite => t("A non-finite value was observed."),
        MeterReason::ProcessingFault => t("Processing encountered a fault."),
        MeterReason::InputUnavailable => t("The input source is unavailable."),
        MeterReason::FrameCounterOverflow => t("The sample counter limit was reached."),
    }
}

fn source_text(source: SourceKind) -> String {
    match source {
        SourceKind::None => t("Unknown"),
        SourceKind::Offline => t("Offline rendering"),
        SourceKind::Host => t("Plugin host"),
        SourceKind::Asio => "ASIO".into(),
        SourceKind::CoreAudio => "Core Audio".into(),
    }
}

pub fn tap_text(tap: Tap) -> String {
    match tap {
        Tap::EngineInput => t("Engine input: original source"),
        Tap::NamInput => t("NAM input after input gain"),
        Tap::BlockOutput => {
            t("Block output after IR and output volume, before mixing and protection")
        }
    }
}

fn availability_text(availability: Availability) -> String {
    match availability {
        Availability::Available => t("Point available."),
        Availability::Bypassed => t("Block or route bypassed."),
        Availability::ModelNotPrepared => t("No model prepared."),
        Availability::InputUnavailable => t("Input unavailable."),
        Availability::NotObserved => t("Point not observed."),
        Availability::Incomplete => t("Incomplete observation."),
    }
}

pub fn progress_help() -> String {
    t(
        "The measurement covers two seconds actually processed, including transitions in progress. Without observed samples, no measurement is available. The text remains stable during collection.",
    )
}

pub fn result_help() -> String {
    t(
        "Each channel is described separately. Peak is the largest observed magnitude; RMS is the square root of the mean square. dBFS equals 20 × log10(amplitude), with 1 representing 0 dBFS. Zero with observed samples means digital silence; no samples means unknown level. Non-finite values outside the common prefix were actually observed but provide no value for an unreached channel. A count of values ≥ 1 is not evidence of analog clipping. These data do not calibrate the interface or propose a target or automatic gain.",
    )
}

/// The window's keys and what it does, the chords those of `platform`.
pub fn window_help(platform: Platform) -> String {
    fill(
        &t(
            "With the engine already open, Measure requests two seconds of measurement on the selected block. If the chain is still being sent to the engine, wait and choose Measure again. Cancel stops the request and leaves its state available for review. Close or Escape closes this window and cancels its request. Tab and {0} move through controls. F1 explains the values. The measurement never adjusts gain automatically.",
        ),
        &[&DialogKey::PreviousControl.written(platform)],
    )
}

/// The engine's report, as the meter window reads it.
pub fn format(snapshot: &Snapshot) -> String {
    let known = |value: Option<String>| value.unwrap_or_else(|| t("Unknown"));
    let rate = snapshot.sample_rate.map(|r| number(r, 3, true));
    let mut lines = vec![
        state_text(snapshot.state),
        reason_text(snapshot.reason),
        fill(
            &t("Source: {0}. Effective sample rate: {1} Hz."),
            &[&source_text(snapshot.source), &known(rate)],
        ),
    ];
    if !snapshot.state.terminal() {
        lines.push(progress_help());
        return join(lines);
    }
    lines.push(fill(
        &t("Observed samples per channel: {0}, from a target of {1}. First sample: {2}."),
        &[
            &snapshot.frames_observed.to_string(),
            &snapshot.target_frames.to_string(),
            &known(snapshot.first_frame.map(|f| f.to_string())),
        ],
    ));
    if snapshot.state != MeterState::Completed {
        lines.push(t(
            "Any values below describe only the observed part. They are not a valid two-second result."
        ));
    }
    for tap in &snapshot.taps {
        lines.push(format!(
            "{}. {}",
            tap_text(tap.tap),
            availability_text(tap.availability)
        ));
        if tap.channels.is_empty() {
            lines.push(t("No channel observed."));
        }
        for (index, channel) in tap.channels.iter().enumerate() {
            let label = match (tap.channels.len(), index) {
                (1, _) => t("Mono channel"),
                (_, 0) => t("Left channel"),
                _ => t("Right channel"),
            };
            lines.push(fill(
                &t(
                    "{0}. Finite samples: {1}. Peak: {2}. RMS level: {3}. Values with magnitude at least 1: {4}. Non-finite values: {5}. Non-finite values seen outside the common prefix: {6}."
                ),
                &[
                    &label,
                    &channel.count.to_string(),
                    &level(channel.count, channel.peak),
                    &level(channel.count, channel.rms),
                    &channel.full_scale_count.to_string(),
                    &channel.non_finite_count.to_string(),
                    &channel.unpaired_non_finite_count.to_string(),
                ],
            ));
        }
    }
    lines.push(fill(
        &t("Request {0}. Block: {1}. Prepared NAM hash: {2}."),
        &[
            &snapshot.request_id.to_string(),
            &known(snapshot.node_id.clone()),
            &known(snapshot.model_sha256.clone()),
        ],
    ));
    lines.push(fill(
        &t("Configuration revision {0}; structure {1}; parameter sequence {2}."),
        &[
            &snapshot.configuration_revision.to_string(),
            &snapshot.structure_revision.to_string(),
            &snapshot.parameter_sequence.to_string(),
        ],
    ));
    lines.push(result_help());
    join(lines)
}

fn join(lines: Vec<String>) -> String {
    lines
        .into_iter()
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// What the meter window says before, or instead of, a result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    Ready,
    Stopped,
    Busy,
    Stale,
    NoSelection,
    Cancelled,
    Failed(String),
}

impl Notice {
    pub fn text(&self) -> String {
        match self {
            Notice::Ready => t(
                "Ready to request a measurement from the already open engine. Choose Measure two seconds.",
            ),
            Notice::Stopped => t(
                "Engine stopped. Start audio with its usual commands before requesting a measurement. This window does not start it.",
            ),
            Notice::Busy => {
                t("A load is in progress. Wait for it to finish, then choose Measure two seconds.")
            }
            Notice::Stale => t(
                "Engine data do not yet match the current request. Wait, then choose Measure two seconds.",
            ),
            Notice::NoSelection => t("Select a NAM block to request a measurement."),
            Notice::Cancelled => t("Request cancelled."),
            Notice::Failed(error) => {
                fill(&t("The measurement could not be obtained: {0}"), &[error])
            }
        }
    }
}

/// Why a request no longer describes what is playing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Selection,
    Chain,
    Audio,
}

impl Change {
    fn text(self) -> String {
        match self {
            Change::Selection => t("the selection changed"),
            Change::Chain => t("the chain or its settings changed"),
            Change::Audio => t("audio state or configuration changed"),
        }
    }
}

/// What a request was made for: a block of the chain as the engine had it published.
#[derive(Clone, Debug, PartialEq)]
pub struct Context {
    pub node: NodeId,
    pub name: String,
    pub structure_revision: u64,
    pub parameter_sequence: u64,
    pub sample_rate: f64,
    pub model_sha256: Option<String>,
}

#[derive(Clone, Debug)]
struct Request {
    id: u64,
    context: Context,
    snapshot: Option<Snapshot>,
    retired: bool,
    historical: Option<Change>,
    cancel_sent: bool,
    completion_said: bool,
    read_failed: bool,
}

impl Request {
    fn terminal(&self) -> bool {
        self.snapshot.as_ref().is_some_and(|s| s.state.terminal())
    }

    /// Whether `snapshot` is the engine's report on this very request.
    fn matches(&self, snapshot: &Snapshot) -> bool {
        let context = &self.context;
        if snapshot.request_id != self.id
            || snapshot.request_id == 0
            || snapshot.node_id.as_deref() != Some(&context.node.to_string())
            || snapshot.structure_revision != context.structure_revision
            || snapshot.parameter_sequence != context.parameter_sequence
            || snapshot.configuration_revision == 0
            || snapshot.sample_rate != Some(context.sample_rate)
        {
            return false;
        }
        let nothing_prepared = snapshot.model_sha256.is_none()
            && snapshot.taps.iter().any(|tap| {
                tap.tap == Tap::NamInput
                    && matches!(
                        tap.availability,
                        Availability::Bypassed | Availability::ModelNotPrepared
                    )
            });
        nothing_prepared
            || snapshot
                .model_sha256
                .as_deref()
                .zip(context.model_sha256.as_deref())
                .is_some_and(|(a, b)| a.eq_ignore_ascii_case(b))
    }
}

/// What a poll's report did to the meter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Accepted {
    /// Not for this request, or a late report the window no longer wants.
    Ignored,
    Updated,
    /// The measurement just completed: say this, once.
    Completed(String),
    /// The engine reports another request than this one: the window says so, and this
    /// request's engine side is to be cancelled, if it is given.
    Stale(Option<u64>),
}

/// The meter window's one request and what the window says.
#[derive(Clone, Debug)]
pub struct Meter {
    notice: Option<Notice>,
    request: Option<Request>,
}

impl Meter {
    pub fn new(notice: Notice) -> Meter {
        Meter {
            notice: Some(notice),
            request: None,
        }
    }

    pub fn notice(&mut self, notice: Notice) {
        self.notice = Some(notice);
    }

    /// The engine admitted request `id` for `context`: it replaces any earlier one.
    pub fn begin(&mut self, id: u64, context: Context) {
        self.notice = None;
        self.request = Some(Request {
            id,
            context,
            snapshot: None,
            retired: false,
            historical: None,
            cancel_sent: false,
            completion_said: false,
            read_failed: false,
        });
    }

    /// The request still collecting, which the user may cancel: none once it is retired or its
    /// result is final.
    pub fn measuring(&self) -> Option<u64> {
        self.request
            .as_ref()
            .filter(|r| !r.retired && !r.terminal())
            .map(|r| r.id)
    }

    /// The block the request collecting is for.
    pub fn measured_node(&self) -> Option<NodeId> {
        self.request
            .as_ref()
            .filter(|r| !r.retired && !r.terminal())
            .map(|r| r.context.node)
    }

    /// The request whose report is still to read, retired or not: until its result is final or a
    /// read of it fails.
    pub fn to_poll(&self) -> Option<u64> {
        self.request
            .as_ref()
            .filter(|r| !r.terminal() && !r.read_failed)
            .map(|r| r.id)
    }

    pub fn accept(&mut self, snapshot: Snapshot) -> Accepted {
        let Some(request) = self.request.as_mut() else {
            return Accepted::Ignored;
        };
        if request.terminal() {
            return Accepted::Ignored;
        }
        if !request.matches(&snapshot) {
            if request.retired {
                return Accepted::Ignored;
            }
            let cancel = self.retire_with(None);
            self.notice = Some(Notice::Stale);
            return Accepted::Stale(cancel);
        }
        // A retired request keeps a final report, never a late one still collecting.
        if request.retired && !snapshot.state.terminal() {
            return Accepted::Ignored;
        }
        let completed = snapshot.state == MeterState::Completed;
        request.snapshot = Some(snapshot);
        self.notice = None;
        if completed && !request.retired && !request.completion_said {
            request.completion_said = true;
            return Accepted::Completed(fill(
                &t(
                    "Numeric measurement completed for {0}. The result can be reviewed in the meter window.",
                ),
                &[&request.context.name],
            ));
        }
        Accepted::Updated
    }

    /// The request no longer describes what plays, because of `change`: its final result stays
    /// readable, marked historical. The engine request to cancel, if it still collects.
    pub fn retire(&mut self, change: Change) -> Option<u64> {
        self.retire_with(Some(change))
    }

    /// The user cancelled: the window says so and the request's state stays readable.
    pub fn cancel(&mut self) -> Option<u64> {
        self.measuring()?;
        self.notice = Some(Notice::Cancelled);
        self.retire_with(None)
    }

    /// The report could not be read: the window says why, and the request is not read again.
    pub fn fail(&mut self, error: String) -> Option<u64> {
        let cancel = self.retire_with(None);
        if let Some(request) = self.request.as_mut() {
            request.read_failed = true;
        }
        self.notice = Some(Notice::Failed(error));
        cancel
    }

    fn retire_with(&mut self, change: Option<Change>) -> Option<u64> {
        let request = self.request.as_mut()?;
        if request.retired && change.is_none() {
            return None;
        }
        request.retired = true;
        if change.is_some() {
            request.historical = change;
        }
        if request.cancel_sent || request.terminal() {
            return None;
        }
        request.cancel_sent = true;
        Some(request.id)
    }

    /// The window's text: what it says now, the result if there is one, then its keys, those of
    /// `platform`.
    pub fn text(&self, platform: Platform) -> String {
        let mut parts = Vec::new();
        if let Some(notice) = &self.notice {
            parts.push(notice.text());
        }
        if let Some(request) = &self.request {
            if let Some(change) = request.historical {
                parts.push(fill(
                    &t("Historical result. It does not describe the current context: {0}"),
                    &[&change.text()],
                ));
            }
            if let Some(snapshot) = &request.snapshot
                && (!request.retired || snapshot.state.terminal())
            {
                parts.push(format(snapshot));
            }
        }
        parts.push(window_help(platform));
        join(parts)
    }
}

/// What the audio status says, as plain values: the engine's counters (`NampliviTelemetry`) and its
/// rates (`NampliviRateInfo`), whichever engine reports them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AudioStatus {
    /// The device runs and the output is not muted.
    pub sounding: bool,
    pub device_rate: f64,
    pub chain_rate: f64,
    /// A resampling boundary stands between the device and the chain.
    pub boundary_active: bool,
    /// The boundary's delay as the engine measured it, in device samples.
    pub boundary_latency: u32,
    /// The boundary's and the block adapter's delays together, in device samples: what a plugin
    /// announces to its host, and the engine's part of the local total.
    pub total_latency: u32,
    pub effective_frames: u32,
    pub block_frames: u32,
    /// The driver's own, in device samples.
    pub input_latency: u32,
    pub output_latency: u32,
    pub input_peak: f64,
    pub output_peak: f64,
    pub cpu_last: f64,
    pub cpu_max: f64,
    pub overloads: u64,
    pub faults: u64,
    pub rt_allocations: u64,
    pub applied_revision: u64,
}

fn peak(amplitude: f64) -> String {
    if amplitude.is_finite() && amplitude > 0.0 {
        format!("{} dBFS", number(20.0 * amplitude.log10(), 1, false))
    } else if amplitude == 0.0 {
        t("Digital silence")
    } else {
        t("Unknown")
    }
}

fn milliseconds(samples: u32, rate: f64) -> f64 {
    if rate > 0.0 {
        f64::from(samples) * 1000.0 / rate
    } else {
        0.0
    }
}

fn percent(fraction: f64) -> String {
    format!("{} %", number(fraction * 100.0, 1, false))
}

fn state_line(sounding: bool) -> String {
    fill(
        &t("State: {0}."),
        &[&if sounding {
            t("running")
        } else {
            t("muted or stopped")
        }],
    )
}

/// The devices configured: the ASIO driver on Windows, the input and output devices on macOS.
fn driver_line(configured: &AudioConfiguration, platform: Platform) -> String {
    match (platform, &configured.input_device) {
        (Platform::Windows, _) => fill(&t("Driver: {0}, {1}."), &["ASIO", &configured.driver]),
        (Platform::Mac, None) => fill(&t("Device: {0}."), &[&configured.driver]),
        (Platform::Mac, Some(input)) => fill(
            &t("Input device: {0}. Output device: {1}."),
            &[input, &configured.driver],
        ),
    }
}

fn boundary_line(s: &AudioStatus) -> String {
    fill(
        &if s.boundary_active {
            t("Resampling boundary: active. Added delay: {0} samples, {1} ms.")
        } else {
            t("Resampling boundary: inactive. Added delay: {0} samples, {1} ms.")
        },
        &[
            &s.boundary_latency.to_string(),
            &number(milliseconds(s.boundary_latency, s.device_rate), 2, true),
        ],
    )
}

/// The driver's latencies and the engine's whole delay, all in device samples, summed: the block
/// adapter's own count is in chain samples and would mean another duration at another rate.
fn total_latency_line(s: &AudioStatus, platform: Platform) -> String {
    let total = s.input_latency + s.output_latency + s.total_latency;
    fill(
        &match platform {
            Platform::Windows => t(
                "Total reported latency: {0} ms, that is {1} samples: driver input {2}, driver output {3}, engine {4}. This is not a measured round trip.",
            ),
            Platform::Mac => t(
                "Total reported latency: {0} ms, that is {1} samples: device input {2}, device output {3}, engine {4}. This is not a measured round trip.",
            ),
        },
        &[
            &number(milliseconds(total, s.device_rate), 2, true),
            &total.to_string(),
            &s.input_latency.to_string(),
            &s.output_latency.to_string(),
            &s.total_latency.to_string(),
        ],
    )
}

/// The engine's peaks, load, faults and revision, wherever it runs.
fn engine_lines(s: &AudioStatus) -> [String; 4] {
    [
        fill(
            &t("Input peak: {0}; output: {1}."),
            &[&peak(s.input_peak), &peak(s.output_peak)],
        ),
        fill(
            &t("Last callback load: {0}; maximum: {1}. Overruns: {2}."),
            &[
                &percent(s.cpu_last),
                &percent(s.cpu_max),
                &s.overloads.to_string(),
            ],
        ),
        fill(
            &t("Faults: {0}. Allocations or deallocations observed during rendering: {1}."),
            &[&s.faults.to_string(), &s.rt_allocations.to_string()],
        ),
        fill(
            &t("Applied audio revision: {0}."),
            &[&s.applied_revision.to_string()],
        ),
    ]
}

fn push_model(text: &mut String, model: Option<&ModelAsset>) {
    text.push_str("\n\n");
    match model {
        None => text.push_str(&t("No model assigned to the selected block.")),
        Some(model) => {
            let rate = match model.assumed_sample_rate {
                Some(rate) => fill(&t("Assumed sample rate: {0} Hz."), &[&rate.to_string()]),
                None => t("Sample rate declared by the file."),
            };
            text.push_str(&fill(
                &t("Selected model: {0}\nSHA-256: {1}\n{2}"),
                &[&model.path, &model.sha256, &rate],
            ));
        }
    }
}

/// Ctrl+I: the audio counters, `None` before the engine is loaded, the devices configured, `None`
/// when there is none, then the selected block's model, in the words of `platform`. The latency is
/// a sum of what is reported, never a measured round trip.
pub fn audio_status_text(
    status: Option<&AudioStatus>,
    configured: Option<&AudioConfiguration>,
    model: Option<&ModelAsset>,
    platform: Platform,
) -> String {
    let line = |configured| driver_line(configured, platform);
    let mut text = match (status, configured) {
        (None, None) => t("Audio not configured."),
        (None, Some(configured)) => [state_line(false), line(configured)].join("\n"),
        (Some(s), configured) => {
            let mut lines = vec![state_line(s.sounding)];
            lines.extend(configured.map(line));
            lines.extend([
                fill(
                    &t("Device sample rate: {0} Hz. Chain sample rate: {1} Hz."),
                    &[
                        &number(s.device_rate, 3, true),
                        &number(s.chain_rate, 3, true),
                    ],
                ),
                boundary_line(s),
                fill(
                    &t("Effective period: {0} samples. Processing block: {1} samples."),
                    &[&s.effective_frames.to_string(), &s.block_frames.to_string()],
                ),
                total_latency_line(s, platform),
            ]);
            lines.extend(engine_lines(s));
            lines.join("\n")
        }
    };
    push_model(&mut text, model);
    text
}

/// What the host tells an instance of the plugin about itself, when it tells it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InstanceNames {
    pub host: Option<String>,
    pub track: Option<String>,
}

/// Ctrl+I in a remote tab: what the instance reports, said as the local status says it, without
/// what only a device has (its period, its own latencies, its running state: the plugin's engine
/// reports itself stopped while the host renders through it). The host gives the device's rate,
/// and the instance's whole delay is the one it announces to the host.
pub fn instance_status_text(
    status: Option<&AudioStatus>,
    names: &InstanceNames,
    model: Option<&ModelAsset>,
) -> String {
    let mut lines = Vec::new();
    if let Some(host) = &names.host {
        lines.push(fill(&t("Host: {0}."), &[host]));
    }
    if let Some(track) = &names.track {
        lines.push(fill(&t("Track: {0}."), &[track]));
    }
    match status {
        None => lines.push(t("Audio not configured.")),
        Some(s) => {
            lines.push(fill(
                &t("Host sample rate: {0} Hz. Chain sample rate: {1} Hz."),
                &[
                    &number(s.device_rate, 3, true),
                    &number(s.chain_rate, 3, true),
                ],
            ));
            lines.push(boundary_line(s));
            lines.push(fill(
                &t("Delay announced to the host: {0} samples, {1} ms."),
                &[
                    &s.total_latency.to_string(),
                    &number(milliseconds(s.total_latency, s.device_rate), 2, true),
                ],
            ));
            lines.extend(engine_lines(s));
        }
    }
    let mut text = lines.join("\n");
    push_model(&mut text, model);
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::with_locale;

    fn flexasio() -> AudioConfiguration {
        AudioConfiguration {
            driver: "FlexASIO".into(),
            ..AudioConfiguration::default()
        }
    }

    #[test]
    fn on_the_mac_the_status_names_the_devices_and_never_a_driver() {
        let built_in = AudioConfiguration {
            driver: "MacBook Pro Speakers".into(),
            input_device: Some("MacBook Pro Microphone".into()),
            ..AudioConfiguration::default()
        };
        let text = with_locale("fr", || {
            audio_status_text(
                Some(&status_at_48_khz()),
                Some(&built_in),
                None,
                Platform::Mac,
            )
        });
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines[1],
            "Périphérique d’entrée : MacBook Pro Microphone. Périphérique de sortie : MacBook Pro Speakers."
        );
        assert_eq!(
            lines[5],
            "Latence totale rapportée : 4,67 ms, soit 224 échantillons : entrée du périphérique 64, sortie du périphérique 96, moteur 64. Ce n’est pas un aller-retour mesuré."
        );
        let one = AudioConfiguration {
            input_device: None,
            ..built_in
        };
        let text = with_locale("fr", || {
            audio_status_text(None, Some(&one), None, Platform::Mac)
        });
        assert_eq!(
            text.lines().nth(1),
            Some("Périphérique : MacBook Pro Speakers.")
        );
        // The meter's source: the engine's device is Core Audio.
        assert_eq!(SourceKind::Asio.on(Platform::Mac), SourceKind::CoreAudio);
        assert_eq!(SourceKind::Asio.on(Platform::Windows), SourceKind::Asio);
        assert_eq!(SourceKind::Host.on(Platform::Mac), SourceKind::Host);
        let mut report = snapshot(3, NodeId::new(), MeterState::Completed);
        report.source = SourceKind::CoreAudio;
        let text = with_locale("fr", || format(&report));
        assert!(text.contains("Source : Core Audio."), "{text}");
    }

    fn channel(count: u64, peak: f64, rms: f64) -> Channel {
        Channel {
            count,
            peak: (count > 0).then_some(peak),
            rms: (count > 0).then_some(rms),
            full_scale_count: 0,
            non_finite_count: 0,
            unpaired_non_finite_count: 0,
        }
    }

    fn context(node: NodeId) -> Context {
        Context {
            node,
            name: "amp".into(),
            structure_revision: 4,
            parameter_sequence: 1,
            sample_rate: 48_000.0,
            model_sha256: Some("ab".repeat(32)),
        }
    }

    fn snapshot(id: u64, node: NodeId, state: MeterState) -> Snapshot {
        Snapshot {
            request_id: id,
            state,
            reason: MeterReason::None,
            configuration_revision: 1,
            structure_revision: 4,
            parameter_sequence: 1,
            source: SourceKind::Asio,
            node_id: Some(node.to_string()),
            model_sha256: Some("AB".repeat(32)),
            sample_rate: Some(48_000.0),
            target_frames: 96_000,
            first_frame: Some(512),
            frames_observed: if state.terminal() { 96_000 } else { 100 },
            taps: vec![TapResult {
                tap: Tap::EngineInput,
                availability: Availability::Available,
                channels: vec![channel(96_000, 0.5, 0.25)],
            }],
        }
    }

    #[test]
    fn a_level_is_in_dbfs_with_the_languages_separator_silence_and_unknown_said_as_such() {
        with_locale("fr", || {
            assert_eq!(level(10, Some(0.5)), "-6,021 dBFS");
            assert_eq!(level(10, Some(1.0)), "0 dBFS");
            assert_eq!(level(10, Some(0.1)), "-20 dBFS");
            assert_eq!(level(10, Some(0.0)), "Silence numérique");
            assert_eq!(level(0, Some(0.5)), "Inconnu, aucune mesure exploitable");
            assert_eq!(level(10, None), "Inconnu, aucune mesure exploitable");
            assert_eq!(
                level(10, Some(f64::NAN)),
                "Inconnu, aucune mesure exploitable"
            );
            assert_eq!(level(10, Some(-1.0)), "Inconnu, aucune mesure exploitable");
        });
        with_locale("en", || assert_eq!(level(10, Some(0.25)), "-12.041 dBFS"));
    }

    #[test]
    fn the_source_is_the_asio_driver_or_the_plugins_host() {
        let mut report = snapshot(3, NodeId::new(), MeterState::Completed);
        report.source = SourceKind::from_code(3).unwrap();
        let text = with_locale("fr", || format(&report));
        assert!(
            text.contains("Source : ASIO. Fréquence effective : 48000 Hz."),
            "{text}"
        );
        // The plugin's engine measures what its host gives it.
        report.source = SourceKind::from_code(2).unwrap();
        let text = with_locale("fr", || format(&report));
        assert!(
            text.contains("Source : Hôte du plugin. Fréquence effective : 48000 Hz."),
            "{text}"
        );
        assert_eq!(SourceKind::from_code(4), None);
    }

    #[test]
    fn a_completed_report_says_each_tap_and_channel_and_what_is_unknown() {
        let node = NodeId::new();
        let mut report = snapshot(3, node, MeterState::Completed);
        report.model_sha256 = None;
        report.first_frame = None;
        report.taps.push(TapResult {
            tap: Tap::NamInput,
            availability: Availability::ModelNotPrepared,
            channels: vec![],
        });
        report.taps.push(TapResult {
            tap: Tap::BlockOutput,
            availability: Availability::Available,
            channels: vec![channel(96_000, 0.0, 0.0), channel(0, 0.0, 0.0)],
        });
        let text = with_locale("fr", || format(&report));
        let lines: Vec<&str> = text.split("\n\n").collect();
        assert_eq!(
            lines[..4],
            [
                "Fenêtre de relevé terminée. Consultez séparément la disponibilité de chaque point.",
                "Source : ASIO. Fréquence effective : 48000 Hz.",
                "Échantillons observés par canal : 96000, sur une cible de 96000. Premier échantillon : Inconnu.",
                "Entrée moteur : source originale. Point disponible.",
            ]
        );
        assert!(
            text.contains(
                "Canal mono. Échantillons finis : 96000. Crête : -6,021 dBFS. Niveau efficace RMS : -12,041 dBFS."
            ),
            "{text}"
        );
        assert!(
            text.contains(
                "Entrée NAM après gain d’entrée. Aucun modèle préparé.\n\nAucun canal observé."
            ),
            "{text}"
        );
        assert!(
            text.contains("Canal gauche. Échantillons finis : 96000. Crête : Silence numérique."),
            "{text}"
        );
        assert!(
            text.contains(
                "Canal droit. Échantillons finis : 0. Crête : Inconnu, aucune mesure exploitable."
            ),
            "{text}"
        );
        assert!(
            text.contains(&format!(
                "Demande 3. Bloc : {node}. Empreinte du NAM préparé : Inconnu."
            )),
            "{text}"
        );
    }

    #[test]
    fn a_report_still_collecting_shows_no_value_and_a_partial_one_says_it_is_partial() {
        let node = NodeId::new();
        let text = with_locale("en", || format(&snapshot(1, node, MeterState::Measuring)));
        assert_eq!(
            text,
            format!(
                "Measurement in progress.\n\nSource: ASIO. Effective sample rate: 48000 Hz.\n\n{}",
                with_locale("en", progress_help)
            )
        );
        let mut cancelled = snapshot(1, node, MeterState::Cancelled);
        cancelled.reason = MeterReason::UserCancelled;
        let text = with_locale("en", || format(&cancelled));
        assert!(
            text.starts_with(
                "Measurement cancelled; the full window is not valid.\n\nCancellation requested.\n\n"
            ),
            "{text}"
        );
        assert!(
            text.contains("They are not a valid two-second result."),
            "{text}"
        );
    }

    #[test]
    fn a_request_reports_its_completion_once_and_keeps_its_result() {
        let node = NodeId::new();
        let mut meter = Meter::new(Notice::Ready);
        meter.begin(7, context(node));
        assert_eq!(meter.measuring(), Some(7));
        assert_eq!(meter.measured_node(), Some(node));
        assert_eq!(
            meter.accept(snapshot(7, node, MeterState::Measuring)),
            Accepted::Updated
        );
        let said = with_locale("fr", || {
            meter.accept(snapshot(7, node, MeterState::Completed))
        });
        assert_eq!(
            said,
            Accepted::Completed(
                "Relevé numérique terminé pour amp. Le résultat est consultable dans la fenêtre du relevé."
                    .into()
            )
        );
        assert_eq!(meter.measuring(), None);
        assert_eq!(meter.to_poll(), None);
        assert_eq!(
            meter.accept(snapshot(7, node, MeterState::Completed)),
            Accepted::Ignored
        );
        let text = with_locale("en", || meter.text(Platform::Windows));
        assert!(text.starts_with("Measurement window completed."), "{text}");
        assert!(
            text.ends_with(&with_locale("en", || window_help(Platform::Windows))),
            "{text}"
        );
    }

    #[test]
    fn a_report_of_another_request_or_chain_is_stale_and_cancels_this_one() {
        let node = NodeId::new();
        for mismatch in [
            Snapshot {
                request_id: 8,
                ..snapshot(7, node, MeterState::Measuring)
            },
            Snapshot {
                structure_revision: 5,
                ..snapshot(7, node, MeterState::Measuring)
            },
            Snapshot {
                model_sha256: Some("cd".repeat(32)),
                ..snapshot(7, node, MeterState::Measuring)
            },
            snapshot(7, NodeId::new(), MeterState::Measuring),
        ] {
            let mut meter = Meter::new(Notice::Ready);
            meter.begin(7, context(node));
            assert_eq!(meter.accept(mismatch), Accepted::Stale(Some(7)));
            assert_eq!(meter.measuring(), None);
            let text = with_locale("en", || meter.text(Platform::Windows));
            assert!(
                text.starts_with("Engine data do not yet match the current request."),
                "{text}"
            );
        }
    }

    #[test]
    fn a_retired_request_keeps_only_its_final_result_marked_historical() {
        let node = NodeId::new();
        let mut meter = Meter::new(Notice::Ready);
        meter.begin(7, context(node));
        meter.accept(snapshot(7, node, MeterState::Measuring));
        assert_eq!(meter.retire(Change::Selection), Some(7));
        // Cancelled once only.
        assert_eq!(meter.retire(Change::Chain), None);
        assert_eq!(meter.measuring(), None);
        assert_eq!(meter.to_poll(), Some(7));
        let text = with_locale("en", || meter.text(Platform::Windows));
        assert!(
            text.starts_with(
                "Historical result. It does not describe the current context: the chain or its settings changed"
            ),
            "{text}"
        );
        assert!(!text.contains("Measurement in progress."), "{text}");
        // A late report still collecting is not taken; the final one is, with no announcement.
        assert_eq!(
            meter.accept(snapshot(7, node, MeterState::Measuring)),
            Accepted::Ignored
        );
        assert_eq!(
            meter.accept(snapshot(7, node, MeterState::Completed)),
            Accepted::Updated
        );
        let text = with_locale("en", || meter.text(Platform::Windows));
        assert!(text.contains("Measurement window completed."), "{text}");
        assert_eq!(meter.to_poll(), None);
    }

    #[test]
    fn a_request_the_audio_stop_retires_says_the_audio_changed() {
        let node = NodeId::new();
        let mut meter = Meter::new(Notice::Ready);
        meter.begin(7, context(node));
        meter.accept(snapshot(7, node, MeterState::Measuring));
        assert_eq!(meter.retire(Change::Audio), Some(7));
        let text = with_locale("en", || meter.text(Platform::Windows));
        assert!(
            text.starts_with(
                "Historical result. It does not describe the current context: audio state or configuration changed"
            ),
            "{text}"
        );
    }

    #[test]
    fn cancelling_says_so_and_leaves_the_request_readable() {
        let node = NodeId::new();
        let mut meter = Meter::new(Notice::Ready);
        assert_eq!(meter.cancel(), None);
        meter.begin(7, context(node));
        assert_eq!(meter.cancel(), Some(7));
        assert_eq!(meter.cancel(), None);
        let mut cancelled = snapshot(7, node, MeterState::Cancelled);
        cancelled.reason = MeterReason::UserCancelled;
        assert_eq!(meter.accept(cancelled), Accepted::Updated);
        let text = with_locale("en", || meter.text(Platform::Windows));
        assert!(
            text.starts_with("Measurement cancelled; the full window is not valid."),
            "{text}"
        );
        assert!(!text.contains("Historical"), "{text}");
    }

    #[test]
    fn a_report_that_cannot_be_read_says_why_and_is_not_read_again() {
        let node = NodeId::new();
        let mut meter = Meter::new(Notice::Ready);
        meter.begin(7, context(node));
        assert_eq!(meter.fail("Paramètres occupés.".into()), Some(7));
        assert_eq!(meter.to_poll(), None);
        assert_eq!(meter.measuring(), None);
        let text = with_locale("fr", || meter.text(Platform::Windows));
        assert!(
            text.starts_with("Le relevé n’a pas pu être obtenu : Paramètres occupés."),
            "{text}"
        );
    }

    /// A device at 48 kHz: the chain's own rate, no resampling boundary.
    fn status_at_48_khz() -> AudioStatus {
        AudioStatus {
            sounding: true,
            device_rate: 48_000.0,
            chain_rate: 48_000.0,
            boundary_active: false,
            boundary_latency: 0,
            // At the chain's rate, the engine's whole delay is its block adapter's: one block.
            total_latency: 64,
            effective_frames: 128,
            block_frames: 64,
            input_latency: 64,
            output_latency: 96,
            input_peak: 0.5,
            output_peak: 0.0,
            cpu_last: 0.123,
            cpu_max: 0.5,
            overloads: 2,
            faults: 0,
            rt_allocations: 0,
            applied_revision: 3,
        }
    }

    #[test]
    fn the_audio_status_names_the_driver_and_sums_what_is_reported_into_one_latency() {
        let text = with_locale("fr", || {
            audio_status_text(
                Some(&status_at_48_khz()),
                Some(&flexasio()),
                None,
                Platform::Windows,
            )
        });
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines,
            [
                "État : en marche.",
                "Pilote : ASIO, FlexASIO.",
                "Fréquence du périphérique : 48000 Hz. Fréquence de la chaîne : 48000 Hz.",
                "Frontière de rééchantillonnage : inactive. Retard ajouté : 0 échantillons, 0 ms.",
                "Période effective : 128 échantillons. Bloc de calcul : 64 échantillons.",
                // 64 + 96 + 64 = 224 samples at 48000 Hz.
                "Latence totale rapportée : 4,67 ms, soit 224 échantillons : entrée du pilote 64, sortie du pilote 96, moteur 64. Ce n’est pas un aller-retour mesuré.",
                "Crête entrée : -6,0 dBFS ; sortie : Silence numérique.",
                "Charge dernier callback : 12,3 % ; maximum : 50,0 %. Dépassements : 2.",
                "Défauts : 0. Allocations ou libérations observées en rendu : 0.",
                "Révision audio appliquée : 3.",
                "",
                "Aucun modèle associé au bloc sélectionné.",
            ]
        );
        let text = with_locale("en", || {
            audio_status_text(
                Some(&status_at_48_khz()),
                Some(&flexasio()),
                None,
                Platform::Windows,
            )
        });
        assert_eq!(
            text.lines().nth(5),
            Some(
                "Total reported latency: 4.67 ms, that is 224 samples: driver input 64, driver output 96, engine 64. This is not a measured round trip."
            )
        );
    }

    #[test]
    fn the_help_of_the_audio_status_says_the_driver_and_the_total_reported_latency() {
        let help = with_locale("fr", || {
            crate::text::command_help(
                crate::commands::CommandId::AudioStatus,
                crate::platform::Platform::Windows,
            )
        });
        assert_eq!(
            help,
            "Consulter le pilote, la fréquence et la période effectives, la latence totale rapportée, les niveaux, la charge et les erreurs, ainsi que le modèle sélectionné. Aucune lecture continue des mesures."
        );
        let mac = with_locale("fr", || {
            crate::text::command_help(
                crate::commands::CommandId::AudioStatus,
                crate::platform::Platform::Mac,
            )
        });
        assert_eq!(
            mac,
            "Consulter les périphériques audio, la fréquence et la période effectives, la latence totale rapportée, les niveaux, la charge et les erreurs, ainsi que le modèle sélectionné. Aucune lecture continue des mesures."
        );
    }

    #[test]
    fn no_driver_configured_names_none_and_a_driver_is_named_before_the_engine_is_loaded() {
        let text = with_locale("fr", || {
            audio_status_text(Some(&status_at_48_khz()), None, None, Platform::Windows)
        });
        assert!(!text.contains("Pilote"), "{text}");
        assert_eq!(
            text.lines().nth(1),
            Some("Fréquence du périphérique : 48000 Hz. Fréquence de la chaîne : 48000 Hz.")
        );
        // Before any device opened, the driver F5 opens.
        let text = with_locale("fr", || {
            audio_status_text(None, Some(&flexasio()), None, Platform::Windows)
        });
        assert_eq!(
            text,
            "État : coupé ou arrêté.\nPilote : ASIO, FlexASIO.\n\nAucun modèle associé au bloc sélectionné."
        );
        let text = with_locale("fr", || {
            audio_status_text(None, None, None, Platform::Windows)
        });
        assert_eq!(
            text,
            "Audio non configuré.\n\nAucun modèle associé au bloc sélectionné."
        );
    }

    #[test]
    fn at_44_1_khz_the_total_is_the_engines_delay_in_device_samples_never_the_adapters_in_chain_samples()
     {
        // The block adapter's 64 samples are the chain's, at 48 kHz; the engine counts its whole
        // delay, boundary and adapter, in device samples: 88 at 44.1 kHz.
        let status = AudioStatus {
            device_rate: 44_100.0,
            boundary_active: true,
            boundary_latency: 29,
            total_latency: 88,
            ..status_at_48_khz()
        };
        let text = with_locale("fr", || {
            audio_status_text(Some(&status), Some(&flexasio()), None, Platform::Windows)
        });
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines[2..6],
            [
                "Fréquence du périphérique : 44100 Hz. Fréquence de la chaîne : 48000 Hz.",
                "Frontière de rééchantillonnage : active. Retard ajouté : 29 échantillons, 0,66 ms.",
                "Période effective : 128 échantillons. Bloc de calcul : 64 échantillons.",
                // 64 + 96 + 88 = 248 samples at 44100 Hz.
                "Latence totale rapportée : 5,62 ms, soit 248 échantillons : entrée du pilote 64, sortie du pilote 96, moteur 88. Ce n’est pas un aller-retour mesuré.",
            ]
        );
        let text = with_locale("en", || {
            audio_status_text(Some(&status), Some(&flexasio()), None, Platform::Windows)
        });
        assert_eq!(
            text.lines().nth(3),
            Some("Resampling boundary: active. Added delay: 29 samples, 0.66 ms.")
        );
    }

    #[test]
    fn an_instance_at_44_1_khz_says_its_host_its_rates_its_boundary_its_delay_and_its_load() {
        let status = AudioStatus {
            device_rate: 44_100.0,
            boundary_active: true,
            boundary_latency: 29,
            total_latency: 189,
            ..status_at_48_khz()
        };
        let names = InstanceNames {
            host: Some("REAPER".into()),
            track: Some("Guitare solo".into()),
        };
        let text = with_locale("fr", || instance_status_text(Some(&status), &names, None));
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines,
            [
                "Hôte : REAPER.",
                "Piste : Guitare solo.",
                "Fréquence de l’hôte : 44100 Hz. Fréquence de la chaîne : 48000 Hz.",
                "Frontière de rééchantillonnage : active. Retard ajouté : 29 échantillons, 0,66 ms.",
                "Retard annoncé à l’hôte : 189 échantillons, 4,29 ms.",
                "Crête entrée : -6,0 dBFS ; sortie : Silence numérique.",
                "Charge dernier callback : 12,3 % ; maximum : 50,0 %. Dépassements : 2.",
                "Défauts : 0. Allocations ou libérations observées en rendu : 0.",
                "Révision audio appliquée : 3.",
                "",
                "Aucun modèle associé au bloc sélectionné.",
            ]
        );
    }

    #[test]
    fn an_instance_whose_host_names_nothing_says_only_what_it_reports() {
        let status = AudioStatus {
            total_latency: 160,
            ..status_at_48_khz()
        };
        let text = with_locale("en", || {
            instance_status_text(Some(&status), &InstanceNames::default(), None)
        });
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines[..3],
            [
                "Host sample rate: 48000 Hz. Chain sample rate: 48000 Hz.",
                "Resampling boundary: inactive. Added delay: 0 samples, 0 ms.",
                "Delay announced to the host: 160 samples, 3.33 ms.",
            ]
        );
        let text = with_locale("en", || {
            instance_status_text(None, &InstanceNames::default(), None)
        });
        assert_eq!(
            text,
            "Audio not configured.\n\nNo model assigned to the selected block."
        );
    }

    #[test]
    fn the_audio_status_before_any_engine_and_with_a_model() {
        let model = ModelAsset {
            path: "C:\\Modèles\\plexi.nam".into(),
            sha256: "ab".repeat(32),
            assumed_sample_rate: Some(44_100),
            submodel: None,
        };
        let text = with_locale("en", || {
            audio_status_text(None, None, Some(&model), Platform::Windows)
        });
        assert_eq!(
            text,
            format!(
                "Audio not configured.\n\nSelected model: C:\\Modèles\\plexi.nam\nSHA-256: {}\nAssumed sample rate: 44100 Hz.",
                "ab".repeat(32)
            )
        );
        let declared = ModelAsset {
            assumed_sample_rate: None,
            ..model
        };
        let text = with_locale("en", || {
            audio_status_text(None, None, Some(&declared), Platform::Windows)
        });
        assert!(
            text.ends_with("\nSample rate declared by the file."),
            "{text}"
        );
    }
}
