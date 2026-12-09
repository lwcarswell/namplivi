//! The search palette's dialog (Ctrl+Shift+P): what it says, a search field, the line that counts
//! the results and names the list, the list, then its buttons. What it finds is
//! `namplivi_core::palette`.
//!
//! The list follows every change of the field at once, its first entry selected: Enter never
//! acts on what an earlier search found. Down or Tab from the field moves the focus into the
//! list. An unavailable command can be read there, its button greyed: Enter does not run it.

use std::cell::RefCell;
use std::rc::Rc;

use namplivi_core::palette::{self, Entry, INITIAL};
use namplivi_core::text::t;
use wxdragon::prelude::*;

use crate::window::answer_emergency_mute;

/// The labels with a mnemonic, in reading order.
pub fn labels() -> Vec<String> {
    vec![t("&Search"), t("&Open / run")]
}

/// What finds the entries of a query.
type Search = dyn Fn(&str) -> Vec<Entry>;

struct Controls {
    dialog: Dialog,
    query: TextCtrl,
    count: StaticText,
    list: ListBox,
    accept: Button,
}

struct State {
    /// The query `entries` were found for.
    searched: Option<String>,
    entries: Vec<Entry>,
    chosen: Option<Entry>,
}

impl Controls {
    fn selected<'a>(&self, state: &'a State) -> Option<&'a Entry> {
        let index = self.list.get_selection()? as usize;
        state.entries.get(index)
    }

    /// The list brought up to the field's text, its first entry selected. The focus stays where
    /// it is.
    fn refresh(&self, state: &mut State, search: &Search) {
        let query = self.query.get_value();
        state.entries = search(&query);
        let labels: Vec<&str> = state.entries.iter().map(|e| e.label.as_str()).collect();
        self.list.set_items(&labels);
        if !state.entries.is_empty() {
            self.list.set_selection(0, true);
        }
        self.count
            .set_label(&palette::count_text(&query, state.entries.len()));
        state.searched = Some(query);
        self.update_accept(state);
    }

    fn update_accept(&self, state: &State) {
        self.accept
            .enable(self.selected(state).is_some_and(|e| e.enabled));
    }
}

