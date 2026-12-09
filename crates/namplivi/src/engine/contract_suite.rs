//! The engine contract's test suite, written once and played against every branch.
//!
//! A branch plays it by implementing [`Bench`] and invoking [`contract_suite!`] with an expression
//! that gives its bench, or `None` when the branch cannot run on this machine (the reason
//! printed): each case then skips.

use std::path::{Path, PathBuf};

use namplivi_core::chain::{Chain, Node, Processor};
use namplivi_core::meter::{Availability, MeterState, SourceKind, Tap};
use namplivi_core::model::ModelAsset;
use namplivi_core::parameters;
use namplivi_core::text::{native, with_locale};

use super::Failure;
use super::contract::Contract;

/// The rate every bench plays at.
pub const RATE: f64 = 48_000.0;
/// The buffer size every bench renders by.
pub const BLOCK: u32 = 128;

/// A branch of the contract, driven by a test: its contract, and what stands in for the audio.
pub trait Bench {
    fn contract(&self) -> &dyn Contract;

    /// Lets the published plan be heard, where the branch holds the sound back after a
    /// publication; nothing to do where it does not.
    fn let_in(&self);

    /// Runs `input` through the plan that plays, at [`RATE`], by buffers of [`BLOCK`] frames.
    fn render(&self, input: &[f32]) -> Vec<f32>;

    /// The source the branch's measurements say they read.
    fn meter_source(&self) -> SourceKind;

    /// The version the branch speaks: the engine's ABI, the channel's protocol.
    fn version(&self) -> u32;

    /// Links anew to the same engine, the other side speaking `version`: `Err` is what the
    /// application says of the refusal. The plan that plays goes on playing.
    fn link_speaking(&self, version: u32) -> Result<(), String>;

    /// The language of the branch's own reasons: English where the application translates them,
    /// the instance's language where the plugin's embedded engine words them itself.
    fn language(&self) -> &'static str {
        "en"
    }
}

/// One `#[test]` per case of the suite, each on the bench `$bench` gives.
macro_rules! contract_suite {
    ($bench:expr) => {
        $crate::engine::contract_suite::contract_suite!(@cases $bench;
            a_published_plan_plays_and_its_telemetry_is_read,
            a_parameter_change_reaches_the_playing_plan_in_place,
            parameters_wait_for_a_published_plan,
            a_loading_error_is_reported_in_the_engines_words,
            a_measurement_of_the_playing_block_reads_the_signal,
            a_measurement_of_a_stale_publication_is_refused_as_stale,
            another_version_is_refused_and_the_sound_goes_on,
        );
    };
    (@cases $bench:expr; $($case:ident,)*) => {
        $(
            #[test]
            fn $case() {
                if let Some(bench) = $bench {
                    $crate::engine::contract_suite::$case(&bench);
                }
            }
        )*
    };
}
pub(crate) use contract_suite;

pub fn sine(frames: usize) -> Vec<f32> {
    (0..frames)
        .map(|i| 0.2 * (i as f32 * 0.023).sin())
        .collect()
}

pub fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/models")
        .join(name)
}

/// A block playing the model at `path`, as the browser would set it.
pub fn block(path: &Path, assumed: Option<u32>) -> Node {
    let info = crate::nam_file::inspect(path).unwrap();
    let mut block = Node::block("amp");
    block.model = Some(ModelAsset {
        path: info.path,
        sha256: info.sha256,
        assumed_sample_rate: assumed,
        submodel: None,
    });
    block
}

pub fn rms(samples: &[f32]) -> f64 {
    (samples.iter().map(|s| f64::from(*s).powi(2)).sum::<f64>() / samples.len() as f64).sqrt()
}

/// The level of `amplitude`, in dBFS, from its definition.
pub fn db(amplitude: f64) -> f64 {
    20.0 * amplitude.log10()
}

fn gain(decibels: f64) -> Node {
    let mut node = Node::block_of(Processor::Gain, "gain");
    let descriptor = parameters::find(&node, "gain.db").unwrap();
    node.parameters.set(descriptor, decibels);
    node
}

/// Publishes `chain`, lets it in and renders a sine through it; the second half of the render is
/// past the ramp and the latency.
fn render(bench: &dyn Bench, chain: &Chain) -> Result<Vec<f32>, Failure> {
    bench.contract().publish(chain)?;
    bench.let_in();
    Ok(bench.render(&sine(8192)))
}

pub fn a_published_plan_plays_and_its_telemetry_is_read(bench: &dyn Bench) {
    let plain = render(bench, &Chain::empty()).unwrap();
    let quieter = render(bench, &Chain::new(vec![gain(-6.0)]).unwrap()).unwrap();
    let ratio = rms(&quieter[4096..]) / rms(&plain[4096..]);
    let expected = 10f64.powf(-6.0 / 20.0);
    assert!((ratio - expected).abs() < 0.01 * expected, "ratio {ratio}");
    let telemetry = bench.contract().poll().unwrap();
    assert_eq!(telemetry.sample_rate, RATE);
    assert_ne!(telemetry.rendered_blocks, 0);
    assert_eq!(telemetry.fault_count(), 0);
}

