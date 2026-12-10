//! The session: the chain being edited, the selection, and the history of changes. Each command
//! that changes the chain is one undo step, recorded with the selection before and after it:
//! undo and redo restore the selection with the chain.

use std::borrow::Cow;

use crate::chain::{
    Chain, Location, MAX_NAME, NameError, Node, NodeId, NodeKind, Processor, checked_name,
    same_name,
};
use crate::commands::CommandId;
use crate::impulse::ImpulseResponseAsset;
use crate::model::ModelAsset;
use crate::parameters::{self, Parameters};
use crate::preview::Preview;
use crate::state_package::InputMode;

/// The most lanes a section holds: the engine plays eight.
pub const MAX_LANES: usize = 8;

/// Where a block added in parallel goes.
enum ParallelPlace {
    /// Around this first-level node: a new section, the node in its first lane.
    Around(Location),
    /// A new lane of this section, at this index.
    Lane { section: NodeId, index: usize },
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Snapshot {
    chain: Chain,
    selection: Option<NodeId>,
    input_mode: InputMode,
}

#[derive(Clone, Debug)]
struct Step {
    before: Snapshot,
    after: Snapshot,
}

#[derive(Clone, Debug, Default)]
pub struct Session {
    chain: Chain,
    selection: Option<NodeId>,
    /// How a remote tab's instance takes a stereo input; a local tab keeps the default.
    input_mode: InputMode,
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// The internal clipboard: the node as it was copied or cut. Outside the history.
    clipboard: Option<Node>,
    /// The parameter a held key is changing, and the state before the key went down: the whole
    /// gesture becomes one undo step when it ends.
    gesture: Option<(ParameterAddress, Snapshot)>,
    /// The file a browser is trying: outside the history, the chain and what is saved.
    preview: Option<Preview>,
}

/// What a pan command does to a lane's pan.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PanChange {
    /// Where the pan setting is.
    pub address: ParameterAddress,
    /// Its value before the command.
    pub from: f64,
    /// The value the command gives it: `from` again at a limit.
    pub to: f64,
}

/// One setting of one node, by identifiers that survive moves, saves and undo: never by position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParameterAddress {
    pub node: NodeId,
    pub id: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParameterError {
    /// No such node, or the node has no such setting.
    Unknown,
    /// Not a value the setting takes.
    Invalid,
}

impl Session {
    /// A session on `chain`, its first node selected, with an empty history.
    pub fn new(chain: Chain) -> Session {
        let selection = chain.roots().first().map(|n| n.id);
        Session {
            chain,
            selection,
            input_mode: InputMode::default(),
            undo: Vec::new(),
            redo: Vec::new(),
            clipboard: None,
            gesture: None,
            preview: None,
        }
    }

    /// This session with `mode` as its input mode, outside the history.
    pub fn with_input_mode(mut self, mode: InputMode) -> Session {
        self.input_mode = mode;
        self
    }

    pub fn chain(&self) -> &Chain {
        &self.chain
    }

    pub fn input_mode(&self) -> InputMode {
        self.input_mode
    }

    /// Starts, changes or ends (`None`) the preview, outside the history.
    pub fn set_preview(&mut self, mut preview: Option<Preview>) {
        if let (Some(next), Some(previous)) = (&mut preview, &self.preview) {
            next.follow(previous);
        }
        self.preview = preview;
    }

    pub fn preview(&self) -> Option<&Preview> {
        self.preview.as_ref()
    }

