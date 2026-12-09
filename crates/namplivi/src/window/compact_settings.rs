//! The compact settings (Ctrl+E): every tab shows the selected element's settings in the compact
//! row, in place of the parameters pane, or the pane again.

use namplivi_core::chain::Node;
use namplivi_core::compact_settings;

use crate::compact_row::Change;

use super::*;

impl MainWindow {
    /// Switches the compact settings, for every tab, keeps the choice and says it. A setting that
    /// has the focus keeps it in the other view; text typed in the pane or in the row's field is
    /// accepted first, and a value refused leaves the view as it is.
    pub(super) fn switch_compact_settings(&self) {
        let page = self.page();
        let accepted =
            (!page.pane.drafting() || self.accept_draft()) && page.compact.accept_typing();
        if !accepted {
            // The menu's check item ticked itself: it shows the view still in force.
            self.check_settings();
            return;
        }
        let setting = page.settings().focused_setting();
        let in_settings = page.settings().setting_has_focus();
        self.session.borrow_mut().end_gesture(true);
        let on = !self.compact.get();
        self.compact.set(on);
        for page in self.pages.borrow().iter() {
            page.show_settings(on);
        }
        if let Some(panel) = self.notebook.get_parent() {
            panel.layout();
        }
        match setting {
            Some(address) => page.settings().focus_setting(address),
            None if in_settings => page.chain.tree.set_focus(),
            None => {}
        }
        // Once the focus is in the other view: the field greyed under it would be read again.
        page.compact.close_typing(false);
        self.check_settings();
        compact_settings::set_enabled(&mut self.settings.borrow_mut(), on);
        if let Err(error) = self.save_settings() {
            self.settings_not_saved(&error);
        }
        self.refresh_menu();
        self.announce(
            Announcement::CompactSettings,
            &compact_settings::answer(on),
            Priority::Ordinary,
        );
    }

    /// A change from the compact row; gives the element as the change left it. Normalized is
    /// refused as in the pane, with its reason.
    pub(super) fn compact_event(&self, change: Change) -> Option<Node> {
        let node = match change {
            Change::Set { address, value } => {
                if !self.normalized_refused(address, value) {
                    if !self.session.borrow().gesture_active() {
                        self.session.borrow_mut().begin_gesture(address);
                    }
                    self.set_parameter(address, value);
                }
                Some(address.node)
            }
            Change::Released => {
                self.session.borrow_mut().end_gesture(true);
                None
            }
            Change::Refused { descriptor, text } => {
                self.modal(|| refuse_typed_value(&self.frame, descriptor, &text));
                None
            }
            Change::Leave => {
                // A gesture still held is taken back.
                let plan = engine::snapshot(&self.session.borrow().heard());
                self.session.borrow_mut().end_gesture(false);
                self.sync_pane();
                self.reload_if_changed(&plan);
                self.page().chain.tree.set_focus();
                None
            }
        };
        self.refresh_menu();
        let node = node?;
        self.session.borrow().chain().node(node).cloned()
    }
}
