//! The interface's words. English is the source language: every string is written in English in
//! the code, inside `t()`, and each translation is a gettext catalogue,
//! `crates/namplivi-core/po/<lang>.po`, compiled by msgfmt and embedded in the executable
//! through patois. The catalogue checks, in `text/tests.rs`, fail when a string has no
//! translation, and `lexicon.rs` holds each language's forms of the pedalboard terms;
//! `scripts/po.py` fills the catalogues.

use std::sync::Mutex;

pub use patois::LanguageInfo;

use crate::announcements::Verbosity;
use crate::commands::{CommandId, Menu, Submenu};
use crate::platform::Platform;

// The translations of every string of the application.
patois::embed_domain!();

/// The gettext domain of every string of the application, whichever crate writes it.
pub const DOMAIN: &str = "namplivi-core";

/// Starts translating into `locale`, a code such as `"fr"` or `"fr_FR"`. Strings written in other
/// crates of the workspace find their translation here too. The application calls it once, at
/// start, before its first window, which also lifts the tests' locale guard (below): a test never
/// calls it, it takes its turn through [`with_locale`]. With the `wx` feature, wxWidgets' own
/// stock strings, such as the OK and Cancel buttons, take the same language.
pub fn init(locale: &str) {
    guard::application_started();
    #[cfg(feature = "wx")]
    wx::init(locale);
    set_locale(locale);
}

/// As [`init`], for a run that ends before wxWidgets starts: Namplivi's own strings only, which
/// leaves wxWidgets untouched before its entry.
pub fn init_without_wx(locale: &str) {
    guard::application_started();
    set_locale(locale);
}

/// Switches the running application to `locale`, wxWidgets' stock strings with it: every text read
/// from then on is in that language. What the windows already show is read again by their owner.
pub fn switch(locale: &str) {
    guard::assert_application();
    #[cfg(feature = "wx")]
    wx::init(locale);
    set_locale(locale);
}

/// wxWidgets' catalogues of the shipped languages, embedded by patois. They live here,
/// in the only module that names patois, because the macro embeds the languages under this
/// crate's `locale/` and finds the catalogues through the profile its build script gives.
#[cfg(feature = "wx")]
mod wx {
    patois::embed_wx_translations!();

    /// wxWidgets in `locale`. The manager first takes the system's language, by its own rule, then
    /// Namplivi's, which [`super::init`] sets again for Namplivi's strings right after.
    pub fn init(locale: &str) {
        let mut manager = patois::wx::WxTranslationManager::new(super::DOMAIN);
        manager.initialize(WxStdCatalogLoader);
        let codes: Vec<String> = super::languages().into_iter().map(|l| l.code).collect();
        let code = super::best_language(locale, &codes);
        manager.set_language(code.as_deref().unwrap_or("en"), WxStdCatalogLoader);
    }
}

fn set_locale(locale: &str) {
    patois::set_default_domain(DOMAIN);
    patois::set_locale(locale);
}

/// The translation of `msgid`, a string literal in English, in the language of the interface.
/// Every string of the workspace goes through here, never through `patois::t`, so that the locale
/// guard sees each read. Its argument is one plain literal: the template is extracted from the
/// calls by xgettext, which sees nothing else.
pub fn t(msgid: &str) -> String {
    guard::check();
    patois::t(msgid)
}

/// A text of the engine, `english` as the engine gives it, translated, with `values` in its
/// {0}, {1}…: the engine writes its reasons in English, and the catalogues translate them
/// beside the application's own strings. A text they lack, such as a driver's own words, stays
/// as it is. In a test build, a thread that does not hold the locale turn gets the English
/// instead of a panic: an engine error is read wherever a call fails, often outside any
/// [`with_locale`], and its English does not depend on the locale another test has set.
pub fn native(english: &str, values: &[String]) -> String {
    let pattern = if english.is_empty() || !guard::may_read() {
        english.to_string()
    } else {
        patois::t(english)
    };
    let values: Vec<&str> = values.iter().map(String::as_str).collect();
    fill(&pattern, &values)
}

