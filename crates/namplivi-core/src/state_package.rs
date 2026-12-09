//! The state package of one plugin instance: what the host's session keeps of it, and what the
//! plugin plays without the application.
//!
//! Layout, little-endian: the magic `NPLVSTAT`, the format number (u32), the length of the body
//! (u64), then the body as one zlib stream. The body is the length of the manifest (u32), the
//! manifest (JSON), then the content of every file the manifest lists, in its order. The manifest
//! holds the instance's identifier, the project's name, the input mode, the project document, the
//! plan, and the files by fingerprint and size. Each model and impulse response is stored once,
//! however many blocks use it. The plan names its files by fingerprint only: its paths are empty,
//! and the plugin points them at its own copies.
//!
//! The plugin reads this layout in `plugin/state_package.h`; both change together, under a
//! new format number.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::Path;

use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use serde_json::{Value, json};

use crate::chain::Node;
use crate::plan::plan_json;
use crate::project::{self, Project};
use crate::tabs::InstanceId;
use crate::text::t;

pub const MAGIC: &[u8; 8] = b"NPLVSTAT";
/// The format this core writes and reads.
pub const FORMAT: u32 = 1;
/// The largest body a package may announce: the engine's own budgets (256 MiB of models, the
/// impulse responses' share) stay well below it.
pub const MAX_BODY_BYTES: u64 = 512 * 1024 * 1024;
/// The largest manifest: a project document is at most [`project::MAX_BYTES`].
pub const MAX_MANIFEST_BYTES: usize = 2 * project::MAX_BYTES;
const HEADER_BYTES: usize = 8 + 4 + 8;

/// How the instance takes a stereo input; a mono input is taken as it is, whatever the mode. The
/// output stays stereo. It is the instance's own setting, never a parameter of the host.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum InputMode {
    /// The mean of both channels: one signal through the chain.
    #[default]
    Average,
    Left,
    Right,
    /// Each channel through the chain on its own, every NAM block with one model per channel.
    DualMono,
}

impl InputMode {
    /// Every mode, in the order the interface offers them.
    pub const ALL: [InputMode; 4] = [
        InputMode::Average,
        InputMode::Left,
        InputMode::Right,
        InputMode::DualMono,
    ];

