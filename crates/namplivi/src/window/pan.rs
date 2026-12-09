//! The pan commands (Ctrl+Shift+Left, Ctrl+Shift+Right, Ctrl+Shift+Home): the pan of the selected
//! lane, or of the lane holding the selected block, set from the chain without moving the focus.

use namplivi_core::session::PanChange;

use super::*;

impl MainWindow {
    /// Moves the pan as the command says, through the setting's own change: one undo step, or,
    /// while its chord is held, the gesture's, which the key's release ends. The result is said
    /// with the lane's name, and at a limit that nothing changed.
    pub(super) fn pan(&self, id: CommandId) {
        let change = self.session.borrow().pan_change(id);
        let Some(PanChange { address, from, to }) = change else {
            return;
        };
        let lane = self
            .session
            .borrow()
            .chain()
            .node(address.node)
            .map(|n| n.name.clone())
            .unwrap_or_default();
        let changed = to != from;
        if changed {
            // From the menu, the chord is not held: the change is a step of its own.
            let held = self
                .registry
                .get(id)
                .chord
                .is_some_and(platform::chord_held);
            {
                let mut session = self.session.borrow_mut();
                if !held {
                    session.end_gesture(true);
                } else if session.gesture() != Some(address) {
                    session.begin_gesture(address);
                }
            }
            self.set_parameter(address, to);
            self.refresh_menu();
        }
        let text = parameters::pan_result_text(&lane, to, changed);
        self.take_written();
        app_log::event(&text);
        self.policy.borrow_mut().answer_in_place(
            Announcement::LanePanned,
            &text,
            self.now(),
            app_log::local_now(),
        );
        self.write_traces();
    }
}
