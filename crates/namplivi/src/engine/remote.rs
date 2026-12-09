//! The remote branch of the engine contract: one instance of the plugin, reached through the
//! channel (`namplivi_core::channel`), and the listener the instances reach the
//! application through.
//!
//! Every call of [`Remote`] that asks the plugin blocks until it answers; [`Contract::features`],
//! [`Contract::poll`] and [`Contract::rate`] read what the plugin sent last and never block. The
//! plugin's own engine loads models while it answers a publication: the window publishes through
//! a [`RemoteWorker`], never on the UI thread.

use std::collections::HashMap;
use std::io::Write;
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use namplivi_core::chain::Chain;
use namplivi_core::channel::{self, Admission, Discovery, Hello, Message, kind};
use namplivi_core::meter::{InstanceNames, Snapshot};
use namplivi_core::project::Project;
use namplivi_core::state_package::{self, InputMode};
use namplivi_core::tabs::InstanceId;
use serde_json::{Value, json};

use super::contract::Contract;
use super::{Failure, ParameterTelemetry, RateInfo, Telemetry, parameters_json, parse_meter};

/// How long a publication may take in the plugin: its engine loads every model of the chain.
const PUBLISH_LIMIT: Duration = Duration::from_secs(120);
/// How long any other request may take.
const REQUEST_LIMIT: Duration = Duration::from_secs(10);
/// How long a connection may take to send its first message.
const HELLO_LIMIT: Duration = Duration::from_secs(10);

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What an instance sends unasked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RemoteEvent {
    /// "Edit in Namplivi" again, the instance already linked: its tab comes to the front.
    Edit(InstanceId),
    /// The connection closed: the instance is gone, or its host closed it.
    Closed(InstanceId),
    /// The host renamed the instance's track: its tab takes the new name.
    Renamed {
        instance: InstanceId,
        track: Option<String>,
        host: Option<String>,
    },
}

/// One linked instance of the plugin.
pub struct Remote {
    instance: InstanceId,
    features: u32,
    /// The host's names, as the instance's first message gave them, the track's following the
    /// host's renames.
    names: Mutex<InstanceNames>,
    writer: Arc<Mutex<TcpStream>>,
    /// The emergency mute's state for the instance, written by a thread of its own: the UI
    /// thread, where the mute runs, never waits for a publication's write.
    mute: Sender<bool>,
    pending: Mutex<HashMap<u64, Sender<Value>>>,
    next: AtomicU64,
    telemetry: Mutex<Option<Telemetry>>,
    rate: Mutex<Option<RateInfo>>,
    /// The name the package gives the project, which the plugin's window shows.
    name: Mutex<String>,
    /// How the instance takes a stereo input: its packages carry it.
    input_mode: Mutex<InputMode>,
    /// The files of the instance's package, by fingerprint: a chain made on another machine
    /// names paths this one may lack.
    files: Mutex<HashMap<String, Vec<u8>>>,
    open: AtomicBool,
}

impl Remote {
    /// Takes over the connection of an admitted instance: a thread reads what it sends from now
    /// on, and `events` receives what it sends unasked.
    pub fn start(
        stream: TcpStream,
        hello: &Hello,
        name: &str,
        input_mode: InputMode,
        files: Vec<(String, Vec<u8>)>,
        events: Sender<RemoteEvent>,
    ) -> std::io::Result<Arc<Remote>> {
        stream.set_read_timeout(None)?;
        let reader = stream.try_clone()?;
        let writer = Arc::new(Mutex::new(stream));
        let (mute, mutes) = mpsc::channel::<bool>();
        let muting = writer.clone();
        std::thread::Builder::new()
            .name("remote mute".into())
            .spawn(move || {
                while let Ok(mut muted) = mutes.recv() {
                    while let Ok(later) = mutes.try_recv() {
                        muted = later;
                    }
                    // No request waits for its reply: id 0 is never one of `ask`'s.
                    let message =
                        Message::new(json!({ "type": kind::MUTE, "id": 0, "muted": muted }));
                    if channel::write(&mut *lock(&muting), &message).is_err() {
                        break;
                    }
                }
            })?;
        let remote = Arc::new(Remote {
            instance: hello.instance.clone(),
            features: hello.features,
            names: Mutex::new(InstanceNames {
                host: hello.host.clone(),
                track: hello.track.clone(),
            }),
            writer,
            mute,
            pending: Mutex::new(HashMap::new()),
            next: AtomicU64::new(0),
            telemetry: Mutex::new(None),
            rate: Mutex::new(None),
            name: Mutex::new(name.to_string()),
            input_mode: Mutex::new(input_mode),
            files: Mutex::new(files.into_iter().collect()),
            open: AtomicBool::new(true),
        });
        let reading = remote.clone();
        std::thread::Builder::new()
            .name("remote".into())
            .spawn(move || reading.read(reader, &events))?;
        Ok(remote)
    }

