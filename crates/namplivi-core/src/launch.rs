//! What the command line asks of one run, besides its language (`language`).

use std::path::{Path, PathBuf};

use crate::platform::Platform;

/// The value that follows `name` in `args`, as in `--data-dir <folder>`; `None` when `name` is
/// absent or last.
fn option_value<'a, S: AsRef<str>>(args: &'a [S], name: &str) -> Option<&'a str> {
    args.windows(2)
        .find(|pair| pair[0].as_ref() == name)
        .map(|pair| pair[1].as_ref())
}

/// The folder `--data-dir <folder>` names: where this run keeps its settings and its diagnostic
/// log, in place of the user's data folder. A test that runs the application gives each run its
/// own, so that parallel runs and the acceptance binary share neither. Absent from the menus and
/// the help.
pub fn command_line_data_dir<S: AsRef<str>>(args: &[S]) -> Option<&str> {
    option_value(args, "--data-dir")
}

/// The folder of the files the application manages alone: the one `--data-dir` names, otherwise
/// `Namplivi` in `local_data`, the user's local application data. Never beside the executable,
/// which an installation for the whole machine may not write to.
pub fn data_folder<S: AsRef<str>>(args: &[S], local_data: Option<&Path>) -> Option<PathBuf> {
    match command_line_data_dir(args) {
        Some(folder) => Some(PathBuf::from(folder)),
        None => local_data.map(|local| local.join("Namplivi")),
    }
}

/// The folder that stands in for the user's documents (`folders`): the one `--documents-dir`
/// names, otherwise `documents`, the system's. A test that runs the application gives each run its
/// own, so that no test writes in the user's documents. Absent from the menus and the help.
pub fn documents_folder<S: AsRef<str>>(args: &[S], documents: Option<&Path>) -> Option<PathBuf> {
    option_value(args, "--documents-dir")
        .map(PathBuf::from)
        .or_else(|| documents.map(Path::to_path_buf))
}

/// The files of a data folder (`data_folder`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataFiles {
    pub settings: PathBuf,
    /// The diagnostic log of the current run.
    pub log: PathBuf,
    /// The diagnostic log of the run before.
    pub previous_log: PathBuf,
    /// The user's agreements to try a model of unknown rate (`model::Consents`).
    pub consents: PathBuf,
    /// The unsaved changes kept as Namplivi left for an installation (`updates::rescue`).
    pub rescue: PathBuf,
}

impl DataFiles {
    pub fn in_folder(folder: &Path) -> DataFiles {
        DataFiles {
            settings: folder.join(crate::settings::FILE_NAME),
            log: folder.join("namplivi.log"),
            previous_log: folder.join("namplivi.previous.log"),
            consents: folder.join(crate::model::CONSENTS_FILE_NAME),
            rescue: folder.join(crate::updates::rescue::FILE_NAME),
        }
    }
}

/// Whether `--quit` is in `args`: the run opens no window. It asks the copy that runs on its
/// channel to close as its own Quit does, waits for that copy's process to end, and ends with one
/// of the `QUIT_` codes. The installer and the uninstaller run it; their script holds the same
/// codes, so they never change.
pub fn command_line_quit<S: AsRef<str>>(args: &[S]) -> bool {
    args.iter().any(|a| a.as_ref() == "--quit")
}

/// `--quit`: no copy runs on the channel any more, whether one ran or not.
pub const QUIT_DONE: i32 = 0;
/// `--quit`: the running copy could not be asked, or its process did not end.
pub const QUIT_FAILED: i32 = 1;
/// `--quit`: a dialog of the running copy waits for its user, and the copy stays as it is.
pub const QUIT_A_DIALOG_IS_OPEN: i32 = 2;
/// `--quit`: the running copy asked about its unsaved changes, and its user kept it open.
pub const QUIT_KEPT: i32 = 3;

