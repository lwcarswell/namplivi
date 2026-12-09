//! The user's folders, in `Documents\Namplivi`: the projects', the models folder and the impulse
//! responses folder. A file dialog starts in the folder of the block's file or of the open project,
//! otherwise in the last folder a file of that type was chosen from, otherwise in the user's folder
//! for that type. The model browser has no folder of its own: it starts in the last folder it
//! read, otherwise in the models folder. The last folders and the two folders the user sets are in
//! the settings.

use std::path::{Path, PathBuf};

use crate::settings::Settings;

/// The folder of Namplivi in the user's documents. Its subfolders' names are not translated: a
/// change of language would otherwise leave the files in the old one's folders.
const IN_DOCUMENTS: &str = "Namplivi";

/// The kind of file a dialog chooses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Model,
    ImpulseResponse,
    Project,
}

impl Kind {
    /// The setting that remembers the last folder a file of this kind was chosen from; for a
    /// model, the last folder the browser read.
    fn last_setting(self) -> &'static str {
        match self {
            Kind::Model => "last_model_folder",
            Kind::ImpulseResponse => "last_impulse_response_folder",
            Kind::Project => "last_project_folder",
        }
    }

    /// Its name in the log.
    pub fn log_name(self) -> &'static str {
        match self {
            Kind::Model => "model",
            Kind::ImpulseResponse => "impulse response",
            Kind::Project => "project",
        }
    }
}

const MODELS_SETTING: &str = "models_folder";
const IMPULSE_RESPONSES_SETTING: &str = "impulse_responses_folder";

/// The user's folder for each kind of file: the models folder and the impulse responses folder as
/// the user set them, otherwise in `Documents\Namplivi`; the projects always there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserFolders {
    pub models: PathBuf,
    pub impulse_responses: PathBuf,
    pub projects: PathBuf,
}

impl UserFolders {
    /// The folders `documents`, the user's documents, holds by default.
    pub fn in_documents(documents: &Path) -> UserFolders {
        let root = documents.join(IN_DOCUMENTS);
        UserFolders {
            models: root.join("Models"),
            impulse_responses: root.join("Impulse responses"),
            projects: root.join("Projects"),
        }
    }

    /// The folders as `settings` set them, those the user never set in `documents`.
    pub fn read(settings: &Settings, documents: &Path) -> UserFolders {
        let defaults = UserFolders::in_documents(documents);
        let set = |key: &str| {
            settings
                .value(key)
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
        };
        UserFolders {
            models: set(MODELS_SETTING).unwrap_or(defaults.models),
            impulse_responses: set(IMPULSE_RESPONSES_SETTING).unwrap_or(defaults.impulse_responses),
            projects: defaults.projects,
        }
    }

    /// Sets the models folder and the impulse responses folder in `settings`: a folder that is
    /// the default one in `documents` is left unset, so that it follows the documents if the
    /// system moves them.
    pub fn write_to(&self, settings: &mut Settings, documents: &Path) {
        let defaults = UserFolders::in_documents(documents);
        let value = |folder: &Path, default: &Path| {
            if folder == default {
                String::new()
            } else {
                folder.display().to_string()
            }
        };
        settings.set_value(MODELS_SETTING, &value(&self.models, &defaults.models));
        settings.set_value(
            IMPULSE_RESPONSES_SETTING,
            &value(&self.impulse_responses, &defaults.impulse_responses),
        );
    }

    pub fn of(&self, kind: Kind) -> &Path {
        match kind {
            Kind::Model => &self.models,
            Kind::ImpulseResponse => &self.impulse_responses,
            Kind::Project => &self.projects,
        }
    }
}

/// Forgets the last folder a file of `kind` was chosen from: the next dialog without a folder of
/// its own starts in the user's folder for that kind.
pub fn forget(settings: &mut Settings, kind: Kind) {
    settings.set_value(kind.last_setting(), "");
}

/// Remembers `folder` as the last one a file of `kind` was chosen from.
pub fn remember(settings: &mut Settings, kind: Kind, folder: &Path) {
    settings.set_value(kind.last_setting(), &folder.display().to_string());
}

/// The folder a dialog choosing a file of `kind` starts in: `own`, the folder of the block's file
/// or of the open project; otherwise the last folder a file of that kind was chosen from;
/// otherwise the user's folder for that kind, made if it is missing. A folder that no longer
/// exists is passed over without a word.
pub fn start(
    settings: &Settings,
    folders: &UserFolders,
    kind: Kind,
    own: Option<&Path>,
) -> PathBuf {
    let last = settings
        .value(kind.last_setting())
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    own.map(Path::to_path_buf)
        .into_iter()
        .chain(last)
        .find(|folder| folder.is_dir())
        .unwrap_or_else(|| {
            let folder = folders.of(kind).to_path_buf();
            // A folder that cannot be made leaves the dialog where the system puts it.
            let _ = std::fs::create_dir_all(&folder);
            folder
        })
}

#[cfg(test)]
mod tests;
