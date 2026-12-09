//! The parameters pane: every setting of the selected node, one row each, in the order Tab reads
//! them. A numeric value is a field where the exact value is typed, a boolean a check box, a
//! choice a drop-down list. Never a slider: JAWS reads a slider's travel as a percentage instead
//! of the value.
//!
//! The pane only shows values and reports what the user does with them, as [`PaneEvent`]s; the
//! window changes the session. Browsing the tree brings the rows up to date in place, without
//! taking the focus and without recreating them while the node has the same settings: nothing
//! is announced.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use namplivi_core::chain::{Chain, Node, NodeId};
use namplivi_core::parameters::{self, Descriptor, Kind};
use namplivi_core::session::ParameterAddress;
use namplivi_core::text::{fill, t};
use wxdragon::prelude::*;
use wxdragon::sizers::Sizer;

/// Where the focus goes once a typed value is accepted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Then {
    Stay,
    Next,
    Previous,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PaneEvent {
    /// Up or Down for the fine step, Page Up or Page Down for the coarse one, in a field;
    /// repeated while the key is held.
    Step {
        address: ParameterAddress,
        direction: i32,
        coarse: bool,
    },
    /// The key was released: the gesture ends.
    StepReleased,
    /// Enter, Tab or Shift+Tab in a field: the text typed, to accept before moving on.
    Commit {
        address: ParameterAddress,
        text: String,
        then: Then,
    },
    /// A box ticked or a choice made.
    Choose {
        address: ParameterAddress,
        value: f64,
    },
    /// Escape: back to the block, the text typed given up.
    Leave,
}

enum Control {
    Field { field: TextCtrl },
    Toggle(CheckBox),
    List { list: Choice },
}

struct Row {
    descriptor: &'static Descriptor,
    control: Control,
    /// The text that names a field or a list; a check box names itself.
    label: Option<StaticText>,
}

impl Row {
    fn destroy(self) {
        match self.control {
            Control::Field { field } => field.destroy(),
            Control::Toggle(toggle) => toggle.destroy(),
            Control::List { list } => list.destroy(),
        }
        if let Some(label) = self.label {
            label.destroy();
        }
    }

    /// Greys the row, or brings it back: a greyed control is skipped by Tab and read unavailable,
    /// and keeps its value.
    fn set_active(&self, active: bool) {
        let window = self.window();
        if window.is_enabled() != active {
            window.enable(active);
            if let Some(label) = &self.label {
                label.enable(active);
            }
        }
    }

    fn window(&self) -> &dyn WxWidget {
        match &self.control {
            Control::Field { field } => field,
            Control::Toggle(toggle) => toggle,
            Control::List { list } => list,
        }
    }

    fn is_active(&self) -> bool {
        self.window().is_enabled()
    }

    fn focus(&self) {
        match &self.control {
            Control::Field { field } => {
                field.set_focus();
                field.select_all();
            }
            Control::Toggle(toggle) => toggle.set_focus(),
            Control::List { list } => list.set_focus(),
        }
    }
}

/// What the window does with the pane's events.
type Handler = Rc<dyn Fn(PaneEvent)>;

pub struct ParameterPane {
    pub panel: Panel,
    heading: StaticText,
    /// The rows' own panel, recreated only when the selected node has other settings.
    rows_panel: RefCell<Option<Panel>>,
    rows: RefCell<Vec<Row>>,
    /// The node whose values the rows show.
    node: Cell<Option<NodeId>>,
    /// The row that has the focus.
    focused: Cell<Option<usize>>,
    /// The row last used on each node: Enter on the block goes back to it.
    current: RefCell<HashMap<NodeId, &'static str>>,
    /// Text was typed in the focused field and not yet accepted.
    draft: Cell<bool>,
    /// Values are being shown: the controls' events are not the user's.
    assigning: Cell<bool>,
    events: RefCell<Option<Handler>>,
    me: Weak<ParameterPane>,
}

