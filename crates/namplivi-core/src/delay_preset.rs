//! A delay's own presets: every setting of a delay block and the loop model it plays, kept by name
//! in `Documents/Namplivi/Delay presets`, one file each. The presets built into the delay's
//! Preset setting set its character; these keep a whole delay, tempo sync and model included.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::chain::{Node, NodeKind, Processor};
use crate::model::ModelAsset;
use crate::parameters;
use crate::text::{fill, t};

/// The extension of a delay preset's file.
pub const EXTENSION: &str = "namplivi-delay";

/// The folder of the delay presets in the user's documents. Not translated, as the other folders.
pub fn folder(documents: &Path) -> PathBuf {
    documents.join("Namplivi").join("Delay presets")
}

/// A delay preset: its settings by id, and its loop model if it has one.
#[derive(Clone, Debug, PartialEq)]
pub struct DelayPreset {
    pub values: Vec<(String, f64)>,
    pub model: Option<ModelAsset>,
}

/// Why a preset file cannot be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Damaged(pub String);

/// The preset of `node`, a delay block: every setting it holds but the built-in preset, which is
/// only a way to set them, and its loop model. `None` for another node.
pub fn of(node: &Node) -> Option<DelayPreset> {
    if node.kind != NodeKind::Block || node.processor != Processor::Delay {
        return None;
    }
    let values = parameters::for_node(node)
        .iter()
        .filter(|d| d.id != parameters::DELAY_PRESET)
        .map(|d| (d.id.to_string(), node.parameters.value(d)))
        .collect();
    Some(DelayPreset {
        values,
        model: node.model.clone(),
    })
}

/// The preset's file content.
pub fn write(preset: &DelayPreset) -> String {
    let values: Map<String, Value> = preset
        .values
        .iter()
        .map(|(id, value)| (id.clone(), json!(value)))
        .collect();
    let model = preset.model.as_ref().map(|m| {
        json!({
            "path": m.path,
            "sha256": m.sha256,
            "assumedSampleRate": m.assumed_sample_rate,
            "submodel": m.submodel,
        })
    });
    let document = json!({ "version": 1, "parameters": values, "model": model });
    serde_json::to_string_pretty(&document).expect("a preset is plain JSON") + "\n"
}

/// The preset `text` holds. A setting a delay does not have, or a value outside its limits, makes
/// the file damaged; a setting the file lacks keeps its default when the preset is applied.
pub fn read(text: &str) -> Result<DelayPreset, Damaged> {
    let damaged = |what: &str| Damaged(what.to_string());
    let root: Value = serde_json::from_str(text).map_err(|e| Damaged(format!("JSON: {e}")))?;
    let root = root.as_object().ok_or_else(|| damaged("not an object"))?;
    if root.get("version").and_then(Value::as_u64) != Some(1) {
        return Err(damaged("unknown version"));
    }
    let probe = Node::block_of(Processor::Delay, "");
    let mut values = Vec::new();
    let settings = root
        .get("parameters")
        .and_then(Value::as_object)
        .ok_or_else(|| damaged("no parameters"))?;
    for (id, value) in settings {
        let descriptor = parameters::find(&probe, id)
            .filter(|d| d.id != parameters::DELAY_PRESET)
            .ok_or_else(|| Damaged(format!("unknown setting {id:?}")))?;
        let value = value
            .as_f64()
            .filter(|v| descriptor.is_valid(*v))
            .ok_or_else(|| Damaged(format!("{id}: out of range")))?;
        values.push((id.clone(), value));
    }
    let model = match root.get("model") {
        None | Some(Value::Null) => None,
        Some(Value::Object(m)) => {
            let text = |key: &str| {
                m.get(key)
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .ok_or_else(|| Damaged(format!("model: no {key}")))
            };
            let sha256 = text("sha256")?;
            if sha256.len() != 64 || !sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(damaged("model: invalid hash"));
            }
            let assumed_sample_rate = match m.get("assumedSampleRate") {
                None | Some(Value::Null) => None,
                Some(v) => Some(
                    v.as_u64()
                        .and_then(|r| u32::try_from(r).ok())
                        .ok_or_else(|| damaged("model: invalid rate"))?,
                ),
            };
            let submodel = match m.get("submodel") {
                None | Some(Value::Null) => None,
                Some(v) => Some(
                    v.as_u64()
                        .filter(|s| *s < 16)
                        .map(|s| s as u8)
                        .ok_or_else(|| damaged("model: invalid size"))?,
                ),
            };
            Some(ModelAsset {
                path: text("path")?,
                sha256,
                assumed_sample_rate,
                submodel,
            })
        }
        Some(_) => return Err(damaged("model: not an object")),
    };
    Ok(DelayPreset { values, model })
}

/// The file name of the preset `name`, or `None` for a name that cannot be one: empty, or with a
/// character a file name refuses on Windows or macOS, or a dot first.
pub fn file_name(name: &str) -> Option<String> {
    let name = name.trim();
    let refused = |c: char| c.is_control() || "/\\:*?\"<>|".contains(c);
    if name.is_empty() || name.starts_with('.') || name.chars().any(refused) || name.len() > 200 {
        return None;
    }
    Some(format!("{name}.{EXTENSION}"))
}

/// The names of the presets in `folder`, sorted without regard to case; none when it does not
/// exist yet.
pub fn names(folder: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == EXTENSION))
        .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names
}

