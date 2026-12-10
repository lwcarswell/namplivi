//! Whether a command can act now, decided in one place: the menu bar greys what cannot, the
//! palette and the help say it is unavailable, and the command itself refuses with the same
//! reason when its shortcut or the menu still sends it.

use crate::announcements::Announcement;
use crate::chain::{NodeKind, Processor};
use crate::commands::CommandId;
use crate::features::Features;
use crate::tabs::{TabError, TabKind, Tabs, held_by_the_daw, remote_refusal_text};
use crate::text::t;
use crate::updates::UpdateState;

/// What a command's availability depends on, read once for every command it is asked about.
pub struct Situation<'a, F> {
    /// The tabs, the one in front holding the session the chain's commands act on.
    pub tabs: &'a Tabs<F>,
    /// A TONE3000 session is kept on this computer.
    pub signed_in: bool,
    /// The meter's window is open: Ctrl+L brings it forward, whatever the selection.
    pub meter_open: bool,
    /// What the loaded engine plays; `None` before it is loaded, when nothing is denied.
    pub features: Option<Features>,
    /// Whether this run looks for updates, and whether a flow runs.
    pub update: UpdateState,
}

/// Why a command cannot act now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Hindrance {
    /// The chain or its history does not allow the edit: the command does nothing, unsaid.
    Chain,
    /// No block is selected, for a command on the selected block.
    NoBlock,
    /// The selected block is not a NAM block.
    NotNam,
    /// The selected NAM block has no impulse response to take off.
    NoImpulseResponse,
    /// The selected block is not a delay, for a command on a delay.
    NotDelay,
    /// The selected delay has no loop model to take off.
    NoLoopModel,
    /// Neither a lane nor a block of a lane is selected, for a command on a lane.
    NoLane,
    /// The tab in front is an instance's: the DAW holds its sound.
    Remote,
    Tab(TabError),
    SignedOut,
    /// The loaded engine does not play the kind of block the command adds.
    Feature,
    /// The update command, in a run that looks for no update or while a flow runs.
    Update(UpdateState),
}

impl Hindrance {
    /// What the command says when it is sent anyway; `None` when it runs and speaks for itself,
    /// or does nothing unsaid.
    pub fn refusal(&self) -> Option<String> {
        match self {
            Hindrance::NoBlock => Some(t("Select a block of the chain.")),
            Hindrance::NotNam => Some(t("This block is not a NAM block.")),
            Hindrance::NoImpulseResponse => Some(t("This block has no impulse response.")),
            Hindrance::NotDelay => Some(t("This block is not a delay.")),
            Hindrance::NoLoopModel => Some(t("This delay has no loop model.")),
            Hindrance::NoLane => Some(t("Select a lane of a parallel section.")),
            Hindrance::Remote => Some(remote_refusal_text()),
            Hindrance::Tab(error) => Some(error.text()),
            Hindrance::SignedOut => Some(t("Not signed in to TONE3000.")),
            Hindrance::Update(UpdateState::Running) => {
                Some(t("An update check is already under way."))
            }
            Hindrance::Update(_) => Some(t("This copy of Namplivi does not look for updates.")),
            Hindrance::Chain | Hindrance::Feature => None,
        }
    }

    /// Which announcement its refusal is, for the level it is said at; `None` when it says none.
    pub fn announcement(&self) -> Option<Announcement> {
        match self {
            Hindrance::NoBlock => Some(Announcement::NoBlock),
            Hindrance::NotNam => Some(Announcement::NotNam),
            Hindrance::NoImpulseResponse => Some(Announcement::NoImpulseResponse),
            Hindrance::NotDelay => Some(Announcement::NotDelay),
            Hindrance::NoLoopModel => Some(Announcement::NoLoopModel),
            Hindrance::NoLane => Some(Announcement::NoLane),
            Hindrance::Remote => Some(Announcement::HeldByTheDaw),
            Hindrance::Tab(_) => Some(Announcement::TabRefused),
            Hindrance::SignedOut => Some(Announcement::SignedOut),
            Hindrance::Update(_) => Some(Announcement::UpdateRefused),
            Hindrance::Chain | Hindrance::Feature => None,
        }
    }
}

