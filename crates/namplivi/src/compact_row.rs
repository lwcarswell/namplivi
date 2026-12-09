//! The compact row: the selected element's active settings in one focusable control of the main
//! window, which stands where the parameters pane does when the compact settings are on. Its
//! settings are written as an AccessKit tree, each as its kind is read (a slider with its value as
//! text, a check box, a list of choices with its value), the reader's focus on the current
//! setting. The screen reader reads the control itself; Namplivi speaks none of it.
//!
//! A text field cannot take its place: JAWS keeps Left and Right in a field for the caret. Enter
//! on a slider gives the focus to a field below the row, for a value typed; Enter or Escape gives
//! it back to the row.
//!
//! Like the pane, the row follows the tree's selection without taking the focus: the reader hears
//! the tree's focus change only while the row's own window has the system focus.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use accesskit::{Node, NodeId, Role, TreeId, TreeInfo, TreeUpdate};
use namplivi_core::chain::{Chain, Node as Element, NodeId as ElementId};
use namplivi_core::compact_settings::{CompactSettings, Key, Outcome, Presentation, Setting};
use namplivi_core::parameters::Descriptor;
use namplivi_core::session::ParameterAddress;
use wxdragon::prelude::*;

use crate::platform::AccessibilityTree;

/// wxWidgets' `wxWANTS_CHARS`: without it, the panel's parent takes the arrows and Tab first.
const WANTS_CHARS: i64 = 0x0004_0000;
const ROOT: NodeId = NodeId(0);

/// What the row asks of the window.
pub enum Change {
    /// The setting takes `value`; a held key sends one per repeat, a single gesture.
    Set {
        address: ParameterAddress,
        value: f64,
    },
    /// The key was released, or another setting chosen: the gesture ends.
    Released,
    /// A value typed that the setting does not take: the window says why.
    Refused {
        descriptor: &'static Descriptor,
        text: String,
    },
    /// Escape: back to the block.
    Leave,
}

/// The settings as the reader sees them; `full` for the first tree. Without settings, the root
/// alone.
fn tree(row: Option<&CompactSettings>, full: bool) -> TreeUpdate {
    let settings = row.map_or(&[][..], CompactSettings::settings);
    let mut nodes: Vec<(NodeId, Node)> = settings
        .iter()
        .map(|setting| {
            let mut node = match setting.presentation() {
                Presentation::Slider => {
                    let mut node = Node::new(Role::Slider);
                    node.set_value(setting.value_text());
                    node
                }
                Presentation::CheckBox => {
                    let mut node = Node::new(Role::CheckBox);
                    node.set_toggled(setting.checked().into());
                    node
                }
                Presentation::Choice => {
                    let mut node = Node::new(Role::ComboBox);
                    node.set_value(setting.value_text());
                    node
                }
            };
            node.set_label(setting.name.clone());
            (setting_id(setting.descriptor), node)
        })
        .collect();
    let mut root = Node::new(Role::GenericContainer);
    root.set_children(
        settings
            .iter()
            .map(|s| setting_id(s.descriptor))
            .collect::<Vec<_>>(),
    );
    nodes.push((ROOT, root));
    TreeUpdate {
        nodes,
        tree: full.then(|| TreeInfo::new(ROOT)),
        tree_id: TreeId::ROOT,
        focus: row.map_or(ROOT, |row| setting_id(row.current_setting().descriptor)),
    }
}

/// A setting's node keeps its id when the row changes around it, so that the reader's focus stays
/// on it: the FNV-1a hash of the setting's id, never the root's 0.
fn setting_id(descriptor: &Descriptor) -> NodeId {
    let hash = descriptor
        .id
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
    NodeId(hash.max(1))
}

fn key_of(code: i32) -> Option<Key> {
    Some(match code {
        WXK_LEFT | WXK_NUMPAD_LEFT => Key::Left,
        WXK_RIGHT | WXK_NUMPAD_RIGHT => Key::Right,
        WXK_UP | WXK_NUMPAD_UP => Key::Up,
        WXK_DOWN | WXK_NUMPAD_DOWN => Key::Down,
        WXK_PAGEUP | WXK_NUMPAD_PAGEUP => Key::PageUp,
        WXK_PAGEDOWN | WXK_NUMPAD_PAGEDOWN => Key::PageDown,
        WXK_HOME | WXK_NUMPAD_HOME => Key::Home,
        WXK_END | WXK_NUMPAD_END => Key::End,
        _ => return None,
    })
}

