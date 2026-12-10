//! The binding to the engine: `NampliviEngine.dll`, called through `engine/api.h`.
//!
//! [`Engine`] is one engine handle, the local branch of the engine [`Contract`], with the local
//! audio driver on top. Its control calls (opening, publishing a plan, stopping,
//! listing devices) may block, so the application never makes them on the UI thread: a
//! [`Worker`] thread makes them all, one at a time, in the order they were asked. That thread is a
//! single-threaded apartment of COM, the one where ASIO drivers are created, opened, read and
//! closed. Muting, fading, cancelling and
//! [`Engine::poll`] stay concurrent, as the ABI allows, and the UI thread may call them.
//! [`Engine::parameter_poll`] and the meter's start and poll take the engine's control lock:
//! the UI thread makes them only while the sound is open.
//! The audio thread lives inside the engine and never calls Rust.
//!
//! The shape of the JSON sent to the engine is fixed by the engine's tests and fixtures.

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use namplivi_core::audio::{AudioConfiguration, stop_ramp};
use namplivi_core::chain::Chain;
use namplivi_core::meter::{
    Availability, Channel, MeterReason, MeterState, Snapshot, SourceKind, Tap, TapResult,
};
pub use namplivi_core::plan::{PlanSnapshot, parameters_json, plan_json, snapshot};
use serde_json::Value;

use crate::engine_dll::{DLL, DLL_VARIABLE};
use crate::platform::{self, Library};

pub mod contract;
#[cfg(test)]
pub mod contract_suite;
pub mod remote;

pub use contract::Contract;

/// The ABI of `api.h` this binding speaks.
pub const ABI: u32 = 1;
const NAMPLIVI_OK: i32 = 0;
const NAMPLIVI_BUFFER: i32 = 2;
const NAMPLIVI_CANCELLED: i32 = 3;
/// `NAMPLIVI_FEATURE_ASIO`: the engine opens ASIO drivers.
#[cfg(test)]
const FEATURE_ASIO: u32 = 512;
/// `NAMPLIVI_FEATURE_COREAUDIO`: the engine opens Core Audio devices.
#[cfg(test)]
const FEATURE_COREAUDIO: u32 = 8192;

/// `NampliviTelemetry`, field for field.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Telemetry {
    pub size: u32,
    pub abi: u32,
    pub callbacks: u64,
    pub rendered_blocks: u64,
    pub applied_revision: u64,
    pub faults: u64,
    pub overloads: u64,
    pub rt_allocations: u64,
    pub sample_rate: f64,
    pub cpu_last: f64,
    pub cpu_max: f64,
    pub input_peak: f64,
    pub output_peak: f64,
    pub effective_frames: u32,
    pub block_frames: u32,
    pub input_latency: u32,
    pub output_latency: u32,
    pub adapter_latency: u32,
    pub running: u32,
    pub muted: u32,
    pub reserved: u32,
}

impl Telemetry {
    /// What the transport counts as faults: the engine's faults and the audio thread's
    /// allocations, which the engine mutes for alike.
    pub fn fault_count(&self) -> u64 {
        self.faults + self.rt_allocations
    }
}

/// `NampliviRateInfo`, field for field: the device's rate, the chain's, and the resampling boundary
/// between them. Latencies are measured by the engine, in device samples.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RateInfo {
    pub size: u32,
    pub abi: u32,
    pub device_rate: f64,
    pub chain_rate: f64,
    pub boundary_active: u32,
    pub boundary_latency: u32,
    pub total_latency: u32,
    pub reserved: u32,
}

/// `NampliviParameterTelemetry`, field for field: the parameters published for a structure revision.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct ParameterTelemetry {
    pub size: u32,
    pub abi: u32,
    pub structure_revision: u64,
    pub published_sequence: u64,
    pub applied_sequence: u64,
    pub model_loads: u64,
    pub plan_builds: u64,
}

/// What the dialog offers: the ASIO drivers installed, and the WASAPI render endpoints the sound
/// may go to instead of the driver's outputs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Devices {
    pub drivers: Vec<AsioDriver>,
    /// The active render endpoints' friendly names; empty when Windows could not list them.
    pub wasapi_outputs: Vec<String>,
}

/// One installed ASIO driver, or on macOS one Core Audio device.
pub use namplivi_core::audio::devices::Device as AsioDriver;

/// What the open device did by itself, as `namplivi_device_state` reports it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeviceState {
    /// Buffers the device gave wrong, apart from the engine's own faults.
    pub faults: u64,
    /// Times the device started again by itself and the engine went on.
    pub restarts: u64,
    /// Those of them that changed the chain's block and dropped the plan.
    pub replans: u64,
    /// The device stopped or failed and plays no more until opened again.
    pub lost: bool,
    /// The last loss, in the driver's words, or the engine's, translated.
    pub reason: String,
    /// The Windows output device the sound goes to, when it is not the driver's outputs.
    pub output: Option<OutputState>,
}

/// The Windows output device's buffer and counts, as `namplivi_device_state` reports them under
/// "output", for the log of a long session.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OutputState {
    pub name: String,
    /// The device's own rate and the frames it takes at a time.
    pub rate: u32,
    pub frames: u32,
    /// The buffer's target and its smoothed fill, in the driver's frames.
    pub target_fill: u32,
    pub fill: u32,
    /// The ratio's correction for the drift between the two clocks.
    pub correction_ppm: i64,
    pub underruns: u64,
    pub overruns: u64,
    pub pulls: u64,
    /// The times the device dropped its queue for a mute.
    pub flushes: u64,
    pub timeouts: u64,
}

/// The object under "output" of `namplivi_device_state`.
fn parse_output_state(value: &Value) -> Result<OutputState, String> {
    let bad = |key: &str| format!("device state: bad output {key}");
    let number = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_f64)
            .ok_or_else(|| bad(key))
    };
    let count = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_u64)
            .ok_or_else(|| bad(key))
    };
    Ok(OutputState {
        name: value
            .get("name")
            .and_then(Value::as_str)
            .ok_or_else(|| bad("name"))?
            .to_string(),
        rate: number("rate")?.round() as u32,
        frames: count("frames")? as u32,
        target_fill: count("targetFill")? as u32,
        fill: number("fill")?.round() as u32,
        correction_ppm: number("correctionPpm")?.round() as i64,
        underruns: count("underruns")?,
        overruns: count("overruns")?,
        pulls: count("pulls")?,
        flushes: count("flushes")?,
        timeouts: count("timeouts")?,
    })
}

/// `namplivi_error_reason`'s JSON: the English sentence and the values of its {0}, {1}….
fn parse_reason(text: &str) -> Result<(String, Vec<String>), String> {
    let value: Value = serde_json::from_str(text).map_err(|e| format!("error reason: {e}"))?;
    let sentence = value
        .get("text")
        .and_then(Value::as_str)
        .ok_or("error reason: bad text")?;
    let values = value
        .get("values")
        .and_then(Value::as_array)
        .ok_or("error reason: bad values")?
        .iter()
        .map(|v| {
            v.as_str()
                .map(str::to_string)
                .ok_or("error reason: bad value")
        })
        .collect::<Result<_, _>>()?;
    Ok((sentence.to_string(), values))
}

/// `namplivi_device_state`'s JSON.
pub fn parse_device_state(text: &str) -> Result<DeviceState, String> {
    let value: Value = serde_json::from_str(text).map_err(|e| format!("device state: {e}"))?;
    let bad = |key: &str| format!("device state: bad {key}");
    let count = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_u64)
            .ok_or_else(|| bad(key))
    };
    Ok(DeviceState {
        faults: count("faults")?,
        restarts: count("restarts")?,
        replans: count("replans")?,
        lost: value
            .get("lost")
            .and_then(Value::as_bool)
            .ok_or_else(|| bad("lost"))?,
        reason: namplivi_core::text::native(
            value
                .get("reason")
                .and_then(Value::as_str)
                .ok_or_else(|| bad("reason"))?,
            &[],
        ),
        output: value
            .get("output")
            .filter(|output| !output.is_null())
            .map(parse_output_state)
            .transpose()?,
    })
}