/// The locale guard. patois keeps one locale for the whole process, and the tests of both crates
/// run on parallel threads of one process: a test that reads translated text while another one
/// has switched to French reads French, about once in fifty runs. So in a test build every read
/// through [`t`] panics at once unless its thread holds the locale turn, taken by [`with_locale`],
/// and a faulty test is red on every run. A test build is `cfg(test)` for this crate's own tests;
/// for `namplivi`'s, which compile this crate as a plain dependency, it is the `locale-guard`
/// feature its dev-dependency turns on. A release build has neither, so the guard is not
/// compiled. A debug executable built for a test may get the feature through Cargo's feature
/// unification: its [`init`] at start lifts the guard for the whole process, before any read.
/// Rejected: a written rule (it failed twice), a lock taken by every read (it would
/// hide a test that reads English while expecting whatever the last test left), a check of the
/// locale's value (a test may well read English while another holds English). Bypasses are
/// refused by a scan of the sources (`no_file_reaches_patois_around_the_locale_guard`): no file
/// but this one names patois, and only the application's `main.rs` calls [`init`].
#[cfg(any(test, feature = "locale-guard"))]
mod guard {
    use std::cell::Cell;
    use std::sync::atomic::{AtomicBool, Ordering};

    static APPLICATION: AtomicBool = AtomicBool::new(false);

    thread_local! {
        static TURN: Cell<bool> = const { Cell::new(false) };
    }

    pub fn application_started() {
        APPLICATION.store(true, Ordering::Relaxed);
    }

    pub fn hold_turn(held: bool) {
        TURN.set(held);
    }

    pub fn may_read() -> bool {
        APPLICATION.load(Ordering::Relaxed) || TURN.get()
    }

    /// A test switching the locale outside `with_locale` would change it under the tests beside it.
    pub fn assert_application() {
        assert!(
            APPLICATION.load(Ordering::Relaxed),
            "text::switch called before text::init: a test uses with_locale"
        );
    }

    pub fn check() {
        if !may_read() {
            panic!(
                "translated text read outside namplivi_core::text::with_locale: the locale is \
                 global to the process and a test running beside this one may switch it; read \
                 it inside with_locale(\"en\", || ...)"
            );
        }
    }
}

/// Outside a test build the guard does nothing and costs nothing.
#[cfg(not(any(test, feature = "locale-guard")))]
mod guard {
    pub fn application_started() {}
    pub fn hold_turn(_held: bool) {}
    pub fn may_read() -> bool {
        true
    }
    pub fn assert_application() {}
    pub fn check() {}
}

/// The languages the application speaks: English, then each catalogue it ships, by native name.
pub fn languages() -> Vec<LanguageInfo> {
    patois::LanguageManager::new(DOMAIN).available()
}

/// The name of the language `code` in that language: "Français", "English".
pub fn language_name(code: &str) -> String {
    patois::language_name(code).to_string()
}

/// The code of `available` that serves `wanted`, by patois's rule: the same code, case and
/// separator aside; otherwise the closest region of the same language, such as `pt_BR` for
/// `pt-PT`; otherwise none.
pub fn best_language(wanted: &str, available: &[String]) -> Option<String> {
    let available: Vec<LanguageInfo> = available
        .iter()
        .map(|code| LanguageInfo {
            code: code.clone(),
            name: code.clone(),
        })
        .collect();
    patois::best_available_language(wanted, &available)
}

