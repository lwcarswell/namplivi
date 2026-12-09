//! The emergency mute's one chord, Ctrl+Shift+Space, in the window and from any application: it
//! cuts the local tab and every linked instance of the plugin, or brings the sound back to all of
//! them. Its delays keep the keyboard's repeat, or a second press in a panic, from bringing the
//! sound back.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// How long after its last press following a cut the chord only cuts.
pub const ONLY_CUTS_MS: u64 = 1_500;
/// How long after its last press following a restore the chord does nothing.
pub const DOES_NOTHING_MS: u64 = 300;

/// What one press of the chord does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    /// Cut the local tab and every linked instance, at once. `said`: the cut is announced. A
    /// press that only cuts what is cut already says nothing: the keyboard's repeat would have
    /// the cut said over and over, each one stopping the one before under the reader.
    Cut { said: bool },
    /// Bring the sound back to the local tab and to every linked instance.
    Restore,
    /// Nothing, and nothing said.
    Nothing,
}

/// What the chord's last press did, and when, in milliseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LastPress {
    Cut(u64),
    Restore(u64),
}

#[derive(Debug, Default)]
pub struct EmergencyMute {
    last: Option<LastPress>,
    /// The linked instances are cut, and an instance linked from now on starts cut. Shared with
    /// the channel's thread, which says it in the welcome of each instance that links.
    on: Arc<AtomicBool>,
}

impl EmergencyMute {
    /// Whether the emergency mute holds the linked instances cut.
    pub fn is_on(&self) -> bool {
        self.on.load(Ordering::Acquire)
    }

    /// The state itself, for a thread that reads it without the UI thread.
    pub fn shared(&self) -> Arc<AtomicBool> {
        self.on.clone()
    }

    fn set(&self, on: bool) {
        self.on.store(on, Ordering::Release);
    }

    /// The chord pressed at `now`, in milliseconds. `local_cut`: no sound passes in the local tab
    /// (`audio::Transport::is_cut`). Each press moves the delay it finds.
    pub fn press(&mut self, now: u64, local_cut: bool) -> Press {
        let since = |at: u64| now.saturating_sub(at);
        if let Some(LastPress::Restore(at)) = self.last
            && since(at) <= DOES_NOTHING_MS
        {
            self.last = Some(LastPress::Restore(now));
            return Press::Nothing;
        }
        let everything_cut = self.is_on() && local_cut;
        let only_cuts = matches!(self.last, Some(LastPress::Cut(at)) if since(at) <= ONLY_CUTS_MS);
        if everything_cut && !only_cuts {
            self.set(false);
            self.last = Some(LastPress::Restore(now));
            return Press::Restore;
        }
        self.set(true);
        self.last = Some(LastPress::Cut(now));
        Press::Cut {
            said: !everything_cut,
        }
    }