type Handler = Rc<dyn Fn(Change) -> Option<Element>>;

pub struct CompactRow {
    /// The row's whole place in the page: the heading, the control and the typing field.
    pub panel: Panel,
    heading: StaticText,
    /// The control the reader reads through AccessKit; hidden while the selection has no setting.
    row: Panel,
    reader: AccessibilityTree,
    state: Rc<RefCell<Option<CompactSettings>>>,
    node: Cell<Option<ElementId>>,
    /// The setting last current on each element: the row comes back to it.
    current: RefCell<HashMap<ElementId, &'static str>>,
    /// The field Enter opens on a slider, under the row; greyed, so out of the Tab order, until
    /// Enter opens it.
    typing_label: StaticText,
    field: TextCtrl,
    /// The field is open: Enter opened it, and neither Enter nor Escape closed it yet.
    typing: Cell<bool>,
    handler: RefCell<Option<Handler>>,
    me: Weak<CompactRow>,
}

impl CompactRow {
    pub fn new(parent: &Panel) -> Rc<CompactRow> {
        let panel = Panel::builder(parent).build();
        // Otherwise the panel is exposed with its internal name, "panel".
        panel.set_label("");
        let heading = StaticText::builder(&panel)
            .with_label(&crate::parameter_pane::heading(None))
            .build();
        let row = Panel::builder(&panel).with_size(Size::new(-1, 40)).build();
        row.set_style_raw(row.get_style_raw() | WANTS_CHARS);
        // The tree names the settings; the panel's own name, "panel", would be said before them.
        row.set_label("");
        // AccessKit takes a window that was never shown: the row shows once it has settings.
        row.hide();
        let state: Rc<RefCell<Option<CompactSettings>>> = Rc::new(RefCell::new(None));
        let reader = {
            let state = state.clone();
            AccessibilityTree::new(row.get_handle(), move || {
                tree(state.borrow().as_ref(), true)
            })
        };
        // Created label first, so that the label names the field.
        let typing_label = StaticText::builder(&panel).build();
        let field = TextCtrl::builder(&panel)
            .with_style(TextCtrlStyle::ProcessEnter | TextCtrlStyle::ProcessTab)
            .build();
        field.set_max_length(64);
        // Read-only as well as greyed while closed: an editable field, even greyed, makes the
        // panel around it a Tab stop of its own, unnamed, when the row is hidden.
        field.enable(false);
        field.set_editable(false);
        let line = BoxSizer::builder(Orientation::Horizontal).build();
        line.add(
            &typing_label,
            0,
            SizerFlag::AlignCenterVertical | SizerFlag::All,
            4,
        );
        line.add(&field, 1, SizerFlag::All, 4);
        let sizer = BoxSizer::builder(Orientation::Vertical).build();
        sizer.add(&heading, 0, SizerFlag::All, 4);
        sizer.add(&row, 0, SizerFlag::Expand, 0);
        sizer.add_sizer(&line, 0, SizerFlag::Expand, 0);
        panel.set_sizer(sizer, true);
        let compact = Rc::new_cyclic(|me| CompactRow {
            panel,
            heading,
            row,
            reader,
            state,
            node: Cell::new(None),
            current: RefCell::new(HashMap::new()),
            typing_label,
            field,
            typing: Cell::new(false),
            handler: RefCell::new(None),
            me: me.clone(),
        });
        compact.bind();
        compact
    }

    /// Where the row's changes go: the window, which gives back the element as the change left
    /// it, or `None` when it is gone.
    pub fn on_event(&self, handler: impl Fn(Change) -> Option<Element> + 'static) {
        *self.handler.borrow_mut() = Some(Rc::new(handler));
    }

    fn emit(&self, change: Change) -> Option<Element> {
        let handler = self.handler.borrow().clone();
        handler.and_then(|handler| handler(change))
    }

