//! The engine contract: everything the application asks of an engine, whichever branch plays it.
//!
//! The local branch is [`super::Engine`], the DLL in this process. The local audio driver (listing
//! devices, opening, letting the sound in, cutting, stopping) is not part of the contract: only the
//! local engine has a driver of its own to hold.
//!
//! Every call may block, except [`Contract::features`], [`Contract::poll`] and [`Contract::rate`];
//! a branch says which of its calls the UI thread may make.

use namplivi_core::chain::Chain;
use namplivi_core::meter::Snapshot;

use super::{Failure, ParameterTelemetry, RateInfo, Telemetry};

pub trait Contract: Send + Sync {
    /// The `NAMPLIVI_FEATURE_*` bits: what this engine can play.
    fn features(&self) -> u32;

    /// Publishes `chain`, loading its models, and returns once the audio plays it. A failure to
    /// load is [`Failure::Error`], in the engine's words; [`Failure::Cancelled`] when a newer
    /// request made it stale.
    fn publish(&self, chain: &Chain) -> Result<(), Failure>;

    /// Sends the parameter values of `chain` to the plan that plays, without loading or
    /// rebuilding anything. `Ok(false)` when there is no such plan, or a newer one is being
    /// published: that one carries the values.
    fn update_parameters(&self, chain: &Chain) -> Result<bool, String>;

    /// The engine's counters; `None` while they cannot be read.
    fn poll(&self) -> Option<Telemetry>;

    /// The device's rate, the chain's and the resampling boundary between them, as they stand
    /// since the device opened; `None` before it opened.
    fn rate(&self) -> Option<RateInfo>;

    /// The parameter telemetry of the plan last published; `None` on an error.
    fn parameter_poll(&self) -> Option<ParameterTelemetry>;

    /// Asks for two seconds of measurement of the block `node`, for the plan published at
    /// `revision` with the parameters of `sequence`; the request's id. [`Failure::Cancelled`]: the
    /// engine plays another publication by now.
    fn meter_start(&self, node: &str, revision: u64, sequence: u64) -> Result<u64, Failure>;

    /// Cancels the measurement `id`: no effect once its result is final.
    fn meter_cancel(&self, id: u64) -> Result<(), Failure>;

    /// The latest measurement's report.
    fn meter_poll(&self) -> Result<Snapshot, String>;
}
