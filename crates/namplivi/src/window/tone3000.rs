//! The TONE3000 commands of the window: its dialog (`tone3000_dialog`), and signing out. The
//! session is kept in the system's credential store, in two credentials (`tone3000::Kept`); the
//! dialog's choices of type, architecture and order of the search, in the settings, and its list
//! in the window while the application runs.

use std::sync::atomic::{AtomicBool, Ordering};

use namplivi_core::tone3000::tones::Choices;
use namplivi_core::tone3000::{Error, Kept, Tokens};

use super::*;
use crate::tone3000_dialog::{self, Outcome};

/// Where TONE3000 is reached, and the name its session is kept under.
#[derive(Clone, Debug)]
pub struct Setup {
    base: String,
    session: String,
    /// Whether a session is kept: read from the store once, then followed wherever this setup
    /// keeps or clears it. Asked of each command's availability, which a menu opening or a
    /// keystroke in the palette reads for every command.
    signed_in: Arc<AtomicBool>,
}

impl Setup {
    pub fn new(base: String, session: String) -> Setup {
        let setup = Setup {
            base,
            session,
            signed_in: Arc::new(AtomicBool::new(false)),
        };
        setup.signed_in.store(setup.stored(), Ordering::SeqCst);
        setup
    }

    fn refresh_part(&self) -> String {
        namplivi_core::launch::refresh_name(&self.session)
    }

    /// The session kept, if any. A credential unreadable or not of this format counts as none,
    /// and is written to the log.
    pub fn kept(&self) -> Option<Kept> {
        let read = |name: &str| {
            platform::read_secret(name)
                .inspect_err(|e| app_log::write(LogKind::Error, &format!("TONE3000 session: {e}")))
                .ok()
                .flatten()
        };
        let first = read(&self.session)?;
        let second = read(&self.refresh_part()).unwrap_or_default();
        let kept = Kept::from_parts(&first, &second);
        if kept.is_none() {
            app_log::write(LogKind::Error, "TONE3000 session: kept in an unknown form");
        }
        kept
    }

    /// A session the service refreshed, from `old` to `new`: kept if it is still the one kept,
    /// not one signed out or replaced since. Called from any thread.
    fn keep_refreshed(&self, old: &Tokens, new: &Tokens) {
        if let Some(mut kept) = self.kept()
            && kept.tokens.refresh == old.refresh
        {
            kept.tokens = new.clone();
            self.keep(&kept);
        }
    }

    fn keep(&self, kept: &Kept) {
        let (first, second) = kept.to_parts();
        let written = platform::write_secret(&self.session, &first)
            .and_then(|()| platform::write_secret(&self.refresh_part(), &second));
        if let Err(error) = written {
            app_log::write(
                LogKind::Error,
                &format!("TONE3000 session not kept: {error}"),
            );
        }
        // A write that failed halfway may still have left a part, which signing out forgets.
        self.signed_in.store(self.stored(), Ordering::SeqCst);
    }

    /// Whether a session is kept, in whatever form: what signing out would forget.
    pub fn signed_in(&self) -> bool {
        self.signed_in.load(Ordering::SeqCst)
    }

    /// Whether the store holds a session, in whatever form.
    fn stored(&self) -> bool {
        [self.session.clone(), self.refresh_part()]
            .iter()
            .any(|name| matches!(platform::read_secret(name), Ok(Some(_))))
    }

    /// Clears the session: whether there was one.
    fn clear(&self) -> bool {
        let mut found = false;
        for name in [self.session.clone(), self.refresh_part()] {
            match platform::delete_secret(&name) {
                Ok(was) => found |= was,
                Err(error) => {
                    app_log::write(LogKind::Error, &format!("TONE3000 session: {error}"));
                }
            }
        }
        self.signed_in.store(self.stored(), Ordering::SeqCst);
        found
    }
}

impl MainWindow {
    /// Ctrl+Shift+T: the TONE3000 dialog. The focus comes back where it was.
    pub(super) fn browse_tone3000(&self) {
        let origin = self.origin();
        let setting = self.page().pane.focused_address();
        let setup = self.tone3000.clone();
        let kept = setup.kept();
        let choices = Choices {
            list: self.tone3000_list.get(),
            ..Choices::from_settings(&self.settings.borrow())
        };
        let folders = self.user_folders();
        let keeper = {
            let setup = setup.clone();
            Arc::new(move |old: &Tokens, new: &Tokens| setup.keep_refreshed(old, new))
        };
        self.modal(|| {
            tone3000_dialog::show(
                &self.frame,
                tone3000_dialog::Start {
                    base: setup.base.clone(),
                    language: self.language.borrow().clone(),
                    kept,
                    choices,
                    search: self.tone3000_search.clone(),
                    folders,
                    keeper,
                },
                move |outcome| {
                    crate::with_window(|w| w.follow_tone3000(&setup, outcome));
                },
            );
        });
        match setting {
            Some(address) => self.page().pane.focus_row(address),
            None => self.restore(origin),
        }
    }

