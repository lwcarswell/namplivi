//! The project file: the chain, in JSON. Namplivi writes one version of it, reads that one and
//! the one before, and refuses every other. The audio configuration belongs to the machine, not
//! to a project.
//!
//! Reading validates the whole document before anything is returned: a damaged file never
//! replaces the open chain. Reading touches neither the models nor the audio devices.

use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::chain::{Chain, Node, NodeId, NodeKind, Processor};
use crate::impulse::ImpulseResponseAsset;
use crate::model::ModelAsset;
use crate::parameters::{self, Parameters};
use crate::text::{fill, system_words, t};

/// The version this application writes.
pub const VERSION: i64 = 6;
/// The version before, which opens too: a NAM block had no `rawOutputChosen`.
const PREVIOUS: i64 = 5;
/// The limits of a project file: a larger document is refused before it is parsed.
pub const MAX_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_NODES: usize = 4096;
pub const MAX_DEPTH: usize = 32;
/// The longest asset path a project file may hold, in UTF-16 units.
const MAX_PATH: usize = 32_760;
const NODE_FIELDS: [&str; 10] = [
    "id",
    "kind",
    "name",
    "bypassed",
    "rawOutputChosen",
    "children",
    "model",
    "processor",
    "parameters",
    "impulseResponse",
];

/// The project as a file holds it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Project {
    pub chain: Chain,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProjectError {
    /// The file could not be read: the system's error in full, for the log.
    Read(String),
    TooLarge,
    /// Any version but [`VERSION`] and the one before.
    UnknownVersion,
    /// Not a project, or a damaged one: what was wrong, for the log.
    Damaged(String),
    /// The file could not be written: the system's error in full, for the log.
    Write(String),
}

impl ProjectError {
    /// What went wrong, for the user. A damaged file's details go to the log only.
    pub fn text(&self) -> String {
        match self {
            ProjectError::Read(error) => fill(
                &t("The file could not be read: {0}"),
                &[&system_words(error)],
            ),
            ProjectError::TooLarge => t("The project exceeds the size limit of 8 MB."),
            ProjectError::UnknownVersion => t(
                "This project comes from a later version of Namplivi, whose format this one does not know.",
            ),
            ProjectError::Damaged(_) => t("this file is damaged or is not a Namplivi project."),
            ProjectError::Write(error) => {
                fill(&t("The chain was not saved: {0}"), &[&system_words(error)])
            }
        }
    }
}

/// Why a project did not open, and that nothing changed.
pub fn refused_text(error: &ProjectError) -> String {
    fill(
        &t("Project not opened: {0} The open chain is unchanged."),
        &[&error.text()],
    )
}

/// `reloading`: the sound plays, and the opened chain is being published in its place; the start
/// announcement follows, or the engine's refusal.
pub fn opened_text(reloading: bool) -> String {
    if reloading {
        t("Chain opened.")
    } else {
        t("Chain opened. Models will be checked again when starting.")
    }
}

/// What the application says once Ctrl+N has emptied the chain, in any tab.
pub fn new_chain_text() -> String {
    t("New chain.")
}

pub fn saved_text(path: &Path) -> String {
    fill(&t("Chain saved: {0}."), &[&path.display().to_string()])
}

/// Asked before what would lose the changes: closing, opening another project.
pub fn unsaved_question() -> String {
    t("Save changes to the chain before continuing?")
}

/// The extension a project is saved with.
pub const EXTENSION: &str = "namplivi";

/// The open and save dialogs' filter, in wxWidgets' form.
pub fn filter() -> String {
    t("Namplivi chain (*.namplivi)|*.namplivi|All files (*.*)|*.*")
}

/// Whether a save of `path` writes elsewhere: a name without an extension.
pub fn needs_new_name(path: &Path) -> bool {
    path.extension().is_none()
}

/// Where a save of `path` writes: a name without an extension gets the project's; any other
/// extension is the user's choice.
pub fn save_path(path: &Path) -> PathBuf {
    if needs_new_name(path) {
        path.with_extension(EXTENSION)
    } else {
        path.to_path_buf()
    }
}

/// Asked before a save writes over `path`, a file the user did not name as such: the dialog's own
/// question was about the name typed.
pub fn replace_question(path: &Path) -> String {
    fill(
        &t("{0} already exists. Replace it?"),
        &[&path.display().to_string()],
    )
}

/// The project open, where it was opened from or saved to, and its state then: what tells
/// whether there are changes to protect.
#[derive(Clone, Debug, Default)]
pub struct Document {
    path: Option<PathBuf>,
    saved: Project,
    /// Changes restored from before an update: modified until the next save, whatever the chain
    /// holds, since no saved state is known to compare with.
    restored: bool,
}

impl Document {
    pub fn opened(path: PathBuf, project: Project) -> Document {
        Document {
            path: Some(path),
            saved: project,
            restored: false,
        }
    }

    /// Unsaved changes restored from before an update, attached to the project they came from,
    /// if any.
    pub fn restored(path: Option<PathBuf>) -> Document {
        Document {
            path,
            saved: Project::default(),
            restored: true,
        }
    }

    /// Where Ctrl+S writes; none until the project is saved or opened.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Whether `current` differs from the last save or opening. A change undone is no change.
    pub fn is_modified(&self, current: &Project) -> bool {
        self.restored || *current != self.saved
    }

    pub fn saved(&mut self, path: PathBuf, project: Project) {
        self.path = Some(path);
        self.saved = project;
        self.restored = false;
    }
}

/// Reads a project from `bytes`; relative asset paths are taken from `folder`, the project's.
pub fn parse(bytes: &[u8], folder: &Path) -> Result<Project, ProjectError> {
    if bytes.len() > MAX_BYTES {
        return Err(ProjectError::TooLarge);
    }
    let root: Value = serde_json::from_slice(bytes).map_err(|e| damaged(e.to_string()))?;
    from_value(&root, folder)
}

/// Reads a project from its JSON document, validated in full; relative asset paths are taken
/// from `folder`.
pub(crate) fn from_value(root: &Value, folder: &Path) -> Result<Project, ProjectError> {
    let root = object(root, &["version", "board"])?;
    let version = integer(root, "version")?;
    if version != VERSION && version != PREVIOUS {
        return Err(ProjectError::UnknownVersion);
    }
    let board = object(&root["board"], &["roots"])?;
    let mut count = 0;
    let roots = nodes(&board["roots"], folder, version, 1, &mut count)?;
    let chain = Chain::new(roots).map_err(|e| damaged(format!("{e:?}")))?;
    Ok(Project { chain })
}

/// Reads and validates the project at `path`; its assets are found from its folder.
pub fn load(path: &Path) -> Result<Project, ProjectError> {
    let read = |e: std::io::Error| ProjectError::Read(e.to_string());
    let path = std::path::absolute(path).map_err(read)?;
    let file = std::fs::File::open(&path).map_err(read)?;
    // Bounded by what is read, whatever size the file system reports.
    let mut bytes = Vec::new();
    file.take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(read)?;
    parse(&bytes, path.parent().unwrap_or(Path::new("")))
}