impl ParameterPane {
    pub fn new(parent: &Panel) -> Rc<ParameterPane> {
        let panel = Panel::builder(parent).build();
        // Otherwise the panel is exposed with its internal name, "panel".
        panel.set_label("");
        let heading = StaticText::builder(&panel)
            .with_label(&heading(None))
            .build();
        let sizer = BoxSizer::builder(Orientation::Vertical).build();
        sizer.add(&heading, 0, SizerFlag::All, 4);
        panel.set_sizer(sizer, true);
        Rc::new_cyclic(|me| ParameterPane {
            panel,
            heading,
            rows_panel: RefCell::new(None),
            rows: RefCell::new(Vec::new()),
            node: Cell::new(None),
            focused: Cell::new(None),
            current: RefCell::new(HashMap::new()),
            draft: Cell::new(false),
            assigning: Cell::new(false),
            events: RefCell::new(None),
            me: me.clone(),
        })
    }

    /// Where the pane's events go: the window.
    pub fn on_event(&self, handler: impl Fn(PaneEvent) + 'static) {
        *self.events.borrow_mut() = Some(Rc::new(handler));
    }

    fn emit(&self, event: PaneEvent) {
        let handler = self.events.borrow().clone();
        if let Some(handler) = handler {
            handler(event);
        }
    }

    /// Whether one of the rows has the focus.
    pub fn has_focus(&self) -> bool {
        self.focused.get().is_some()
    }

    /// Whether text typed in the focused field waits to be accepted.
    pub fn drafting(&self) -> bool {
        self.draft.get() && self.has_focus()
    }

    /// The focused row's setting, if any.
    pub fn focused_address(&self) -> Option<ParameterAddress> {
        let index = self.focused.get()?;
        self.address(index)
    }

    /// The focused field's text, while it waits to be accepted.
    pub fn draft(&self) -> Option<(ParameterAddress, String)> {
        if !self.drafting() {
            return None;
        }
        let index = self.focused.get()?;
        let rows = self.rows.borrow();
        match &rows.get(index)?.control {
            Control::Field { field } => Some((self.address(index)?, field.get_value())),
            _ => None,
        }
    }

    fn address(&self, index: usize) -> Option<ParameterAddress> {
        let node = self.node.get()?;
        let rows = self.rows.borrow();
        Some(ParameterAddress {
            node,
            id: rows.get(index)?.descriptor.id,
        })
    }

    /// Gives the focus to the row last used on the node, or its first, if they are not greyed;
    /// else to the first that is not: `false` when the node has no setting.
    pub fn focus_current(&self) -> bool {
        let Some(node) = self.node.get() else {
            return false;
        };
        let rows = self.rows.borrow();
        let preferred = self.current.borrow().get(&node).copied();
        let index = preferred
            .and_then(|id| rows.iter().position(|r| r.descriptor.id == id))
            .unwrap_or(0);
        let Some(row) = rows
            .get(index)
            .filter(|r| r.is_active())
            .or_else(|| rows.iter().find(|r| r.is_active()))
        else {
            return false;
        };
        row.focus();
        true
    }

    /// Gives the focus to the row of `address`, its text selected.
    pub fn focus_row(&self, address: ParameterAddress) {
        if self.node.get() != Some(address.node) {
            return;
        }
        let rows = self.rows.borrow();
        if let Some(row) = rows.iter().find(|r| r.descriptor.id == address.id) {
            row.focus();
        }
    }

    /// Moves to the next or the previous control from the focused field, as Tab does;
    /// [`Then::Stay`] only selects the field's text.
    pub fn navigate(&self, then: Then) {
        let Some(index) = self.focused.get() else {
            return;
        };
        let rows = self.rows.borrow();
        if let Some(Control::Field { field }) = rows.get(index).map(|r| &r.control) {
            match then {
                Then::Stay => field.select_all(),
                Then::Next => {
                    field.navigate(true);
                }
                Then::Previous => {
                    field.navigate(false);
                }
            }
        }
    }