    /// The chain the engine plays: the preview's trial chain while one runs, otherwise the
    /// project's.
    pub fn heard(&self) -> Cow<'_, Chain> {
        match &self.preview {
            Some(preview) => Cow::Owned(preview.chain(&self.chain)),
            None => Cow::Borrowed(&self.chain),
        }
    }

    /// Changes the input mode as one undo step, the chain and the selection kept; the same mode
    /// records nothing.
    pub fn set_input_mode(&mut self, mode: InputMode) -> bool {
        self.end_gesture(true);
        if mode == self.input_mode {
            return false;
        }
        let before = self.snapshot();
        self.input_mode = mode;
        let after = self.snapshot();
        self.undo.push(Step { before, after });
        self.redo.clear();
        true
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            chain: self.chain.clone(),
            selection: self.selection,
            input_mode: self.input_mode,
        }
    }

    pub fn selection(&self) -> Option<NodeId> {
        self.selection
    }

    pub fn selected(&self) -> Option<&Node> {
        self.selection.and_then(|id| self.chain.node(id))
    }

    /// Moves the selection, as browsing the tree does: no history. An unknown node is refused.
    /// Selecting another node ends the gesture in progress, as a released key does.
    pub fn select(&mut self, id: Option<NodeId>) -> bool {
        if id.is_some_and(|id| self.chain.node(id).is_none()) {
            return false;
        }
        if id != self.selection {
            self.end_gesture(true);
        }
        self.selection = id;
        true
    }

    /// Whether `command` can run now. Commands that neither edit the chain nor need the selection
    /// always can.
    pub fn available(&self, command: CommandId) -> bool {
        let selected = self.selected();
        match command {
            CommandId::Add
            | CommandId::AddGain
            | CommandId::AddDelay
            | CommandId::AddReverb
            | CommandId::AddCompressor
            | CommandId::AddNoiseGate
            | CommandId::AddConvolution => true,
            CommandId::Rename | CommandId::Bypass => selected.is_some(),
            CommandId::Delete => selected.is_some_and(|n| n.kind != NodeKind::Lane),
            CommandId::MoveUp => self.neighbour(-1).is_some(),
            CommandId::MoveDown => self.neighbour(1).is_some(),
            CommandId::AddParallel => self.parallel_place().is_some(),
            CommandId::MoveLeft => self.adjacent_lane(-1).is_some(),
            CommandId::MoveRight => self.adjacent_lane(1).is_some(),
            CommandId::PanLeft | CommandId::PanRight | CommandId::CentrePan => {
                self.panned_lane().is_some()
            }
            CommandId::Duplicate | CommandId::Copy | CommandId::Cut => {
                selected.is_some_and(|n| n.kind != NodeKind::Lane)
            }
            // A section goes at the first level only: one layer of parallel in the interface.
            CommandId::Paste => self.clipboard.as_ref().is_some_and(|node| {
                node.kind != NodeKind::Section
                    || selected.is_none_or(|n| {
                        n.kind != NodeKind::Lane
                            && self.chain.locate(n.id).is_some_and(|l| l.parent.is_none())
                    })
            }),
            CommandId::Undo => {
                !self.undo.is_empty()
                    || self
                        .gesture
                        .as_ref()
                        .is_some_and(|(_, before)| before.chain != self.chain)
            }
            CommandId::Redo => !self.redo.is_empty(),
            // The block commands depend on the selection, but `Situation::hindrance` decides them,
            // with the reason it gives.
            CommandId::LoadModel
            | CommandId::ImpulseResponse
            | CommandId::RemoveImpulseResponse
            | CommandId::RemoveLoopModel
            | CommandId::SaveDelayPreset
            | CommandId::LoadDelayPreset
            | CommandId::OpenNamMeter
            | CommandId::CompactSettings
            | CommandId::NewChain
            | CommandId::OpenProject
            | CommandId::SaveProject
            | CommandId::SaveAs
            | CommandId::BrowseTone3000
            | CommandId::SignOutTone3000
            | CommandId::OpenModelsFolder
            | CommandId::OpenImpulseResponsesFolder
            | CommandId::Folders
            | CommandId::Exit
            | CommandId::AudioSettings
            | CommandId::AudioToggle
            | CommandId::EmergencyMute
            | CommandId::AudioStatus
            | CommandId::Language(_)
            | CommandId::Palette
            | CommandId::Journal
            | CommandId::DetailedJournal
            | CommandId::OpenLogFolder
            | CommandId::CheckForUpdate
            | CommandId::About
            | CommandId::Manual
            | CommandId::NextTab
            | CommandId::PreviousTab
            | CommandId::GoToTab(_)
            | CommandId::CloseTab
            | CommandId::Verbosity(_)
            | CommandId::Help => true,
        }
    }

    /// Replaces the whole chain by `chain`, its first node selected, as one undo step: undo gives
    /// back the chain and the selection before.
    pub fn replace(&mut self, chain: Chain) {
        let selection = chain.roots().first().map(|n| n.id);
        self.commit(chain, selection);
    }

    /// Adds a block named `name` after the selection, or at the end of the selected lane, or at
    /// the end of the chain when nothing is selected, and selects it. A name its new siblings
    /// already use gets " (2)", " (3)"...
    pub fn add(&mut self, name: &str) -> Result<NodeId, NameError> {
        self.add_block(Processor::Nam, name)
    }

    /// Adds a block of the kind `processor`, as [`Session::add`] adds a NAM block.
    pub fn add_block(&mut self, processor: Processor, name: &str) -> Result<NodeId, NameError> {
        let name = checked_name(name)?;
        Ok(self.insert(Node::block_of(processor, &name)))
    }

    /// Adds a convolution block playing `asset`, as [`Session::add`] adds a NAM block: the
    /// block and its response are one undo step.
    pub fn add_convolution(
        &mut self,
        name: &str,
        asset: ImpulseResponseAsset,
    ) -> Result<NodeId, NameError> {
        let name = checked_name(name)?;
        Ok(self.insert(Node::convolution(&name, asset)))
    }

    /// Adds a block of the kind `processor` named `name` in a new lane, and selects it, as one
    /// undo step. Around a
    /// first-level block, a section named `section_name` takes the block's place, the block in
    /// its first lane; in a section, the new lane goes after the selected lane or the lane of the
    /// selected block, or last when the section is selected. Lanes are named `lane_name`,
    /// numbered among their siblings: never a second layer of parallel. `None` without a
    /// selection, with an invalid name, or in a section that has [`MAX_LANES`] already.
    pub fn add_parallel(
        &mut self,
        processor: Processor,
        name: &str,
        section_name: &str,
        lane_name: &str,
    ) -> Option<NodeId> {
        let name = checked_name(name).ok()?;
        self.add_parallel_block(Node::block_of(processor, &name), section_name, lane_name)
    }

    /// Adds a convolution block playing `asset` in a new lane, as [`Session::add_parallel`] adds
    /// a block: one undo step.
    pub fn add_parallel_convolution(
        &mut self,
        name: &str,
        asset: ImpulseResponseAsset,
        section_name: &str,
        lane_name: &str,
    ) -> Option<NodeId> {
        let name = checked_name(name).ok()?;
        self.add_parallel_block(Node::convolution(&name, asset), section_name, lane_name)
    }

    fn add_parallel_block(
        &mut self,
        block: Node,
        section_name: &str,
        lane_name: &str,
    ) -> Option<NodeId> {
        let (section_name, lane_name) = (
            checked_name(section_name).ok()?,
            checked_name(lane_name).ok()?,
        );
        let place = self.parallel_place()?;
        let id = block.id;
        let mut next = self.chain.clone();
        match place {
            ParallelPlace::Around(location) => {
                let siblings = next.children_mut(location.parent);
                let node = siblings.remove(location.index);
                let first = Node::lane(&lane_name, vec![node]);
                let second_name = unique_name(&lane_name, std::slice::from_ref(&first));
                let second = Node::lane(&second_name, vec![block]);
                let section_name = unique_name(&section_name, siblings);
                siblings.insert(
                    location.index,
                    Node::section(&section_name, vec![first, second]),
                );
            }
            ParallelPlace::Lane { section, index } => {
                let lanes = next.children_mut(Some(section));
                let lane = Node::lane(&unique_name(&lane_name, lanes), vec![block]);
                lanes.insert(index, lane);
            }
        }
        self.commit(next, Some(id));
        Some(id)
    }

    fn parallel_place(&self) -> Option<ParallelPlace> {
        let selected = self.selected()?;
        let location = self.chain.locate(selected.id)?;
        let parent = location.parent.and_then(|id| self.chain.node(id));
        let (section, index) = match (selected.kind, parent) {
            (NodeKind::Section, _) => (selected, selected.children.len()),
            (NodeKind::Lane, Some(section)) => (section, location.index + 1),
            (NodeKind::Block, Some(lane)) if lane.kind == NodeKind::Lane => {
                let at = self.chain.locate(lane.id)?;
                (self.chain.node(at.parent?)?, at.index + 1)
            }
            (NodeKind::Block, None) => return Some(ParallelPlace::Around(location)),
            _ => return None,
        };
        (section.children.len() < MAX_LANES).then_some(ParallelPlace::Lane {
            section: section.id,
            index,
        })
    }

    /// Moves the selected block of a lane to the end of the previous lane, numbered if a block
    /// there has its name, the selection kept. A lane left empty goes with it, as
    /// [`Session::delete`] says, in the same undo step.
    pub fn move_left(&mut self) -> bool {
        self.move_to_lane(-1)
    }

    /// Moves the selected block of a lane to the end of the next lane, as
    /// [`Session::move_left`] does to the previous one.
    pub fn move_right(&mut self) -> bool {
        self.move_to_lane(1)
    }

    fn move_to_lane(&mut self, direction: isize) -> bool {
        let Some((location, destination)) = self.adjacent_lane(direction) else {
            return false;
        };
        let lane = location.parent.expect("a block of a lane");
        let mut next = self.chain.clone();
        let mut node = next.children_mut(Some(lane)).remove(location.index);
        let lanes = next.children_mut(Some(destination));
        node.name = unique_name(&node.name, lanes);
        lanes.push(node);
        let next = without_empty_lane(next, lane);
        self.commit(next, self.selection);
        true
    }

    /// The lane the pan commands act on: the selected lane, or the lane that holds the selected
    /// block.
    pub fn panned_lane(&self) -> Option<&Node> {
        let selected = self.selected()?;
        if selected.kind == NodeKind::Lane {
            return Some(selected);
        }
        let parent = self.chain.node(self.chain.locate(selected.id)?.parent?)?;
        (parent.kind == NodeKind::Lane).then_some(parent)
    }

    /// What `command`, a pan command, does to the pan of [`Session::panned_lane`]: a coarse step
    /// to either side, or the centre.
    pub fn pan_change(&self, command: CommandId) -> Option<PanChange> {
        let lane = self.panned_lane()?;
        let descriptor = parameters::find(lane, parameters::PAN)?;
        let value = lane.parameters.value(descriptor);
        let next = match command {
            CommandId::PanLeft => descriptor.step(value, -1, true),
            CommandId::PanRight => descriptor.step(value, 1, true),
            CommandId::CentrePan => descriptor.default,
            _ => return None,
        };
        let address = ParameterAddress {
            node: lane.id,
            id: parameters::PAN,
        };
        Some(PanChange {
            address,
            from: value,
            to: next,
        })
    }

    /// Where the selected block is, and the lane `direction` away from its own.
    fn adjacent_lane(&self, direction: isize) -> Option<(Location, NodeId)> {
        let selected = self.selected().filter(|n| n.kind != NodeKind::Lane)?;
        let location = self.chain.locate(selected.id)?;
        let lane = self.chain.node(location.parent?)?;
        if lane.kind != NodeKind::Lane {
            return None;
        }
        let lanes = self.chain.siblings(lane.id);
        let index = self.chain.locate(lane.id)?.index;
        let target = lanes.get(index.checked_add_signed(direction)?)?;
        Some((location, target.id))
    }

    /// Puts a copy of the selection, with new identities all the way down, right after it, and
    /// selects the copy. A lane is not duplicated.
    pub fn duplicate(&mut self) -> bool {
        let Some(copy) = self
            .selected()
            .filter(|_| self.available(CommandId::Duplicate))
            .map(Node::duplicate)
        else {
            return false;
        };
        self.insert(copy);
        true
    }

    /// Whether the selection may take `name`: a valid name no sibling has, whatever the case.
    /// Gives the name as it would be stored.
    pub fn check_rename(&self, name: &str) -> Result<String, NameError> {
        let name = checked_name(name)?;
        if let Some(selected) = self.selected() {
            let taken = self
                .chain
                .siblings(selected.id)
                .iter()
                .any(|n| n.id != selected.id && same_name(&n.name, &name));
            if taken {
                return Err(NameError::Taken);
            }
        }
        Ok(name)
    }

    /// Renames the selection. `Ok(false)` when nothing is selected or the name is unchanged:
    /// nothing is recorded then.
    pub fn rename(&mut self, name: &str) -> Result<bool, NameError> {
        let name = self.check_rename(name)?;
        let Some(id) = self.selection.filter(|_| self.available(CommandId::Rename)) else {
            return Ok(false);
        };
        if self.chain.node(id).is_some_and(|n| n.name == name) {
            return Ok(false);
        }
        let mut next = self.chain.clone();
        next.node_mut(id).expect("the selection exists").name = name;
        self.commit(next, Some(id));
        Ok(true)
    }

    /// Bypasses the selection if it is active, activates it if it is bypassed.
    pub fn toggle_bypass(&mut self) -> bool {
        let Some(id) = self.selection.filter(|_| self.available(CommandId::Bypass)) else {
            return false;
        };
        let mut next = self.chain.clone();
        let node = next.node_mut(id).expect("the selection exists");
        node.bypassed = !node.bypassed;
        self.commit(next, Some(id));
        true
    }

    /// Deletes the selection, without confirmation since it can be undone. The selection goes to
    /// the next sibling, otherwise the previous one, otherwise the nearest parent left, otherwise
    /// the next node left in reading order, otherwise the previous one; none when the chain is
    /// left empty. A lane is not deleted on its own, but one left empty goes, and a section left
    /// with one lane gives its blocks back to the chain when neither has settings of its own,
    /// all in the same undo step.
    pub fn delete(&mut self) -> bool {
        let Some(id) = self.selection.filter(|_| self.available(CommandId::Delete)) else {
            return false;
        };
        let location = self.chain.locate(id).expect("the selection exists");
        let siblings = self.chain.children(location.parent);
        let focus = siblings
            .get(location.index + 1)
            .or_else(|| location.index.checked_sub(1).map(|i| &siblings[i]))
            .map(|n| n.id)
            .or(location.parent);
        let next = removed(self.chain.clone(), id);
        let focus = focus_after_removal(&self.chain, &next, id, focus);
        self.commit(next, focus);
        true
    }

    /// Moves the selection before its previous sibling, keeping its identity, its name and the
    /// selection. A lane does not move; nothing moves past the edge of its siblings.
    pub fn move_up(&mut self) -> bool {
        self.move_by(-1)
    }

    /// Moves the selection after its next sibling, as [`Session::move_up`] does before it.
    pub fn move_down(&mut self) -> bool {
        self.move_by(1)
    }

    fn move_by(&mut self, offset: isize) -> bool {
        let Some((location, target)) = self.neighbour(offset) else {
            return false;
        };
        let mut next = self.chain.clone();
        next.children_mut(location.parent)
            .swap(location.index, target);
        self.commit(next, self.selection);
        true
    }

    /// Where the selection is, and the index of the sibling `offset` away it would swap with.
    fn neighbour(&self, offset: isize) -> Option<(Location, usize)> {
        let selected = self.selected().filter(|n| n.kind != NodeKind::Lane)?;
        let location = self.chain.locate(selected.id)?;
        let target = location.index.checked_add_signed(offset)?;
        (target < self.chain.children(location.parent).len()).then_some((location, target))
    }

    /// Keeps the selection, as it is now, in the internal clipboard. Records nothing: the chain
    /// does not change. A lane is not copied.
    pub fn copy(&mut self) -> bool {
        let Some(node) = self.selected().filter(|_| self.available(CommandId::Copy)) else {
            return false;
        };
        self.clipboard = Some(node.clone());
        true
    }

    /// Hands the internal clipboard over, leaving this session's empty: the window has one
    /// clipboard, which follows the tab in front.
    pub(crate) fn take_clipboard(&mut self) -> Option<Node> {
        self.clipboard.take()
    }

    pub(crate) fn set_clipboard(&mut self, node: Option<Node>) {
        self.clipboard = node;
    }

    /// Copies the selection, then deletes it as [`Session::delete`] does, as one undo step. Undo
    /// brings the node back and leaves it in the clipboard too.
    pub fn cut(&mut self) -> bool {
        let Some(node) = self
            .selected()
            .filter(|_| self.available(CommandId::Cut))
            .cloned()
        else {
            return false;
        };
        self.clipboard = Some(node);
        self.delete()
    }

    /// Puts a copy of the clipboard, with new identities, where [`Session::add`] puts a block,
    /// numbered if a new sibling has its name, and selects it.
    pub fn paste(&mut self) -> bool {
        let Some(copy) = self
            .clipboard
            .as_ref()
            .filter(|_| self.available(CommandId::Paste))
            .map(Node::duplicate)
        else {
            return false;
        };
        self.insert(copy);
        true
    }

    /// Gives the block `id` the model `asset`, whose file declares the reference loudness
    /// `loudness`: one undo step, the selection kept. A gain block becomes a NAM block. The block
    /// plays normalized when the model allows it and the user has not chosen Raw, raw otherwise.
    /// A delay keeps its kind and plays the model in its loop. `false` for an unknown node, a
    /// section or a lane, a reverb or a compressor, or the model it already has.
    pub fn set_model(&mut self, id: NodeId, asset: ModelAsset, loudness: Option<f64>) -> bool {
        match self.chain.node(id) {
            Some(node)
                if node.kind == NodeKind::Block
                    && node.processor.takes_model()
                    && node.model.as_ref() != Some(&asset) => {}
            _ => return false,
        }
        let mut next = self.chain.clone();
        let block = next.node_mut(id).expect("the block exists");
        give_model(block, asset, loudness);
        self.commit(next, self.selection);
        true
    }

    /// Takes the loop model off the delay `id`: one undo step. `false` for another node or a
    /// delay without one.
    pub fn remove_loop_model(&mut self, id: NodeId) -> bool {
        match self.chain.node(id) {
            Some(node) if node.processor == Processor::Delay && node.model.is_some() => {}
            _ => return false,
        }
        let mut next = self.chain.clone();
        next.node_mut(id).expect("the block exists").model = None;
        self.commit(next, self.selection);
        true
    }

    /// Sets `preset` on the delay `id`, its loop model `model` (the preset's, checked again, or
    /// none): one undo step, the name kept. A setting the preset lacks goes back to its default;
    /// the built-in preset becomes Custom settings. `false` for another node, or when nothing
    /// changes.
    pub fn apply_delay_preset(
        &mut self,
        id: NodeId,
        preset: &crate::delay_preset::DelayPreset,
        model: Option<ModelAsset>,
    ) -> bool {
        let Some(node) = self.chain.node(id) else {
            return false;
        };
        if node.kind != NodeKind::Block || node.processor != Processor::Delay {
            return false;
        }
        let mut next = self.chain.clone();
        let block = next.node_mut(id).expect("the block exists");
        for descriptor in parameters::for_node(block) {
            let value = preset
                .values
                .iter()
                .find(|(i, _)| i == descriptor.id)
                .map_or(descriptor.default, |(_, v)| *v);
            block.parameters.set(descriptor, value);
        }
        block.model = model;
        if next == self.chain {
            return false;
        }
        self.commit(next, self.selection);
        true
    }

    /// Gives the block `id` the impulse response `asset`, or takes its own off with `None`: one
    /// undo step, the selection kept, the name too. `false` for an unknown node, a section or a
    /// lane, a block that plays no response, a convolution block's response taken off, or what
    /// the block already has.
    pub fn set_impulse_response(
        &mut self,
        id: NodeId,
        asset: Option<ImpulseResponseAsset>,
    ) -> bool {
        match self.chain.node(id) {
            Some(node)
                if node.kind == NodeKind::Block
                    && node.processor.takes_impulse_response()
                    && (asset.is_some() || node.processor != Processor::Convolution)
                    && node.impulse_response != asset => {}
            _ => return false,
        }
        let mut next = self.chain.clone();
        next.node_mut(id)
            .expect("the block exists")
            .impulse_response = asset;
        self.commit(next, self.selection);
        true
    }

    /// Sets the parameter at `address` to `value`, as one undo step, the selection kept; within
    /// a gesture, the gesture's step. `Ok(false)` when it already has that value: nothing is
    /// recorded then.
    pub fn set_parameter(
        &mut self,
        address: ParameterAddress,
        value: f64,
    ) -> Result<bool, ParameterError> {
        let node = self
            .chain
            .node(address.node)
            .ok_or(ParameterError::Unknown)?;
        let descriptor = parameters::find(node, address.id).ok_or(ParameterError::Unknown)?;
        if !descriptor.is_valid(value) {
            return Err(ParameterError::Invalid);
        }
        if self.gesture.as_ref().is_some_and(|(a, _)| *a != address) {
            self.end_gesture(true);
        }
        let node = self.chain.node(address.node).expect("checked above");
        if node.parameters.value(descriptor) == value {
            return Ok(false);
        }
        let mut next = self.chain.clone();
        let target = next.node_mut(address.node).expect("checked above");
        target.parameters.set(descriptor, value);
        parameters::follow(target, address.id, value);
        if address.id == parameters::OUTPUT_MODE {
            target.raw_output_chosen = value == parameters::RAW;
        }
        if self.gesture.is_some() {
            next.validate().expect("a parameter keeps the chain valid");
            self.chain = next;
        } else {
            self.commit(next, self.selection);
        }
        Ok(true)
    }

    /// A key starts changing the parameter at `address`, and will repeat while held: its
    /// changes until [`Session::end_gesture`] make one undo step. Ends any other gesture first.
    pub fn begin_gesture(&mut self, address: ParameterAddress) -> bool {
        let known = self
            .chain
            .node(address.node)
            .is_some_and(|node| parameters::find(node, address.id).is_some());
        if !known {
            return false;
        }
        self.end_gesture(true);
        let before = self.snapshot();
        self.gesture = Some((address, before));
        true
    }

    /// The key was released: the gesture's changes become one undo step, or, `commit` false,
    /// are taken back. Nothing is recorded when the value came back where it was.
    pub fn end_gesture(&mut self, commit: bool) {
        let Some((_, before)) = self.gesture.take() else {
            return;
        };
        if before.chain == self.chain {
            return;
        }
        if commit {
            let after = self.snapshot();
            self.undo.push(Step { before, after });
            self.redo.clear();
        } else {
            self.restore(before);
        }
    }

    pub fn gesture_active(&self) -> bool {
        self.gesture.is_some()
    }

    /// The parameter a held key is changing, if any.
    pub fn gesture(&self) -> Option<ParameterAddress> {
        self.gesture.as_ref().map(|(address, _)| *address)
    }

    /// Goes back to the chain and the selection before the last change.
    pub fn undo(&mut self) -> bool {
        self.end_gesture(true);
        let Some(step) = self.undo.pop() else {
            return false;
        };
        self.restore(step.before.clone());
        self.redo.push(step);
        true
    }

    /// Makes the last undone change again, with the selection it had.
    pub fn redo(&mut self) -> bool {
        self.end_gesture(true);
        let Some(step) = self.redo.pop() else {
            return false;
        };
        self.restore(step.after.clone());
        self.undo.push(step);
        true
    }

    /// Inserts `node` where [`Session::add`] puts a block, numbered if a new sibling has its
    /// name, as one undo step that selects it.
    fn insert(&mut self, mut node: Node) -> NodeId {
        let (parent, index) = match self.selected() {
            None => (None, self.chain.roots().len()),
            Some(selected) if selected.kind == NodeKind::Lane => {
                (Some(selected.id), selected.children.len())
            }
            Some(selected) => {
                let location = self
                    .chain
                    .locate(selected.id)
                    .expect("the selection exists");
                (location.parent, location.index + 1)
            }
        };
        node.name = unique_name(&node.name, self.chain.children(parent));
        let id = node.id;
        let mut next = self.chain.clone();
        next.children_mut(parent).insert(index, node);
        self.commit(next, Some(id));
        id
    }

    /// Records one undo step from the current state to `chain` and `selection`.
    fn commit(&mut self, chain: Chain, selection: Option<NodeId>) {
        // The gesture's own step first: `chain` already includes its changes.
        self.end_gesture(true);
        chain.validate().expect("a command keeps the chain valid");
        let before = Snapshot {
            chain: std::mem::take(&mut self.chain),
            selection: self.selection,
            input_mode: self.input_mode,
        };
        let after = Snapshot {
            chain,
            selection,
            input_mode: self.input_mode,
        };
        self.restore(after.clone());
        self.undo.push(Step { before, after });
        self.redo.clear();
    }

    /// A recorded selection that no longer exists falls back on the first node.
    fn restore(&mut self, snapshot: Snapshot) {
        let selection = snapshot
            .selection
            .filter(|id| snapshot.chain.node(*id).is_some())
            .or_else(|| {
                snapshot
                    .selection
                    .and_then(|_| snapshot.chain.roots().first().map(|n| n.id))
            });
        self.chain = snapshot.chain;
        self.selection = selection;
        self.input_mode = snapshot.input_mode;
    }
}