/// Writes the project at `path`, through a temporary file beside it, then keeps the previous
/// save, if any, as `<name>.bak`. A failure leaves the previous save where it was.
pub fn save(path: &Path, project: &Project) -> Result<(), ProjectError> {
    let write = |e: std::io::Error| ProjectError::Write(e.to_string());
    let path = std::path::absolute(path).map_err(write)?;
    let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(ProjectError::Write(path.display().to_string()));
    };
    let bytes = to_json(project, folder);
    if bytes.len() > MAX_BYTES {
        return Err(ProjectError::TooLarge);
    }
    let name = name.to_string_lossy();
    let temporary = folder.join(format!(".{name}.{}.tmp", NodeId::new()));
    write_through(&temporary, &bytes, |temporary| {
        if path.exists() {
            let backup = folder.join(format!("{name}.bak"));
            std::fs::rename(&path, &backup)?;
            if let Err(error) = std::fs::rename(temporary, &path) {
                let _ = std::fs::rename(&backup, &path);
                return Err(error);
            }
            Ok(())
        } else {
            std::fs::rename(temporary, &path)
        }
    })
    .map_err(write)
}

/// Writes `bytes` into `temporary`, a file it creates, and onto the disk before `place` moves it
/// where it belongs: no file is ever seen half written. On a failure, `temporary` is removed.
pub(crate) fn write_through(
    temporary: &Path,
    bytes: &[u8],
    place: impl FnOnce(&Path) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let result = (|| {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        place(temporary)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(temporary);
    }
    result
}

/// The project as [`VERSION`] writes it, indented; asset paths on the same drive as `folder`
/// are written relative to it, so that a project and its models can move together.
pub fn to_json(project: &Project, folder: &Path) -> Vec<u8> {
    let document = to_value(project, Some(folder));
    let mut bytes = serde_json::to_vec_pretty(&document).expect("a JSON value always writes");
    bytes.push(b'\n');
    bytes
}

/// The project's JSON document; asset paths relative to `folder` as [`to_json`] writes them, or
/// whole without a folder.
pub(crate) fn to_value(project: &Project, folder: Option<&Path>) -> Value {
    json!({
        "version": VERSION,
        "board": { "roots": written_nodes(project.chain.roots(), folder) },
    })
}

fn written_nodes(nodes: &[Node], folder: Option<&Path>) -> Value {
    Value::Array(nodes.iter().map(|n| written_node(n, folder)).collect())
}

fn written_node(node: &Node, folder: Option<&Path>) -> Value {
    let values: Map<String, Value> = node
        .parameters
        .iter()
        .map(|(id, value)| (id.to_string(), written_number(value)))
        .collect();
    let model = node.model.as_ref().map(|m| {
        json!({
            "path": written_path(&m.path, folder),
            "sha256": m.sha256,
            "assumedSampleRate": m.assumed_sample_rate,
            "submodel": m.submodel,
        })
    });
    let impulse_response = node.impulse_response.as_ref().map(|ir| {
        json!({
            "path": written_path(&ir.path, folder),
            "sha256": ir.sha256,
            "sampleRate": ir.sample_rate,
            "channels": ir.channels,
            "frames": ir.frames,
            "cabinet": ir.cabinet,
        })
    });
    json!({
        "id": node.id.to_string(),
        "kind": match node.kind {
            NodeKind::Block => "block",
            NodeKind::Section => "split",
            NodeKind::Lane => "lane",
        },
        "name": node.name,
        "bypassed": node.bypassed,
        "rawOutputChosen": node.raw_output_chosen,
        "children": written_nodes(&node.children, folder),
        "processor": node.processor.key(),
        "parameters": values,
        "model": model,
        "impulseResponse": impulse_response,
    })
}

/// A whole value without a fraction, written as an integer.
fn written_number(value: f64) -> Value {
    if value.fract() == 0.0 && value.abs() < 2f64.powi(53) {
        json!(value as i64)
    } else {
        json!(value)
    }
}

fn written_path(path: &str, folder: Option<&Path>) -> String {
    folder.map_or_else(|| path.to_string(), |folder| relative(path, folder))
}

/// `path` relative to `folder` when both are on the same drive, with `..` steps where they
/// part; the whole path otherwise. Windows paths ignore case.
fn relative(path: &str, folder: &Path) -> String {
    let path = Path::new(path);
    let key = |c: &Component| c.as_os_str().to_string_lossy().to_lowercase();
    let mine: Vec<Component> = path.components().collect();
    let folder = normalized(folder);
    let base: Vec<Component> = folder.components().collect();
    let anchored = |c: &[Component]| {
        c.iter()
            .take_while(|c| matches!(c, Component::Prefix(_) | Component::RootDir))
            .count()
    };
    let roots = anchored(&mine);
    if roots == 0
        || roots != anchored(&base)
        || mine[..roots]
            .iter()
            .map(key)
            .ne(base[..roots].iter().map(key))
    {
        return path.display().to_string();
    }
    let common = mine
        .iter()
        .zip(&base)
        .take_while(|(a, b)| key(a) == key(b))
        .count();
    // Joined by slashes on every system: a file written on one opens on the other, where a slash
    // also separates folders, and a backslash a Mac name holds stays in that name.
    let ups = std::iter::repeat_n(String::from(".."), base.len() - common);
    let steps = mine[common..]
        .iter()
        .map(|c| c.as_os_str().to_string_lossy().into_owned());
    ups.chain(steps).collect::<Vec<_>>().join("/")
}

fn damaged(reason: impl Into<String>) -> ProjectError {
    ProjectError::Damaged(reason.into())
}

/// `value` as an object with exactly `fields`: an unknown or missing property is refused.
fn object<'a>(value: &'a Value, fields: &[&str]) -> Result<&'a Map<String, Value>, ProjectError> {
    let map = value
        .as_object()
        .ok_or_else(|| damaged("expected an object"))?;
    if let Some(unknown) = map.keys().find(|k| !fields.contains(&k.as_str())) {
        return Err(damaged(format!("unknown property {unknown:?}")));
    }
    if let Some(missing) = fields.iter().find(|f| !map.contains_key(**f)) {
        return Err(damaged(format!("missing property {missing:?}")));
    }
    Ok(map)
}

fn text<'a>(map: &'a Map<String, Value>, key: &str) -> Result<&'a str, ProjectError> {
    map[key]
        .as_str()
        .ok_or_else(|| damaged(format!("{key}: expected a string")))
}

fn boolean(map: &Map<String, Value>, key: &str) -> Result<bool, ProjectError> {
    map[key]
        .as_bool()
        .ok_or_else(|| damaged(format!("{key}: expected true or false")))
}

fn number(value: &Value, key: &str) -> Result<f64, ProjectError> {
    value
        .as_f64()
        .filter(|n| n.is_finite())
        .ok_or_else(|| damaged(format!("{key}: expected a number")))
}

/// A whole number, written with or without a fraction of zero.
fn integer(map: &Map<String, Value>, key: &str) -> Result<i64, ProjectError> {
    let value = &map[key];
    if let Some(n) = value.as_i64() {
        return Ok(n);
    }
    let n = number(value, key)?;
    if n.fract() == 0.0 && n.abs() < 2f64.powi(53) {
        Ok(n as i64)
    } else {
        Err(damaged(format!("{key}: expected a whole number")))
    }
}

