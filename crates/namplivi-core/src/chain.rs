//! The model of the chain: blocks, parallel sections and their lanes, each with a stable
//! identifier, because a reference by position fails without a word after a move.
//!
//! The model is recursive: a section holds lanes, a lane holds blocks and could hold sections. The
//! interface shows one layer of parallel only; that limit is the commands'.

use std::fmt;
use std::hash::{BuildHasher, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::impulse::ImpulseResponseAsset;
use crate::model::ModelAsset;
use crate::parameters::{self, Parameters};

/// The longest name a block, a section or a lane may have, in characters.
pub const MAX_NAME: usize = 120;

/// What designates a block, a section or a lane: it survives moves, saves and undo, and is never
/// reused for another node.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId(u128);

impl NodeId {
    /// A fresh identifier, random like a version 4 GUID, so that two chains never share one.
    pub fn new() -> NodeId {
        let value = (u128::from(random()) << 64) | u128::from(random());
        // Version 4, variant 1: the shape of a GUID, which project files store.
        let value = (value & !(0xF << 76) & !(0x3 << 62)) | (0x4 << 76) | (0x2 << 62);
        NodeId(value)
    }

    pub fn value(self) -> u128 {
        self.0
    }

    pub fn from_value(value: u128) -> Option<NodeId> {
        (value != 0).then_some(NodeId(value))
    }
}

impl Default for NodeId {
    fn default() -> Self {
        NodeId::new()
    }
}

/// Written as a GUID in its `D` form, 8-4-4-4-12 hexadecimal digits, as project files hold it.
impl fmt::Display for NodeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let v = self.0;
        write!(
            f,
            "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
            (v >> 96) as u32,
            (v >> 80) as u16,
            (v >> 64) as u16,
            (v >> 48) as u16,
            v & 0xFFFF_FFFF_FFFF
        )
    }
}

fn random() -> u64 {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    // Each RandomState carries fresh keys seeded by the system: no dependency needed.
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    hasher.write_u64(COUNTER.fetch_add(1, Ordering::Relaxed));
    hasher.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos()),
    );
    hasher.finish()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NodeKind {
    Block,
    /// A parallel section: its children are its lanes.
    Section,
    /// One lane of a section: its children play in series.
    Lane,
}

/// What a block does to the sound. Sections and lanes are [`Processor::Nam`]: they process
/// nothing themselves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Processor {
    /// A NAM model, with its gain, tone stack, impulse response and output.
    #[default]
    Nam,
    /// A gain in decibels, nothing else. Given a model, it becomes a NAM block.
    Gain,
    Delay,
    Reverb,
    /// Chorus, three-voice chorus, flanger, phaser, vibrato or tremolo, by its type.
    Modulation,
    /// A compressor whose type, Pedal or Studio, chooses its settings.
    Compressor,
    NoiseGate,
    /// An impulse response of its own, mixed with the dry sound: it always holds one.
    Convolution,
}

impl Processor {
    /// Every kind of block, in the order the add dialogs list them.
    pub const ALL: [Processor; 8] = [
        Processor::Nam,
        Processor::Gain,
        Processor::Delay,
        Processor::Reverb,
        Processor::Modulation,
        Processor::Compressor,
        Processor::NoiseGate,
        Processor::Convolution,
    ];

    /// The name a project file gives the processor: it never changes, or written projects
    /// would no longer open.
    pub fn key(self) -> &'static str {
        match self {
            Processor::Nam => "nam",
            Processor::Gain => "gain",
            Processor::Delay => "delay",
            Processor::Reverb => "reverb",
            Processor::Modulation => "modulation",
            Processor::Compressor => "compressor",
            Processor::NoiseGate => "noise-gate",
            Processor::Convolution => "convolution",
        }
    }

    pub fn from_key(key: &str) -> Option<Processor> {
        Processor::ALL.into_iter().find(|p| p.key() == key)
    }

    /// Whether a block of this kind may be given a NAM model: a gain block becomes NAM with it.
    pub fn takes_model(self) -> bool {
        matches!(self, Processor::Nam | Processor::Gain)
    }

    /// Whether a block of this kind plays an impulse response.
    pub fn takes_impulse_response(self) -> bool {
        matches!(self, Processor::Nam | Processor::Convolution)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub id: NodeId,
    pub kind: NodeKind,
    /// A block's kind; always [`Processor::Nam`] for a section or a lane.
    pub processor: Processor,
    pub name: String,
    /// Bypassed: the node passes the sound through untouched. Shown unchecked.
    pub bypassed: bool,
    /// A block's NAM model; none for a block that has not been given one, and for containers.
    pub model: Option<ModelAsset>,
    /// A block's impulse response, played after its model; none for containers.
    pub impulse_response: Option<ImpulseResponseAsset>,
    /// The values given to the node's settings (`parameters::for_node`); the others are at
    /// their default.
    pub parameters: Parameters,
    /// A NAM block whose Raw output mode the user chose: a model that gives its loudness then
    /// leaves it raw instead of normalizing it.
    pub raw_output_chosen: bool,
    pub children: Vec<Node>,
}