    /// The host's name and the track's, when the host gives them.
    pub fn names(&self) -> InstanceNames {
        lock(&self.names).clone()
    }

    /// Whether the connection is still open.
    pub fn is_open(&self) -> bool {
        self.open.load(Ordering::Acquire)
    }

    /// The input mode the next packages carry.
    pub fn input_mode(&self) -> InputMode {
        *lock(&self.input_mode)
    }

    /// Changes the input mode the next packages carry; the plugin hears it at the next
    /// publication.
    pub fn set_input_mode(&self, mode: InputMode) {
        *lock(&self.input_mode) = mode;
    }

    /// Sets the emergency mute of the instance, without waiting: its output falls to zero at
    /// once, with no fade, or comes back.
    pub fn set_muted(&self, muted: bool) {
        let _ = self.mute.send(muted);
    }

    /// Closes the connection: the plugin goes on playing what it has.
    pub fn close(&self) {
        let _ = lock(&self.writer).shutdown(Shutdown::Both);
    }

    fn read(&self, mut stream: TcpStream, events: &Sender<RemoteEvent>) {
        while let Ok(message) = channel::read(&mut stream) {
            match message.kind() {
                kind::REPLY => {
                    let id = message.body.get("id").and_then(Value::as_u64);
                    let waiting = id.and_then(|id| lock(&self.pending).remove(&id));
                    if let Some(waiting) = waiting {
                        let _ = waiting.send(message.body);
                    }
                }
                kind::TELEMETRY => {
                    *lock(&self.telemetry) = message.body.get("telemetry").and_then(telemetry);
                    *lock(&self.rate) = message.body.get("rate").and_then(rate);
                    // A telemetry without the field says nothing of the track.
                    if let Some(track) = message.body.get("track") {
                        let track = track
                            .as_str()
                            .filter(|name| !name.trim().is_empty())
                            .map(str::to_string);
                        let renamed = {
                            let mut names = lock(&self.names);
                            let renamed = names.track != track;
                            names.track = track.clone();
                            renamed.then(|| names.host.clone())
                        };
                        if let Some(host) = renamed {
                            let _ = events.send(RemoteEvent::Renamed {
                                instance: self.instance.clone(),
                                track,
                                host,
                            });
                        }
                    }
                }
                kind::EDIT => {
                    let _ = events.send(RemoteEvent::Edit(self.instance.clone()));
                }
                _ => {}
            }
        }
        self.open.store(false, Ordering::Release);
        // Whoever waits for a reply learns that none will come.
        lock(&self.pending).clear();
        let _ = events.send(RemoteEvent::Closed(self.instance.clone()));
    }

    /// Sends a request and waits at most `limit` for its reply.
    fn ask(&self, mut body: Value, attachment: Vec<u8>, limit: Duration) -> Result<Value, Failure> {
        if !self.is_open() {
            return Err(Failure::Error(closed()));
        }
        let id = self.next.fetch_add(1, Ordering::AcqRel) + 1;
        body["id"] = json!(id);
        let (sender, receiver) = mpsc::channel();
        lock(&self.pending).insert(id, sender);
        let sent = channel::write(&mut *lock(&self.writer), &Message { body, attachment });
        if let Err(error) = sent {
            lock(&self.pending).remove(&id);
            return Err(Failure::Error(error.to_string()));
        }
        let reply = receiver.recv_timeout(limit).map_err(|error| {
            lock(&self.pending).remove(&id);
            match error {
                mpsc::RecvTimeoutError::Timeout => {
                    Failure::Error("the plugin did not answer in time".into())
                }
                mpsc::RecvTimeoutError::Disconnected => Failure::Error(closed()),
            }
        })?;
        if reply.get("ok").and_then(Value::as_bool) == Some(true) {
            return Ok(reply);
        }
        if reply.get("cancelled").and_then(Value::as_bool) == Some(true) {
            return Err(Failure::Cancelled);
        }
        let error = reply.get("error").and_then(Value::as_str).unwrap_or("");
        Err(Failure::Error(error.to_string()))
    }