fn bounded<T: TryFrom<i64>>(map: &Map<String, Value>, key: &str) -> Result<T, ProjectError> {
    T::try_from(integer(map, key)?).map_err(|_| damaged(format!("{key}: out of range")))
}

/// `null`, or what `read` makes of the value.
fn optional<T>(
    value: &Value,
    read: impl FnOnce(&Value) -> Result<T, ProjectError>,
) -> Result<Option<T>, ProjectError> {
    if value.is_null() {
        Ok(None)
    } else {
        read(value).map(Some)
    }
}

fn nodes(
    value: &Value,
    folder: &Path,
    version: i64,
    depth: usize,
    count: &mut usize,
) -> Result<Vec<Node>, ProjectError> {
    let array = value
        .as_array()
        .ok_or_else(|| damaged("expected an array of nodes"))?;
    array
        .iter()
        .map(|item| {
            *count += 1;
            if *count > MAX_NODES || depth > MAX_DEPTH {
                return Err(damaged("node limits exceeded"));
            }
            node(item, folder, version, depth, count)
        })
        .collect()
}

fn node(
    value: &Value,
    folder: &Path,
    version: i64,
    depth: usize,
    count: &mut usize,
) -> Result<Node, ProjectError> {
    let previous = version == PREVIOUS;
    let fields: Vec<&str> = NODE_FIELDS
        .into_iter()
        .filter(|f| !previous || *f != "rawOutputChosen")
        .collect();
    let map = object(value, &fields)?;
    let id = identity(text(map, "id")?)?;
    let kind = match text(map, "kind")? {
        "block" => NodeKind::Block,
        "split" => NodeKind::Section,
        "lane" => NodeKind::Lane,
        other => return Err(damaged(format!("unknown node kind {other:?}"))),
    };
    let key = text(map, "processor")?;
    let processor =
        Processor::from_key(key).ok_or_else(|| damaged(format!("unknown processor {key:?}")))?;
    let model = optional(&map["model"], |v| model(v, folder))?;
    let impulse_response = optional(&map["impulseResponse"], |v| impulse_response(v, folder))?;
    let mut node = Node {
        id,
        kind,
        name: text(map, "name")?.to_string(),
        bypassed: boolean(map, "bypassed")?,
        model,
        impulse_response,
        processor,
        parameters: Parameters::default(),
        raw_output_chosen: !previous && boolean(map, "rawOutputChosen")?,
        children: nodes(&map["children"], folder, version, depth + 1, count)?,
    };
    let values = map["parameters"]
        .as_object()
        .ok_or_else(|| damaged("parameters: expected an object"))?;
    for (key, value) in values {
        let value = number(value, key)?;
        let descriptor = parameters::find(&node, key)
            .filter(|d| d.is_valid(value))
            .ok_or_else(|| damaged(format!("parameter {key:?} = {value}")))?;
        node.parameters.set(descriptor, value);
    }
    Ok(node)
}

/// A GUID in its `D` form: 8-4-4-4-12 hexadecimal digits.
fn identity(text: &str) -> Result<NodeId, ProjectError> {
    let groups: Vec<&str> = text.split('-').collect();
    let shaped = groups.iter().map(|g| g.len()).eq([8, 4, 4, 4, 12])
        && groups
            .iter()
            .all(|g| g.chars().all(|c| c.is_ascii_hexdigit()));
    shaped
        .then(|| u128::from_str_radix(&groups.concat(), 16).ok())
        .flatten()
        .and_then(NodeId::from_value)
        .ok_or_else(|| damaged(format!("invalid node identity {text:?}")))
}

fn sha256(map: &Map<String, Value>) -> Result<String, ProjectError> {
    let digest = text(map, "sha256")?;
    if digest.len() == 64 && digest.chars().all(|c| c.is_ascii_hexdigit()) {
        Ok(digest.to_ascii_lowercase())
    } else {
        Err(damaged("sha256: expected 64 hexadecimal digits"))
    }
}

fn model(value: &Value, folder: &Path) -> Result<ModelAsset, ProjectError> {
    let map = object(value, &["path", "sha256", "assumedSampleRate", "submodel"])?;
    let assumed_sample_rate = optional(&map["assumedSampleRate"], |v| {
        let rate = number(v, "assumedSampleRate")?;
        let valid = rate.fract() == 0.0 && (8_000.0..=192_000.0).contains(&rate);
        valid
            .then_some(rate as u32)
            .ok_or_else(|| damaged("assumedSampleRate: out of range"))
    })?;
    let submodel = optional(&map["submodel"], |_| bounded::<u8>(map, "submodel"))?;
    if submodel.is_some_and(|size| size >= 16) {
        return Err(damaged("submodel: out of range"));
    }
    Ok(ModelAsset {
        path: resolve(text(map, "path")?, folder)?,
        sha256: sha256(map)?,
        assumed_sample_rate,
        submodel,
    })
}

fn impulse_response(value: &Value, folder: &Path) -> Result<ImpulseResponseAsset, ProjectError> {
    let map = object(
        value,
        &[
            "path",
            "sha256",
            "sampleRate",
            "channels",
            "frames",
            "cabinet",
        ],
    )?;
    let sample_rate: u32 = bounded(map, "sampleRate")?;
    let channels: u32 = bounded(map, "channels")?;
    let frames: u32 = bounded(map, "frames")?;
    if !crate::impulse::admitted(sample_rate, channels, frames) {
        return Err(damaged("impulse response: out of range"));
    }
    let cabinet = map
        .get("cabinet")
        .and_then(Value::as_bool)
        .ok_or_else(|| damaged("impulse response: cabinet"))?;
    Ok(ImpulseResponseAsset {
        path: resolve(text(map, "path")?, folder)?,
        sha256: sha256(map)?,
        sample_rate,
        channels,
        frames,
        cabinet,
    })
}

/// An asset's path as the file writes it, made whole against the project's folder. A path whose
/// meaning hangs on the current drive or folder ("\models\a.nam", "C:a.nam") is refused.
fn resolve(written: &str, folder: &Path) -> Result<String, ProjectError> {
    if written.trim().is_empty()
        || written.encode_utf16().count() > MAX_PATH
        || written.contains('\0')
    {
        return Err(damaged("invalid asset path"));
    }
    let path = Path::new(written);
    if !path.is_absolute()
        && (path.has_root() || matches!(path.components().next(), Some(Component::Prefix(_))))
    {
        return Err(damaged(format!("ambiguous asset path {written:?}")));
    }
    Ok(normalized(&folder.join(path)).display().to_string())
}