pub fn a_parameter_change_reaches_the_playing_plan_in_place(bench: &dyn Bench) {
    let contract = bench.contract();
    let mut amp = block(&fixture("fir.nam"), None);
    let before = render(bench, &Chain::new(vec![amp.clone()]).unwrap()).unwrap();
    let counters = contract.parameter_poll().unwrap();
    let gain = parameters::find(&amp, parameters::OUTPUT_GAIN).unwrap();
    amp.parameters.set(gain, 6.0);
    let louder = Chain::new(vec![amp]).unwrap();
    assert_eq!(contract.update_parameters(&louder), Ok(true));
    let input = sine(8192);
    // The engine smooths the change: the second buffer is past it.
    bench.render(&input);
    let after = bench.render(&input);
    let ratio = rms(&after[4096..]) / rms(&before[4096..]);
    let expected = 10f64.powf(6.0 / 20.0);
    assert!((ratio - expected).abs() < 0.01 * expected, "ratio {ratio}");
    let now = contract.parameter_poll().unwrap();
    assert_eq!(
        (now.model_loads, now.plan_builds),
        (counters.model_loads, counters.plan_builds),
        "nothing was rebuilt"
    );
    assert_eq!(now.published_sequence, counters.published_sequence + 1);
}

pub fn parameters_wait_for_a_published_plan(bench: &dyn Bench) {
    let chain = Chain::new(vec![Node::block("dummy")]).unwrap();
    assert_eq!(bench.contract().update_parameters(&chain), Ok(false));
}

pub fn a_loading_error_is_reported_in_the_engines_words(bench: &dyn Bench) {
    // A model the engine refuses to play live: it allocates while it processes.
    let amp = block(&fixture("allocating-convnet.nam"), None);
    let Err(Failure::Error(error)) = bench.contract().publish(&Chain::new(vec![amp]).unwrap())
    else {
        panic!("a model refused for live play")
    };
    let reason = with_locale(bench.language(), || {
        native(
            "Allocations or releases observed in process: model refused for live use.",
            &[],
        )
    });
    assert!(error.contains(&reason), "{error}");
}

pub fn a_measurement_of_the_playing_block_reads_the_signal(bench: &dyn Bench) {
    let contract = bench.contract();
    let amp = block(&fixture("half-scale.nam"), None);
    render(bench, &Chain::new(vec![amp.clone()]).unwrap()).unwrap();
    let published = contract.parameter_poll().unwrap();
    assert_ne!(published.published_sequence, 0);
    assert_eq!(published.applied_sequence, published.published_sequence);
    let id = contract
        .meter_start(
            &amp.id.to_string(),
            published.structure_revision,
            published.published_sequence,
        )
        .unwrap();
    let waiting = contract.meter_poll().unwrap();
    assert_eq!(waiting.request_id, id);
    assert!(!waiting.state.terminal(), "{waiting:?}");
    // Two seconds and a little more, so that the window closes.
    let signal = sine(13 * 8192);
    for part in signal.chunks(8192) {
        bench.render(part);
    }
    let report = contract.meter_poll().unwrap();
    assert_eq!(report.state, MeterState::Completed, "{report:?}");
    assert_eq!(report.source, bench.meter_source());
    assert_eq!(report.node_id, Some(amp.id.to_string()));
    assert_eq!(
        report.model_sha256,
        amp.model.as_ref().map(|m| m.sha256.clone())
    );
    assert_eq!(report.sample_rate, Some(RATE));
    assert_eq!(report.target_frames, 96_000);
    assert_eq!(report.frames_observed, 96_000);
    let tap = |which: Tap| {
        let found = report.taps.iter().find(|t| t.tap == which).unwrap();
        assert_eq!(found.availability, Availability::Available, "{found:?}");
        assert_eq!(found.channels.len(), 1, "{found:?}");
        found.channels[0].clone()
    };
    let input = tap(Tap::EngineInput);
    assert_eq!(input.count, 96_000);
    assert_eq!(input.non_finite_count, 0);
    assert_eq!(input.full_scale_count, 0);
    let peak = input.peak.unwrap();
    let rms = input.rms.unwrap();
    assert!((db(peak) - db(0.2)).abs() < 0.01, "peak {peak}");
    assert!((db(rms) - db(0.2 / 2f64.sqrt())).abs() < 0.05, "rms {rms}");
    // The model's one weight is 0.5: its output is the input, 6.02 dB lower.
    let output = tap(Tap::BlockOutput);
    assert_eq!(output.count, 96_000);
    assert!(
        (db(output.peak.unwrap()) - db(peak * 0.5)).abs() < 0.05,
        "{output:?}"
    );
    assert!(
        (db(output.rms.unwrap()) - db(rms * 0.5)).abs() < 0.05,
        "{output:?}"
    );
    // The result is final: a cancel coming late leaves it as it is.
    let _ = contract.meter_cancel(id);
    assert_eq!(contract.meter_poll().unwrap(), report);
}

pub fn a_measurement_of_a_stale_publication_is_refused_as_stale(bench: &dyn Bench) {
    let contract = bench.contract();
    let amp = block(&fixture("half-scale.nam"), None);
    contract
        .publish(&Chain::new(vec![amp.clone()]).unwrap())
        .unwrap();
    let published = contract.parameter_poll().unwrap();
    assert!(matches!(
        contract.meter_start(
            &amp.id.to_string(),
            published.structure_revision + 1,
            published.published_sequence,
        ),
        Err(Failure::Cancelled)
    ));
}

pub fn another_version_is_refused_and_the_sound_goes_on(bench: &dyn Bench) {
    let before = render(bench, &Chain::new(vec![gain(-6.0)]).unwrap()).unwrap();
    let other = bench.version() + 1;
    let refusal = bench.link_speaking(other).unwrap_err();
    assert!(refusal.contains(&other.to_string()), "{refusal}");
    let after = bench.render(&sine(8192));
    let ratio = rms(&after[4096..]) / rms(&before[4096..]);
    assert!((ratio - 1.0).abs() < 0.01, "ratio {ratio}");
}
