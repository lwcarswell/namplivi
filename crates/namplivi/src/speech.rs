//! The speech channel: Prism, which reaches the running screen reader (or a system voice) even
//! when the window is in the background, or the fake voice of `--fake-voice`, which writes what it
//! receives to the log. Both sit behind the same queue and filter.
//!
//! A Prism backend is neither `Send` nor `Sync`: this lives on the UI thread, and nothing else
//! calls it. Prism's own thread only raises a flag when a reader appears or quits; the UI thread
//! then chooses the best backend again.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use namplivi_core::log::LogKind;
use prismer::{Backend, Prism};

use crate::app_log;

/// The name the fake voice gives in the log and the journal.
pub const FAKE_VOICE: &str = "fake voice";

/// Where announcements are spoken. Only the destination of the text differs: the window takes
/// one announcement per pulse, through the same filter, whichever voice it holds.
pub enum Voice {
    Prism(Speech),
    /// Writes each sentence it receives to the log, as a `voice` line, for the tests that read it.
    Fake,
}

impl Voice {
    pub fn name(&self) -> Option<String> {
        match self {
            Voice::Prism(speech) => speech.name(),
            Voice::Fake => Some(FAKE_VOICE.to_string()),
        }
    }

    /// The new backend's name when it changed (`Speech::refresh`); the fake voice never changes.
    pub fn refresh(&mut self) -> Option<Option<String>> {
        match self {
            Voice::Prism(speech) => speech.refresh(),
            Voice::Fake => None,
        }
    }

    pub fn say(&mut self, text: &str, interrupt: bool) -> Result<(), String> {
        match self {
            Voice::Prism(speech) => speech.say(text, interrupt),
            Voice::Fake => {
                app_log::write(LogKind::Voice, text);
                Ok(())
            }
        }
    }
}

pub struct Speech {
    prism: &'static Prism,
    backend: Option<Backend<'static>>,
    availability_changed: Arc<AtomicBool>,
}

impl Speech {
    pub fn new() -> Result<Self, String> {
        let availability_changed = Arc::new(AtomicBool::new(true));
        let flag = availability_changed.clone();
        let prism = Prism::builder()
            .on_availability(move |_, _, _| flag.store(true, Ordering::Release))
            .build()
            .map_err(|e| e.to_string())?;
        // A Backend borrows its Prism. One Prism lives as long as the process, so leaking it gives
        // backends that can be kept.
        let prism: &'static Prism = Box::leak(Box::new(prism));
        Ok(Speech {
            prism,
            backend: None,
            availability_changed,
        })
    }

    pub fn name(&self) -> Option<String> {
        self.backend.as_ref().map(Backend::name)
    }

    /// Chooses the best backend again if a reader appeared or quit since the last call. Returns
    /// the new backend's name (`None`: no backend) when it changed.
    pub fn refresh(&mut self) -> Option<Option<String>> {
        if !self.availability_changed.swap(false, Ordering::AcqRel) {
            return None;
        }
        let before = self.name();
        match self.prism.create_best() {
            Ok(best) if Some(best.name()) != before => self.backend = Some(best),
            Ok(_) => {}
            Err(_) => self.backend = None,
        }
        let after = self.name();
        (after != before).then_some(after)
    }

    /// Speaks and brailles `text`. A failure drops the backend, so the next refresh chooses again;
    /// it is never retried on another channel, which could make it heard twice.
    pub fn say(&mut self, text: &str, interrupt: bool) -> Result<(), String> {
        let Some(backend) = &self.backend else {
            return Err("no speech channel".into());
        };
        backend.output(text, interrupt).map_err(|e| {
            self.backend = None;
            self.availability_changed.store(true, Ordering::Release);
            e.to_string()
        })
    }
}
