//! Namplivi: a guitar pedalboard built on Neural Amp Modeler, driven from the keyboard
//! with a screen reader.
#![cfg_attr(not(test), windows_subsystem = "windows")]

mod add_dialog;
mod app_log;
mod audio_dialog;
mod chain_tree;
mod compact_row;
mod engine;
mod engine_dll;
mod file_browser;
mod folders_dialog;
mod help_keys;
mod ir_file;
mod journal_window;
#[cfg(test)]
mod mnemonics;
mod nam_file;
mod nam_meter;
mod palette_dialog;
mod parameter_pane;
mod platform;
mod relabel;
mod speech;
mod tone3000_dialog;
mod tuner_dialog;
mod window;

use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Mutex;

use namplivi_core::channel::discovery_path;
use namplivi_core::commands::CommandId;
use namplivi_core::journal;
use namplivi_core::language::{choose, command_line_language};
use namplivi_core::launch::{
    DataFiles, INSTANCE_MUTEX, REFUSED_WITHOUT_AVX2, UpdateSource, avx2_refusal,
    command_line_asio_list, command_line_channel, command_line_detailed_journal,
    command_line_fake_browser, command_line_fake_voice, command_line_no_system_shortcut,
    command_line_quit, command_line_tone3000, command_line_update_source, data_folder,
    documents_folder, lacks_avx2, session_name,
};
use namplivi_core::log::LogKind;
use namplivi_core::model::Consents;
use namplivi_core::settings::Settings;
use namplivi_core::text;
use namplivi_core::updates::{SimulatedUpdates, UpdatePort};
use wxdragon::prelude::*;

use window::{MainWindow, Startup};

thread_local! {
    // Holds the window on the UI thread from its opening until its frame closes
    // (`release_window`), never until the thread's own end, which comes after wxWidgets is gone.
    static WINDOW: RefCell<Option<Rc<MainWindow>>> = const { RefCell::new(None) };
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let folder = data_folder(&args, platform::local_data_folder().as_deref());
    let files = folder.as_deref().map(DataFiles::in_folder);
    let channel = command_line_channel(&args)
        .map(PathBuf::from)
        .or_else(|| platform::local_data_folder().map(|folder| discovery_path(&folder)));
    if command_line_quit(&args) {
        let code = channel
            .as_ref()
            .map_or(namplivi_core::launch::QUIT_DONE, |path| {
                engine::remote::ask_running_to_quit(path)
            });
        std::process::exit(code);
    }
    // The application opens once on the machine: a copy already running comes to the front. It is
    // asked before the log opens, so that a second copy leaves the running one's log in place.
    let shown = channel
        .as_ref()
        .is_some_and(|path| engine::remote::ask_running_to_show(path));
    let settings_path = files.as_ref().map(|files| files.settings.clone());
    let settings = settings_path
        .as_ref()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .map(|text| Settings::parse(&text))
        .unwrap_or_default();
    // Before the first entry: a technical one is written only while the Detailed journal is on.
    let detailed = journal::detailed(&settings) || command_line_detailed_journal(&args);
    app_log::set_detailed(detailed);
    if let Some(files) = &files {
        let owner = if shown {
            app_log::Owner::AnotherCopy
        } else {
            app_log::Owner::ThisRun
        };
        if let Err(error) = app_log::open(files, owner) {
            eprintln!("namplivi.log: {error}");
        }
    }
    app_log::write(
        LogKind::Landmark,
        &format!(
            "start, version {}: {}",
            env!("CARGO_PKG_VERSION"),
            args.join(" ")
        ),
    );
    let system = platform::system_languages();
    let spoken: Vec<String> = text::languages().into_iter().map(|l| l.code).collect();
    let language = {
        let spoken: Vec<&str> = spoken.iter().map(String::as_str).collect();
        let wanted: Vec<Option<&str>> =
            [command_line_language(&args), settings.language.as_deref()]
                .into_iter()
                .chain(system.iter().map(|code| Some(code.as_str())))
                .collect();
        choose(&wanted, &spoken)
    };
    // Before anything loads the engine, whose C++ is compiled for AVX2 under Windows: this code
    // is not.
    if lacks_avx2(platform::current(), &args, avx2_detected()) {
        app_log::write(
            LogKind::Error,
            "refused: this processor does not support AVX2, which the engine needs",
        );
        text::init_without_wx(&language);
        platform::show_refusal(&avx2_refusal());
        std::process::exit(REFUSED_WITHOUT_AVX2);
    }
    if shown && let Some(path) = &channel {
        app_log::write(
            LogKind::Landmark,
            &format!(
                "another copy runs ({}): brought to the front",
                path.display()
            ),
        );
        return;
    }
    if command_line_channel(&args).is_none() {
        platform::hold_mutex_for_the_run(INSTANCE_MUTEX);
    }
    // Before the engine is loaded: NAM Core writes its loader's warnings there.
    if let Err(error) = platform::capture_crt_stderr(|line| {
        app_log::write(LogKind::Event, &format!("NAM loader: {line}"));
    }) {
        app_log::write(
            LogKind::Error,
            &format!("standard error not captured: {error}"),
        );
    }
    let result = wxdragon::main(move |_| {
        let consents_path = files.as_ref().map(|files| files.consents.clone());
        let consents = consents_path
            .as_ref()
            .map(|path| {
                Consents::read(path).unwrap_or_else(|reason| {
                    app_log::write(
                        LogKind::Error,
                        &format!("model rate agreements ignored: {reason}"),
                    );
                    Consents::default()
                })
            })
            .unwrap_or_default();
        text::init(&language);
        app_log::write(
            LogKind::Event,
            &format!(
                "language {language} (system {}, spoken {})",
                if system.is_empty() {
                    "unknown".to_string()
                } else {
                    system.join(" ")
                },
                spoken.join(" ")
            ),
        );
        if command_line_fake_browser(&args) {
            platform::use_fake_browser();
        }
        if let Some(key) = command_line_asio_list(&args) {
            platform::use_asio_list(key);
            app_log::write(
                LogKind::Event,
                &format!("ASIO drivers read from HKCU\\{key}"),
            );
        }
        let window = MainWindow::open(Startup {
            language,
            settings,
            settings_path,
            log_path: files.as_ref().map(|files| files.log.clone()),
            data_folder: folder.clone(),
            detailed,
            consents,
            consents_path,
            rescue_path: files.as_ref().map(|files| files.rescue.clone()),
            fake_voice: command_line_fake_voice(&args),
            no_system_shortcut: command_line_no_system_shortcut(&args),
            channel: channel.clone(),
            documents: documents_folder(&args, platform::documents_folder().as_deref())
                .or_else(platform::local_data_folder)
                .unwrap_or_default(),
            tone3000: window::tone3000::Setup::new(
                command_line_tone3000(&args)
                    .unwrap_or(namplivi_core::tone3000::SITE)
                    .to_string(),
                session_name(command_line_channel(&args)),
            ),
            updates: update_port(&args, folder.as_deref()),
            plugins: platform::plugins::install_carried_plugins(),
        });
        // The chord's own thread only posts the command to this one, which runs it and speaks.
        window.register_system_chords(|id| {
            SYSTEM_CHORDS
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .push_back(id);
            call_after(Box::new(run_waiting_system_chords));
            wake_up_idle();
        });
        // A menu's tracking would otherwise hold the emergency mute until the menu closes.
        platform::answer_system_chords_in_menus(run_waiting_system_chords);
        // Listed once every start event is in, the system chord's too: the newest is selected.
        // A later sync keeps the selection where it is, on an older one.
        window.sync_journal();
        WINDOW.set(Some(window));
    });
    if let Err(error) = result {
        app_log::write(LogKind::Error, &format!("wxWidgets: {error}"));
    }
}