    /// Gives up the text typed: the next [`ParameterPane::sync`] shows the value again.
    pub fn forget_draft(&self) {
        self.draft.set(false);
    }

    /// Shows the settings of the selection in `chain`. The rows are recreated only when the node
    /// has other settings than the ones shown, and then only from the first that differs: a
    /// compressor that changes its type keeps its Type list, and the focus on it. A setting that does
    /// not act with the node's other values is greyed, not removed. A field whose typed text waits
    /// keeps it while it still shows the same setting of the same node. A focused row now greyed
    /// gives the focus to the next active row, or with none after it to the previous one. `false`
    /// when the focus was on a row that no longer exists: the caller puts it elsewhere.
    pub fn sync(&self, chain: &Chain, selection: Option<NodeId>) -> bool {
        let node = selection.and_then(|id| chain.node(id));
        let descriptors = node.map_or(&[][..], parameters::for_node);
        if self.node.get() != node.map(|n| n.id) {
            self.draft.set(false);
        }
        self.node.set(node.map(|n| n.id));
        let heading = heading(node);
        if self.heading.get_label() != heading {
            self.heading.set_label(&heading);
        }
        let common = {
            let rows = self.rows.borrow();
            rows.iter()
                .zip(descriptors)
                .take_while(|(r, d)| r.descriptor == *d)
                .count()
        };
        let same = common == descriptors.len() && common == self.rows.borrow().len();
        let mut kept = true;
        if !same {
            kept = self.focused.get().is_none_or(|index| index < common);
            if common == 0 {
                self.rebuild(descriptors);
            } else {
                self.replace_after(common, descriptors);
            }
        }
        if let Some(node) = node {
            // A greyed control cannot keep the focus: a neighbour that acts takes it.
            let greyed = self.focused.get().filter(|&index| {
                kept && self
                    .rows
                    .borrow()
                    .get(index)
                    .is_some_and(|row| !parameters::is_active(node, row.descriptor))
            });
            if greyed.is_some() {
                self.focused.set(None);
                self.draft.set(false);
            }
            self.show_values(node);
            if let Some(index) = greyed {
                kept = self.focus_beside(node, index);
            }
        }
        self.panel.layout();
        if let Some(parent) = self.panel.get_parent() {
            parent.layout();
        }
        kept
    }

    /// Gives the focus to the first active row after `index`, else to the last active one before
    /// it: `false` when no row of `node` acts.
    fn focus_beside(&self, node: &Node, index: usize) -> bool {
        let rows = self.rows.borrow();
        let active = |row: &&Row| parameters::is_active(node, row.descriptor);
        let beside = rows
            .iter()
            .skip(index + 1)
            .find(active)
            .or_else(|| rows.iter().take(index).rev().find(active));
        if let Some(row) = beside {
            row.focus();
        }
        beside.is_some()
    }

    fn rebuild(&self, descriptors: &'static [Descriptor]) {
        self.focused.set(None);
        self.draft.set(false);
        self.rows.borrow_mut().clear();
        if let Some(old) = self.rows_panel.borrow_mut().take() {
            old.destroy();
        }
        if descriptors.is_empty() {
            return;
        }
        let rows_panel = Panel::builder(&self.panel).build();
        rows_panel.set_label("");
        let sizer = BoxSizer::builder(Orientation::Vertical).build();
        let rows = self.create_rows(&rows_panel, &sizer, descriptors, 0);
        rows_panel.set_sizer(sizer, true);
        if let Some(pane_sizer) = self.panel.get_sizer() {
            pane_sizer.add(&rows_panel, 0, SizerFlag::Expand, 0);
        }
        *self.rows.borrow_mut() = rows;
        *self.rows_panel.borrow_mut() = Some(rows_panel);
    }