/// The engine's exports: each field, the symbol it is loaded from, and its C signature, as
/// api.h declares it.
macro_rules! api {
    ($($(#[$attribute:meta])* $field:ident = $symbol:literal: $signature:ty,)*) => {
        struct Api {
            $($(#[$attribute])* $field: $signature,)*
            _library: Library,
        }

        impl Api {
            fn load(path: &Path) -> Result<Api, String> {
                let library = Library::open(path)?;
                Ok(Api {
                    $($(#[$attribute])* $field: {
                        let address = library.symbol($symbol)?;
                        // SAFETY: the engine's export of that name has this C signature.
                        unsafe { std::mem::transmute::<*const c_void, $signature>(address) }
                    },)*
                    _library: library,
                })
            }
        }
    };
}

api! {
    abi_version = "namplivi_abi_version": unsafe extern "C" fn() -> u32,
    features = "namplivi_features": unsafe extern "C" fn() -> u32,
    create = "namplivi_create": unsafe extern "C" fn(*mut u64) -> i32,
    destroy = "namplivi_destroy": unsafe extern "C" fn(u64) -> i32,
    error = "namplivi_error": unsafe extern "C" fn(*mut u8, u32, *mut u32) -> i32,
    error_reason = "namplivi_error_reason": unsafe extern "C" fn(*mut u8, u32, *mut u32) -> i32,
    asio_drivers = "namplivi_asio_drivers": unsafe extern "C" fn(u64, *mut u8, u32, *mut u32) -> i32,
    device_state = "namplivi_device_state": unsafe extern "C" fn(u64, *mut u8, u32, *mut u32) -> i32,
    device_settle = "namplivi_device_settle": unsafe extern "C" fn(u64) -> i32,
    driver_panel = "namplivi_driver_panel": unsafe extern "C" fn(u64, *const u8, u32, *mut u32) -> i32,
    open = "namplivi_open": unsafe extern "C" fn(u64, *const u8, u32) -> i32,
    wasapi_outputs = "namplivi_wasapi_outputs": unsafe extern "C" fn(*mut u8, u32, *mut u32) -> i32,
    #[cfg(test)]
    offline = "namplivi_offline": unsafe extern "C" fn(u64, f64, u32) -> i32,
    stop = "namplivi_stop": unsafe extern "C" fn(u64) -> i32,
    collect = "namplivi_collect": unsafe extern "C" fn(u64) -> i32,
    cancel = "namplivi_cancel": unsafe extern "C" fn(u64, u64) -> i32,
    plan = "namplivi_plan": unsafe extern "C" fn(u64, *const u8, u32, u64) -> i32,
    parameters = "namplivi_parameters": unsafe extern "C" fn(u64, *const u8, u32, u64) -> i32,
    mute = "namplivi_mute": unsafe extern "C" fn(u64, u32) -> i32,
    suspend = "namplivi_suspend": unsafe extern "C" fn(u64, u32) -> i32,
    poll = "namplivi_poll": unsafe extern "C" fn(u64, *mut Telemetry, u32) -> i32,
    rate_info = "namplivi_rate_info": unsafe extern "C" fn(u64, *mut RateInfo, u32) -> i32,
    parameter_poll = "namplivi_parameter_poll": unsafe extern "C" fn(u64, *mut ParameterTelemetry, u32) -> i32,
    meter_start = "namplivi_nam_meter_start": unsafe extern "C" fn(u64, *const u8, u32, u64, u64, *mut u64) -> i32,
    meter_cancel = "namplivi_nam_meter_cancel": unsafe extern "C" fn(u64, u64) -> i32,
    meter_poll = "namplivi_nam_meter_poll": unsafe extern "C" fn(u64, *mut u8, u32, *mut u32) -> i32,
    #[cfg(test)]
    process = "namplivi_process": unsafe extern "C" fn(u64, *const f32, *mut f32, u32) -> i32,
    #[cfg(test)]
    process_stereo = "namplivi_process_stereo": unsafe extern "C" fn(u64, *const f32, *mut f32, *mut f32, u32) -> i32,
}

impl Api {
    /// The calling thread's last error, in the language of the interface.
    fn last_error(&self) -> String {
        let reason = read_text(|out, capacity, needed| {
            // SAFETY: `out` holds `capacity` bytes, or is null with a capacity of 0.
            unsafe { (self.error_reason)(out, capacity, needed) }
        });
        match reason.ok().and_then(|text| parse_reason(&text).ok()) {
            Some((sentence, values)) => namplivi_core::text::native(&sentence, &values),
            None => read_text(|out, capacity, needed| {
                // SAFETY: as above.
                unsafe { (self.error)(out, capacity, needed) }
            })
            .unwrap_or_else(|_| "unknown engine error".into()),
        }
    }

    fn check(&self, status: i32) -> Result<(), String> {
        if status == NAMPLIVI_OK {
            Ok(())
        } else {
            Err(self.last_error())
        }
    }
}

/// Reads a NUL-terminated text the engine writes into a buffer the caller sizes: a first call
/// asks for the size, a second fills the buffer, again if the text grew in between.
fn read_text(mut call: impl FnMut(*mut u8, u32, *mut u32) -> i32) -> Result<String, i32> {
    let mut needed = 0u32;
    let status = call(std::ptr::null_mut(), 0, &mut needed);
    if status != NAMPLIVI_OK && status != NAMPLIVI_BUFFER {
        return Err(status);
    }
    for _ in 0..4 {
        let mut buffer = vec![0u8; needed.max(1) as usize];
        let status = call(buffer.as_mut_ptr(), buffer.len() as u32, &mut needed);
        if status == NAMPLIVI_BUFFER {
            continue;
        }
        if status != NAMPLIVI_OK {
            return Err(status);
        }
        let length = buffer.iter().position(|&b| b == 0).unwrap_or(buffer.len());
        buffer.truncate(length);
        return Ok(String::from_utf8_lossy(&buffer).into_owned());
    }
    Err(NAMPLIVI_BUFFER)
}

/// Where the application looks for the engine: `NAMPLIVI_ENGINE_DLL` if set, otherwise next to
/// the executable, where `scripts\build_release.cmd`, `scripts\install_plugin_dev.cmd` and the
/// installer put it.
pub fn dll_path() -> Result<PathBuf, String> {
    if let Some(path) = std::env::var_os(DLL_VARIABLE).filter(|p| !p.is_empty()) {
        return Ok(PathBuf::from(path));
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = exe.parent().ok_or("the executable has no folder")?;
    Ok(dir.join(DLL))
}

pub struct Engine {
    api: Api,
    handle: u64,
    revision: AtomicU64,
    /// The revision of the plan last published in full: parameter values go to that plan, and
    /// only while no newer one is on its way.
    published: AtomicU64,
    /// The newest generation the emergency mute covers: no job of it or older lets the sound in.
    /// A lock, not an atomic, so that a start checking it cannot let the sound in between the
    /// mute's check and its cut.
    muted_through: Mutex<u64>,
    /// The rates read once the device or the bench opened. The engine changes them only on an
    /// open, and `namplivi_rate_info` takes its control lock, which a publication holds while models
    /// load: read on each Ctrl+I, it could stall the UI thread.
    rate: Mutex<Option<RateInfo>>,
}

impl Engine {
    /// Loads the DLL and creates a handle. JUCE starts its message thread on the calling thread,
    /// which must pump messages: the UI thread.
    pub fn load(path: &Path) -> Result<Arc<Engine>, String> {
        Engine::load_speaking(path, ABI)
    }

    /// Loads the DLL if its ABI is `expected`.
    fn load_speaking(path: &Path, expected: u32) -> Result<Arc<Engine>, String> {
        let api = Api::load(path)?;
        // SAFETY: no argument.
        let abi = unsafe { (api.abi_version)() };
        if abi != expected {
            return Err(format!(
                "{}: ABI {abi}, expected {expected}",
                path.display()
            ));
        }
        let mut handle = 0;
        // SAFETY: `handle` is written on success.
        api.check(unsafe { (api.create)(&mut handle) })?;
        Ok(Arc::new(Engine {
            api,
            handle,
            revision: AtomicU64::new(0),
            published: AtomicU64::new(0),
            muted_through: Mutex::new(0),
            rate: Mutex::new(None),
        }))
    }

    /// The ASIO drivers installed, each loaded to be read. On the [`Worker`]'s thread only: the
    /// drivers are loaded where they are opened.
    pub fn devices(&self) -> Result<Devices, String> {
        let text = read_text(|out, capacity, needed| {
            // SAFETY: as for `read_text`.
            unsafe { (self.api.asio_drivers)(self.handle, out, capacity, needed) }
        })
        .map_err(|_| self.api.last_error())?;
        // A failure to list the endpoints leaves the driver's outputs as the only choice.
        let wasapi_outputs = read_text(|out, capacity, needed| {
            // SAFETY: as for `read_text`.
            unsafe { (self.api.wasapi_outputs)(out, capacity, needed) }
        })
        .ok()
        .and_then(|text| parse_wasapi_outputs(&text).ok())
        .unwrap_or_default();
        Ok(Devices {
            drivers: parse_asio_drivers(&text)?,
            wasapi_outputs,
        })
    }

    /// What the open device did by itself. Concurrent-safe.
    pub fn device_state(&self) -> Result<DeviceState, String> {
        let text = read_text(|out, capacity, needed| {
            // SAFETY: as for `read_text`.
            unsafe { (self.api.device_state)(self.handle, out, capacity, needed) }
        })
        .map_err(|_| self.api.last_error())?;
        parse_device_state(&text)
    }

    /// Once an ASIO driver asked for a reset, or JUCE reopened it by itself, reopens it with the
    /// settings the driver has now; nothing otherwise. On the [`Worker`]'s thread, between JUCE's
    /// messages.
    pub fn settle(&self) -> Result<(), String> {
        // SAFETY: plain value.
        self.api
            .check(unsafe { (self.api.device_settle)(self.handle) })
    }

    /// Shows the panel of the ASIO driver `name`, in its own modal loop, on the [`Worker`]'s
    /// thread only. `Ok(true)`: it was the driver that plays, and it was reopened with the
    /// settings it now has.
    pub fn driver_panel(&self, name: &str) -> Result<bool, String> {
        let mut reopened = 0u32;
        // SAFETY: a buffer of that length; `reopened` is written on success.
        self.api.check(unsafe {
            (self.api.driver_panel)(self.handle, name.as_ptr(), name.len() as u32, &mut reopened)
        })?;
        Ok(reopened != 0)
    }

    /// Opens the device. The output stays muted until a plan is published and let in.
    pub fn open(&self, configuration: &AudioConfiguration) -> Result<(), String> {
        configuration.validate()?;
        self.cancel();
        self.cut()?;
        let json = configuration_json(configuration);
        self.forget_rate();
        // SAFETY: a buffer of that length.
        self.api
            .check(unsafe { (self.api.open)(self.handle, json.as_ptr(), json.len() as u32) })?;
        self.read_rate()
    }

    fn forget_rate(&self) {
        *self.rate.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    /// Reads the rates the engine just configured. Takes the control lock: on the thread that
    /// opened, never while the worker publishes.
    fn read_rate(&self) -> Result<(), String> {
        let mut info = RateInfo::default();
        // SAFETY: `info` is the `NampliviRateInfo` layout, of the size passed.
        self.api.check(unsafe {
            (self.api.rate_info)(self.handle, &mut info, size_of::<RateInfo>() as u32)
        })?;
        *self.rate.lock().unwrap_or_else(PoisonError::into_inner) = Some(info);
        Ok(())
    }

    #[cfg(test)]
    /// Replaces the device by the offline bench: `namplivi_process` drives time, nothing is heard.
    pub fn offline(&self, sample_rate: f64, block: u32) -> Result<(), String> {
        self.cancel();
        self.cut()?;
        self.forget_rate();
        // SAFETY: plain values.
        self.api
            .check(unsafe { (self.api.offline)(self.handle, sample_rate, block) })?;
        self.read_rate()
    }

    fn collect(&self) -> Result<(), String> {
        // SAFETY: plain value.
        self.api.check(unsafe { (self.api.collect)(self.handle) })
    }

    /// Makes any plan still being prepared stale; returns the new revision.
    fn cancel(&self) -> u64 {
        let revision = self.revision.fetch_add(1, Ordering::AcqRel) + 1;
        // SAFETY: plain values. A failure here would only mean a stale handle, which
        // the next control call reports.
        unsafe { (self.api.cancel)(self.handle, revision) };
        revision
    }

    /// Lets the sound in, by the engine's 5 ms ramp.
    pub fn let_in(&self) -> Result<(), String> {
        // SAFETY: plain values.
        self.api.check(unsafe { (self.api.mute)(self.handle, 0) })
    }

    /// Fades the sound out by the engine's 5 ms ramp; the device keeps running.
    pub fn fade_out(&self) -> Result<(), String> {
        // SAFETY: plain values.
        self.api
            .check(unsafe { (self.api.suspend)(self.handle, 1) })
    }

    /// The emergency mute: cuts the output at once, with no fade, and keeps every job of
    /// `generation` or older, a start still in flight on the worker included, from letting the
    /// sound back in. Concurrent-safe: the UI thread calls it.
    pub fn emergency_cut(&self, generation: u64) -> Result<(), String> {
        let mut muted_through = self
            .muted_through
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *muted_through = (*muted_through).max(generation);
        self.cut()
    }

    /// Lets the sound in for a job of `generation`, unless the emergency mute covers it since.
    /// `Ok(false)`: the output stays cut.
    pub fn let_in_for(&self, generation: u64) -> Result<bool, String> {
        let muted_through = self
            .muted_through
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if generation <= *muted_through {
            return Ok(false);
        }
        self.let_in().map(|()| true)
    }

    /// Cuts the output at once, with no fade.
    pub fn cut(&self) -> Result<(), String> {
        // SAFETY: plain values.
        self.api.check(unsafe { (self.api.mute)(self.handle, 1) })
    }

    /// Closes the device and releases the audio objects.
    pub fn stop(&self) -> Result<(), String> {
        self.cancel();
        // SAFETY: plain value.
        self.api.check(unsafe { (self.api.stop)(self.handle) })
    }

    #[cfg(test)]
    /// Runs `input` through the offline bench.
    pub fn process(&self, input: &[f32]) -> Result<Vec<f32>, String> {
        let mut output = vec![0f32; input.len()];
        // SAFETY: two buffers of `input.len()` samples.
        self.api.check(unsafe {
            (self.api.process)(
                self.handle,
                input.as_ptr(),
                output.as_mut_ptr(),
                input.len() as u32,
            )
        })?;
        Ok(output)
    }

    #[cfg(test)]
    /// Runs `input` through the offline bench, both sides of the output bus: left, right.
    pub fn process_stereo(&self, input: &[f32]) -> Result<(Vec<f32>, Vec<f32>), String> {
        let mut left = vec![0f32; input.len()];
        let mut right = vec![0f32; input.len()];
        // SAFETY: three buffers of `input.len()` samples.
        self.api.check(unsafe {
            (self.api.process_stereo)(
                self.handle,
                input.as_ptr(),
                left.as_mut_ptr(),
                right.as_mut_ptr(),
                input.len() as u32,
            )
        })?;
        Ok((left, right))
    }
}

/// The local branch of the contract.
impl Contract for Engine {
    /// Publishes `chain`, loading its models, and waits until the audio callback applies it,
    /// behind the engine's fade. The output is left suspended: [`Engine::let_in`] brings the
    /// sound in.
    fn publish(&self, chain: &Chain) -> Result<(), Failure> {
        let revision = self.cancel();
        self.fade_out()?;
        let plan = plan_json(chain);
        // SAFETY: a buffer of that length.
        let status =
            unsafe { (self.api.plan)(self.handle, plan.as_ptr(), plan.len() as u32, revision) };
        if status == NAMPLIVI_CANCELLED {
            return Err(Failure::Cancelled);
        }
        self.api.check(status)?;
        // Publication is not application: wait for the callback to take this revision.
        let mut applied = false;
        for _ in 0..250 {
            self.collect()?;
            if let Some(telemetry) = self.poll() {
                if telemetry.applied_revision == revision {
                    self.collect()?;
                    applied = true;
                    break;
                }
                if telemetry.running == 0 {
                    return Err("audio stopped before the chain was applied".into());
                }
            }
            if self.revision.load(Ordering::Acquire) != revision {
                return Err(Failure::Cancelled);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        if !applied {
            return Err("the audio callback did not apply the chain".into());
        }
        let parameters = parameters_json(chain);
        // SAFETY: a buffer of that length.
        let status = unsafe {
            (self.api.parameters)(
                self.handle,
                parameters.as_ptr(),
                parameters.len() as u32,
                revision,
            )
        };
        if status == NAMPLIVI_CANCELLED {
            return Err(Failure::Cancelled);
        }
        self.api.check(status)?;
        self.published.store(revision, Ordering::Release);
        Ok(())
    }

    /// Sends the parameter values of `chain` to the plan that plays, without loading or
    /// rebuilding anything: the engine smooths them in. `Ok(false)` when there is no such plan,
    /// or a newer one is being published: that one carries the values.
    fn update_parameters(&self, chain: &Chain) -> Result<bool, String> {
        let revision = self.revision.load(Ordering::Acquire);
        if revision == 0 || self.published.load(Ordering::Acquire) != revision {
            return Ok(false);
        }
        let parameters = parameters_json(chain);
        // SAFETY: a buffer of that length.
        let status = unsafe {
            (self.api.parameters)(
                self.handle,
                parameters.as_ptr(),
                parameters.len() as u32,
                revision,
            )
        };
        if status == NAMPLIVI_CANCELLED {
            return Ok(false);
        }
        self.api.check(status).map(|()| true)
    }

    /// The engine's `NAMPLIVI_FEATURE_*` bits: what this build can play.
    fn features(&self) -> u32 {
        // SAFETY: no argument.
        unsafe { (self.api.features)() }
    }

    /// The engine's counters; `None` while the audio thread is writing them, or on an error.
    fn poll(&self) -> Option<Telemetry> {
        let mut telemetry = Telemetry::default();
        // SAFETY: `telemetry` is the `NampliviTelemetry` layout, of the size passed.
        let status =
            unsafe { (self.api.poll)(self.handle, &mut telemetry, size_of::<Telemetry>() as u32) };
        (status == NAMPLIVI_OK).then_some(telemetry)
    }

    /// The rates read when the device opened; `None` before a successful open.
    fn rate(&self) -> Option<RateInfo> {
        *self.rate.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The parameter telemetry, for the plan last published, which the audio thread may not play
    /// yet; `None` on an error. Takes the engine's control lock: never while the worker publishes.
    fn parameter_poll(&self) -> Option<ParameterTelemetry> {
        let mut telemetry = ParameterTelemetry::default();
        // SAFETY: `telemetry` is the `NampliviParameterTelemetry` layout, of the size passed.
        let status = unsafe {
            (self.api.parameter_poll)(
                self.handle,
                &mut telemetry,
                size_of::<ParameterTelemetry>() as u32,
            )
        };
        (status == NAMPLIVI_OK).then_some(telemetry)
    }

    /// Asks for two seconds of measurement of the NAM block `node`, for the chain published at
    /// `revision` with the parameters of `sequence`; the request's id. [`Failure::Cancelled`]:
    /// the engine plays another publication by now. Takes the control lock, as above.
    fn meter_start(&self, node: &str, revision: u64, sequence: u64) -> Result<u64, Failure> {
        let mut id = 0;
        // SAFETY: a buffer of that length; `id` is written on success.
        let status = unsafe {
            (self.api.meter_start)(
                self.handle,
                node.as_ptr(),
                node.len() as u32,
                revision,
                sequence,
                &mut id,
            )
        };
        if status == NAMPLIVI_CANCELLED {
            return Err(Failure::Cancelled);
        }
        self.api.check(status)?;
        Ok(id)
    }

    /// Cancels the measurement `id`: no effect once its result is final, an error once replaced.
    fn meter_cancel(&self, id: u64) -> Result<(), Failure> {
        // SAFETY: plain values.
        let status = unsafe { (self.api.meter_cancel)(self.handle, id) };
        if status == NAMPLIVI_CANCELLED {
            return Err(Failure::Cancelled);
        }
        Ok(self.api.check(status)?)
    }

    /// The latest measurement's report. Takes the control lock, as above.
    fn meter_poll(&self) -> Result<Snapshot, String> {
        let text = read_text(|out, capacity, needed| {
            // SAFETY: as for `read_text`.
            unsafe { (self.api.meter_poll)(self.handle, out, capacity, needed) }
        })
        .map_err(|_| self.api.last_error())?;
        parse_meter(&text)
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        // SAFETY: this engine's own handle, destroyed once.
        unsafe { (self.api.destroy)(self.handle) };
    }
}

/// The device list, once the worker has read it.
pub type DeviceList = Receiver<Result<Devices, String>>;

/// Asks a [`Worker`] for the device list, behind the work it already has; cloned freely.
#[derive(Clone)]
pub struct Lister(Sender<Job>);

impl Lister {
    pub fn list(&self) -> DeviceList {
        let (sender, receiver) = mpsc::channel();
        let _ = self.0.send(Job::Devices(sender));
        receiver
    }

    /// Shows the panel of the ASIO driver `name` on the worker's thread, the driver's: the UI
    /// thread, where the emergency mute runs, never waits for its modal loop. The answer comes
    /// once it is closed.
    pub fn panel(&self, name: &str) -> Receiver<Result<(), String>> {
        let (sender, receiver) = mpsc::channel();
        let _ = self.0.send(Job::Panel(name.to_string(), sender));
        receiver
    }
}

/// Why a publication did not reach the speakers, or why a meter call failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// A newer request made it stale: nothing to say about it.
    Cancelled,
    /// The engine's words, or the binding's.
    Error(String),
}

impl From<String> for Failure {
    fn from(error: String) -> Self {
        Failure::Error(error)
    }
}

impl From<&str> for Failure {
    fn from(error: &str) -> Self {
        Failure::Error(error.to_string())
    }
}

/// The open configuration, as the engine reads it. The driver's own rate and size are asked for
/// by 0.
pub fn configuration_json(configuration: &AudioConfiguration) -> String {
    let mut json = serde_json::json!({
        "driver": configuration.driver,
        "sampleRate": configuration.sample_rate.unwrap_or(0),
        "requestedFrames": configuration.requested_frames.unwrap_or(0),
        "inputChannel": configuration.input_channel,
        "outputLeft": configuration.output_left,
        "outputRight": configuration.output_right,
    });
    if let Some(input) = &configuration.input_device {
        json["inputDevice"] = serde_json::json!(input);
    }
    if let Some(output) = &configuration.wasapi_output {
        json["output"] = serde_json::json!(output);
    }
    json.to_string()
}

/// `{"outputs":[name]}`, as `namplivi_wasapi_outputs` writes it.
pub fn parse_wasapi_outputs(text: &str) -> Result<Vec<String>, String> {
    let value: Value = serde_json::from_str(text).map_err(|e| format!("output list: {e}"))?;
    value
        .get("outputs")
        .and_then(Value::as_array)
        .ok_or("output list: bad outputs")?
        .iter()
        .map(|name| {
            name.as_str()
                .map(str::to_string)
                .ok_or_else(|| "output list: bad name".to_string())
        })
        .collect()
}

/// `{"drivers":[...]}`, as `namplivi_asio_drivers` writes it.
pub fn parse_asio_drivers(text: &str) -> Result<Vec<AsioDriver>, String> {
    let value: Value = serde_json::from_str(text).map_err(|e| format!("driver list: {e}"))?;
    let bad = |key: &str| format!("driver list: bad {key}");
    let texts = |driver: &Value, key: &str| -> Result<Vec<String>, String> {
        driver
            .get(key)
            .and_then(Value::as_array)
            .ok_or_else(|| bad(key))?
            .iter()
            .map(|v| v.as_str().map(str::to_string).ok_or_else(|| bad(key)))
            .collect()
    };
    // Rates and sizes are whole numbers, written by JUCE as reals.
    let whole = |value: &Value| {
        value
            .as_f64()
            .filter(|v| v.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(v))
            .map(|v| v as u32)
    };
    let numbers = |driver: &Value, key: &str| -> Result<Vec<u32>, String> {
        driver
            .get(key)
            .and_then(Value::as_array)
            .ok_or_else(|| bad(key))?
            .iter()
            .map(|v| whole(v).ok_or_else(|| bad(key)))
            .collect()
    };
    value
        .get("drivers")
        .and_then(Value::as_array)
        .ok_or_else(|| bad("drivers"))?
        .iter()
        .map(|driver| {
            let text = |key: &str| {
                driver
                    .get(key)
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .ok_or_else(|| bad(key))
            };
            let number = |key: &str| driver.get(key).and_then(whole).ok_or_else(|| bad(key));
            Ok(AsioDriver {
                name: text("name")?,
                inputs: texts(driver, "inputs")?,
                outputs: texts(driver, "outputs")?,
                sample_rates: numbers(driver, "sampleRates")?,
                buffer_sizes: numbers(driver, "bufferSizes")?,
                current_rate: number("currentRate")?,
                preferred_frames: number("preferredFrames")?,
                error: namplivi_core::text::native(&text("error")?, &[]),
            })
        })
        .collect()
}

/// The meter's report, as `namplivi_nam_meter_poll` writes it.
pub fn parse_meter(text: &str) -> Result<Snapshot, String> {
    let value: Value = serde_json::from_str(text).map_err(|e| format!("meter report: {e}"))?;
    let bad = |key: &str| format!("meter report: bad {key}");
    let number = |value: &Value, key: &str| {
        value
            .get(key)
            .and_then(Value::as_u64)
            .ok_or_else(|| bad(key))
    };
    let real = |value: &Value, key: &str| value.get(key).and_then(Value::as_f64);
    let text = |key: &str| value.get(key).and_then(Value::as_str).map(str::to_string);
    let code = |key: &str| number(&value, key);
    let taps = value
        .get("taps")
        .and_then(Value::as_array)
        .ok_or_else(|| bad("taps"))?
        .iter()
        .map(|tap| {
            let channels = tap
                .get("channels")
                .and_then(Value::as_array)
                .ok_or_else(|| bad("channels"))?
                .iter()
                .map(|c| {
                    Ok(Channel {
                        count: number(c, "count")?,
                        peak: real(c, "peak"),
                        rms: real(c, "rms"),
                        full_scale_count: number(c, "fullScaleCount")?,
                        non_finite_count: number(c, "nonFiniteCount")?,
                        unpaired_non_finite_count: number(c, "unpairedNonFiniteCount")?,
                    })
                })
                .collect::<Result<Vec<_>, String>>()?;
            Ok(TapResult {
                tap: Tap::from_code(number(tap, "tapId")?).ok_or_else(|| bad("tapId"))?,
                availability: Availability::from_code(number(tap, "availability")?)
                    .ok_or_else(|| bad("availability"))?,
                channels,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(Snapshot {
        request_id: code("requestId")?,
        state: MeterState::from_code(code("state")?).ok_or_else(|| bad("state"))?,
        reason: MeterReason::from_code(code("reason")?).ok_or_else(|| bad("reason"))?,
        configuration_revision: code("configurationRevision")?,
        structure_revision: code("structureRevision")?,
        parameter_sequence: code("parameterSequence")?,
        source: SourceKind::from_code(code("sourceKind")?)
            .ok_or_else(|| bad("sourceKind"))?
            .on(platform::current()),
        node_id: text("nodeId"),
        model_sha256: text("modelSha256"),
        sample_rate: real(&value, "sampleRate"),
        target_frames: code("targetFrames")?,
        first_frame: value.get("firstFrame").and_then(Value::as_u64),
        frames_observed: code("framesObserved")?,
        taps,
    })
}

/// The work a [`Worker`] does, tagged with the transport's generation, except `Parameters`.
#[derive(Debug)]
pub enum Job {
    Open {
        generation: u64,
        configuration: AudioConfiguration,
        chain: Chain,
        /// Lets the sound in once the chain is published; otherwise the output stays cut.
        let_in: bool,
    },
    /// Publish `chain` on the open device and, if `let_in`, let the sound in.
    Resume {
        generation: u64,
        chain: Chain,
        let_in: bool,
    },
    Stop {
        generation: u64,
    },
    /// Send the latest parameter values ([`Worker::update_parameters`]) to the plan in place.
    Parameters,
    /// List the devices, sent where asked: no generation, nothing cancelled.
    Devices(Sender<Result<Devices, String>>),
    /// Show an ASIO driver's panel, answered where asked once it is closed.
    Panel(String, Sender<Result<(), String>>),
    #[cfg(test)]
    /// Keeps the worker until released, as a driver's panel keeps it in its modal loop.
    Hold(Receiver<()>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Reply {
    /// The start is done: the sound passes, unless the emergency mute keeps the output cut;
    /// `faults` is the engine's count at that moment.
    Started {
        generation: u64,
        faults: u64,
    },
    /// The work failed and the device is closed.
    Failed {
        generation: u64,
        error: String,
    },
    /// The open failed because the configured ASIO driver, named, is not installed.
    DriverAbsent {
        generation: u64,
        driver: String,
    },
    /// The work was stale and given up, the output left cut or faded, or untouched when nothing
    /// was done yet.
    Cancelled {
        generation: u64,
    },
    Stopped {
        generation: u64,
    },
    /// The engine refused the parameter values: the ones it had stay in force.
    ParametersRefused {
        error: String,
    },
    /// The device did something by itself since the last report.
    Device(DeviceEvent),
}

/// What the device did by itself between two reports.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeviceEvent {
    /// It started again and the engine went on: `replan` when the plan was dropped, with the
    /// rate and period it now has.
    pub restarted: Option<Restart>,
    /// It is lost, for this reason.
    pub lost: Option<String>,
    /// Its faults, in all, when they grew.
    pub faults: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Restart {
    pub replan: bool,
    /// Before and after: (rate in hertz, period in frames).
    pub before: (u32, u32),
    pub after: (u32, u32),
}

/// What the device did between `before` and `now`, if anything. `settings` gives the rate and
/// period it now has.
fn device_event(
    before: &DeviceState,
    now: &DeviceState,
    previous: (u32, u32),
    settings: impl FnOnce() -> (u32, u32),
) -> Option<DeviceEvent> {
    let restarted = (now.restarts > before.restarts).then(|| Restart {
        replan: now.replans > before.replans,
        before: previous,
        after: settings(),
    });
    let lost = (now.lost && !before.lost).then(|| now.reason.clone());
    let faults = (now.faults > before.faults).then_some(now.faults);
    let event = DeviceEvent {
        restarted,
        lost,
        faults,
    };
    (event != DeviceEvent::default()).then_some(event)
}

/// The thread that makes the engine's control calls, one at a time.
pub struct Worker {
    engine: Arc<Engine>,
    /// The generation of the latest request: work of any other is stale. Held while the sound
    /// is let in, so that a cancellation cannot fall between the check and the ramp.
    wanted: Arc<Mutex<u64>>,
    jobs: Option<Sender<Job>>,
    /// The chain whose parameter values are to be sent next: changes that come faster than the
    /// engine takes them are sent once, the latest.
    parameters: Arc<Mutex<Option<Chain>>>,
    replies: Receiver<Reply>,
    done: Receiver<()>,
    thread: Option<JoinHandle<()>>,
}

impl Worker {
    #[cfg(test)]
    /// The worker of an engine already loaded, on another thread: JUCE's messages, and with them
    /// a driver's reset, are not this thread's to pump.
    pub fn start(engine: Arc<Engine>) -> Worker {
        Worker::spawn(move || Ok(engine)).expect("an engine already loaded")
    }

    /// Loads the engine at `path` on the worker's own thread, which becomes JUCE's message
    /// thread: a driver's reset and a device's notifications run there, on the thread that
    /// opened the driver, between jobs, and never on the UI thread, where the emergency mute
    /// runs.
    pub fn load(path: PathBuf) -> Result<Worker, String> {
        Worker::spawn(move || Engine::load(&path))
    }

    fn spawn(
        make: impl FnOnce() -> Result<Arc<Engine>, String> + Send + 'static,
    ) -> Result<Worker, String> {
        let (jobs, inbox) = mpsc::channel::<Job>();
        let (outbox, replies) = mpsc::channel();
        let (finished, done) = mpsc::channel();
        let (made, loaded) = mpsc::channel();
        let wanted = Arc::new(Mutex::new(0));
        let current = wanted.clone();
        let parameters = Arc::new(Mutex::new(None));
        let latest = parameters.clone();
        let thread = std::thread::Builder::new()
            .name("engine".into())
            .spawn(move || {
                platform::join_com_apartment();
                let engine = match make() {
                    Ok(engine) => engine,
                    Err(error) => {
                        let _ = made.send(Err(error));
                        return;
                    }
                };
                let _ = made.send(Ok(engine.clone()));
                let mut watch = Watch::default();
                watch.check(&engine);
                loop {
                    let reply = match inbox.recv_timeout(PUMP) {
                        Ok(Job::Parameters) => send_parameters(&engine, &latest),
                        Ok(Job::Devices(sender)) => {
                            let _ = sender.send(engine.devices().map(listed));
                            None
                        }
                        Ok(Job::Panel(name, sender)) => {
                            let _ = sender.send(engine.driver_panel(&name).map(drop));
                            None
                        }
                        #[cfg(test)]
                        Ok(Job::Hold(release)) => {
                            let _ = release.recv();
                            None
                        }
                        Ok(job) => Some(run(&engine, &current, job)),
                        Err(mpsc::RecvTimeoutError::Timeout) => None,
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    };
                    if let Some(reply) = reply
                        && outbox.send(reply).is_err()
                    {
                        break;
                    }
                    // Before JUCE's messages as well: a reset the driver asked for during a long
                    // job is carried out here, before JUCE's timer sets the driver's old rate back.
                    let _ = engine.settle();
                    platform::pump_messages();
                    let _ = engine.settle();
                    // After the messages: JUCE's reset has stopped and started the device again
                    // by now, and is one restart, not a loss.
                    if let Some(event) = watch.check(&engine)
                        && outbox.send(Reply::Device(event)).is_err()
                    {
                        break;
                    }
                }
                // No one waits for sound any more: close the device before the handle goes.
                let _ = engine.cut();
                let _ = engine.stop();
                drop(engine);
                let _ = finished.send(());
            })
            .map_err(|e| e.to_string())?;
        let engine = loaded
            .recv()
            .map_err(|_| "the engine's worker ended".to_string())??;
        Ok(Worker {
            engine,
            wanted,
            jobs: Some(jobs),
            parameters,
            replies,
            done,
            thread: Some(thread),
        })
    }

    /// The engine this worker drives.
    pub fn engine(&self) -> &Arc<Engine> {
        &self.engine
    }

    /// Queues `job`, making the work in flight stale: a chain still loading is cancelled. A stop
    /// fades the sound out at once, from here: the worker may be kept by a driver's panel, or a
    /// chain loading, and closes the device after.
    pub fn submit(&self, job: Job) {
        let generation = match &job {
            Job::Open { generation, .. }
            | Job::Resume { generation, .. }
            | Job::Stop { generation } => *generation,
            #[cfg(test)]
            Job::Hold(_) => 0,
            Job::Parameters | Job::Devices(_) | Job::Panel(..) => {
                debug_assert!(
                    false,
                    "parameters, lists and panels go through their own calls"
                );
                return;
            }
        };
        *lock(&self.wanted) = generation;
        self.engine.cancel();
        if matches!(job, Job::Stop { .. }) {
            let _ = self.engine.fade_out();
        }
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(job);
        }
    }

    /// Queues the parameter values of `chain` for the plan in place, behind the work already
    /// queued: nothing is cancelled, nothing reloads.
    pub fn update_parameters(&self, chain: Chain) {
        *self
            .parameters
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(chain);
        if let Some(jobs) = &self.jobs {
            let _ = jobs.send(Job::Parameters);
        }
    }

    /// Asks for the device list without making the work in flight stale.
    pub fn lister(&self) -> Lister {
        Lister(self.jobs.clone().expect("a running worker"))
    }

    /// The next reply, if one has arrived.
    pub fn try_reply(&self) -> Option<Reply> {
        self.replies.try_recv().ok()
    }

    /// Lets the queued work finish, closes the device and destroys the handle, waiting at most
    /// `limit`: past it, the process may exit with the thread still running.
    pub fn shut_down(mut self, limit: Duration) -> bool {
        self.jobs = None;
        self.engine.cancel();
        let finished = self.done.recv_timeout(limit).is_ok();
        if finished && let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        finished
    }
}

/// The engine reads the system's list of ASIO drivers: under `--asio-list`, only the drivers that
/// list names are offered.
fn listed(mut devices: Devices) -> Devices {
    if platform::asio_list_replaced() {
        let names = platform::asio_drivers();
        devices
            .drivers
            .retain(|driver| names.contains(&driver.name));
    }
    devices
}

/// How long the worker waits for a job before it pumps JUCE's messages again.
const PUMP: Duration = Duration::from_millis(10);

/// What the worker last saw of the device: each check reports what changed since.
#[derive(Default)]
struct Watch {
    state: DeviceState,
    /// The device's rate and period at the last check.
    settings: (u32, u32),
    /// When the separate output's state was last written to the log.
    logged: Option<std::time::Instant>,
}

impl Watch {
    fn check(&mut self, engine: &Engine) -> Option<DeviceEvent> {
        let now = engine.device_state().ok()?;
        let settings = |telemetry: &Telemetry| {
            (
                telemetry.sample_rate.round() as u32,
                telemetry.effective_frames,
            )
        };
        let event = device_event(&self.state, &now, self.settings, || {
            // The engine changed its rates: read them again, on this thread, which opened.
            let _ = engine.read_rate();
            engine.poll().map(|t| settings(&t)).unwrap_or_default()
        });
        if let Some(telemetry) = engine.poll().filter(|t| t.running != 0) {
            self.settings = settings(&telemetry);
        }
        self.log_output(now.output.as_ref());
        self.state = now;
        event
    }

    /// Writes the separate output's buffer, ratio and counts to the log now and then, so that a
    /// long session can be read back.
    fn log_output(&mut self, output: Option<&OutputState>) {
        const EVERY: Duration = Duration::from_secs(30);
        if self.logged.is_some_and(|at| at.elapsed() < EVERY) {
            return;
        }
        let Some(output) = output else {
            self.logged = None;
            return;
        };
        // The first state after an open is written once the buffer has started.
        if output.pulls == 0 {
            return;
        }
        self.logged = Some(std::time::Instant::now());
        crate::app_log::write(
            namplivi_core::log::LogKind::Landmark,
            &format!("separate output: {output:?}"),
        );
    }
}

fn lock(wanted: &Mutex<u64>) -> std::sync::MutexGuard<'_, u64> {
    wanted.lock().unwrap_or_else(|p| p.into_inner())
}

/// Sends the latest values queued, if they were not sent already. A refusal is replied; values
/// with no plan to take them wait for the next publication, which carries them.
fn send_parameters(engine: &Engine, latest: &Mutex<Option<Chain>>) -> Option<Reply> {
    let chain = latest
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()?;
    engine
        .update_parameters(&chain)
        .err()
        .map(|error| Reply::ParametersRefused { error })
}

fn run(engine: &Engine, wanted: &Mutex<u64>, job: Job) -> Reply {
    match job {
        Job::Parameters | Job::Devices(_) | Job::Panel(..) => unreachable!("answered before run"),
        #[cfg(test)]
        Job::Hold(_) => unreachable!("answered before run"),
        Job::Open {
            generation,
            configuration,
            chain,
            let_in,
        } => match start(engine, wanted, generation, &chain, let_in, || {
            // A device that plays, opened again for a new configuration, fades out first.
            fade_out_heard(engine)?;
            engine.open(&configuration)
        }) {
            // Looked up only once the open has failed: a device found costs no listing.
            Reply::Failed { generation, .. }
                if let Some(absent) = configuration
                    .absent_device(&platform::asio_drivers(), &platform::recording_devices()) =>
            {
                Reply::DriverAbsent {
                    generation,
                    driver: absent.to_string(),
                }
            }
            reply => reply,
        },
        Job::Resume {
            generation,
            chain,
            let_in,
        } => start(engine, wanted, generation, &chain, let_in, || Ok(())),
        Job::Stop { generation } => match stop(engine) {
            Ok(()) => Reply::Stopped { generation },
            Err(error) => Reply::Failed { generation, error },
        },
    }
}

/// Opens if asked, publishes `chain` and lets the sound in, unless the work went stale on the
/// way: then the output stays cut or faded, or untouched when nothing was done yet, and the
/// device as it is. The emergency mute keeps the output cut too, and the start is still
/// reported: the transport knows it ends muted.
fn start(
    engine: &Engine,
    wanted: &Mutex<u64>,
    generation: u64,
    chain: &Chain,
    let_in: bool,
    open: impl FnOnce() -> Result<(), String>,
) -> Reply {
    let stale = || *lock(wanted) != generation;
    let cancelled = || Reply::Cancelled { generation };
    if stale() {
        return cancelled();
    }
    let result = open().map_err(Failure::from).and_then(|()| {
        if stale() {
            return Err(Failure::Cancelled);
        }
        engine.publish(chain)
    });
    let result = result.and_then(|()| {
        let faults = engine.poll().unwrap_or_default().fault_count();
        let wanted = lock(wanted);
        if *wanted != generation {
            return Err(Failure::Cancelled);
        }
        if let_in {
            engine.let_in_for(generation)?;
        }
        drop(wanted);
        Ok(faults)
    });
    match result {
        Ok(faults) => Reply::Started { generation, faults },
        Err(Failure::Cancelled) => cancelled(),
        Err(Failure::Error(error)) => {
            // A device lost while the chain was published is the loss: the stop below clears it
            // in the engine, and it would never be reported.
            let lost = engine.device_state().ok().filter(|state| state.lost);
            let _ = engine.cut();
            let _ = engine.stop();
            failure(generation, error, lost)
        }
    }
}

/// What a start that failed replies: the device's loss, in the driver's words, when the device
/// was lost, otherwise the failure.
fn failure(generation: u64, error: String, lost: Option<DeviceState>) -> Reply {
    match lost {
        Some(state) => Reply::Device(DeviceEvent {
            lost: Some(state.reason),
            ..DeviceEvent::default()
        }),
        None => Reply::Failed { generation, error },
    }
}

/// The ordinary stop: a fade, the time for it to be heard, then the device closes.
fn stop(engine: &Engine) -> Result<(), String> {
    fade_out_heard(engine)?;
    engine.cut()?;
    engine.stop()
}

/// Fades the sound out and, while the device runs, waits for the fade to be heard.
fn fade_out_heard(engine: &Engine) -> Result<(), String> {
    let telemetry = engine.poll().unwrap_or_default();
    engine.fade_out()?;
    if telemetry.running != 0 {
        std::thread::sleep(stop_ramp(telemetry.sample_rate, telemetry.effective_frames));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::contract_suite::{BLOCK, Bench, RATE, block, contract_suite, fixture, rms, sine};
    use super::*;
    use namplivi_core::audio::devices;
    use namplivi_core::chain::{Node, Processor};
    use namplivi_core::impulse::ImpulseResponseAsset;
    use namplivi_core::model::ModelAsset;
    use namplivi_core::parameters;
    use namplivi_core::plan::structure_json;
    use namplivi_core::platform::Platform;
    use serde_json::json;

    /// The engine `engine_dll::engine_or_skip` finds, loaded, or `None` when there is none: the
    /// test that asked skips.
    fn engine() -> Option<Arc<Engine>> {
        let path = crate::engine_dll::engine_or_skip()?;
        Some(Engine::load(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())))
    }

    /// The engine, or a return from the test, skipped with its reason.
    macro_rules! engine {
        () => {
            match engine() {
                Some(engine) => engine,
                None => return,
            }
        };
    }

    /// The engine's ramp: 5 ms.
    const RAMP: usize = 240;

    /// The local branch on the engine's offline bench: `namplivi_process` drives time, nothing is
    /// heard, and the measurements say so.
    struct LocalBench(Arc<Engine>);

    impl Bench for LocalBench {
        fn contract(&self) -> &dyn Contract {
            &*self.0
        }

        fn let_in(&self) {
            self.0.let_in().unwrap();
        }

        fn render(&self, input: &[f32]) -> Vec<f32> {
            self.0.process(input).unwrap()
        }

        fn meter_source(&self) -> SourceKind {
            SourceKind::Offline
        }

        fn version(&self) -> u32 {
            ABI
        }

        fn link_speaking(&self, version: u32) -> Result<(), String> {
            let path = crate::engine_dll::built_engine_dll()?;
            Engine::load_speaking(&path, version).map(drop)
        }
    }

    #[test]
    fn a_changed_model_file_is_refused_in_the_engines_words() {
        let engine = engine!();
        engine.offline(RATE, BLOCK).unwrap();
        let mut amp = block(&fixture("fir.nam"), None);
        amp.model.as_mut().unwrap().sha256 = "0".repeat(64);
        let Err(Failure::Error(error)) = engine.publish(&Chain::new(vec![amp]).unwrap()) else {
            panic!("a wrong fingerprint")
        };
        assert!(error.contains("The NAM file has changed"), "{error}");
    }

    #[test]
    fn a_refusal_is_announced_whole_in_the_sessions_language() {
        use namplivi_core::audio::Say;
        use namplivi_core::text::with_locale;
        let engine = engine!();
        engine.offline(RATE, BLOCK).unwrap();
        let mut amp = block(&fixture("fir.nam"), None);
        let path = fixture("fir.nam").with_file_name("déplacé.nam");
        amp.model.as_mut().unwrap().path = path.display().to_string();
        let chain = Chain::new(vec![amp]).unwrap();
        let announced = |locale| {
            with_locale(locale, || {
                let Err(Failure::Error(error)) = engine.publish(&chain) else {
                    panic!("a model gone")
                };
                Say::Error(error).text(platform::current())
            })
        };
        let path = path.display().to_string();
        assert_eq!(
            announced("fr"),
            format!("Audio coupé. Erreur : Modèle NAM introuvable : {path}")
        );
        assert_eq!(
            announced("en"),
            format!("Audio muted. Error: NAM model not found: {path}")
        );
    }

    fn local_bench() -> Option<LocalBench> {
        let engine = engine()?;
        engine.offline(RATE, BLOCK).unwrap();
        Some(LocalBench(engine))
    }

    mod local_contract {
        use super::*;

        contract_suite!(local_bench());
    }

    /// Publishes `chain` offline and renders a sine through it once the sound is let in.
    fn render(engine: &Engine, chain: &Chain) -> Result<Vec<f32>, Failure> {
        engine.offline(RATE, BLOCK).unwrap();
        engine.publish(chain)?;
        engine.let_in().unwrap();
        let input = sine(8192);
        Ok(engine.process(&input).unwrap())
    }

    #[test]
    fn the_plan_is_one_plan_node_per_node_and_a_block_without_model_is_bypassed() {
        let mut amp = Node::block("amp");
        amp.model = Some(ModelAsset {
            path: "C:\\Modèles\\plexi.nam".into(),
            sha256: "ab".repeat(32),
            assumed_sample_rate: Some(48_000),
            submodel: None,
        });
        let dummy = Node::block("dummy");
        let lane = Node::lane("A", vec![dummy.clone()]);
        let section = Node::section("par", vec![lane.clone()]);
        let chain = Chain::new(vec![amp.clone(), section.clone()]).unwrap();
        let plan: Value = serde_json::from_str(&plan_json(&chain)).unwrap();
        let nam = json!({
            "gain.db": 0.0,
            "nam.tone.bass": 5.0, "nam.tone.middle": 5.0,
            "nam.tone.treble": 5.0, "nam.output.mode": 0.0, "nam.output.gain.db": 0.0
        });
        // Latency compensation is on by default.
        let compensated = json!({ "parallel.compensate": 1.0 });
        let plain_lane = json!({
            "gain.db": 0.0, "lane.pan": 0.0, "lane.invert": 0.0, "lane.mute": 0.0,
            "lane.solo": 0.0, "lane.delay.ms": 0.0
        });
        assert_eq!(
            plan,
            json!([
                {
                    "id": amp.id.to_string(), "kind": 0, "processor": 0, "bypassed": false,
                    "model": {
                        "path": "C:\\Modèles\\plexi.nam",
                        "sha256": "ab".repeat(32),
                        "assumedSampleRate": 48000
                    },
                    "impulseResponse": null, "parameters": nam, "children": []
                },
                {
                    "id": section.id.to_string(), "kind": 1, "processor": 0, "bypassed": false,
                    "model": null, "impulseResponse": null, "parameters": compensated,
                    "children": [{
                        "id": lane.id.to_string(), "kind": 2, "processor": 0, "bypassed": false,
                        "model": null, "impulseResponse": null, "parameters": plain_lane,
                        "children": [{
                            "id": dummy.id.to_string(), "kind": 0, "processor": 0,
                            "bypassed": true, "model": null, "impulseResponse": null,
                            "parameters": nam, "children": []
                        }]
                    }]
                }
            ])
        );
        let parameters: Value = serde_json::from_str(&parameters_json(&chain)).unwrap();
        assert_eq!(parameters.as_array().unwrap().len(), 4);
        assert_eq!(
            parameters[0],
            json!({ "id": amp.id.to_string(), "parameters": nam })
        );
        assert_eq!(
            parameters[1],
            json!({ "id": section.id.to_string(), "parameters": compensated })
        );
        // A value is no structure: it goes to the engine without a reload.
        let mut louder = amp.clone();
        let gain = parameters::find(&louder, parameters::OUTPUT_GAIN).unwrap();
        louder.parameters.set(gain, 6.0);
        let changed = Chain::new(vec![louder, section.clone()]).unwrap();
        assert_eq!(structure_json(&changed), structure_json(&chain));
        assert_ne!(parameters_json(&changed), parameters_json(&chain));
        let plan: Value = serde_json::from_str(&plan_json(&changed)).unwrap();
        assert_eq!(plan[0]["parameters"]["nam.output.gain.db"], json!(6.0));
    }

    /// A delay's mode can change the channels it renders: the engine loads the chain again for
    /// it, and for none of the delay's other settings.
    #[test]
    fn a_delay_mode_change_loads_the_chain_again_and_its_other_settings_do_not() {
        let delay = Node::block_of(Processor::Delay, "Delay");
        let chain = Chain::new(vec![delay.clone()]).unwrap();
        let with = |id: &str, value: f64| {
            let mut changed = delay.clone();
            let descriptor = parameters::find(&changed, id).unwrap();
            changed.parameters.set(descriptor, value);
            Chain::new(vec![changed]).unwrap()
        };
        for mode in [parameters::PING_PONG, parameters::OFFSET] {
            assert_ne!(
                structure_json(&with(parameters::DELAY_MODE, mode)),
                structure_json(&chain)
            );
        }
        for (id, value) in [
            (parameters::DELAY_TIME, 300.0),
            (parameters::DELAY_WIDTH, 50.0),
            (parameters::DELAY_RIGHT_FIRST, 1.0),
            (parameters::DELAY_SPREAD, 100.0),
            (parameters::DELAY_RIGHT_AHEAD, 1.0),
        ] {
            assert_eq!(
                structure_json(&with(id, value)),
                structure_json(&chain),
                "{id}"
            );
        }
    }

    #[test]
    fn an_effect_block_is_sent_with_its_processor_and_plays_without_a_model() {
        let blocks = [
            Node::block_of(Processor::Gain, "Gain"),
            Node::block_of(Processor::Delay, "Delay"),
            Node::block_of(Processor::Reverb, "Reverb"),
            effect(
                Processor::Compressor,
                &[(parameters::COMPRESSOR_TYPE, parameters::STUDIO)],
            ),
            Node::block_of(Processor::NoiseGate, "Noise gate"),
            Node::block_of(Processor::Compressor, "Pedal compressor"),
        ];
        let chain = Chain::new(blocks.to_vec()).unwrap();
        let plan: Value = serde_json::from_str(&plan_json(&chain)).unwrap();
        let sent: Vec<(Value, Value)> = plan
            .as_array()
            .unwrap()
            .iter()
            .map(|n| (n["processor"].clone(), n["bypassed"].clone()))
            .collect();
        // The plan's processor codes: gain 1, delay 2, reverb 3, compressor 4, noise gate 5, pedal
        // compressor 6. A compressor plays as the engine's compressor in Studio, as its pedal
        // compressor in Pedal, with that processor's settings and only those.
        assert_eq!(
            sent,
            [
                (json!(1), json!(false)),
                (json!(2), json!(false)),
                (json!(3), json!(false)),
                (json!(4), json!(false)),
                (json!(5), json!(false)),
                (json!(6), json!(false)),
            ]
        );
        assert_eq!(
            plan[0]["parameters"],
            json!({ "gain.db": 6.0, "boost.type": 0.0 })
        );
        assert_eq!(
            plan[1]["parameters"],
            json!({
                "delay.mode": 0.0, "delay.time.ms": 400.0, "delay.feedback.percent": 25.0,
                "delay.mix.percent": 25.0, "delay.width.percent": 100.0,
                "delay.sync": 0.0, "delay.division": 5.0, "delay.tempo.bpm": 120.0,
                "delay.lowcut.hz": 20.0, "delay.highcut.hz": 20000.0,
                "delay.low.hz": 200.0, "delay.low.db": 0.0,
                "delay.mid.hz": 1000.0, "delay.mid.db": 0.0, "delay.mid.q": 0.7,
                "delay.high.hz": 4000.0, "delay.high.db": 0.0,
                "delay.model.input.db": 0.0, "delay.model.output.db": 0.0,
                "delay.right.first": 0.0, "delay.spread.ms": 20.0, "delay.right.ahead": 0.0
            })
        );
        assert_eq!(
            plan[2]["parameters"],
            json!({
                "reverb.type": 0.0, "reverb.decay.percent": 50.0,
                "reverb.damping.percent": 50.0, "reverb.mix.percent": 25.0,
                "reverb.width.percent": 100.0
            })
        );
        assert_eq!(
            plan[3]["parameters"],
            json!({
                "compressor.threshold.db": -18.0, "compressor.ratio": 4.0,
                "compressor.attack.ms": 10.0, "compressor.release.ms": 100.0,
                "compressor.output.gain.db": 0.0, "compressor.mix.percent": 100.0
            })
        );
        assert_eq!(
            plan[4]["parameters"],
            json!({
                "gate.threshold.db": -80.0, "gate.release.ms": 50.0,
                "gate.hold.ms": 20.0, "gate.range.db": 80.0
            })
        );
        assert_eq!(
            plan[5]["parameters"],
            json!({
                "pedal.compressor.sustain": 5.0, "pedal.compressor.attack": 0.0,
                "pedal.compressor.mix.percent": 100.0, "pedal.compressor.level.db": 0.0
            })
        );
    }

    #[test]
    fn the_engine_plays_every_effect() {
        let engine = engine!();
        // NAMPLIVI_FEATURE_DELAY, NAMPLIVI_FEATURE_REVERB, NAMPLIVI_FEATURE_COMPRESSOR, NAMPLIVI_FEATURE_NOISE_GATE,
        // NAMPLIVI_FEATURE_PEDAL_COMPRESSOR.
        let features = namplivi_core::features::Features(engine.features());
        for processor in [
            Processor::Delay,
            Processor::Reverb,
            Processor::Compressor,
            Processor::NoiseGate,
            Processor::Convolution,
        ] {
            assert!(features.plays(processor), "{processor:?}");
        }
    }

    /// One block of `processor` with the values `settings`.
    fn effect(processor: Processor, settings: &[(&str, f64)]) -> Node {
        effect_on(Node::block_of(processor, "fx"), settings)
    }

    /// `node` with the values `settings`.
    fn effect_on(mut node: Node, settings: &[(&str, f64)]) -> Node {
        for (id, value) in settings {
            let descriptor = parameters::find(&node, id).unwrap();
            node.parameters.set(descriptor, *value);
        }
        node
    }

    /// A single sample at 0.5 after `lead` frames of silence, then silence: `frames` in all.
    fn click(lead: usize, frames: usize) -> Vec<f32> {
        let mut input = vec![0.0; frames];
        input[lead] = 0.5;
        input
    }

    /// Publishes `chain` offline, lets the sound in and, once the ramp has passed, renders
    /// `input` through it.
    fn render_input(engine: &Engine, chain: &Chain, input: &[f32]) -> Vec<f32> {
        engine.offline(RATE, BLOCK).unwrap();
        engine.publish(chain).unwrap();
        engine.let_in().unwrap();
        // The ramp in is over before the signal.
        engine.process(&vec![0.0; 1024]).unwrap();
        engine.process(input).unwrap()
    }

    #[test]
    fn a_gain_block_changes_the_level_by_its_decibels() {
        let engine = engine!();
        let plain = render(
            &engine,
            &Chain::new(vec![effect(Processor::Gain, &[("gain.db", 0.0)])]).unwrap(),
        )
        .unwrap();
        let louder = render(
            &engine,
            &Chain::new(vec![effect(Processor::Gain, &[("gain.db", 6.0)])]).unwrap(),
        )
        .unwrap();
        let ratio = rms(&louder[4096..]) / rms(&plain[4096..]);
        let expected = 10f64.powf(6.0 / 20.0);
        assert!((ratio - expected).abs() < 0.01 * expected, "ratio {ratio}");
    }

    #[test]
    fn a_delay_repeats_a_click_after_its_time() {
        let engine = engine!();
        // 100 ms at 48 kHz: 4800 frames. Full mix, no feedback: the echo alone.
        let delay = effect(
            Processor::Delay,
            &[
                ("delay.time.ms", 100.0),
                ("delay.feedback.percent", 0.0),
                ("delay.mix.percent", 100.0),
            ],
        );
        let output = render_input(
            &engine,
            &Chain::new(vec![delay]).unwrap(),
            &click(256, 8192),
        );
        assert!(output.iter().all(|s| s.is_finite()));
        let peak = output
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
            .map(|(i, _)| i)
            .unwrap();
        let echo = peak as i64 - 256;
        assert!(
            (echo - 4800 - i64::from(BLOCK)).abs() <= 2,
            "the echo at {echo} frames, the latency included"
        );
        assert!(output[peak].abs() > 0.1, "{}", output[peak]);
    }

    /// The two echoes' peaks of a click at frame 256 through a delay of 50 ms, the latency
    /// included: the first around 2400 frames later, the second around 4800.
    fn echo_peaks(output: &[f32]) -> (f32, f32) {
        let peak =
            |from: usize, to: usize| output[from..to].iter().fold(0f32, |m, v| m.max(v.abs()));
        (peak(256 + 2000, 256 + 3600), peak(256 + 4400, 256 + 6000))
    }

    #[test]
    fn a_delay_plays_its_loop_model_on_every_repeat() {
        let settings = [
            (parameters::DELAY_TIME, 50.0),
            (parameters::DELAY_FEEDBACK, 50.0),
            (parameters::DELAY_MIX, 100.0),
        ];
        let engine = engine!();
        let plain = effect(Processor::Delay, &settings);
        let output = render_input(
            &engine,
            &Chain::new(vec![plain.clone()]).unwrap(),
            &click(256, 8192),
        );
        let (first, second) = echo_peaks(&output);
        assert!((first - 0.5).abs() < 0.01, "the first echo: {first}");
        assert!(
            (second / first - 0.5).abs() < 0.02,
            "fed back at half: {second}"
        );
        // A model at half scale in the loop: each repeat passes it once more, and its level is
        // matched to what enters it.
        let engine = engine!();
        let mut looped = plain;
        looped.model = block(&fixture("half-scale.nam"), None).model;
        let output = render_input(
            &engine,
            &Chain::new(vec![looped]).unwrap(),
            &click(256, 8192),
        );
        assert!(output.iter().all(|s| s.is_finite()));
        let (first, second) = echo_peaks(&output);
        // Played back at the level that entered it, the half-scale model leaves the echoes as
        // they were without it.
        assert!(
            (first - 0.5).abs() < 0.01,
            "the first echo level-matched: {first}"
        );
        assert!(
            (second / first - 0.5).abs() < 0.02,
            "and each repeat too: {second} after {first}"
        );
    }

    #[test]
    fn a_delays_loop_model_leaves_the_dry_sound_and_a_bypassed_delay_alone() {
        let settings = [
            (parameters::DELAY_TIME, 50.0),
            (parameters::DELAY_FEEDBACK, 50.0),
            (parameters::DELAY_MIX, 50.0),
        ];
        let plain = effect(Processor::Delay, &settings);
        let mut looped = plain.clone();
        looped.model = block(&fixture("half-scale.nam"), None).model;
        if engine().is_none() {
            return;
        }
        let play = |node: &Node| {
            let engine = engine().unwrap();
            render_input(
                &engine,
                &Chain::new(vec![node.clone()]).unwrap(),
                &click(256, 8192),
            )
        };
        let (dry, wet) = (play(&plain), play(&looped));
        // Before the first echo only the dry sound plays: the same with or without the model.
        assert_eq!(dry[..2000], wet[..2000]);
        assert!(
            dry[..2000].iter().any(|s| s.abs() > 0.1),
            "the click is heard dry"
        );
        // Bypassed, the delay and its model play nothing of theirs.
        let mut off = looped.clone();
        off.bypassed = true;
        let mut off_plain = plain.clone();
        off_plain.bypassed = true;
        assert_eq!(play(&off), play(&off_plain));
    }

    #[test]
    fn a_synced_delay_follows_its_own_tempo_without_a_host() {
        let engine = engine!();
        // A sixteenth note at 120 BPM: 125 ms, 6000 frames.
        let delay = effect(
            Processor::Delay,
            &[
                (parameters::DELAY_SYNC, 1.0),
                (parameters::DELAY_DIVISION, 11.0),
                (parameters::DELAY_TEMPO, 120.0),
                (parameters::DELAY_FEEDBACK, 0.0),
                (parameters::DELAY_MIX, 100.0),
                (parameters::DELAY_HIGH_CUT, 8000.0),
            ],
        );
        let output = render_input(
            &engine,
            &Chain::new(vec![delay]).unwrap(),
            &click(256, 8192),
        );
        let peak = output
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
            .map(|(i, _)| i)
            .unwrap();
        let echo = peak as i64 - 256;
        assert!(
            (echo - 6000 - i64::from(BLOCK)).abs() <= 4,
            "the echo at {echo} frames, the latency included"
        );
    }

    #[test]
    fn a_reverb_leaves_a_tail_after_the_click() {
        let engine = engine!();
        let reverb = effect(Processor::Reverb, &[("reverb.mix.percent", 100.0)]);
        let output = render_input(
            &engine,
            &Chain::new(vec![reverb]).unwrap(),
            &click(256, 8192),
        );
        assert!(output.iter().all(|s| s.is_finite()));
        let tail = rms(&output[4096..8192]);
        assert!(tail > 1e-5, "tail {tail}");
    }

    #[test]
    fn a_compressor_lowers_a_loud_signal_more_than_a_quiet_one() {
        let engine = engine!();
        let compressor = Chain::new(vec![effect(
            Processor::Compressor,
            &[
                (parameters::COMPRESSOR_TYPE, parameters::STUDIO),
                ("compressor.threshold.db", -30.0),
                ("compressor.ratio", 10.0),
                ("compressor.attack.ms", 0.1),
            ],
        )])
        .unwrap();
        let level = |amplitude: f32| {
            let input: Vec<f32> = sine(8192).iter().map(|s| s * amplitude).collect();
            let output = render_input(&engine, &compressor, &input);
            rms(&output[4096..]) / rms(&input[4096..])
        };
        // The sine is at 0.2: about -17 dBFS RMS. A hundredth of it stays under the threshold.
        let loud = level(1.0);
        let quiet = level(0.01);
        assert!((quiet - 1.0).abs() < 0.05, "quiet gain {quiet}");
        assert!(loud < 0.5, "loud gain {loud}");
    }

    #[test]
    fn a_pedal_compressor_plays_the_pedal_compressor_and_a_studio_one_the_compressor() {
        let engine = engine!();
        // The engine's pedal compressor is its compressor set by the pedal's knobs: at Sustain
        // 10, a -45 dBFS threshold, a ratio of 8, 2 ms attack, 1000 ms release and the makeup
        // gain that keeps a -18 dBFS tone where it was, (45 - 18) × (1 - 1/8) dB.
        let pedal = effect(
            Processor::Compressor,
            &[
                (parameters::PEDAL_SUSTAIN, 10.0),
                (parameters::PEDAL_MIX, 80.0),
            ],
        );
        let studio = effect(
            Processor::Compressor,
            &[
                (parameters::COMPRESSOR_TYPE, parameters::STUDIO),
                (parameters::COMPRESSOR_THRESHOLD, -45.0),
                (parameters::COMPRESSOR_RATIO, 8.0),
                (parameters::COMPRESSOR_ATTACK, 2.0),
                (parameters::COMPRESSOR_RELEASE, 1000.0),
                (parameters::COMPRESSOR_OUTPUT_GAIN, 23.625),
                (parameters::COMPRESSOR_MIX, 80.0),
            ],
        );
        let input = sine(8192);
        let heard =
            |node: &Node| render_input(&engine, &Chain::new(vec![node.clone()]).unwrap(), &input);
        let (from_pedal, from_studio) = (heard(&pedal), heard(&studio));
        let dry = rms(&input[4096..]);
        assert!(
            (rms(&from_pedal[4096..]) - dry).abs() > 0.01,
            "the pedal compressor changes the sound"
        );
        let apart = from_pedal
            .iter()
            .zip(&from_studio)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(apart < 1e-4, "the two types apart by {apart}");
        // The same Pedal settings left under a Studio type play Studio's own values instead.
        let mut switched = pedal.clone();
        let kind = parameters::find(&switched, parameters::COMPRESSOR_TYPE).unwrap();
        switched.parameters.set(kind, parameters::STUDIO);
        let other = heard(&switched);
        let apart = from_pedal
            .iter()
            .zip(&other)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(
            apart > 1e-3,
            "Studio's defaults sound apart by only {apart}"
        );
    }

    /// Rings `ringing` with a click, then publishes it again with a gain block behind it, as
    /// adding a block does, and gives the level of what still rings 85 to 170 ms later.
    fn tail_after_a_change(engine: &Engine, ringing: Node) -> f64 {
        let before = Chain::new(vec![ringing.clone()]).unwrap();
        render_input(engine, &before, &click(256, 2048));
        let after = Chain::new(vec![ringing, Node::block_of(Processor::Gain, "Gain")]).unwrap();
        engine.publish(&after).unwrap();
        engine.let_in().unwrap();
        let output = engine.process(&vec![0.0; 8192]).unwrap();
        rms(&output[4096..])
    }

    #[test]
    fn a_delays_tail_survives_a_change_to_the_chain() {
        // A long echo, so that it rings after the chain changed. A delay started afresh would
        // be silent here: its input is.
        let delay = effect(
            Processor::Delay,
            &[
                ("delay.time.ms", 150.0),
                ("delay.feedback.percent", 80.0),
                ("delay.mix.percent", 100.0),
            ],
        );
        let engine = engine!();
        let tail = tail_after_a_change(&engine, delay);
        assert!(tail > 1e-3, "the repeats went on: {tail}");
    }

    #[test]
    fn a_reverbs_tail_survives_a_change_to_the_chain() {
        let reverb = effect(
            Processor::Reverb,
            &[
                ("reverb.decay.percent", 95.0),
                ("reverb.mix.percent", 100.0),
            ],
        );
        let engine = engine!();
        let tail = tail_after_a_change(&engine, reverb);
        assert!(tail > 1e-5, "the reverb went on: {tail}");
    }

    fn response(path: &Path) -> ImpulseResponseAsset {
        crate::ir_file::inspect(path).unwrap()
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("namplivi-ir-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_block_with_an_impulse_response_sends_it_and_enables_it() {
        let ir = ImpulseResponseAsset {
            path: "C:\\Baffles\\v30.wav".into(),
            sha256: "cd".repeat(32),
            sample_rate: 48_000,
            channels: 2,
            frames: 4800,
            cabinet: true,
        };
        let mut amp = Node::block("amp");
        amp.impulse_response = Some(ir);
        let cab = Node::block("cab");
        let chain = Chain::new(vec![amp.clone(), cab.clone()]).unwrap();
        let plan: Value = serde_json::from_str(&plan_json(&chain)).unwrap();
        assert_eq!(
            plan[0]["impulseResponse"],
            json!({
                "path": "C:\\Baffles\\v30.wav", "sha256": "cd".repeat(32),
                "sampleRate": 48000, "channels": 2, "frames": 4800, "cabinet": true
            })
        );
        assert_eq!(plan[0]["parameters"]["nam.ir.enabled"], json!(1.0));
        assert_eq!(plan[1]["impulseResponse"], Value::Null);
        assert_eq!(plan[1]["parameters"].get("nam.ir.enabled"), None);
        // A value changed afterwards keeps the response playing: the snapshot enables it too.
        let gain = parameters::find(&amp, parameters::OUTPUT_GAIN).unwrap();
        amp.parameters.set(gain, 6.0);
        let changed = Chain::new(vec![amp.clone(), cab.clone()]).unwrap();
        let parameters: Value = serde_json::from_str(&parameters_json(&changed)).unwrap();
        assert_eq!(parameters[0]["id"], json!(amp.id.to_string()));
        assert_eq!(parameters[0]["parameters"]["nam.ir.enabled"], json!(1.0));
        assert_eq!(
            parameters[0]["parameters"]["nam.output.gain.db"],
            json!(6.0)
        );
        assert_eq!(parameters[1]["parameters"].get("nam.ir.enabled"), None);
    }

    #[test]
    fn a_convolution_block_is_sent_as_processor_7_with_its_response_and_settings() {
        let ir = ImpulseResponseAsset {
            path: "D:/Rooms/small.wav".into(),
            sha256: "ef".repeat(32),
            sample_rate: 44_100,
            channels: 2,
            frames: 4410,
            cabinet: true,
        };
        let room = effect_on(
            Node::convolution("small", ir),
            &[
                (parameters::CONVOLUTION_LEVEL, -3.5),
                (parameters::CONVOLUTION_MIX, 30.0),
            ],
        );
        let chain = Chain::new(vec![room]).unwrap();
        let plan: Value = serde_json::from_str(&plan_json(&chain)).unwrap();
        assert_eq!(plan[0]["processor"], json!(7));
        assert_eq!(plan[0]["bypassed"], json!(false));
        assert_eq!(plan[0]["model"], Value::Null);
        assert_eq!(
            plan[0]["impulseResponse"],
            json!({
                "path": "D:/Rooms/small.wav", "sha256": "ef".repeat(32),
                "sampleRate": 44100, "channels": 2, "frames": 4410, "cabinet": true
            })
        );
        // Its own settings only: the NAM block's switch of its response is not one of them.
        assert_eq!(
            plan[0]["parameters"],
            json!({ "convolution.level.db": -3.5, "convolution.mix.percent": 30.0 })
        );
    }

    #[test]
    fn a_padded_cabinet_is_sent_as_a_cabinet_and_a_short_room_as_a_room() {
        let dir = scratch("decision");
        // A cabinet's tap, then silence up to 731 ms; a room of 400 ms, its energy spread evenly.
        let mut padded = vec![0i16; 35_088];
        padded[0] = 20_000;
        let spread: Vec<i16> = (0..19_200)
            .map(|i| if i % 2 == 0 { 3000 } else { -3000 })
            .collect();
        for (file, samples, cabinet) in [
            ("padded.wav", padded, true),
            ("short room.wav", spread, false),
        ] {
            let path = dir.join(file);
            std::fs::write(&path, crate::ir_file::wav(48_000, &samples)).unwrap();
            let ir = response(&path);
            let mut amp = Node::block("amp");
            amp.impulse_response = Some(ir.clone());
            let chain = Chain::new(vec![amp, Node::convolution("room", ir)]).unwrap();
            let plan: Value = serde_json::from_str(&plan_json(&chain)).unwrap();
            for node in [&plan[0], &plan[1]] {
                assert_eq!(node["impulseResponse"]["cabinet"], json!(cabinet), "{file}");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_convolution_block_plays_its_file_as_a_nam_block_plays_it() {
        let dir = scratch("convolution");
        let half = dir.join("half.wav");
        std::fs::write(&half, crate::ir_file::wav(48_000, &[16_384])).unwrap();
        let engine = engine!();
        let amp = block(&fixture("fir.nam"), None);
        let mut cab = amp.clone();
        cab.impulse_response = Some(response(&half));
        let on_nam = render(&engine, &Chain::new(vec![cab]).unwrap()).unwrap();
        let room = Node::convolution("half", response(&half));
        let on_convolution = render(&engine, &Chain::new(vec![amp, room]).unwrap()).unwrap();
        let largest = on_nam
            .iter()
            .zip(&on_convolution)
            .map(|(a, b)| (a - b).abs())
            .fold(0f32, f32::max);
        assert!(level(&on_nam) > 0.0);
        assert!(largest < 1e-6, "differs by {largest}");
        assert_eq!(engine.poll().unwrap().fault_count(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The root mean square of the steady part of a render.
    fn level(output: &[f32]) -> f32 {
        let tail = &output[4096..];
        (tail.iter().map(|s| s * s).sum::<f32>() / tail.len() as f32).sqrt()
    }

    #[test]
    fn a_test_impulse_response_changes_the_render_and_without_it_the_render_is_the_one_before() {
        let dir = scratch("render");
        // A single tap at half scale, played 18 dB below its file as every cabinet is.
        let half = dir.join("half.wav");
        std::fs::write(&half, crate::ir_file::wav(48_000, &[16_384])).unwrap();
        let engine = engine!();
        let amp = block(&fixture("fir.nam"), None);
        let dry = render(&engine, &Chain::new(vec![amp.clone()]).unwrap()).unwrap();
        let mut cab = amp.clone();
        cab.impulse_response = Some(response(&half));
        let wet = render(&engine, &Chain::new(vec![cab]).unwrap()).unwrap();
        assert!(wet.iter().all(|s| s.is_finite()));
        let ratio = level(&wet) / level(&dry);
        let expected = 0.5 * 10f32.powf(-18.0 / 20.0);
        assert!(
            (ratio - expected).abs() < 0.02 * expected,
            "level ratio {ratio}"
        );
        let again = render(&engine, &Chain::new(vec![amp]).unwrap()).unwrap();
        let largest = dry
            .iter()
            .zip(&again)
            .map(|(a, b)| (a - b).abs())
            .fold(0f32, f32::max);
        assert!(largest < 1e-6, "differs by {largest}");
        assert_eq!(engine.poll().unwrap().fault_count(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_impulse_response_still_plays_after_a_value_reaches_the_engine_in_place() {
        let dir = scratch("in-place");
        let half = dir.join("half.wav");
        std::fs::write(&half, crate::ir_file::wav(48_000, &[16_384])).unwrap();
        let engine = engine!();
        let amp = block(&fixture("fir.nam"), None);
        let dry = render(&engine, &Chain::new(vec![amp.clone()]).unwrap()).unwrap();
        let mut cab = amp;
        cab.impulse_response = Some(response(&half));
        render(&engine, &Chain::new(vec![cab.clone()]).unwrap()).unwrap();
        let gain = parameters::find(&cab, parameters::OUTPUT_GAIN).unwrap();
        cab.parameters.set(gain, 6.0);
        assert_eq!(
            engine.update_parameters(&Chain::new(vec![cab]).unwrap()),
            Ok(true)
        );
        let input = sine(8192);
        // The engine smooths the change: the second buffer is past it.
        engine.process(&input).unwrap();
        let after = engine.process(&input).unwrap();
        // Half by the response, 18 dB down as every cabinet, twice by the 6 dB: not twice that.
        let ratio = rms(&after[4096..]) / rms(&dry[4096..]);
        let expected = 0.5 * 10f64.powf((6.0 - 18.0) / 20.0);
        assert!((ratio - expected).abs() < 0.02 * expected, "ratio {ratio}");
        assert_eq!(engine.poll().unwrap().fault_count(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_engine_plays_each_response_cut_at_the_frame_the_core_cuts_it() {
        let dir = scratch("cut");
        // The engine refuses a response whose frames differ from those its file decodes to.
        let ending = |rate: u32, length: usize, last: usize| {
            let mut samples = vec![0i16; length];
            samples[0] = 20_000;
            samples[last - 1] = 1;
            crate::ir_file::wav(rate, &samples)
        };
        let engine = engine!();
        for (file, bytes, frames) in [
            (
                "3 s of 20.wav",
                ending(48_000, 20 * 48_000, 3 * 48_000),
                144_000,
            ),
            (
                "20 s of 25.wav",
                ending(8000, 25 * 8000, 20 * 8000),
                160_000,
            ),
            ("step.wav", ending(48_000, 4800, 101), 101),
            ("silent.wav", crate::ir_file::wav(48_000, &[0; 4800]), 1),
        ] {
            let path = dir.join(file);
            std::fs::write(&path, bytes).unwrap();
            let ir = response(&path);
            assert_eq!(ir.frames, frames, "{file}");
            let chain = Chain::new(vec![Node::convolution("room", ir)]).unwrap();
            let output = render(&engine, &chain).unwrap_or_else(|_| panic!("{file}"));
            assert!(output.iter().all(|s| s.is_finite()), "{file}");
        }
        assert_eq!(engine.poll().unwrap().fault_count(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_impulse_response_changed_since_it_was_chosen_is_refused() {
        let dir = scratch("changed");
        let path = dir.join("cab.wav");
        std::fs::write(&path, crate::ir_file::wav(48_000, &[16_384])).unwrap();
        let mut cab = block(&fixture("fir.nam"), None);
        cab.impulse_response = Some(response(&path));
        std::fs::write(&path, crate::ir_file::wav(48_000, &[8192])).unwrap();
        let engine = engine!();
        let Err(Failure::Error(error)) = render(&engine, &Chain::new(vec![cab]).unwrap()) else {
            panic!("a file changed since it was chosen")
        };
        assert!(error.contains("The IR file has changed"), "{error}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_chain_with_a_fixture_model_renders_a_finite_signal_that_is_not_silence() {
        let engine = engine!();
        let chain = Chain::new(vec![block(&fixture("fir.nam"), None)]).unwrap();
        let output = render(&engine, &chain).unwrap();
        assert!(output.iter().all(|s| s.is_finite()));
        let peak = output[4096..].iter().fold(0f32, |m, s| m.max(s.abs()));
        assert!(peak > 0.01, "peak {peak}");
        assert_eq!(engine.poll().unwrap().fault_count(), 0);
    }

    #[test]
    fn the_engine_has_every_setting_a_nam_block_offers() {
        let engine = engine!();
        // NAMPLIVI_FEATURE_NAM_TONE_STACK and NAMPLIVI_FEATURE_NAM_OUTPUT.
        assert_eq!(engine.features() & (4 | 16), 4 | 16);
    }

    #[test]
    fn a_container_plays_the_size_its_block_names_and_the_plan_says_which() {
        let engine = engine!();
        // The fixture's sizes are gains: 0.25 for the reduced one, 0.5 for the largest.
        let info = crate::nam_file::inspect(&fixture("container.nam")).unwrap();
        let consents = namplivi_core::model::Consents::default();
        let sized = |size: usize| {
            let namplivi_core::model::Admission::Admitted(asset) =
                info.at_size(size).unwrap().admit(&consents)
            else {
                panic!("a 48 kHz container")
            };
            let mut block = Node::block("amp");
            block.model = Some(asset);
            Chain::new(vec![block]).unwrap()
        };
        let peak = |chain: &Chain| {
            let output = render(&engine, chain).unwrap();
            assert!(output.iter().all(|s| s.is_finite()));
            output[4096..].iter().fold(0f32, |m, s| m.max(s.abs()))
        };
        let reduced = sized(0);
        let plan: Value = serde_json::from_str(&plan_json(&reduced)).unwrap();
        assert_eq!(plan[0]["model"]["submodel"], json!(0));
        let largest = sized(1);
        let plan: Value = serde_json::from_str(&plan_json(&largest)).unwrap();
        assert_eq!(plan[0]["model"]["submodel"], json!(1));
        let (quiet, loud) = (peak(&reduced), peak(&largest));
        let input = sine(8192)[4096..].iter().fold(0f32, |m, s| m.max(s.abs()));
        assert!((quiet - 0.25 * input).abs() < 1e-4, "{quiet} for {input}");
        assert!((loud - 0.5 * input).abs() < 1e-4, "{loud} for {input}");
        assert_eq!(engine.poll().unwrap().fault_count(), 0);
    }

    /// A section of two lanes, each holding a block that lets the sound through, the lanes'
    /// settings changed by `set` (lane index, setting, value).
    fn two_lanes(set: &[(usize, &str, f64)]) -> Chain {
        let mut lanes = vec![
            Node::lane("A", vec![Node::block("a")]),
            Node::lane("B", vec![Node::block("b")]),
        ];
        for &(index, id, value) in set {
            let lane = &mut lanes[index];
            let descriptor = parameters::find(lane, id).unwrap();
            lane.parameters.set(descriptor, value);
        }
        Chain::new(vec![Node::section("par", lanes)]).unwrap()
    }

    /// -6.0206 dB: half the amplitude, to the fourth decimal.
    const HALF_DB: f64 = -6.0206;

    /// Checks that `output` is `expected(input, i)` past the adapter latency and the ramp,
    /// `i` already moved back by the adapter latency.
    fn assert_renders(output: &[f32], expected: impl Fn(&[f32], usize) -> f32) {
        let input = sine(output.len());
        assert!(output.iter().all(|s| s.is_finite()));
        for (i, sample) in output.iter().enumerate().skip(2048) {
            let want = expected(&input, i - BLOCK as usize);
            assert!(
                (sample - want).abs() < 1e-4,
                "sample {i}: {sample} for {want}"
            );
        }
    }

    #[test]
    fn two_lanes_render_the_sum_of_their_sounds_each_at_its_gain_and_aligned() {
        let engine = engine!();
        let output = render(&engine, &two_lanes(&[])).unwrap();
        assert_renders(&output, |x, i| 2.0 * x[i]);
        let output = render(&engine, &two_lanes(&[(1, parameters::GAIN, HALF_DB)])).unwrap();
        assert_renders(&output, |x, i| 1.5 * x[i]);
        assert_eq!(engine.poll().unwrap().fault_count(), 0);
    }

    #[test]
    fn a_muted_lane_is_silent_and_a_soloed_lane_silences_the_others() {
        let engine = engine!();
        let muted = two_lanes(&[(0, parameters::MUTE, 1.0), (1, parameters::GAIN, HALF_DB)]);
        assert_renders(&render(&engine, &muted).unwrap(), |x, i| 0.5 * x[i]);
        let soloed = two_lanes(&[(1, parameters::SOLO, 1.0), (1, parameters::GAIN, HALF_DB)]);
        assert_renders(&render(&engine, &soloed).unwrap(), |x, i| 0.5 * x[i]);
        // A lane of opposite polarity cancels its twin.
        let inverted = two_lanes(&[(1, parameters::INVERT, 1.0)]);
        assert_renders(&render(&engine, &inverted).unwrap(), |_, _| 0.0);
    }

    #[test]
    fn the_balance_sends_each_lane_to_its_side() {
        let engine = engine!();
        let chain = two_lanes(&[
            (0, parameters::PAN, 1.0),
            (1, parameters::PAN, -1.0),
            (1, parameters::GAIN, HALF_DB),
        ]);
        engine.offline(RATE, BLOCK).unwrap();
        engine.publish(&chain).unwrap();
        engine.let_in().unwrap();
        let (left, right) = engine.process_stereo(&sine(8192)).unwrap();
        // Lane A fully right; lane B, at half, fully left.
        assert_renders(&left, |x, i| 0.5 * x[i]);
        assert_renders(&right, |x, i| x[i]);
    }

    #[test]
    fn a_lane_delay_comes_on_top_of_the_aligned_lanes() {
        let engine = engine!();
        // 1 ms at 48 kHz: 48 frames.
        let chain = two_lanes(&[(1, parameters::LANE_DELAY, 1.0)]);
        let plan: Value = serde_json::from_str(&plan_json(&chain)).unwrap();
        assert_eq!(plan[0]["parameters"]["parallel.compensate"], json!(1.0));
        let output = render(&engine, &chain).unwrap();
        assert_renders(&output, |x, i| x[i] + x[i - 48]);
    }

    #[test]
    fn a_block_without_a_model_lets_the_sound_through() {
        let engine = engine!();
        let chain = Chain::new(vec![Node::block("dummy")]).unwrap();
        let output = render(&engine, &chain).unwrap();
        let input = sine(8192);
        let block = BLOCK as usize;
        let i = 6000;
        assert!((output[i] - input[i - block]).abs() < 1e-6);
    }

    #[test]
    fn a_model_of_another_rate_is_refused_with_the_engines_words() {
        let engine = engine!();
        let chain = Chain::new(vec![block(&fixture("44100.nam"), None)]).unwrap();
        let Err(Failure::Error(error)) = render(&engine, &chain) else {
            panic!("a 44.1 kHz model at 48 kHz")
        };
        assert!(error.contains("Incompatible NAM sample rate"), "{error}");
    }

    #[test]
    fn an_unknown_rate_plays_only_with_the_users_consent_at_this_rate() {
        let engine = engine!();
        let refused = Chain::new(vec![block(&fixture("unknown-rate.nam"), None)]).unwrap();
        let Err(Failure::Error(error)) = render(&engine, &refused) else {
            panic!("no consent")
        };
        assert!(error.contains("Unknown NAM sample rate"), "{error}");
        let other = Chain::new(vec![block(&fixture("unknown-rate.nam"), Some(44_100))]).unwrap();
        assert!(render(&engine, &other).is_err());
        let agreed = Chain::new(vec![block(&fixture("unknown-rate.nam"), Some(48_000))]).unwrap();
        let output = render(&engine, &agreed).unwrap();
        assert!(output.iter().all(|s| s.is_finite()));
    }

    #[test]
    fn the_nam_loaders_warnings_reach_the_capture_of_standard_error() {
        static LINES: Mutex<Vec<String>> = Mutex::new(Vec::new());
        platform::capture_crt_stderr(|line| lock_lines(&LINES).push(line)).unwrap();
        fn lock_lines(lines: &Mutex<Vec<String>>) -> std::sync::MutexGuard<'_, Vec<String>> {
            lines.lock().unwrap_or_else(|p| p.into_inner())
        }
        // A version newer than NAM Core's latest fully supported one: it warns and goes on.
        let text = std::fs::read_to_string(fixture("fir.nam")).unwrap();
        let mut model: Value = serde_json::from_str(&text).unwrap();
        model["version"] = json!("0.7.9");
        let path =
            std::env::temp_dir().join(format!("namplivi-partial-{}.nam", std::process::id()));
        std::fs::write(&path, model.to_string()).unwrap();
        let engine = engine!();
        render(&engine, &Chain::new(vec![block(&path, None)]).unwrap()).unwrap();
        let _ = std::fs::remove_file(&path);
        let start = std::time::Instant::now();
        while !lock_lines(&LINES)
            .iter()
            .any(|l| l.contains("partially-supported version 0.7.9"))
        {
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "{:?}",
                lock_lines(&LINES)
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn an_empty_chain_renders_its_input_after_the_adapter_latency() {
        let engine = engine!();
        engine.offline(RATE, BLOCK).unwrap();
        engine.publish(&Chain::empty()).unwrap();
        engine.let_in().unwrap();
        let input = sine(8192);
        let output = engine.process(&input).unwrap();
        assert!(output.iter().all(|s| s.is_finite()));
        let block = BLOCK as usize;
        assert!(output[..block].iter().all(|&s| s == 0.0), "nothing early");
        for i in block + RAMP..input.len() {
            assert!(
                (output[i] - input[i - block]).abs() < 1e-6,
                "sample {i}: {} for {}",
                output[i],
                input[i - block]
            );
        }
        let telemetry = engine.poll().unwrap();
        assert_eq!(telemetry.adapter_latency, BLOCK);
        assert_eq!(telemetry.block_frames, BLOCK);
        assert_eq!(telemetry.fault_count(), 0);
    }

    /// The largest jump between two samples of `output`.
    fn largest_step(output: &[f32]) -> f32 {
        output
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0, f32::max)
    }

    #[test]
    fn the_sound_comes_in_and_goes_out_by_a_short_ramp() {
        let engine = engine!();
        engine.offline(RATE, BLOCK).unwrap();
        engine.publish(&Chain::empty()).unwrap();
        // A steady 0.2 that would click at once without a ramp.
        let level = vec![0.2f32; 4096];
        engine.process(&level).unwrap();
        engine.let_in().unwrap();
        let coming_in = engine.process(&level).unwrap();
        assert!(coming_in[0] < 0.01, "{}", coming_in[0]);
        assert!((coming_in[4095] - 0.2).abs() < 1e-6);
        // 0.2 over 240 samples: under a thousandth per sample.
        assert!(
            largest_step(&coming_in) < 0.001,
            "{}",
            largest_step(&coming_in)
        );

        engine.fade_out().unwrap();
        let going_out = engine.process(&level).unwrap();
        assert!(
            largest_step(&going_out) < 0.001,
            "{}",
            largest_step(&going_out)
        );
        assert!(going_out[RAMP..].iter().all(|&s| s == 0.0));

        // The emergency cut does not wait.
        engine.let_in().unwrap();
        engine.process(&level).unwrap();
        engine.cut().unwrap();
        assert!(engine.process(&level).unwrap().iter().all(|&s| s == 0.0));
    }

    #[test]
    fn after_the_emergency_mute_the_next_block_is_exactly_silent_until_a_newer_resume() {
        let engine = engine!();
        engine.offline(RATE, BLOCK).unwrap();
        engine.publish(&Chain::empty()).unwrap();
        assert!(engine.let_in_for(1).unwrap());
        let level = vec![0.2f32; 4096];
        let playing = engine.process(&level).unwrap();
        assert!((playing[4095] - 0.2).abs() < 1e-6);

        engine.emergency_cut(1).unwrap();
        let block = BLOCK as usize;
        let cut = engine.process(&level[..block]).unwrap();
        assert!(cut.iter().all(|&s| s == 0.0), "{cut:?}");
        // A start of the muted generation, still in flight, cannot let the sound back in;
        // nor does publishing the chain again.
        assert!(!engine.let_in_for(1).unwrap());
        engine.publish(&Chain::empty()).unwrap();
        assert!(engine.process(&level).unwrap().iter().all(|&s| s == 0.0));

        // An explicit resume comes with a newer generation.
        assert!(engine.let_in_for(2).unwrap());
        let resumed = engine.process(&level).unwrap();
        assert!((resumed[4095] - 0.2).abs() < 1e-6);
    }

    #[test]
    fn the_configuration_is_sent_as_the_engine_reads_an_asio_driver() {
        let chosen = AudioConfiguration {
            driver: "Pilote \"1\"\\USB".into(),
            sample_rate: Some(44_100),
            requested_frames: Some(256),
            input_channel: 1,
            output_left: 2,
            output_right: 3,
            wasapi_output: None,
            input_device: None,
        };
        let sent = |configuration: &AudioConfiguration| -> Value {
            serde_json::from_str(&configuration_json(configuration)).unwrap()
        };
        assert_eq!(
            sent(&chosen),
            serde_json::json!({
                "driver": "Pilote \"1\"\\USB",
                "sampleRate": 44100,
                "requestedFrames": 256,
                "inputChannel": 1,
                "outputLeft": 2,
                "outputRight": 3
            })
        );
        // The driver's own rate and size are asked for by 0.
        let asio = AudioConfiguration {
            output_left: 1,
            output_right: 0,
            ..AudioConfiguration::first_launch(&["FlexASIO".into()], &["FlexASIO".into()])
        };
        assert_eq!(
            sent(&asio),
            serde_json::json!({
                "driver": "FlexASIO",
                "sampleRate": 0,
                "requestedFrames": 0,
                "inputChannel": 0,
                "outputLeft": 1,
                "outputRight": 0
            })
        );
        // macOS: an input device apart from the output one.
        let two = AudioConfiguration::first_launch(
            &["MacBook Pro Speakers".into()],
            &["MacBook Pro Microphone".into()],
        );
        assert_eq!(
            sent(&two)["inputDevice"],
            serde_json::json!("MacBook Pro Microphone")
        );
        // A WASAPI endpoint instead of the driver's outputs, by its name.
        let separate = AudioConfiguration {
            wasapi_output: Some("Casque de test (Exemple USB)".into()),
            ..asio
        };
        assert_eq!(
            sent(&separate)["output"],
            serde_json::json!("Casque de test (Exemple USB)")
        );
        assert_eq!(
            parse_wasapi_outputs(r#"{"outputs":["Casque de test (Exemple USB)","Speakers"]}"#),
            Ok(vec![
                "Casque de test (Exemple USB)".to_string(),
                "Speakers".to_string()
            ])
        );
    }

    #[test]
    fn the_device_list_is_read_as_the_engine_writes_it() {
        assert_eq!(
            parse_asio_drivers(
                r#"{"drivers":[{"name":"FlexASIO","inputs":["IN 0 FL (Front Left)","IN 1 FR (Front Right)"],
                "outputs":["OUT 0 FL (Front Left)","OUT 1 FR (Front Right)"],"sampleRates":[44100.0,48000.0,96000.0],
                "bufferSizes":[48,64,960],"currentRate":48000.0,"preferredFrames":960,"error":""},
                {"name":"SSL ASIO Driver 1","inputs":[],"outputs":[],"sampleRates":[],"bufferSizes":[],
                "currentRate":0.0,"preferredFrames":0,"error":"No device is connected to the PC."}]}"#
            ),
            Ok(vec![
                AsioDriver {
                    name: "FlexASIO".into(),
                    inputs: vec![
                        "IN 0 FL (Front Left)".into(),
                        "IN 1 FR (Front Right)".into()
                    ],
                    outputs: vec![
                        "OUT 0 FL (Front Left)".into(),
                        "OUT 1 FR (Front Right)".into()
                    ],
                    sample_rates: vec![44_100, 48_000, 96_000],
                    buffer_sizes: vec![48, 64, 960],
                    current_rate: 48_000,
                    preferred_frames: 960,
                    error: String::new(),
                },
                AsioDriver {
                    name: "SSL ASIO Driver 1".into(),
                    error: "No device is connected to the PC.".into(),
                    ..AsioDriver::default()
                },
            ])
        );
        assert!(parse_asio_drivers(r#"{"drivers":[{"name":"x"}]}"#).is_err());
        assert!(
            parse_asio_drivers(
                r#"{"drivers":[{"name":"x","inputs":[],"outputs":[],"sampleRates":[44100.5],
                "bufferSizes":[],"currentRate":0,"preferredFrames":0,"error":""}]}"#
            )
            .is_err()
        );
        // The real list, whatever this machine has, read once on the worker.
        let engine = engine!();
        let worker = Worker::start(engine.clone());
        let devices = worker
            .lister()
            .list()
            .recv_timeout(Duration::from_secs(10))
            .unwrap()
            .unwrap();
        if devices == Devices::default() {
            eprintln!("skipped: this machine has no ASIO driver");
        }
        drop(engine);
        assert!(worker.shut_down(Duration::from_secs(10)));
    }

    #[test]
    fn the_worker_lists_the_devices_on_its_own_thread_as_the_system_has_them() {
        let engine = engine!();
        let worker = Worker::start(engine.clone());
        let listed = worker
            .lister()
            .list()
            .recv_timeout(Duration::from_secs(10))
            .unwrap()
            .unwrap();
        if listed == Devices::default() {
            eprintln!("skipped: this machine has no ASIO driver");
        }
        // Every ASIO driver of the system's list, each loaded or said why not, on the worker's
        // single-threaded apartment; on macOS, every device that plays, and every one that
        // records, as the system lists them without the engine.
        let (device_feature, other) = match platform::current() {
            Platform::Windows => (FEATURE_ASIO, FEATURE_COREAUDIO),
            Platform::Mac => (FEATURE_COREAUDIO, FEATURE_ASIO),
        };
        assert_eq!(engine.features() & (device_feature | other), device_feature);
        let names = |devices: Vec<&AsioDriver>| -> Vec<String> {
            devices.into_iter().map(|d| d.name.clone()).collect()
        };
        let system = platform::current();
        assert_eq!(
            names(devices::output_devices(system, &listed.drivers)),
            platform::asio_drivers()
        );
        assert_eq!(
            names(devices::input_devices(system, &listed.drivers)),
            platform::recording_devices()
        );
        for driver in &listed.drivers {
            assert!(
                !driver.error.is_empty() || !driver.outputs.is_empty() || !driver.inputs.is_empty(),
                "{driver:?}"
            );
            assert_ne!(driver.error, "No such device", "{driver:?}");
        }
        drop(engine);
        assert!(worker.shut_down(Duration::from_secs(10)));
    }

    #[test]
    #[ignore = "opens this machine's first ASIO driver that loads, its output kept cut: \
                cargo test -p namplivi --bin namplivi -- --ignored"]
    fn the_worker_starts_and_stops_a_real_device() {
        let engine = engine!();
        let worker = Worker::start(engine.clone());
        let listed = worker
            .lister()
            .list()
            .recv_timeout(Duration::from_secs(10))
            .unwrap()
            .unwrap();
        let Some(driver) = listed.drivers.into_iter().find(|d| d.error.is_empty()) else {
            eprintln!("skipped: this machine has no ASIO driver that loads");
            drop(engine);
            assert!(worker.shut_down(Duration::from_secs(10)));
            return;
        };
        // The sound is never let in: the driver's input would reach its output.
        worker.submit(Job::Open {
            generation: 1,
            configuration: AudioConfiguration::first_launch(
                std::slice::from_ref(&driver.name),
                std::slice::from_ref(&driver.name),
            ),
            chain: Chain::empty(),
            let_in: false,
        });
        let started = reply(&worker);
        assert!(
            matches!(started, Reply::Started { generation: 1, .. }),
            "{started:?}"
        );
        // A configuration applied while the device is open opens it again.
        worker.submit(Job::Open {
            generation: 2,
            configuration: AudioConfiguration::first_launch(
                std::slice::from_ref(&driver.name),
                std::slice::from_ref(&driver.name),
            ),
            chain: Chain::empty(),
            let_in: false,
        });
        let reopened = reply(&worker);
        assert!(
            matches!(reopened, Reply::Started { generation: 2, .. }),
            "{reopened:?}"
        );
        worker.submit(Job::Stop { generation: 3 });
        assert_eq!(reply(&worker), Reply::Stopped { generation: 3 });
        drop(engine);
        assert!(worker.shut_down(Duration::from_secs(5)));
    }

    #[test]
    #[ignore = "macOS: opens a device that only records, such as the built-in microphone, and \
                another that plays, its output kept cut; asks for the microphone: \
                cargo test -p namplivi --bin namplivi -- --ignored two_devices"]
    fn the_worker_plays_through_an_input_device_and_another_output_device_two_devices() {
        let engine = engine!();
        let worker = Worker::start(engine.clone());
        let listed = worker
            .lister()
            .list()
            .recv_timeout(Duration::from_secs(10))
            .unwrap()
            .unwrap();
        let system = platform::current();
        let inputs = devices::input_devices(system, &listed.drivers);
        let outputs = devices::output_devices(system, &listed.drivers);
        let input = inputs.iter().find(|d| d.outputs.is_empty());
        let (Some(input), Some(output)) = (input, outputs.first()) else {
            eprintln!("skipped: no device that only records, or none that plays");
            drop(engine);
            assert!(worker.shut_down(Duration::from_secs(10)));
            return;
        };
        let configuration = AudioConfiguration::first_launch(
            std::slice::from_ref(&output.name),
            std::slice::from_ref(&input.name),
        );
        assert_eq!(
            configuration.input_device.as_deref(),
            Some(input.name.as_str())
        );
        // The sound is never let in.
        worker.submit(Job::Open {
            generation: 1,
            configuration,
            chain: Chain::empty(),
            let_in: false,
        });
        let started = reply(&worker);
        assert!(
            matches!(started, Reply::Started { generation: 1, .. }),
            "{started:?}"
        );
        // The callbacks run: the two devices joined play.
        let before = engine.poll().unwrap();
        std::thread::sleep(Duration::from_millis(500));
        let after = engine.poll().unwrap();
        assert!(after.callbacks > before.callbacks, "{before:?} {after:?}");
        assert_eq!(after.muted, 1);
        eprintln!(
            "two devices: {} in, {} out, rate {} Hz, period {}, input latency {}, output latency {}",
            input.name,
            output.name,
            after.sample_rate,
            after.effective_frames,
            after.input_latency,
            after.output_latency
        );
        worker.submit(Job::Stop { generation: 2 });
        assert_eq!(reply(&worker), Reply::Stopped { generation: 2 });
        drop(engine);
        assert!(worker.shut_down(Duration::from_secs(5)));
    }

    /// The worker's next reply, within 5 seconds.
    fn reply(worker: &Worker) -> Reply {
        for _ in 0..500 {
            if let Some(reply) = worker.try_reply() {
                return reply;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("no reply from the worker");
    }

    #[test]
    fn a_stop_fades_the_sound_out_at_once_while_the_worker_is_kept_by_a_panel() {
        let engine = engine!();
        engine.offline(RATE, BLOCK).unwrap();
        engine.publish(&Chain::empty()).unwrap();
        engine.let_in().unwrap();
        assert_eq!(engine.poll().unwrap().muted, 0);
        let worker = Worker::start(engine.clone());
        let (release, held) = mpsc::channel();
        worker.submit(Job::Hold(held));
        worker.submit(Job::Stop { generation: 1 });
        // The worker has not reached the stop: the sound fades all the same.
        assert_ne!(engine.poll().unwrap().muted, 0);
        assert_eq!(worker.try_reply(), None);
        release.send(()).unwrap();
        assert_eq!(reply(&worker), Reply::Stopped { generation: 1 });
        drop(engine);
        assert!(worker.shut_down(Duration::from_secs(5)));
    }

    #[test]
    fn a_reload_that_replaces_one_under_the_emergency_mute_keeps_the_output_cut() {
        let engine = engine!();
        engine.offline(RATE, BLOCK).unwrap();
        engine.publish(&Chain::empty()).unwrap();
        assert!(engine.let_in_for(1).unwrap());
        let level = vec![0.2f32; 4096];
        let worker = Worker::start(engine.clone());
        // A reload under generation 2 is in flight when the mute comes; a chain edit replaces it
        // with generation 3, which the mute's generation does not cover.
        let (release, held) = mpsc::channel();
        worker.submit(Job::Hold(held));
        worker.submit(Job::Resume {
            generation: 2,
            chain: Chain::empty(),
            let_in: true,
        });
        engine.emergency_cut(2).unwrap();
        worker.submit(Job::Resume {
            generation: 3,
            chain: Chain::empty(),
            let_in: false,
        });
        release.send(()).unwrap();
        assert!(matches!(
            reply(&worker),
            Reply::Cancelled { generation: 2, .. }
        ));
        assert!(matches!(
            reply(&worker),
            Reply::Started { generation: 3, .. }
        ));
        assert!(engine.process(&level).unwrap().iter().all(|&s| s == 0.0));
        // The explicit resume lets the sound in with the chain loaded.
        worker.submit(Job::Resume {
            generation: 4,
            chain: Chain::empty(),
            let_in: true,
        });
        assert!(matches!(
            reply(&worker),
            Reply::Started { generation: 4, .. }
        ));
        let resumed = engine.process(&level).unwrap();
        assert!((resumed[4095] - 0.2).abs() < 1e-6, "{}", resumed[4095]);
        drop(engine);
        assert!(worker.shut_down(Duration::from_secs(5)));
    }

    #[test]
    fn a_start_that_failed_on_a_device_lost_replies_the_loss_in_the_drivers_words() {
        let lost = DeviceState {
            lost: true,
            reason: "No device is connected to the PC.".into(),
            ..DeviceState::default()
        };
        assert_eq!(
            failure(
                3,
                "audio stopped before the chain was applied".into(),
                Some(lost)
            ),
            Reply::Device(DeviceEvent {
                lost: Some("No device is connected to the PC.".into()),
                ..DeviceEvent::default()
            })
        );
        assert_eq!(
            failure(3, "refused".into(), None),
            Reply::Failed {
                generation: 3,
                error: "refused".into()
            }
        );
    }

    #[test]
    fn the_worker_names_the_configured_asio_driver_absent_and_closes_the_device() {
        let engine = engine!();
        let worker = Worker::start(engine.clone());
        worker.submit(Job::Open {
            generation: 7,
            configuration: AudioConfiguration::first_launch(
                &["No such driver, Namplivi test".into()],
                &[],
            ),
            chain: Chain::empty(),
            let_in: true,
        });
        assert_eq!(
            reply(&worker),
            Reply::DriverAbsent {
                generation: 7,
                driver: "No such driver, Namplivi test".into()
            }
        );
        worker.submit(Job::Stop { generation: 8 });
        assert_eq!(reply(&worker), Reply::Stopped { generation: 8 });
        assert_eq!(engine.poll().unwrap().running, 0);
        drop(engine);
        assert!(worker.shut_down(Duration::from_secs(5)));
    }

    #[test]
    fn what_the_device_did_reaches_the_application_with_the_drivers_words() {
        let state = parse_device_state(
            r#"{"faults":2,"restarts":3,"replans":1,"lost":true,"reason":"No device is connected to the PC."}"#,
        )
        .unwrap();
        assert_eq!(
            state,
            DeviceState {
                faults: 2,
                restarts: 3,
                replans: 1,
                lost: true,
                reason: "No device is connected to the PC.".into(),
                output: None,
            }
        );
        let separate = parse_device_state(
            r#"{"faults":0,"restarts":0,"replans":0,"lost":false,"reason":"","output":{"simulated":false,"name":"Casque de test (Exemple USB)","rate":48000.0,"frames":480,"targetFill":848,"fill":847.6,"correctionPpm":-12.4,"underruns":1,"overruns":0,"pulls":500,"flushes":2,"timeouts":0}}"#,
        )
        .unwrap();
        assert_eq!(
            separate.output,
            Some(OutputState {
                name: "Casque de test (Exemple USB)".into(),
                rate: 48_000,
                frames: 480,
                target_fill: 848,
                fill: 848,
                correction_ppm: -12,
                underruns: 1,
                overruns: 0,
                pulls: 500,
                flushes: 2,
                timeouts: 0,
            })
        );
        let quiet = DeviceState::default();
        assert_eq!(
            device_event(&quiet, &quiet, (48_000, 128), || unreachable!()),
            None
        );
        let event = device_event(&quiet, &state, (48_000, 128), || (44_100, 882)).unwrap();
        assert_eq!(
            event.restarted,
            Some(Restart {
                replan: true,
                before: (48_000, 128),
                after: (44_100, 882),
            })
        );
        assert_eq!(
            event.lost.as_deref(),
            Some("No device is connected to the PC.")
        );
        assert_eq!(event.faults, Some(2));
        // A loss already reported is not reported again.
        assert_eq!(
            device_event(&state, &state, (44_100, 882), || unreachable!()),
            None
        );
    }

    #[test]
    fn a_meter_report_is_read_as_the_engine_writes_it() {
        use namplivi_core::meter::{Availability, MeterReason, MeterState, SourceKind, Tap};
        let report = parse_meter(
            r#"{"requestId":2,"state":4,"reason":1,"configurationRevision":3,"structureRevision":5,
            "parameterSequence":1,"sourceKind":2,"nodeId":"n","modelSha256":null,"sampleRate":44100.0,
            "targetFrames":88200,"firstFrame":null,"framesObserved":10,"taps":[{"tapId":1,"availability":2,
            "channels":[{"count":10,"peak":0.5,"rms":null,"fullScaleCount":1,"nonFiniteCount":2,
            "unpairedNonFiniteCount":3}]}]}"#,
        )
        .unwrap();
        assert_eq!(report.request_id, 2);
        assert_eq!(report.state, MeterState::Cancelled);
        assert_eq!(report.reason, MeterReason::UserCancelled);
        // The plugin's engine, in its host.
        assert_eq!(report.source, SourceKind::Host);
        // Under ASIO, the engine names the driver kind open.
        let asio = parse_meter(
            r#"{"requestId":2,"state":4,"reason":1,"configurationRevision":3,"structureRevision":5,
            "parameterSequence":1,"sourceKind":3,"nodeId":"n","modelSha256":null,"sampleRate":44100.0,
            "targetFrames":88200,"firstFrame":null,"framesObserved":10,"taps":[]}"#,
        )
        .unwrap();
        // The engine's own device: ASIO on Windows, Core Audio on macOS.
        assert_eq!(asio.source, SourceKind::Asio.on(platform::current()));
        assert_eq!(report.node_id.as_deref(), Some("n"));
        assert_eq!(report.model_sha256, None);
        assert_eq!(report.first_frame, None);
        assert_eq!(report.sample_rate, Some(44_100.0));
        assert_eq!(report.taps[0].tap, Tap::NamInput);
        assert_eq!(report.taps[0].availability, Availability::ModelNotPrepared);
        let channel = &report.taps[0].channels[0];
        assert_eq!(
            (
                channel.peak,
                channel.rms,
                channel.full_scale_count,
                channel.non_finite_count,
                channel.unpaired_non_finite_count
            ),
            (Some(0.5), None, 1, 2, 3)
        );
        assert!(parse_meter(r#"{"requestId":2,"state":9}"#).is_err());
    }

    /// The rounded mean delay, in device samples, of band-limited impulses run through an empty
    /// chain at every phase from 0 to 63 against the two rates. A bare one-sample impulse folds
    /// back on its way down to 48 kHz and its peak wanders with its phase; one band-limited to
    /// 20 kHz does not.
    fn measured_delay(engine: &Engine, rate: f64) -> i64 {
        const PHASES: usize = 64;
        const SPACING: usize = 4096;
        const HALF: i64 = 64;
        let pi = std::f64::consts::PI;
        let pulse: Vec<f32> = (-HALF..=HALF)
            .map(|j| {
                let cutoff = 2.0 * 20_000.0 / rate;
                let x = cutoff * j as f64;
                let window = 0.42
                    + 0.5 * (pi * j as f64 / HALF as f64).cos()
                    + 0.08 * (2.0 * pi * j as f64 / HALF as f64).cos();
                let sinc = if j == 0 {
                    1.0
                } else {
                    (pi * x).sin() / (pi * x)
                };
                (0.5 * cutoff * sinc * window) as f32
            })
            .collect();
        let warm = rate as usize;
        let mut input = vec![0f32; warm + PHASES * SPACING + SPACING];
        for k in 0..PHASES {
            let at = warm + k * SPACING + k - HALF as usize;
            input[at..at + pulse.len()].copy_from_slice(&pulse);
        }
        // One call takes a bounded number of frames.
        let output: Vec<f32> = input
            .chunks(1024)
            .flat_map(|chunk| engine.process(chunk).unwrap())
            .collect();
        let mut sum = 0i64;
        for k in 0..PHASES {
            let at = warm + k * SPACING + k;
            let peak = (at..at + SPACING - PHASES)
                .max_by(|a, b| output[*a].abs().total_cmp(&output[*b].abs()))
                .unwrap();
            sum += (peak - at) as i64;
        }
        (sum as f64 / PHASES as f64).round() as i64
    }

    /// Ctrl+I shows the boundary's delay the engine announces: it is the delay an impulse takes
    /// through the engine, less the block adapter's. The adapter delays by one block of 160
    /// chain samples, a whole number of device samples at each rate tried.
    #[test]
    fn the_boundary_delay_the_engine_announces_is_the_one_measured_through_it() {
        let engine = engine!();
        const ADAPTER: u32 = 160;
        for (rate, adapter_at_device_rate) in [(44_100.0, 147), (48_000.0, 160), (96_000.0, 320)] {
            engine.offline(rate, ADAPTER).unwrap();
            engine.publish(&Chain::new(vec![]).unwrap()).unwrap();
            engine.let_in().unwrap();
            let info = engine.rate().unwrap();
            assert_eq!((info.device_rate, info.chain_rate), (rate, 48_000.0));
            assert_eq!(info.boundary_active != 0, rate != 48_000.0, "at {rate} Hz");
            let measured = measured_delay(&engine, rate);
            assert_eq!(i64::from(info.total_latency), measured, "at {rate} Hz");
            assert_eq!(
                i64::from(info.boundary_latency),
                measured - adapter_at_device_rate,
                "at {rate} Hz"
            );
            if rate == 48_000.0 {
                assert_eq!(info.boundary_latency, 0);
            }
        }
    }
}
