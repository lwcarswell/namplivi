//! The channel between the application and the plugin: a TCP connection on the loopback
//! address, which the plugin opens to the application. The application listens on a port of its
//! choosing and writes it, with a token the plugin must send back, in the discovery file.
//!
//! Every message is one frame: the magic [`FRAME_MAGIC`] (u32), the length of the payload (u32),
//! then the payload. The payload is the length of its JSON body (u32), the body, then an
//! attachment of raw bytes, empty for most messages: a state package travels there. Integers are
//! little-endian.
//!
//! The frame, the plugin's first message ([`Hello`]: `type`, `protocol`, `token`) and the
//! application's answer (`welcome` or `refused`, with its `protocol`) never change, whatever the
//! protocol version: an application and a plugin of different versions can always tell each
//! other so. Everything after the welcome belongs to the version [`PROTOCOL`] numbers.
//!
//! The welcome also says whether the emergency mute holds (`muted`): an instance linked during it
//! starts cut, before any request.
//!
//! After the welcome, the application asks and the plugin answers: each request carries an `id`,
//! which its `reply` repeats. The plugin also sends, unasked, its `telemetry`.

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::project::{self, Project};
use crate::state_package::{self, InputMode, MAX_BODY_BYTES};
use crate::tabs::InstanceId;
use crate::text::{fill, t};

/// The version of everything the channel carries after the welcome. Both sides refuse any other.
pub const PROTOCOL: u32 = 2;
/// "NPLC", read as a little-endian u32: the first bytes of every frame.
pub const FRAME_MAGIC: u32 = u32::from_le_bytes(*b"NPLC");
/// The largest payload: a state package and its message.
pub const MAX_PAYLOAD_BYTES: u64 = MAX_BODY_BYTES + 16 * 1024 * 1024;
/// The largest JSON body of a message.
pub const MAX_BODY_JSON_BYTES: usize = 16 * 1024 * 1024;

/// The message types, as the `type` field of the body says them.
pub mod kind {
    pub const HELLO: &str = "hello";
    pub const WELCOME: &str = "welcome";
    pub const REFUSED: &str = "refused";
    /// From a second copy of the application to the first: come to the front.
    pub const SHOW: &str = "show";
    /// From `namplivi.exe --quit` to the running copy: close as Quit does. The copy answers
    /// with one of the three below once its close has gone through or been refused.
    pub const QUIT: &str = "quit";
    pub const CLOSING: &str = "closing";
    pub const KEPT: &str = "kept";
    pub const DIALOG_OPEN: &str = "dialogOpen";
    /// From the plugin, already linked: its tab comes to the front.
    pub const EDIT: &str = "edit";
    pub const REPLY: &str = "reply";
    pub const TELEMETRY: &str = "telemetry";
    /// A new state package to play, in the attachment.
    pub const PUBLISH: &str = "publish";
    /// New parameter values for the plan that plays, and the state package that holds them.
    pub const PARAMETERS: &str = "parameters";
    pub const PARAMETER_POLL: &str = "parameterPoll";
    pub const METER_START: &str = "meterStart";
    pub const METER_CANCEL: &str = "meterCancel";
    pub const METER_POLL: &str = "meterPoll";
    /// The emergency mute on (`muted` true) or lifted: the instance's output falls to zero at
    /// once, with no fade, or comes back.
    pub const MUTE: &str = "mute";
}

/// One message: its JSON body and its attachment.
#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    pub body: Value,
    pub attachment: Vec<u8>,
}

impl Message {
    pub fn new(body: Value) -> Message {
        Message {
            body,
            attachment: Vec::new(),
        }
    }

    /// The `type` of the body, empty when it has none.
    pub fn kind(&self) -> &str {
        self.body.get("type").and_then(Value::as_str).unwrap_or("")
    }
}

/// Writes `message` as one frame.
pub fn write(stream: &mut impl Write, message: &Message) -> io::Result<()> {
    let body = serde_json::to_vec(&message.body).expect("a JSON value always writes");
    let payload = 4 + body.len() as u64 + message.attachment.len() as u64;
    if body.len() > MAX_BODY_JSON_BYTES || payload > MAX_PAYLOAD_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "message too large",
        ));
    }
    let mut head = Vec::with_capacity(12 + body.len());
    head.extend_from_slice(&FRAME_MAGIC.to_le_bytes());
    head.extend_from_slice(&(payload as u32).to_le_bytes());
    head.extend_from_slice(&(body.len() as u32).to_le_bytes());
    head.extend_from_slice(&body);
    stream.write_all(&head)?;
    stream.write_all(&message.attachment)?;
    stream.flush()
}

