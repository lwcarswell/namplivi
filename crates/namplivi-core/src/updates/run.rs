//! When Namplivi asks for its own update, and what it remembers of it in the settings of its data
//! folder. The port asks and shows; this decides.
//!
//! ship-shape's flow says neither No nor the version it installs, so two facts are kept here: the
//! version a start offered, remembered as its flow starts whatever is answered, which later starts
//! pass over in silence; and Namplivi's own version as it leaves for the installation, which the
//! next start compares with the one that runs. ship-shape starts Namplivi again whatever the
//! installer did.

use super::{Answer, Asked, FlowEnd, UpdatePort, UpdateState};
use crate::about::VERSION;
use crate::log::LogKind;
use crate::settings::Settings;

/// The version a start offered: not offered at a start again.
const OFFERED: &str = "update_offered";
/// The version Namplivi was when it left for an installation.
const LEFT: &str = "update_left";

/// A step of Namplivi's own update, for the diagnostic log; [`Step::NotInstalled`] alone is also
/// said to the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// This run has no port and looks for no update.
    NoPort,
    AskedAtStart,
    /// The command started the flow, which asks for itself.
    AskedOnDemand,
    Answered(Answer),
    /// The flow starts for the version the start found.
    Offered(String),
    /// The version published was offered at an earlier start: this start says nothing of it.
    Silenced(String),
    /// The start found this version while the sound played: not offered in this run.
    NotOfferedWhilePlaying(String),
    FlowOver,
    /// The installer is verified: Namplivi quits now, and cannot refuse.
    Leaving,
    /// This start follows a departure for the installation, from the version given: another one
    /// runs now.
    Installed {
        left: String,
    },
    /// This start follows a departure for the installation, and the version that left is the one
    /// that runs: nothing was installed. `setup_log` is the end of the installer's log, if any.
    NotInstalled {
        version: String,
        setup_log: Option<String>,
    },
}

impl Step {
    /// The line of the diagnostic log, in English.
    pub fn log_line(&self) -> String {
        let step = match self {
            Step::NoPort => "this run looks for no update".to_string(),
            Step::AskedAtStart => "the releases are asked, at the start".to_string(),
            Step::AskedOnDemand => "asked by the command, the flow starts".to_string(),
            Step::Answered(Answer::UpToDate { latest }) => {
                format!("up to date, the latest release is {latest}")
            }
            Step::Answered(Answer::Newer { version }) => format!("version {version} is published"),
            Step::Answered(Answer::NoAnswer { reason }) => format!("no answer: {reason}"),
            Step::Offered(version) => format!("version {version} is offered, the flow starts"),
            Step::Silenced(version) => {
                format!("version {version} was already offered at a start, nothing is offered")
            }
            Step::NotOfferedWhilePlaying(version) => {
                format!("version {version} is not offered: the sound plays")
            }
            Step::FlowOver => "the flow is over, nothing is installed".to_string(),
            Step::Leaving => "Namplivi quits for the installation".to_string(),
            Step::Installed { left } => {
                format!("installed, Namplivi left as version {left} and is now version {VERSION}")
            }
            Step::NotInstalled { version, setup_log } => format!(
                "not installed, Namplivi left as version {version} and is still that version; {}",
                setup_log
                    .as_deref()
                    .map_or("no installer log".to_string(), |log| format!(
                        "the installer's log ends with:\n{log}"
                    ))
            ),
        };
        format!("update: {step}")
    }

    /// The kind of its line: the answer of a search is a landmark, kept whatever the setting; a
    /// failed installation is an error.
    pub fn log_kind(&self) -> LogKind {
        match self {
            Step::Answered(_) => LogKind::Landmark,
            Step::NotInstalled { .. } => LogKind::Error,
            _ => LogKind::Event,
        }
    }

    /// Whether the step changed the settings, which the window then saves.
    pub fn remembers(&self) -> bool {
        matches!(
            self,
            Step::Offered(_) | Step::Leaving | Step::Installed { .. } | Step::NotInstalled { .. }
        )
    }
}

/// Where Namplivi's own update stands in this run.
#[derive(Default)]
pub struct Updates {
    /// None: this run looks for no update.
    port: Option<Box<dyn UpdatePort>>,
    /// The question of the start has left and is not answered.
    asking: bool,
    /// The later version the question of the start found, not offered yet.
    found: Option<String>,
    /// A flow runs: from its start to the end the port reports.
    running: bool,
}