pub fn command_label(id: CommandId) -> String {
    match id {
        CommandId::NewChain => t("&New chain"),
        CommandId::OpenProject => t("&Open a chain…"),
        CommandId::SaveProject => t("&Save the chain"),
        CommandId::SaveAs => t("Save &as…"),
        CommandId::BrowseTone3000 => t("&Browse TONE3000…"),
        CommandId::SignOutTone3000 => t("Sign out of &TONE3000"),
        CommandId::OpenModelsFolder => t("Open the &models folder"),
        CommandId::OpenImpulseResponsesFolder => t("Open the &impulse responses folder"),
        CommandId::Folders => t("&Folders…"),
        CommandId::Exit => t("E&xit"),
        CommandId::Add => t("&Add a block…"),
        CommandId::AddGain => t("Add a &boost…"),
        CommandId::AddDelay => t("Add a dela&y…"),
        CommandId::AddReverb => t("Add a re&verb…"),
        CommandId::AddCompressor => t("Add a c&ompressor…"),
        CommandId::AddNoiseGate => t("Add a &noise gate…"),
        CommandId::AddConvolution => t("Add a &convolution…"),
        CommandId::AddParallel => t("Add &in parallel…"),
        CommandId::MoveLeft => t("Move to previous &lane"),
        CommandId::MoveRight => t("Move to ne&xt lane"),
        CommandId::Rename => t("&Rename…"),
        CommandId::MoveUp => t("Move &up"),
        CommandId::MoveDown => t("Move &down"),
        CommandId::Duplicate => t("Du&plicate"),
        CommandId::Bypass => t("&Bypass / enable"),
        CommandId::Delete => t("De&lete"),
        CommandId::Undo => t("&Undo"),
        CommandId::Redo => t("R&edo"),
        CommandId::Copy => t("&Copy"),
        CommandId::Cut => t("Cu&t"),
        CommandId::Paste => t("Pa&ste"),
        CommandId::AudioSettings => t("Audio &configuration…"),
        CommandId::AudioToggle => t("Start &or stop audio"),
        CommandId::LoadModel => t("Choose the block's NAM &model…"),
        CommandId::ImpulseResponse => t("Choose an im&pulse response…"),
        CommandId::RemoveImpulseResponse => t("Remo&ve the impulse response"),
        CommandId::RemoveLoopModel => t("Remove the delay's l&oop model"),
        CommandId::LoadDelayPreset => t("Load a delay pre&set…"),
        CommandId::SaveDelayPreset => t("Save the delay as a pres&et…"),
        CommandId::OpenNamMeter => t("NAM &numeric meter…"),
        CommandId::CompactSettings => t("&Compact settings"),
        CommandId::PanLeft => t("Pan lef&t"),
        CommandId::PanRight => t("Pan &right"),
        CommandId::CentrePan => t("Centre p&an"),
        CommandId::EmergencyMute => t("&Emergency mute"),
        CommandId::AudioStatus => t("&Audio and model status…"),
        CommandId::Help => t("&Keyboard help"),
        CommandId::Palette => t("&Search palette…"),
        CommandId::Journal => t("&Journal"),
        CommandId::DetailedJournal => t("&Detailed journal"),
        CommandId::OpenLogFolder => t("Open the &log folder"),
        CommandId::CheckForUpdate => t("Check for &updates…"),
        CommandId::About => t("&About Namplivi"),
        CommandId::Manual => t("&Manual"),
        CommandId::NextTab => t("&Next tab"),
        CommandId::PreviousTab => t("&Previous tab"),
        CommandId::GoToTab(number) => fill(&t("Tab &{0}"), &[&number.to_string()]),
        CommandId::CloseTab => t("&Close tab"),
        CommandId::Verbosity(Verbosity::Minimal) => t("Announcements: &Minimal"),
        CommandId::Verbosity(Verbosity::Normal) => t("Announcements: &Normal"),
        // Each language is named in itself, so it is found whatever the interface speaks.
        CommandId::Language(index) => languages()
            .get(usize::from(index))
            .map(|l| l.name.clone())
            .unwrap_or_default(),
    }
}

/// A command's label in the menu bar. Inside its submenu, an announcement level goes by its short
/// name, the submenu's title saying the rest; the palette and the help, where it stands alone,
/// keep `command_label`.
pub fn menu_label(id: CommandId) -> String {
    match id {
        CommandId::Verbosity(Verbosity::Minimal) => t("&Minimal"),
        CommandId::Verbosity(Verbosity::Normal) => t("&Normal"),
        _ => command_label(id),
    }
}

/// The title of a menu of the menu bar, with its Alt letter.
pub fn menu_title(menu: Menu) -> String {
    match menu {
        Menu::File => t("&File"),
        Menu::Edit => t("&Edit"),
        // Its letter is not the chain's label's, which Alt reaches in the same window.
        Menu::Chain => t("Chai&n"),
        Menu::Block => t("&Block"),
        Menu::Audio => t("&Audio"),
        Menu::Tone3000 => t("&TONE3000"),
        Menu::View => t("&View"),
        Menu::Options => t("&Options"),
        Menu::Help => t("&Help"),
    }
}

/// The title of a submenu of the menu bar, with its Alt letter.
pub fn submenu_title(submenu: Submenu) -> String {
    match submenu {
        Submenu::Language => t("&Language"),
        Submenu::Verbosity => t("&Announcement level"),
    }
}