    /// The state package of `chain` for this instance. A file is read from its path, or taken
    /// from the instance's own package when this machine lacks it.
    pub fn package(&self, chain: &Chain) -> Result<Vec<u8>, String> {
        let project = Project {
            chain: chain.clone(),
        };
        let files = lock(&self.files);
        state_package::build(
            &project,
            Path::new(""),
            &lock(&self.name),
            &self.instance,
            self.input_mode(),
            &mut |path, sha256| match std::fs::read(path) {
                Ok(bytes) => Ok(bytes),
                Err(error) => files
                    .get(&sha256.to_ascii_lowercase())
                    .cloned()
                    .ok_or(error),
            },
        )
        .map_err(|error| format!("{error:?}"))
    }
}

fn closed() -> String {
    "the instance closed its link".into()
}

fn telemetry(value: &Value) -> Option<Telemetry> {
    let n = |key: &str| value.get(key).and_then(Value::as_u64);
    let small = |key: &str| n(key).and_then(|v| u32::try_from(v).ok());
    let real = |key: &str| value.get(key).and_then(Value::as_f64);
    Some(Telemetry {
        size: size_of::<Telemetry>() as u32,
        abi: 1,
        callbacks: n("callbacks")?,
        rendered_blocks: n("renderedBlocks")?,
        applied_revision: n("appliedRevision")?,
        faults: n("faults")?,
        overloads: n("overloads")?,
        rt_allocations: n("rtAllocations")?,
        sample_rate: real("sampleRate")?,
        cpu_last: real("cpuLast")?,
        cpu_max: real("cpuMax")?,
        input_peak: real("inputPeak")?,
        output_peak: real("outputPeak")?,
        effective_frames: small("effectiveFrames")?,
        block_frames: small("blockFrames")?,
        input_latency: small("inputLatency")?,
        output_latency: small("outputLatency")?,
        adapter_latency: small("adapterLatency")?,
        running: small("running")?,
        muted: small("muted")?,
        reserved: 0,
    })
}

fn rate(value: &Value) -> Option<RateInfo> {
    let small = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_u64)
            .and_then(|v| u32::try_from(v).ok())
    };
    let real = |key: &str| value.get(key).and_then(Value::as_f64);
    Some(RateInfo {
        size: size_of::<RateInfo>() as u32,
        abi: 1,
        device_rate: real("deviceRate")?,
        chain_rate: real("chainRate")?,
        boundary_active: small("boundaryActive")?,
        boundary_latency: small("boundaryLatency")?,
        total_latency: small("totalLatency")?,
        reserved: 0,
    })
}

/// The remote branch of the contract.
impl Contract for Remote {
    /// The features of the plugin's engine, as its first message gave them.
    fn features(&self) -> u32 {
        self.features
    }

    /// Sends the package of `chain`; returns once the plugin has its plan compiled and given to
    /// its audio thread, which takes it behind the engine's fade, the sound never cut.
    fn publish(&self, chain: &Chain) -> Result<(), Failure> {
        let package = self.package(chain)?;
        self.ask(json!({ "type": kind::PUBLISH }), package, PUBLISH_LIMIT)
            .map(drop)
    }

    /// Sends the values, and the package that holds them for the host's session.
    fn update_parameters(&self, chain: &Chain) -> Result<bool, String> {
        let package = self.package(chain)?;
        let parameters: Value =
            serde_json::from_str(&parameters_json(chain)).expect("parameters are JSON");
        match self.ask(
            json!({ "type": kind::PARAMETERS, "parameters": parameters }),
            package,
            REQUEST_LIMIT,
        ) {
            Ok(reply) => Ok(reply.get("applied").and_then(Value::as_bool) == Some(true)),
            Err(Failure::Cancelled) => Ok(false),
            Err(Failure::Error(error)) => Err(error),
        }
    }

