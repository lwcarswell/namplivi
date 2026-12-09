//! The on-screen journal: the list of the last events, kept in step with the announcement
//! policy's journal without moving the user's selection. Distinct from `namplivi.log`: it
//! lives as long as the window, and the list itself is not saved.

use std::collections::VecDeque;

use crate::text::t;

use crate::announcements::{JournalEntry, Priority};
use crate::log::LogKind;
use crate::settings::Settings;

/// The Detailed journal's key in the settings file.
const DETAILED_SETTING: &str = "detailed_journal";

/// Whether the settings keep the Detailed journal on: off unless they say so.
pub fn detailed(settings: &Settings) -> bool {
    settings.value(DETAILED_SETTING) == Some("on")
}

pub fn set_detailed(settings: &mut Settings, on: bool) {
    settings.set_value(DETAILED_SETTING, if on { "on" } else { "off" });
}

/// The answer to the Detailed journal's command.
pub fn detailed_answer(on: bool) -> String {
    if on {
        t("Detailed journal on.")
    } else {
        t("Detailed journal off.")
    }
}

/// A technical entry or an error as the Journal lists it: the fixed word of its kind, as the log
/// writes it, then its text.
pub fn technical_text(kind: LogKind, text: &str) -> String {
    format!("{} {text}", kind.word())
}

/// An entry as the list shows it: its number, its local time, "Priority" for an urgent event,
/// then its text. The number tells two entries apart once the oldest are evicted.
pub fn entry_text(entry: &JournalEntry) -> String {
    let time = entry.time;
    let mut text = format!(
        "{} — {:02}:{:02}:{:02} — ",
        entry.sequence, time.hour, time.minute, time.second
    );
    if entry.event.priority == Priority::Urgent {
        text.push_str(&t("Priority"));
        text.push_str(" — ");
    }
    text.push_str(&entry.event.text);
    text
}

/// One change to apply to the list control, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    RemoveFirst,
    Append(String),
    Select(usize),
}

/// The sequences of the entries the list shows, in list order.
#[derive(Debug, Default)]
pub struct JournalView {
    sequences: VecDeque<u64>,
}

