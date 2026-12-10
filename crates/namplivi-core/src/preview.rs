//! The preview: while a file browser is open, the engine hears a trial chain in place of the
//! project's, so that the file selected is heard before it is chosen. Nothing of a preview enters
//! the session's history, its modified state or what is saved: the trial chain is derived from
//! the project's chain whenever it is published.

use crate::chain::{Chain, Node, NodeId, NodeKind, Processor};
use crate::impulse::ImpulseResponseAsset;
use crate::model::{CHAIN_SAMPLE_RATE, ModelAsset, ModelInfo, refusal_text};
use crate::parameters;
use crate::session::{give_model, unique_name};
use crate::settings::Settings;
use crate::text::{fill, t};

/// What the browser tries on the block.
#[derive(Clone, Debug, PartialEq)]
pub enum Trial {
    /// A model to hear, and the loudness its file declares.
    Model {
        asset: ModelAsset,
        loudness: Option<f64>,
    },
    /// An impulse response to hear: a NAM block's, or the file a convolution block plays.
    Response { asset: ImpulseResponseAsset },
    /// Nothing that can play, for this reason: the block falls silent.
    Silent { reason: String },
}

impl Trial {
    /// Whether this trial plays a file, which the engine may still refuse.
    pub fn is_file(&self) -> bool {
        !matches!(self, Trial::Silent { .. })
    }

    /// What the browser's details say first of this trial, when there is something to say.
    pub fn note(&self) -> Option<String> {
        match self {
            Trial::Model { asset, .. } => asset.assumed_sample_rate.map(|rate| {
                fill(
                    &t(
                        "Played without a declared sample rate, at {0} Hz. Loading it asks for your agreement.",
                    ),
                    &[&rate.to_string()],
                )
            }),
            Trial::Response { .. } => None,
            Trial::Silent { reason } => Some(fill(&t("Preview silent: {0}"), &[reason])),
        }
    }
}

/// What the preview plays of a model the browser read, or why it plays nothing. A model that
/// declares no sample rate plays at the chain's without the agreement, which only choosing it asks
/// for; one that declares another rate never plays.
pub fn model_trial(info: &Result<ModelInfo, String>) -> Trial {
    let info = match info {
        Ok(info) => info,
        Err(error) => {
            return Trial::Silent {
                reason: error.clone(),
            };
        }
    };
    let assumed = match info.sample_rate {
        Some(rate) if rate == f64::from(CHAIN_SAMPLE_RATE) => None,
        Some(model_rate) => {
            return Trial::Silent {
                reason: refusal_text(model_rate),
            };
        }
        None => Some(CHAIN_SAMPLE_RATE),
    };
    Trial::Model {
        asset: ModelAsset {
            path: info.path.clone(),
            sha256: info.sha256.clone(),
            assumed_sample_rate: assumed,
            submodel: info.submodel,
        },
        loudness: info.loudness_db,
    }
}

/// What the preview plays of an impulse response the browser read, or why it plays nothing.
pub fn response_trial(read: &Result<ImpulseResponseAsset, String>) -> Trial {
    match read {
        Ok(asset) => Trial::Response {
            asset: asset.clone(),
        },
        Err(reason) => Trial::Silent {
            reason: reason.clone(),
        },
    }
}

/// Why `block` of `chain` cannot be heard alone with an impulse response tried on it: a NAM block
/// without a model, or a convolution block that no NAM block with a model comes before, would
/// make a guitar heard straight through a response. `None` when it can.
pub fn alone_hindrance(chain: &Chain, block: NodeId) -> Option<String> {
    if alone_possible(chain, block) {
        return None;
    }
    match chain.node(block)?.processor {
        Processor::Convolution => Some(t(
            "No NAM block with a model comes before this block: only the whole chain can be heard.",
        )),
        _ => Some(t(
            "The block has no model: only the whole chain can be heard.",
        )),
    }
}

/// Whether `block` of `chain` can be heard alone with an impulse response tried on it, as
/// [`alone_hindrance`] says.
fn alone_possible(chain: &Chain, block: NodeId) -> bool {
    chain.node(block).is_some_and(|node| match node.processor {
        Processor::Nam => node.model.is_some(),
        Processor::Convolution => nearest_amp(chain, block).is_some(),
        _ => true,
    })
}

