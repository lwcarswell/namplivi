//! The real updates port (`namplivi_core::updates`), on ship-shape: the question to the public
//! repository's releases, and ship-shape's own flow, its dialogs over Namplivi's window, its
//! download, its minisign verification and the hidden script that runs the installer once
//! Namplivi has quit, then starts it again. Its log lines start with `updates: `.
//!
//! ship-shape does not say when its flow ends without an installation. What tells is the exit
//! handler it was given: it keeps the handler for as long as the flow may still call it, and lets
//! it go, uncalled, at each end that installs nothing: up to date, an error said, No, Cancel, a
//! download or a signature that failed. So the handler holds a value whose drop is the signal
//! ([`ExitHandle`]), and its call is the other end: the installer is ready, Namplivi leaves.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use namplivi_core::log::LogKind;
use namplivi_core::updates::{
    ASSET_NAME, Answer, Asked, FlowEnd, INSTALLER_NAME, PUBLIC_KEY, REPOSITORY_SETTING, SETUP_LOG,
    UpdatePort, installer_arguments, repository_asked,
};
use ship_shape::ui::{
    CheckTrigger, bring_to_front_after_update, run_update_check_with_exit_handler,
};
use ship_shape::{
    InstallKind, UpdateChannel, UpdateCheckOutcome, UpdaterConfig, check_for_updates,
};
use wxdragon::prelude::Frame;

/// The name ship-shape's dialogs give the application.
const DISPLAY_NAME: &str = "Namplivi";

/// How many of the installation log's last lines a failed installation copies into the
/// diagnostic log.
const SETUP_LOG_LINES: usize = 20;

type Log = Arc<dyn Fn(LogKind, &str) + Send + Sync>;

/// Where one flow stands, shared with the exit handler ship-shape holds.
#[derive(Default)]
struct Flow {
    leaving: AtomicBool,
    over: AtomicBool,
}

/// What the exit handler holds. Called, the flow asks Namplivi to leave; dropped uncalled, the
/// flow is over with nothing to install.
struct ExitHandle(Arc<Flow>);

impl ExitHandle {
    fn leave(self) {
        self.0.leaving.store(true, Ordering::SeqCst);
    }
}

impl Drop for ExitHandle {
    fn drop(&mut self) {
        self.0.over.store(true, Ordering::SeqCst);
    }
}

impl Flow {
    /// The end, if the flow has one: leaving comes first, since the handler is dropped once
    /// called.
    fn end(&self) -> Option<FlowEnd> {
        if self.leaving.load(Ordering::SeqCst) {
            Some(FlowEnd::Leaving)
        } else if self.over.load(Ordering::SeqCst) {
            Some(FlowEnd::Over)
        } else {
            None
        }
    }
}

struct SystemUpdates<W> {
    config: Arc<UpdaterConfig>,
    /// Namplivi's window, the parent of every dialog of the flow; none before it is open.
    window: W,
    log: Log,
    /// Where the installer of an update writes its log.
    data_folder: PathBuf,
    question: Option<Receiver<Answer>>,
    flow: Option<Arc<Flow>>,
}

/// The real port: the releases of the repository the manifest names, or the one `setting`, the
/// value of `REPOSITORY_SETTING`, names instead; the installer run silently with its log in
/// `data_folder`. None, with the reason logged, if no repository is named.
pub fn update_port(
    data_folder: &Path,
    setting: Option<&str>,
    window: impl Fn() -> Option<Frame> + 'static,
    log: impl Fn(LogKind, &str) + Send + Sync + 'static,
) -> Option<Box<dyn UpdatePort>> {
    let asked = repository_asked(setting);
    if let Some(note) = &asked.note {
        // An error line, kept whatever the Detailed journal: a setting forgotten on a machine
        // must show in any log sent with a report.
        log(LogKind::Error, note);
    }
    let Some(repository) = asked.repository.as_deref() else {
        log(
            LogKind::Error,
            "updates: the manifest names no repository on GitHub, no update is looked for",
        );
        return None;
    };
    Some(Box::new(SystemUpdates {
        config: Arc::new(configuration(repository, setting, data_folder, PUBLIC_KEY)),
        window,
        log: Arc::new(log),
        data_folder: data_folder.to_path_buf(),
        question: None,
        flow: None,
    }))
}

/// What ship-shape is told of Namplivi: where its releases are, the name of its installer, the
/// key that verifies it, this version, and what the installer is started with. On the Mac the
/// update is the disk image `namplivi.dmg`, whatever the kind said, and the new version is started
/// through `open`, which hands it none of this run's environment: `setting`, the value of
/// `REPOSITORY_SETTING`, is handed to it, so that a trial still asks the trial's releases.
fn configuration(
    repository: &str,
    setting: Option<&str>,
    data_folder: &Path,
    key: &str,
) -> UpdaterConfig {
    let config = UpdaterConfig::new(
        repository,
        ASSET_NAME,
        DISPLAY_NAME,
        key,
        env!("CARGO_PKG_VERSION"),
    )
    // Said, never detected: Namplivi is published as an installer alone.
    .with_install_kind(InstallKind::Installer)
    .with_installer_args(installer_arguments(data_folder));
    match setting {
        Some(value) => config.with_macos_relaunch_env(REPOSITORY_SETTING, value),
        None => config,
    }
}