    /// Keeps the first `common` rows, which show the same settings as `descriptors`' first, and
    /// recreates the others after them. A destroyed control leaves its sizer, but not the line
    /// that held it with its label: that line stays, empty and without height, until the rows'
    /// panel is recreated.
    fn replace_after(&self, common: usize, descriptors: &'static [Descriptor]) {
        if self.focused.get().is_some_and(|index| index >= common) {
            self.focused.set(None);
            self.draft.set(false);
        }
        let gone: Vec<Row> = self.rows.borrow_mut().drain(common..).collect();
        for row in gone {
            row.destroy();
        }
        for (row, descriptor) in self.rows.borrow_mut().iter_mut().zip(descriptors) {
            row.descriptor = descriptor;
        }
        let Some(rows_panel) = *self.rows_panel.borrow() else {
            return;
        };
        let Some(sizer) = rows_panel.get_sizer() else {
            return;
        };
        let added = self.create_rows(&rows_panel, &sizer, &descriptors[common..], common);
        self.rows.borrow_mut().extend(added);
        rows_panel.layout();
    }

    /// The rows of `descriptors`, added to `sizer` in `rows_panel`; the first is the pane's row
    /// `first`.
    fn create_rows(
        &self,
        rows_panel: &Panel,
        sizer: &Sizer,
        descriptors: &'static [Descriptor],
        first: usize,
    ) -> Vec<Row> {
        let mut rows = Vec::new();
        // Created in reading order, each label right before its control, which it names.
        for (offset, descriptor) in descriptors.iter().enumerate() {
            let index = first + offset;
            let (control, label) = match descriptor.kind {
                Kind::Boolean => {
                    let toggle = CheckBox::builder(rows_panel)
                        .with_label(&descriptor.label())
                        .build();
                    sizer.add(&toggle, 0, SizerFlag::All, 4);
                    (Control::Toggle(toggle), None)
                }
                Kind::Continuous | Kind::Whole => {
                    let (line, label) = labelled(rows_panel, descriptor);
                    let field = TextCtrl::builder(rows_panel)
                        .with_style(TextCtrlStyle::ProcessEnter | TextCtrlStyle::ProcessTab)
                        .build();
                    field.set_max_length(64);
                    line.add(
                        &label,
                        0,
                        SizerFlag::AlignCenterVertical | SizerFlag::All,
                        4,
                    );
                    line.add(&field, 1, SizerFlag::All, 4);
                    sizer.add_sizer(&line, 0, SizerFlag::Expand, 0);
                    (Control::Field { field }, Some(label))
                }
                Kind::Choice(values) => {
                    let (line, label) = labelled(rows_panel, descriptor);
                    let list = Choice::builder(rows_panel).build();
                    crate::platform::keep_drop_down_from_a_still_pointer(list.get_handle());
                    for value in values {
                        list.append(&descriptor.choice_label(*value));
                    }
                    line.add(
                        &label,
                        0,
                        SizerFlag::AlignCenterVertical | SizerFlag::All,
                        4,
                    );
                    line.add(&list, 1, SizerFlag::All, 4);
                    sizer.add_sizer(&line, 0, SizerFlag::Expand, 0);
                    (Control::List { list }, Some(label))
                }
            };
            let row = Row {
                descriptor,
                control,
                label,
            };
            self.bind(index, &row);
            rows.push(row);
        }
        rows
    }