/// The NAM block with a model nearest before `block` in the order of the signal: earlier in its
/// lane, then before the lane's section, and so on up. The other lanes of its section play beside
/// it, not before it. In a section before it, the lanes are searched in order, each from its end.
fn nearest_amp(chain: &Chain, block: NodeId) -> Option<&Node> {
    fn last_amp(node: &Node) -> Option<&Node> {
        match node.kind {
            NodeKind::Block => {
                (node.processor == Processor::Nam && node.model.is_some()).then_some(node)
            }
            NodeKind::Section => node.children.iter().find_map(last_amp),
            NodeKind::Lane => node.children.iter().rev().find_map(last_amp),
        }
    }
    let mut id = block;
    loop {
        let location = chain.locate(id)?;
        let siblings = match location.parent {
            Some(parent) => &chain.node(parent)?.children,
            None => chain.roots(),
        };
        if chain.node(id)?.kind != NodeKind::Lane
            && let Some(amp) = siblings[..location.index].iter().rev().find_map(last_amp)
        {
            return Some(amp);
        }
        id = location.parent?;
    }
}

/// What the Journal says of `trial` on the file `file_name`.
pub fn journal_text(file_name: &str, trial: &Trial) -> String {
    match trial {
        Trial::Model { .. } | Trial::Response { .. } => fill(&t("Preview: {0}."), &[file_name]),
        Trial::Silent { reason } => fill(&t("Preview of {0} silent: {1}"), &[file_name, reason]),
    }
}

/// The browser's two boxes, application settings remembered from one run to the next: they are
/// preferences, outside the undo history.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choices {
    /// "Preview": the selection is heard at once. On by default.
    pub preview: bool,
    /// "Listen alone": the block is heard by itself. Off by default.
    pub alone: bool,
}

impl Choices {
    const PREVIEW_SETTING: &str = "preview";
    const ALONE_SETTING: &str = "preview_alone";

    pub fn from_settings(settings: &Settings) -> Choices {
        let read = |key, default| match settings.value(key) {
            Some("on") => true,
            Some("off") => false,
            _ => default,
        };
        Choices {
            preview: read(Self::PREVIEW_SETTING, true),
            alone: read(Self::ALONE_SETTING, false),
        }
    }

    pub fn write_to(&self, settings: &mut Settings) {
        let word = |on| if on { "on" } else { "off" };
        settings.set_value(Self::PREVIEW_SETTING, word(self.preview));
        settings.set_value(Self::ALONE_SETTING, word(self.alone));
    }

    pub fn preview_label() -> String {
        t("Pre&view")
    }

    pub fn preview_help() -> String {
        t(
            "When checked, the selected file is heard at once in place of the block's, until it is loaded or the window is cancelled. Unchecked, the arrows play nothing.",
        )
    }

    pub fn alone_label() -> String {
        t("Listen &alone")
    }

    pub fn alone_help() -> String {
        t(
            "When checked, the block is heard by itself, with the file tried, its settings and its impulse response, without the rest of the chain. Unchecked, the whole chain is heard.",
        )
    }
}

/// A preview in progress: the block the browser was opened for, whether it is heard alone, and
/// what is tried on it.
#[derive(Clone, Debug, PartialEq)]
pub struct Preview {
    block: NodeId,
    alone: bool,
    trial: Trial,
    /// The lane that makes silence at the first level: its identifier stays the same while the
    /// preview lasts, so that the same trial is the same plan for the engine.
    silence: NodeId,
    /// The chain the block is tried in when it is not yet in the project: the project with the
    /// block that adding would put in it.
    placed: Option<Chain>,
}

impl Preview {
    pub fn new(block: NodeId, alone: bool, trial: Trial) -> Preview {
        Preview {
            block,
            alone,
            trial,
            silence: NodeId::new(),
            placed: None,
        }
    }

    /// This preview, of a block that is not yet in the project: `placed` is the project with the
    /// block where adding would put it.
    pub fn in_chain(self, placed: Chain) -> Preview {
        Preview {
            placed: Some(placed),
            ..self
        }
    }

    pub fn trial(&self) -> &Trial {
        &self.trial
    }

    /// This preview, the trial refused by the engine for `reason`: the block falls silent.
    pub fn silenced(&self, reason: String) -> Preview {
        Preview {
            trial: Trial::Silent { reason },
            ..self.clone()
        }
    }

    /// The same silence keeps its identifier from one trial to the next on the same block, so
    /// that the engine is not asked to load it again.
    pub(crate) fn follow(&mut self, previous: &Preview) {
        if previous.block == self.block {
            self.silence = previous.silence;
        }
    }

