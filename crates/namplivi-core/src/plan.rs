//! The plan the engine plays: the chain as the engine's JSON. The application sends it to its
//! engine; the plugin's state package carries it.

use serde_json::{Value, json};

use crate::chain::{Chain, Node, NodeKind, Processor};
use crate::parameters;

/// The engine's processor codes, as `engine/api.h` numbers them; containers are `Nam`.
#[derive(Clone, Copy)]
enum EngineProcessor {
    Nam = 0,
    Gain = 1,
    Delay = 2,
    Reverb = 3,
    Compressor = 4,
    NoiseGate = 5,
    PedalCompressor = 6,
    Convolution = 7,
    Modulation = 8,
}

/// The chain as the engine's plan. Kinds: block 0, section 1, lane 2; processors NAM 0, gain 1,
/// delay 2, reverb 3, compressor 4, noise gate 5, pedal compressor 6, convolution 7, modulation 8: a compressor
/// block plays as the engine's compressor or its pedal compressor, by its type. A NAM block
/// without a model is bypassed in the plan: it has nothing to play, and the engine refuses an
/// active NAM block without a model. The effects need none; a convolution block always has its
/// impulse response.
pub fn plan_json(chain: &Chain) -> String {
    plan(chain, true)
}

/// What the engine must load again when it changes: the plan without the parameter values,
/// which the engine's parameter update sends in place, except a delay's mode and a modulation's
/// type, which can change the number of channels they render. Names do not count either.
pub fn structure_json(chain: &Chain) -> String {
    plan(chain, false)
}

/// What the engine plays of a chain, to tell after an edit whether it must load the chain
/// again or only take new parameter values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanSnapshot {
    pub structure: String,
    pub parameters: String,
}

pub fn snapshot(chain: &Chain) -> PlanSnapshot {
    PlanSnapshot {
        structure: structure_json(chain),
        parameters: parameters_json(chain),
    }
}

/// The value of every setting of `node`, defaults included: the engine's own defaults are not
/// assumed to be the descriptors'. A NAM block's impulse response plays as soon as it is chosen:
/// `nam.ir.enabled` follows it (the engine's default, 0, leaves it loaded but silent). A
/// convolution block plays its own whenever it is active.
fn node_parameters(node: &Node) -> Value {
    // The compressor's preset only sets its other values, and its type chooses the processor:
    // the engine has nothing to do with either. Only the type's own values are sent.
    let mut values: serde_json::Map<String, Value> = parameters::for_node(node)
        .iter()
        .filter(|d| ![parameters::COMPRESSOR_PRESET, parameters::COMPRESSOR_TYPE].contains(&d.id))
        .map(|d| (d.id.to_string(), json!(node.parameters.value(d))))
        .collect();
    if node.processor == Processor::Nam && node.impulse_response.is_some() {
        values.insert("nam.ir.enabled".into(), json!(1.0));
    }
    Value::Object(values)
}

/// The values of `node` that only a new plan can change.
fn structural_parameters(node: &Node) -> Value {
    for id in [parameters::DELAY_MODE, parameters::MODULATION_TYPE] {
        if let Some(descriptor) = parameters::find(node, id) {
            return json!({ id: node.parameters.value(descriptor) });
        }
    }
    json!({})
}

fn plan(chain: &Chain, with_parameters: bool) -> String {
    fn plan_node(node: &Node, with_parameters: bool) -> Value {
        let kind = match node.kind {
            NodeKind::Block => 0,
            NodeKind::Section => 1,
            NodeKind::Lane => 2,
        };
        let model = node.model.as_ref().map(|model| {
            let mut asset = json!({ "path": model.path, "sha256": model.sha256 });
            if let Some(rate) = model.assumed_sample_rate {
                asset["assumedSampleRate"] = json!(rate);
            }
            if let Some(size) = model.submodel {
                asset["submodel"] = json!(size);
            }
            asset
        });
        let response = node.impulse_response.as_ref().map(|ir| {
            json!({
                "path": ir.path,
                "sha256": ir.sha256,
                "sampleRate": ir.sample_rate,
                "channels": ir.channels,
                "frames": ir.frames,
                "cabinet": ir.cabinet,
            })
        });
        let processor = match node.processor {
            Processor::Nam => EngineProcessor::Nam,
            Processor::Gain => EngineProcessor::Gain,
            Processor::Delay => EngineProcessor::Delay,
            Processor::Reverb => EngineProcessor::Reverb,
            Processor::Modulation => EngineProcessor::Modulation,
            Processor::Compressor if parameters::is_studio_compressor(node) => {
                EngineProcessor::Compressor
            }
            Processor::Compressor => EngineProcessor::PedalCompressor,
            Processor::NoiseGate => EngineProcessor::NoiseGate,
            Processor::Convolution => EngineProcessor::Convolution,
        };
        let silent =
            node.kind == NodeKind::Block && node.processor == Processor::Nam && model.is_none();
        json!({
            "id": node.id.to_string(),
            "kind": kind,
            "processor": processor as u8,
            "bypassed": node.bypassed || silent,
            "model": model,
            "impulseResponse": response,
            "parameters": if with_parameters { node_parameters(node) } else { structural_parameters(node) },
            "children": node
                .children
                .iter()
                .map(|child| plan_node(child, with_parameters))
                .collect::<Vec<_>>(),
        })
    }
    Value::Array(
        chain
            .roots()
            .iter()
            .map(|root| plan_node(root, with_parameters))
            .collect(),
    )
    .to_string()
}

/// The parameters of every node of `chain`, the full snapshot `namplivi_parameters` asks for.
pub fn parameters_json(chain: &Chain) -> String {
    Value::Array(
        chain
            .nodes()
            .iter()
            .map(|n| json!({ "id": n.id.to_string(), "parameters": node_parameters(n) }))
            .collect(),
    )
    .to_string()
}
