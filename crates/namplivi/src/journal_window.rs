//! The Journal's window (Ctrl+J): the list of the last events, modeless, so that the main window
//! stays usable while it is open. One at most: the main window keeps it and brings it forward.
//!
//! The window only shows and asks: what Escape and Enter do belongs to the main window
//! (`window::MainWindow::journal_action`), through [`Action`]. F1 says its help.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use namplivi_core::announcements::JournalEntry;
use namplivi_core::chord::Chord;
use namplivi_core::journal::{Change, JournalView, entry_text};
use namplivi_core::text::t;
use wxdragon::prelude::*;

/// What the user asked the Journal's window for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Escape, Alt+F4 or the title bar's button.
    Close,
    /// Enter on an event: its full text.
    ShowEntry,
}

pub fn title() -> String {
    t("Journal")
}

/// The list's label, which names it.
pub fn list_label() -> String {
    t("Event &journal")
}

pub struct JournalWindow {
    pub dialog: Dialog,
    caption: StaticText,
    list: ListBox,
    view: RefCell<JournalView>,
    _help: crate::help_keys::Registered,
}

/// What F1 says in the Journal.
fn help() -> String {
    t(
        "Arrows, Home and End: browse the events. Enter opens the full text, to select and copy; Escape closes it and comes back to the journal. Escape in the journal closes its window and comes back where you were. The last 500 events are kept while Namplivi runs; nothing of them is kept after closing.",
    )
}

impl JournalWindow {
    /// Builds the window over `parent`, hidden until [`JournalWindow::show`]; `act` answers the
    /// user. `own` is the chord of the command that opens the Journal: pressed in it, it changes
    /// nothing, the focus being there already.
    pub fn open(
        parent: &dyn WxWidget,
        own: Option<Chord>,
        act: impl Fn(Action) + 'static,
    ) -> Rc<Self> {
        let dialog = Dialog::builder(parent, &title())
            .with_size(820, 560)
            .build();
        let panel = Panel::builder(&dialog).build();
        panel.set_label("");
        let caption = StaticText::builder(&panel)
            .with_label(&list_label())
            .build();
        let list = ListBox::builder(&panel).build();
        let sizer = BoxSizer::builder(Orientation::Vertical).build();
        sizer.add(&caption, 0, SizerFlag::All, 8);
        sizer.add(
            &list,
            1,
            SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right | SizerFlag::Bottom,
            8,
        );
        panel.set_sizer(sizer, true);
        let dialog_sizer = BoxSizer::builder(Orientation::Vertical).build();
        dialog_sizer.add(&panel, 1, SizerFlag::Expand, 0);
        dialog.set_sizer(dialog_sizer, true);

        let act: Rc<dyn Fn(Action)> = Rc::new(act);
        let a = act.clone();
        // Alt+F4 and the title bar's button: the same as Escape, never a bare hide.
        dialog.on_close(move |_| a(Action::Close));
        crate::window::answer_emergency_mute(&dialog);
        let a = act.clone();
        // On the list, not by a char hook: wxWidgets makes that hook from the physical keyboard
        // only, and a char hook bound on the list makes posted keys miss their accelerators.
        list.on_key_down(move |event| {
            if let WindowEventData::Keyboard(key) = &event {
                let raw = &key.event;
                let plain = !raw.control_down() && !raw.alt_down() && !raw.shift_down();
                let chord = raw.get_key_code().and_then(|code| {
                    crate::window::chord_of(
                        code,
                        raw.control_down(),
                        raw.alt_down(),
                        raw.shift_down(),
                    )
                });
                if chord.is_some() && chord == own {
                    event.skip(false);
                    return;
                }
                if let Some(chord) = chord
                    && crate::window::answer_audio_chord(chord)
                {
                    event.skip(false);
                    return;
                }
                match raw.get_key_code() {
                    Some(WXK_ESCAPE) if plain => {
                        event.skip(false);
                        a(Action::Close);
                        return;
                    }
                    _ => {}
                }
            }
            event.skip(true);
        });
        // The panel's keyboard navigation takes Enter's key-down, so the list answers its
        // release. A release whose press happened elsewhere (a menu item or a dialog's button
        // chosen with Enter, the focus then landing here) is not the user's Enter on an event.
        let enter_pressed_elsewhere = Rc::new(Cell::new(false));
        let pressed = enter_pressed_elsewhere.clone();
        list.on_set_focus(move |event| {
            pressed.set(get_key_state(WXK_RETURN));
            event.skip(true);
        });
        let a = act.clone();
        list.on_key_up(move |event| {
            if let WindowEventData::Keyboard(key) = &event
                && key.get_key_code() == Some(WXK_RETURN)
                && !enter_pressed_elsewhere.replace(false)
            {
                a(Action::ShowEntry);
                return;
            }
            event.skip(true);
        });

        let window = Rc::new(JournalWindow {
            dialog,
            caption,
            list,
            view: RefCell::new(JournalView::default()),
            _help: crate::help_keys::register(dialog, help),
        });
        window.dialog.centre();
        window
    }

    /// Shows the window, modeless, the focus on the newest event of `journal`.
    pub fn show<'a>(&self, journal: impl IntoIterator<Item = &'a JournalEntry>) {
        self.sync(journal);
        if let Some(newest) = self.view.borrow().len().checked_sub(1) {
            let newest = u32::try_from(newest).expect("500 entries at most");
            self.list.set_selection(newest, true);
        }
        self.dialog.show(true);
        self.list.set_focus();
    }

    /// Brings the window forward, the focus on its list, the selection where it was.
    pub fn bring_forward(&self) {
        self.dialog.raise();
        self.list.set_focus();
    }

    /// Brings the list in step with `journal`, its selection kept (`JournalView`).
    pub fn sync<'a>(&self, journal: impl IntoIterator<Item = &'a JournalEntry>) {
        let selected = self
            .list
            .get_selection()
            .and_then(|i| usize::try_from(i).ok());
        let changes = self
            .view
            .borrow_mut()
            .synchronize(journal, selected, entry_text);
        for change in changes {
            match change {
                Change::RemoveFirst => self.list.delete(0),
                Change::Append(text) => self.list.append(&text),
                Change::Select(index) => {
                    let index = u32::try_from(index).expect("500 entries at most");
                    if self.list.get_selection() != Some(index) {
                        self.list.set_selection(index, true);
                    }
                }
            }
        }
    }

    /// The sequence of the selected event, if any.
    pub fn selected(&self) -> Option<u64> {
        let index = self.list.get_selection()?;
        self.view.borrow().sequence_at(index as usize)
    }

    pub fn focus_list(&self) {
        self.list.set_focus();
    }

    pub fn close(&self) {
        self.dialog.show(false);
        self.dialog.destroy();
    }
}

/// The events already listed keep the language they were written in.
impl crate::relabel::Relabel for JournalWindow {
    fn relabel(&self) {
        crate::relabel::relabel_control(&self.dialog, &title());
        crate::relabel::relabel_control(&self.caption, &list_label());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::mnemonics::assert_unique_in_every_language;

    #[test]
    fn the_journal_letters_are_unique_in_every_language() {
        assert_unique_in_every_language(|| vec![list_label()]);
    }
}