    /// The trial chain of `project`: the project's own when the block is no longer in it. The
    /// block tried plays even when it is bypassed in the project: the browser is open to hear it.
    pub fn chain(&self, project: &Chain) -> Chain {
        let base = self.placed.as_ref().unwrap_or(project);
        let Some(location) = base.locate(self.block) else {
            return project.clone();
        };
        let mut heard = base.clone();
        let block = heard.node_mut(self.block).expect("located above");
        block.bypassed = false;
        match &self.trial {
            Trial::Response { asset } => {
                // A block being added is heard as adding it with this file would make it.
                if self.placed.is_some() && block.processor == Processor::Convolution {
                    parameters::start_convolution_mix(block, asset);
                }
                block.impulse_response = Some(asset.clone());
                if self.alone && alone_possible(base, self.block) {
                    let block = block.clone();
                    let mut heard = Vec::new();
                    if let Some(amp) = nearest_amp(base, self.block)
                        .filter(|_| block.processor == Processor::Convolution)
                    {
                        let mut amp = amp.clone();
                        amp.bypassed = false;
                        amp.name = unique_name(&amp.name, std::slice::from_ref(&block));
                        heard.push(amp);
                    }
                    heard.push(block);
                    return Chain::new(heard).expect("blocks alone are a valid chain");
                }
            }
            Trial::Model { asset, loudness } => {
                give_model(block, asset.clone(), *loudness);
                if self.alone {
                    let block = block.clone();
                    return Chain::new(vec![block]).expect("a block alone is a valid chain");
                }
            }
            Trial::Silent { .. } if self.alone => {
                return Chain::new(vec![self.silence(block)]).expect("a valid silence");
            }
            Trial::Silent { .. } => match location.parent {
                // The engine plays one layer of parallel: a lane cannot hold the silence's own
                // section, so the lane falls silent, which is the same in series.
                Some(lane) => {
                    if block.processor == Processor::Nam {
                        block.model = None;
                    }
                    let lane = heard.node_mut(lane).expect("the block's lane");
                    let mute = parameters::find(lane, parameters::MUTE).expect("a lane's mute");
                    lane.parameters.set(mute, 1.0);
                }
                None => {
                    let silence = self.silence(block);
                    heard.children_mut(None)[location.index] = silence;
                }
            },
        }
        heard
    }