/// What the command does, in the words of `platform`, where the systems differ.
pub fn command_help(id: CommandId, platform: Platform) -> String {
    match id {
        CommandId::NewChain => t(
            "Empty the chain and forget its file name, after protecting unsaved changes. Audio keeps playing. For a plugin instance, empty that instance's chain; undo gives it back.",
        ),
        CommandId::OpenProject => t(
            "Open a saved chain, after protecting unsaved changes. The audio configuration does not change; audio that was playing goes on through the opened chain.",
        ),
        CommandId::SaveProject => t(
            "Save the chain: its blocks, their settings and the paths of their models and impulse responses. The audio configuration is not saved there. A .bak copy protects the previous save.",
        ),
        CommandId::SaveAs => t("Save to another file, with confirmation before overwriting."),
        CommandId::BrowseTone3000 => t(
            "Open the TONE3000 window: sign in to your TONE3000 account once, through your browser or with a code to type on tone3000.com/activate. Then browse your favorites, your downloads, the trending or new tones, or search TONE3000, by type and architecture. Enter on a tone shows its models: download those you check, models into your models folder, impulse responses into your impulse responses folder.",
        ),
        CommandId::SignOutTone3000 => t(
            "Forget the TONE3000 session kept on this computer. Signing in again is needed to reach your account.",
        ),
        CommandId::OpenModelsFolder => match platform {
            Platform::Windows => t(
                "Open the models folder in the Explorer: the tones of models downloaded from TONE3000 are there, one folder per tone.",
            ),
            Platform::Mac => t(
                "Open the models folder in the Finder: the tones of models downloaded from TONE3000 are there, one folder per tone.",
            ),
        },
        CommandId::OpenImpulseResponsesFolder => match platform {
            Platform::Windows => t(
                "Open the impulse responses folder in the Explorer: the tones of impulse responses downloaded from TONE3000 are there, one folder per tone.",
            ),
            Platform::Mac => t(
                "Open the impulse responses folder in the Finder: the tones of impulse responses downloaded from TONE3000 are there, one folder per tone.",
            ),
        },
        CommandId::Folders => t(
            "Choose the models folder and the impulse responses folder: the next downloads go there, and choosing a model or an impulse response starts there when nothing closer is known. Nothing already there is moved.",
        ),
        CommandId::Exit => t("Close Namplivi."),
        CommandId::Add => t(
            "Add a block after the selection or inside the selected lane. A dialog asks for its name.",
        ),
        CommandId::AddGain => t(
            "Add a boost after the selection or inside the selected lane: Clean raises the level, Treble cuts the lows, Middle raises the mids. A dialog asks for its name.",
        ),
        CommandId::AddDelay => t(
            "Add a standalone delay after the selection or inside the selected lane. A dialog asks for its name.",
        ),
        CommandId::AddReverb => t(
            "Add a standalone reverb after the selection or inside the selected lane. A dialog asks for its name.",
        ),
        CommandId::AddCompressor => t(
            "Add a compressor after the selection or inside the selected lane. Its type comes first. Pedal is set like a pedal: Sustain holds the notes longer at about the same level, Slow attack lets the pick through. Studio is set by threshold, ratio, times, output gain and mix, or by a preset. In Studio, ratio R means R to 1: at steady state, R additional dB above the threshold produce 1 additional dB at the output. In stereo, the greater absolute level of the two channels drives detection; the same attenuation is applied to both. Times follow the JUCE convention: after a sudden rise to a constant level, the envelope has covered about 99.813% of the change at the displayed time. The 63.2% time constant is the displayed time divided by 2π. Studio is not a limiter and does not compensate level automatically; output gain is manual. A dialog asks for its name.",
        ),
        CommandId::AddNoiseGate => t(
            "Add a noise gate after the selection or inside the selected lane: it silences what is played under its threshold. A dialog asks for its name.",
        ),
        CommandId::AddConvolution => t(
            "Choose an impulse response WAV file and add a convolution block after the selection or inside the selected lane, named after the file. It mixes the response with the original sound: a cabinet, a room, a spring or a plate.",
        ),
        CommandId::AddParallel => t(
            "Add a block in a new parallel lane, around the selected block or in the selected parallel section. A dialog asks for its name.",
        ),
        CommandId::MoveLeft => t(
            "Move the selected block to the end of the previous lane. A lane left empty goes, and a section left with one plain lane gives its blocks back to the chain, in the same undo step.",
        ),
        CommandId::MoveRight => t(
            "Move the selected block to the end of the next lane. A lane left empty goes, and a section left with one plain lane gives its blocks back to the chain, in the same undo step.",
        ),
        CommandId::Rename => t("Rename the selection with a name distinct from its siblings."),
        CommandId::MoveUp => {
            t("Move the selection before its previous sibling, keeping its identity and its name.")
        }
        CommandId::MoveDown => {
            t("Move the selection after its next sibling, keeping its identity and its name.")
        }
        CommandId::Duplicate => t(
            "Create a distinct copy right after the selection. A name its siblings already have gets a number.",
        ),
        CommandId::Bypass => {
            t("Toggle between active and bypassed. The check box of the block tells its state.")
        }
        CommandId::Delete => t(
            "Delete the selection. The focus goes to the next sibling, otherwise the previous one, otherwise the parent.",
        ),
        CommandId::Undo => t("Undo the last change to the chain."),
        CommandId::Redo => t("Redo the last undone change."),
        CommandId::Copy => t("Copy the selection to the internal clipboard of the chain."),
        CommandId::Cut => {
            t("Copy the selection to the internal clipboard, then delete it. Undo is available.")
        }
        CommandId::Paste => t(
            "Paste a copy of the internal clipboard after the selection or inside the selected lane.",
        ),
        CommandId::AudioSettings => t(
            "Choose devices, channels, sample rate and requested period. Applying stops audio; start it explicitly afterwards.",
        ),
        CommandId::AudioToggle => t(
            "One key for sound: starts audio when stopped, resumes sound after the output was muted, stops audio while it runs.",
        ),
        CommandId::LoadModel => t(
            "Browse a folder of NAM models and its subfolders, search names, folders and metadata, and set a file on the selected block; on a delay, every repeat passes through it. Agreement is asked if its sample rate is unknown.",
        ),
        CommandId::RemoveLoopModel => t(
            "Take the loop model off the selected delay: its repeats no longer pass through a NAM model. Undo puts it back.",
        ),
        CommandId::LoadDelayPreset => t(
            "Choose a preset you saved and set it on the selected delay: its settings, its tempo sync and its loop model. Undo puts the delay back as it was.",
        ),
        CommandId::SaveDelayPreset => t(
            "Keep the selected delay's settings and loop model as a preset, by name, to set them on any delay later.",
        ),
        CommandId::ImpulseResponse => t(
            "Choose the impulse response WAV file of the selected NAM or convolution block, checked before it is set. It replaces the block's response if it has one; undo puts that one back.",
        ),
        CommandId::RemoveImpulseResponse => t(
            "Take the impulse response off the selected NAM block; undo puts it back. A convolution block keeps its file.",
        ),
        CommandId::PanLeft => fill(
            &t(
                "Move the pan of the selected lane, or of the lane that holds the selected block, by {0} to the left. The focus stays where it is.",
            ),
            &[&crate::parameters::pan_step_text()],
        ),
        CommandId::PanRight => fill(
            &t(
                "Move the pan of the selected lane, or of the lane that holds the selected block, by {0} to the right. The focus stays where it is.",
            ),
            &[&crate::parameters::pan_step_text()],
        ),
        CommandId::CentrePan => t(
            "Put the pan of the selected lane, or of the lane that holds the selected block, back in the centre. The focus stays where it is.",
        ),
        CommandId::OpenNamMeter => t(
            "Open the descriptive meter of the selected NAM block, in a window that leaves the main window usable. From the meter, the same command goes back to the main window, and from there to the meter again. Measurements are read on demand, never spoken continuously.",
        ),
        CommandId::CompactSettings => t(
            "Show the selected element's settings in one control instead of one field each, everywhere in the application, or go back to the fields. Tab from the chain reaches the control; Left and Right choose the setting; Up and Down change it by a small step, Page Up and Page Down by a large one, Home and End go to its limits; Enter on a value opens a field to type it. Escape goes back to the block.",
        ),
        CommandId::AudioStatus => match platform {
            Platform::Windows => t(
                "View the driver, the effective sample rate and period, the total reported latency, levels, load and faults, along with the selected model. Measurements are not read continuously.",
            ),
            Platform::Mac => t(
                "View the audio devices, the effective sample rate and period, the total reported latency, levels, load and faults, along with the selected model. Measurements are not read continuously.",
            ),
        },
        CommandId::EmergencyMute => t(
            "Mute at once, with no fade, the local tab and every instance of the plugin linked to Namplivi, from Namplivi or from any application. Used again within a second and a half of the last time, it can only mute. After that, it brings the sound back. For three tenths of a second after the sound comes back, it does nothing. Holding it down counts as using it again and again. F5 also brings the sound back, to the local tab and to every linked instance.",
        ),
        CommandId::Help => t(
            "Show the keys and the commands available where you are. The text can be selected and copied.",
        ),
        CommandId::Manual => t(
            "Open Namplivi's manual in your web browser: how to build a chain, load models and impulse responses, use the plugin, and every shortcut.",
        ),
        CommandId::Language(_) => {
            t("Switch the interface to this language at once. The next starts keep it.")
        }
        CommandId::Palette => t(
            "Search for a command, a block, a setting of the selected block or a help. The search ignores case and accents and requires every word.",
        ),
        CommandId::Journal => t(
            "Open the journal of this session in its own window, on its newest event. Enter opens an event; Escape closes the window and comes back where you were.",
        ),
        CommandId::DetailedJournal => t(
            "Also write the technical entries to the journal and to the diagnostic log: commands, the announcement queue, lost announcements, the voice and the exchanges with the engine. Off, both keep what concerns you and the errors.",
        ),
        CommandId::CheckForUpdate => t(
            "Ask whether a later version of Namplivi is published. If so, its notes are shown and Namplivi asks whether to install it: Yes downloads it, verifies its signature, closes Namplivi, installs it and starts it again.",
        ),
        CommandId::About => t(
            "Show the version, the licence, where the source code is and the components built into Namplivi, each with its licence. Escape closes.",
        ),
        CommandId::OpenLogFolder => match platform {
            Platform::Windows => t(
                "Open the folder of the diagnostic log in the Explorer, the log selected, to send it with a bug report.",
            ),
            Platform::Mac => t(
                "Open the folder of the diagnostic log in the Finder, the log selected, to send it with a bug report.",
            ),
        },
        CommandId::NextTab => t(
            "Go to the next tab, the first after the last. Only its name is announced, and the focus returns where it was in that tab.",
        ),
        CommandId::PreviousTab => t(
            "Go to the previous tab, the last before the first. Only its name is announced, and the focus returns where it was in that tab.",
        ),
        CommandId::GoToTab(_) => t("Go to the tab at this place, counted from the first."),
        CommandId::CloseTab => {
            t("Close the current tab. The local tab, the first, does not close.")
        }
        CommandId::Verbosity(Verbosity::Minimal) => {
            t("Announce only the essentials. The journal keeps everything.")
        }
        CommandId::Verbosity(Verbosity::Normal) => t("Announce every result."),
    }
}