    fn poll(&self) -> Option<Telemetry> {
        *lock(&self.telemetry)
    }

    fn rate(&self) -> Option<RateInfo> {
        *lock(&self.rate)
    }

    fn parameter_poll(&self) -> Option<ParameterTelemetry> {
        let reply = self
            .ask(
                json!({ "type": kind::PARAMETER_POLL }),
                Vec::new(),
                REQUEST_LIMIT,
            )
            .ok()?;
        let t = reply.get("telemetry")?;
        let n = |key: &str| t.get(key).and_then(Value::as_u64);
        Some(ParameterTelemetry {
            size: size_of::<ParameterTelemetry>() as u32,
            abi: 1,
            structure_revision: n("structureRevision")?,
            published_sequence: n("publishedSequence")?,
            applied_sequence: n("appliedSequence")?,
            model_loads: n("modelLoads")?,
            plan_builds: n("planBuilds")?,
        })
    }

    fn meter_start(&self, node: &str, revision: u64, sequence: u64) -> Result<u64, Failure> {
        let reply = self.ask(
            json!({ "type": kind::METER_START, "node": node, "revision": revision, "sequence": sequence }),
            Vec::new(),
            REQUEST_LIMIT,
        )?;
        reply
            .get("requestId")
            .and_then(Value::as_u64)
            .ok_or_else(|| Failure::Error("meter: no request id".into()))
    }

    fn meter_cancel(&self, id: u64) -> Result<(), Failure> {
        self.ask(
            json!({ "type": kind::METER_CANCEL, "request": id }),
            Vec::new(),
            REQUEST_LIMIT,
        )
        .map(drop)
    }

    fn meter_poll(&self) -> Result<Snapshot, String> {
        let reply = self
            .ask(
                json!({ "type": kind::METER_POLL }),
                Vec::new(),
                REQUEST_LIMIT,
            )
            .map_err(|failure| match failure {
                Failure::Cancelled => "meter: cancelled".to_string(),
                Failure::Error(error) => error,
            })?;
        let report = reply.get("report").ok_or("meter: no report")?;
        parse_meter(&report.to_string())
    }
}

/// What reaches the application through its listener.
pub enum Incoming {
    /// An instance admitted, and its first message's package, empty when it has no state yet.
    /// `muted`: its welcome said the emergency mute holds.
    Instance {
        stream: TcpStream,
        hello: Hello,
        package: Vec<u8>,
        muted: bool,
    },
    /// An instance of another protocol version, refused: the version it speaks.
    Refused { theirs: u32 },
    /// A second copy of the application asks this one to come to the front.
    Show,
    /// `namplivi.exe --quit` asks this copy to close: the connection waits for the answer.
    Quit(TcpStream),
}

/// The application's end of the channel: a port on the loopback address, written with a token in
/// the discovery file, which it removes when it goes.
pub struct Listener {
    path: PathBuf,
    discovery: Discovery,
    incoming: Receiver<Incoming>,
    /// Set when the listener goes: its thread then answers no one, though the port stays bound
    /// until the process ends.
    closed: Arc<AtomicBool>,
}