impl<W: Fn() -> Option<Frame>> UpdatePort for SystemUpdates<W> {
    fn start_question(&mut self) {
        let (answer, question) = channel();
        self.question = Some(question);
        let config = Arc::clone(&self.config);
        (self.log)(
            LogKind::Event,
            &format!(
                "updates: the latest release of {} is asked",
                config.github_repo
            ),
        );
        let spawned = std::thread::Builder::new()
            .name("Namplivi update question".to_string())
            .spawn(move || {
                let _ = answer.send(answer_of(check_for_updates(&config, UpdateChannel::Stable)));
            });
        if let Err(error) = spawned {
            // The sender went with the closure: the poll finds the channel closed.
            (self.log)(
                LogKind::Error,
                &format!("updates: no thread for the question: {error}"),
            );
        }
    }

    fn poll_question(&mut self) -> Option<Answer> {
        let question = self.question.as_ref()?;
        let answer = match question.try_recv() {
            Ok(answer) => answer,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Answer::NoAnswer {
                reason: "the question ended without an answer".to_string(),
            },
        };
        self.question = None;
        Some(answer)
    }

    fn start_flow(&mut self, asked: Asked) {
        let flow = Arc::new(Flow::default());
        let handle = ExitHandle(Arc::clone(&flow));
        self.flow = Some(flow);
        let Some(window) = (self.window)() else {
            (self.log)(
                LogKind::Error,
                "updates: no window for the flow's dialogs, nothing is asked",
            );
            // Dropped here, the handle ends the flow.
            return;
        };
        let trigger = match asked {
            Asked::AtStart => CheckTrigger::Automatic,
            Asked::OnDemand => CheckTrigger::Manual,
        };
        (self.log)(
            LogKind::Event,
            &format!(
                "updates: the flow starts on the releases of {} ({trigger:?})",
                self.config.github_repo
            ),
        );
        let log = Arc::clone(&self.log);
        run_update_check_with_exit_handler(
            Arc::clone(&self.config),
            &window,
            UpdateChannel::Stable,
            trigger,
            move || {
                log(
                    LogKind::Event,
                    "updates: the installer is verified and waits for Namplivi to end",
                );
                handle.leave();
            },
        );
    }

    fn poll_flow(&mut self) -> Option<FlowEnd> {
        let end = self.flow.as_ref()?.end()?;
        self.flow = None;
        Some(end)
    }

    fn window_shown(&mut self) {
        if let Some(window) = (self.window)()
            && bring_to_front_after_update(&window)
        {
            (self.log)(
                LogKind::Event,
                "updates: started again after an update, the window is brought to the front",
            );
        }
    }

    fn remove_installer(&mut self) {
        // Where ship-shape downloads an installer: the temporary folder itself.
        match remove_from(&std::env::temp_dir(), INSTALLER_NAME) {
            Ok(true) => (self.log)(
                LogKind::Event,
                "updates: the installer left in the temporary folder is removed",
            ),
            Ok(false) => {}
            Err(error) => (self.log)(
                LogKind::Error,
                &format!("updates: the installer left in the temporary folder stays: {error}"),
            ),
        }
    }

    fn remove_setup_log(&mut self) {
        if let Err(error) = remove_from(&self.data_folder, SETUP_LOG) {
            (self.log)(
                LogKind::Error,
                &format!("updates: the log of an earlier installation stays: {error}"),
            );
        }
    }

    fn setup_log_tail(&mut self) -> Option<String> {
        let bytes = std::fs::read(self.data_folder.join(SETUP_LOG)).ok()?;
        Some(last_lines(
            &String::from_utf8_lossy(&bytes),
            SETUP_LOG_LINES,
        ))
    }
}

/// The last `count` lines of `text`.
fn last_lines(text: &str, count: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(count)..].join("\n")
}

/// Removes the file `name` of `folder`. Whether there was one.
fn remove_from(folder: &Path, name: &str) -> std::io::Result<bool> {
    match std::fs::remove_file(folder.join(name)) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// What ship-shape's own question found, as the core reads it. An error keeps ship-shape's
/// English.
fn answer_of(outcome: Result<UpdateCheckOutcome, ship_shape::UpdateError>) -> Answer {
    match outcome {
        Ok(UpdateCheckOutcome::UpToDate(latest)) => Answer::UpToDate { latest },
        Ok(UpdateCheckOutcome::UpdateAvailable(found)) => Answer::Newer {
            version: found.latest_version,
        },
        Err(error) => Answer::NoAnswer {
            reason: error.to_string(),
        },
    }
}

#[cfg(test)]
mod tests;