/// An I/O error's words for the user: without the "(os error N)" the standard library appends,
/// which only the log needs, and closed by a full stop so that the next sentence stands apart.
pub(crate) fn system_words(error: &str) -> String {
    let words = match error.rfind(" (os error ") {
        Some(at) if error.ends_with(')') => &error[..at],
        _ => error,
    }
    .trim_end();
    if words.ends_with(['.', '!', '?', '。']) {
        words.to_string()
    } else {
        format!("{words}.")
    }
}

// In a file of its own, which the build script includes too.
mod fill;
pub use fill::fill;

/// A menu label without its mnemonic marks, as the help and the announcements say it.
pub fn plain(label: &str) -> String {
    label
        .replace("&&", "\u{0}")
        .replace('&', "")
        .replace('\u{0}', "&")
}

static LOCALE_LOCK: Mutex<()> = Mutex::new(());

/// Runs `f` with the interface in `locale`, then back in English, even if `f` panics. The locale is
/// global to the process, so tests that read translated strings, in either crate, take turns
/// through here.
pub fn with_locale<R>(locale: &str, f: impl FnOnce() -> R) -> R {
    struct BackToEnglish;
    impl Drop for BackToEnglish {
        fn drop(&mut self) {
            set_locale("en");
            guard::hold_turn(false);
        }
    }
    let _turn = LOCALE_LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let _restore = BackToEnglish;
    guard::hold_turn(true);
    set_locale(locale);
    f()
}

#[cfg(test)]
mod tests;