/// `chain` without the node `id`, and without the lane it may leave empty (see
/// [`without_empty_lane`]).
fn removed(mut chain: Chain, id: NodeId) -> Chain {
    let location = chain.locate(id).expect("the node is in the chain");
    chain.children_mut(location.parent).remove(location.index);
    match location.parent {
        Some(parent) => without_empty_lane(chain, parent),
        None => chain,
    }
}

/// `chain` without `lane` if it is an empty lane: its section goes if no lane is left, and a
/// section left with one lane, neither bypassed nor set away from its defaults, is dissolved:
/// that lane's blocks take its place, numbered against their new siblings.
fn without_empty_lane(mut chain: Chain, lane: NodeId) -> Chain {
    let Some(node) = chain.node(lane) else {
        return chain;
    };
    if node.kind != NodeKind::Lane || !node.children.is_empty() {
        return chain;
    }
    let at = chain.locate(lane).expect("the lane is in the chain");
    let section = at.parent.expect("a lane sits in a section");
    chain.children_mut(Some(section)).remove(at.index);
    let place = chain.locate(section).expect("the section is in the chain");
    let left = chain.node(section).expect("the section is in the chain");
    let plain = |n: &Node| !n.bypassed && n.parameters == Parameters::default();
    let dissolved = match left.children.as_slice() {
        [] => Vec::new(),
        [only] if plain(left) && plain(only) => only.children.clone(),
        _ => return chain,
    };
    if dissolved.is_empty() {
        return removed(chain, section);
    }
    let siblings = chain.children_mut(place.parent);
    siblings.remove(place.index);
    for (offset, mut child) in dissolved.into_iter().enumerate() {
        child.name = unique_name(&child.name, siblings);
        siblings.insert(place.index + offset, child);
    }
    chain
}

/// Who takes the focus once `removed` is gone from `before`, leaving `after`: `preferred` if
/// it is still there, otherwise the nearest parent left, otherwise the next node left in reading
/// order, otherwise the previous one.
fn focus_after_removal(
    before: &Chain,
    after: &Chain,
    removed: NodeId,
    preferred: Option<NodeId>,
) -> Option<NodeId> {
    let left = |id: &NodeId| after.node(*id).is_some();
    if let Some(id) = preferred.filter(left) {
        return Some(id);
    }
    let mut parent = before.locate(removed).and_then(|l| l.parent);
    while let Some(id) = parent {
        if left(&id) {
            return Some(id);
        }
        parent = before.locate(id).and_then(|l| l.parent);
    }
    let order: Vec<NodeId> = before.nodes().iter().map(|n| n.id).collect();
    let at = order.iter().position(|id| *id == removed)?;
    order[at + 1..]
        .iter()
        .chain(order[..at].iter().rev())
        .copied()
        .find(|id| left(id))
}

/// `desired`, or the first of `desired (2)`, `desired (3)`... that no sibling has, shortened to
/// keep within [`MAX_NAME`] characters.
pub(crate) fn unique_name(desired: &str, siblings: &[Node]) -> String {
    let taken = |name: &str| siblings.iter().any(|n| same_name(&n.name, name));
    if !taken(desired) {
        return desired.to_string();
    }
    (2..)
        .map(|i| {
            let suffix = format!(" ({i})");
            let kept: String = desired
                .chars()
                .take(MAX_NAME - suffix.chars().count())
                .collect();
            format!("{}{suffix}", kept.trim_end())
        })
        .find(|candidate| !taken(candidate))
        .expect("a free suffix exists")
}