/// Shows the palette over `parent`; `search` finds the entries of a query. The entry chosen,
/// if any: an unavailable command never is.
pub fn show(parent: &dyn WxWidget, search: impl Fn(&str) -> Vec<Entry> + 'static) -> Option<Entry> {
    let dialog = Dialog::builder(parent, &palette::title())
        .with_size(760, 480)
        .build();
    answer_emergency_mute(&dialog);
    let panel = Panel::builder(&dialog).build();
    panel.set_label("");
    let labels = labels();
    let caption = |text: &str| StaticText::builder(&panel).with_label(text).build();
    let grow = SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right | SizerFlag::Bottom;

    let instructions = caption(&palette::instructions());
    let query_caption = caption(&labels[0]);
    // Enter in the field is the palette's own: the dialog's default handling never closes it
    // with nothing chosen.
    let query = TextCtrl::builder(&panel)
        .with_value(INITIAL)
        .with_style(TextCtrlStyle::ProcessEnter)
        .build();
    let count = caption("");
    let list = ListBox::builder(&panel).build();
    let accept = Button::builder(&panel)
        .with_id(ID_OK)
        .with_label(&labels[1])
        .build();
    let cancel = Button::builder(&panel)
        .with_id(ID_CANCEL)
        .with_label(&t("Cancel"))
        .build();
    accept.set_default();
    dialog.set_escape_id(ID_CANCEL);

    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    sizer.add(&instructions, 0, SizerFlag::All | SizerFlag::Expand, 8);
    sizer.add(&query_caption, 0, SizerFlag::All, 8);
    sizer.add(&query, 0, grow, 8);
    sizer.add(&count, 0, SizerFlag::All | SizerFlag::Expand, 8);
    sizer.add(&list, 1, grow, 8);
    let buttons = BoxSizer::builder(Orientation::Horizontal).build();
    buttons.add(&accept, 0, SizerFlag::All, 4);
    buttons.add(&cancel, 0, SizerFlag::All, 4);
    sizer.add_sizer(&buttons, 0, SizerFlag::AlignRight | SizerFlag::All, 4);
    panel.set_sizer(sizer, true);
    let dialog_sizer = BoxSizer::builder(Orientation::Vertical).build();
    dialog_sizer.add(&panel, 1, SizerFlag::Expand, 0);
    dialog.set_sizer(dialog_sizer, true);

    let controls = Rc::new(Controls {
        dialog,
        query,
        count,
        list,
        accept,
    });
    let state = Rc::new(RefCell::new(State {
        searched: None,
        entries: Vec::new(),
        chosen: None,
    }));
    let search: Rc<Search> = Rc::new(search);
    controls.refresh(&mut state.borrow_mut(), &*search);

    {
        let (controls, state, search) = (controls.clone(), state.clone(), search.clone());
        query.on_text_changed(move |_| controls.refresh(&mut state.borrow_mut(), &*search));
    }
    {
        let (controls, state) = (controls.clone(), state.clone());
        list.on_selection_changed(move |_| controls.update_accept(&state.borrow()));
    }
    let accept_selected = {
        let (controls, state, search) = (controls.clone(), state.clone(), search.clone());
        move || {
            let mut state = state.borrow_mut();
            // A change the list has not followed yet is searched first.
            if state.searched.as_deref() != Some(controls.query.get_value().as_str()) {
                controls.refresh(&mut state, &*search);
            }
            if let Some(entry) = controls.selected(&state).filter(|e| e.enabled).cloned() {
                state.chosen = Some(entry);
                controls.dialog.end_modal(ID_OK);
            }
        }
    };
    let accept_selected = Rc::new(accept_selected);
    {
        let accept = accept_selected.clone();
        query.on_text_enter(move |event| {
            event.skip(false);
            accept();
        });
    }
    {
        let accept = accept_selected.clone();
        controls.list.on_item_double_clicked(move |_| accept());
    }
    {
        let accept = accept_selected.clone();
        // Consumed: the dialog's own OK handler would close it with nothing chosen.
        controls.accept.on_click(move |event| {
            event.event.skip(false);
            accept();
        });
    }
    let handler = |from_query: bool| {
        let (controls, state) = (controls.clone(), state.clone());
        move |event: WindowEventData| {
            let WindowEventData::Keyboard(key) = &event else {
                return;
            };
            let raw = &key.event;
            let Some(code) = raw.get_key_code() else {
                return;
            };
            let plain = !raw.control_down() && !raw.alt_down() && !raw.shift_down();
            // A Down without the extended-key flag reads as the keypad's, as a posted key or
            // the keypad without Num Lock gives it: both are Down here.
            if from_query
                && plain
                && (code == WXK_DOWN || code == WXK_NUMPAD_DOWN)
                && !state.borrow().entries.is_empty()
            {
                event.skip(false);
                controls.list.set_focus();
            }
        }
    };
    // F1: the help of the selected command, or how to search.
    let _help = {
        let (controls, state) = (controls.clone(), state.clone());
        crate::help_keys::register(controls.dialog, move || {
            controls
                .selected(&state.borrow())
                .map_or_else(palette::instructions, |e| e.detail.clone())
        })
    };
    controls.query.on_key_down(handler(true));
    controls.list.on_key_down(handler(false));

    controls.dialog.centre();
    controls.query.set_focus();
    controls.query.select_all();
    controls.dialog.show_modal();
    controls.dialog.destroy();
    state.borrow_mut().chosen.take()
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::mnemonics::assert_unique_in_every_language;

    #[test]
    fn the_palette_letters_are_unique_in_every_language() {
        assert_unique_in_every_language(labels);
    }
}