/// The exit code of a run refused because the processor lacks AVX2 (`lacks_avx2`): apart from
/// every `QUIT_` code, so that whoever started the run can tell this refusal.
pub const REFUSED_WITHOUT_AVX2: i32 = 4;

/// Whether this run is refused for want of AVX2, which every C++ part of the engine is compiled
/// for under Windows: `detected`, the processor's own answer, or `--pretend-no-avx2` in `args`,
/// with which a test stands in for a processor without it, on either system. Absent from the
/// menus and the help. The Mac's engine needs no AVX2: there, only the stand-in refuses.
pub fn lacks_avx2<S: AsRef<str>>(platform: Platform, args: &[S], detected: bool) -> bool {
    let pretended = args.iter().any(|a| a.as_ref() == "--pretend-no-avx2");
    match platform {
        Platform::Windows => !detected || pretended,
        Platform::Mac => pretended,
    }
}

/// The refusal of a processor without AVX2, the same in the installer's own texts.
pub fn avx2_refusal() -> String {
    crate::text::t(
        "This processor does not support the AVX2 instructions Namplivi needs. Namplivi cannot run on this computer.",
    )
}

/// The mutex a run on the default channel holds for as long as it runs, in the user's session:
/// how the installer knows that Namplivi runs before it asks to close it. A run given its own
/// channel (`--channel`), as every test run is, holds none.
pub const INSTANCE_MUTEX: &str = r"Local\Namplivi";

/// Whether `--fake-voice` is in `args`: announcements then go to a fake voice, which writes each
/// sentence it receives to the log, instead of Prism. The queue and its filter stay those of a
/// real reader, and the interface sound stays off. The tests that run the application do it
/// this way: on a hidden desktop Prism finds no screen reader and would fall back to a system
/// voice, out loud. Absent from the menus and the help.
pub fn command_line_fake_voice<S: AsRef<str>>(args: &[S]) -> bool {
    args.iter().any(|a| a.as_ref() == "--fake-voice")
}

/// Whether `--detailed-journal` is in `args`: the run starts with the Detailed journal on,
/// whatever its settings keep, so that a test reads every technical entry in the log. Absent
/// from the menus and the help.
pub fn command_line_detailed_journal<S: AsRef<str>>(args: &[S]) -> bool {
    args.iter().any(|a| a.as_ref() == "--detailed-journal")
}

/// The file `--channel <file>` names: the channel's discovery file, in place of the one both the
/// application and the plugin find by default. A test that runs the application gives each run
/// its own.
pub fn command_line_channel<S: AsRef<str>>(args: &[S]) -> Option<&str> {
    option_value(args, "--channel")
}

/// Whether `--fake-browser` is in `args`: a page the application would open in the browser is
/// written to the log instead, as `browser <address>`. A test runs the application this way:
/// a page opened from a hidden desktop would come up on the user's. Absent from the menus and
/// the help.
pub fn command_line_fake_browser<S: AsRef<str>>(args: &[S]) -> bool {
    args.iter().any(|a| a.as_ref() == "--fake-browser")
}

/// Whether `--no-system-shortcut` is in `args`: the emergency mute is then not registered with
/// the system, and answers in the window only. A test runs the application this way, so that a
/// test copy does not hold Ctrl+Shift+Space while the user plays; one test
/// leaves it out, to quit with the chord registered.
pub fn command_line_no_system_shortcut<S: AsRef<str>>(args: &[S]) -> bool {
    args.iter().any(|a| a.as_ref() == "--no-system-shortcut")
}

/// The address `--tone3000 <url>` names: a server that stands in for TONE3000, which a test
/// runs. Taken only with `--channel`, whose run keeps a session of its own (`session_name`): the
/// user's session is never sent to another address. Absent from the menus and the help.
pub fn command_line_tone3000<S: AsRef<str>>(args: &[S]) -> Option<&str> {
    command_line_channel(args)?;
    option_value(args, "--tone3000")
}