impl Node {
    /// A NAM block, without a model yet.
    pub fn block(name: &str) -> Node {
        Node::new(NodeKind::Block, name, Vec::new())
    }

    /// A block of the kind `processor`, its settings at their defaults.
    pub fn block_of(processor: Processor, name: &str) -> Node {
        Node {
            processor,
            ..Node::block(name)
        }
    }

    /// A new convolution block playing `asset`: its mix follows the response's length
    /// ([`parameters::start_convolution_mix`]), its other settings at their defaults.
    pub fn convolution(name: &str, asset: ImpulseResponseAsset) -> Node {
        let mut block = Node::block_of(Processor::Convolution, name);
        parameters::start_convolution_mix(&mut block, &asset);
        block.impulse_response = Some(asset);
        block
    }

    pub fn section(name: &str, lanes: Vec<Node>) -> Node {
        Node::new(NodeKind::Section, name, lanes)
    }

    pub fn lane(name: &str, children: Vec<Node>) -> Node {
        Node::new(NodeKind::Lane, name, children)
    }

    /// The same node with fresh identifiers, its own and its descendants': a copy that can sit
    /// in the same chain.
    pub fn duplicate(&self) -> Node {
        fn renew(node: &mut Node) {
            node.id = NodeId::new();
            node.children.iter_mut().for_each(renew);
        }
        let mut copy = self.clone();
        renew(&mut copy);
        copy
    }

    fn new(kind: NodeKind, name: &str, children: Vec<Node>) -> Node {
        Node {
            id: NodeId::new(),
            kind,
            processor: Processor::Nam,
            name: name.to_string(),
            bypassed: false,
            model: None,
            impulse_response: None,
            parameters: Parameters::default(),
            raw_output_chosen: false,
            children,
        }
    }
}

/// Where a node sits: under which parent (none at the first level) and at which index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Location {
    pub parent: Option<NodeId>,
    pub index: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NameError {
    Empty,
    TooLong,
    ControlCharacter,
    /// A sibling already has this name, whatever the case.
    Taken,
}

/// The name the user typed, trimmed, if it may name a node: 1 to [`MAX_NAME`] characters, no
/// line break nor other control character.
pub fn checked_name(name: &str) -> Result<String, NameError> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(NameError::Empty);
    }
    if name.chars().any(char::is_control) {
        return Err(NameError::ControlCharacter);
    }
    if trimmed.chars().count() > MAX_NAME {
        return Err(NameError::TooLong);
    }
    Ok(trimmed.to_string())
}

/// Whether two names are the same name for siblings: case does not tell them apart.
pub fn same_name(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChainError {
    DuplicateId(NodeId),
    DuplicateName(String),
    InvalidName(String),
    /// A lane outside a section, or something else than a lane inside one.
    MisplacedLane(NodeId),
    BlockWithChildren(NodeId),
    SectionWithoutLane(NodeId),
    /// Only a block carries a model.
    ContainerWithModel(NodeId),
    /// Only a block carries an impulse response.
    ContainerWithImpulseResponse(NodeId),
    /// A section or a lane given a block's processor.
    ContainerWithProcessor(NodeId),
    /// A model on a block that does not play NAM, or an impulse response on a block that plays
    /// none.
    EffectWithAsset(NodeId),
    /// A convolution block has nothing to play without its impulse response.
    ConvolutionWithoutImpulseResponse(NodeId),
    /// A value for a setting the node does not have, or one the setting does not accept.
    InvalidParameter(NodeId, String),
}

/// The whole chain, its first level in playing order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Chain {
    roots: Vec<Node>,
}

impl Chain {
    pub fn empty() -> Chain {
        Chain::default()
    }

    /// Accepts `roots` only if they form a valid chain: see [`Chain::validate`].
    pub fn new(roots: Vec<Node>) -> Result<Chain, ChainError> {
        let chain = Chain { roots };
        chain.validate()?;
        Ok(chain)
    }

    pub fn roots(&self) -> &[Node] {
        &self.roots
    }

    pub fn is_empty(&self) -> bool {
        self.roots.is_empty()
    }

