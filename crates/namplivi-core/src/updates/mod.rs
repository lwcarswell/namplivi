//! Namplivi's own updates: the question asked of the public repository's releases, and the flow
//! that offers a later version, downloads it, verifies its signature and leaves for its
//! installation. The core decides when ([`Updates`]); the platform acts, through [`UpdatePort`]:
//! implemented for real in the application's `platform` module, on ship-shape, and simulated here
//! ([`SimulatedUpdates`]). Which of them a run gets is `launch::command_line_update_source`.
//!
//! The flow's dialogs are not Namplivi's, and it ends Namplivi by a quit that cannot refuse:
//! ship-shape ends the process [`QUIT_DELAY_MS`] after it asks.

pub mod rescue;
mod run;
mod simulated;
pub mod texts;

use std::path::Path;

pub use run::{Step, Updates};
pub use simulated::{SimulatedUpdates, UpdateCall};

/// How long the flow leaves Namplivi to quit once it has asked: a process still there is ended then.
pub const QUIT_DELAY_MS: u64 = 15_000;

/// The name the release's installer is looked for under: `namplivi_setup.exe`, and its signature
/// `namplivi_setup.exe.minisig`.
pub const ASSET_NAME: &str = "namplivi";

/// The installer as the flow downloads it, and leaves it, in the temporary folder.
pub const INSTALLER_NAME: &str = "namplivi_setup.exe";

/// The installation's log, in the data folder, written anew by each installation.
pub const SETUP_LOG: &str = "setup.log";

/// The minisign public key the downloaded installer is verified against: the second line of the
/// public key file. Its secret half signs each release's installer and lives outside every
/// repository.
pub const PUBLIC_KEY: &str = "RWTQ1P2t507Ujf+DkcpQ6qYLR1vD8hpK6sMqnyaWGd1YdsJv7xk+mMKE";

/// What the installer of an update is started with: no window, no restart of Windows, and its log
/// in `data_folder`, which exists since Namplivi writes its own log there. The log's path carries
/// its own double quotes: the arguments are joined by spaces with nothing around them, and an
/// account's folder may hold a space.
pub fn installer_arguments(data_folder: &Path) -> [String; 3] {
    [
        "/VERYSILENT".to_string(),
        "/NORESTART".to_string(),
        format!("/LOG=\"{}\"", data_folder.join(SETUP_LOG).display()),
    ]
}

/// The repository the manifest names, `owner/name`: the one whose releases are asked, unless
/// [`repository_asked`] replaces it.
pub fn repository() -> Option<&'static str> {
    repository_of(env!("CARGO_PKG_REPOSITORY"))
}

/// `owner/name` of a GitHub address, without a final slash or `.git`.
fn repository_of(address: &str) -> Option<&str> {
    let path = address
        .strip_prefix("https://github.com/")?
        .trim_end_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    is_owner_and_name(path).then_some(path)
}

/// The environment variable that names another repository to ask, `owner/name`, in place of the
/// manifest's: a trial on a throwaway repository runs the very code that is published. A variable,
/// not an option of the command line, so that it holds when Namplivi is started again after an
/// installation.
pub const REPOSITORY_SETTING: &str = "NAMPLIVI_UPDATE_REPOSITORY";

/// The repository a run asks, and what the log says of the setting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepositoryAsked {
    /// `owner/name`; none when neither the setting nor the manifest names one.
    pub repository: Option<String>,
    /// The line for the log, when the setting is ignored or names another repository than the
    /// manifest's.
    pub note: Option<String>,
}

/// The repository asked, given the value of [`REPOSITORY_SETTING`]. The caller reads the
/// environment: the tests run side by side in one process and cannot set a variable there.
pub fn repository_asked(setting: Option<&str>) -> RepositoryAsked {
    repository_asked_of(repository(), setting)
}