    /// What the dialog's sign-ins and checks came to. Said at once, even while the browser has
    /// the foreground: the account's name is what the user waits for there.
    fn follow_tone3000(&self, setup: &Setup, outcome: &Outcome) {
        match outcome {
            Outcome::SignedIn(kept) => {
                setup.keep(kept);
                app_log::write(LogKind::Event, "TONE3000: signed in");
                self.announce(
                    Announcement::SignedIn,
                    &tone3000_dialog::signed_in_text(&kept.account),
                    Priority::Urgent,
                );
            }
            Outcome::Checked(kept) => setup.keep(kept),
            Outcome::Chose(choices) => {
                self.tone3000_list.set(choices.list);
                choices.write_to(&mut self.settings.borrow_mut());
                self.save_tone3000_settings();
            }
            Outcome::Searched => {
                self.tone3000_search
                    .borrow()
                    .write_to(&mut self.settings.borrow_mut());
                self.save_tone3000_settings();
            }
            // Each failure in the Journal, with its reason; the end said at once. The download
            // already wrote them to the log.
            Outcome::Downloaded(Ok(summary)) => {
                for (model, error) in &summary.failed {
                    let name = model.name.clone().unwrap_or_else(|| model.id.to_string());
                    self.journal(&fill(
                        &t("{0} not downloaded: {1}"),
                        &[&name, &error.text()],
                    ));
                }
                self.announce(
                    Announcement::DownloadEnded,
                    &summary.text(),
                    Priority::Urgent,
                );
            }
            Outcome::Downloaded(Err(error)) => {
                self.announce(
                    Announcement::Tone3000Failed,
                    &error.text(),
                    Priority::Urgent,
                );
            }
            // Urgent, as the sign-in's result: an ordinary announcement waits for the dialog to
            // close.
            Outcome::Listed(text) => {
                self.announce(Announcement::ToneListLoaded, text, Priority::Urgent);
            }
            Outcome::Ended(error) => {
                setup.clear();
                self.tone3000_failed(error);
            }
            Outcome::Failed(error) => self.tone3000_failed(error),
            Outcome::CodeCopied(copied) => {
                let text = if *copied {
                    tone3000_dialog::code_copied_text()
                } else {
                    tone3000_dialog::code_not_copied_text()
                };
                self.announce(Announcement::CodeCopied, &text, Priority::Urgent);
            }
            Outcome::Favorite(favorite) => {
                app_log::write(
                    LogKind::Event,
                    if *favorite {
                        "TONE3000: tone added to the favorites"
                    } else {
                        "TONE3000: tone removed from the favorites"
                    },
                );
                self.announce(
                    Announcement::Favorite,
                    &tone3000_dialog::favorite_text(*favorite),
                    Priority::Urgent,
                );
            }
            Outcome::NoSession => {
                app_log::write(LogKind::Event, "TONE3000: list asked without a session");
                self.announce(
                    Announcement::Tone3000Failed,
                    &Error::SessionEnded.text(),
                    Priority::Urgent,
                );
            }
        }
    }

    fn tone3000_failed(&self, error: &Error) {
        app_log::write(LogKind::Error, &format!("TONE3000: {error}"));
        self.announce(
            Announcement::Tone3000Failed,
            &error.text(),
            Priority::Urgent,
        );
    }

    fn save_tone3000_settings(&self) {
        if let Err(error) = self.save_settings() {
            self.settings_not_saved(&error);
        }
    }

    /// "Sign out of TONE3000": the session is forgotten, or the user is told there is none.
    pub(super) fn sign_out_of_tone3000(&self) {
        let text = if self.tone3000.clear() {
            app_log::write(LogKind::Event, "TONE3000: signed out");
            t("Signed out of TONE3000.")
        } else {
            Hindrance::SignedOut.refusal().unwrap_or_default()
        };
        self.announce(Announcement::SignedOut, &text, Priority::Ordinary);
    }
}