    /// Every node, parents before their children, in playing order.
    pub fn nodes(&self) -> Vec<&Node> {
        fn walk<'a>(nodes: &'a [Node], out: &mut Vec<&'a Node>) {
            for node in nodes {
                out.push(node);
                walk(&node.children, out);
            }
        }
        let mut out = Vec::new();
        walk(&self.roots, &mut out);
        out
    }

    pub fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes().into_iter().find(|n| n.id == id)
    }

    pub fn locate(&self, id: NodeId) -> Option<Location> {
        fn find(nodes: &[Node], parent: Option<NodeId>, id: NodeId) -> Option<Location> {
            nodes.iter().enumerate().find_map(|(index, node)| {
                if node.id == id {
                    Some(Location { parent, index })
                } else {
                    find(&node.children, Some(node.id), id)
                }
            })
        }
        find(&self.roots, None, id)
    }

    /// The children of `parent`, or the first level.
    pub fn children(&self, parent: Option<NodeId>) -> &[Node] {
        match parent {
            None => &self.roots,
            Some(id) => self.node(id).map_or(&[], |n| &n.children),
        }
    }

    /// The siblings of `id`, itself included.
    pub fn siblings(&self, id: NodeId) -> &[Node] {
        self.locate(id)
            .map_or(&[], |location| self.children(location.parent))
    }

    pub(crate) fn children_mut(&mut self, parent: Option<NodeId>) -> &mut Vec<Node> {
        fn find(nodes: &mut [Node], id: NodeId) -> Option<&mut Node> {
            for node in nodes {
                if node.id == id {
                    return Some(node);
                }
                if let Some(found) = find(&mut node.children, id) {
                    return Some(found);
                }
            }
            None
        }
        match parent {
            None => &mut self.roots,
            Some(id) => {
                &mut find(&mut self.roots, id)
                    .expect("the parent is in the chain")
                    .children
            }
        }
    }

    pub(crate) fn node_mut(&mut self, id: NodeId) -> Option<&mut Node> {
        let location = self.locate(id)?;
        self.children_mut(location.parent).get_mut(location.index)
    }

    /// Identifiers unique in the whole chain, names valid and distinct among siblings, lanes in
    /// sections only and nothing else there, no children under a block, a lane at least in each
    /// section; no model, impulse response or processor other than NAM on a section or a lane,
    /// no model or impulse response on a block that does not play NAM, and no parameter the
    /// node does not have or with a value outside what it accepts.
    pub fn validate(&self) -> Result<(), ChainError> {
        fn visit(
            nodes: &[Node],
            parent: Option<NodeKind>,
            ids: &mut Vec<NodeId>,
        ) -> Result<(), ChainError> {
            for (index, node) in nodes.iter().enumerate() {
                if ids.contains(&node.id) {
                    return Err(ChainError::DuplicateId(node.id));
                }
                ids.push(node.id);
                if checked_name(&node.name).as_deref() != Ok(node.name.as_str()) {
                    return Err(ChainError::InvalidName(node.name.clone()));
                }
                if nodes[..index]
                    .iter()
                    .any(|n| same_name(&n.name, &node.name))
                {
                    return Err(ChainError::DuplicateName(node.name.clone()));
                }
                if (parent == Some(NodeKind::Section)) != (node.kind == NodeKind::Lane) {
                    return Err(ChainError::MisplacedLane(node.id));
                }
                match node.kind {
                    NodeKind::Block if !node.children.is_empty() => {
                        return Err(ChainError::BlockWithChildren(node.id));
                    }
                    NodeKind::Section if node.children.is_empty() => {
                        return Err(ChainError::SectionWithoutLane(node.id));
                    }
                    NodeKind::Section | NodeKind::Lane if node.model.is_some() => {
                        return Err(ChainError::ContainerWithModel(node.id));
                    }
                    NodeKind::Section | NodeKind::Lane if node.impulse_response.is_some() => {
                        return Err(ChainError::ContainerWithImpulseResponse(node.id));
                    }
                    NodeKind::Section | NodeKind::Lane if node.processor != Processor::Nam => {
                        return Err(ChainError::ContainerWithProcessor(node.id));
                    }
                    NodeKind::Block
                        if (node.processor != Processor::Nam && node.model.is_some())
                            || (!node.processor.takes_impulse_response()
                                && node.impulse_response.is_some()) =>
                    {
                        return Err(ChainError::EffectWithAsset(node.id));
                    }
                    NodeKind::Block
                        if node.processor == Processor::Convolution
                            && node.impulse_response.is_none() =>
                    {
                        return Err(ChainError::ConvolutionWithoutImpulseResponse(node.id));
                    }
                    _ => {}
                }
                for (id, value) in node.parameters.iter() {
                    if !parameters::find(node, id).is_some_and(|d| d.is_valid(value)) {
                        return Err(ChainError::InvalidParameter(node.id, id.to_string()));
                    }
                }
                visit(&node.children, Some(node.kind), ids)?;
            }
            Ok(())
        }
        visit(&self.roots, None, &mut Vec::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_are_distinct_and_written_as_guids() {
        let ids: Vec<NodeId> = (0..1000).map(|_| NodeId::new()).collect();
        let mut unique = ids.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), ids.len());
        let written = ids[0].to_string();
        assert_eq!(written.len(), 36, "{written}");
        assert_eq!(&written[14..15], "4", "{written}");
        assert!("89ab".contains(&written[19..20]), "{written}");
        assert_eq!(
            NodeId::from_value(0x0123_4567_89ab_4def_8123_4567_89ab_cdef)
                .unwrap()
                .to_string(),
            "01234567-89ab-4def-8123-456789abcdef"
        );
        assert_eq!(NodeId::from_value(0), None);
    }

    #[test]
    fn a_name_is_trimmed_and_holds_1_to_120_characters_without_control_characters() {
        assert_eq!(checked_name("  amp "), Ok("amp".to_string()));
        assert_eq!(checked_name("   "), Err(NameError::Empty));
        assert_eq!(checked_name("a\nb"), Err(NameError::ControlCharacter));
        assert_eq!(checked_name("a\tb"), Err(NameError::ControlCharacter));
        let longest = "é".repeat(120);
        assert_eq!(checked_name(&longest), Ok(longest.clone()));
        assert_eq!(
            checked_name(&format!("{longest}e")),
            Err(NameError::TooLong)
        );
    }

    #[test]
    fn locate_finds_a_node_its_parent_and_its_index() {
        let inner = Node::block("drive");
        let lane = Node::lane("A", vec![inner.clone()]);
        let section = Node::section("par", vec![lane.clone(), Node::lane("B", vec![])]);
        let amp = Node::block("amp");
        let chain = Chain::new(vec![amp.clone(), section.clone()]).unwrap();
        assert_eq!(
            chain.locate(amp.id),
            Some(Location {
                parent: None,
                index: 0
            })
        );
        assert_eq!(
            chain.locate(inner.id),
            Some(Location {
                parent: Some(lane.id),
                index: 0
            })
        );
        assert_eq!(chain.locate(NodeId::new()), None);
        let names: Vec<&str> = chain.nodes().iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, ["amp", "par", "A", "drive", "B"]);
        assert_eq!(chain.siblings(lane.id).len(), 2);
    }

    #[test]
    fn a_processor_is_named_as_the_project_file_names_it() {
        for (processor, key) in [
            (Processor::Nam, "nam"),
            (Processor::Gain, "gain"),
            (Processor::Delay, "delay"),
            (Processor::Reverb, "reverb"),
            (Processor::Modulation, "modulation"),
            (Processor::Compressor, "compressor"),
            (Processor::NoiseGate, "noise-gate"),
            (Processor::Convolution, "convolution"),
        ] {
            assert_eq!(processor.key(), key);
            assert_eq!(Processor::from_key(key), Some(processor));
        }
        assert_eq!(Processor::from_key("Delay"), None);
        assert_eq!(Processor::from_key("pedal-compressor"), None);
        // A copy keeps its kind.
        let delay = Node::block_of(Processor::Delay, "echo");
        assert_eq!(delay.duplicate().processor, Processor::Delay);
        assert_eq!(Node::lane("A", vec![]).processor, Processor::Nam);
    }

    #[test]
    fn an_invalid_chain_is_refused() {
        let amp = Node::block("amp");
        assert_eq!(
            Chain::new(vec![amp.clone(), amp.clone()]),
            Err(ChainError::DuplicateId(amp.id))
        );
        assert_eq!(
            Chain::new(vec![Node::block("Amp"), Node::block("amp")]),
            Err(ChainError::DuplicateName("amp".into()))
        );
        assert_eq!(
            Chain::new(vec![Node::block(" amp")]),
            Err(ChainError::InvalidName(" amp".into()))
        );
        let lane = Node::lane("A", vec![]);
        assert_eq!(
            Chain::new(vec![lane.clone()]),
            Err(ChainError::MisplacedLane(lane.id))
        );
        let stray = Node::block("x");
        assert_eq!(
            Chain::new(vec![Node::section("par", vec![stray.clone()])]),
            Err(ChainError::MisplacedLane(stray.id))
        );
        let empty = Node::section("par", vec![]);
        assert_eq!(
            Chain::new(vec![empty.clone()]),
            Err(ChainError::SectionWithoutLane(empty.id))
        );
        let mut lane = Node::lane("A", vec![]);
        lane.model = Some(crate::model::ModelAsset {
            path: "amp.nam".into(),
            sha256: "0".repeat(64),
            assumed_sample_rate: None,
            submodel: None,
        });
        assert_eq!(
            Chain::new(vec![Node::section("par", vec![lane.clone()])]),
            Err(ChainError::ContainerWithModel(lane.id))
        );
        let mut lane = Node::lane("A", vec![]);
        lane.impulse_response = Some(ImpulseResponseAsset {
            path: "cab.wav".into(),
            sha256: "0".repeat(64),
            sample_rate: 48_000,
            channels: 1,
            frames: 48,
            cabinet: true,
        });
        assert_eq!(
            Chain::new(vec![Node::section("par", vec![lane.clone()])]),
            Err(ChainError::ContainerWithImpulseResponse(lane.id))
        );
        let mut lane = Node::lane("A", vec![]);
        let gain =
            crate::parameters::find(&Node::block("x"), crate::parameters::OUTPUT_GAIN).unwrap();
        lane.parameters.set(gain, 3.0);
        assert_eq!(
            Chain::new(vec![Node::section("par", vec![lane.clone()])]),
            Err(ChainError::InvalidParameter(
                lane.id,
                crate::parameters::OUTPUT_GAIN.into()
            ))
        );
        let mut lane = Node::lane("A", vec![]);
        lane.processor = Processor::Delay;
        assert_eq!(
            Chain::new(vec![Node::section("par", vec![lane.clone()])]),
            Err(ChainError::ContainerWithProcessor(lane.id))
        );
        // Only a NAM block plays a model or an impulse response; a gain block becomes NAM first.
        for processor in [
            Processor::Gain,
            Processor::Delay,
            Processor::Compressor,
            Processor::NoiseGate,
        ] {
            let mut effect = Node::block_of(processor, "fx");
            effect.model = Some(crate::model::ModelAsset {
                path: "amp.nam".into(),
                sha256: "0".repeat(64),
                assumed_sample_rate: None,
                submodel: None,
            });
            assert_eq!(
                Chain::new(vec![effect.clone()]),
                Err(ChainError::EffectWithAsset(effect.id))
            );
        }
        let mut reverb = Node::block_of(Processor::Reverb, "room");
        reverb.impulse_response = Some(ImpulseResponseAsset {
            path: "cab.wav".into(),
            sha256: "0".repeat(64),
            sample_rate: 48_000,
            channels: 1,
            frames: 48,
            cabinet: true,
        });
        assert_eq!(
            Chain::new(vec![reverb.clone()]),
            Err(ChainError::EffectWithAsset(reverb.id))
        );
        // A NAM setting is not a delay's.
        let mut delay = Node::block_of(Processor::Delay, "echo");
        delay.parameters.set(
            crate::parameters::find(&Node::block("x"), "nam.tone.bass").unwrap(),
            0.0,
        );
        assert_eq!(
            Chain::new(vec![delay.clone()]),
            Err(ChainError::InvalidParameter(
                delay.id,
                "nam.tone.bass".into()
            ))
        );
        let mut block = Node::block("amp");
        block.children.push(Node::block("cab"));
        assert_eq!(
            Chain::new(vec![block.clone()]),
            Err(ChainError::BlockWithChildren(block.id))
        );
    }

    #[test]
    fn a_convolution_block_plays_its_impulse_response_and_nothing_else() {
        let response = ImpulseResponseAsset {
            path: "room.wav".into(),
            sha256: "0".repeat(64),
            sample_rate: 48_000,
            channels: 2,
            frames: 48,
            cabinet: true,
        };
        let mut convolution = Node::block_of(Processor::Convolution, "room");
        assert_eq!(
            Chain::new(vec![convolution.clone()]),
            Err(ChainError::ConvolutionWithoutImpulseResponse(
                convolution.id
            ))
        );
        convolution.impulse_response = Some(response);
        assert!(Chain::new(vec![convolution.clone()]).is_ok());
        convolution.model = Some(crate::model::ModelAsset {
            path: "amp.nam".into(),
            sha256: "0".repeat(64),
            assumed_sample_rate: None,
            submodel: None,
        });
        assert_eq!(
            Chain::new(vec![convolution.clone()]),
            Err(ChainError::EffectWithAsset(convolution.id))
        );
    }
}
