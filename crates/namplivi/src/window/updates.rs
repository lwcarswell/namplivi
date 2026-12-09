//! Namplivi's own updates in the window (`namplivi_core::updates`): the silent question of the
//! start, the command of the Help menu, the offer of a version the start found, and the departure
//! for the installation. ship-shape's dialogs open over the window; Namplivi says nothing of the
//! flow, whose dialogs speak for themselves. Unsaved changes are not asked about as Namplivi
//! leaves: they go into the rescue, which the next start opens again (`updates::rescue`).

use std::path::Path;

use namplivi_core::audio::State;
use namplivi_core::project::Document;
use namplivi_core::updates::rescue::{self, Rescue};
use namplivi_core::updates::{Step, UpdateState};

/// What the start found of the rescue the last departure for an installation left.
pub(super) enum RescueFound {
    None,
    Restored,
    /// Refused as a damaged project is: what the user is shown.
    Refused(String),
}

use super::*;

impl MainWindow {
    /// The frame, the parent of ship-shape's dialogs.
    pub fn frame(&self) -> Frame {
        self.frame
    }

    /// Once the window is up and the event loop runs: what the run before left for an
    /// installation is settled, then the releases are asked in silence. The rescue's restoration
    /// or refusal is said last, after the box of a failed installation.
    pub(super) fn updates_at_start(&self, rescue: RescueFound) {
        let steps = {
            let mut settings = self.settings.borrow_mut();
            self.updates.borrow_mut().start(&mut settings)
        };
        self.updates.borrow_mut().window_shown();
        self.follow_updates(steps);
        match rescue {
            RescueFound::None => {}
            RescueFound::Restored => self.announce(
                Announcement::ChangesRestored,
                &rescue::restored_text(),
                Priority::Ordinary,
            ),
            RescueFound::Refused(text) => self.warn(&text),
        }
    }

    /// Before the window shows: the rescue, if any, replaces the start's empty chain, attached to
    /// its project file and modified, and is removed. A damaged one leaves the chain as it is and
    /// is set aside, never removed.
    pub(super) fn restore_rescue(&self) -> RescueFound {
        let Some(path) = self.rescue_path.as_deref() else {
            return RescueFound::None;
        };
        match rescue::read(path) {
            None => RescueFound::None,
            Some(Ok(Rescue { project, origin })) => {
                *self.session.borrow_mut() = Session::new(project.chain);
                app_log::write(
                    LogKind::Landmark,
                    &format!(
                        "rescue: the unsaved changes kept for the update are restored, project {}",
                        origin
                            .as_deref()
                            .map_or("none".to_string(), |p| p.display().to_string())
                    ),
                );
                *self.document.borrow_mut() = Document::restored(origin);
                self.name_local_tab();
                if let Err(error) = std::fs::remove_file(path) {
                    app_log::write(
                        LogKind::Error,
                        &format!("rescue {} not removed: {error}", path.display()),
                    );
                }
                RescueFound::Restored
            }
            Some(Err(error)) => {
                let kept = match rescue::set_aside(path) {
                    Ok(aside) => format!("set aside as {}", aside.display()),
                    Err(e) => format!("left in place, not set aside: {e}"),
                };
                app_log::write(
                    LogKind::Error,
                    &format!("rescue {} refused: {error:?}; {kept}", path.display()),
                );
                RescueFound::Refused(rescue::refused_text(&error))
            }
        }
    }

    /// As Namplivi leaves for an installation: unsaved changes go into the rescue. Whether they
    /// did, so that the window closes without asking about them.
    fn rescue_changes(&self) -> bool {
        let Some(path) = self.rescue_path.as_deref() else {
            return false;
        };
        if !self.is_modified() {
            return false;
        }
        let rescue = Rescue {
            project: self.current_project(),
            origin: self.document.borrow().path().map(Path::to_path_buf),
        };
        match rescue::write(path, &rescue) {
            Ok(()) => {
                app_log::write(
                    LogKind::Landmark,
                    &format!(
                        "rescue: the unsaved changes are kept in {} for the update",
                        path.display()
                    ),
                );
                true
            }
            Err(error) => {
                app_log::write(
                    LogKind::Error,
                    &format!("rescue {} not written: {error:?}", path.display()),
                );
                false
            }
        }
    }

    /// Help > Check for updates: ship-shape's flow, which answers whatever it finds. Its
    /// availability is decided with the other commands' (`Situation::hindrance`).
    pub(super) fn check_for_update(&self) {
        let steps = self.updates.borrow_mut().on_demand();
        self.follow_updates(steps);
    }

    pub(super) fn update_state(&self) -> UpdateState {
        self.updates.borrow().state()
    }

    /// On each pulse: the start's answer, the flow's end, and the offer of a version the start
    /// found, made with none of Namplivi's dialogs or menus open. The offer is never made while
    /// the device is open: it would cover the window of someone playing.
    pub(super) fn pulse_updates(&self) {
        let steps = {
            let mut settings = self.settings.borrow_mut();
            self.updates.borrow_mut().poll(&mut settings)
        };
        self.follow_updates(steps);
        if self.modal_depth.get() > 0 || self.menu_open.get() || !self.updates.borrow().waits() {
            return;
        }
        let playing = self.transport.borrow().state() != State::Stopped;
        let steps = {
            let mut settings = self.settings.borrow_mut();
            self.updates.borrow_mut().offer(&mut settings, playing)
        };
        self.follow_updates(steps);
    }

    fn follow_updates(&self, steps: Vec<Step>) {
        for step in steps {
            app_log::write(step.log_kind(), &step.log_line());
            if step.remembers()
                && let Err(error) = self.save_settings()
            {
                self.settings_not_saved(&error);
            }
            match step {
                Step::Leaving => {
                    // The window's own close, after this pulse. Changes kept in the rescue are
                    // not asked about: ship-shape ends the process after its delay, whatever the
                    // answer. Over a dialog of Namplivi the close is refused, and the rescue is
                    // what remains when ship-shape ends the process.
                    let rescued = self.rescue_changes();
                    call_after(Box::new(move || {
                        crate::with_window(|w| {
                            w.frame.close(rescued && w.modal_depth.get() == 0);
                        });
                    }));
                }
                Step::NotInstalled { version, .. } => {
                    let text = fill(
                        &t(
                            "The update was not installed: Namplivi is still version {0}. The installer's log is in the log folder.",
                        ),
                        &[&version],
                    );
                    self.modal(|| {
                        MessageDialog::builder(&self.frame, &text, "Namplivi")
                            .with_style(MessageDialogStyle::OK | MessageDialogStyle::IconWarning)
                            .build()
                            .show_modal()
                    });
                }
                _ => {}
            }
        }
    }
}