/// The registry key, under `HKEY_CURRENT_USER`, that `--asio-list <key>` names: read in place of
/// the system's list of ASIO drivers, at launch and when F5 finds its driver absent. A test names
/// a key that does not exist, for a machine with no ASIO driver installed. The engine's own list,
/// in "Audio configuration…", stays the system's. Absent from the menus and the help.
pub fn command_line_asio_list<S: AsRef<str>>(args: &[S]) -> Option<&str> {
    option_value(args, "--asio-list")
}

/// Where a run looks for Namplivi's own updates (`updates`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateSource<'a> {
    /// The public repository's releases, through the platform's port.
    System,
    /// The simulated port, in the state its text gives (`updates::SimulatedUpdates::parse`).
    Simulated(&'a str),
    /// No port: the run looks for no update, and its command is unavailable.
    None,
}

/// Where this run looks for updates. `--simulated-updates <state>` gives a test the simulated
/// port. Otherwise the user's own copy, the one on the default channel, asks the releases, and a
/// run given its own channel (`--channel`), as every test run is, asks nothing, unless
/// `--system-updates` gives it the real port: a test that cuts the network off. Absent from
/// the menus and the help.
pub fn command_line_update_source<S: AsRef<str>>(args: &[S]) -> UpdateSource<'_> {
    if let Some(state) = option_value(args, "--simulated-updates") {
        return UpdateSource::Simulated(state);
    }
    if command_line_channel(args).is_none() || args.iter().any(|a| a.as_ref() == "--system-updates")
    {
        UpdateSource::System
    } else {
        UpdateSource::None
    }
}

/// The name of the TONE3000 session in the system's credential store. A run given its own channel
/// (`--channel`), as every test run is, keeps its own session: it never reads nor clears the
/// user's.
pub fn session_name(channel: Option<&str>) -> String {
    match channel {
        None => "Namplivi/TONE3000".to_string(),
        Some(file) => format!("Namplivi/TONE3000/{file}"),
    }
}