impl Listener {
    /// Listens, and writes the discovery file at `path`. `muted` is read for each welcome: the
    /// emergency mute holds.
    pub fn start(path: &Path, muted: Arc<AtomicBool>) -> std::io::Result<Listener> {
        let listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))?;
        let discovery = Discovery {
            port: listener.local_addr()?.port(),
            token: token(),
            process: std::process::id(),
        };
        write_discovery(path, &discovery)?;
        let (sender, incoming) = mpsc::channel();
        let token = discovery.token.clone();
        let closed = Arc::new(AtomicBool::new(false));
        let gone = closed.clone();
        std::thread::Builder::new()
            .name("channel".into())
            .spawn(move || {
                for stream in listener.incoming() {
                    let Ok(stream) = stream else { continue };
                    if gone.load(Ordering::Acquire) {
                        continue;
                    }
                    let sender = sender.clone();
                    let token = token.clone();
                    let gone = gone.clone();
                    let muted = muted.clone();
                    // Its own thread: a connection slow to speak holds no other.
                    let _ = std::thread::Builder::new()
                        .name("channel connection".into())
                        .spawn(move || admit(stream, &token, &sender, &gone, &muted));
                }
            })?;
        Ok(Listener {
            path: path.to_path_buf(),
            discovery,
            incoming,
            closed,
        })
    }

    pub fn try_next(&self) -> Option<Incoming> {
        self.incoming.try_recv().ok()
    }

    pub fn port(&self) -> u16 {
        self.discovery.port
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::Release);
        // Only if it is still this run's: another copy may have taken the file over.
        let ours = std::fs::read(&self.path)
            .ok()
            .and_then(|bytes| Discovery::parse(&bytes))
            .is_some_and(|found| found == self.discovery);
        if ours {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

fn admit(
    mut stream: TcpStream,
    token: &str,
    sender: &Sender<Incoming>,
    closed: &AtomicBool,
    muted: &AtomicBool,
) {
    let _ = stream.set_nodelay(true);
    if stream.set_read_timeout(Some(HELLO_LIMIT)).is_err() {
        return;
    }
    let Ok(first) = channel::read(&mut stream) else {
        return;
    };
    if closed.load(Ordering::Acquire) {
        return;
    }
    let incoming = match channel::admit(&first, token) {
        Admission::Intruder => return,
        Admission::Show => {
            let _ = channel::write(&mut stream, &channel::welcome(false));
            Incoming::Show
        }
        Admission::Quit => Incoming::Quit(stream),
        Admission::Refused { theirs } => {
            let _ = channel::write(&mut stream, &channel::refused());
            let _ = stream.shutdown(Shutdown::Both);
            Incoming::Refused { theirs }
        }
        Admission::Welcome(hello) => {
            let muted = muted.load(Ordering::Acquire);
            if channel::write(&mut stream, &channel::welcome(muted)).is_err() {
                return;
            }
            Incoming::Instance {
                stream,
                hello,
                package: first.attachment,
                muted,
            }
        }
    };
    let _ = sender.send(incoming);
}

/// A token no other process can guess without reading the discovery file: 128 bits from the
/// randomly keyed hasher the standard library seeds from the system.
fn token() -> String {
    use std::hash::{BuildHasher, Hasher};
    (0..2)
        .map(|i: u64| {
            let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
            hasher.write_u64(i);
            format!("{:016x}", hasher.finish())
        })
        .collect()
}

/// Writes the discovery file through a temporary one, so that a plugin never reads half of it.
fn write_discovery(path: &Path, discovery: &Discovery) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let temporary = path.with_extension("tmp");
    std::fs::File::create(&temporary)?.write_all(&discovery.to_json())?;
    std::fs::rename(&temporary, path)
}

/// Asks the copy of the application the discovery file at `path` names to come to the front.
/// Whether one answered: this copy then has nothing to do.
pub fn ask_running_to_show(path: &Path) -> bool {
    let Some(found) = std::fs::read(path)
        .ok()
        .and_then(|bytes| Discovery::parse(&bytes))
    else {
        return false;
    };
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, found.port));
    let Ok(mut stream) = TcpStream::connect_timeout(&address, Duration::from_secs(1)) else {
        return false;
    };
    crate::platform::allow_foreground(found.process);
    let show = Message::new(json!({ "type": kind::SHOW, "token": found.token }));
    if stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .is_err()
        || channel::write(&mut stream, &show).is_err()
    {
        return false;
    }
    matches!(channel::read(&mut stream), Ok(answer) if answer.kind() == kind::WELCOME)
}

/// How long `--quit` waits for the running copy's process to end once its window has closed:
/// far above the moment its audio and its links take to stop.
const PROCESS_END_LIMIT: Duration = Duration::from_secs(30);