    /// Silence in the place of `block`: a section of one muted lane, empty, under the block's own
    /// identifier and name.
    fn silence(&self, block: &Node) -> Node {
        let mut lane = Node::lane("1", Vec::new());
        lane.id = self.silence;
        let mute = parameters::find(&lane, parameters::MUTE).expect("a lane's mute");
        lane.parameters.set(mute, 1.0);
        let mut section = Node::section(&block.name, vec![lane]);
        section.id = block.id;
        section
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chain::{Chain, Node, NodeId, NodeKind, Processor};
    use crate::impulse::ImpulseResponseAsset;

    use crate::commands::CommandId;

    use crate::model::ModelAsset;
    use crate::session::Session;
    use crate::text::with_locale;

    fn asset(file: &str) -> ModelAsset {
        ModelAsset {
            path: format!("C:\\models\\{file}"),
            sha256: "1".repeat(64),
            assumed_sample_rate: None,
            submodel: None,
        }
    }

    /// The chain the project would have once `model` is chosen for `block`, by the command that
    /// sets it.
    fn chosen(project: &Chain, block: crate::chain::NodeId, model: ModelAsset) -> Chain {
        let mut session = Session::new(project.clone());
        assert!(session.set_model(block, model, Some(-18.0)));
        session.chain().clone()
    }

    #[test]
    fn in_the_chain_the_trial_model_takes_the_blocks_place_until_the_preview_ends() {
        let mut amp = Node::block("amp");
        amp.model = Some(asset("old.nam"));
        let echo = Node::block_of(Processor::Delay, "echo");
        let project = Chain::new(vec![amp.clone(), echo]).unwrap();
        let mut session = Session::new(project.clone());

        session.set_preview(Some(Preview::new(
            amp.id,
            false,
            Trial::Model {
                asset: asset("new.nam"),
                loudness: Some(-18.0),
            },
        )));
        assert_eq!(*session.heard(), chosen(&project, amp.id, asset("new.nam")));
        assert_eq!(
            *session.chain(),
            project,
            "the project's chain is untouched"
        );

        session.set_preview(None);
        assert_eq!(*session.heard(), project);
    }

    #[test]
    fn a_trial_model_on_a_delay_plays_in_its_loop_in_the_chain_and_alone() {
        let amp = Node::block("amp");
        let mut echo = Node::block_of(Processor::Delay, "echo");
        let time = crate::parameters::find(&echo, crate::parameters::DELAY_TIME).unwrap();
        echo.parameters.set(time, 250.0);
        let project = Chain::new(vec![amp, echo.clone()]).unwrap();
        for alone in [false, true] {
            let mut session = Session::new(project.clone());
            session.set_preview(Some(Preview::new(
                echo.id,
                alone,
                Trial::Model {
                    asset: asset("tape.nam"),
                    loudness: Some(-18.0),
                },
            )));
            let heard = session.heard().node(echo.id).unwrap().clone();
            assert_eq!(heard.processor, Processor::Delay, "alone: {alone}");
            assert_eq!(heard.model, Some(asset("tape.nam")));
            assert_eq!(heard.parameters.value(time), 250.0, "its settings kept");
            if !alone {
                assert_eq!(
                    *session.heard(),
                    chosen(&project, echo.id, asset("tape.nam"))
                );
            }
        }
    }

    fn response() -> ImpulseResponseAsset {
        ImpulseResponseAsset {
            path: "C:\\irs\\cab.wav".into(),
            sha256: "2".repeat(64),
            sample_rate: 48_000,
            channels: 1,
            frames: 480,
            cabinet: true,
        }
    }

    #[test]
    fn alone_the_block_plays_by_itself_with_its_settings_its_response_and_the_trial_model() {
        let mut amp = Node::block("amp");
        amp.model = Some(asset("old.nam"));
        amp.impulse_response = Some(response());
        amp.bypassed = true;
        let gain = crate::parameters::find(&amp, crate::parameters::GAIN).unwrap();
        amp.parameters.set(gain, 6.0);
        let section = Node::section(
            "par",
            vec![
                Node::lane("A", vec![Node::block("drive"), amp.clone()]),
                Node::lane("B", vec![]),
            ],
        );
        let project = Chain::new(vec![Node::block("boost"), section]).unwrap();
        let mut session = Session::new(project.clone());

        session.set_preview(Some(Preview::new(
            amp.id,
            true,
            Trial::Model {
                asset: asset("new.nam"),
                loudness: Some(-18.0),
            },
        )));
        let mut alone = chosen(&project, amp.id, asset("new.nam"))
            .node(amp.id)
            .unwrap()
            .clone();
        assert_eq!(alone.impulse_response, Some(response()));
        alone.bypassed = false;
        assert_eq!(*session.heard(), Chain::new(vec![alone]).unwrap());
        assert_eq!(*session.chain(), project);
    }

    /// Whether `node` makes silence: a section whose every lane is muted.
    fn silent(node: &Node) -> bool {
        let mute = |lane: &Node| {
            crate::parameters::find(lane, crate::parameters::MUTE)
                .is_some_and(|d| lane.parameters.value(d) == 1.0)
        };
        node.kind == NodeKind::Section && node.children.iter().all(mute)
    }

    fn silent_trial() -> Trial {
        Trial::Silent {
            reason: "Fichier illisible".into(),
        }
    }

    #[test]
    fn a_file_that_cannot_play_silences_the_block_not_the_previous_model() {
        let mut amp = Node::block("amp");
        amp.model = Some(asset("old.nam"));
        let echo = Node::block_of(Processor::Delay, "echo");
        let project = Chain::new(vec![amp.clone(), echo.clone()]).unwrap();
        let mut session = Session::new(project.clone());

        // At the first level, the block's place makes silence and the rest plays on.
        session.set_preview(Some(Preview::new(amp.id, false, silent_trial())));
        let heard = session.heard().into_owned();
        assert_eq!(heard.roots().len(), 2);
        assert!(silent(&heard.roots()[0]), "{heard:?}");
        assert_eq!(heard.roots()[1], echo);
        assert!(
            !format!("{heard:?}").contains("old.nam"),
            "the previous model is not heard"
        );

        // Alone, there is nothing but silence.
        session.set_preview(Some(Preview::new(amp.id, true, silent_trial())));
        let heard = session.heard().into_owned();
        assert_eq!(heard.roots().len(), 1);
        assert!(silent(&heard.roots()[0]), "{heard:?}");

        // In a lane, the lane falls silent: its blocks play in series with the block.
        let lane = Node::lane("A", vec![Node::block("drive"), amp.clone()]);
        let other = Node::lane("B", vec![Node::block("clean")]);
        let section = Node::section("par", vec![lane.clone(), other.clone()]);
        let project = Chain::new(vec![section]).unwrap();
        let mut session = Session::new(project.clone());
        session.set_preview(Some(Preview::new(amp.id, false, silent_trial())));
        let heard = session.heard().into_owned();
        let muted = heard.node(lane.id).unwrap();
        let mute = crate::parameters::find(muted, crate::parameters::MUTE).unwrap();
        assert_eq!(muted.parameters.value(mute), 1.0);
        assert!(heard.node(amp.id).unwrap().model.is_none());
        assert_eq!(
            *heard.node(other.id).unwrap(),
            other,
            "the other lane plays on"
        );
        assert_eq!(*session.chain(), project);
    }

    fn info(rate: Option<f64>) -> ModelInfo {
        ModelInfo {
            path: "amp.nam".into(),
            sha256: "3".repeat(64),
            sample_rate: rate,
            loudness_db: Some(-20.0),
            ..ModelInfo::default()
        }
    }

    #[test]
    fn a_model_is_tried_at_its_declared_rate_or_without_one_and_refused_at_another() {
        let declared = model_trial(&Ok(info(Some(48_000.0))));
        assert_eq!(
            declared,
            Trial::Model {
                asset: ModelAsset {
                    path: "amp.nam".into(),
                    sha256: "3".repeat(64),
                    assumed_sample_rate: None,
                    submodel: None,
                },
                loudness: Some(-20.0),
            }
        );
        assert_eq!(declared.note(), None, "nothing to add to the details");

        // Played at the chain's rate without the agreement, which the choice still asks for.
        let unknown = model_trial(&Ok(info(None)));
        let Trial::Model { asset, .. } = &unknown else {
            panic!("{unknown:?}");
        };
        assert_eq!(asset.assumed_sample_rate, Some(48_000));
        with_locale("en", || {
            assert_eq!(
                unknown.note().as_deref(),
                Some(
                    "Played without a declared sample rate, at 48000 Hz. Loading it asks for your agreement."
                )
            );
        });
        with_locale("fr", || {
            assert_eq!(
                unknown.note().as_deref(),
                Some("Joué sans fréquence déclarée, à 48000 Hz. Le charger demande votre accord.")
            );
        });

        with_locale("fr", || {
            let other = model_trial(&Ok(info(Some(44_100.0))));
            assert_eq!(
                other,
                Trial::Silent {
                    reason: crate::model::refusal_text(44_100.0)
                }
            );
            assert_eq!(
                other.note(),
                Some(format!(
                    "Préécoute silencieuse : {}",
                    crate::model::refusal_text(44_100.0)
                ))
            );
            let broken = model_trial(&Err("JSON invalide.".into()));
            assert_eq!(
                broken.note().as_deref(),
                Some("Préécoute silencieuse : JSON invalide.")
            );
        });
        with_locale("en", || {
            assert_eq!(
                model_trial(&Err("Invalid JSON.".into())).note().as_deref(),
                Some("Preview silent: Invalid JSON.")
            );
        });
    }

    #[test]
    fn a_preview_adds_nothing_to_the_history_and_choosing_is_one_undo_step() {
        let mut amp = Node::block("amp");
        amp.model = Some(asset("old.nam"));
        let project = Chain::new(vec![amp.clone()]).unwrap();
        let mut session = Session::new(project.clone());
        let trial = |file: &str| Trial::Model {
            asset: asset(file),
            loudness: Some(-18.0),
        };

        for file in ["a.nam", "b.nam", "c.nam"] {
            session.set_preview(Some(Preview::new(amp.id, false, trial(file))));
        }
        session.set_preview(None);
        assert_eq!(*session.chain(), project);
        assert!(!session.available(CommandId::Undo), "nothing to undo");

        // Choosing the model heard, by the command, is one step; undo gives the old one back.
        session.set_preview(Some(Preview::new(amp.id, false, trial("c.nam"))));
        assert!(session.set_model(amp.id, asset("c.nam"), Some(-18.0)));
        session.set_preview(None);
        assert_eq!(*session.heard(), *session.chain());
        assert!(session.undo());
        assert_eq!(*session.chain(), project);
        assert_eq!(session.selection(), Some(amp.id));
        assert!(!session.available(CommandId::Undo));
    }

    #[test]
    fn the_two_boxes_start_previewing_in_the_chain_and_are_remembered() {
        let first = Choices::from_settings(&Settings::default());
        assert_eq!(
            first,
            Choices {
                preview: true,
                alone: false
            }
        );
        let mut settings = Settings::parse("future=1\n");
        Choices {
            preview: false,
            alone: true,
        }
        .write_to(&mut settings);
        let read = Choices::from_settings(&Settings::parse(&settings.to_text()));
        assert_eq!(
            read,
            Choices {
                preview: false,
                alone: true
            }
        );
        assert_eq!(settings.value("future"), Some("1"));
    }

    #[test]
    fn a_trial_the_engine_refuses_becomes_silence_with_the_engines_reason_and_stays_one_plan() {
        let amp = Node::block("amp");
        let project = Chain::new(vec![amp.clone()]).unwrap();
        let mut session = Session::new(project);
        let trial = Trial::Model {
            asset: asset("new.nam"),
            loudness: None,
        };
        session.set_preview(Some(Preview::new(amp.id, false, trial)));
        let refused = session
            .preview()
            .unwrap()
            .silenced("Architecture inconnue.".into());
        assert_eq!(
            *refused.trial(),
            Trial::Silent {
                reason: "Architecture inconnue.".into()
            }
        );
        session.set_preview(Some(refused));
        let heard = session.heard().into_owned();
        assert!(silent(&heard.roots()[0]), "{heard:?}");
        // The same silence asked again is the same plan: nothing to load again.
        session.set_preview(Some(Preview::new(amp.id, false, silent_trial())));
        session.set_preview(Some(Preview::new(amp.id, false, silent_trial())));
        let first = crate::plan::structure_json(&session.heard());
        session.set_preview(Some(Preview::new(amp.id, false, silent_trial())));
        assert_eq!(crate::plan::structure_json(&session.heard()), first);
    }

    fn tried(file: &str) -> ImpulseResponseAsset {
        ImpulseResponseAsset {
            path: format!("C:\\irs\\{file}"),
            ..response()
        }
    }

    fn response_of(file: &str) -> Trial {
        Trial::Response { asset: tried(file) }
    }

    /// The chain the project would have once `asset` is chosen for `block`, by the command that
    /// sets it.
    fn with_response(project: &Chain, block: NodeId, asset: ImpulseResponseAsset) -> Chain {
        let mut session = Session::new(project.clone());
        assert!(session.set_impulse_response(block, Some(asset)));
        session.chain().clone()
    }

    #[test]
    fn a_response_is_tried_in_its_block_in_the_chain_and_alone_with_the_blocks_model() {
        let mut amp = Node::block("amp");
        amp.model = Some(asset("amp.nam"));
        amp.impulse_response = Some(response());
        let echo = Node::block_of(Processor::Delay, "echo");
        let project = Chain::new(vec![Node::block("boost"), amp.clone(), echo]).unwrap();
        let mut session = Session::new(project.clone());

        session.set_preview(Some(Preview::new(amp.id, false, response_of("v30.wav"))));
        assert_eq!(
            *session.heard(),
            with_response(&project, amp.id, tried("v30.wav"))
        );
        assert_eq!(alone_hindrance(&project, amp.id), None);

        session.set_preview(Some(Preview::new(amp.id, true, response_of("v30.wav"))));
        let alone = with_response(&project, amp.id, tried("v30.wav"))
            .node(amp.id)
            .unwrap()
            .clone();
        assert_eq!(alone.model, Some(asset("amp.nam")));
        assert_eq!(*session.heard(), Chain::new(vec![alone]).unwrap());
        assert_eq!(*session.chain(), project);
    }

    #[test]
    fn a_convolution_alone_follows_the_nearest_loaded_amp_before_it_across_a_parallel_section() {
        let mut far = Node::block("far");
        far.model = Some(asset("far.nam"));
        let mut near = Node::block("near");
        near.model = Some(asset("near.nam"));
        near.impulse_response = Some(response());
        near.bypassed = true;
        // A lane after the amp's lane, and blocks without a model, are not before the room.
        let mut parallel = Node::block("parallel");
        parallel.model = Some(asset("parallel.nam"));
        let room = Node::convolution("room", tried("old.wav"));
        let section = Node::section(
            "par",
            vec![
                Node::lane("A", vec![Node::block("empty"), room.clone()]),
                Node::lane("B", vec![parallel]),
            ],
        );
        let project = Chain::new(vec![
            far,
            Node::section("before", vec![Node::lane("1", vec![near.clone()])]),
            Node::block_of(Processor::Gain, "level"),
            section,
        ])
        .unwrap();
        let mut session = Session::new(project.clone());

        session.set_preview(Some(Preview::new(room.id, false, response_of("hall.wav"))));
        assert_eq!(
            *session.heard(),
            with_response(&project, room.id, tried("hall.wav"))
        );

        session.set_preview(Some(Preview::new(room.id, true, response_of("hall.wav"))));
        let mut amp = near.clone();
        amp.bypassed = false;
        let mut heard_room = room.clone();
        heard_room.impulse_response = Some(tried("hall.wav"));
        assert_eq!(
            *session.heard(),
            Chain::new(vec![amp, heard_room]).unwrap(),
            "the nearest loaded amp, with its response, then the room"
        );
        assert_eq!(alone_hindrance(&project, room.id), None);
    }

    #[test]
    fn a_bypassed_block_plays_in_both_previews_and_stays_bypassed_once_chosen() {
        let mut amp = Node::block("amp");
        amp.model = Some(asset("old.nam"));
        amp.bypassed = true;
        let echo = Node::block_of(Processor::Delay, "echo");
        let project = Chain::new(vec![amp.clone(), echo]).unwrap();
        let mut session = Session::new(project.clone());
        let trial = Trial::Model {
            asset: asset("new.nam"),
            loudness: Some(-18.0),
        };

        for alone in [false, true] {
            session.set_preview(Some(Preview::new(amp.id, alone, trial.clone())));
            let heard = session.heard().into_owned();
            let block = heard.node(amp.id).unwrap();
            assert!(!block.bypassed, "alone: {alone}");
            assert_eq!(block.model, Some(asset("new.nam")), "alone: {alone}");
            assert_eq!(heard.roots().len(), if alone { 1 } else { 2 });
            assert_eq!(*session.chain(), project, "alone: {alone}");
        }

        assert!(session.set_model(amp.id, asset("new.nam"), Some(-18.0)));
        session.set_preview(None);
        let chosen = session.chain().node(amp.id).unwrap();
        assert_eq!(chosen.model, Some(asset("new.nam")));
        assert!(chosen.bypassed, "the block chosen keeps its bypass");
        assert_eq!(*session.heard(), *session.chain());
    }

    #[test]
    fn a_convolution_alone_hears_a_bypassed_amp_in_a_bypassed_lane_and_section_as_active() {
        let mut amp = Node::block("amp");
        amp.model = Some(asset("amp.nam"));
        amp.bypassed = true;
        let mut lane = Node::lane("1", vec![amp.clone()]);
        lane.bypassed = true;
        let mut section = Node::section("before", vec![lane]);
        section.bypassed = true;
        let room = Node::convolution("room", tried("old.wav"));
        let project = Chain::new(vec![section, room.clone()]).unwrap();
        let mut session = Session::new(project.clone());
        assert_eq!(alone_hindrance(&project, room.id), None);

        session.set_preview(Some(Preview::new(room.id, true, response_of("hall.wav"))));
        let mut heard_amp = amp.clone();
        heard_amp.bypassed = false;
        let mut heard_room = room.clone();
        heard_room.impulse_response = Some(tried("hall.wav"));
        assert_eq!(
            *session.heard(),
            Chain::new(vec![heard_amp, heard_room]).unwrap()
        );
        assert_eq!(*session.chain(), project);
    }

    #[test]
    fn alone_is_unavailable_and_says_why_without_a_loaded_amp_to_hear_the_response_with() {
        let amp = Node::block("amp");
        let room = Node::convolution("room", tried("old.wav"));
        let mut after = Node::block("after");
        after.model = Some(asset("after.nam"));
        let project = Chain::new(vec![amp.clone(), room.clone(), after]).unwrap();
        with_locale("fr", || {
            assert_eq!(
                alone_hindrance(&project, amp.id).as_deref(),
                Some("Le bloc n’a pas de modèle : seule la chaîne entière peut s’entendre.")
            );
            assert_eq!(
                alone_hindrance(&project, room.id).as_deref(),
                Some(
                    "Aucun bloc NAM avec un modèle ne précède ce bloc : seule la chaîne entière peut s’entendre."
                )
            );
        });

        // Asked anyway, the chain is heard.
        let mut session = Session::new(project.clone());
        session.set_preview(Some(Preview::new(room.id, true, response_of("hall.wav"))));
        assert_eq!(
            *session.heard(),
            with_response(&project, room.id, tried("hall.wav"))
        );
    }

    #[test]
    fn a_convolution_being_added_is_tried_where_adding_puts_it() {
        let mut amp = Node::block("amp");
        amp.model = Some(asset("amp.nam"));
        let project = Chain::new(vec![amp.clone()]).unwrap();
        let mut placed = Session::new(project.clone());
        let room = placed
            .add_convolution("room", tried("placeholder.wav"))
            .unwrap();
        let placed = placed.chain().clone();
        let mut session = Session::new(project.clone());

        session.set_preview(Some(
            Preview::new(room, true, response_of("hall.wav")).in_chain(placed.clone()),
        ));
        assert_eq!(
            *session.heard(),
            with_response(&placed, room, tried("hall.wav")),
            "the amp, then the room"
        );
        assert_eq!(alone_hindrance(&placed, room), None);
        assert_eq!(*session.chain(), project);
        session.set_preview(None);
        assert_eq!(*session.heard(), project);
    }

    #[test]
    fn a_convolution_being_added_is_heard_at_the_mix_adding_gives_the_file_tried() {
        let mix_heard = |session: &Session, block: NodeId| {
            let heard = session.heard();
            let node = heard.node(block).unwrap();
            node.parameters
                .value(parameters::find(node, parameters::CONVOLUTION_MIX).unwrap())
        };
        let kind = |file: &str, cabinet: bool| ImpulseResponseAsset {
            cabinet,
            ..tried(file)
        };
        let project = Chain::new(vec![Node::block("amp")]).unwrap();
        let mut placed = Session::new(project.clone());
        let added = placed
            .add_convolution("ir", kind("placeholder.wav", true))
            .unwrap();
        let placed = placed.chain().clone();
        let mut session = Session::new(project.clone());
        for (file, cabinet, expected) in [("hall.wav", false, 25.0), ("cab.wav", true, 100.0)] {
            let trial = Trial::Response {
                asset: kind(file, cabinet),
            };
            session.set_preview(Some(
                Preview::new(added, false, trial).in_chain(placed.clone()),
            ));
            assert_eq!(mix_heard(&session, added), expected, "{file}");
        }
        // A block already in the project keeps its mix whatever the file tried.
        let mut session = Session::new(project);
        let cab = session
            .add_convolution("cab", kind("cab.wav", true))
            .unwrap();
        let trial = Trial::Response {
            asset: kind("hall.wav", false),
        };
        session.set_preview(Some(Preview::new(cab, false, trial)));
        assert_eq!(mix_heard(&session, cab), 100.0);
    }

    #[test]
    fn a_wav_refused_by_the_wav_rules_is_silence_with_its_reason() {
        with_locale("en", || {
            let refused = response_trial(&Err(crate::impulse::invalid_text()));
            assert_eq!(
                refused.note(),
                Some(format!(
                    "Preview silent: {}",
                    crate::impulse::invalid_text()
                ))
            );
            assert_eq!(
                response_trial(&Ok(tried("v30.wav"))),
                response_of("v30.wav")
            );
            assert_eq!(response_of("v30.wav").note(), None);
            assert_eq!(
                journal_text("v30.wav", &response_of("v30.wav")),
                "Preview: v30.wav."
            );
        });
        let room = Node::convolution("room", tried("old.wav"));
        let project = Chain::new(vec![room.clone()]).unwrap();
        let mut session = Session::new(project);
        session.set_preview(Some(Preview::new(
            room.id,
            false,
            response_trial(&Err("bad".into())),
        )));
        let heard = session.heard().into_owned();
        assert!(silent(&heard.roots()[0]), "{heard:?}");
        assert!(!format!("{heard:?}").contains("old.wav"));
    }

    #[test]
    fn the_journal_says_what_the_preview_plays_or_why_it_plays_nothing() {
        with_locale("fr", || {
            let played = Trial::Model {
                asset: asset("crunch.nam"),
                loudness: None,
            };
            assert_eq!(
                journal_text("crunch.nam", &played),
                "Préécoute : crunch.nam."
            );
            assert_eq!(
                journal_text("casse.nam", &silent_trial()),
                "Préécoute silencieuse de casse.nam : Fichier illisible"
            );
        });
        with_locale("en", || {
            assert_eq!(
                journal_text("casse.nam", &silent_trial()),
                "Preview of casse.nam silent: Fichier illisible"
            );
        });
    }
}