/// Reads one frame. A frame that is not one of the channel's is an `InvalidData` error: the
/// connection is not worth keeping.
pub fn read(stream: &mut impl Read) -> io::Result<Message> {
    let invalid = |what: &str| io::Error::new(io::ErrorKind::InvalidData, what.to_string());
    let mut head = [0u8; 8];
    stream.read_exact(&mut head)?;
    if u32::from_le_bytes(head[..4].try_into().expect("4 bytes")) != FRAME_MAGIC {
        return Err(invalid("not a frame of the channel"));
    }
    let payload = u64::from(u32::from_le_bytes(head[4..].try_into().expect("4 bytes")));
    if !(4..=MAX_PAYLOAD_BYTES).contains(&payload) {
        return Err(invalid("frame length"));
    }
    let mut length = [0u8; 4];
    stream.read_exact(&mut length)?;
    let length = u32::from_le_bytes(length) as u64;
    if length > payload - 4 || length as usize > MAX_BODY_JSON_BYTES {
        return Err(invalid("body length"));
    }
    let mut body = vec![0u8; length as usize];
    stream.read_exact(&mut body)?;
    let mut attachment = vec![0u8; (payload - 4 - length) as usize];
    stream.read_exact(&mut attachment)?;
    let body = serde_json::from_slice(&body).map_err(|_| invalid("body"))?;
    Ok(Message { body, attachment })
}

/// The plugin's first message: who it is, and the version it speaks. Its state package, if it
/// has one, is the attachment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hello {
    pub protocol: u32,
    pub token: String,
    pub instance: InstanceId,
    /// The host's name for the track, when the host gives one.
    pub track: Option<String>,
    /// The host's name, when it gives one.
    pub host: Option<String>,
    /// The `NAMPLIVI_FEATURE_*` bits of the plugin's engine.
    pub features: u32,
}

impl Hello {
    pub fn to_json(&self) -> Value {
        json!({
            "type": kind::HELLO,
            "protocol": self.protocol,
            "token": self.token,
            "instance": self.instance.0,
            "track": self.track,
            "host": self.host,
            "features": self.features,
        })
    }

    fn parse(body: &Value) -> Option<Hello> {
        let text = |key: &str| body.get(key).and_then(Value::as_str).map(str::to_string);
        let number = |key: &str| {
            body.get(key)
                .and_then(Value::as_u64)
                .and_then(|n| u32::try_from(n).ok())
        };
        let named = |key: &str| text(key).filter(|name| !name.trim().is_empty());
        Some(Hello {
            protocol: number("protocol")?,
            token: text("token")?,
            instance: InstanceId(text("instance").filter(|id| !id.is_empty())?),
            track: named("track"),
            host: named("host"),
            features: number("features").unwrap_or(0),
        })
    }
}

/// What the application makes of a first message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Admission {
    /// The plugin is admitted: the application answers [`welcome`].
    Welcome(Hello),
    /// A plugin of another protocol version: the application answers [`refused`] and says why.
    Refused { theirs: u32 },
    /// A second copy of the application asks this one to come to the front.
    Show,
    /// `namplivi.exe --quit` asks this copy to close.
    Quit,
    /// Not a first message of the channel, or not with this application's token: the connection
    /// closes without an answer.
    Intruder,
}

/// Reads the first message of a connection, with `token` the one this application wrote. The
/// token is checked before the version: only a caller that read the discovery file learns of it.
pub fn admit(message: &Message, token: &str) -> Admission {
    let body = &message.body;
    if body.get("token").and_then(Value::as_str) != Some(token) {
        return Admission::Intruder;
    }
    if message.kind() == kind::SHOW {
        return Admission::Show;
    }
    if message.kind() == kind::QUIT {
        return Admission::Quit;
    }
    if message.kind() != kind::HELLO {
        return Admission::Intruder;
    }
    let Some(theirs) = body
        .get("protocol")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
    else {
        return Admission::Intruder;
    };
    if theirs != PROTOCOL {
        return Admission::Refused { theirs };
    }
    Hello::parse(body).map_or(Admission::Intruder, Admission::Welcome)
}