    /// Whether the row, or its typing field, has the focus.
    pub fn has_focus(&self) -> bool {
        self.row.has_focus() || self.field.has_focus()
    }

    /// Whether the row's typing field has the focus.
    pub fn typing(&self) -> bool {
        self.field.has_focus()
    }

    /// The current setting, while the row has the focus.
    pub fn focused_address(&self) -> Option<ParameterAddress> {
        if !self.has_focus() {
            return None;
        }
        self.current_address()
    }

    fn current_address(&self) -> Option<ParameterAddress> {
        let node = self.node.get()?;
        let state = self.state.borrow();
        Some(ParameterAddress {
            node,
            id: state.as_ref()?.current_setting().descriptor.id,
        })
    }

    /// The current setting's descriptor, if the selection has settings.
    pub fn current_descriptor(&self) -> Option<&'static Descriptor> {
        let state = self.state.borrow();
        Some(state.as_ref()?.current_setting().descriptor)
    }

    /// Gives the focus to the row, on its current setting: `false` when the selection has none.
    pub fn focus_current(&self) -> bool {
        if self.state.borrow().is_none() {
            return false;
        }
        self.row.set_focus();
        true
    }

    /// Gives the focus to the row on the setting of `address`: `false` when it is not there.
    pub fn focus_setting(&self, address: ParameterAddress) -> bool {
        if self.node.get() != Some(address.node) {
            return false;
        }
        let found = self
            .state
            .borrow_mut()
            .as_mut()
            .is_some_and(|row| row.select(address.id));
        if !found {
            return false;
        }
        self.remember();
        self.reader
            .update(tree(self.state.borrow().as_ref(), false));
        self.row.set_focus();
        true
    }

    fn remember(&self) {
        if let Some(address) = self.current_address() {
            self.current.borrow_mut().insert(address.node, address.id);
        }
    }

    /// Shows the settings of the selection in `chain`, every name and value read again: the
    /// same element keeps its current setting, another comes back to the one last current on it.
    /// The heading says when the selection has no setting, as the pane's does. `false` when the
    /// row had the focus and has no setting left: the caller puts it elsewhere.
    pub fn sync(&self, chain: &Chain, selection: Option<ElementId>) -> bool {
        let had_focus = self.has_focus();
        let node = selection.and_then(|id| chain.node(id));
        let heading = crate::parameter_pane::heading(node);
        if self.heading.get_label() != heading {
            self.heading.set_label(&heading);
        }
        let same = node.is_some_and(|n| Some(n.id) == self.node.get());
        let next = match node {
            Some(node) if same => {
                let mut state = self.state.borrow().clone();
                match state.as_mut() {
                    Some(row) if CompactSettings::of(node).is_some() => {
                        row.refresh(node);
                        state
                    }
                    _ => CompactSettings::of(node),
                }
            }
            Some(node) => CompactSettings::of(node).map(|mut row| {
                if let Some(id) = self.current.borrow().get(&node.id) {
                    row.select(id);
                }
                row
            }),
            None => None,
        };
        if !same {
            self.close_typing(false);
        }
        self.node.set(node.map(|n| n.id));
        let has_settings = next.is_some();
        *self.state.borrow_mut() = next;
        self.remember();
        self.reader
            .update(tree(self.state.borrow().as_ref(), false));
        if self.row.is_shown() != has_settings {
            self.row.show(has_settings);
        }
        self.panel.layout();
        if let Some(parent) = self.panel.get_parent() {
            parent.layout();
        }
        !had_focus || has_settings
    }

    /// Names the field as `setting`'s field in the pane and fills it with its value and unit,
    /// selected so that typing replaces it.
    fn open_typing(&self, setting: &Setting) {
        self.typing.set(true);
        self.typing_label.set_label(&setting.descriptor.label());
        self.field.enable(true);
        self.field.set_editable(true);
        self.field.set_value(&setting.value_text());
        self.panel.layout();
        self.field.set_focus();
        self.field.select_all();
    }

    /// Empties the field; `focus`: gives the focus back to the row, on the current setting. The
    /// field is greyed once the focus leaves the row, or at once when it has neither: greyed under
    /// the reader's focus, NVDA said "non disponible en lecture seule" before the setting the
    /// focus went back to.
    pub fn close_typing(&self, focus: bool) {
        if !self.typing.replace(false) {
            return;
        }
        if focus {
            self.row.set_focus();
        }
        self.typing_label.set_label("");
        self.field.set_value("");
        if !self.row.has_focus() && !self.field.has_focus() {
            self.grey_field();
        }
    }

    /// Greys the closed field, and makes it read-only: an editable field, even greyed, takes the
    /// focus from Tab in principle, which makes the panel around it a Tab stop of its own,
    /// unnamed, while the row is hidden.
    fn grey_field(&self) {
        if self.field.is_enabled() && !self.typing.get() {
            self.field.enable(false);
            self.field.set_editable(false);
            self.panel.layout();
        }
    }

    /// A value the current setting takes, sent as one gesture: the row shows the element as it
    /// comes back.
    fn set(&self, value: f64, released: bool) {
        let Some(address) = self.current_address() else {
            return;
        };
        let element = self.emit(Change::Set { address, value });
        if released {
            let _ = self.emit(Change::Released);
        }
        if let Some(element) = element
            && let Some(row) = self.state.borrow_mut().as_mut()
        {
            row.refresh(&element);
        }
    }

    /// Enter in the field: the value typed is set and the field closes, the focus back on the row;
    /// a value refused is said, and the field keeps the focus with its text selected. Whether it
    /// was set.
    fn commit_typing(&self) -> bool {
        let Some(descriptor) = self.current_descriptor() else {
            return true;
        };
        let text = self.field.get_value();
        let value = match descriptor.parse(&text) {
            Ok(value) => value,
            Err(_) => {
                let _ = self.emit(Change::Refused { descriptor, text });
                self.field.set_focus();
                self.field.select_all();
                return false;
            }
        };
        // A value typed is one gesture: one undo step.
        self.set(value, true);
        self.close_typing(true);
        self.update_reader();
        true
    }

    /// A value typed in the field, and not yet confirmed, is accepted as Enter would: `false`
    /// when it is refused, the field keeping the focus. The field left as it opened accepts
    /// nothing.
    pub fn accept_typing(&self) -> bool {
        if !self.typing.get() || !self.field.has_focus() {
            return true;
        }
        let shown = self
            .state
            .borrow()
            .as_ref()
            .map(|r| r.current_setting().value_text());
        if shown.is_some_and(|shown| shown == self.field.get_value()) {
            return true;
        }
        self.commit_typing()
    }

    fn update_reader(&self) {
        self.reader
            .update(tree(self.state.borrow().as_ref(), false));
    }

    fn bind(&self) {
        let me = self.me.clone();
        self.row.on_key_down(move |event| {
            let WindowEventData::Keyboard(key) = &event else {
                return;
            };
            let Some(row) = me.upgrade() else { return };
            let Some(code) = key.get_key_code() else {
                return;
            };
            let raw = &key.event;
            if raw.control_down() || raw.alt_down() {
                event.skip(true);
                return;
            }
            if code == WXK_ESCAPE {
                event.skip(false);
                let _ = row.emit(Change::Leave);
                return;
            }
            if code == WXK_TAB {
                event.skip(false);
                let _ = row.emit(Change::Released);
                // Greyed first: Tab would stop on the field.
                row.grey_field();
                row.row.navigate(!raw.shift_down());
                return;
            }
            if code == WXK_RETURN || code == WXK_NUMPAD_ENTER {
                event.skip(false);
                let setting = row
                    .state
                    .borrow()
                    .as_ref()
                    .map(|r| r.current_setting().clone());
                if let Some(setting) = setting
                    && setting.presentation() == Presentation::Slider
                {
                    row.open_typing(&setting);
                }
                return;
            }
            let Some(key) = key_of(code) else {
                event.skip(true);
                return;
            };
            event.skip(false);
            let outcome = row.state.borrow_mut().as_mut().map(|r| r.press(key));
            match outcome {
                Some(Outcome::Moved) => {
                    let _ = row.emit(Change::Released);
                    row.remember();
                    row.update_reader();
                }
                // The element as the change left it: a refused value comes back, a profile sets
                // other values, and a setting may start or stop acting.
                Some(Outcome::Changed { value, .. }) => {
                    row.set(value, false);
                    row.update_reader();
                }
                // Measured: at a row's end NVDA says nothing and JAWS says the value alone, with
                // nothing raised; the focus sent to the settings' container and back changes
                // neither.
                Some(Outcome::AtAnEnd | Outcome::Unchanged) | None => {}
            }
        });
        // The focus leaving the row for another control than the field: the closed field is
        // greyed, the reader's focus already elsewhere.
        let me = self.me.clone();
        self.row.on_kill_focus(move |event| {
            event.skip(true);
            if let Some(row) = me.upgrade() {
                row.grey_field();
            }
        });
        // A held key's repeats make one gesture, which its release ends.
        let me = self.me.clone();
        self.row.on_key_up(move |event| {
            if let WindowEventData::Keyboard(key) = &event
                && key.get_key_code().and_then(key_of).is_some()
                && let Some(row) = me.upgrade()
            {
                let _ = row.emit(Change::Released);
            }
            event.skip(true);
        });

        let me = self.me.clone();
        self.field.on_text_enter(move |event| {
            event.skip(false);
            if let Some(row) = me.upgrade() {
                row.commit_typing();
            }
        });
        let me = self.me.clone();
        self.field.on_key_down(move |event| {
            let WindowEventData::Keyboard(key) = &event else {
                return;
            };
            let Some(code) = key.get_key_code() else {
                return;
            };
            let Some(row) = me.upgrade() else { return };
            let raw = &key.event;
            let plain = !raw.control_down() && !raw.alt_down() && !raw.shift_down();
            if let Some((direction, coarse)) = crate::parameter_pane::step_key(code)
                && plain
            {
                event.skip(false);
                let Some(setting) = row
                    .state
                    .borrow()
                    .as_ref()
                    .map(|r| r.current_setting().clone())
                else {
                    return;
                };
                let descriptor = setting.descriptor;
                let text = row.field.get_value();
                // Text typed is accepted first, in an undo step of its own, as in the pane.
                let from = if text == setting.value_text() {
                    setting.value
                } else {
                    let Ok(value) = descriptor.parse(&text) else {
                        let _ = row.emit(Change::Refused { descriptor, text });
                        row.field.set_focus();
                        row.field.select_all();
                        return;
                    };
                    row.set(value, true);
                    row.state
                        .borrow()
                        .as_ref()
                        .map_or(value, |r| r.current_setting().value)
                };
                let next = descriptor.step(from, direction, coarse);
                if next != from {
                    row.set(next, false);
                }
                let shown = row
                    .state
                    .borrow()
                    .as_ref()
                    .map(|r| r.current_setting().value_text());
                if let Some(shown) = shown {
                    row.field.set_value(&shown);
                }
                row.field.select_all();
                row.update_reader();
                return;
            }
            match code {
                WXK_ESCAPE => {
                    event.skip(false);
                    row.close_typing(true);
                }
                // The field is not a stop of its own: Tab stays in it.
                WXK_TAB => event.skip(false),
                _ => event.skip(true),
            }
        });
        // A held key's repeats make one gesture, which its release ends.
        let me = self.me.clone();
        self.field.on_key_up(move |event| {
            if let WindowEventData::Keyboard(key) = &event
                && key
                    .get_key_code()
                    .and_then(crate::parameter_pane::step_key)
                    .is_some()
                && let Some(row) = me.upgrade()
            {
                let _ = row.emit(Change::Released);
            }
            event.skip(true);
        });
    }
}

impl crate::relabel::Relabel for CompactRow {
    /// The settings' names, and the open field's; the heading and the values, which the language
    /// formats, follow at the next [`CompactRow::sync`]. The reader hears the current setting's
    /// name again only if the row has the focus.
    fn relabel(&self) {
        if let Some(row) = self.state.borrow_mut().as_mut() {
            row.relabel();
        }
        if self.typing.get()
            && let Some(descriptor) = self.current_descriptor()
        {
            crate::relabel::relabel_control(&self.typing_label, &descriptor.label());
        }
        self.update_reader();
    }
}