/// Asks the copy of the application the discovery file at `path` names to close as its own Quit
/// does, and gives the `QUIT_` code (`namplivi_core::launch`). The answer is awaited without a
/// limit: over unsaved changes, the copy asks its user first.
pub fn ask_running_to_quit(path: &Path) -> i32 {
    use namplivi_core::launch::{QUIT_A_DIALOG_IS_OPEN, QUIT_DONE, QUIT_FAILED, QUIT_KEPT};
    let Some(found) = std::fs::read(path)
        .ok()
        .and_then(|bytes| Discovery::parse(&bytes))
    else {
        return QUIT_DONE;
    };
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, found.port));
    // A discovery file nobody listens behind is a copy that ended without removing it.
    let Ok(mut stream) = TcpStream::connect_timeout(&address, Duration::from_secs(1)) else {
        return QUIT_DONE;
    };
    // The copy's question about unsaved changes comes in front of whoever asked.
    crate::platform::allow_foreground(found.process);
    let quit = Message::new(json!({ "type": kind::QUIT, "token": found.token }));
    if channel::write(&mut stream, &quit).is_err() {
        return QUIT_FAILED;
    }
    let ended = || {
        if crate::platform::wait_for_process_end(found.process, PROCESS_END_LIMIT) {
            QUIT_DONE
        } else {
            QUIT_FAILED
        }
    };
    match channel::read(&mut stream) {
        Ok(answer) if answer.kind() == kind::CLOSING => ended(),
        Ok(answer) if answer.kind() == kind::KEPT => QUIT_KEPT,
        Ok(answer) if answer.kind() == kind::DIALOG_OPEN => QUIT_A_DIALOG_IS_OPEN,
        Ok(_) => QUIT_FAILED,
        // The copy went without an answer: whether its process is gone says the rest.
        Err(_) => ended(),
    }
}

/// A remote tab's publications and parameter values, sent one at a time off the UI thread. A
/// change that comes while one is on its way waits, and only the latest is sent.
pub struct RemoteWorker {
    remote: Arc<Remote>,
    latest: Arc<Mutex<Option<Job>>>,
    wake: Sender<()>,
    errors: Receiver<String>,
}

#[derive(Debug)]
enum Job {
    Publish(Chain),
    Parameters(Chain),
}

impl RemoteWorker {
    pub fn start(remote: Arc<Remote>) -> RemoteWorker {
        let latest: Arc<Mutex<Option<Job>>> = Arc::new(Mutex::new(None));
        let (wake, woken) = mpsc::channel::<()>();
        let (report, errors) = mpsc::channel();
        let jobs = latest.clone();
        let working = remote.clone();
        let _ = std::thread::Builder::new()
            .name("remote worker".into())
            .spawn(move || {
                for () in woken {
                    let Some(job) = lock(&jobs).take() else {
                        continue;
                    };
                    let result = match job {
                        Job::Publish(chain) => working.publish(&chain),
                        Job::Parameters(chain) => match working.update_parameters(&chain) {
                            Ok(true) => Ok(()),
                            // No plan takes them: the whole chain goes.
                            Ok(false) => working.publish(&chain),
                            Err(error) => Err(Failure::Error(error)),
                        },
                    };
                    if let Err(Failure::Error(error)) = result
                        && report.send(error).is_err()
                    {
                        break;
                    }
                    if !working.is_open() {
                        break;
                    }
                }
            });
        RemoteWorker {
            remote,
            latest,
            wake,
            errors,
        }
    }

    pub fn remote(&self) -> &Arc<Remote> {
        &self.remote
    }

    /// The chain changed in what the plugin must load again.
    pub fn publish(&self, chain: Chain) {
        *lock(&self.latest) = Some(Job::Publish(chain));
        let _ = self.wake.send(());
    }

    /// Only parameter values changed. A publication still waiting carries them instead.
    pub fn update_parameters(&self, chain: Chain) {
        let mut latest = lock(&self.latest);
        *latest = Some(match latest.take() {
            Some(Job::Publish(_)) => Job::Publish(chain),
            _ => Job::Parameters(chain),
        });
        drop(latest);
        let _ = self.wake.send(());
    }

    /// The next failure the plugin reported, in its engine's words.
    pub fn try_error(&self) -> Option<String> {
        self.errors.try_recv().ok()
    }
}