impl<F: Clone> Situation<'_, F> {
    /// Why `id` cannot act now; `None` when it can.
    pub fn hindrance(&self, id: CommandId) -> Option<Hindrance> {
        let tab = self.tabs.current();
        if matches!(tab.kind(), TabKind::Remote(_)) && held_by_the_daw(id) {
            return Some(Hindrance::Remote);
        }
        if let Some(error) = self.tabs.refusal(id) {
            return Some(Hindrance::Tab(error));
        }
        let session = tab.session();
        let selected = session.selected().filter(|n| n.kind == NodeKind::Block);
        let block = |acts: bool| match selected {
            None => Some(Hindrance::NoBlock),
            Some(_) if !acts => Some(Hindrance::NotNam),
            Some(_) => None,
        };
        match id {
            CommandId::SignOutTone3000 => (!self.signed_in).then_some(Hindrance::SignedOut),
            CommandId::CheckForUpdate => {
                (self.update != UpdateState::Idle).then_some(Hindrance::Update(self.update))
            }
            CommandId::OpenNamMeter if self.meter_open => None,
            CommandId::LoadModel => block(selected.is_some_and(|n| n.processor.takes_model())),
            CommandId::ImpulseResponse => {
                block(selected.is_some_and(|n| n.processor.takes_impulse_response()))
            }
            CommandId::RemoveImpulseResponse => {
                // A convolution block never loses its own response: only Ctrl+R replaces it.
                let nam = selected.is_some_and(|n| n.processor == Processor::Nam);
                let has_one = selected.is_some_and(|n| n.impulse_response.is_some());
                block(nam).or((!has_one).then_some(Hindrance::NoImpulseResponse))
            }
            CommandId::OpenNamMeter => {
                block(selected.is_some_and(|n| n.processor == Processor::Nam))
            }
            CommandId::RemoveLoopModel
            | CommandId::SaveDelayPreset
            | CommandId::LoadDelayPreset => {
                let delay = selected.filter(|n| n.processor == Processor::Delay);
                match (selected, delay) {
                    (None, _) => Some(Hindrance::NoBlock),
                    (Some(_), None) => Some(Hindrance::NotDelay),
                    (_, Some(d)) if id == CommandId::RemoveLoopModel && d.model.is_none() => {
                        Some(Hindrance::NoLoopModel)
                    }
                    _ => None,
                }
            }
            CommandId::PanLeft | CommandId::PanRight | CommandId::CentrePan => {
                session.panned_lane().is_none().then_some(Hindrance::NoLane)
            }
            _ if !session.available(id) => Some(Hindrance::Chain),
            _ if self.features.is_some_and(|f| !f.permits(id)) => Some(Hindrance::Feature),
            _ => None,
        }
    }

    pub fn available(&self, id: CommandId) -> bool {
        self.hindrance(id).is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chain::{Chain, Node, NodeId};
    use crate::commands::Registry;
    use crate::impulse::ImpulseResponseAsset;
    use crate::model::ModelAsset;
    use crate::platform::Platform;
    use crate::session::Session;
    use crate::tabs::InstanceId;
    use crate::text::{command_label, plain, with_locale};

    /// A session on a NAM block "amp" and a gain block "level", the NAM block selected.
    fn blocks() -> (Session, NodeId, NodeId) {
        let amp = Node::block("amp");
        let level = Node::block_of(Processor::Gain, "level");
        let (amp_id, level_id) = (amp.id, level.id);
        let session = Session::new(Chain::new(vec![amp, level]).unwrap());
        (session, amp_id, level_id)
    }

    fn local(session: Session) -> Tabs<()> {
        Tabs::new("Song", session)
    }

    fn hindrance(tabs: &Tabs<()>, id: CommandId) -> Option<Hindrance> {
        Situation {
            tabs,
            signed_in: false,
            meter_open: false,
            update: UpdateState::Idle,
            features: None,
        }
        .hindrance(id)
    }

    #[test]
    fn the_selected_block_commands_need_a_block_of_their_kind() {
        let (mut session, amp, level) = blocks();
        let tabs = local(session.clone());
        for id in [
            CommandId::LoadModel,
            CommandId::ImpulseResponse,
            CommandId::OpenNamMeter,
        ] {
            assert_eq!(hindrance(&tabs, id), None, "{id:?} on a NAM block");
        }

        session.select(Some(level));
        let tabs = local(session.clone());
        assert_eq!(hindrance(&tabs, CommandId::LoadModel), None);
        for id in [CommandId::ImpulseResponse, CommandId::OpenNamMeter] {
            assert_eq!(hindrance(&tabs, id), Some(Hindrance::NotNam), "{id:?}");
        }

        session.select(None);
        let tabs = local(session.clone());
        for id in [
            CommandId::LoadModel,
            CommandId::ImpulseResponse,
            CommandId::OpenNamMeter,
        ] {
            assert_eq!(hindrance(&tabs, id), Some(Hindrance::NoBlock), "{id:?}");
        }

        session.select(Some(amp));
        let response = ImpulseResponseAsset {
            path: "cab.wav".to_string(),
            sha256: "0".repeat(64),
            sample_rate: 48_000,
            channels: 1,
            frames: 4800,
            cabinet: true,
        };
        assert!(session.set_impulse_response(amp, Some(response)));
        let tabs = local(session);
        assert_eq!(hindrance(&tabs, CommandId::ImpulseResponse), None);
    }

    /// The block commands on an effect block, on a section or a lane, and on a gain block that a
    /// model turns into a NAM block.
    #[test]
    fn effects_sections_and_lanes_refuse_the_block_commands() {
        let block_commands = [
            CommandId::LoadModel,
            CommandId::ImpulseResponse,
            CommandId::OpenNamMeter,
        ];
        let mut session = Session::new(Chain::empty());
        for effect in [
            Processor::Delay,
            Processor::Reverb,
            Processor::Compressor,
            Processor::NoiseGate,
        ] {
            session.add_block(effect, "fx").unwrap();
            let tabs = local(session.clone());
            for id in block_commands {
                // A delay takes a loop model.
                let expected = (!(effect == Processor::Delay && id == CommandId::LoadModel))
                    .then_some(Hindrance::NotNam);
                assert_eq!(hindrance(&tabs, id), expected, "{id:?} {effect:?}");
            }
        }

        let lane = Node::lane("A", vec![]);
        let section = Node::section("par", vec![lane.clone()]);
        let mut session = Session::new(Chain::new(vec![section.clone()]).unwrap());
        for selected in [section.id, lane.id] {
            session.select(Some(selected));
            let tabs = local(session.clone());
            for id in block_commands {
                assert_eq!(hindrance(&tabs, id), Some(Hindrance::NoBlock), "{id:?}");
            }
        }

        let mut session = Session::new(Chain::empty());
        let gain = session.add_block(Processor::Gain, "Gain").unwrap();
        let model = ModelAsset {
            path: "plexi.nam".to_string(),
            sha256: "0".repeat(64),
            assumed_sample_rate: None,
            submodel: None,
        };
        assert!(session.set_model(gain, model, None));
        let tabs = local(session);
        assert_eq!(hindrance(&tabs, CommandId::ImpulseResponse), None);
        assert_eq!(hindrance(&tabs, CommandId::OpenNamMeter), None);
    }

    /// A convolution block keeps its response: Ctrl+R chooses the file that replaces it, and
    /// removing it is refused, with its reason.
    #[test]
    fn on_a_convolution_block_ctrl_r_replaces_the_response_and_never_removes_it() {
        let response = ImpulseResponseAsset {
            path: "room.wav".to_string(),
            sha256: "0".repeat(64),
            sample_rate: 48_000,
            channels: 2,
            frames: 4800,
            cabinet: true,
        };
        let mut session = Session::new(Chain::empty());
        let room = session.add_convolution("room", response).unwrap();
        assert_eq!(session.selection(), Some(room));
        let tabs = local(session.clone());
        assert_eq!(hindrance(&tabs, CommandId::ImpulseResponse), None);
        for id in [
            CommandId::RemoveImpulseResponse,
            CommandId::LoadModel,
            CommandId::OpenNamMeter,
        ] {
            assert_eq!(hindrance(&tabs, id), Some(Hindrance::NotNam), "{id:?}");
        }
        // Taking it off is refused by the session too.
        assert!(!session.set_impulse_response(room, None));
    }

    /// Ctrl+Shift+I acts only on a NAM block that has an impulse response, and says why not
    /// anywhere else: on a NAM block without one, on another block, with nothing selected.
    #[test]
    fn removing_the_impulse_response_needs_a_nam_block_that_has_one() {
        let remove = CommandId::RemoveImpulseResponse;
        let (mut session, amp, level) = blocks();
        assert_eq!(
            hindrance(&local(session.clone()), remove),
            Some(Hindrance::NoImpulseResponse),
            "a NAM block without one"
        );
        let response = ImpulseResponseAsset {
            path: "cab.wav".to_string(),
            sha256: "0".repeat(64),
            sample_rate: 48_000,
            channels: 1,
            frames: 4800,
            cabinet: true,
        };
        assert!(session.set_impulse_response(amp, Some(response)));
        let tabs = local(session.clone());
        assert_eq!(hindrance(&tabs, remove), None, "a NAM block with one");
        assert_eq!(
            hindrance(&tabs, CommandId::ImpulseResponse),
            None,
            "Ctrl+R still chooses one"
        );
        session.select(Some(level));
        assert_eq!(
            hindrance(&local(session.clone()), remove),
            Some(Hindrance::NotNam),
            "a gain block"
        );
        session.select(None);
        assert_eq!(
            hindrance(&local(session.clone()), remove),
            Some(Hindrance::NoBlock),
            "no block"
        );
        assert!(session.undo());
        session.select(Some(amp));
        assert_eq!(
            hindrance(&local(session), remove),
            Some(Hindrance::NoImpulseResponse),
            "its response taken back by undo"
        );
        with_locale("fr", || {
            assert_eq!(
                Hindrance::NoImpulseResponse.refusal().as_deref(),
                Some("Ce bloc n’a pas de réponse impulsionnelle.")
            );
            assert_eq!(
                Hindrance::NotNam.refusal().as_deref(),
                Some("Ce bloc n’est pas un bloc NAM.")
            );
            assert_eq!(
                Hindrance::NoBlock.refusal().as_deref(),
                Some("Sélectionnez un bloc de la chaîne.")
            );
        });
        assert_eq!(
            Hindrance::NoImpulseResponse.announcement(),
            Some(Announcement::NoImpulseResponse)
        );
    }

    /// Ctrl+R has one label, in the menu and the palette, whatever the selection.
    #[test]
    fn ctrl_r_is_labelled_choose_an_impulse_response() {
        with_locale("fr", || {
            assert_eq!(
                plain(&command_label(CommandId::ImpulseResponse)),
                "Choisir une réponse impulsionnelle…"
            );
            assert_eq!(
                plain(&command_label(CommandId::RemoveImpulseResponse)),
                "Retirer la réponse impulsionnelle"
            );
        });
    }

    /// The pan commands act on a lane or a block of a lane, and say why not anywhere else.
    #[test]
    fn the_pan_commands_need_a_lane_or_a_block_of_a_lane() {
        let pans = [
            CommandId::PanLeft,
            CommandId::PanRight,
            CommandId::CentrePan,
        ];
        let lane = Node::lane("A", vec![Node::block("drive")]);
        let drive = lane.children[0].id;
        let section = Node::section("par", vec![lane.clone(), Node::lane("B", vec![])]);
        let amp = Node::block("amp");
        let mut session = Session::new(Chain::new(vec![amp.clone(), section.clone()]).unwrap());
        for selected in [Some(amp.id), Some(section.id), None] {
            session.select(selected);
            let tabs = local(session.clone());
            for id in pans {
                assert_eq!(hindrance(&tabs, id), Some(Hindrance::NoLane), "{id:?}");
            }
        }
        for selected in [lane.id, drive] {
            session.select(Some(selected));
            let tabs = local(session.clone());
            for id in pans {
                assert_eq!(hindrance(&tabs, id), None, "{id:?}");
            }
        }
        with_locale("fr", || {
            assert_eq!(
                Hindrance::NoLane.refusal().as_deref(),
                Some("Sélectionnez une voie d’une section parallèle.")
            );
        });
        assert_eq!(Hindrance::NoLane.announcement(), Some(Announcement::NoLane));
    }

    #[test]
    fn the_meter_already_open_comes_forward_whatever_the_selection() {
        let tabs = local(Session::new(Chain::empty()));
        let situation = Situation {
            tabs: &tabs,
            signed_in: false,
            meter_open: true,
            update: UpdateState::Idle,
            features: None,
        };
        assert!(situation.available(CommandId::OpenNamMeter));
    }

    #[test]
    fn the_local_audio_commands_are_refused_in_an_instances_tab_only() {
        let mut tabs = local(Session::new(Chain::empty()));
        let remote = [CommandId::AudioSettings, CommandId::AudioToggle];
        assert_eq!(hindrance(&tabs, CommandId::AudioSettings), None);
        assert_eq!(hindrance(&tabs, CommandId::AudioToggle), None);
        let index = tabs.open_remote(
            InstanceId("a".to_string()),
            "Lead",
            Session::new(Chain::empty()),
        );
        tabs.show(index, None);
        for id in remote {
            assert_eq!(hindrance(&tabs, id), Some(Hindrance::Remote), "{id:?}");
        }
        assert_eq!(hindrance(&tabs, CommandId::EmergencyMute), None);
    }

    #[test]
    fn closing_needs_another_tab_than_the_local_one_and_going_to_a_tab_needs_it_open() {
        let mut tabs = local(Session::new(Chain::empty()));
        assert_eq!(
            hindrance(&tabs, CommandId::CloseTab),
            Some(Hindrance::Tab(TabError::LocalTab))
        );
        assert_eq!(hindrance(&tabs, CommandId::GoToTab(1)), None);
        assert_eq!(
            hindrance(&tabs, CommandId::GoToTab(2)),
            Some(Hindrance::Tab(TabError::NoSuchTab(2)))
        );
        let index = tabs.open_remote(
            InstanceId("a".to_string()),
            "Lead",
            Session::new(Chain::empty()),
        );
        assert_eq!(hindrance(&tabs, CommandId::GoToTab(2)), None);
        assert_eq!(
            hindrance(&tabs, CommandId::GoToTab(3)),
            Some(Hindrance::Tab(TabError::NoSuchTab(3)))
        );
        tabs.show(index, None);
        assert_eq!(hindrance(&tabs, CommandId::CloseTab), None);
    }

    #[test]
    fn signing_out_needs_a_session_kept() {
        let tabs = local(Session::new(Chain::empty()));
        let with = |signed_in| Situation {
            tabs: &tabs,
            signed_in,
            meter_open: false,
            update: UpdateState::Idle,
            features: None,
        };
        assert_eq!(
            with(false).hindrance(CommandId::SignOutTone3000),
            Some(Hindrance::SignedOut)
        );
        assert!(with(true).available(CommandId::SignOutTone3000));
    }

    #[test]
    fn an_engine_without_an_effect_denies_adding_it() {
        let tabs = local(Session::new(Chain::empty()));
        let situation = Situation {
            tabs: &tabs,
            signed_in: false,
            meter_open: false,
            update: UpdateState::Idle,
            features: Some(Features(Features::DELAY)),
        };
        assert!(situation.available(CommandId::AddDelay));
        assert_eq!(
            situation.hindrance(CommandId::AddReverb),
            Some(Hindrance::Feature)
        );
    }

    /// The chain's commands keep the session's answer, and every other command without a
    /// condition can always act.
    #[test]
    fn the_chain_commands_follow_the_session_and_the_others_always_act() {
        let conditional = [
            CommandId::SignOutTone3000,
            CommandId::LoadModel,
            CommandId::ImpulseResponse,
            CommandId::RemoveImpulseResponse,
            CommandId::RemoveLoopModel,
            CommandId::SaveDelayPreset,
            CommandId::LoadDelayPreset,
            CommandId::OpenNamMeter,
            CommandId::CloseTab,
            CommandId::PanLeft,
            CommandId::PanRight,
            CommandId::CentrePan,
        ];
        let session = Session::new(Chain::empty());
        let tabs = local(session.clone());
        for command in Registry::standard(1, Platform::Windows).commands() {
            let id = command.id;
            if conditional.contains(&id) || matches!(id, CommandId::GoToTab(n) if n > 1) {
                continue;
            }
            let expected = (!session.available(id)).then_some(Hindrance::Chain);
            assert_eq!(hindrance(&tabs, id), expected, "{id:?}");
        }
    }

    #[test]
    fn each_refusal_says_why_and_the_others_run_or_stay_silent() {
        with_locale("en", || {
            assert_eq!(
                Hindrance::NotNam.refusal().as_deref(),
                Some("This block is not a NAM block.")
            );
            assert_eq!(
                Hindrance::Tab(TabError::LocalTab).refusal().as_deref(),
                Some("The local tab does not close.")
            );
            assert_eq!(
                Hindrance::SignedOut.refusal().as_deref(),
                Some("Not signed in to TONE3000.")
            );
            assert!(Hindrance::Remote.refusal().is_some());
            for silent in [Hindrance::Chain, Hindrance::Feature] {
                assert_eq!(silent.refusal(), None, "{silent:?}");
            }
        });
    }
}