/// `path` without its `.` and `..` steps; `..` never climbs above the root.
fn normalized(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if !matches!(
                    out.components().next_back(),
                    Some(Component::RootDir | Component::Prefix(_)) | None
                ) {
                    out.pop();
                }
            }
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chain::{NodeId, NodeKind};
    use crate::parameters;
    use std::path::PathBuf;

    const PROJECT: &[u8] = include_bytes!("../tests/fixtures/project.json");

    fn folder() -> PathBuf {
        std::env::temp_dir().join("namplivi-project-tests")
    }

    fn id(text: &str) -> NodeId {
        NodeId::from_value(u128::from_str_radix(&text.replace('-', ""), 16).unwrap()).unwrap()
    }

    #[test]
    fn a_delays_loop_model_and_settings_are_saved_and_opened_again() {
        let mut echo = Node::block_of(crate::chain::Processor::Delay, "echo");
        let cut = parameters::find(&echo, parameters::DELAY_HIGH_CUT).unwrap();
        echo.parameters.set(cut, 3000.0);
        echo.model = Some(crate::model::ModelAsset {
            path: folder()
                .join("models")
                .join("Tape.nam")
                .display()
                .to_string(),
            sha256: "3".repeat(64),
            assumed_sample_rate: None,
            submodel: None,
        });
        let project = Project {
            chain: Chain::new(vec![echo]).unwrap(),
        };
        let reread = parse(&to_json(&project, &folder()), &folder()).unwrap();
        assert_eq!(reread, project);
        assert_eq!(
            reread.chain.roots()[0].processor,
            crate::chain::Processor::Delay
        );
    }

    #[test]
    fn a_project_opens_as_it_was_written() {
        let project = parse(PROJECT, &folder()).expect("the project opens");
        let roots = project.chain.roots();
        assert_eq!(roots.len(), 2);

        let amp = &roots[0];
        assert_eq!(amp.id, id("2f1c6a0e-8b7d-4c3a-9e21-5d4f6a7b8c90"));
        assert_eq!(amp.id.to_string(), "2f1c6a0e-8b7d-4c3a-9e21-5d4f6a7b8c90");
        assert_eq!(amp.kind, NodeKind::Block);
        assert_eq!(amp.name, "Ampli été");
        assert!(!amp.bypassed);
        let model = amp.model.as_ref().expect("a model");
        assert_eq!(
            PathBuf::from(&model.path),
            folder().join("models").join("Clean amp.nam")
        );
        assert_eq!(
            model.sha256,
            "ae92a8f3a2f243debfa070f38dc9651677b2694839be50747bc16174f3e97678"
        );
        assert_eq!(model.assumed_sample_rate, None);
        assert_eq!(model.submodel, Some(1));
        let ir = amp.impulse_response.as_ref().expect("an impulse response");
        assert_eq!(
            PathBuf::from(&ir.path),
            folder().join("ir").join("Cab 4x12.wav")
        );
        assert_eq!((ir.sample_rate, ir.channels, ir.frames), (48_000, 1, 4096));
        let gain = parameters::find(amp, parameters::GAIN).unwrap();
        let mode = parameters::find(amp, parameters::OUTPUT_MODE).unwrap();
        assert_eq!(amp.parameters.value(gain), -6.5);
        assert_eq!(amp.parameters.value(mode), parameters::NORMALIZED);
        assert_eq!(amp.parameters.iter().count(), 2);

        let section = &roots[1];
        assert_eq!(section.kind, NodeKind::Section);
        assert_eq!(section.name, "Parallèle");
        let right = &section.children[0];
        assert_eq!(right.kind, NodeKind::Lane);
        assert_eq!(right.name, "droite");
        assert!(right.bypassed);
        let lead = &right.children[0];
        assert_eq!(lead.id, id("631e079a-8992-43de-aa20-25049ccad6b1"));
        assert!(lead.bypassed);
        let model = lead.model.as_ref().unwrap();
        let lead_path = if cfg!(windows) {
            PathBuf::from(r"D:\Tones\Lead.nam")
        } else {
            folder().join(r"D:\Tones\Lead.nam")
        };
        assert_eq!(PathBuf::from(&model.path), lead_path);
        assert_eq!(model.assumed_sample_rate, Some(48_000));
        assert_eq!(model.submodel, None);
        assert!(section.children[1].children.is_empty());
    }

    #[test]
    fn a_project_of_the_previous_version_opens_without_a_raw_output_chosen() {
        let text = std::str::from_utf8(PROJECT)
            .unwrap()
            .replacen("\"version\": 6", "\"version\": 5", 1)
            .replace("\"rawOutputChosen\": false,", "");
        let project = parse(text.as_bytes(), &folder()).expect("the project opens");
        assert!(!project.chain.roots()[0].raw_output_chosen);
        let reread = parse(&to_json(&project, &folder()), &folder()).unwrap();
        assert_eq!(reread, project);
        // A missing field is still refused in the current version.
        let missing = edited("\"rawOutputChosen\": false,", "");
        assert!(matches!(
            parse(&missing, &folder()),
            Err(ProjectError::Damaged(_))
        ));
    }

    #[test]
    fn a_band_and_a_raw_output_chosen_by_hand_are_written_and_read_back() {
        let mut amp = Node::block("amp");
        let off = Node {
            raw_output_chosen: true,
            ..Node::block("clean")
        };
        let bass = parameters::find(&amp, parameters::TONE_BASS).unwrap();
        amp.parameters.set(bass, 7.5);
        let project = Project {
            chain: Chain::new(vec![amp, off, Node::block("fresh")]).unwrap(),
        };
        let written = to_json(&project, &folder());
        let reread = parse(&written, &folder()).unwrap();
        assert_eq!(reread, project);
        let roots = reread.chain.roots();
        assert_eq!(setting(&roots[0], parameters::TONE_BASS), 7.5);
        assert_eq!(setting(&roots[2], parameters::TONE_BASS), 5.0);
        assert!(roots[1].raw_output_chosen);
        let document: Value = serde_json::from_slice(&written).unwrap();
        assert_eq!(document["board"]["roots"][1]["rawOutputChosen"], true);
    }

    /// The project with `from` replaced by `to`, once.
    fn edited(from: &str, to: &str) -> Vec<u8> {
        let text = std::str::from_utf8(PROJECT).unwrap();
        assert!(text.contains(from), "{from:?}");
        text.replacen(from, to, 1).into_bytes()
    }

    #[test]
    fn every_version_but_the_current_one_is_refused() {
        for version in [0, 1, 4, 7] {
            let file = edited("\"version\": 6", &format!("\"version\": {version}"));
            assert_eq!(parse(&file, &folder()), Err(ProjectError::UnknownVersion));
        }
    }

    #[test]
    fn a_damaged_document_is_refused() {
        let mut cases: Vec<(&str, Vec<u8>)> = vec![
            ("empty", Vec::new()),
            ("cut short", PROJECT[..PROJECT.len() / 2].to_vec()),
            ("not JSON", b"Mon projet".to_vec()),
            (
                "an unknown section",
                edited("\"version\": 6,", "\"version\": 6, \"sound\": {},"),
            ),
            (
                "unknown property",
                edited(
                    "\"bypassed\": false,",
                    "\"bypassed\": false, \"colour\": 1,",
                ),
            ),
            ("unknown kind", edited("\"split\"", "\"group\"")),
            ("bad identity", edited("2f1c6a0e-8b7d", "2f1c6a0e8b7d")),
            (
                "same identity twice",
                edited(
                    "631e079a-8992-43de-aa20-25049ccad6b1",
                    "2f1c6a0e-8b7d-4c3a-9e21-5d4f6a7b8c90",
                ),
            ),
            (
                "a value out of its limits",
                edited("\"gain.db\": -6.5", "\"gain.db\": 600"),
            ),
            (
                "an unknown setting",
                edited("\"gain.db\": -6.5", "\"gain.wet\": 1"),
            ),
            ("a short fingerprint", edited("ae92a8f3", "ae92")),
            (
                "a block with a lane",
                edited("\"name\": \"amp\"", "\"name\": \"amp\", \"kind\": \"lane\""),
            ),
            ("an empty name", edited("\"droite\"", "\"  \"")),
            ("no board", edited("\"board\"", "\"sound\"")),
        ];
        // On Windows a rooted path without its drive, or a drive without its root, hangs on the
        // current drive or folder; elsewhere the first is whole and the second a plain name.
        if cfg!(windows) {
            cases.extend([
                (
                    "a path on the current drive",
                    edited("\"models/Clean", "\"/models/Clean"),
                ),
                (
                    "a path on the current drive, with a backslash",
                    edited("\"models/Clean", "\"\\\\models/Clean"),
                ),
                (
                    "a drive-relative path",
                    edited("\"models/Clean", "\"C:models/Clean"),
                ),
            ]);
        }
        for (case, file) in cases {
            assert!(
                matches!(parse(&file, &folder()), Err(ProjectError::Damaged(_))),
                "{case}: {:?}",
                parse(&file, &folder())
            );
        }
    }

    #[test]
    fn a_project_with_the_nam_blocks_old_gate_is_refused_as_damaged() {
        for (key, value) in [
            ("nam.gate.enabled", "1"),
            ("nam.gate.enabled", "0"),
            ("nam.gate.threshold.db", "-60"),
        ] {
            for version in [5, 6] {
                let text = std::str::from_utf8(PROJECT)
                    .unwrap()
                    .replacen("\"version\": 6", &format!("\"version\": {version}"), 1)
                    .replacen(
                        "\"gain.db\": -6.5",
                        &format!("\"gain.db\": -6.5, \"{key}\": {value}"),
                        1,
                    );
                let text = if version == 5 {
                    text.replace("\"rawOutputChosen\": false,", "")
                } else {
                    text
                };
                assert!(
                    matches!(
                        parse(text.as_bytes(), &folder()),
                        Err(ProjectError::Damaged(_))
                    ),
                    "{key} in version {version}"
                );
            }
        }
    }

    #[test]
    fn a_document_over_the_size_limit_is_refused_unread() {
        let mut file = PROJECT.to_vec();
        file.resize(MAX_BYTES + 1, b' ');
        assert_eq!(parse(&file, &folder()), Err(ProjectError::TooLarge));
    }

    /// An empty folder of the test's own.
    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("namplivi-project-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn saving_twice_keeps_the_previous_save_in_a_bak_beside_it() {
        let dir = scratch("bak");
        let path = dir.join("Chaîne.namplivi");
        let first = parse(PROJECT, &dir).unwrap();
        save(&path, &first).unwrap();
        assert_eq!(load(&path), Ok(first.clone()));
        assert!(!dir.join("Chaîne.namplivi.bak").exists());

        let second = Project {
            chain: Chain::empty(),
        };
        save(&path, &second).unwrap();
        assert_eq!(load(&path), Ok(second));
        assert_eq!(load(&dir.join("Chaîne.namplivi.bak")), Ok(first));
        // Nothing else is left behind.
        let mut names: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        assert_eq!(names, ["Chaîne.namplivi", "Chaîne.namplivi.bak"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_convolution_block_comes_back_with_its_file_and_settings() {
        let dir = scratch("convolution");
        let response = ImpulseResponseAsset {
            path: dir.join("ir").join("Small Room.wav").display().to_string(),
            sha256: "ab".repeat(32),
            sample_rate: 44_100,
            channels: 2,
            frames: 22_050,
            cabinet: true,
        };
        let mut room = Node::convolution("Small Room", response);
        room.bypassed = true;
        for (id, value) in [
            (parameters::CONVOLUTION_LEVEL, -4.5),
            (parameters::CONVOLUTION_MIX, 30.0),
        ] {
            let descriptor = parameters::find(&room, id).unwrap();
            room.parameters.set(descriptor, value);
        }
        let project = Project {
            chain: Chain::new(vec![room]).unwrap(),
        };
        let path = dir.join("Chaîne.namplivi");
        save(&path, &project).unwrap();
        assert_eq!(load(&path), Ok(project));
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(
            written.contains(r#""processor": "convolution""#),
            "{written}"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_project_reopens_with_the_longest_impulse_response_a_block_accepts_and_no_longer() {
        let dir = scratch("long-ir");
        let path = dir.join("Chaîne.namplivi");
        let longest = crate::impulse::MAX_SECONDS * 48_000;
        for (frames, reopens) in [(longest, true), (longest + 1, false)] {
            let response = ImpulseResponseAsset {
                path: dir.join("ir").join("Spring.wav").display().to_string(),
                sha256: "ab".repeat(32),
                sample_rate: 48_000,
                channels: 2,
                frames,
                cabinet: true,
            };
            let project = Project {
                chain: Chain::new(vec![Node::convolution("Spring", response)]).unwrap(),
            };
            save(&path, &project).unwrap();
            if reopens {
                assert_eq!(load(&path), Ok(project), "{frames} frames");
            } else {
                assert!(
                    matches!(load(&path), Err(ProjectError::Damaged(_))),
                    "{frames} frames"
                );
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn opening_and_saving_offer_the_projects_extension() {
        crate::text::with_locale("fr", || {
            assert_eq!(
                filter(),
                "Chaîne Namplivi (*.namplivi)|*.namplivi|Tous les fichiers (*.*)|*.*"
            );
        });
    }

    #[test]
    fn a_save_without_an_extension_writes_the_projects() {
        let saved = |path: &str| save_path(Path::new(path));
        assert_eq!(saved("C:\\a"), PathBuf::from("C:\\a.namplivi"));
        assert_eq!(saved("C:\\a.namplivi"), PathBuf::from("C:\\a.namplivi"));
        // Another extension the user typed is theirs.
        assert_eq!(saved("C:\\a.txt"), PathBuf::from("C:\\a.txt"));
    }

    #[test]
    fn only_a_name_without_an_extension_needs_a_new_one() {
        assert!(needs_new_name(Path::new("C:\\a")));
        assert!(!needs_new_name(Path::new("C:\\a.namplivi")));
        assert!(!needs_new_name(Path::new("C:\\a.txt")));
    }

    #[test]
    fn replacing_a_file_the_user_did_not_name_is_asked() {
        crate::text::with_locale("fr", || {
            assert_eq!(
                replace_question(Path::new("C:\\Chaînes\\a.namplivi")),
                "C:\\Chaînes\\a.namplivi existe déjà. Le remplacer ?"
            );
        });
    }

    #[test]
    fn a_file_that_cannot_be_read_or_written_says_so() {
        let dir = scratch("missing");
        let Err(ProjectError::Read(error)) = load(&dir.join("absent.namplivi")) else {
            panic!("an absent file is a read error");
        };
        assert!(
            error.ends_with("(os error 2)"),
            "the log keeps the system's code: {error}"
        );
        let project = Project::default();
        assert!(matches!(
            save(&dir.join("no folder").join("x.namplivi"), &project),
            Err(ProjectError::Write(_))
        ));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_document_is_modified_until_saved_and_not_once_its_changes_are_undone() {
        let mut document = Document::default();
        assert_eq!(document.path(), None);
        let empty = Project::default();
        assert!(!document.is_modified(&empty));

        let mut session = crate::session::Session::new(Chain::empty());
        session.add("Ampli").unwrap();
        let changed = Project {
            chain: session.chain().clone(),
        };
        assert!(document.is_modified(&changed));
        session.undo();
        let undone = Project {
            chain: session.chain().clone(),
        };
        assert!(
            !document.is_modified(&undone),
            "what Ctrl+Z reverses asks nothing"
        );

        document.saved(PathBuf::from("C:\\Chaînes\\a.namplivi"), changed.clone());
        assert!(!document.is_modified(&changed));
        assert_eq!(document.path(), Some(Path::new("C:\\Chaînes\\a.namplivi")));

        let opened_project = parse(PROJECT, &folder()).unwrap();
        let opened = Document::opened(PathBuf::from("C:\\b.namplivi"), opened_project.clone());
        assert!(!opened.is_modified(&opened_project));
        assert_eq!(opened.path(), Some(Path::new("C:\\b.namplivi")));
    }

    #[test]
    fn each_refusal_is_said_in_the_language_of_the_interface() {
        crate::text::with_locale("fr", || {
            assert_eq!(
                refused_text(&ProjectError::Damaged("missing property".into())),
                "Projet non ouvert : ce fichier est abîmé ou n’est pas un projet Namplivi. La chaîne ouverte n’a pas changé."
            );
            assert_eq!(
                saved_text(Path::new("C:\\Chaînes\\a.namplivi")),
                "Chaîne enregistrée : C:\\Chaînes\\a.namplivi."
            );
        });
    }

    #[test]
    fn an_unreadable_project_gives_the_system_words_without_their_code_and_closed_by_a_full_stop() {
        crate::text::with_locale("fr", || {
            assert_eq!(
                refused_text(&ProjectError::Read("Accès refusé. (os error 5)".into())),
                "Projet non ouvert : Le fichier n’a pas pu être lu : Accès refusé. La chaîne ouverte n’a pas changé."
            );
            assert_eq!(
                refused_text(&ProjectError::Read("Accès refusé (os error 5)".into())),
                "Projet non ouvert : Le fichier n’a pas pu être lu : Accès refusé. La chaîne ouverte n’a pas changé."
            );
            let system = ProjectError::Read(std::io::Error::from_raw_os_error(32).to_string());
            let text = refused_text(&system);
            assert!(!text.contains("(os error"), "{text}");
            assert!(text.starts_with("Projet non ouvert : Le fichier n’a pas pu être lu : "));
            let words = text
                .strip_suffix(" La chaîne ouverte n’a pas changé.")
                .unwrap_or_else(|| panic!("{text}"));
            assert!(words.ends_with('.') && !words.ends_with(".."), "{text}");
        });
        crate::text::with_locale("en", || {
            assert_eq!(
                refused_text(&ProjectError::Read("Access is denied. (os error 5)".into())),
                "Project not opened: The file could not be read: Access is denied. The open chain is unchanged."
            );
        });
    }

    #[test]
    fn an_unsaved_chain_gives_the_system_words_without_their_code_and_closed_by_a_full_stop() {
        let error = ProjectError::Write(std::io::Error::from_raw_os_error(5).to_string());
        assert!(
            format!("{error:?}").contains("(os error 5)"),
            "the log keeps the system's code: {error:?}"
        );
        crate::text::with_locale("fr", || {
            assert_eq!(
                ProjectError::Write("Accès refusé. (os error 5)".into()).text(),
                "La chaîne n’a pas été enregistrée : Accès refusé."
            );
            assert_eq!(
                ProjectError::Write("Accès refusé (os error 5)".into()).text(),
                "La chaîne n’a pas été enregistrée : Accès refusé."
            );
            let text = error.text();
            assert!(!text.contains("(os error"), "{text}");
            assert!(text.starts_with("La chaîne n’a pas été enregistrée : "));
            assert!(text.ends_with('.') && !text.ends_with(".."), "{text}");
        });
        crate::text::with_locale("en", || {
            assert_eq!(
                ProjectError::Write("Access is denied. (os error 5)".into()).text(),
                "The chain was not saved: Access is denied."
            );
            assert_eq!(
                ProjectError::Write("アクセスが拒否されました。 (os error 5)".into()).text(),
                "The chain was not saved: アクセスが拒否されました。"
            );
        });
    }

    const EFFECTS: &[u8] = include_bytes!("../tests/fixtures/effects.json");

    /// `id`'s value on `node`, read through the node's own descriptors.
    fn setting(node: &Node, id: &str) -> f64 {
        node.parameters
            .value(parameters::find(node, id).unwrap_or_else(|| panic!("{id} on {}", node.name)))
    }

    #[test]
    fn a_gain_block_saved_before_the_boost_opens_as_a_clean_boost_and_a_type_is_kept() {
        let project = parse(EFFECTS, &folder()).expect("the project opens");
        let boost = &project.chain.roots()[0];
        assert_eq!(boost.processor, crate::chain::Processor::Gain);
        assert_eq!(setting(boost, parameters::BOOST_TYPE), parameters::CLEAN);
        assert_eq!(setting(boost, parameters::GAIN), 3.5);
        // Written back, it says no more than it said: a Clean boost is the gain block it was.
        let written: Value = serde_json::from_slice(&to_json(&project, &folder())).unwrap();
        let saved = &written["board"]["roots"][0];
        assert_eq!(saved["processor"], "gain");
        assert_eq!(saved["parameters"], serde_json::json!({ "gain.db": 3.5 }));

        let mut treble = project.clone();
        let mut roots = treble.chain.roots().to_vec();
        let descriptor = parameters::find(&roots[0], parameters::BOOST_TYPE).unwrap();
        roots[0].parameters.set(descriptor, parameters::TREBLE);
        treble.chain = crate::chain::Chain::new(roots).unwrap();
        let reread = parse(&to_json(&treble, &folder()), &folder()).unwrap();
        assert_eq!(
            setting(&reread.chain.roots()[0], parameters::BOOST_TYPE),
            parameters::TREBLE
        );
    }

    #[test]
    fn every_block_kind_and_lane_setting_opens_and_writes_back() {
        use crate::chain::Processor;
        let project = parse(EFFECTS, &folder()).expect("the project opens");
        let roots = project.chain.roots();
        let processors: Vec<Processor> = roots.iter().map(|n| n.processor).collect();
        assert_eq!(
            processors,
            [
                Processor::Gain,
                Processor::Delay,
                Processor::Reverb,
                Processor::Compressor,
                Processor::Nam,
                Processor::NoiseGate,
                Processor::Compressor,
            ]
        );
        assert_eq!(setting(&roots[0], parameters::GAIN), 3.5);
        assert!(roots[1].bypassed);
        assert_eq!(setting(&roots[1], parameters::DELAY_TIME), 350.0);
        assert_eq!(setting(&roots[1], parameters::DELAY_FEEDBACK), 40.0);
        assert_eq!(setting(&roots[1], parameters::DELAY_MIX), 25.0);
        assert_eq!(
            setting(&roots[1], parameters::DELAY_MODE),
            parameters::OFFSET
        );
        assert_eq!(setting(&roots[1], parameters::DELAY_WIDTH), 60.0);
        assert_eq!(setting(&roots[1], parameters::DELAY_RIGHT_FIRST), 1.0);
        assert_eq!(setting(&roots[1], parameters::DELAY_SPREAD), 35.0);
        assert_eq!(setting(&roots[1], parameters::DELAY_RIGHT_AHEAD), 1.0);
        assert_eq!(setting(&roots[2], parameters::REVERB_DECAY), 72.5);
        assert_eq!(setting(&roots[2], parameters::REVERB_DAMPING), 30.0);
        assert_eq!(setting(&roots[2], parameters::REVERB_MIX), 20.0);
        assert_eq!(setting(&roots[2], parameters::REVERB_WIDTH), 35.0);
        assert_eq!(
            setting(&roots[2], parameters::REVERB_TYPE),
            parameters::PLATE
        );
        assert_eq!(setting(&roots[3], parameters::COMPRESSOR_THRESHOLD), -24.0);
        assert_eq!(setting(&roots[3], parameters::COMPRESSOR_RATIO), 6.0);
        assert_eq!(setting(&roots[3], parameters::COMPRESSOR_ATTACK), 5.0);
        assert_eq!(setting(&roots[3], parameters::COMPRESSOR_RELEASE), 150.0);
        assert_eq!(setting(&roots[3], parameters::COMPRESSOR_OUTPUT_GAIN), 2.5);
        // A Studio compressor keeps the value its Pedal type was left with.
        assert_eq!(
            setting(&roots[3], parameters::COMPRESSOR_TYPE),
            parameters::STUDIO
        );
        assert_eq!(setting(&roots[3], parameters::PEDAL_SUSTAIN), 2.5);
        assert_eq!(
            setting(&roots[6], parameters::COMPRESSOR_TYPE),
            parameters::PEDAL
        );
        assert_eq!(setting(&roots[5], parameters::GATE_THRESHOLD), -62.5);
        assert_eq!(setting(&roots[5], parameters::GATE_RELEASE), 15.0);
        assert_eq!(setting(&roots[5], parameters::GATE_HOLD), 120.0);
        assert_eq!(setting(&roots[5], parameters::GATE_RANGE), 35.5);
        assert_eq!(setting(&roots[6], parameters::PEDAL_SUSTAIN), 7.5);
        assert_eq!(
            setting(&roots[6], parameters::PEDAL_ATTACK),
            parameters::SLOW
        );
        assert_eq!(setting(&roots[6], parameters::PEDAL_MIX), 60.0);
        assert_eq!(setting(&roots[6], parameters::PEDAL_LEVEL), -3.5);

        let section = &roots[4];
        assert_eq!(section.kind, NodeKind::Section);
        assert_eq!(setting(section, parameters::COMPENSATE), 0.0);
        let (first, second) = (&section.children[0], &section.children[1]);
        assert_eq!(setting(first, parameters::GAIN), -3.0);
        assert_eq!(setting(first, parameters::PAN), -0.5);
        assert_eq!(setting(first, parameters::INVERT), 1.0);
        assert_eq!(setting(first, parameters::LANE_DELAY), 1.5);
        assert_eq!(setting(first, parameters::MUTE), 0.0);
        assert_eq!(first.children[0].processor, Processor::Gain);
        assert_eq!(setting(&first.children[0], parameters::GAIN), -2.0);
        assert_eq!(setting(second, parameters::MUTE), 1.0);
        assert_eq!(setting(second, parameters::SOLO), 1.0);
        assert_eq!(setting(second, parameters::PAN), 0.25);

        let written = to_json(&project, &folder());
        assert_eq!(parse(&written, &folder()), Ok(project.clone()));
        let document: Value = serde_json::from_slice(&written).unwrap();
        let roots = &document["board"]["roots"];
        let keys: Vec<Option<&str>> = (0..7).map(|i| roots[i]["processor"].as_str()).collect();
        assert_eq!(
            keys,
            [
                "gain",
                "delay",
                "reverb",
                "compressor",
                "nam",
                "noise-gate",
                "compressor"
            ]
            .map(Some)
        );
        assert_eq!(roots[2]["parameters"]["reverb.width.percent"], 35.0);
        assert_eq!(roots[6]["parameters"]["pedal.compressor.sustain"], 7.5);
        assert_eq!(roots[6]["parameters"]["pedal.compressor.attack"], 1.0);
        assert_eq!(roots[3]["parameters"]["compressor.type"], 1.0);
        assert_eq!(roots[3]["parameters"]["pedal.compressor.sustain"], 2.5);
        assert_eq!(roots[5]["parameters"]["gate.threshold.db"], -62.5);
        assert_eq!(roots[2]["parameters"]["reverb.type"], 2.0);
        assert_eq!(roots[1]["parameters"]["delay.mode"], 2.0);
        assert_eq!(roots[1]["parameters"]["delay.width.percent"], 60.0);
        assert_eq!(roots[1]["parameters"]["delay.right.first"], 1.0);
        assert_eq!(roots[1]["parameters"]["delay.spread.ms"], 35.0);
        assert_eq!(roots[1]["parameters"]["delay.right.ahead"], 1.0);
        assert_eq!(roots[4]["parameters"]["parallel.compensate"], 0);
        assert_eq!(roots[4]["children"][0]["processor"], "nam");
        assert_eq!(roots[4]["children"][0]["parameters"]["lane.pan"], -0.5);
        assert_eq!(roots[4]["children"][0]["parameters"]["lane.delay.ms"], 1.5);
        assert_eq!(roots[4]["children"][1]["parameters"]["lane.solo"], 1);
    }

    #[test]
    fn a_written_project_reads_back_the_same_with_its_identities() {
        let project = parse(PROJECT, &folder()).unwrap();
        let written = to_json(&project, &folder());
        assert_eq!(parse(&written, &folder()), Ok(project.clone()));
        // Elsewhere, the assets are found where they were.
        let other = folder().join("elsewhere");
        let moved = parse(&to_json(&project, &other), &other).unwrap();
        assert_eq!(moved, project);
    }

    #[test]
    fn the_written_document_has_the_shape_namplivi_reads() {
        let project = parse(PROJECT, &folder()).unwrap();
        let written: Value = serde_json::from_slice(&to_json(&project, &folder())).unwrap();
        assert_eq!(written["version"], 6);
        let mut sections: Vec<&str> = written
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        sections.sort_unstable();
        assert_eq!(sections, ["board", "version"]);
        let amp = &written["board"]["roots"][0];
        let mut fields: Vec<&str> = amp
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        fields.sort_unstable();
        let mut expected = NODE_FIELDS.to_vec();
        expected.sort_unstable();
        assert_eq!(fields, expected);
        assert_eq!(amp["id"], "2f1c6a0e-8b7d-4c3a-9e21-5d4f6a7b8c90");
        assert_eq!(amp["processor"], "nam");
        // Relative to the project's folder, its steps joined by slashes on every system.
        assert_eq!(amp["model"]["path"], "models/Clean amp.nam");
        assert_eq!(amp["model"]["assumedSampleRate"], Value::Null);
        assert_eq!(
            amp["parameters"],
            json!({ "gain.db": -6.5, "nam.output.mode": 1 })
        );
        let section = &written["board"]["roots"][1];
        assert_eq!(section["kind"], "split");
        assert_eq!(section["children"][0]["kind"], "lane");
        assert_eq!(section["children"][0]["parameters"], serde_json::json!({}));
        // Another drive: the whole path.
        assert_eq!(
            section["children"][0]["children"][0]["model"]["path"],
            "D:\\Tones\\Lead.nam"
        );
    }

    /// The document with its first model at `path`, a whole path.
    fn with_model_at(path: &Path) -> Vec<u8> {
        let written = serde_json::to_string(&path.display().to_string()).unwrap();
        edited("\"models/Clean amp.nam\"", &written)
    }

    /// The first model's path once the project is written in `folder` and read back from there.
    fn written_and_read_back(project: &Project) -> String {
        let read = parse(&to_json(project, &folder()), &folder()).unwrap();
        assert_eq!(&read, project);
        read.chain.roots()[0].model.as_ref().unwrap().path.clone()
    }

    /// Windows and macOS write the same document and read it the same way: a relative path,
    /// written with slashes, opens on the other system with the same assets.
    #[test]
    fn a_project_written_on_one_system_opens_on_the_other() {
        let project = parse(PROJECT, &folder()).unwrap();
        let written: Value = serde_json::from_slice(&to_json(&project, &folder())).unwrap();
        assert_eq!(
            written["board"]["roots"][0]["model"]["path"],
            "models/Clean amp.nam"
        );
        let nested = folder().join("tones").join("live").join("Clean amp.nam");
        let project = parse(&with_model_at(&nested), &folder()).unwrap();
        let written: Value = serde_json::from_slice(&to_json(&project, &folder())).unwrap();
        assert_eq!(
            written["board"]["roots"][0]["model"]["path"],
            "tones/live/Clean amp.nam"
        );
        let above = folder()
            .parent()
            .unwrap()
            .join("shared")
            .join("Clean amp.nam");
        let project = parse(&with_model_at(&above), &folder()).unwrap();
        let written: Value = serde_json::from_slice(&to_json(&project, &folder())).unwrap();
        assert_eq!(
            written["board"]["roots"][0]["model"]["path"],
            "../shared/Clean amp.nam"
        );
        let read = parse(PROJECT, &folder()).unwrap();
        let model = read.chain.roots()[0].model.as_ref().unwrap();
        assert_eq!(
            PathBuf::from(&model.path),
            folder().join("models").join("Clean amp.nam")
        );
    }

    /// A project as Namplivi writes it on Windows: three models on the project's drive, one on
    /// another drive.
    const WRITTEN_ON_WINDOWS: &[u8] =
        include_bytes!("../tests/fixtures/project-written-on-windows.json");
    /// A project as Namplivi writes it on macOS: every model is on the folder's root, the last one
    /// on another volume.
    const WRITTEN_ON_MACOS: &[u8] =
        include_bytes!("../tests/fixtures/project-written-on-macos.json");

    /// The models' paths of `project`, block by block.
    fn model_paths(project: &Project) -> Vec<PathBuf> {
        project
            .chain
            .roots()
            .iter()
            .map(|block| PathBuf::from(&block.model.as_ref().unwrap().path))
            .collect()
    }

    /// The paths both systems write alike, as they open on this machine.
    fn shared_paths() -> Vec<PathBuf> {
        vec![
            folder().join("models").join("Clean amp.nam"),
            folder().join("tones").join("live").join("Lead.nam"),
            folder().parent().unwrap().join("shared").join("Crunch.nam"),
        ]
    }

    #[test]
    fn a_project_written_on_windows_opens_on_either_system_with_the_same_models() {
        let project = parse(WRITTEN_ON_WINDOWS, &folder()).expect("the project opens");
        let paths = model_paths(&project);
        assert_eq!(paths[..3], shared_paths());
        // Another drive is a whole path on Windows, and on macOS a name no file of the folder
        // has: the model is missing there, and the project opens all the same.
        let other_drive = PathBuf::from(r"D:\Tones\Solo.nam");
        if cfg!(windows) {
            assert_eq!(paths[3], other_drive);
        } else {
            assert_eq!(paths[3], folder().join(other_drive));
        }
    }

    #[test]
    fn a_project_written_on_macos_opens_on_either_system_with_the_same_models() {
        let project = parse(WRITTEN_ON_MACOS, &folder()).expect("the project opens");
        let paths = model_paths(&project);
        assert_eq!(paths[..3], shared_paths());
        let volumes = folder().ancestors().nth(3).unwrap().join("Volumes");
        assert_eq!(paths[3], volumes.join("Tones").join("Solo.nam"));
    }

    /// What either system writes for a project read from the other's document is that document.
    #[test]
    fn a_project_from_either_system_is_written_back_as_it_came() {
        for document in [WRITTEN_ON_WINDOWS, WRITTEN_ON_MACOS] {
            let project = parse(document, &folder()).unwrap();
            let written: Value = serde_json::from_slice(&to_json(&project, &folder())).unwrap();
            let expected: Value = serde_json::from_slice(document).unwrap();
            assert_eq!(written, expected);
        }
    }

    /// On macOS a backslash is a character of a name: the model comes back with that name, not in
    /// a folder. On Windows it separates folders, and the model comes back in them.
    #[test]
    fn a_model_whose_name_holds_a_backslash_comes_back_as_it_was() {
        let path = folder().join(r"models\Clean amp.nam");
        let project = parse(&with_model_at(&path), &folder()).unwrap();
        assert_eq!(written_and_read_back(&project), path.display().to_string());
    }

    /// A name that starts with a backslash, which only macOS allows, is no path on the current
    /// drive there: the project macOS writes for it opens there with that name. On Windows the same
    /// text is a path on the current drive, which no project names.
    #[test]
    fn a_model_whose_name_starts_with_a_backslash_comes_back_as_it_was_on_macos() {
        let document = edited("\"models/Clean amp.nam\"", r#""\\Clean amp.nam""#);
        if cfg!(windows) {
            assert!(matches!(
                parse(&document, &folder()),
                Err(ProjectError::Damaged(_))
            ));
            return;
        }
        let project = parse(&document, &folder()).unwrap();
        let written: Value = serde_json::from_slice(&to_json(&project, &folder())).unwrap();
        assert_eq!(
            written["board"]["roots"][0]["model"]["path"],
            r"\Clean amp.nam"
        );
        assert_eq!(
            written_and_read_back(&project),
            format!("{}/\\Clean amp.nam", folder().display())
        );
    }
}