/// The processor's own answer to whether it runs AVX2 (`lacks_avx2`).
#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
fn avx2_detected() -> bool {
    std::arch::is_x86_feature_detected!("avx2")
}

/// No other processor runs the engine's AVX2: none is refused for it here.
#[cfg(not(any(target_arch = "x86", target_arch = "x86_64")))]
fn avx2_detected() -> bool {
    true
}

/// The one place that decides which updates port this run gets (`command_line_update_source`). A
/// simulated state that makes no sense is logged and stays a simulation.
fn update_port(args: &[String], data_folder: Option<&Path>) -> Option<Box<dyn UpdatePort>> {
    match command_line_update_source(args) {
        UpdateSource::System => {
            // With no folder of its own, the installation's log goes where the installer does.
            let folder = data_folder.map_or_else(std::env::temp_dir, Path::to_path_buf);
            // Read here, and only for the real port: the core's tests need no variable set in
            // their shared process. A value that is not Unicode is kept, its invalid bytes
            // replaced, so that the core logs it as ignored.
            let setting = std::env::var_os(namplivi_core::updates::REPOSITORY_SETTING)
                .map(|value| value.to_string_lossy().into_owned());
            platform::update_port(
                &folder,
                setting.as_deref(),
                || with_window(MainWindow::frame),
                app_log::write,
            )
        }
        UpdateSource::Simulated(state) => {
            let simulated = SimulatedUpdates::parse(state).unwrap_or_else(|error| {
                app_log::write(LogKind::Error, &format!("--simulated-updates: {error}"));
                SimulatedUpdates::default()
            });
            Some(Box::new(
                simulated.with_log(|line| app_log::write(LogKind::Event, line)),
            ))
        }
        UpdateSource::None => None,
    }
}

/// The commands of the system chords pressed and not yet run, in order. wxWidgets runs its
/// queue in idle time alone, which a context menu's loop holds back; that menu's hook empties this
/// one too (`run_waiting_system_chords`), so that the emergency mute stays within reach there.
static SYSTEM_CHORDS: Mutex<VecDeque<CommandId>> = Mutex::new(VecDeque::new());

/// Runs the system chords' commands waiting, on the UI thread, each once, whichever loop calls.
pub fn run_waiting_system_chords() {
    loop {
        let next = SYSTEM_CHORDS
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .pop_front();
        match next {
            Some(id) => {
                with_window(|window| window.run_from_system(id));
            }
            None => break,
        }
    }
}

/// Calls `act` with the main window, on the UI thread, once it is open.
pub fn with_window<R>(act: impl FnOnce(&MainWindow) -> R) -> Option<R> {
    let window = WINDOW.with_borrow(Clone::clone)?;
    Some(act(&window))
}

/// Drops the thread-local's hold on the main window, as its frame closes: the window itself then
/// goes with the frame's handlers, while wxWidgets still runs. Held until the thread ends, it
/// would be dropped by the thread-local destructors inside `ExitProcess`, after wxWidgets has
/// shut down, and its pulse timer's `wxTimer` stopped there: an access violation at every exit.
pub fn release_window() {
    drop(WINDOW.take());
}