    /// The mode's name in the manifest, which the plugin reads (`plugin/state_package.cpp`).
    pub fn as_str(self) -> &'static str {
        match self {
            InputMode::Average => "average",
            InputMode::Left => "left",
            InputMode::Right => "right",
            InputMode::DualMono => "dualMono",
        }
    }

    pub fn parse(text: &str) -> Option<InputMode> {
        InputMode::ALL
            .into_iter()
            .find(|mode| mode.as_str() == text)
    }

    /// The mode as the interface names it.
    pub fn label(self) -> String {
        match self {
            InputMode::Average => t("Average of both channels"),
            InputMode::Left => t("Left only"),
            InputMode::Right => t("Right only"),
            InputMode::DualMono => t("Dual mono"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PackageError {
    /// A file of the chain could not be read: its path and the system's words.
    Read(String, String),
    /// Not a package, or a damaged one: what was wrong.
    Damaged(String),
    /// A package of another format number.
    UnknownFormat(u32),
    TooLarge,
}

/// A package read back in full.
#[derive(Clone, Debug, PartialEq)]
pub struct Contents {
    pub instance: InstanceId,
    pub name: String,
    pub input_mode: InputMode,
    /// The project document, as a project file holds it.
    pub project: Value,
    /// The plan, its paths empty.
    pub plan: Value,
    /// Each file once, by fingerprint (lower-case hexadecimal), in the order stored.
    pub files: Vec<(String, Vec<u8>)>,
}

/// Makes the package of `project` for the instance `instance`, which takes its input as
/// `input_mode` says. Asset paths in the document are
/// written relative to `folder` when they are on its drive, as a project file writes them.
/// `read` gives the content of the file at a path of the chain, whose fingerprint it is also given;
/// the fingerprint the chain holds for it is trusted here and checked by the plugin.
pub fn build(
    project: &Project,
    folder: &Path,
    name: &str,
    instance: &InstanceId,
    input_mode: InputMode,
    read: &mut dyn FnMut(&str, &str) -> std::io::Result<Vec<u8>>,
) -> Result<Vec<u8>, PackageError> {
    let mut paths = BTreeMap::new();
    let mut order = Vec::new();
    for node in project.chain.nodes() {
        for (path, sha256) in assets(node) {
            let key = sha256.to_ascii_lowercase();
            if !paths.contains_key(&key) {
                paths.insert(key.clone(), path.to_string());
                order.push(key);
            }
        }
    }
    let mut files = Vec::with_capacity(order.len());
    for sha256 in &order {
        let path = &paths[sha256];
        let bytes =
            read(path, sha256).map_err(|e| PackageError::Read(path.clone(), e.to_string()))?;
        files.push((sha256.clone(), bytes));
    }
    let document: Value = serde_json::from_slice(&project::to_json(project, folder))
        .expect("a project document is JSON");
    let mut plan: Value = serde_json::from_str(&plan_json(&project.chain)).expect("a plan is JSON");
    forget_paths(&mut plan);
    let manifest = json!({
        "instance": instance.0,
        "name": name,
        "inputMode": input_mode.as_str(),
        "project": document,
        "plan": plan,
        "files": files
            .iter()
            .map(|(sha256, bytes)| json!({ "sha256": sha256, "size": bytes.len() }))
            .collect::<Vec<_>>(),
    });
    let manifest = serde_json::to_vec(&manifest).expect("a JSON value always writes");
    if manifest.len() > MAX_MANIFEST_BYTES {
        return Err(PackageError::TooLarge);
    }
    let mut body = Vec::new();
    body.extend_from_slice(&(manifest.len() as u32).to_le_bytes());
    body.extend_from_slice(&manifest);
    for (_, bytes) in &files {
        body.extend_from_slice(bytes);
    }
    if body.len() as u64 > MAX_BODY_BYTES {
        return Err(PackageError::TooLarge);
    }
    let mut package = Vec::with_capacity(HEADER_BYTES + body.len() / 2);
    package.extend_from_slice(MAGIC);
    package.extend_from_slice(&FORMAT.to_le_bytes());
    package.extend_from_slice(&(body.len() as u64).to_le_bytes());
    let mut encoder = ZlibEncoder::new(package, Compression::default());
    encoder.write_all(&body).expect("writing to memory");
    Ok(encoder.finish().expect("writing to memory"))
}

/// Reads and validates a whole package: header, compressed body, manifest, every file's size,
/// and every file of the plan present.
pub fn read(package: &[u8]) -> Result<Contents, PackageError> {
    let damaged = |reason: &str| PackageError::Damaged(reason.to_string());
    if package.len() < HEADER_BYTES || &package[..8] != MAGIC {
        return Err(damaged("not a state package"));
    }
    let format = u32::from_le_bytes(package[8..12].try_into().expect("4 bytes"));
    if format != FORMAT {
        return Err(PackageError::UnknownFormat(format));
    }
    let length = u64::from_le_bytes(package[12..20].try_into().expect("8 bytes"));
    if length > MAX_BODY_BYTES {
        return Err(PackageError::TooLarge);
    }
    let mut decoder = ZlibDecoder::new(&package[HEADER_BYTES..]);
    let mut body = Vec::new();
    (&mut decoder)
        .take(length + 1)
        .read_to_end(&mut body)
        .map_err(|e| PackageError::Damaged(format!("body: {e}")))?;
    if body.len() as u64 != length {
        return Err(damaged("body length"));
    }
    if decoder.total_in() as usize != package.len() - HEADER_BYTES {
        return Err(damaged("bytes after the body"));
    }
    if body.len() < 4 {
        return Err(damaged("manifest length"));
    }
    let manifest_length = u32::from_le_bytes(body[..4].try_into().expect("4 bytes")) as usize;
    if manifest_length > MAX_MANIFEST_BYTES || manifest_length > body.len() - 4 {
        return Err(damaged("manifest length"));
    }
    let manifest: Value = serde_json::from_slice(&body[4..4 + manifest_length])
        .map_err(|e| PackageError::Damaged(format!("manifest: {e}")))?;
    let text = |key: &str| {
        manifest
            .get(key)
            .and_then(Value::as_str)
            .map(str::to_string)
            .ok_or_else(|| PackageError::Damaged(format!("manifest: {key}")))
    };
    let (instance, name, input_mode) = (text("instance")?, text("name")?, text("inputMode")?);
    let input_mode = InputMode::parse(&input_mode).ok_or_else(|| damaged("manifest: inputMode"))?;
    let project = manifest
        .get("project")
        .filter(|p| p.is_object())
        .cloned()
        .ok_or_else(|| damaged("manifest: project"))?;
    let plan = manifest
        .get("plan")
        .filter(|p| p.is_array())
        .cloned()
        .ok_or_else(|| damaged("manifest: plan"))?;
    let listed = manifest
        .get("files")
        .and_then(Value::as_array)
        .ok_or_else(|| damaged("manifest: files"))?;
    let mut offset = 4 + manifest_length;
    let mut files = Vec::with_capacity(listed.len());
    for file in listed {
        let sha256 = file
            .get("sha256")
            .and_then(Value::as_str)
            .filter(|h| is_fingerprint(h))
            .ok_or_else(|| damaged("manifest: file fingerprint"))?;
        let size = file
            .get("size")
            .and_then(Value::as_u64)
            .ok_or_else(|| damaged("manifest: file size"))? as usize;
        if size > body.len() - offset || files.iter().any(|(h, _): &(String, _)| h == sha256) {
            return Err(damaged("manifest: files"));
        }
        files.push((sha256.to_string(), body[offset..offset + size].to_vec()));
        offset += size;
    }
    if offset != body.len() {
        return Err(damaged("files length"));
    }
    let mut missing = false;
    visit_assets(&plan, &mut |asset| {
        let found = asset
            .get("sha256")
            .and_then(Value::as_str)
            .is_some_and(|h| files.iter().any(|(f, _)| f.eq_ignore_ascii_case(h)));
        missing |= !found;
    });
    if missing {
        return Err(damaged("a file of the plan is missing"));
    }
    Ok(Contents {
        instance: InstanceId(instance),
        name,
        input_mode,
        project,
        plan,
        files,
    })
}

fn assets(node: &Node) -> impl Iterator<Item = (&str, &str)> {
    let model = node
        .model
        .as_ref()
        .map(|m| (m.path.as_str(), m.sha256.as_str()));
    let response = node
        .impulse_response
        .as_ref()
        .map(|ir| (ir.path.as_str(), ir.sha256.as_str()));
    model.into_iter().chain(response)
}

fn is_fingerprint(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit())
}

fn visit_assets(plan: &Value, visit: &mut dyn FnMut(&Value)) {
    for node in plan.as_array().into_iter().flatten() {
        for key in ["model", "impulseResponse"] {
            if let Some(asset) = node.get(key).filter(|a| a.is_object()) {
                visit(asset);
            }
        }
        if let Some(children) = node.get("children") {
            visit_assets(children, visit);
        }
    }
}

fn forget_paths(plan: &mut Value) {
    for node in plan.as_array_mut().into_iter().flatten() {
        for key in ["model", "impulseResponse"] {
            if let Some(asset) = node.get_mut(key).and_then(Value::as_object_mut) {
                asset.insert("path".into(), json!(""));
            }
        }
        if let Some(children) = node.get_mut("children") {
            forget_paths(children);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chain::{Chain, Processor};
    use crate::impulse::ImpulseResponseAsset;
    use crate::model::ModelAsset;
    use sha2::{Digest, Sha256};
    use std::path::PathBuf;

    fn repository() -> PathBuf {
        let core = Path::new(env!("CARGO_MANIFEST_DIR"));
        core.parent().and_then(Path::parent).unwrap().to_path_buf()
    }

    fn fixture(parts: &[&str]) -> PathBuf {
        parts
            .iter()
            .fold(repository().join("fixtures"), |p, part| p.join(part))
    }

    fn fingerprint(bytes: &[u8]) -> String {
        Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    fn model(name: &str) -> ModelAsset {
        let path = fixture(&["models", name]);
        ModelAsset {
            sha256: fingerprint(&std::fs::read(&path).unwrap()),
            path: path.display().to_string(),
            assumed_sample_rate: None,
            submodel: None,
        }
    }

    fn amp(name: &str, file: &str) -> Node {
        Node {
            model: Some(model(file)),
            ..Node::block(name)
        }
    }

    fn project(roots: Vec<Node>) -> Project {
        Project {
            chain: Chain::new(roots).unwrap(),
        }
    }

    fn package(project: &Project) -> Vec<u8> {
        build(
            project,
            Path::new(""),
            "Essai",
            &InstanceId("instance-1".into()),
            InputMode::Average,
            &mut |path, _| std::fs::read(path),
        )
        .unwrap()
    }

    #[test]
    fn a_model_used_twice_is_stored_once() {
        let chain = project(vec![
            amp("A", "empty-prelu-wavenet.nam"),
            amp("B", "empty-prelu-wavenet.nam"),
        ]);
        let contents = read(&package(&chain)).unwrap();
        assert_eq!(contents.files.len(), 1);
        let file = std::fs::read(fixture(&["models", "empty-prelu-wavenet.nam"]));
        assert_eq!(contents.files[0].1, file.unwrap());
    }

    #[test]
    fn the_package_is_compressed() {
        let chain = project(vec![
            amp("A", "empty-prelu-wavenet.nam"),
            amp("B", "empty-dilations-wavenet.nam"),
        ]);
        let bytes = package(&chain);
        let body = u64::from_le_bytes(bytes[12..20].try_into().unwrap()) as usize;
        let files: usize = read(&bytes).unwrap().files.iter().map(|f| f.1.len()).sum();
        assert!(files > 7000, "{files}");
        assert!(bytes.len() < body / 2, "{} of {body}", bytes.len());
    }

    #[test]
    fn the_package_carries_its_format_number_and_another_is_refused() {
        let mut bytes = package(&project(vec![amp("A", "fir.nam")]));
        assert_eq!(&bytes[..8], b"NPLVSTAT");
        assert_eq!(bytes[8..12], 1u32.to_le_bytes());
        bytes[8] = 2;
        assert_eq!(read(&bytes), Err(PackageError::UnknownFormat(2)));
    }

    #[test]
    fn reading_gives_back_the_instance_the_document_and_the_plan_by_fingerprint() {
        let a = amp("A", "fir.nam");
        let mut cabinet = Node::block("B");
        let wav = fixture(&["levels", "nam-meter", "delayed-stereo.wav"]);
        let wav_bytes = std::fs::read(&wav).unwrap();
        cabinet.model = Some(model("half-scale.nam"));
        cabinet.impulse_response = Some(ImpulseResponseAsset {
            path: wav.display().to_string(),
            sha256: fingerprint(&wav_bytes),
            sample_rate: 48000,
            channels: 2,
            frames: 16,
            cabinet: true,
        });
        let gain = Node::block_of(Processor::Gain, "G");
        let chain = project(vec![a.clone(), gain, cabinet.clone()]);
        let contents = read(&package(&chain)).unwrap();
        assert_eq!(contents.instance, InstanceId("instance-1".into()));
        assert_eq!(contents.name, "Essai");
        assert_eq!(contents.input_mode, InputMode::Average);
        let reread = project::parse(
            &serde_json::to_vec(&contents.project).unwrap(),
            Path::new(""),
        );
        assert_eq!(reread, Ok(chain.clone()));
        assert_eq!(contents.plan[0]["model"]["path"], "");
        assert_eq!(
            contents.plan[0]["model"]["sha256"],
            a.model.as_ref().unwrap().sha256
        );
        assert_eq!(contents.plan[2]["impulseResponse"]["path"], "");
        let hashes: Vec<&str> = contents.files.iter().map(|f| f.0.as_str()).collect();
        assert_eq!(
            hashes,
            [
                a.model.unwrap().sha256.as_str(),
                cabinet.model.unwrap().sha256.as_str(),
                cabinet.impulse_response.unwrap().sha256.as_str(),
            ]
        );
        assert_eq!(contents.files[2].1, wav_bytes);
    }

    #[test]
    fn each_input_mode_goes_round_the_package_and_an_unknown_one_is_refused() {
        let chain = project(vec![amp("A", "fir.nam")]);
        for (mode, text) in [
            (InputMode::Average, "average"),
            (InputMode::Left, "left"),
            (InputMode::Right, "right"),
            (InputMode::DualMono, "dualMono"),
        ] {
            let bytes = build(
                &chain,
                Path::new(""),
                "Essai",
                &InstanceId("i".into()),
                mode,
                &mut |path, _| std::fs::read(path),
            )
            .unwrap();
            let contents = read(&bytes).unwrap();
            assert_eq!(contents.input_mode, mode);
            assert_eq!(manifest(&bytes)["inputMode"], text);
        }
        let unknown = with_manifest(&package(&chain), |m| m["inputMode"] = json!("surround"));
        assert_eq!(
            read(&unknown),
            Err(PackageError::Damaged("manifest: inputMode".into()))
        );
    }

    fn manifest(package: &[u8]) -> Value {
        let mut body = Vec::new();
        ZlibDecoder::new(&package[HEADER_BYTES..])
            .read_to_end(&mut body)
            .unwrap();
        let length = u32::from_le_bytes(body[..4].try_into().unwrap()) as usize;
        serde_json::from_slice(&body[4..4 + length]).unwrap()
    }

    /// `package` with its manifest changed by `change`, its files kept.
    fn with_manifest(package: &[u8], change: impl FnOnce(&mut Value)) -> Vec<u8> {
        let mut body = Vec::new();
        ZlibDecoder::new(&package[HEADER_BYTES..])
            .read_to_end(&mut body)
            .unwrap();
        let length = u32::from_le_bytes(body[..4].try_into().unwrap()) as usize;
        let mut manifest: Value = serde_json::from_slice(&body[4..4 + length]).unwrap();
        change(&mut manifest);
        let manifest = serde_json::to_vec(&manifest).unwrap();
        let mut changed = (manifest.len() as u32).to_le_bytes().to_vec();
        changed.extend_from_slice(&manifest);
        changed.extend_from_slice(&body[4 + length..]);
        let mut out = package[..12].to_vec();
        out.extend_from_slice(&(changed.len() as u64).to_le_bytes());
        let mut encoder = ZlibEncoder::new(out, Compression::default());
        encoder.write_all(&changed).unwrap();
        encoder.finish().unwrap()
    }

    #[test]
    fn a_damaged_package_is_refused() {
        let bytes = package(&project(vec![
            amp("A", "fir.nam"),
            amp("B", "empty-prelu-wavenet.nam"),
        ]));
        let middle = bytes.len() / 2;
        let mut flipped = bytes.clone();
        flipped[middle] ^= 0x40;
        assert!(matches!(read(&flipped), Err(PackageError::Damaged(_))));
        assert!(matches!(
            read(&bytes[..bytes.len() - 3]),
            Err(PackageError::Damaged(_))
        ));
        let mut longer = bytes.clone();
        longer.push(0);
        assert!(matches!(read(&longer), Err(PackageError::Damaged(_))));
        assert!(matches!(read(b"NPLV"), Err(PackageError::Damaged(_))));
        let mut lying = bytes.clone();
        lying[12] ^= 1;
        assert!(matches!(read(&lying), Err(PackageError::Damaged(_))));
        assert!(read(&bytes).is_ok());
    }

    #[test]
    fn a_file_that_cannot_be_read_fails_the_package_with_its_path() {
        let mut lost = amp("A", "fir.nam");
        lost.model.as_mut().unwrap().path = "C:/nowhere/lost.nam".into();
        let result = build(
            &project(vec![lost]),
            Path::new(""),
            "Essai",
            &InstanceId("i".into()),
            InputMode::Average,
            &mut |path, _| std::fs::read(path),
        );
        assert!(
            matches!(result, Err(PackageError::Read(path, _)) if path == "C:/nowhere/lost.nam")
        );
    }

    /// The plugin's tests restore `fixtures/plugin/state.npst`. It must be what this core
    /// makes of `chain.namplivi`; `NAMPLIVI_WRITE_FIXTURES=1` writes it again.
    #[test]
    fn the_plugins_fixture_package_is_what_the_core_makes() {
        let folder = fixture(&["plugin"]);
        let project = project::load(&folder.join("chain.namplivi")).unwrap();
        let made = build(
            &project,
            &std::path::absolute(&folder).unwrap(),
            "chaîne d'essai",
            &InstanceId("fixture-instance".into()),
            InputMode::Average,
            &mut |path, _| std::fs::read(path),
        )
        .unwrap();
        let fixture = folder.join("state.npst");
        if std::env::var_os("NAMPLIVI_WRITE_FIXTURES").is_some() {
            std::fs::write(&fixture, &made).unwrap();
        }
        assert!(
            std::fs::read(&fixture).unwrap() == made,
            "state.npst is stale"
        );
        let contents = read(&made).unwrap();
        assert_eq!(contents.files.len(), 3);
    }
}
