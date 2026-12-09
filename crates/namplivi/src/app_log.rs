//! `namplivi.log`, in the data folder: the Journal's events, the errors and the landmarks, and,
//! while the Detailed journal is on, the technical entries: commands run, the announcements' queue, the
//! voice, the engine. The previous run's log is kept as `namplivi.previous.log`. A GUI executable
//! has no console, so this is where its diagnostics go.

use std::collections::VecDeque;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use namplivi_core::announcements::JOURNAL_CAPACITY;
use namplivi_core::launch::DataFiles;
use namplivi_core::log::{LocalTime, LogKind, line};
use wxdragon::datetime::DateTime;

static LOG: Mutex<Option<File>> = Mutex::new(None);

/// Whether the log of the data folder belongs to a copy that still runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    /// No other copy runs on it: the log starts afresh, the last one kept as the previous log.
    ThisRun,
    /// Another copy runs and writes it: it is neither renamed nor emptied, only added to.
    AnotherCopy,
}

/// Opens the log of `files` and routes panics to it. Every copy appends, so that the lines a
/// second copy adds to the log of the one running are never written over by it.
pub fn open(files: &DataFiles, owner: Owner) -> Result<(), String> {
    if let Some(folder) = files.log.parent() {
        fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    }
    if owner == Owner::ThisRun && files.log.exists() {
        let _ = fs::rename(&files.log, &files.previous_log);
    }
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&files.log)
        .map_err(|e| format!("{}: {e}", files.log.display()))?;
    *LOG.lock().unwrap_or_else(|p| p.into_inner()) = Some(file);
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        write(LogKind::Error, &format!("panic: {info}"));
        default_hook(info);
    }));
    Ok(())
}

/// Whether the Detailed journal is on: technical entries are then written and listed too.
static DETAILED: AtomicBool = AtomicBool::new(false);

/// The entries written since the Journal last took them (`take_for_journal`), at most
/// `JOURNAL_CAPACITY`: what the Journal would drop anyway is not kept.
static FOR_JOURNAL: Mutex<VecDeque<Written>> = Mutex::new(VecDeque::new());

/// An entry written to the log, to be listed in the Journal.
pub struct Written {
    pub time: LocalTime,
    pub kind: LogKind,
    pub text: String,
}

pub fn set_detailed(on: bool) {
    DETAILED.store(on, Ordering::SeqCst);
}

pub fn detailed() -> bool {
    DETAILED.load(Ordering::SeqCst)
}

/// An entry written apart from the Journal's events. Its kind decides, with the Detailed journal,
/// whether the log takes it and whether the Journal lists it (`LogKind::written`,
/// `LogKind::listed`).
pub fn write(kind: LogKind, text: &str) {
    let detailed = detailed();
    if !kind.written(detailed) {
        return;
    }
    let time = local_now();
    append(&line(time, kind, text));
    if !kind.listed(detailed) {
        return;
    }
    let mut waiting = FOR_JOURNAL.lock().unwrap_or_else(|p| p.into_inner());
    if waiting.len() >= JOURNAL_CAPACITY {
        waiting.pop_front();
    }
    waiting.push_back(Written {
        time,
        kind,
        text: text.to_string(),
    });
}

/// One of the Journal's own events, in the user's language: written whatever the setting. The
/// Journal holds it already.
pub fn event(text: &str) {
    append(&line(local_now(), LogKind::Event, text));
}

/// The entries written since the last call, oldest first, for the Journal to list.
pub fn take_for_journal() -> Vec<Written> {
    FOR_JOURNAL
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .drain(..)
        .collect()
}

fn append(entry: &str) {
    let mut log = LOG.lock().unwrap_or_else(|p| p.into_inner());
    match log.as_mut() {
        Some(file) => {
            let _ = file.write_all(entry.as_bytes());
            let _ = file.flush();
        }
        None => eprint!("{entry}"),
    }
}

/// The local wall-clock time, as the log and the journal write it.
pub fn local_now() -> LocalTime {
    let now = DateTime::now();
    LocalTime {
        year: now.year(),
        month: u32::from(now.month()),
        day: u32::try_from(now.day()).unwrap_or_default(),
        hour: u32::try_from(now.hour()).unwrap_or_default(),
        minute: u32::try_from(now.minute()).unwrap_or_default(),
        second: u32::try_from(now.second()).unwrap_or_default(),
    }
}