/// The application's answer to an admitted plugin; `muted`: the emergency mute holds.
pub fn welcome(muted: bool) -> Message {
    Message::new(json!({ "type": kind::WELCOME, "protocol": PROTOCOL, "muted": muted }))
}

/// The application's answer to a plugin of another version.
pub fn refused() -> Message {
    Message::new(json!({ "type": kind::REFUSED, "protocol": PROTOCOL }))
}

/// What the application says when it refuses a plugin of protocol `theirs`.
pub fn refusal_text(theirs: u32) -> String {
    fill(
        &t(
            "The Namplivi plugin (protocol {0}) cannot link to this application (protocol {1}): install the plugin and the application at the same version.",
        ),
        &[&theirs.to_string(), &PROTOCOL.to_string()],
    )
}

/// What the application says when the instance refuses the chain it was sent: it keeps playing
/// the one it had. The reason, in the words of the plugin or of the channel, goes to the log: it
/// may be in another language than the application's.
pub fn instance_error_text() -> String {
    t("The instance keeps its previous chain.")
}

/// What the application says when an instance's chain cannot be read.
pub fn unreadable_text() -> String {
    t("The instance's chain could not be read: its tab does not open.")
}

/// A remote tab ready to open: the instance, the tab's name, the instance's chain, and the
/// files its package holds, by fingerprint, for the chain's paths this machine lacks.
#[derive(Clone, Debug)]
pub struct Opening {
    pub instance: InstanceId,
    pub name: String,
    /// The name the instance's package gives its chain, which the plugin's window shows; empty
    /// without a package.
    pub package_name: String,
    /// How the instance takes a stereo input; the default without a package.
    pub input_mode: InputMode,
    pub project: Project,
    pub files: Vec<(String, Vec<u8>)>,
}

/// Why a remote tab does not open: for the log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpeningError(pub String);

/// The remote tab of the instance that sent `hello` and `package`, empty when the instance has
/// no state yet, named `name` (`Tabs::remote_tab_name`). The package is read in full before
/// anything opens.
pub fn opening(hello: &Hello, package: &[u8], name: String) -> Result<Opening, OpeningError> {
    if package.is_empty() {
        return Ok(Opening {
            instance: hello.instance.clone(),
            name,
            package_name: String::new(),
            input_mode: InputMode::default(),
            project: Project::default(),
            files: Vec::new(),
        });
    }
    let contents = state_package::read(package).map_err(|e| OpeningError(format!("{e:?}")))?;
    let document = serde_json::to_vec(&contents.project).expect("a JSON value always writes");
    let project = project::parse(&document, Path::new(""))
        .map_err(|e| OpeningError(format!("project: {e:?}")))?;
    Ok(Opening {
        instance: hello.instance.clone(),
        name,
        package_name: contents.name,
        input_mode: contents.input_mode,
        project,
        files: contents.files,
    })
}

/// Where the running application can be found: its port, the token a plugin sends back, and its
/// process.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Discovery {
    pub port: u16,
    pub token: String,
    pub process: u32,
}

impl Discovery {
    pub fn to_json(&self) -> Vec<u8> {
        serde_json::to_vec(&json!({
            "port": self.port,
            "token": self.token,
            "process": self.process,
        }))
        .expect("a JSON value always writes")
    }

    pub fn parse(bytes: &[u8]) -> Option<Discovery> {
        let value: Value = serde_json::from_slice(bytes).ok()?;
        Some(Discovery {
            port: u16::try_from(value.get("port")?.as_u64()?).ok()?,
            token: value.get("token")?.as_str()?.to_string(),
            process: u32::try_from(value.get("process")?.as_u64()?).ok()?,
        })
    }
}