    /// F5 lifts the whole emergency mute, the linked instances with the local tab: `true` when it
    /// held them cut. The chord's next press cuts at once, whatever its delays.
    pub fn lift(&mut self) -> bool {
        self.last = None;
        let held = self.is_on();
        self.set(false);
        held
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: u64 = 10_000;
    /// The first moment past the delay that follows a cut.
    const RESTORED_AT: u64 = START + ONLY_CUTS_MS + 1;
    const SAID: Press = Press::Cut { said: true };
    const UNSAID: Press = Press::Cut { said: false };

    /// A cut by the chord at `START`, the local tab cut with it.
    fn cut() -> EmergencyMute {
        let mut key = EmergencyMute::default();
        assert_eq!(key.press(START, false), SAID);
        key
    }

    /// The chord that brought the sound back at `RESTORED_AT`.
    fn restored() -> EmergencyMute {
        let mut key = cut();
        assert_eq!(key.press(RESTORED_AT, true), Press::Restore);
        key
    }

    #[test]
    fn with_no_cut_in_place_it_cuts_and_says_so() {
        let mut key = EmergencyMute::default();
        assert!(!key.is_on());
        assert_eq!(key.press(START, false), SAID);
        assert!(key.is_on());
    }

    #[test]
    fn up_to_a_second_and_a_half_after_a_cut_it_only_cuts_again_unsaid() {
        let mut key = cut();
        assert_eq!(key.press(START + ONLY_CUTS_MS, true), UNSAID);
        assert!(key.is_on());
    }

    #[test]
    fn past_a_second_and_a_half_with_everything_cut_it_brings_the_sound_back() {
        let mut key = cut();
        assert_eq!(key.press(START + ONLY_CUTS_MS + 1, true), Press::Restore);
        assert!(!key.is_on());
    }

    /// F5 let the sound back into the local tab: past the delay, sound passes, so the chord cuts
    /// again and says so, rather than taking it for a cut to lift.
    #[test]
    fn past_the_delay_with_the_local_tab_resumed_it_cuts_and_says_so() {
        let mut key = cut();
        assert_eq!(key.press(START + 5_000, false), SAID);
        assert!(key.is_on());
        assert_eq!(
            key.press(START + 5_000 + ONLY_CUTS_MS + 1, true),
            Press::Restore
        );
    }

    /// Inside the delay too: what changes something is said.
    #[test]
    fn inside_the_delay_with_the_local_tab_resumed_it_cuts_and_says_so() {
        let mut key = cut();
        assert_eq!(key.press(START + 100, false), SAID);
    }

    #[test]
    fn up_to_three_tenths_after_a_restore_it_does_nothing() {
        let mut key = restored();
        assert_eq!(
            key.press(RESTORED_AT + DOES_NOTHING_MS, false),
            Press::Nothing
        );
        assert!(!key.is_on());
    }

    #[test]
    fn past_three_tenths_after_a_restore_it_cuts_and_says_so() {
        let mut key = restored();
        assert_eq!(key.press(RESTORED_AT + DOES_NOTHING_MS + 1, false), SAID);
        assert!(key.is_on());
    }

    /// The presses keep the delay running: the sound never comes back under a hammering finger.
    #[test]
    fn hammering_never_brings_the_sound_back() {
        let mut key = cut();
        for press in 1..=10 {
            assert_eq!(key.press(START + press * ONLY_CUTS_MS, true), UNSAID);
        }
        // A pause past the delay, counted from the last press, and it does.
        assert_eq!(
            key.press(START + 11 * ONLY_CUTS_MS + 1, true),
            Press::Restore
        );
    }

    /// The keyboard's repeat is a press every few milliseconds: said once, never restored.
    #[test]
    fn holding_the_key_cuts_says_it_once_and_never_brings_the_sound_back() {
        let mut key = EmergencyMute::default();
        assert_eq!(key.press(START, false), SAID);
        for repeat in 1..=200 {
            assert_eq!(key.press(START + repeat * 30, true), UNSAID);
        }
        assert!(key.is_on());
    }

    #[test]
    fn holding_the_key_after_a_restore_does_nothing_and_never_cuts() {
        let mut key = restored();
        for repeat in 1..=200 {
            assert_eq!(key.press(RESTORED_AT + repeat * 30, false), Press::Nothing);
        }
        assert!(!key.is_on());
        // Released, and past the delay from the last repeat: it cuts again.
        let last = RESTORED_AT + 200 * 30;
        assert_eq!(key.press(last + DOES_NOTHING_MS, false), Press::Nothing);
        assert_eq!(key.press(last + 2 * DOES_NOTHING_MS + 1, false), SAID);
    }

    /// F5 under the mute: everything is lifted, and the chord cuts again at its next press, even
    /// inside the delay that follows the cut.
    #[test]
    fn f5_lifts_the_mute_and_the_next_press_cuts_and_says_so() {
        let mut key = cut();
        let shared = key.shared();
        assert!(key.lift());
        assert!(!key.is_on());
        assert!(
            !shared.load(Ordering::Acquire),
            "the welcomes say it lifted"
        );
        assert_eq!(key.press(START + 100, false), SAID);
        assert!(shared.load(Ordering::Acquire));
    }

    #[test]
    fn f5_without_the_mute_lifts_nothing() {
        let mut key = EmergencyMute::default();
        assert!(!key.lift());
        assert!(!key.is_on());
    }
}