/// `block` given the model `asset`, whose file declares `loudness`, as choosing it does: a gain
/// block becomes a NAM block, its input gain kept, and the output normalized when the model allows
/// it and the user has not chosen Raw. A delay stays a delay, its settings kept: the model plays in
/// its loop.
pub(crate) fn give_model(block: &mut Node, asset: ModelAsset, loudness: Option<f64>) {
    if block.processor == Processor::Delay {
        block.model = Some(asset);
        return;
    }
    // A NAM block has no boost type: the boost's own goes with it.
    if let Some(boost_type) = parameters::find(block, parameters::BOOST_TYPE) {
        block.parameters.set(boost_type, boost_type.default);
    }
    let gain = parameters::find(block, parameters::GAIN).expect("a block's input gain");
    let gain = block.parameters.value(gain);
    block.model = Some(asset);
    block.processor = Processor::Nam;
    // The gain is read again under the NAM block's own default, which a boost's is not.
    let descriptor = parameters::find(block, parameters::GAIN).expect("a NAM block");
    block.parameters.set(descriptor, gain);
    let normalizable = matches!(
        parameters::normalization(Some(loudness)),
        parameters::Normalization::Available { .. }
    );
    let mode = if normalizable && !block.raw_output_chosen {
        parameters::NORMALIZED
    } else {
        parameters::RAW
    };
    let descriptor = parameters::find(block, parameters::OUTPUT_MODE).expect("a NAM block");
    block.parameters.set(descriptor, mode);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The chain as a line: names in order, `-` before a bypassed one, a node's children in
    /// parentheses.
    fn outline(session: &Session) -> String {
        fn write(nodes: &[Node]) -> String {
            nodes
                .iter()
                .map(|n| {
                    let mark = if n.bypassed { "-" } else { "" };
                    if n.kind == NodeKind::Block {
                        format!("{mark}{}", n.name)
                    } else {
                        format!("{mark}{}({})", n.name, write(&n.children))
                    }
                })
                .collect::<Vec<_>>()
                .join(" ")
        }
        write(session.chain().roots())
    }

    fn asset(file: &str) -> ModelAsset {
        ModelAsset {
            path: format!("C:\\models\\{file}"),
            sha256: "0".repeat(64),
            assumed_sample_rate: None,
            submodel: None,
        }
    }

    #[test]
    fn the_input_mode_changes_in_one_undo_step_that_keeps_the_chain_and_the_selection() {
        let mut session = Session::new(Chain::empty()).with_input_mode(InputMode::Left);
        let amp = session.add("amp").unwrap();
        assert_eq!(session.input_mode(), InputMode::Left);
        assert!(
            !session.set_input_mode(InputMode::Left),
            "the same mode records nothing"
        );
        assert!(session.set_input_mode(InputMode::DualMono));
        assert_eq!(session.input_mode(), InputMode::DualMono);
        assert!(session.undo());
        assert_eq!(session.input_mode(), InputMode::Left);
        assert_eq!(outline(&session), "amp");
        assert_eq!(session.selection(), Some(amp));
        assert!(session.redo());
        assert_eq!(session.input_mode(), InputMode::DualMono);
        // Each step gives back the mode it found.
        assert!(session.undo());
        assert!(session.undo());
        assert_eq!(outline(&session), "");
        assert_eq!(session.input_mode(), InputMode::Left);
    }

    #[test]
    fn a_block_takes_a_model_in_one_undo_step_and_keeps_the_selection() {
        let mut session = Session::new(Chain::empty());
        let amp = session.add("amp").unwrap();
        let cab = session.add("cab").unwrap();
        assert!(session.set_model(amp, asset("plexi.nam"), None));
        assert_eq!(session.selection(), Some(cab));
        assert_eq!(
            session.chain().node(amp).unwrap().model,
            Some(asset("plexi.nam"))
        );
        // The same model again records nothing.
        assert!(!session.set_model(amp, asset("plexi.nam"), None));
        assert!(session.set_model(amp, asset("jcm.nam"), None));
        assert!(session.undo());
        assert_eq!(
            session.chain().node(amp).unwrap().model,
            Some(asset("plexi.nam"))
        );
        assert!(session.undo());
        assert_eq!(session.chain().node(amp).unwrap().model, None);
        assert_eq!(session.selection(), Some(cab));
        assert!(!session.set_model(NodeId::new(), asset("plexi.nam"), None));
    }

    fn output_mode(session: &Session, id: NodeId) -> f64 {
        let node = session.chain().node(id).unwrap();
        node.parameters
            .value(parameters::find(node, parameters::OUTPUT_MODE).unwrap())
    }

    #[test]
    fn a_model_that_gives_its_loudness_plays_normalized_unless_raw_was_chosen_by_hand() {
        let mut session = Session::new(Chain::empty());
        let amp = session.add("amp").unwrap();
        // A model without a declared loudness plays raw.
        assert!(session.set_model(amp, asset("unknown.nam"), None));
        assert_eq!(output_mode(&session, amp), parameters::RAW);
        // One that declares it plays normalized, in the same undo step as the model.
        assert!(session.set_model(amp, asset("plexi.nam"), Some(-20.0)));
        assert_eq!(output_mode(&session, amp), parameters::NORMALIZED);
        assert!(session.undo());
        assert_eq!(output_mode(&session, amp), parameters::RAW);
        assert!(session.redo());
        // A loudness the engine cannot correct leaves it raw.
        assert!(session.set_model(amp, asset("loud.nam"), Some(50.0)));
        assert_eq!(output_mode(&session, amp), parameters::RAW);
        // Raw chosen by hand stays raw through every model after it, even a model that has
        // no loudness in between.
        assert!(session.set_model(amp, asset("plexi.nam"), Some(-20.0)));
        let mode = ParameterAddress {
            node: amp,
            id: parameters::OUTPUT_MODE,
        };
        assert_eq!(session.set_parameter(mode, parameters::RAW), Ok(true));
        assert!(session.set_model(amp, asset("unknown.nam"), None));
        assert!(session.set_model(amp, asset("jcm.nam"), Some(-15.0)));
        assert_eq!(output_mode(&session, amp), parameters::RAW);
        // Normalized chosen by hand again lets the next model normalize.
        assert_eq!(
            session.set_parameter(mode, parameters::NORMALIZED),
            Ok(true)
        );
        assert!(session.set_model(amp, asset("unknown.nam"), None));
        assert_eq!(output_mode(&session, amp), parameters::RAW);
        assert!(session.set_model(amp, asset("plexi.nam"), Some(-20.0)));
        assert_eq!(output_mode(&session, amp), parameters::NORMALIZED);
    }

    #[test]
    fn another_size_of_the_same_file_is_a_change_the_block_keeps_through_undo_and_duplication() {
        let sized = |size| ModelAsset {
            submodel: Some(size),
            ..asset("container.nam")
        };
        let mut session = Session::new(Chain::empty());
        let amp = session.add("amp").unwrap();
        assert!(session.set_model(amp, sized(1), None));
        assert!(session.set_model(amp, sized(0), None));
        assert!(session.undo());
        assert_eq!(session.chain().node(amp).unwrap().model, Some(sized(1)));
        assert!(session.redo());
        assert_eq!(session.chain().node(amp).unwrap().model, Some(sized(0)));
        session.select(Some(amp));
        assert!(session.duplicate());
        assert_eq!(session.selected().unwrap().model, Some(sized(0)));
    }

    #[test]
    fn duplicating_a_block_keeps_its_model_and_changes_only_the_identifier() {
        let mut session = Session::new(Chain::empty());
        let amp = session.add("amp").unwrap();
        session.set_model(amp, asset("plexi.nam"), None);
        session.select(Some(amp));
        assert!(session.duplicate());
        let copy = session.selected().unwrap();
        assert_ne!(copy.id, amp);
        assert_eq!(copy.model, Some(asset("plexi.nam")));
    }

    #[test]
    fn only_a_selected_block_may_take_a_model() {
        let lane = Node::lane("A", vec![]);
        let section = Node::section("par", vec![lane.clone()]);
        let mut session = Session::new(Chain::new(vec![section.clone()]).unwrap());
        assert!(!session.set_model(section.id, asset("plexi.nam"), None));
        assert!(!session.set_model(lane.id, asset("plexi.nam"), None));
    }

    fn response(file: &str) -> ImpulseResponseAsset {
        ImpulseResponseAsset {
            path: format!("C:\\cabs\\{file}"),
            sha256: "1".repeat(64),
            sample_rate: 48_000,
            channels: 1,
            frames: 4800,
            cabinet: true,
        }
    }

    fn response_of(session: &Session, id: NodeId) -> Option<ImpulseResponseAsset> {
        session.chain().node(id).unwrap().impulse_response.clone()
    }

    #[test]
    fn a_convolution_block_comes_with_its_response_in_one_undo_step() {
        let mut session = Session::new(Chain::new(vec![Node::block("amp")]).unwrap());
        let amp = session.chain().roots()[0].id;
        session.select(Some(amp));
        let room = session
            .add_convolution("Small Room", response("Small Room.wav"))
            .unwrap();
        let added = session.chain().node(room).unwrap();
        assert_eq!(added.processor, Processor::Convolution);
        assert_eq!(added.name, "Small Room");
        assert_eq!(
            response_of(&session, room),
            Some(response("Small Room.wav"))
        );
        assert_eq!(session.chain().roots()[1].id, room, "after the selection");
        assert_eq!(session.selection(), Some(room));
        assert!(session.undo());
        assert_eq!(session.chain().roots().len(), 1, "one step takes it away");
        assert_eq!(session.selection(), Some(amp));
        assert!(session.redo());
        assert_eq!(
            response_of(&session, room),
            Some(response("Small Room.wav"))
        );
        // A new file replaces the response and keeps the name the block took from the first.
        assert!(session.set_impulse_response(room, Some(response("Plate.wav"))));
        assert_eq!(session.chain().node(room).unwrap().name, "Small Room");
        assert!(!session.set_impulse_response(room, None));
        assert!(session.undo());
        assert_eq!(
            response_of(&session, room),
            Some(response("Small Room.wav"))
        );
    }

    /// The response `samples` make at 48 kHz, cabinet or room as the core decides it.
    fn decided(file: &str, samples: &[i16]) -> ImpulseResponseAsset {
        let format =
            crate::impulse::wav_format(&crate::impulse::mono_wav(48_000, samples)).unwrap();
        ImpulseResponseAsset {
            sample_rate: format.sample_rate,
            frames: format.frames,
            cabinet: format.cabinet,
            ..response(file)
        }
    }

    fn room_response(file: &str) -> ImpulseResponseAsset {
        ImpulseResponseAsset {
            cabinet: false,
            ..response(file)
        }
    }

    fn mix_of(session: &Session, id: NodeId) -> f64 {
        let node = session.chain().node(id).unwrap();
        let mix = parameters::find(node, parameters::CONVOLUTION_MIX).unwrap();
        node.parameters.value(mix)
    }

    #[test]
    fn a_new_convolution_mixes_a_cabinet_in_full_and_a_room_at_a_quarter() {
        let mut padded = vec![0i16; 35_088];
        padded[0] = 20_000;
        let spread = |frames: usize| -> Vec<i16> {
            (0..frames)
                .map(|i| if i % 2 == 0 { 3000 } else { -3000 })
                .collect()
        };
        let cases = [
            (decided("cab.wav", &[20_000, 5000]), 100.0),
            (decided("padded cab.wav", &padded), 100.0),
            (decided("short room.wav", &spread(19_200)), 25.0),
            (decided("hall.wav", &spread(96_000)), 25.0),
        ];
        for (asset, expected) in cases {
            let label = asset.path.clone();
            let mut session = Session::new(Chain::new(vec![Node::block("amp")]).unwrap());
            let amp = session.chain().roots()[0].id;
            session.select(Some(amp));
            let added = session.add_convolution("ir", asset.clone()).unwrap();
            assert_eq!(mix_of(&session, added), expected, "in series, {label}");
            assert!(session.undo());
            assert_eq!(
                session.chain().roots().len(),
                1,
                "one step takes it away, {label}"
            );
            assert_eq!(session.selection(), Some(amp));
            let lane = session
                .add_parallel_convolution("ir", asset, "Parallel", "Lane")
                .unwrap();
            assert_eq!(mix_of(&session, lane), expected, "in a lane, {label}");
            assert!(session.undo());
            assert_eq!(session.chain().roots()[0].kind, NodeKind::Block);
        }
    }

    #[test]
    fn replacing_a_convolutions_response_keeps_its_mix() {
        let mut session = Session::new(Chain::empty());
        let room = session
            .add_convolution("room", room_response("room.wav"))
            .unwrap();
        assert!(session.set_impulse_response(room, Some(response("cab.wav"))));
        assert_eq!(mix_of(&session, room), 25.0, "a cabinet after a room");
        let cab = session.add_convolution("cab", response("cab.wav")).unwrap();
        assert!(session.set_impulse_response(cab, Some(room_response("room.wav"))));
        assert_eq!(mix_of(&session, cab), 100.0, "a room after a cabinet");
        let mix = ParameterAddress {
            node: cab,
            id: parameters::CONVOLUTION_MIX,
        };
        assert_eq!(session.set_parameter(mix, 60.0), Ok(true));
        assert!(session.set_impulse_response(cab, Some(room_response("hall.wav"))));
        assert_eq!(mix_of(&session, cab), 60.0, "a mix the user set");
    }

    #[test]
    fn a_convolution_block_goes_in_a_new_lane_in_one_undo_step() {
        let mut session = Session::new(Chain::new(vec![Node::block("amp")]).unwrap());
        session.select(Some(session.chain().roots()[0].id));
        let room = session
            .add_parallel_convolution("room", response("room.wav"), "Parallel", "Lane")
            .unwrap();
        let section = &session.chain().roots()[0];
        assert_eq!(section.kind, NodeKind::Section);
        assert_eq!(section.children[1].children[0].id, room);
        assert_eq!(response_of(&session, room), Some(response("room.wav")));
        assert!(session.undo());
        assert_eq!(session.chain().roots()[0].kind, NodeKind::Block);
    }

    #[test]
    fn a_block_takes_an_impulse_response_and_loses_it_each_in_one_undo_step() {
        let mut session = Session::new(Chain::empty());
        let amp = session.add("amp").unwrap();
        let cab = session.add("cab").unwrap();
        session.select(Some(amp));
        // Removing what the block does not have does nothing.
        assert!(!session.set_impulse_response(amp, None));
        assert!(session.set_impulse_response(amp, Some(response("v30.wav"))));
        assert_eq!(session.selection(), Some(amp));
        assert_eq!(response_of(&session, amp), Some(response("v30.wav")));
        assert_eq!(response_of(&session, cab), None);
        // The same file again records nothing; another replaces it.
        assert!(!session.set_impulse_response(amp, Some(response("v30.wav"))));
        assert!(session.set_impulse_response(amp, Some(response("g12.wav"))));
        assert!(session.set_impulse_response(amp, None));
        assert_eq!(response_of(&session, amp), None);
        assert!(session.undo());
        assert_eq!(response_of(&session, amp), Some(response("g12.wav")));
        assert!(session.undo());
        assert_eq!(response_of(&session, amp), Some(response("v30.wav")));
        assert!(session.undo());
        assert_eq!(response_of(&session, amp), None);
        assert!(session.redo());
        assert_eq!(response_of(&session, amp), Some(response("v30.wav")));
        assert_eq!(session.selection(), Some(amp));
    }

    #[test]
    fn an_impulse_response_stays_with_its_block_when_it_is_duplicated_or_pasted() {
        let mut session = Session::new(Chain::empty());
        let amp = session.add("amp").unwrap();
        session.set_impulse_response(amp, Some(response("v30.wav")));
        assert!(session.duplicate());
        assert_eq!(
            session.selected().unwrap().impulse_response,
            Some(response("v30.wav"))
        );
        session.select(Some(amp));
        assert!(session.copy());
        assert!(session.paste());
        assert_eq!(
            session.selected().unwrap().impulse_response,
            Some(response("v30.wav"))
        );
    }

    #[test]
    fn an_effect_block_is_added_where_a_block_goes_with_its_kind_in_one_undo_step() {
        let mut session = Session::new(Chain::empty());
        let amp = session.add("amp").unwrap();
        let echo = session.add_block(Processor::Delay, "Delay").unwrap();
        assert_eq!(outline(&session), "amp Delay");
        assert_eq!(session.selection(), Some(echo));
        let node = session.selected().unwrap();
        assert_eq!(node.processor, Processor::Delay);
        let ids: Vec<&str> = parameters::for_node(node).iter().map(|d| d.id).collect();
        assert_eq!(
            ids,
            [
                "delay.preset",
                "delay.mode",
                "delay.sync",
                "delay.time.ms",
                "delay.division",
                "delay.tempo.bpm",
                "delay.feedback.percent",
                "delay.mix.percent",
                "delay.width.percent",
                "delay.right.first",
                "delay.spread.ms",
                "delay.right.ahead",
                "delay.lowcut.hz",
                "delay.highcut.hz",
                "delay.low.hz",
                "delay.low.db",
                "delay.mid.hz",
                "delay.mid.db",
                "delay.mid.q",
                "delay.high.hz",
                "delay.high.db",
                "delay.model.input.db",
                "delay.model.output.db"
            ]
        );
        assert_eq!(session.chain().node(amp).unwrap().processor, Processor::Nam);
        // A taken name is numbered, as for any block.
        session.add_block(Processor::Delay, "delay").unwrap();
        assert_eq!(outline(&session), "amp Delay delay (2)");
        assert!(session.undo());
        assert!(session.undo());
        assert_eq!(outline(&session), "amp");
        assert_eq!(
            session.add_block(Processor::Gain, "  "),
            Err(NameError::Empty)
        );
    }

    #[test]
    fn only_a_nam_gain_or_delay_block_takes_a_model_and_a_gain_block_becomes_nam() {
        let mut session = Session::new(Chain::empty());
        let gain = session.add_block(Processor::Gain, "Gain").unwrap();
        let input_gain = ParameterAddress {
            node: gain,
            id: parameters::GAIN,
        };
        let input_gain_of = |session: &Session| {
            let node = session.chain().node(gain).unwrap();
            node.parameters
                .value(parameters::find(node, parameters::GAIN).unwrap())
        };
        assert_eq!(session.set_parameter(input_gain, -6.0), Ok(true));
        let boost_type = ParameterAddress {
            node: gain,
            id: parameters::BOOST_TYPE,
        };
        assert_eq!(session.set_parameter(boost_type, parameters::MID), Ok(true));
        assert!(session.set_model(gain, asset("plexi.nam"), None));
        assert_eq!(session.selected().unwrap().processor, Processor::Nam);
        assert_eq!(
            input_gain_of(&session),
            -6.0,
            "the NAM block keeps the input gain"
        );
        assert!(session.undo());
        assert_eq!(session.selected().unwrap().processor, Processor::Gain);
        assert_eq!(
            input_gain_of(&session),
            -6.0,
            "so does the gain block it was"
        );
        let node = session.chain().node(gain).unwrap();
        assert_eq!(
            node.parameters
                .value(parameters::find(node, parameters::BOOST_TYPE).unwrap()),
            parameters::MID,
            "and its type"
        );
        // A new boost's gain is its own default, which the NAM block's is not: it is kept too.
        let fresh = session.add_block(Processor::Gain, "Boost").unwrap();
        assert!(session.set_model(fresh, asset("plexi.nam"), None));
        let node = session.chain().node(fresh).unwrap();
        assert_eq!(
            node.parameters
                .value(parameters::find(node, parameters::GAIN).unwrap()),
            6.0,
            "a new boost given a model keeps its default gain"
        );
        for effect in [
            Processor::Reverb,
            Processor::Compressor,
            Processor::NoiseGate,
        ] {
            let id = session.add_block(effect, "fx").unwrap();
            assert!(
                !session.set_model(id, asset("plexi.nam"), None),
                "{effect:?}"
            );
            assert!(!session.set_impulse_response(id, Some(response("v30.wav"))));
        }
        for add in [
            CommandId::AddGain,
            CommandId::AddDelay,
            CommandId::AddReverb,
            CommandId::AddCompressor,
            CommandId::AddNoiseGate,
        ] {
            assert!(session.available(add));
            assert!(Session::new(Chain::empty()).available(add));
        }
    }

    #[test]
    fn a_delay_plays_a_model_in_its_loop_and_stays_a_delay() {
        let mut session = Session::new(Chain::empty());
        let echo = session.add_block(Processor::Delay, "Delay").unwrap();
        assert!(!session.remove_loop_model(echo), "none to take off");
        assert!(session.set_model(echo, asset("tape.nam"), None));
        let node = session.chain().node(echo).unwrap();
        assert_eq!(node.processor, Processor::Delay);
        assert_eq!(node.model, Some(asset("tape.nam")));
        assert!(!session.set_impulse_response(echo, Some(response("v30.wav"))));
        assert!(session.remove_loop_model(echo));
        assert_eq!(session.chain().node(echo).unwrap().model, None);
        assert!(session.undo());
        assert_eq!(
            session.chain().node(echo).unwrap().model,
            Some(asset("tape.nam"))
        );
    }

    #[test]
    fn a_delay_preset_sets_every_setting_and_the_loop_model_in_one_undo_step() {
        let mut session = Session::new(Chain::empty());
        let echo = session.add_block(Processor::Delay, "Echo").unwrap();
        let address = |id| ParameterAddress { node: echo, id };
        session
            .set_parameter(address(parameters::DELAY_PRESET), parameters::TAPE_ECHO)
            .unwrap();
        let preset = crate::delay_preset::DelayPreset {
            values: vec![
                (parameters::DELAY_SYNC.into(), 1.0),
                (parameters::DELAY_DIVISION.into(), parameters::EIGHTH),
                (parameters::DELAY_HIGH_CUT.into(), 3000.0),
            ],
            model: Some(asset("tape.nam")),
        };
        let before = session.chain().clone();
        assert!(session.apply_delay_preset(echo, &preset, Some(asset("tape.nam"))));
        let node = session.chain().node(echo).unwrap();
        let value = |id| node.parameters.value(parameters::find(node, id).unwrap());
        assert_eq!(value(parameters::DELAY_SYNC), 1.0);
        assert_eq!(value(parameters::DELAY_HIGH_CUT), 3000.0);
        // What the preset lacks goes back to its default, the built-in preset with it.
        assert_eq!(value(parameters::DELAY_TIME), 400.0);
        assert_eq!(value(parameters::DELAY_PRESET), parameters::DELAY_CUSTOM);
        assert_eq!(node.model, Some(asset("tape.nam")));
        assert_eq!(node.name, "Echo");
        assert!(!session.apply_delay_preset(echo, &preset, Some(asset("tape.nam"))));
        assert!(session.undo());
        assert_eq!(session.chain(), &before);
        let reverb = session.add_block(Processor::Reverb, "Room").unwrap();
        assert!(!session.apply_delay_preset(reverb, &preset, None));
    }

    #[test]
    fn only_a_block_takes_an_impulse_response() {
        let lane = Node::lane("A", vec![]);
        let section = Node::section("par", vec![lane.clone()]);
        let mut session = Session::new(Chain::new(vec![section.clone()]).unwrap());
        assert!(!session.set_impulse_response(section.id, Some(response("v30.wav"))));
        assert!(!session.set_impulse_response(lane.id, Some(response("v30.wav"))));
        assert!(!session.set_impulse_response(NodeId::new(), Some(response("v30.wav"))));
        session.select(None);
    }

    fn selected_name(session: &Session) -> Option<&str> {
        session.selected().map(|n| n.name.as_str())
    }

    fn id_of(session: &Session, name: &str) -> NodeId {
        session
            .chain()
            .nodes()
            .into_iter()
            .find(|n| n.name == name)
            .unwrap_or_else(|| panic!("no {name:?} in {}", outline(session)))
            .id
    }

    fn session_of(names: &[&str]) -> Session {
        Session::new(Chain::new(names.iter().map(|n| Node::block(n)).collect()).unwrap())
    }

    /// amp, then a section "par" with lanes A (drive, fuzz) and B (empty), then cab.
    fn parallel_session() -> Session {
        Session::new(
            Chain::new(vec![
                Node::block("amp"),
                Node::section(
                    "par",
                    vec![
                        Node::lane("A", vec![Node::block("drive"), Node::block("fuzz")]),
                        Node::lane("B", vec![]),
                    ],
                ),
                Node::block("cab"),
            ])
            .unwrap(),
        )
    }

    fn selecting(mut session: Session, name: &str) -> Session {
        let id = id_of(&session, name);
        assert!(session.select(Some(id)));
        session
    }

    #[test]
    fn a_new_session_selects_the_first_block_and_has_nothing_to_undo() {
        let session = session_of(&["amp", "cab"]);
        assert_eq!(selected_name(&session), Some("amp"));
        assert!(!session.available(CommandId::Undo));
        assert!(!session.available(CommandId::Redo));
        let empty = Session::new(Chain::empty());
        assert_eq!(empty.selection(), None);
        assert!(empty.available(CommandId::Add));
        for command in [CommandId::Rename, CommandId::Bypass, CommandId::Delete] {
            assert!(!empty.available(command), "{command:?}");
        }
    }

    #[test]
    fn selecting_an_unknown_node_is_refused_and_records_nothing() {
        let mut session = session_of(&["amp", "cab"]);
        assert!(!session.select(Some(NodeId::new())));
        assert_eq!(selected_name(&session), Some("amp"));
        assert!(session.select(Some(id_of(&session, "cab"))));
        assert_eq!(selected_name(&session), Some("cab"));
        assert!(!session.available(CommandId::Undo));
    }

    #[test]
    fn add_puts_a_block_at_the_end_of_an_empty_chain_and_selects_it() {
        let mut session = Session::new(Chain::empty());
        let id = session.add("  amp ").unwrap();
        assert_eq!(outline(&session), "amp");
        assert_eq!(session.selection(), Some(id));
        assert!(!session.chain().node(id).unwrap().bypassed);
    }

    #[test]
    fn add_puts_the_block_right_after_the_selection() {
        let mut session = selecting(session_of(&["amp", "cab"]), "amp");
        session.add("drive").unwrap();
        assert_eq!(outline(&session), "amp drive cab");
        assert_eq!(selected_name(&session), Some("drive"));
    }

    #[test]
    fn add_on_a_lane_puts_the_block_at_the_end_of_that_lane() {
        let mut session = selecting(parallel_session(), "A");
        session.add("boost").unwrap();
        assert_eq!(outline(&session), "amp par(A(drive fuzz boost) B()) cab");
        let mut session = selecting(session, "B");
        session.add("delay").unwrap();
        assert_eq!(
            outline(&session),
            "amp par(A(drive fuzz boost) B(delay)) cab"
        );
    }

    #[test]
    fn add_after_a_block_of_a_lane_stays_in_that_lane() {
        let mut session = selecting(parallel_session(), "drive");
        session.add("boost").unwrap();
        assert_eq!(outline(&session), "amp par(A(drive boost fuzz) B()) cab");
    }

    #[test]
    fn add_with_a_name_taken_by_a_sibling_numbers_it() {
        let mut session = selecting(session_of(&["amp", "cab"]), "cab");
        session.add("AMP").unwrap();
        session.add("amp").unwrap();
        assert_eq!(outline(&session), "amp cab AMP (2) amp (3)");
        // Only siblings count: the same name in a lane is free.
        let mut session = selecting(parallel_session(), "A");
        session.add("amp").unwrap();
        assert_eq!(outline(&session), "amp par(A(drive fuzz amp) B()) cab");
    }

    #[test]
    fn a_numbered_name_stays_within_120_characters() {
        let long = "x".repeat(120);
        let mut session = session_of(&[&long]);
        session.add(&long).unwrap();
        let added = selected_name(&session).unwrap();
        assert_eq!(added, format!("{} (2)", "x".repeat(116)));
    }

    #[test]
    fn add_refuses_an_invalid_name_and_records_nothing() {
        let mut session = session_of(&["amp"]);
        assert_eq!(session.add(" "), Err(NameError::Empty));
        assert_eq!(session.add("a\nb"), Err(NameError::ControlCharacter));
        assert_eq!(session.add(&"x".repeat(121)), Err(NameError::TooLong));
        assert_eq!(outline(&session), "amp");
        assert!(!session.available(CommandId::Undo));
    }

    #[test]
    fn rename_changes_the_name_and_keeps_the_identity_and_the_place() {
        let mut session = selecting(session_of(&["amp", "cab", "reverb"]), "cab");
        let id = session.selection().unwrap();
        assert_eq!(session.rename(" ir "), Ok(true));
        assert_eq!(outline(&session), "amp ir reverb");
        assert_eq!(session.selection(), Some(id));
        assert_eq!(session.chain().node(id).unwrap().name, "ir");
    }

    #[test]
    fn rename_refuses_a_name_a_sibling_has_whatever_the_case() {
        let mut session = selecting(session_of(&["amp", "cab"]), "cab");
        assert_eq!(session.check_rename("AMP"), Err(NameError::Taken));
        assert_eq!(session.rename("Amp"), Err(NameError::Taken));
        assert_eq!(session.rename(&"x".repeat(121)), Err(NameError::TooLong));
        assert_eq!(outline(&session), "amp cab");
        assert!(!session.available(CommandId::Undo));
        // Its own name in another case is not taken; a name used in a lane is free.
        assert_eq!(session.rename("CAB"), Ok(true));
        let mut session = selecting(parallel_session(), "drive");
        assert_eq!(session.rename("amp"), Ok(true));
        assert_eq!(outline(&session), "amp par(A(amp fuzz) B()) cab");
    }

    #[test]
    fn rename_to_the_same_name_records_nothing() {
        let mut session = session_of(&["amp"]);
        assert_eq!(session.rename(" amp "), Ok(false));
        assert!(!session.available(CommandId::Undo));
        let mut empty = Session::new(Chain::empty());
        assert_eq!(empty.rename("amp"), Ok(false));
    }

    #[test]
    fn bypass_toggles_the_state_and_never_the_name() {
        let mut session = selecting(session_of(&["amp", "cab"]), "cab");
        assert!(session.toggle_bypass());
        assert_eq!(outline(&session), "amp -cab");
        assert_eq!(selected_name(&session), Some("cab"));
        assert!(session.toggle_bypass());
        assert_eq!(outline(&session), "amp cab");
        assert!(!Session::new(Chain::empty()).toggle_bypass());
    }

    #[test]
    fn sections_and_lanes_can_be_bypassed_too() {
        let mut session = selecting(parallel_session(), "par");
        assert!(session.toggle_bypass());
        let mut session = selecting(session, "B");
        assert!(session.toggle_bypass());
        assert_eq!(outline(&session), "amp -par(A(drive fuzz) -B()) cab");
    }

    #[test]
    fn delete_moves_the_selection_to_the_next_sibling() {
        let mut session = selecting(session_of(&["amp", "cab", "reverb"]), "cab");
        assert!(session.delete());
        assert_eq!(outline(&session), "amp reverb");
        assert_eq!(selected_name(&session), Some("reverb"));
    }

    #[test]
    fn delete_of_the_last_sibling_moves_the_selection_to_the_previous_one() {
        let mut session = selecting(session_of(&["amp", "cab", "reverb"]), "reverb");
        assert!(session.delete());
        assert_eq!(selected_name(&session), Some("cab"));
        let mut session = selecting(parallel_session(), "fuzz");
        assert!(session.delete());
        assert_eq!(selected_name(&session), Some("drive"));
    }

    /// amp, then a section "par" with lanes A (drive), B (fuzz) and C (chorus), then cab.
    fn three_lanes() -> Session {
        Session::new(
            Chain::new(vec![
                Node::block("amp"),
                Node::section(
                    "par",
                    vec![
                        Node::lane("A", vec![Node::block("drive")]),
                        Node::lane("B", vec![Node::block("fuzz")]),
                        Node::lane("C", vec![Node::block("chorus")]),
                    ],
                ),
                Node::block("cab"),
            ])
            .unwrap(),
        )
    }

    #[test]
    fn deleting_the_only_block_of_a_lane_takes_the_lane_away_and_the_focus_to_the_section() {
        let mut session = selecting(three_lanes(), "fuzz");
        assert!(session.delete());
        assert_eq!(outline(&session), "amp par(A(drive) C(chorus)) cab");
        // Its parent went with it: the nearest one left takes the focus.
        assert_eq!(selected_name(&session), Some("par"));
        assert!(session.undo());
        assert_eq!(outline(&session), "amp par(A(drive) B(fuzz) C(chorus)) cab");
        assert_eq!(selected_name(&session), Some("fuzz"));
    }

    #[test]
    fn emptying_one_of_two_plain_lanes_dissolves_the_section_into_the_chain() {
        let mut session = selecting(parallel_session(), "fuzz");
        session.delete();
        // B was already empty: emptying A leaves a plain section with one empty lane, removed.
        let mut session = selecting(session, "drive");
        assert!(session.delete());
        assert_eq!(outline(&session), "amp cab");
        assert_eq!(selected_name(&session), Some("cab"));
        let mut session = selecting(three_lanes(), "fuzz");
        session.delete();
        let mut session = selecting(session, "chorus");
        assert!(session.delete());
        // The blocks of the lane left take the section's place, numbered against their new
        // siblings.
        assert_eq!(outline(&session), "amp drive cab");
        // No sibling nor parent left: the next node in reading order.
        assert_eq!(selected_name(&session), Some("cab"));
        assert!(session.undo());
        assert_eq!(outline(&session), "amp par(A(drive) C(chorus)) cab");
        assert_eq!(selected_name(&session), Some("chorus"));
    }

    #[test]
    fn a_section_or_lane_left_with_settings_of_its_own_is_kept_with_one_lane() {
        let mut session = selecting(three_lanes(), "A");
        session.toggle_bypass();
        for name in ["fuzz", "chorus"] {
            let mut next = selecting(session, name);
            assert!(next.delete());
            session = next;
        }
        assert_eq!(outline(&session), "amp par(-A(drive)) cab");
        let mut session = three_lanes();
        let address = ParameterAddress {
            node: id_of(&session, "par"),
            id: parameters::COMPENSATE,
        };
        session.set_parameter(address, 0.0).unwrap();
        for name in ["fuzz", "chorus"] {
            let mut next = selecting(session, name);
            assert!(next.delete());
            session = next;
        }
        assert_eq!(outline(&session), "amp par(A(drive)) cab");
    }

    #[test]
    fn lifted_blocks_are_numbered_against_the_chain_they_join() {
        let session = Session::new(
            Chain::new(vec![
                Node::block("drive"),
                Node::section(
                    "par",
                    vec![
                        Node::lane("A", vec![Node::block("drive"), Node::block("amp")]),
                        Node::lane("B", vec![Node::block("fuzz")]),
                    ],
                ),
            ])
            .unwrap(),
        );
        let mut session = selecting(session, "fuzz");
        assert!(session.delete());
        assert_eq!(outline(&session), "drive drive (2) amp");
    }

    #[test]
    fn add_in_parallel_around_a_first_level_block_makes_a_section_of_two_lanes() {
        let mut session = selecting(session_of(&["amp", "cab"]), "amp");
        assert!(session.available(CommandId::AddParallel));
        let drive = session
            .add_parallel(Processor::Nam, "drive", "Parallel", "Lane")
            .unwrap();
        assert_eq!(outline(&session), "Parallel(Lane(amp) Lane (2)(drive)) cab");
        assert_eq!(session.selection(), Some(drive));
        let ids: Vec<NodeId> = session.chain().nodes().iter().map(|n| n.id).collect();
        // One step, undone with its selection and redone with the same identities.
        assert!(session.undo());
        assert_eq!(outline(&session), "amp cab");
        assert_eq!(selected_name(&session), Some("amp"));
        assert!(!session.available(CommandId::Undo));
        assert!(session.redo());
        let again: Vec<NodeId> = session.chain().nodes().iter().map(|n| n.id).collect();
        assert_eq!(again, ids);
        assert_eq!(session.selection(), Some(drive));
    }

    #[test]
    fn add_in_parallel_makes_the_chosen_kind_of_block_in_the_new_lane_in_one_undo_step() {
        let mut session = selecting(session_of(&["amp", "cab"]), "amp");
        let echo = session
            .add_parallel(Processor::Delay, "echo", "Parallel", "Lane")
            .unwrap();
        assert_eq!(outline(&session), "Parallel(Lane(amp) Lane (2)(echo)) cab");
        let added = session.chain().node(echo).unwrap();
        assert_eq!(added.processor, Processor::Delay);
        assert_eq!(session.selection(), Some(echo));
        // Inside the section too.
        let gate = session
            .add_parallel(Processor::NoiseGate, "gate", "Parallel", "Lane")
            .unwrap();
        assert_eq!(
            session.chain().node(gate).unwrap().processor,
            Processor::NoiseGate
        );
        assert!(session.undo());
        assert_eq!(session.selection(), Some(echo));
        assert!(session.undo());
        assert_eq!(outline(&session), "amp cab");
        assert_eq!(selected_name(&session), Some("amp"));
        assert!(!session.available(CommandId::Undo));
    }

    #[test]
    fn add_in_parallel_inside_a_section_adds_a_lane_and_never_a_second_layer() {
        let mut session = selecting(parallel_session(), "drive");
        session
            .add_parallel(Processor::Nam, "boost", "Parallel", "Lane")
            .unwrap();
        assert_eq!(
            outline(&session),
            "amp par(A(drive fuzz) Lane(boost) B()) cab"
        );
        let mut session = selecting(session, "B");
        session
            .add_parallel(Processor::Nam, "delay", "Parallel", "Lane")
            .unwrap();
        assert_eq!(
            outline(&session),
            "amp par(A(drive fuzz) Lane(boost) B() Lane (2)(delay)) cab"
        );
        let mut session = selecting(session, "par");
        session
            .add_parallel(Processor::Nam, "chorus", "Parallel", "Lane")
            .unwrap();
        assert_eq!(
            outline(&session),
            "amp par(A(drive fuzz) Lane(boost) B() Lane (2)(delay) Lane (3)(chorus)) cab"
        );
        assert_eq!(selected_name(&session), Some("chorus"));
    }

    #[test]
    fn add_in_parallel_needs_a_selection_a_valid_name_and_room_for_a_lane() {
        let mut empty = Session::new(Chain::empty());
        assert!(!empty.available(CommandId::AddParallel));
        assert_eq!(
            empty.add_parallel(Processor::Nam, "amp", "Parallel", "Lane"),
            None
        );
        let mut session = session_of(&["amp", "Parallel"]);
        assert_eq!(
            session.add_parallel(Processor::Nam, " ", "Parallel", "Lane"),
            None
        );
        assert!(!session.available(CommandId::Undo));
        // The section's name is numbered against the blocks it joins.
        session
            .add_parallel(Processor::Nam, "drive", "Parallel", "Lane")
            .unwrap();
        assert_eq!(
            outline(&session),
            "Parallel (2)(Lane(amp) Lane (2)(drive)) Parallel"
        );
        // The engine plays eight lanes at most.
        let mut session = selecting(session, "Parallel (2)");
        for i in 0..6 {
            assert!(
                session
                    .add_parallel(Processor::Nam, &format!("b{i}"), "P", "Lane")
                    .is_some()
            );
            let section = id_of(&session, "Parallel (2)");
            session.select(Some(section));
        }
        assert_eq!(
            session
                .chain()
                .node(id_of(&session, "Parallel (2)"))
                .unwrap()
                .children
                .len(),
            8
        );
        assert!(!session.available(CommandId::AddParallel));
        assert_eq!(
            session.add_parallel(Processor::Nam, "b9", "P", "Lane"),
            None
        );
    }

    #[test]
    fn a_block_moves_to_the_end_of_the_next_or_previous_lane_and_keeps_the_selection() {
        let mut session = selecting(three_lanes(), "fuzz");
        assert!(session.available(CommandId::MoveRight));
        assert!(session.move_right());
        assert_eq!(outline(&session), "amp par(A(drive) C(chorus fuzz)) cab");
        assert_eq!(selected_name(&session), Some("fuzz"));
        // C is the last lane: nothing further right.
        assert!(!session.available(CommandId::MoveRight));
        assert!(!session.move_right());
        assert!(session.move_left());
        assert_eq!(outline(&session), "amp par(A(drive fuzz) C(chorus)) cab");
        assert!(session.undo());
        assert_eq!(outline(&session), "amp par(A(drive) C(chorus fuzz)) cab");
        assert!(session.undo());
        assert_eq!(outline(&session), "amp par(A(drive) B(fuzz) C(chorus)) cab");
        assert_eq!(selected_name(&session), Some("fuzz"));
    }

    #[test]
    fn the_pan_commands_act_on_a_lane_or_on_the_lane_of_a_block_by_tens_of_percent() {
        let pans = [
            CommandId::PanLeft,
            CommandId::PanRight,
            CommandId::CentrePan,
        ];
        let session = parallel_session();
        for name in ["amp", "par", "cab"] {
            let session = selecting(session.clone(), name);
            for id in pans {
                assert!(!session.available(id), "{id:?} on {name}");
                assert_eq!(session.pan_change(id), None, "{id:?} on {name}");
            }
        }
        assert!(Session::new(Chain::empty()).panned_lane().is_none());
        let lane_a = id_of(&session, "A");
        let pan = ParameterAddress {
            node: lane_a,
            id: parameters::PAN,
        };
        for name in ["A", "fuzz"] {
            let session = selecting(session.clone(), name);
            assert_eq!(session.panned_lane().map(|n| n.id), Some(lane_a));
            for id in pans {
                assert!(session.available(id), "{id:?} on {name}");
            }
            assert_eq!(
                session.pan_change(CommandId::PanLeft),
                Some(PanChange {
                    address: pan,
                    from: 0.0,
                    to: -0.1
                })
            );
            assert_eq!(
                session.pan_change(CommandId::PanRight),
                Some(PanChange {
                    address: pan,
                    from: 0.0,
                    to: 0.1
                })
            );
            assert_eq!(
                session.pan_change(CommandId::CentrePan),
                Some(PanChange {
                    address: pan,
                    from: 0.0,
                    to: 0.0
                })
            );
        }
        let mut session = selecting(session, "drive");
        session.set_parameter(pan, -0.95).unwrap();
        assert_eq!(
            session.pan_change(CommandId::PanLeft),
            Some(PanChange {
                address: pan,
                from: -0.95,
                to: -1.0
            })
        );
        session.set_parameter(pan, -1.0).unwrap();
        // At the limit, the value stays where it is.
        assert_eq!(
            session.pan_change(CommandId::PanLeft),
            Some(PanChange {
                address: pan,
                from: -1.0,
                to: -1.0
            })
        );
        assert_eq!(
            session.pan_change(CommandId::CentrePan),
            Some(PanChange {
                address: pan,
                from: -1.0,
                to: 0.0
            })
        );
        assert_eq!(session.pan_change(CommandId::Undo), None);
    }

    #[test]
    fn only_a_block_of_a_lane_moves_between_lanes() {
        let session = three_lanes();
        for name in ["amp", "par", "B"] {
            let session = selecting(session.clone(), name);
            assert!(!session.available(CommandId::MoveLeft), "{name}");
            assert!(!session.available(CommandId::MoveRight), "{name}");
        }
        let session = selecting(session, "drive");
        assert!(!session.available(CommandId::MoveLeft));
    }

    #[test]
    fn a_moved_block_is_numbered_in_its_new_lane_and_an_emptied_lane_dissolves_in_one_step() {
        let mut session = Session::new(
            Chain::new(vec![Node::section(
                "par",
                vec![
                    Node::lane("A", vec![Node::block("drive")]),
                    Node::lane("B", vec![Node::block("drive"), Node::block("fuzz")]),
                ],
            )])
            .unwrap(),
        );
        let first = id_of(&session, "A");
        let drive = session.chain().node(first).unwrap().children[0].id;
        session.select(Some(drive));
        assert!(session.move_right());
        assert_eq!(outline(&session), "drive fuzz drive (2)");
        assert_eq!(session.selection(), Some(drive));
        assert!(session.undo());
        assert_eq!(outline(&session), "par(A(drive) B(drive fuzz))");
        assert_eq!(session.selection(), Some(drive));
        assert!(!session.available(CommandId::Undo));
    }

    #[test]
    fn deleting_the_last_block_leaves_no_selection() {
        let mut session = session_of(&["amp"]);
        assert!(session.delete());
        assert_eq!(outline(&session), "");
        assert_eq!(session.selection(), None);
        assert!(!session.delete());
    }

    #[test]
    fn a_section_is_deleted_whole_but_a_lane_is_not_deleted_on_its_own() {
        let mut session = selecting(parallel_session(), "A");
        assert!(!session.available(CommandId::Delete));
        assert!(!session.delete());
        let mut session = selecting(session, "par");
        assert!(session.delete());
        assert_eq!(outline(&session), "amp cab");
        assert_eq!(selected_name(&session), Some("cab"));
    }

    #[test]
    fn undo_and_redo_restore_the_chain_and_the_selection_of_each_step() {
        let mut session = Session::new(Chain::empty());
        let amp = session.add("amp").unwrap();
        let cab = session.add("cab").unwrap();
        session.select(Some(amp));
        session.toggle_bypass();
        session.select(Some(cab));
        session.rename("ir").unwrap();
        session.delete();
        assert_eq!(outline(&session), "-amp");

        let steps = [
            ("-amp ir", "ir"),
            ("-amp cab", "cab"),
            ("amp cab", "amp"),
            ("amp", "amp"),
        ];
        for (chain, selected) in steps {
            assert!(session.undo());
            assert_eq!(outline(&session), chain);
            assert_eq!(selected_name(&session), Some(selected));
        }
        assert!(session.undo());
        assert_eq!(outline(&session), "");
        assert_eq!(session.selection(), None);
        assert!(!session.undo());

        assert!(session.redo());
        assert_eq!(
            (outline(&session).as_str(), session.selection()),
            ("amp", Some(amp))
        );
        for (chain, selected) in [("amp cab", "cab"), ("-amp cab", "amp"), ("-amp ir", "ir")] {
            assert!(session.redo());
            assert_eq!(outline(&session), chain);
            assert_eq!(selected_name(&session), Some(selected));
        }
        assert!(session.redo());
        assert_eq!(outline(&session), "-amp");
        assert_eq!(selected_name(&session), Some("amp"));
        assert!(!session.redo());
    }

    #[test]
    fn undo_brings_back_the_same_identities() {
        let mut session = session_of(&["amp", "cab"]);
        let before: Vec<NodeId> = session.chain().nodes().iter().map(|n| n.id).collect();
        session.delete();
        session.undo();
        let after: Vec<NodeId> = session.chain().nodes().iter().map(|n| n.id).collect();
        assert_eq!(after, before);
    }

    #[test]
    fn a_new_change_after_an_undo_forgets_what_could_be_redone() {
        let mut session = session_of(&["amp"]);
        session.toggle_bypass();
        session.undo();
        assert!(session.available(CommandId::Redo));
        session.add("cab").unwrap();
        assert!(!session.available(CommandId::Redo));
        assert!(!session.redo());
    }

    #[test]
    fn move_up_and_down_swap_the_selection_with_its_sibling_and_keep_it_selected() {
        let mut session = selecting(session_of(&["amp", "cab", "reverb"]), "cab");
        let id = session.selection().unwrap();
        assert!(session.move_up());
        assert_eq!(outline(&session), "cab amp reverb");
        assert_eq!(session.selection(), Some(id));
        assert!(session.move_down());
        assert!(session.move_down());
        assert_eq!(outline(&session), "amp reverb cab");
        assert_eq!(session.selection(), Some(id));
    }

    #[test]
    fn a_move_stops_at_the_edge_of_its_siblings_and_records_nothing_there() {
        let mut session = session_of(&["amp", "cab"]);
        assert!(!session.available(CommandId::MoveUp));
        assert!(!session.move_up());
        let mut session = selecting(session, "cab");
        assert!(!session.available(CommandId::MoveDown));
        assert!(!session.move_down());
        assert!(!session.available(CommandId::Undo));
        // Inside a lane, the block stays in its lane.
        let mut session = selecting(parallel_session(), "fuzz");
        assert!(!session.move_down());
        assert!(session.move_up());
        assert_eq!(outline(&session), "amp par(A(fuzz drive) B()) cab");
        assert!(!session.move_up());
        assert!(!Session::new(Chain::empty()).move_up());
    }

    #[test]
    fn a_section_moves_whole_but_a_lane_does_not_move() {
        let mut session = selecting(parallel_session(), "par");
        assert!(session.move_up());
        assert_eq!(outline(&session), "par(A(drive fuzz) B()) amp cab");
        let mut session = selecting(session, "A");
        assert!(!session.available(CommandId::MoveDown));
        assert!(!session.move_down());
    }

    #[test]
    fn a_number_belongs_to_the_name_and_does_not_follow_moves() {
        let mut session = session_of(&["amp"]);
        session.add("amp").unwrap();
        assert!(session.move_up());
        assert_eq!(outline(&session), "amp (2) amp");
    }

    fn ids(nodes: &[&Node]) -> Vec<NodeId> {
        nodes.iter().map(|n| n.id).collect()
    }

    #[test]
    fn duplicate_puts_a_numbered_copy_right_after_the_selection_and_selects_it() {
        let mut session = selecting(session_of(&["amp", "cab"]), "amp");
        session.toggle_bypass();
        let original = session.selection();
        assert!(session.duplicate());
        assert_eq!(outline(&session), "-amp -amp (2) cab");
        assert_eq!(selected_name(&session), Some("amp (2)"));
        assert_ne!(session.selection(), original);
        // Duplicating the copy numbers the next one: the name is the copy's own.
        assert!(session.duplicate());
        assert_eq!(outline(&session), "-amp -amp (2) -amp (2) (2) cab");
        assert!(session.undo());
        assert_eq!(selected_name(&session), Some("amp (2)"));
        assert!(session.undo());
        assert_eq!(session.selection(), original);
    }

    #[test]
    fn a_duplicated_or_pasted_long_name_stays_within_120_characters() {
        let long = "x".repeat(120);
        let mut session = session_of(&[&long]);
        assert!(session.duplicate());
        assert_eq!(
            selected_name(&session),
            Some(&*format!("{} (2)", "x".repeat(116)))
        );
        session.copy();
        assert!(session.paste());
        // "x… (2) (2)" would be too long: shortened, it meets "x… (2)" and takes the next number.
        assert_eq!(
            selected_name(&session),
            Some(&*format!("{} (3)", "x".repeat(116)))
        );
    }

    #[test]
    fn a_duplicated_section_gets_new_identities_all_the_way_down() {
        let mut session = selecting(parallel_session(), "par");
        assert!(session.duplicate());
        assert_eq!(
            outline(&session),
            "amp par(A(drive fuzz) B()) par (2)(A(drive fuzz) B()) cab"
        );
        let all = ids(&session.chain().nodes());
        let mut unique = all.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), all.len());
    }

    #[test]
    fn a_lane_is_not_duplicated_nor_copied_nor_cut() {
        let mut session = selecting(parallel_session(), "A");
        for command in [CommandId::Duplicate, CommandId::Copy, CommandId::Cut] {
            assert!(!session.available(command), "{command:?}");
        }
        assert!(!session.duplicate());
        assert!(!session.copy());
        assert!(!session.cut());
        assert!(!session.available(CommandId::Undo));
        assert!(!Session::new(Chain::empty()).duplicate());
    }

    #[test]
    fn nothing_is_pasted_before_something_is_copied() {
        let mut session = session_of(&["amp"]);
        assert!(!session.available(CommandId::Paste));
        assert!(!session.paste());
        assert!(!session.available(CommandId::Undo));
    }

    #[test]
    fn copy_records_no_step_and_each_paste_is_a_numbered_copy_after_the_selection() {
        let mut session = selecting(session_of(&["amp", "cab"]), "amp");
        assert!(session.available(CommandId::Copy));
        assert!(session.copy());
        assert!(!session.available(CommandId::Undo));
        assert!(session.available(CommandId::Paste));
        let mut session = selecting(session, "cab");
        assert!(session.paste());
        assert!(session.paste());
        assert_eq!(outline(&session), "amp cab amp (2) amp (3)");
        assert_eq!(selected_name(&session), Some("amp (3)"));
        let all = ids(&session.chain().nodes());
        assert_eq!(all.len(), 4);
        assert!(all[1..].iter().all(|id| *id != all[0]));
    }

    #[test]
    fn paste_on_a_lane_goes_at_its_end_and_a_free_name_keeps_no_number() {
        let mut session = selecting(parallel_session(), "amp");
        session.copy();
        let mut session = selecting(session, "B");
        assert!(session.paste());
        assert_eq!(outline(&session), "amp par(A(drive fuzz) B(amp)) cab");
        let mut session = selecting(session, "drive");
        assert!(session.paste());
        assert_eq!(outline(&session), "amp par(A(drive amp fuzz) B(amp)) cab");
    }

    #[test]
    fn a_project_opened_in_a_new_session_brings_neither_the_old_history_nor_the_clipboard() {
        let mut session = selecting(session_of(&["amp", "cab"]), "amp");
        session.copy();
        session.delete();
        let opened = session_of(&["drive"]).chain().clone();
        // The window opens a project this way (`project`).
        session = Session::new(opened);
        assert!(!session.available(CommandId::Paste));
        assert!(!session.available(CommandId::Undo));
        assert_eq!(session.selected().map(|n| n.name.as_str()), Some("drive"));
    }

    #[test]
    fn the_clipboard_keeps_the_node_as_it_was_copied() {
        let mut session = selecting(session_of(&["amp", "cab"]), "amp");
        session.copy();
        session.rename("drive").unwrap();
        session.toggle_bypass();
        assert!(session.paste());
        assert_eq!(outline(&session), "-drive amp cab");
    }

    #[test]
    fn cut_deletes_as_delete_does_and_undo_brings_the_node_back_while_the_clipboard_stays() {
        let mut session = selecting(session_of(&["amp", "cab", "reverb"]), "cab");
        let cab = session.selection();
        assert!(session.cut());
        assert_eq!(outline(&session), "amp reverb");
        assert_eq!(selected_name(&session), Some("reverb"));
        assert!(session.undo());
        assert_eq!(outline(&session), "amp cab reverb");
        assert_eq!(session.selection(), cab);
        let mut session = selecting(session, "reverb");
        assert!(session.paste());
        assert_eq!(outline(&session), "amp cab reverb cab (2)");
        assert!(session.undo());
        assert_eq!(selected_name(&session), Some("reverb"));
    }

    #[test]
    fn cut_then_paste_moves_a_block_into_a_lane() {
        let mut session = selecting(parallel_session(), "cab");
        assert!(session.cut());
        let mut session = selecting(session, "B");
        assert!(session.paste());
        assert_eq!(outline(&session), "amp par(A(drive fuzz) B(cab))");
        assert_eq!(selected_name(&session), Some("cab"));
    }

    #[test]
    fn a_section_is_not_pasted_inside_a_lane() {
        // The interface shows one layer of parallel: a section sits at the first level only.
        let mut session = selecting(parallel_session(), "par");
        session.copy();
        for target in ["A", "drive"] {
            let mut session = selecting(session.clone(), target);
            assert!(!session.available(CommandId::Paste), "{target}");
            assert!(!session.paste(), "{target}");
        }
        let mut session = selecting(session, "cab");
        assert!(session.paste());
        assert_eq!(
            outline(&session),
            "amp par(A(drive fuzz) B()) cab par (2)(A(drive fuzz) B())"
        );
    }

    #[test]
    fn paste_into_an_empty_chain_puts_the_node_first() {
        let mut session = session_of(&["amp"]);
        session.cut();
        assert_eq!(session.selection(), None);
        assert!(session.paste());
        assert_eq!(outline(&session), "amp");
        assert_eq!(selected_name(&session), Some("amp"));
    }

    #[test]
    fn each_command_is_one_undo_step() {
        let mut session = session_of(&["amp"]);
        session.add("cab").unwrap();
        session.rename("ir").unwrap();
        session.toggle_bypass();
        session.delete();
        let mut undone = 0;
        while session.undo() {
            undone += 1;
        }
        assert_eq!(undone, 4);
        assert_eq!(outline(&session), "amp");
    }

    fn gain_of(session: &Session, id: NodeId) -> f64 {
        let node = session.chain().node(id).unwrap();
        node.parameters
            .value(parameters::find(node, parameters::OUTPUT_GAIN).unwrap())
    }

    fn output_gain(id: NodeId) -> ParameterAddress {
        ParameterAddress {
            node: id,
            id: parameters::OUTPUT_GAIN,
        }
    }

    #[test]
    fn a_parameter_change_is_one_undo_step_and_keeps_the_selection() {
        let mut session = session_of(&["amp", "cab"]);
        let amp = id_of(&session, "amp");
        assert_eq!(session.set_parameter(output_gain(amp), 6.0), Ok(true));
        assert_eq!(gain_of(&session, amp), 6.0);
        assert_eq!(selected_name(&session), Some("amp"));
        // The same value again records nothing.
        assert_eq!(session.set_parameter(output_gain(amp), 6.0), Ok(false));
        assert!(session.undo());
        assert_eq!(gain_of(&session, amp), 0.0);
        assert!(!session.undo());
        assert!(session.redo());
        assert_eq!(gain_of(&session, amp), 6.0);
    }

    /// The compressor's preset, then its threshold, ratio, attack, release and output gain.
    fn compressor_settings(session: &Session, id: NodeId) -> (f64, [f64; 5]) {
        let node = session.chain().node(id).unwrap();
        let value = |id| node.parameters.value(parameters::find(node, id).unwrap());
        (
            value(parameters::COMPRESSOR_PRESET),
            [
                parameters::COMPRESSOR_THRESHOLD,
                parameters::COMPRESSOR_RATIO,
                parameters::COMPRESSOR_ATTACK,
                parameters::COMPRESSOR_RELEASE,
                parameters::COMPRESSOR_OUTPUT_GAIN,
            ]
            .map(value),
        )
    }

    fn compressor_setting(node: NodeId, id: &'static str) -> ParameterAddress {
        ParameterAddress { node, id }
    }

    #[test]
    fn a_compressor_profile_sets_its_five_values_in_one_undo_step() {
        let mut session = Session::new(Chain::empty());
        let compressor = session
            .add_block(Processor::Compressor, "Compressor")
            .unwrap();
        let preset = compressor_setting(compressor, parameters::COMPRESSOR_PRESET);
        let defaults = (parameters::CUSTOM, [-18.0, 4.0, 10.0, 100.0, 0.0]);
        assert_eq!(compressor_settings(&session, compressor), defaults);
        let profiles = [
            (parameters::LIGHT, [-24.0, 2.0, 20.0, 200.0, 4.0]),
            (parameters::SUSTAIN, [-30.0, 6.0, 5.0, 500.0, 10.0]),
            (parameters::SQUASH, [-40.0, 12.0, 1.0, 300.0, 18.0]),
            (parameters::LIMITER, [-6.0, 20.0, 0.1, 50.0, 0.0]),
        ];
        for (profile, values) in profiles {
            assert_eq!(session.set_parameter(preset, profile), Ok(true));
            assert_eq!(compressor_settings(&session, compressor), (profile, values));
            assert_eq!(session.selection(), Some(compressor));
            assert!(session.undo());
            assert_eq!(compressor_settings(&session, compressor), defaults);
            assert!(session.redo());
            assert_eq!(compressor_settings(&session, compressor), (profile, values));
            assert!(session.undo());
        }
    }

    #[test]
    fn a_compressor_type_change_is_one_undo_step_that_gives_back_the_type_and_its_values() {
        let mut session = Session::new(Chain::empty());
        let compressor = session
            .add_block(Processor::Compressor, "Compressor")
            .unwrap();
        let value = |session: &Session, id| {
            let node = session.chain().node(compressor).unwrap();
            node.parameters.value(parameters::find(node, id).unwrap())
        };
        let shown = |session: &Session| {
            let node = session.chain().node(compressor).unwrap();
            parameters::for_node(node).len()
        };
        let kind = compressor_setting(compressor, parameters::COMPRESSOR_TYPE);
        let sustain = compressor_setting(compressor, parameters::PEDAL_SUSTAIN);
        assert_eq!(
            value(&session, parameters::COMPRESSOR_TYPE),
            parameters::PEDAL
        );
        assert_eq!(session.set_parameter(sustain, 8.0), Ok(true));
        assert_eq!(session.set_parameter(kind, parameters::STUDIO), Ok(true));
        assert_eq!(shown(&session), 8);
        let ratio = compressor_setting(compressor, parameters::COMPRESSOR_RATIO);
        assert_eq!(session.set_parameter(ratio, 3.0), Ok(true));
        // Back to Pedal: its sustain as it was left; back to Studio: its ratio.
        assert_eq!(session.set_parameter(kind, parameters::PEDAL), Ok(true));
        assert_eq!(shown(&session), 5);
        assert_eq!(value(&session, parameters::PEDAL_SUSTAIN), 8.0);
        assert_eq!(session.set_parameter(kind, parameters::STUDIO), Ok(true));
        assert_eq!(value(&session, parameters::COMPRESSOR_RATIO), 3.0);
        // One undo takes back the last type change alone, the selection kept.
        session.select(None);
        assert!(session.undo());
        assert_eq!(
            value(&session, parameters::COMPRESSOR_TYPE),
            parameters::PEDAL
        );
        assert_eq!(value(&session, parameters::PEDAL_SUSTAIN), 8.0);
        assert_eq!(value(&session, parameters::COMPRESSOR_RATIO), 3.0);
        assert_eq!(session.selection(), Some(compressor));
        assert!(session.undo());
        assert_eq!(
            value(&session, parameters::COMPRESSOR_TYPE),
            parameters::STUDIO
        );
    }

    #[test]
    fn a_delay_mode_change_is_one_undo_step_and_the_settings_it_greys_keep_their_values() {
        let mut session = Session::new(Chain::empty());
        let delay = session.add_block(Processor::Delay, "Delay").unwrap();
        let value = |session: &Session, id| {
            let node = session.chain().node(delay).unwrap();
            node.parameters.value(parameters::find(node, id).unwrap())
        };
        let address = |id| ParameterAddress { node: delay, id };
        assert_eq!(
            session.set_parameter(address(parameters::DELAY_MODE), parameters::OFFSET),
            Ok(true)
        );
        assert_eq!(
            session.set_parameter(address(parameters::DELAY_SPREAD), 100.0),
            Ok(true)
        );
        assert_eq!(
            session.set_parameter(address(parameters::DELAY_MODE), parameters::PING_PONG),
            Ok(true)
        );
        session.select(None);
        assert!(session.undo());
        assert_eq!(value(&session, parameters::DELAY_MODE), parameters::OFFSET);
        assert_eq!(value(&session, parameters::DELAY_SPREAD), 100.0);
        assert_eq!(session.selection(), Some(delay));
        assert!(session.redo());
        assert_eq!(
            value(&session, parameters::DELAY_MODE),
            parameters::PING_PONG
        );
        // Greyed in Ping-pong, the spread keeps its value.
        assert_eq!(value(&session, parameters::DELAY_SPREAD), 100.0);
        assert!(session.undo());
        assert!(session.undo());
        assert_eq!(value(&session, parameters::DELAY_SPREAD), 20.0);
        assert!(session.undo());
        assert_eq!(value(&session, parameters::DELAY_MODE), parameters::NORMAL);
    }

    #[test]
    fn touching_one_of_the_five_values_makes_the_compressor_preset_custom() {
        let mut session = Session::new(Chain::empty());
        let compressor = session
            .add_block(Processor::Compressor, "Compressor")
            .unwrap();
        let preset = compressor_setting(compressor, parameters::COMPRESSOR_PRESET);
        let sustain = [-30.0, 6.0, 5.0, 500.0, 10.0];
        session.set_parameter(preset, parameters::SUSTAIN).unwrap();
        // The mix is not one of the five: the preset stays.
        let mix = compressor_setting(compressor, parameters::COMPRESSOR_MIX);
        assert_eq!(session.set_parameter(mix, 50.0), Ok(true));
        assert_eq!(
            compressor_settings(&session, compressor),
            (parameters::SUSTAIN, sustain)
        );
        let five = [
            (parameters::COMPRESSOR_THRESHOLD, -31.0),
            (parameters::COMPRESSOR_RATIO, 6.5),
            (parameters::COMPRESSOR_ATTACK, 4.0),
            (parameters::COMPRESSOR_RELEASE, 450.0),
            (parameters::COMPRESSOR_OUTPUT_GAIN, 9.0),
        ];
        for (slot, (id, value)) in five.into_iter().enumerate() {
            let address = compressor_setting(compressor, id);
            assert_eq!(session.set_parameter(address, value), Ok(true));
            let mut expected = sustain;
            expected[slot] = value;
            assert_eq!(
                compressor_settings(&session, compressor),
                (parameters::CUSTOM, expected)
            );
            // One undo step takes back the value and the preset together.
            assert!(session.undo());
            assert_eq!(
                compressor_settings(&session, compressor),
                (parameters::SUSTAIN, sustain)
            );
        }
        // Choosing Custom keeps the values the profile set.
        assert_eq!(session.set_parameter(preset, parameters::CUSTOM), Ok(true));
        assert_eq!(
            compressor_settings(&session, compressor),
            (parameters::CUSTOM, sustain)
        );
    }

    #[test]
    fn a_value_out_of_limits_or_for_a_setting_the_node_lacks_is_refused() {
        let mut session = session_of(&["amp"]);
        let amp = id_of(&session, "amp");
        assert_eq!(
            session.set_parameter(output_gain(amp), 41.0),
            Err(ParameterError::Invalid)
        );
        let unknown = ParameterAddress {
            node: amp,
            id: "lane.pan",
        };
        assert_eq!(
            session.set_parameter(unknown, 0.0),
            Err(ParameterError::Unknown)
        );
        assert_eq!(
            session.set_parameter(output_gain(NodeId::new()), 1.0),
            Err(ParameterError::Unknown)
        );
        assert!(!session.available(CommandId::Undo));
    }

    #[test]
    fn a_held_key_is_one_gesture_and_one_undo_step() {
        let mut session = session_of(&["amp"]);
        let amp = id_of(&session, "amp");
        assert!(session.begin_gesture(output_gain(amp)));
        for value in [0.1, 0.2, 0.3] {
            session.set_parameter(output_gain(amp), value).unwrap();
        }
        assert_eq!(gain_of(&session, amp), 0.3);
        // Undo is offered before the key is released, and closes the gesture first.
        assert!(session.available(CommandId::Undo));
        session.end_gesture(true);
        assert!(session.undo());
        assert_eq!(gain_of(&session, amp), 0.0);
        assert!(!session.undo());
    }

    #[test]
    fn a_gesture_cancelled_puts_the_value_back_and_records_nothing() {
        let mut session = session_of(&["amp"]);
        let amp = id_of(&session, "amp");
        session.begin_gesture(output_gain(amp));
        session.set_parameter(output_gain(amp), 2.0).unwrap();
        session.end_gesture(false);
        assert_eq!(gain_of(&session, amp), 0.0);
        assert!(!session.available(CommandId::Undo));
    }

    #[test]
    fn another_command_or_another_parameter_ends_the_gesture_first() {
        let mut session = session_of(&["amp"]);
        let amp = id_of(&session, "amp");
        session.begin_gesture(output_gain(amp));
        session.set_parameter(output_gain(amp), 2.0).unwrap();
        let bass = ParameterAddress {
            node: amp,
            id: parameters::TONE_BASS,
        };
        session.set_parameter(bass, 7.0).unwrap();
        session.toggle_bypass();
        let mut undone = 0;
        while session.undo() {
            undone += 1;
        }
        assert_eq!(undone, 3);
        assert_eq!(gain_of(&session, amp), 0.0);
    }

    #[test]
    fn a_duplicated_block_keeps_its_settings() {
        let mut session = session_of(&["amp"]);
        let amp = id_of(&session, "amp");
        session.set_parameter(output_gain(amp), -3.5).unwrap();
        session.duplicate();
        let copy = session.selection().unwrap();
        assert_ne!(copy, amp);
        assert_eq!(gain_of(&session, copy), -3.5);
    }
}