    fn show_values(&self, node: &Node) {
        self.assigning.set(true);
        let rows = self.rows.borrow();
        for (index, row) in rows.iter().enumerate() {
            row.set_active(parameters::is_active(node, row.descriptor));
            let value = node.parameters.value(row.descriptor);
            match &row.control {
                Control::Field { field } => {
                    let keep = self.draft.get() && self.focused.get() == Some(index);
                    let text = row.descriptor.format(value);
                    if !keep && field.get_value() != text {
                        field.change_value(&text);
                        if self.focused.get() == Some(index) {
                            field.select_all();
                        }
                    }
                }
                Control::Toggle(toggle) => {
                    if toggle.get_value() != (value != 0.0) {
                        toggle.set_value(value != 0.0);
                    }
                }
                Control::List { list } => {
                    if let Kind::Choice(values) = row.descriptor.kind
                        && let Some(at) = values.iter().position(|v| *v == value)
                        && list.get_selection() != Some(at as u32)
                    {
                        list.set_selection(at as u32);
                    }
                }
            }
        }
        self.assigning.set(false);
    }

    fn bind(&self, index: usize, row: &Row) {
        let me = self.me.clone();
        let focus_gained = move |event: WindowEventData| {
            if let Some(pane) = me.upgrade() {
                pane.focused.set(Some(index));
                if let Some(address) = pane.address(index) {
                    pane.current.borrow_mut().insert(address.node, address.id);
                }
            }
            event.skip(true);
        };
        let me = self.me.clone();
        let focus_lost = move |event: WindowEventData| {
            if let Some(pane) = me.upgrade()
                && pane.focused.get() == Some(index)
            {
                pane.focused.set(None);
            }
            event.skip(true);
        };
        let me = self.me.clone();
        // Escape in a box or a list: back to the block.
        let escape = move |event: WindowEventData| {
            if let WindowEventData::Keyboard(key) = &event
                && key.get_key_code() == Some(WXK_ESCAPE)
                && let Some(pane) = me.upgrade()
            {
                event.skip(false);
                pane.emit(PaneEvent::Leave);
            }
        };
        match &row.control {
            Control::Field { field } => {
                field.on_set_focus(focus_gained);
                field.on_kill_focus(focus_lost);
                let me = self.me.clone();
                field.on_key_down(move |event| {
                    let WindowEventData::Keyboard(key) = &event else {
                        return;
                    };
                    let Some(pane) = me.upgrade() else { return };
                    let raw = &key.event;
                    let Some(code) = raw.get_key_code() else {
                        return;
                    };
                    let Some(address) = pane.address(index) else {
                        return;
                    };
                    let plain = !raw.control_down() && !raw.alt_down() && !raw.shift_down();
                    let message = if let Some((direction, coarse)) = step_key(code)
                        && plain
                    {
                        PaneEvent::Step {
                            address,
                            direction,
                            coarse,
                        }
                    } else if code == WXK_TAB && !raw.control_down() && !raw.alt_down() {
                        PaneEvent::Commit {
                            address,
                            text: pane.field_text(index),
                            then: if raw.shift_down() {
                                Then::Previous
                            } else {
                                Then::Next
                            },
                        }
                    } else if code == WXK_ESCAPE {
                        PaneEvent::Leave
                    } else {
                        return;
                    };
                    event.skip(false);
                    pane.emit(message);
                });
                let me = self.me.clone();
                field.on_key_up(move |event| {
                    if let WindowEventData::Keyboard(key) = &event
                        && key.get_key_code().and_then(step_key).is_some()
                        && let Some(pane) = me.upgrade()
                    {
                        pane.emit(PaneEvent::StepReleased);
                    }
                    event.skip(true);
                });
                let me = self.me.clone();
                field.on_text_enter(move |event| {
                    event.skip(false);
                    if let Some(pane) = me.upgrade()
                        && let Some(address) = pane.address(index)
                    {
                        let text = pane.field_text(index);
                        pane.emit(PaneEvent::Commit {
                            address,
                            text,
                            then: Then::Stay,
                        });
                    }
                });
                let me = self.me.clone();
                field.on_text_changed(move |_| {
                    if let Some(pane) = me.upgrade()
                        && !pane.assigning.get()
                    {
                        pane.draft.set(true);
                    }
                });
            }
            Control::Toggle(toggle) => {
                toggle.on_set_focus(focus_gained);
                toggle.on_kill_focus(focus_lost);
                toggle.on_key_down(escape);
                let me = self.me.clone();
                let toggle_handle = *toggle;
                toggle.on_toggled(move |_| {
                    if let Some(pane) = me.upgrade()
                        && !pane.assigning.get()
                        && let Some(address) = pane.address(index)
                    {
                        let value = if toggle_handle.get_value() { 1.0 } else { 0.0 };
                        pane.emit(PaneEvent::Choose { address, value });
                    }
                });
            }
            Control::List { list } => {
                list.on_set_focus(focus_gained);
                list.on_kill_focus(focus_lost);
                list.on_key_down(escape);
                let me = self.me.clone();
                let descriptor = row.descriptor;
                let list_handle = *list;
                list.on_selection_changed(move |_| {
                    if let Some(pane) = me.upgrade()
                        && !pane.assigning.get()
                        && let Some(address) = pane.address(index)
                        && let Kind::Choice(values) = descriptor.kind
                        && let Some(value) = list_handle
                            .get_selection()
                            .and_then(|at| values.get(at as usize))
                    {
                        pane.emit(PaneEvent::Choose {
                            address,
                            value: *value,
                        });
                    }
                });
            }
        }
    }