impl JournalView {
    /// The changes that bring the list in step with `journal`, the policy's entries oldest
    /// first. `selected` is the list's selection: the entry it designates stays selected; if it
    /// was evicted, the oldest entry is; with no selection, the newest.
    pub fn synchronize<'a>(
        &mut self,
        journal: impl IntoIterator<Item = &'a JournalEntry>,
        selected: Option<usize>,
        format: impl Fn(&JournalEntry) -> String,
    ) -> Vec<Change> {
        let journal: Vec<&JournalEntry> = journal.into_iter().collect();
        let kept = selected.and_then(|index| self.sequence_at(index));
        let mut changes = Vec::new();
        while let Some(&first) = self.sequences.front() {
            if journal.first().is_some_and(|e| e.sequence <= first) {
                break;
            }
            self.sequences.pop_front();
            changes.push(Change::RemoveFirst);
        }
        for entry in journal {
            if self
                .sequences
                .back()
                .is_none_or(|&last| entry.sequence > last)
            {
                self.sequences.push_back(entry.sequence);
                changes.push(Change::Append(format(entry)));
            }
        }
        let target = match kept {
            Some(sequence) => self
                .sequences
                .iter()
                .position(|&s| s == sequence)
                .or(Some(0)),
            None => self.sequences.len().checked_sub(1),
        };
        if let Some(target) = target.filter(|_| !self.sequences.is_empty())
            && (!changes.is_empty() || selected != Some(target))
        {
            changes.push(Change::Select(target));
        }
        changes
    }

    pub fn sequence_at(&self, index: usize) -> Option<u64> {
        self.sequences.get(index).copied()
    }

    pub fn len(&self) -> usize {
        self.sequences.len()
    }

    pub fn is_empty(&self) -> bool {
        self.sequences.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::announcements::{Announcement, AnnouncementPolicy, Event, EventKey, Priority};
    use crate::log::{LocalTime, LogKind};
    use crate::text::with_locale;

    const T0: LocalTime = LocalTime {
        year: 2026,
        month: 10,
        day: 28,
        hour: 9,
        minute: 5,
        second: 3,
    };

    fn publish(policy: &mut AnnouncementPolicy, texts: &[&str]) {
        for text in texts {
            policy.publish(Event::journal_only(EventKey::JOURNAL, text), 0, T0);
        }
    }

    fn text(entry: &JournalEntry) -> String {
        entry.event.text.clone()
    }

    fn append(text: &str) -> Change {
        Change::Append(text.into())
    }

    #[test]
    fn the_first_synchronization_shows_every_entry_and_selects_the_newest() {
        let mut policy = AnnouncementPolicy::default();
        publish(&mut policy, &["A", "B"]);
        let mut view = JournalView::default();
        assert_eq!(
            view.synchronize(policy.journal(), None, text),
            [append("A"), append("B"), Change::Select(1)]
        );
        assert_eq!(view.synchronize(policy.journal(), Some(1), text), []);
    }

    #[test]
    fn an_addition_does_not_move_the_selection() {
        let mut policy = AnnouncementPolicy::default();
        publish(&mut policy, &["A", "B"]);
        let mut view = JournalView::default();
        view.synchronize(policy.journal(), None, text);
        publish(&mut policy, &["C"]);
        assert_eq!(
            view.synchronize(policy.journal(), Some(0), text),
            [append("C"), Change::Select(0)]
        );
        assert_eq!(view.len(), 3);
    }

    #[test]
    fn an_eviction_keeps_the_selected_entry_selected() {
        let mut policy = AnnouncementPolicy::default();
        let texts: Vec<String> = (1..=500).map(|i| i.to_string()).collect();
        let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
        publish(&mut policy, &texts);
        let mut view = JournalView::default();
        view.synchronize(policy.journal(), None, text);
        assert_eq!(view.sequence_at(10), Some(11));
        publish(&mut policy, &["501", "502"]);
        let changes = view.synchronize(policy.journal(), Some(10), text);
        assert_eq!(
            changes,
            [
                Change::RemoveFirst,
                Change::RemoveFirst,
                append("501"),
                append("502"),
                Change::Select(8)
            ]
        );
        assert_eq!(view.sequence_at(8), Some(11), "the same entry");
        assert_eq!(view.len(), 500);
    }

    #[test]
    fn when_the_selected_entry_is_evicted_the_oldest_one_is_selected() {
        let mut policy = AnnouncementPolicy::default();
        let texts: Vec<String> = (1..=500).map(|i| i.to_string()).collect();
        let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
        publish(&mut policy, &texts);
        let mut view = JournalView::default();
        view.synchronize(policy.journal(), None, text);
        publish(&mut policy, &["501"]);
        let changes = view.synchronize(policy.journal(), Some(0), text);
        assert_eq!(
            changes,
            [Change::RemoveFirst, append("501"), Change::Select(0)]
        );
        assert_eq!(view.sequence_at(0), Some(2));
    }

    #[test]
    fn an_entry_reads_number_time_priority_then_text() {
        let mut policy = AnnouncementPolicy::default();
        publish(&mut policy, &["Démarré."]);
        policy.publish(
            Event::spoken(Announcement::EmergencyMute, "Son coupé.", Priority::Urgent),
            0,
            LocalTime { hour: 14, ..T0 },
        );
        let lines: Vec<String> = with_locale("fr", || policy.journal().map(entry_text).collect());
        assert_eq!(
            lines,
            [
                "1 — 09:05:03 — Démarré.",
                "2 — 14:05:03 — Prioritaire — Son coupé."
            ]
        );
    }

    #[test]
    fn the_detailed_journal_is_off_until_the_settings_keep_it_on() {
        use crate::settings::Settings;
        assert!(!detailed(&Settings::parse("")));
        assert!(!detailed(&Settings::parse("detailed_journal=off\n")));
        let mut settings = Settings::parse("language=fr\n");
        set_detailed(&mut settings, true);
        assert_eq!(settings.to_text(), "language=fr\ndetailed_journal=on\n");
        assert!(detailed(&Settings::parse(&settings.to_text())));
        set_detailed(&mut settings, false);
        assert!(!detailed(&settings));
    }

    #[test]
    fn the_detailed_journal_is_said_in_the_users_language() {
        with_locale("fr", || {
            assert_eq!(detailed_answer(true), "Journal détaillé activé.");
            assert_eq!(detailed_answer(false), "Journal détaillé désactivé.");
        });
    }

    #[test]
    fn a_technical_entry_reads_as_its_kind_then_its_text() {
        assert_eq!(
            technical_text(LogKind::Command, "Journal"),
            "command Journal"
        );
        assert_eq!(
            technical_text(LogKind::Queued, "[ordinary] Langue : English."),
            "queued [ordinary] Langue : English."
        );
    }

    #[test]
    fn an_empty_journal_selects_nothing() {
        let policy = AnnouncementPolicy::default();
        let mut view = JournalView::default();
        assert_eq!(view.synchronize(policy.journal(), None, text), []);
        assert!(view.is_empty());
    }
}