fn repository_asked_of(manifest: Option<&str>, setting: Option<&str>) -> RepositoryAsked {
    let from_manifest = RepositoryAsked {
        repository: manifest.map(String::from),
        note: None,
    };
    let Some(setting) = setting.map(str::trim).filter(|s| !s.is_empty()) else {
        return from_manifest;
    };
    if !is_owner_and_name(setting) {
        return RepositoryAsked {
            note: Some(format!(
                "updates: {REPOSITORY_SETTING} is not owner/name and is ignored: {setting:?}"
            )),
            ..from_manifest
        };
    }
    // GitHub's names ignore case.
    let is_manifests = manifest.is_some_and(|m| m.eq_ignore_ascii_case(setting));
    let note = (!is_manifests).then(|| {
        format!(
            "updates: {REPOSITORY_SETTING} names {setting}, whose releases are asked instead of {}",
            manifest.unwrap_or("the manifest's, which names none")
        )
    });
    RepositoryAsked {
        repository: Some(setting.to_string()),
        note,
    }
}

/// GitHub's form: an owner of letters, digits and hyphens that neither starts nor ends with a
/// hyphen, a name that also allows dots and underscores, and is neither `.` nor `..`.
fn is_owner_and_name(path: &str) -> bool {
    let Some((owner, name)) = path.split_once('/') else {
        return false;
    };
    !owner.is_empty()
        && !owner.starts_with('-')
        && !owner.ends_with('-')
        && owner.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        && !name.is_empty()
        && name != "."
        && name != ".."
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_'))
}

/// Who asks for an update.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    /// Namplivi, as it starts: only a later version shows anything.
    AtStart,
    /// The user, by the command: every answer shows a dialog, "up to date" and errors included.
    OnDemand,
}

/// What the releases answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// This version is the latest, or later than it.
    UpToDate { latest: String },
    /// A later version is published.
    Newer { version: String },
    /// No network, no answer, or an answer that cannot be read. `reason` goes to the log, in
    /// English.
    NoAnswer { reason: String },
}

/// How a flow ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlowEnd {
    /// Nothing is installed: up to date, refused, cancelled or failed, a signature that does not
    /// verify included, and its dialogs are closed.
    Over,
    /// The installer is verified and waits for Namplivi to end: Namplivi quits now.
    Leaving,
}

/// Whether the update command can act in this run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateState {
    /// This run looks for no update: a run of the tests.
    Absent,
    Idle,
    /// A flow runs, its dialogs perhaps open.
    Running,
}

/// What the core asks of the machine about Namplivi's own updates. Every call returns at once:
/// the window calls them on the interface thread, and what takes time reports through a poll.
pub trait UpdatePort {
    /// Asks the releases for the latest version, with no dialog.
    fn start_question(&mut self);

    /// The answer, once, when it has come.
    fn poll_question(&mut self) -> Option<Answer>;

    /// Starts the flow: its own question, then its dialogs over Namplivi's window. Only with no
    /// dialog of Namplivi open.
    fn start_flow(&mut self, asked: Asked);

    /// How the flow ended, once, when it has.
    fn poll_flow(&mut self) -> Option<FlowEnd>;

    /// The window is shown for the first time in this run: after an update it takes the
    /// foreground, which Windows does not give a program started from a hidden one.
    fn window_shown(&mut self) {}

    /// Removes the installer the flow left in the temporary folder. Asked at the start that
    /// follows a departure for the installation, which is over by then.
    fn remove_installer(&mut self) {}

    /// Removes the installation's log an earlier update left in the data folder. Asked as Namplivi
    /// leaves for an installation, before the installer starts: a log found afterwards is that
    /// installation's, and none is found when the installer never started.
    fn remove_setup_log(&mut self) {}

    /// The last lines of the installation's log, for the diagnostic log of a start that finds the
    /// installation failed; none when there is no log.
    fn setup_log_tail(&mut self) -> Option<String> {
        None
    }

    /// The simulation behind the port, for the tests.
    fn simulation(&mut self) -> Option<&mut SimulatedUpdates> {
        None
    }
}

#[cfg(test)]
mod tests;