    fn field_text(&self, index: usize) -> String {
        match self.rows.borrow().get(index).map(|r| &r.control) {
            Some(Control::Field { field }) => field.get_value(),
            _ => String::new(),
        }
    }
}

/// The heading over the settings of `node`, the pane's and the compact row's: whose settings they
/// are, or that the selection has none.
pub(crate) fn heading(node: Option<&Node>) -> String {
    match node {
        Some(node) if !parameters::for_node(node).is_empty() => {
            fill(&t("Parameters for {0}"), &[&node.name])
        }
        _ => t("Parameters: no setting available for the selection"),
    }
}

impl crate::relabel::Relabel for ParameterPane {
    /// The rows' names and their lists' values; the heading and the fields' values, which the
    /// language formats, follow at the next [`ParameterPane::sync`].
    fn relabel(&self) {
        use crate::relabel::{relabel_choice, relabel_control};
        self.assigning.set(true);
        for row in self.rows.borrow().iter() {
            if let Some(label) = &row.label {
                relabel_control(label, &row.descriptor.label());
            }
            match &row.control {
                Control::Toggle(toggle) => relabel_control(toggle, &row.descriptor.label()),
                Control::List { list } => {
                    if let Kind::Choice(values) = row.descriptor.kind {
                        let labels: Vec<String> = values
                            .iter()
                            .map(|value| row.descriptor.choice_label(*value))
                            .collect();
                        relabel_choice(list, &labels);
                    }
                }
                Control::Field { .. } => {}
            }
        }
        self.assigning.set(false);
    }
}

/// An empty line and the descriptor's label, for the caller to add to it: the label is
/// created first so that it names the control created next.
fn labelled(parent: &Panel, descriptor: &Descriptor) -> (BoxSizer, StaticText) {
    let label = StaticText::builder(parent)
        .with_label(&descriptor.label())
        .build();
    label.set_min_size(Size::new(260, -1));
    (BoxSizer::builder(Orientation::Horizontal).build(), label)
}

/// The step a key makes in a field: its direction, 1 up or -1 down, and whether it is the coarse
/// step. A posted key, or the keypad's without Num Lock, reads as the keypad's.
pub(crate) fn step_key(code: i32) -> Option<(i32, bool)> {
    match code {
        WXK_UP | WXK_NUMPAD_UP => Some((1, false)),
        WXK_DOWN | WXK_NUMPAD_DOWN => Some((-1, false)),
        WXK_PAGEUP | WXK_NUMPAD_PAGEUP => Some((1, true)),
        WXK_PAGEDOWN | WXK_NUMPAD_PAGEDOWN => Some((-1, true)),
        _ => None,
    }
}