/// The discovery file both sides agree on when nothing names another, in `local_data`, the
/// folder of the user's local application data. The plugin's `plugin/link.cpp` names the
/// same place.
pub fn discovery_path(local_data: &Path) -> PathBuf {
    local_data.join("Namplivi").join("channel.json")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chain::{Chain, Node, Processor};
    use crate::parameters;
    use crate::session::Session;
    use crate::tabs::{TabKind, Tabs};
    use crate::text::with_locale;

    fn hello(track: Option<&str>, host: Option<&str>) -> Hello {
        Hello {
            protocol: PROTOCOL,
            token: "secret".into(),
            instance: InstanceId("e5a1".into()),
            track: track.map(str::to_string),
            host: host.map(str::to_string),
            features: 0,
        }
    }

    fn package_of(chain: Chain) -> Vec<u8> {
        let project = Project { chain };
        state_package::build(
            &project,
            Path::new(""),
            "Riff",
            &InstanceId("e5a1".into()),
            state_package::InputMode::Average,
            &mut |_, _| unreachable!("no file"),
        )
        .unwrap()
    }

    fn through_the_channel(message: &Message) -> Message {
        let mut bytes = Vec::new();
        write(&mut bytes, message).unwrap();
        read(&mut bytes.as_slice()).unwrap()
    }

    #[test]
    fn an_instance_opens_a_remote_tab_on_the_chain_its_package_holds() {
        with_locale("en", || {
            let mut gain = Node::block_of(Processor::Gain, "Boost");
            let descriptor = parameters::find(&gain, "gain.db").unwrap();
            gain.parameters.set(descriptor, -6.0);
            let mut message = Message::new(hello(Some("Lead"), Some("REAPER")).to_json());
            message.attachment = package_of(Chain::new(vec![gain]).unwrap());
            let received = through_the_channel(&message);
            let Admission::Welcome(hello) = admit(&received, "secret") else {
                panic!("not admitted")
            };
            let mut tabs = Tabs::<()>::new("Untitled", Session::new(Chain::empty()));
            let name = tabs.remote_tab_name(hello.track.as_deref(), hello.host.as_deref(), None);
            let opening = opening(&hello, &received.attachment, name).unwrap();
            let index = tabs.open_remote(
                opening.instance.clone(),
                &opening.name,
                Session::new(opening.project.chain),
            );
            let tab = tabs.get(index).unwrap();
            assert_eq!(tab.name(), "Lead (REAPER)");
            assert_eq!(tab.kind(), &TabKind::Remote(InstanceId("e5a1".into())));
            let roots = tab.session().chain().roots();
            assert_eq!(roots.len(), 1);
            assert_eq!(roots[0].name, "Boost");
            let descriptor = parameters::find(&roots[0], "gain.db").unwrap();
            assert_eq!(roots[0].parameters.value(descriptor), -6.0);
        });
    }

    #[test]
    fn an_instance_without_a_track_name_or_a_state_opens_an_empty_tab_named_by_its_number() {
        with_locale("fr", || {
            let tabs = Tabs::<()>::new("Sans titre", Session::new(Chain::empty()));
            let name = tabs.remote_tab_name(None, Some("REAPER"), None);
            let opening = opening(&hello(None, Some("REAPER")), &[], name).unwrap();
            assert_eq!(opening.name, "Instance 1");
            assert!(opening.project.chain.roots().is_empty());
        });
    }

    #[test]
    fn a_damaged_package_opens_no_tab() {
        let mut package = package_of(Chain::empty());
        let last = package.len() - 1;
        package[last] ^= 0xff;
        with_locale("en", || {
            assert!(opening(&hello(None, None), &package, "Instance 1".into()).is_err())
        });
    }

    #[test]
    fn a_plugin_of_another_protocol_version_is_refused_and_the_refusal_says_both_versions() {
        let mut theirs = hello(None, None);
        theirs.protocol = PROTOCOL + 1;
        let received = through_the_channel(&Message::new(theirs.to_json()));
        assert_eq!(
            admit(&received, "secret"),
            Admission::Refused {
                theirs: PROTOCOL + 1
            }
        );
        let answer = through_the_channel(&refused());
        assert_eq!(answer.kind(), kind::REFUSED);
        assert_eq!(answer.body["protocol"], json!(PROTOCOL));
        with_locale("en", || {
            assert_eq!(
                refusal_text(3),
                "The Namplivi plugin (protocol 3) cannot link to this application (protocol 2): install the plugin and the application at the same version."
            );
        });
    }

    #[test]
    fn a_first_message_without_the_token_is_not_answered() {
        let mut stranger = hello(None, None);
        stranger.token = "guess".into();
        assert_eq!(
            admit(&Message::new(stranger.to_json()), "secret"),
            Admission::Intruder
        );
    }
}
