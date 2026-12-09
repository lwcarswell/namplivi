//! The user's folders in the window (`namplivi_core::folders`): where each file dialog starts,
//! what it remembers, "Folders…" of the Options menu, and the TONE3000 menu's commands that open
//! the models folder and the impulse responses folder.

use std::path::Path;

pub(super) use namplivi_core::folders::Kind;
use namplivi_core::folders::{self, UserFolders};

use super::*;
use crate::folders_dialog;

impl MainWindow {
    /// The user's folders as the settings set them.
    pub(super) fn user_folders(&self) -> UserFolders {
        UserFolders::read(&self.settings.borrow(), &self.documents)
    }

    /// The folder a dialog choosing a file of `kind` starts in, `own` the folder of the block's
    /// file or of the open project. Written to the log, which is where a test reads it.
    pub(super) fn start_folder(&self, kind: Kind, own: Option<&Path>) -> PathBuf {
        let folder = folders::start(&self.settings.borrow(), &self.user_folders(), kind, own);
        app_log::write(
            LogKind::Event,
            &format!("{} dialog starts in {}", kind.log_name(), folder.display()),
        );
        folder
    }

    /// Remembers `folder` as the last one a file of `kind` was chosen from, in the settings.
    pub(super) fn remember_folder(&self, kind: Kind, folder: &Path) {
        folders::remember(&mut self.settings.borrow_mut(), kind, folder);
        if let Err(error) = self.save_settings() {
            self.settings_not_saved(&error);
        }
    }

    /// "Folders…": the folders chosen are kept, and each one changed is said. A changed folder
    /// is where the next dialog of its kind starts, unless the block's file has a folder.
    pub(super) fn choose_folders(&self) {
        let origin = self.origin();
        let before = self.user_folders();
        let chosen = self.modal(|| folders_dialog::show(&self.frame, &before));
        self.restore(origin);
        let Some(after) = chosen else {
            return;
        };
        let mut said = Vec::new();
        {
            let mut settings = self.settings.borrow_mut();
            after.write_to(&mut settings, &self.documents);
            if after.models != before.models {
                folders::forget(&mut settings, Kind::Model);
                said.push(fill(
                    &t("Models folder: {0}."),
                    &[&after.models.display().to_string()],
                ));
            }
            if after.impulse_responses != before.impulse_responses {
                folders::forget(&mut settings, Kind::ImpulseResponse);
                said.push(fill(
                    &t("Impulse responses folder: {0}."),
                    &[&after.impulse_responses.display().to_string()],
                ));
            }
        }
        if said.is_empty() {
            return;
        }
        app_log::write(
            LogKind::Event,
            &format!(
                "folders: models {}, impulse responses {}",
                after.models.display(),
                after.impulse_responses.display()
            ),
        );
        if let Err(error) = self.save_settings() {
            self.settings_not_saved(&error);
        }
        self.announce(Announcement::Folders, &said.join(" "), Priority::Ordinary);
    }

    /// "Open the models folder" or "Open the impulse responses folder": the Explorer on it, made
    /// first if it is missing.
    pub(super) fn open_user_folder(&self, kind: Kind) {
        let folders = self.user_folders();
        let folder = folders.of(kind);
        let opened = std::fs::create_dir_all(folder).is_ok() && platform::open_folder(folder);
        if !opened {
            app_log::write(
                LogKind::Error,
                &format!("folder not opened: {}", folder.display()),
            );
        }
    }
}