impl Updates {
    pub fn new(port: Option<Box<dyn UpdatePort>>) -> Updates {
        Updates {
            port,
            ..Updates::default()
        }
    }

    pub fn state(&self) -> UpdateState {
        match (&self.port, self.running) {
            (None, _) => UpdateState::Absent,
            (Some(_), false) => UpdateState::Idle,
            (Some(_), true) => UpdateState::Running,
        }
    }

    /// Called once, when the window is up: what the run before left for an installation is
    /// settled, then the question leaves, of which nothing is said unless a later version is
    /// published. A start that finds an installation failed asks nothing.
    pub fn start(&mut self, settings: &mut Settings) -> Vec<Step> {
        let Some(port) = self.port.as_mut() else {
            return vec![Step::NoPort];
        };
        let mut steps = Vec::new();
        if let Some(left) = settings.value(LEFT).map(str::to_string) {
            settings.remove_value(LEFT);
            port.remove_installer();
            if left == VERSION {
                steps.push(Step::NotInstalled {
                    version: left,
                    setup_log: port.setup_log_tail(),
                });
                return steps;
            }
            steps.push(Step::Installed { left });
        }
        port.start_question();
        self.asking = true;
        steps.push(Step::AskedAtStart);
        steps
    }

    /// The command: the flow, which answers whatever it finds, a version a start offered
    /// included. The caller has checked [`Updates::state`] is idle.
    pub fn on_demand(&mut self) -> Vec<Step> {
        if self.state() != UpdateState::Idle {
            return Vec::new();
        }
        // The flow asks for itself: what the start found or still waits for is its business now.
        self.asking = false;
        self.found = None;
        self.start_flow(Asked::OnDemand);
        vec![Step::AskedOnDemand]
    }

    /// Whether a version the start found waits to be offered.
    pub fn waits(&self) -> bool {
        self.found.is_some() && !self.running
    }

    /// Offers the version the start found, if one [`Updates::waits`]: the flow starts. The window
    /// calls it with none of its dialogs open. While the sound plays it is not offered: the offer
    /// never interrupts playing, and comes again at the next start.
    pub fn offer(&mut self, settings: &mut Settings, playing: bool) -> Vec<Step> {
        if !self.waits() {
            return Vec::new();
        }
        let Some(version) = self.found.take() else {
            return Vec::new();
        };
        if playing {
            return vec![Step::NotOfferedWhilePlaying(version)];
        }
        settings.set_value(OFFERED, &version);
        self.start_flow(Asked::AtStart);
        vec![Step::Offered(version)]
    }

    /// The answer to the question of the start, and the end of the flow.
    pub fn poll(&mut self, settings: &mut Settings) -> Vec<Step> {
        let mut steps = Vec::new();
        let Some(port) = self.port.as_mut() else {
            return steps;
        };
        let answer = if self.asking {
            port.poll_question()
        } else {
            None
        };
        let end = if self.running { port.poll_flow() } else { None };
        if let Some(answer) = answer {
            self.asking = false;
            let published = match &answer {
                Answer::Newer { version } => Some(version.clone()),
                _ => None,
            };
            steps.push(Step::Answered(answer));
            match published {
                Some(version) if settings.value(OFFERED) == Some(version.as_str()) => {
                    steps.push(Step::Silenced(version));
                }
                published => self.found = published,
            }
        }
        if let Some(end) = end {
            self.running = false;
            match end {
                FlowEnd::Over => steps.push(Step::FlowOver),
                FlowEnd::Leaving => {
                    settings.set_value(LEFT, VERSION);
                    // The installer starts once Namplivi has ended: a log found after that is
                    // its own.
                    if let Some(port) = self.port.as_mut() {
                        port.remove_setup_log();
                    }
                    steps.push(Step::Leaving);
                }
            }
        }
        steps
    }

    /// The window is shown for the first time in this run.
    pub fn window_shown(&mut self) {
        if let Some(port) = self.port.as_mut() {
            port.window_shown();
        }
    }

    /// The simulation behind the port, for the tests.
    pub fn simulation(&mut self) -> Option<&mut super::SimulatedUpdates> {
        self.port.as_mut()?.simulation()
    }

    fn start_flow(&mut self, asked: Asked) {
        if let Some(port) = self.port.as_mut() {
            port.start_flow(asked);
            self.running = true;
        }
    }
}