impl Drop for RemoteWorker {
    fn drop(&mut self) {
        self.remote.close();
    }
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Read};
    use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
    use std::sync::atomic::AtomicU32;
    use std::time::Instant;

    use namplivi_core::meter::SourceKind;
    use namplivi_core::text::with_locale;

    use super::super::contract_suite::{Bench, contract_suite};
    use super::*;

    /// `plugin_tests.exe --host`: the plugin's processor, driven by this process through its
    /// standard input and output as a host would drive it, linked to this process's listener.
    struct Host {
        child: Child,
        input: ChildStdin,
        output: BufReader<ChildStdout>,
    }

    impl Host {
        fn start(discovery: &Path) -> Option<Host> {
            let engine = match crate::engine_dll::built_engine_dll() {
                Ok(engine) => engine,
                Err(reason) => {
                    eprintln!("skipped: {reason}");
                    return None;
                }
            };
            // Beside the engine it was built with; another checkout's may predate `--host`.
            let tests = engine.with_file_name("plugin_tests.exe");
            if !tests.is_file() {
                eprintln!("skipped: no {} beside the engine", tests.display());
                return None;
            }
            let mut child = Command::new(&tests)
                .arg("--host")
                .arg(discovery)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap_or_else(|e| panic!("{}: {e}", tests.display()));
            let input = child.stdin.take().unwrap();
            let output = BufReader::new(child.stdout.take().unwrap());
            Some(Host {
                child,
                input,
                output,
            })
        }

        fn line(&mut self) -> String {
            let mut line = String::new();
            self.output.read_line(&mut line).unwrap();
            line.trim_end().to_string()
        }

        fn command(&mut self, command: &str) -> String {
            writeln!(self.input, "{command}").unwrap();
            self.line()
        }

        /// The plugin's window: its state line and its errors.
        fn window(&mut self) -> (String, String) {
            writeln!(self.input, "status").unwrap();
            (self.line(), self.line())
        }

        fn render(&mut self, input: &[f32]) -> Vec<f32> {
            writeln!(self.input, "render {}", input.len()).unwrap();
            let bytes: Vec<u8> = input.iter().flat_map(|s| s.to_le_bytes()).collect();
            self.input.write_all(&bytes).unwrap();
            self.input.flush().unwrap();
            let mut output = vec![0u8; bytes.len()];
            self.output.read_exact(&mut output).unwrap();
            output
                .as_chunks::<4>()
                .0
                .iter()
                .map(|b| f32::from_le_bytes(*b))
                .collect()
        }
    }

    impl Drop for Host {
        fn drop(&mut self) {
            let _ = writeln!(self.input, "quit");
            let deadline = Instant::now() + Duration::from_secs(10);
            while Instant::now() < deadline {
                if let Ok(Some(_)) = self.child.try_wait() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            let _ = self.child.kill();
        }
    }

    fn wait<T>(what: &str, mut ready: impl FnMut() -> Option<T>) -> T {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            if let Some(value) = ready() {
                return value;
            }
            assert!(Instant::now() < deadline, "{what}: not within 20 s");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// The remote branch: the plugin in its own process, linked to this process's listener as
    /// to the application's, the audio driven through the host's pipes.
    struct RemoteBench {
        host: Mutex<Host>,
        listener: Listener,
        remote: Arc<Remote>,
        _events: Receiver<RemoteEvent>,
    }

    static BENCHES: AtomicU32 = AtomicU32::new(0);

    fn link(host: &mut Host, listener: &Listener) -> Incoming {
        assert_eq!(host.command("edit"), "ok");
        wait("the plugin's first message", || listener.try_next())
    }

    fn remote_bench() -> Option<RemoteBench> {
        remote_bench_muted(false)
    }

    /// A bench whose instance linked while the emergency mute held, or not.
    fn remote_bench_muted(muted: bool) -> Option<RemoteBench> {
        let folder = std::env::temp_dir().join(format!(
            "namplivi-remote-{}-{}",
            std::process::id(),
            BENCHES.fetch_add(1, Ordering::Relaxed)
        ));
        let discovery = folder.join("channel.json");
        let listener = Listener::start(&discovery, Arc::new(AtomicBool::new(muted))).unwrap();
        let mut host = Host::start(&discovery)?;
        let Incoming::Instance {
            stream,
            hello,
            package,
            muted: welcomed,
        } = link(&mut host, &listener)
        else {
            panic!("the plugin was not admitted")
        };
        assert!(package.is_empty(), "a new instance has no state");
        assert_eq!(welcomed, muted, "what the welcome said of the mute");
        let (events, received) = mpsc::channel();
        let remote = Remote::start(
            stream,
            &hello,
            "essai",
            InputMode::Average,
            Vec::new(),
            events,
        )
        .unwrap();
        wait("the window says the link", || {
            (host.window().0 == "Aucun projet chargé. Application reliée.").then_some(())
        });
        Some(RemoteBench {
            host: Mutex::new(host),
            listener,
            remote,
            _events: received,
        })
    }

    impl Bench for RemoteBench {
        /// plugin_tests makes its instances in French.
        fn language(&self) -> &'static str {
            "fr"
        }

        fn contract(&self) -> &dyn Contract {
            &*self.remote
        }

        fn let_in(&self) {}

        fn render(&self, input: &[f32]) -> Vec<f32> {
            lock(&self.host).render(input)
        }

        fn meter_source(&self) -> SourceKind {
            SourceKind::Host
        }

        fn version(&self) -> u32 {
            channel::PROTOCOL
        }

        fn link_speaking(&self, version: u32) -> Result<(), String> {
            let mut host = lock(&self.host);
            self.remote.close();
            // Closed, the link leaves the state line: it ends with the project alone.
            wait("the window says the link closed", || {
                let state = host.window().0;
                (!state.ends_with("Application reliée.")
                    && !state.ends_with("Connexion à l’application…"))
                .then_some(())
            });
            assert_eq!(host.command(&format!("protocol {version}")), "ok");
            let Incoming::Refused { theirs } = link(&mut host, &self.listener) else {
                panic!("a plugin of protocol {version} was admitted")
            };
            assert_eq!(theirs, version);
            let said = with_locale("en", || channel::refusal_text(theirs));
            // With no error the Errors field is hidden, its text empty.
            let (state, errors) = wait("the window says the refusal", || {
                let window = host.window();
                (!window.1.is_empty()).then_some(window)
            });
            assert!(
                !state.contains("reliée") && !state.contains("Connexion"),
                "a refused link leaves the state line: {state}"
            );
            assert_eq!(
                errors,
                format!(
                    "L’application Namplivi (protocole {}) ne peut pas se relier à ce plugin (protocole {version}) : installez le plugin et l’application à la même version.",
                    channel::PROTOCOL
                ),
                "the plugin's window"
            );
            Err(said)
        }
    }

    /// The instance's telemetry, once it says the emergency mute is `on` or not.
    fn wait_muted(bench: &RemoteBench, on: bool) {
        wait("the instance's telemetry says the mute", || {
            bench
                .remote
                .poll()
                .filter(|t| (t.muted != 0) == on)
                .map(drop)
        });
    }

    /// An instance linked under the emergency mute starts cut, before any request: the chain
    /// it is then given plays exactly silent. Lifted, its signal comes back; set again, the output
    /// falls to zero at once.
    #[test]
    fn a_linked_instance_follows_the_emergency_mute_from_its_link_on() {
        use super::super::contract_suite::{rms, sine};
        let Some(bench) = remote_bench_muted(true) else {
            return;
        };
        let input = sine(8192);
        bench.remote.publish(&Chain::empty()).unwrap();
        wait_muted(&bench, true);
        let cut = bench.render(&input);
        assert!(
            cut.iter().all(|&s| s == 0.0),
            "linked under the mute: silent"
        );

        bench.remote.set_muted(false);
        wait_muted(&bench, false);
        let back = bench.render(&input);
        let level = rms(&back[4096..]);
        // The empty chain passes the sine as it is.
        let expected = rms(&input[4096..]);
        assert!(
            (level - expected).abs() < 0.01 * expected,
            "back: {level} for {expected}"
        );

        bench.remote.set_muted(true);
        wait_muted(&bench, true);
        let cut = bench.render(&input);
        assert!(cut.iter().all(|&s| s == 0.0), "cut again: silent");
    }

    mod remote_contract {
        use super::*;

        contract_suite!(remote_bench());
    }
}
