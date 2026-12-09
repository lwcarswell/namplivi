//! The lines of `namplivi.log`: one entry per line, with its local time, its kind, and its text.

use std::fmt;

/// A local wall-clock time, as the platform gives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalTime {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

impl fmt::Display for LocalTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
            self.year, self.month, self.day, self.hour, self.minute, self.second
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogKind {
    /// A command was run.
    Command,
    /// An announcement entered the queue: its priority, then its text.
    Queued,
    /// Text handed to the speech channel: the voice that received it, then the text.
    Announcement,
    /// The same, at urgent priority: it passes ordinary announcements.
    UrgentAnnouncement,
    /// An announcement left the queue without being said: the reason, then its text.
    Dropped,
    /// A sentence the fake voice of `--fake-voice` received, apart from the delivery line so that
    /// no real delivery is mistaken for it.
    Voice,
    /// An event other than a command, an announcement or an error: start, channel change, audio
    /// device event. The journal-only entries are written under this kind.
    Event,
    /// A line that finds a run in the log whatever the setting: its start and version, a second
    /// copy sent back to the running one, the answer of an update search. It speaks to no ordinary
    /// user, so the Journal lists it only while the Detailed journal is on.
    Landmark,
    Error,
}

impl LogKind {
    pub const ALL: [LogKind; 9] = [
        LogKind::Command,
        LogKind::Queued,
        LogKind::Announcement,
        LogKind::UrgentAnnouncement,
        LogKind::Dropped,
        LogKind::Voice,
        LogKind::Event,
        LogKind::Landmark,
        LogKind::Error,
    ];

    /// Whether an entry of this kind, written apart from the Journal's events, goes to the log:
    /// an error or a landmark whatever the setting, any other kind only while the Detailed journal
    /// is on. An `Event` written apart is a diagnosis in English; the Journal's own events, in the
    /// user's language, are written whatever the setting.
    pub fn written(self, detailed: bool) -> bool {
        detailed || matches!(self, LogKind::Error | LogKind::Landmark)
    }

    /// Whether an entry of this kind written to the log is listed in the Journal too: an error
    /// whatever the setting, any other kind only while the Detailed journal is on.
    pub fn listed(self, detailed: bool) -> bool {
        detailed || self == LogKind::Error
    }

    /// Its fixed English word in the log.
    pub fn word(self) -> &'static str {
        match self {
            LogKind::Command => "command",
            LogKind::Queued => "queued",
            LogKind::Announcement => "announce",
            LogKind::UrgentAnnouncement => "urgent",
            LogKind::Dropped => "dropped",
            LogKind::Voice => "voice",
            LogKind::Event => "event",
            LogKind::Landmark => "landmark",
            LogKind::Error => "error",
        }
    }
}

/// One entry, ending with a newline. Line breaks inside `text` become ` / `, so an entry is
/// always one line.
pub fn line(time: LocalTime, kind: LogKind, text: &str) -> String {
    let text = text.replace("\r\n", " / ").replace(['\r', '\n'], " / ");
    format!("{time} {:<KIND_WIDTH$} {text}\n", kind.word())
}

/// The kind and the text of an entry `line` wrote, without its time; `None` for a line it did
/// not write.
pub fn entry(line: &str) -> Option<(LogKind, &str)> {
    let rest = line.get(TIME_WIDTH + 1..)?;
    let word = rest.get(..KIND_WIDTH)?.trim_end();
    let kind = LogKind::ALL.into_iter().find(|kind| kind.word() == word)?;
    Some((kind, rest.get(KIND_WIDTH + 1..)?.trim_end_matches('\n')))
}

/// The width of `LocalTime` as `line` writes it, `YYYY-MM-DD HH:MM:SS`.
const TIME_WIDTH: usize = 19;
/// The width `line` pads a kind's word to: the longest word's.
const KIND_WIDTH: usize = 8;

#[cfg(test)]
mod tests {
    use super::*;

    const TIME: LocalTime = LocalTime {
        year: 2026,
        month: 10,
        day: 28,
        hour: 9,
        minute: 5,
        second: 3,
    };

    #[test]
    fn an_entry_carries_its_time_its_kind_and_its_text_on_one_line() {
        assert_eq!(
            line(TIME, LogKind::Command, "Help"),
            "2026-10-28 09:05:03 command  Help\n"
        );
        assert_eq!(
            line(TIME, LogKind::Announcement, "Langue : français."),
            "2026-10-28 09:05:03 announce Langue : français.\n"
        );
        assert_eq!(
            line(TIME, LogKind::UrgentAnnouncement, "Sortie coupée."),
            "2026-10-28 09:05:03 urgent   Sortie coupée.\n"
        );
        assert_eq!(
            line(TIME, LogKind::Error, "a\r\nb\nc"),
            "2026-10-28 09:05:03 error    a / b / c\n"
        );
    }

    #[test]
    fn errors_and_landmarks_are_written_whatever_the_setting_and_only_errors_are_always_listed() {
        let sorted = |detailed: bool| -> Vec<(LogKind, bool, bool)> {
            LogKind::ALL
                .into_iter()
                .map(|kind| (kind, kind.written(detailed), kind.listed(detailed)))
                .collect()
        };
        assert_eq!(
            sorted(false),
            [
                (LogKind::Command, false, false),
                (LogKind::Queued, false, false),
                (LogKind::Announcement, false, false),
                (LogKind::UrgentAnnouncement, false, false),
                (LogKind::Dropped, false, false),
                (LogKind::Voice, false, false),
                (LogKind::Event, false, false),
                (LogKind::Landmark, true, false),
                (LogKind::Error, true, true),
            ]
        );
        assert!(
            sorted(true)
                .iter()
                .all(|&(_, written, listed)| written && listed)
        );
    }

    #[test]
    fn an_entry_reads_back_as_its_kind_and_its_text() {
        for kind in LogKind::ALL {
            assert!(kind.word().len() <= KIND_WIDTH, "{kind:?}");
            let written = line(TIME, kind, "[JAWS] Sortie coupée.");
            assert_eq!(
                entry(&written),
                Some((kind, "[JAWS] Sortie coupée.")),
                "{written:?}"
            );
        }
        assert_eq!(entry("panic before the log"), None);
    }
}
