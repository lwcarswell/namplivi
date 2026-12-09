//! The updates port without a network, for the tests: `--simulated-updates <state>`.

use super::{Answer, Asked, FlowEnd, UpdatePort};

/// Where a simulation writes what it is asked.
type LogLine = Box<dyn Fn(&str)>;

/// What the port was asked, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateCall {
    Question,
    Flow(Asked),
    WindowShown,
    InstallerRemoved,
    SetupLogRemoved,
}

/// How a simulated flow goes once started.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Flow {
    /// It ends at once with nothing installed, as a dialog answered No.
    #[default]
    Declined,
    /// It ends at once with the installer ready, as a dialog answered Yes and a download verified.
    Accepted,
    /// It stays open, as a dialog nobody answers, until [`SimulatedUpdates::end_flow`].
    Open,
}

/// Simulated releases. With no word: this version is the latest, and a flow ends as one refused.
pub struct SimulatedUpdates {
    /// What the question answers; `None`, nothing ever comes.
    answer: Option<Answer>,
    flow: Flow,
    question_waits: bool,
    flow_end: Option<FlowEnd>,
    flow_runs: bool,
    setup_log: Option<String>,
    calls: Vec<UpdateCall>,
    log: Option<LogLine>,
}

impl Default for SimulatedUpdates {
    fn default() -> SimulatedUpdates {
        SimulatedUpdates {
            answer: Some(Answer::UpToDate {
                latest: env!("CARGO_PKG_VERSION").to_string(),
            }),
            flow: Flow::default(),
            question_waits: false,
            flow_end: None,
            flow_runs: false,
            setup_log: None,
            calls: Vec::new(),
            log: None,
        }
    }
}

impl SimulatedUpdates {
    /// Words separated by commas: `newer=<version>`, that version is published and later than
    /// this one; `network=none`, the question fails at once; `answer=none`, it is never answered;
    /// `flow=declined`, the default, a flow ends with nothing installed; `flow=accepted`, a flow
    /// ends with the installer ready; `flow=open`, a flow stays open; `setup-log=<text>`, the
    /// installer's log ends with that text.
    pub fn parse(state: &str) -> Result<SimulatedUpdates, String> {
        let mut updates = SimulatedUpdates::default();
        for word in state.split(',').map(str::trim).filter(|w| !w.is_empty()) {
            match word {
                "network=none" => {
                    updates.answer = Some(Answer::NoAnswer {
                        reason: "simulated: no network".to_string(),
                    });
                }
                "answer=none" => updates.answer = None,
                "flow=declined" => updates.flow = Flow::Declined,
                "flow=accepted" => updates.flow = Flow::Accepted,
                "flow=open" => updates.flow = Flow::Open,
                other => {
                    if let Some(version) = other.strip_prefix("newer=").filter(|v| !v.is_empty()) {
                        updates.answer = Some(Answer::Newer {
                            version: version.to_string(),
                        });
                    } else if let Some(text) = other.strip_prefix("setup-log=") {
                        updates.setup_log = Some(text.to_string());
                    } else {
                        return Err(format!("unknown word {other:?}"));
                    }
                }
            }
        }
        Ok(updates)
    }

    /// What it is asked also goes to `log`, as a line starting with `simulated updates: `, which
    /// a test of the window reads in place of a dialog that is not Namplivi's.
    pub fn with_log(mut self, log: impl Fn(&str) + 'static) -> SimulatedUpdates {
        self.log = Some(Box::new(log));
        self
    }

    pub fn calls(&self) -> &[UpdateCall] {
        &self.calls
    }

    /// The flow that stays open ends this way, as its dialog answered at last.
    pub fn end_flow(&mut self, end: FlowEnd) {
        if self.flow_runs {
            self.flow_end = Some(end);
        }
    }

    fn note(&mut self, call: UpdateCall, line: &str) {
        self.calls.push(call);
        if let Some(log) = &self.log {
            log(&format!("simulated updates: {line}"));
        }
    }
}

impl UpdatePort for SimulatedUpdates {
    fn start_question(&mut self) {
        self.note(UpdateCall::Question, "the question is asked");
        self.question_waits = true;
    }

    fn poll_question(&mut self) -> Option<Answer> {
        if !self.question_waits {
            return None;
        }
        let answer = self.answer.clone()?;
        self.question_waits = false;
        Some(answer)
    }

    fn start_flow(&mut self, asked: Asked) {
        let line = match asked {
            Asked::AtStart => "the flow starts, asked at the start",
            Asked::OnDemand => "the flow starts, asked by the command",
        };
        self.note(UpdateCall::Flow(asked), line);
        self.flow_runs = true;
        self.flow_end = match self.flow {
            Flow::Declined => Some(FlowEnd::Over),
            Flow::Accepted => Some(FlowEnd::Leaving),
            Flow::Open => None,
        };
    }

    fn poll_flow(&mut self) -> Option<FlowEnd> {
        let end = self.flow_end.take()?;
        self.flow_runs = false;
        Some(end)
    }

    fn window_shown(&mut self) {
        self.note(UpdateCall::WindowShown, "the window is shown");
    }

    fn remove_installer(&mut self) {
        self.note(
            UpdateCall::InstallerRemoved,
            "the installer left in the temporary folder is removed",
        );
    }

    fn remove_setup_log(&mut self) {
        self.note(
            UpdateCall::SetupLogRemoved,
            "the log of an earlier installation is removed",
        );
    }

    fn setup_log_tail(&mut self) -> Option<String> {
        self.setup_log.clone()
    }

    fn simulation(&mut self) -> Option<&mut SimulatedUpdates> {
        Some(self)
    }
}