/// The second credential of the session `session`, which holds its refresh part.
pub fn refresh_name(session: &str) -> String {
    format!("{session}/refresh")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn windows_refuses_a_processor_without_avx2_and_the_mac_does_not() {
        let plain = ["namplivi"];
        assert!(lacks_avx2(Platform::Windows, &plain, false));
        assert!(!lacks_avx2(Platform::Windows, &plain, true));
        assert!(!lacks_avx2(Platform::Mac, &plain, false));
        assert!(!lacks_avx2(Platform::Mac, &plain, true));
    }

    #[test]
    fn the_test_stand_in_for_a_processor_without_avx2_refuses_on_both_systems() {
        let pretend = ["namplivi", "--pretend-no-avx2"];
        assert!(lacks_avx2(Platform::Windows, &pretend, true));
        assert!(lacks_avx2(Platform::Mac, &pretend, true));
    }

    #[test]
    fn the_settings_and_the_log_are_in_the_users_data_folder_unless_the_run_names_another() {
        let local = Path::new("D:/Profile/AppData/Local");
        let folder = data_folder(&["namplivi.exe", "--lang", "fr"], Some(local));
        let expected = Path::new("D:/Profile/AppData/Local/Namplivi");
        assert_eq!(folder.as_deref(), Some(expected));
        let files = DataFiles::in_folder(&folder.unwrap());
        assert_eq!(files.settings, expected.join("settings.txt"));
        assert_eq!(files.log, expected.join("namplivi.log"));
        assert_eq!(files.previous_log, expected.join("namplivi.previous.log"));
        assert_eq!(files.consents, expected.join("consents.txt"));
        assert_eq!(files.rescue, expected.join("rescue.json"));

        let run = Path::new("D:/runs/run-1");
        let args = [
            "namplivi.exe",
            "--data-dir",
            "D:/runs/run-1",
            "--lang",
            "fr",
        ];
        let folder = data_folder(&args, Some(local));
        assert_eq!(folder.as_deref(), Some(run));
        let files = DataFiles::in_folder(&folder.unwrap());
        assert_eq!(files.settings, run.join("settings.txt"));
        assert_eq!(files.log, run.join("namplivi.log"));
        assert_eq!(files.previous_log, run.join("namplivi.previous.log"));
        assert_eq!(files.consents, run.join("consents.txt"));

        // The option is enough without a local data folder; nothing else stands in for either.
        assert_eq!(data_folder(&args, None).as_deref(), Some(run));
        assert_eq!(data_folder(&["namplivi.exe"], None), None);
    }

    #[test]
    fn the_users_documents_unless_the_run_names_another_folder() {
        let documents = Path::new("D:/Profile/Documents");
        assert_eq!(
            documents_folder(&["namplivi.exe", "--lang", "fr"], Some(documents)).as_deref(),
            Some(documents)
        );
        let args = ["namplivi.exe", "--documents-dir", "D:/runs/run-1/Documents"];
        assert_eq!(
            documents_folder(&args, Some(documents)).as_deref(),
            Some(Path::new("D:/runs/run-1/Documents"))
        );
        assert_eq!(documents_folder(&["namplivi.exe"], None), None);
    }

    #[test]
    fn the_fake_voice_only_when_asked() {
        assert!(command_line_fake_voice(&[
            "namplivi.exe",
            "--lang",
            "fr",
            "--fake-voice"
        ]));
        assert!(!command_line_fake_voice(&["namplivi.exe", "--lang", "fr"]));
        assert!(!command_line_fake_voice::<&str>(&[]));
    }

    #[test]
    fn the_system_shortcut_is_registered_unless_asked_not_to() {
        assert!(command_line_no_system_shortcut(&[
            "namplivi.exe",
            "--fake-voice",
            "--no-system-shortcut"
        ]));
        assert!(!command_line_no_system_shortcut(&[
            "namplivi.exe",
            "--fake-voice"
        ]));
    }

    #[test]
    fn a_run_with_its_own_channel_keeps_its_own_tone3000_session() {
        assert_eq!(session_name(None), "Namplivi/TONE3000");
        let own_channel = session_name(Some("D:/runs/run-1/channel.json"));
        assert_ne!(own_channel, session_name(None));
        assert_ne!(
            own_channel,
            session_name(Some("D:/runs/run-2/channel.json"))
        );
        assert_eq!(command_line_tone3000(&["namplivi.exe"]), None);
    }

    #[test]
    fn a_stand_in_for_tone3000_is_reached_only_by_a_run_with_its_own_channel() {
        assert_eq!(
            command_line_tone3000(&[
                "namplivi.exe",
                "--channel",
                "D:/runs/run-1/channel.json",
                "--tone3000",
                "http://127.0.0.1:5000"
            ]),
            Some("http://127.0.0.1:5000")
        );
        // The user's own session is never sent elsewhere than to TONE3000.
        assert_eq!(
            command_line_tone3000(&["namplivi.exe", "--tone3000", "http://127.0.0.1:5000"]),
            None
        );
    }

    #[test]
    fn only_the_users_own_copy_asks_the_releases_unless_a_test_says_otherwise() {
        assert_eq!(
            command_line_update_source(&["namplivi.exe"]),
            UpdateSource::System
        );
        let own_channel = ["namplivi.exe", "--channel", "D:/runs/run-1/channel.json"];
        assert_eq!(command_line_update_source(&own_channel), UpdateSource::None);
        let real = [&own_channel[..], &["--system-updates"]].concat();
        assert_eq!(command_line_update_source(&real), UpdateSource::System);
        let simulated = [&own_channel[..], &["--simulated-updates", "newer=9.0.0"]].concat();
        assert_eq!(
            command_line_update_source(&simulated),
            UpdateSource::Simulated("newer=9.0.0")
        );
    }
}