/// Said when the loop model is taken off a delay.
pub fn removed_text() -> String {
    t("Loop model removed.")
}

/// The title of the dialog that names a preset, and its question.
pub fn save_title() -> String {
    t("Save the delay as a preset")
}

pub fn save_prompt() -> String {
    t("Name of the delay preset:")
}

/// The title of the list of presets, and its question.
pub fn load_title() -> String {
    t("Load a delay preset")
}

pub fn load_prompt() -> String {
    t("Choose a delay preset:")
}

/// Asked before a preset of the same name is written over.
pub fn replace_question(name: &str) -> String {
    // TRANSLATORS: {0} is the name of a delay preset the user saved.
    fill(&t("A delay preset named {0} exists. Replace it?"), &[name])
}

pub fn saved_text(name: &str) -> String {
    // TRANSLATORS: {0} is the name of a delay preset the user saved.
    fill(&t("Delay preset {0} saved."), &[name])
}

pub fn loaded_text(name: &str) -> String {
    // TRANSLATORS: {0} is the name of a delay preset the user saved.
    fill(&t("Delay preset {0} set."), &[name])
}

pub fn invalid_name_text() -> String {
    t("A preset's name cannot be empty, start with a dot or hold any of / \\ : * ? \" < > |.")
}

pub fn not_saved_text() -> String {
    t("The delay preset could not be saved.")
}

pub fn unreadable_text(name: &str) -> String {
    // TRANSLATORS: {0} is the name of a delay preset the user saved.
    fill(&t("The delay preset {0} cannot be read."), &[name])
}

pub fn none_saved_text() -> String {
    t("No delay preset is saved yet: save one first.")
}

/// Said when a preset's loop model is not found again as it was saved: the delay plays without.
/// `shortcut` is the model browser's chord, as the system writes it.
pub fn model_missing_text(file: &str, shortcut: &str) -> String {
    // TRANSLATORS: {0} is the file name of a NAM model; {1} the shortcut of the model browser,
    // Ctrl+M on Windows.
    fill(
        &t(
            "The preset's loop model {0} is missing or has changed: the delay plays without one. {1} chooses it again.",
        ),
        &[file, shortcut],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn delay() -> Node {
        Node::block_of(Processor::Delay, "Delay")
    }

    fn asset() -> ModelAsset {
        ModelAsset {
            path: "/Users/me/Models/Tape.nam".into(),
            sha256: "ab".repeat(32),
            assumed_sample_rate: Some(48_000),
            submodel: Some(2),
        }
    }

    #[test]
    fn a_preset_keeps_every_setting_of_the_delay_and_its_model() {
        let mut node = delay();
        let time = parameters::find(&node, parameters::DELAY_TIME).unwrap();
        node.parameters.set(time, 333.0);
        node.model = Some(asset());
        let preset = of(&node).unwrap();
        assert_eq!(preset.values.len(), parameters::for_node(&node).len() - 1);
        assert!(
            preset
                .values
                .contains(&(parameters::DELAY_TIME.into(), 333.0))
        );
        assert!(
            !preset
                .values
                .iter()
                .any(|(id, _)| id == parameters::DELAY_PRESET)
        );
        // The file keeps the values, in whatever order.
        let mut back = read(&write(&preset)).unwrap();
        let mut sorted = preset.clone();
        back.values.sort_by(|a, b| a.0.cmp(&b.0));
        sorted.values.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(back, sorted);
    }

    #[test]
    fn only_a_delay_block_has_a_preset() {
        assert!(of(&Node::block_of(Processor::Reverb, "Reverb")).is_none());
        assert!(of(&delay()).unwrap().model.is_none());
    }

    #[test]
    fn a_damaged_preset_is_refused() {
        for text in [
            "",
            "[]",
            r#"{"version":2,"parameters":{}}"#,
            r#"{"version":1}"#,
            r#"{"version":1,"parameters":{"reverb.decay.percent":50}}"#,
            r#"{"version":1,"parameters":{"delay.time.ms":5000}}"#,
            r#"{"version":1,"parameters":{"delay.preset":2}}"#,
            r#"{"version":1,"parameters":{},"model":{"path":"a.nam","sha256":"xyz"}}"#,
            r#"{"version":1,"parameters":{},"model":3}"#,
        ] {
            assert!(read(text).is_err(), "{text}");
        }
        let lacking = read(r#"{"version":1,"parameters":{"delay.mix.percent":40}}"#).unwrap();
        assert_eq!(lacking.values, vec![(parameters::DELAY_MIX.into(), 40.0)]);
    }

    #[test]
    fn a_name_is_a_file_name_or_refused() {
        assert_eq!(
            file_name("  Tape echo  "),
            Some("Tape echo.namplivi-delay".into())
        );
        for name in ["", "  ", ".hidden", "a/b", "a\\b", "a:b", "what?", "x\ny"] {
            assert_eq!(file_name(name), None, "{name:?}");
        }
    }

    #[test]
    fn the_names_are_those_of_the_preset_files_sorted() {
        let folder = std::env::temp_dir().join(format!("namplivi-presets-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        for file in [
            "b tape.namplivi-delay",
            "A slap.namplivi-delay",
            "notes.txt",
        ] {
            std::fs::write(folder.join(file), "{}").unwrap();
        }
        assert_eq!(names(&folder), ["A slap", "b tape"]);
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(names(&folder).is_empty());
    }
}
