//! The main window: the menu bar built from the command registry, the chain, the selected
//! node's settings, the keyboard help, the Journal's window, and the pulse that hands
//! announcements to the speech channel.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use namplivi_core::about;
use namplivi_core::announcements::{
    Announcement, AnnouncementPolicy, Event, EventKey, Priority, QuietKey, SpeechGate, Verbosity,
    due,
};
use namplivi_core::audio::{
    AudioConfiguration, ChordEffect, Outcome, Registration, Request, Say, State, Transport, Work,
    absent_driver_text, driver_reset_text, system_chord_effect,
};
use namplivi_core::availability::{Hindrance, Situation};
use namplivi_core::block_types::{addable, added_processor, proposed_name};
use namplivi_core::chain::{Chain, NameError, Processor};
use namplivi_core::channel;
use namplivi_core::chord::{Chord, Key};
use namplivi_core::commands::{
    Command, CommandId, Menu as MenuId, MenuEntry, MenuKind, Registry, Role, Scope,
};
use namplivi_core::delay_preset;
use namplivi_core::emergency::{EmergencyMute, Press};
use namplivi_core::features::Features;
use namplivi_core::help::{HelpPress, HelpPresses, block_help, help_text};
use namplivi_core::impulse::{self, ImpulseResponseAsset};
use namplivi_core::journal::{self, entry_text, technical_text};
use namplivi_core::key_fate::{self, Fate, Focus, Place};
use namplivi_core::log::LogKind;
use namplivi_core::manual;
use namplivi_core::meter::{Accepted, AudioStatus, Context, Meter, Notice};
use namplivi_core::model::Facts;
use namplivi_core::model::{
    Admission, Consents, ModelAsset, ModelInfo, chosen_text, consent_question, refusal_text,
};
use namplivi_core::palette::{self, Target};
use namplivi_core::parameters;
use namplivi_core::platform::Platform;
use namplivi_core::preview::Choices;
use namplivi_core::session::{ParameterAddress, Session};
use namplivi_core::settings::{NotSaved, Settings};
use namplivi_core::state_package::InputMode;
use namplivi_core::tabs::{InstanceId, TabKind, project_name, window_title};
use namplivi_core::text::t;
use namplivi_core::text::{
    LanguageInfo, command_help, command_label, fill, language_name, languages, menu_title, plain,
    submenu_title,
};
use wxdragon::prelude::*;
use wxdragon::timer::Timer;

use crate::add_dialog;
use crate::app_log;
use crate::audio_dialog;
use crate::chain_tree::ChainTree;
use crate::compact_row::CompactRow;
use crate::engine::remote::{Incoming, Listener, Remote, RemoteEvent, RemoteWorker};
use crate::engine::{self, Contract, DeviceEvent, Devices, Engine, Job, Reply, Worker};
use crate::file_browser::{self, FileKind};
use crate::journal_window::{self, JournalWindow};
use crate::nam_file;
use crate::nam_meter::{Action, MeterWindow};
use crate::palette_dialog;
use crate::parameter_pane::{PaneEvent, ParameterPane};
use crate::platform::{self, KeyFate};
use crate::speech::{FAKE_VOICE, Speech, Voice};

mod compact_settings;
mod folders;
mod help;
mod language;
mod meter;
mod pan;
mod preview;
mod projects;
mod remote_commands;
mod tabs;
pub mod tone3000;
mod updates;

pub(crate) use help::TextHelp;
use tabs::TabbedSession;

const PULSE_MS: i32 = 50;
/// How often the engine's counters are read while the device is open.
const TELEMETRY_MS: u64 = 250;
/// How often the meter's report is read while a measurement collects.
const METER_POLL_MS: u64 = 150;
/// How long closing the window waits for the engine to close the device.
const SHUTDOWN_LIMIT: Duration = Duration::from_secs(3);
const FIRST_COMMAND_ID: i32 = ID_HIGHEST + 1;
/// The chain's height in pixels, whatever the settings pane below it takes.
const TREE_MIN_HEIGHT: i32 = 150;

pub struct MainWindow {
    frame: Frame,
    /// The code of the language the interface speaks.
    language: RefCell<String>,
    languages: Vec<LanguageInfo>,
    registry: Registry,
    /// The tabs, through which `session` reaches the current tab's session.
    session: TabbedSession,
    /// The tabs as the window shows them: one page per tab, in the same order.
    notebook: Notebook,
    /// Each tab's page, in the tabs' order.
    pages: RefCell<Vec<Rc<Page>>>,
    settings: RefCell<Settings>,
    settings_path: Option<PathBuf>,
    /// The compact settings are on: every tab shows the compact row in place of the pane.
    compact: Cell<bool>,
    policy: RefCell<AnnouncementPolicy>,
    /// The Journal's window while it is open, kept in step with the policy's journal on every
    /// pulse, and where the focus goes back as it closes.
    journal: RefCell<Option<(Rc<JournalWindow>, Origin)>>,
    journal_active: Cell<bool>,
    /// The diagnostic log, which "Open the log folder" selects; `None`: no data folder.
    log_path: Option<PathBuf>,
    /// Where Help > Manual writes the manual; `None`: no data folder.
    data_folder: Option<PathBuf>,
    rescue_path: Option<PathBuf>,
    gate: RefCell<SpeechGate>,
    voice: RefCell<Option<Voice>>,
    /// `--fake-voice`: announcements go to the fake voice, and the interface sound stays off.
    fake_voice: bool,
    no_system_shortcut: bool,
    clock: Instant,
    active: Cell<bool>,
    menu_open: Cell<bool>,
    /// The menu bar greys what cannot act: a menu is open, or was when it last changed.
    greyed: Cell<bool>,
    /// The menus open in the menus' loop, a submenu counting apart: the last one closing ends
    /// the greying, still inside the loop.
    menus_open: Cell<u32>,
    modal_depth: Cell<u32>,
    /// While a file browser's command runs, from its opening to its file applied: the browser's
    /// tab stays in front, as the file chosen goes to the block of that tab.
    browsing: Cell<u32>,
    /// Instances linked while a dialog or a browser's command ran, whose tabs come to the front
    /// once it ends.
    held_fronts: RefCell<Vec<InstanceId>>,
    pulse_timer: Timer<Frame>,
    /// Namplivi's own update: the question of the start, and the flow while it runs.
    updates: RefCell<namplivi_core::updates::Updates>,
    /// The installation of the plugins the application carries, until its outcomes arrive.
    plugins: RefCell<Option<Receiver<Vec<platform::plugins::Outcome>>>>,
    /// The configuration applied in "Audio configuration…", kept in the settings.
    audio: RefCell<AudioConfiguration>,
    /// The project open: where Ctrl+S writes, and whether there are changes to protect.
    document: RefCell<namplivi_core::project::Document>,
    transport: RefCell<Transport>,
    /// The emergency mute's chord, its delays and whether it holds the linked instances cut,
    /// which the channel's welcomes say to a new instance.
    emergency: RefCell<EmergencyMute>,
    /// Loaded on the first audio command or device look-up, never at start.
    engine: RefCell<Option<Arc<Engine>>>,
    worker: RefCell<Option<Worker>>,
    /// The device list asked for by F4, until it arrives and the dialog opens.
    devices: RefCell<Option<Receiver<Result<Devices, String>>>>,
    last_telemetry: Cell<u64>,
    /// Device arrivals Windows announced, as last counted.
    arrivals: Cell<u64>,
    /// Why the last try at opening the device lost failed.
    try_error: RefCell<String>,
    /// The agreements to try a model of unknown rate, for this session.
    consents: RefCell<Consents>,
    consents_path: Option<PathBuf>,
    /// The reference loudness each model declares, by content hash, once read: whether its
    /// block may play normalized.
    loudness: RefCell<HashMap<String, Option<f64>>>,
    /// The user's documents, where the user's folders are by default (`folders`).
    documents: PathBuf,
    /// The chords registered with the system; dropping them gives them back.
    system_chords: RefCell<Option<platform::SystemChords>>,
    /// Runs the chords of the commands outside the menu bar, the tabs', from any control.
    key_watch: RefCell<Option<platform::KeyWatch>>,
    /// The presses of F1, to tell a second press from a first.
    help_presses: RefCell<HelpPresses>,
    help_button: Button,
    /// The NAM numeric meter's window, while it is open.
    meter: RefCell<Option<MeterView>>,
    tone3000: tone3000::Setup,
    /// The TONE3000 dialog's search, kept from one opening to the next.
    tone3000_search: Rc<RefCell<namplivi_core::tone3000::tones::SearchMemory>>,
    /// The TONE3000 dialog's list, kept from one opening to the next while the application runs.
    tone3000_list: Cell<namplivi_core::tone3000::tones::List>,
    /// The meter's window is the active one: announcements are heard there.
    meter_active: Cell<bool>,
    /// The application's end of the channel to the plugin's instances; `None` when it could not
    /// listen.
    listener: RefCell<Option<Listener>>,
    /// Each remote tab's link, by its instance.
    remotes: RefCell<HashMap<InstanceId, RemoteWorker>>,
    /// What the linked instances send unasked, and the end their links send it through.
    remote_events: Receiver<RemoteEvent>,
    remote_sender: std::sync::mpsc::Sender<RemoteEvent>,
    /// The window itself, for the handlers of a page added later.
    me: RefCell<Weak<MainWindow>>,
}

/// One tab's page: its chain and the selected node's settings, between the chain and the journal.
/// A remote tab's page has its instance's input mode above its chain. The settings show in the
/// parameters pane, or in the compact row when the compact settings are on: the other is hidden,
/// and both follow the selection.
struct Page {
    panel: Panel,
    input_mode: Option<Choice>,
    /// The labels that name the input mode and the chain.
    input_mode_label: Option<StaticText>,
    chain_label: StaticText,
    chain: ChainTree,
    pane: Rc<ParameterPane>,
    compact: Rc<CompactRow>,
}

/// What the window asks of the view of the settings a page shows, the parameters pane or the
/// compact row.
trait SettingsView {
    /// Whether one of its settings has the focus.
    fn setting_has_focus(&self) -> bool;
    /// The setting that has the focus.
    fn focused_setting(&self) -> Option<ParameterAddress>;
    /// Gives the focus to the setting of `address`.
    fn focus_setting(&self, address: ParameterAddress);
    /// Gives the focus to the setting last used on the selection: `false` when it has none.
    fn focus_settings(&self) -> bool;
}

impl SettingsView for ParameterPane {
    fn setting_has_focus(&self) -> bool {
        self.has_focus()
    }

    /// The hidden pane may still hold the row it had before a switch: only while it has the
    /// focus.
    fn focused_setting(&self) -> Option<ParameterAddress> {
        self.focused_address().filter(|_| self.has_focus())
    }

    fn focus_setting(&self, address: ParameterAddress) {
        self.focus_row(address);
    }

    fn focus_settings(&self) -> bool {
        self.focus_current()
    }
}

impl SettingsView for CompactRow {
    fn setting_has_focus(&self) -> bool {
        self.has_focus()
    }

    fn focused_setting(&self) -> Option<ParameterAddress> {
        self.focused_address()
    }

    fn focus_setting(&self, address: ParameterAddress) {
        CompactRow::focus_setting(self, address);
    }

    fn focus_settings(&self) -> bool {
        self.focus_current()
    }
}

impl Page {
    /// A page added to `notebook` under `name`, not shown yet; `remote`: with the input mode.
    fn add(notebook: &Notebook, name: &str, remote: bool, compact: bool) -> Rc<Page> {
        let panel = Panel::builder(notebook).build();
        panel.set_label("");
        let sizer = BoxSizer::builder(Orientation::Vertical).build();
        // Creation order is tab order, and a label created just before its control names it.
        let input_mode_label = remote.then(|| {
            StaticText::builder(&panel)
                .with_label(&input_mode_label_text())
                .build()
        });
        let input_mode = input_mode_label.map(|label| {
            let choice = Choice::builder(&panel).build();
            crate::platform::keep_drop_down_from_a_still_pointer(choice.get_handle());
            for mode in InputMode::ALL {
                choice.append(&mode.label());
            }
            choice.set_selection(0);
            let row = BoxSizer::builder(Orientation::Horizontal).build();
            row.add(
                &label,
                0,
                SizerFlag::AlignCenterVertical | SizerFlag::All,
                8,
            );
            row.add(&choice, 0, SizerFlag::All, 8);
            sizer.add_sizer(&row, 0, SizerFlag::Expand, 0);
            choice
        });
        let chain_label = StaticText::builder(&panel)
            .with_label(&chain_label_text())
            .build();
        let chain = ChainTree::new(&panel);
        // The tab's page is as tall as its content asks, and the window shares only what remains:
        // without a height of its own, the tree would shrink to a few rows under a long pane.
        chain.tree.set_min_size(Size::new(-1, TREE_MIN_HEIGHT));
        let pane = ParameterPane::new(&panel);
        let compact_row = CompactRow::new(&panel);
        sizer.add(&chain_label, 0, SizerFlag::All, 8);
        sizer.add(
            &chain.tree,
            1,
            SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right,
            8,
        );
        for settings in [&pane.panel, &compact_row.panel] {
            sizer.add(
                settings,
                0,
                SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right,
                8,
            );
        }
        panel.set_sizer(sizer, true);
        notebook.add_page(&panel, name, false, None);
        let page = Rc::new(Page {
            panel,
            input_mode,
            input_mode_label,
            chain_label,
            chain,
            pane,
            compact: compact_row,
        });
        page.show_settings(compact);
        page
    }

    /// Shows the compact row in place of the pane, or the pane in place of the row.
    fn show_settings(&self, compact: bool) {
        self.compact.panel.show(compact);
        self.pane.panel.show(!compact);
        self.panel.layout();
    }

    /// The view of the settings shown, the pane or the compact row.
    fn settings(&self) -> &dyn SettingsView {
        if self.compact.panel.is_shown() {
            &*self.compact
        } else {
            &*self.pane
        }
    }

    fn input_mode_has_focus(&self) -> bool {
        self.input_mode.as_ref().is_some_and(|c| c.has_focus())
    }

    /// The input mode shown as `mode`, without the event of a choice by the user.
    fn show_input_mode(&self, mode: InputMode) {
        let at = InputMode::ALL.iter().position(|m| *m == mode).unwrap_or(0) as u32;
        if let Some(choice) = &self.input_mode
            && choice.get_selection() != Some(at)
        {
            choice.set_selection(at);
        }
    }
}

impl crate::relabel::Relabel for Page {
    fn relabel(&self) {
        use crate::relabel::{relabel_choice, relabel_control};
        relabel_control(&self.chain_label, &chain_label_text());
        if let (Some(label), Some(choice)) = (&self.input_mode_label, &self.input_mode) {
            relabel_control(label, &input_mode_label_text());
            let modes: Vec<String> = InputMode::ALL.iter().map(|mode| mode.label()).collect();
            relabel_choice(choice, &modes);
        }
        self.pane.relabel();
        self.compact.relabel();
        self.panel.layout();
    }
}

/// The meter's window, its request, and where the focus goes back when it closes.
struct MeterView {
    window: Rc<MeterWindow>,
    meter: Meter,
    origin: Origin,
    last_poll: u64,
}

/// A control of the main window the focus can come back to.
#[derive(Clone, Copy, Debug)]
enum Origin {
    Chain,
    /// A remote tab's input mode.
    InputMode,
    HelpButton,
}

pub struct Startup {
    pub language: String,
    pub settings: Settings,
    pub settings_path: Option<PathBuf>,
    pub log_path: Option<PathBuf>,
    pub data_folder: Option<PathBuf>,
    /// Whether the run starts with the Detailed journal on: its setting, or `--detailed-journal`.
    pub detailed: bool,
    /// The agreements to try a model of unknown rate, read at start, and the file they are kept
    /// in; `None`: no data folder, they last this run only.
    pub consents: Consents,
    pub consents_path: Option<PathBuf>,
    /// Where unsaved changes are kept when Namplivi leaves for an installation, and found again at
    /// the next start; `None`: no data folder, they are asked about as at any exit.
    pub rescue_path: Option<PathBuf>,
    /// `--fake-voice`: announcements go to the fake voice instead of Prism.
    pub fake_voice: bool,
    /// `--no-system-shortcut`: nothing is registered with the system.
    pub no_system_shortcut: bool,
    /// The channel's discovery file, where the plugin finds this application; `None`: no channel.
    pub channel: Option<PathBuf>,
    /// Where TONE3000 is reached, and where its session is kept.
    pub tone3000: tone3000::Setup,
    /// The user's documents, or the folder `--documents-dir` names.
    pub documents: PathBuf,
    /// Where this run looks for Namplivi's own updates; `None`: it looks for none.
    pub updates: Option<Box<dyn namplivi_core::updates::UpdatePort>>,
    /// Where the outcomes of the plugins' installation arrive; `None`: nothing is installed.
    pub plugins: Option<Receiver<Vec<platform::plugins::Outcome>>>,
}

impl MainWindow {
    pub fn open(startup: Startup) -> Rc<MainWindow> {
        let languages = languages();
        let registry = Registry::standard(languages.len(), platform::current());
        let frame = Frame::builder()
            .with_title(&window_title(&project_name(None)))
            // The tab strip takes the height of one row of the tree: the window gives it back.
            .with_size(Size::new(900, 740))
            .build();
        wxdragon::app::set_top_window(&frame);
        let verbosity = Verbosity::read(&startup.settings);
        let compact = namplivi_core::compact_settings::enabled(&startup.settings);
        frame.set_menu_bar(menu_bar(
            &registry,
            &languages,
            &startup.language,
            verbosity,
            startup.detailed,
            compact,
        ));

        let panel = Panel::builder(&frame).build();
        // Otherwise the panel is exposed with its internal name, "panel".
        panel.set_label("");
        let session = TabbedSession::new();
        let notebook = Notebook::builder(&panel).build();
        // Its name when it has the focus; each tab is named after its own content.
        notebook.set_label(&tabs_label_text());
        let local_name = session.tabs().borrow().current().name().to_string();
        let page = Page::add(&notebook, &local_name, false, compact);
        notebook.change_selection(0);
        let help_button = Button::builder(&panel)
            .with_label(&command_label(CommandId::Help))
            .build();

        let sizer = BoxSizer::builder(Orientation::Vertical).build();
        sizer.add(&notebook, 1, SizerFlag::Expand, 0);
        sizer.add(&help_button, 0, SizerFlag::All, 8);
        panel.set_sizer(sizer, true);
        let frame_sizer = BoxSizer::builder(Orientation::Vertical).build();
        frame_sizer.add(&panel, 1, SizerFlag::Expand, 0);
        frame.set_sizer(frame_sizer, true);

        let voice = if startup.fake_voice {
            Some(Voice::Fake)
        } else {
            match Speech::new() {
                Ok(speech) => Some(Voice::Prism(speech)),
                Err(error) => {
                    app_log::write(LogKind::Error, &format!("speech: {error}"));
                    None
                }
            }
        };
        let emergency = EmergencyMute::default();
        let listener = startup.channel.as_deref().and_then(|path| {
            Listener::start(path, emergency.shared())
                .inspect(|listener| {
                    app_log::write(
                        LogKind::Event,
                        &format!("channel on port {} ({})", listener.port(), path.display()),
                    );
                })
                .inspect_err(|error| {
                    app_log::write(LogKind::Error, &format!("channel: {error}"));
                })
                .ok()
        });
        let (remote_sender, remote_events) = std::sync::mpsc::channel();
        // The machine's, kept in the settings. A first launch takes the first ASIO driver the
        // system lists, or on macOS the first device that records and one that plays. Only the
        // system's lists are read: no driver is loaded, nothing opens here. F5 opens the device,
        // and says then whether it is absent.
        let mut listed = None;
        let mut installed = || {
            listed
                .get_or_insert_with(|| (platform::asio_drivers(), platform::recording_devices()))
                .clone()
        };
        let audio = AudioConfiguration::from_settings(&startup.settings, platform::current())
            .unwrap_or_else(|| {
                let (outputs, inputs) = installed();
                AudioConfiguration::first_launch(&outputs, &inputs)
            });
        let absent_driver = {
            let (outputs, inputs) = installed();
            audio.absent_device(&outputs, &inputs).map(str::to_string)
        };
        let window = Rc::new(MainWindow {
            frame,
            language: RefCell::new(startup.language),
            languages,
            registry,
            session,
            notebook,
            pages: RefCell::new(vec![page.clone()]),
            audio: RefCell::new(audio),
            tone3000_search: Rc::new(RefCell::new(
                namplivi_core::tone3000::tones::SearchMemory::from_settings(&startup.settings),
            )),
            tone3000_list: Cell::new(namplivi_core::tone3000::tones::List::default()),
            settings: RefCell::new(startup.settings),
            settings_path: startup.settings_path,
            compact: Cell::new(compact),
            policy: RefCell::new(AnnouncementPolicy::new(verbosity)),
            journal: RefCell::new(None),
            journal_active: Cell::new(false),
            log_path: startup.log_path,
            data_folder: startup.data_folder,
            rescue_path: startup.rescue_path,
            gate: RefCell::new(SpeechGate::default()),
            voice: RefCell::new(voice),
            fake_voice: startup.fake_voice,
            no_system_shortcut: startup.no_system_shortcut,
            tone3000: startup.tone3000,
            clock: Instant::now(),
            active: Cell::new(false),
            menu_open: Cell::new(false),
            greyed: Cell::new(false),
            menus_open: Cell::new(0),
            modal_depth: Cell::new(0),
            browsing: Cell::new(0),
            held_fronts: RefCell::new(Vec::new()),
            pulse_timer: Timer::new(&frame),
            updates: RefCell::new(namplivi_core::updates::Updates::new(startup.updates)),
            plugins: RefCell::new(startup.plugins),
            document: RefCell::new(namplivi_core::project::Document::default()),
            transport: RefCell::new(Transport::default()),
            emergency: RefCell::new(emergency),
            engine: RefCell::new(None),
            worker: RefCell::new(None),
            devices: RefCell::new(None),
            last_telemetry: Cell::new(0),
            arrivals: Cell::new(0),
            try_error: RefCell::new(String::new()),
            consents: RefCell::new(startup.consents),
            consents_path: startup.consents_path,
            loudness: RefCell::new(HashMap::new()),
            documents: startup.documents,
            system_chords: RefCell::new(None),
            key_watch: RefCell::new(None),
            help_presses: RefCell::new(HelpPresses::default()),
            help_button,
            meter: RefCell::new(None),
            meter_active: Cell::new(false),
            listener: RefCell::new(listener),
            remotes: RefCell::new(HashMap::new()),
            remote_events,
            remote_sender,
            me: RefCell::new(Weak::new()),
        });
        *window.me.borrow_mut() = Rc::downgrade(&window);
        let registry = window.registry.clone();
        let frame_root = frame.get_handle() as usize;
        *window.key_watch.borrow_mut() = platform::KeyWatch::install(move |chord, root| {
            let place = if root == frame_root {
                Place::Main(crate::with_window(|w| w.key_focus()).unwrap_or(Focus::Elsewhere))
            } else if crate::help_keys::has(root) {
                Place::WithHelp
            } else {
                Place::Other
            };
            let fate = key_fate::fate(&registry, chord, place);
            match fate {
                Fate::Pass => KeyFate::Pass,
                Fate::ToControl => KeyFate::ToControl,
                Fate::Help => {
                    let at = Instant::now();
                    call_after(Box::new(move || {
                        crate::with_window(|w| w.help_key(root, at));
                    }));
                    wake_up_idle();
                    KeyFate::Taken
                }
                // Run once the key's message is done with, as a menu accelerator's command is.
                Fate::Run(id) => {
                    call_after(Box::new(move || {
                        crate::with_window(|w| w.run(id));
                    }));
                    wake_up_idle();
                    KeyFate::Taken
                }
            }
        });
        if let Some(name) = absent_driver {
            window.journal(&absent_driver_text(&name, platform::current()));
        }

        let w = window.clone();
        frame.on_menu_selected(move |event| {
            if let Some(id) = command_for_menu_id(&w.registry, event.get_id()) {
                if w.typing_holds(id) {
                    app_log::write(LogKind::Event, &format!("{id:?} ignored: typing"));
                    return;
                }
                w.run(id);
            }
        });
        let w = window.clone();
        frame.on_menu_opened(move |_| {
            w.menu_open.set(true);
            // An accelerator sends this opening outside the loop, with no closing to match.
            if platform::in_menu_mode() {
                w.menus_open.set(w.menus_open.get() + 1);
            }
            w.refresh_menu();
        });
        let w = window.clone();
        frame.on_menu_closed(move |_| {
            w.menu_open.set(false);
            w.gate.borrow_mut().focus_changed(w.now());
            w.menus_open.set(w.menus_open.get().saturating_sub(1));
            w.refresh_menu();
        });
        let w = window.clone();
        // Not consumed: wxWidgets puts the focus back on the control the user left.
        frame.on_activate(move |event| {
            if let WindowEventData::Activate(data) = &event {
                w.active.set(data.is_active());
                w.gate.borrow_mut().focus_changed(w.now());
            }
        });
        let w = window.clone();
        window.help_button.on_click(move |_| w.run(CommandId::Help));
        MainWindow::bind_page(&window, &page);
        let w = window.clone();
        frame.on_close(move |event| {
            // Over a dialog the close is refused and that dialog comes to the front: it is
            // answered first. Closing with unsaved changes asks first, as it cannot be undone.
            let vetoable = matches!(&event, WindowEventData::General(e) if e.can_veto());
            if vetoable && w.dialog_open() {
                if let WindowEventData::General(e) = &event {
                    e.veto();
                }
                app_log::write(LogKind::Event, "close refused: a dialog is open");
                w.come_to_front();
                return;
            }
            if vetoable && w.is_modified() && !w.protect_changes() {
                if let WindowEventData::General(e) = &event {
                    e.veto();
                }
                return;
            }
            // Hidden first, so the screen reader does not follow the focus through the teardown.
            frame.show(false);
            w.close_meter(false);
            w.close_journal(false);
            w.system_chords.borrow_mut().take();
            w.key_watch.borrow_mut().take();
            w.shut_down_audio();
            w.end_remote_previews();
            // No instance links to a window that goes; those linked go on playing what they have.
            w.listener.borrow_mut().take();
            w.remotes.borrow_mut().clear();
            // No pulse into a frame being destroyed; the window itself goes with wxWidgets alive.
            w.pulse_timer.stop();
            crate::release_window();
            app_log::write(LogKind::Event, "closed");
        });
        let w = window.clone();
        // A tab chosen on the strip itself, by its arrows or a click: the strip says its name.
        window.notebook.on_page_changed(move |event| {
            if let Some(index) = event.get_selection().and_then(|i| usize::try_from(i).ok()) {
                w.tab_chosen_on_strip(index);
            }
        });
        let w = window.clone();
        window.pulse_timer.on_tick(move |_| w.pulse());
        window.pulse_timer.start(PULSE_MS, false);

        window.journal(&fill(
            &t("Namplivi started, interface in {0}."),
            &[&language_name(&window.language.borrow())],
        ));
        if window.fake_voice {
            window.journal(&fill(&t("Speech channel: {0}."), &[FAKE_VOICE]));
        }
        window.refresh_speech();
        let rescue = window.restore_rescue();
        window.show_chain();
        frame.centre();
        frame.show(true);
        window.page().chain.tree.set_focus();
        // Once the event loop runs and the window is held: a failed installation is said in a
        // dialog.
        call_after(Box::new(move || {
            crate::with_window(|w| w.updates_at_start(rescue));
        }));
        window
    }

    /// Binds the handlers of a tab's page: its input mode, its chain and its settings pane.
    fn bind_page(window: &Rc<MainWindow>, page: &Rc<Page>) {
        if let Some(choice) = &page.input_mode {
            let (w, handle) = (Rc::downgrade(window), *choice);
            choice.on_selection_changed(move |_| {
                let mode = handle
                    .get_selection()
                    .and_then(|at| InputMode::ALL.get(at as usize));
                if let (Some(w), Some(mode)) = (w.upgrade(), mode) {
                    w.choose_input_mode(*mode);
                }
            });
        }
        let (w, this) = (window.clone(), page.clone());
        page.chain.tree.on_selection_changed(move |_| {
            if !this.chain.syncing() {
                w.session.borrow_mut().select(this.chain.selected());
                w.sync_pane();
                w.refresh_menu();
            }
        });
        let this = page.clone();
        // Enter on a block: its settings.
        page.chain.tree.on_item_activated(move |_| {
            this.settings().focus_settings();
        });
        let w = Rc::downgrade(window);
        page.compact
            .on_event(move |change| w.upgrade().and_then(|w| w.compact_event(change)));
        let w = Rc::downgrade(window);
        page.pane.on_event(move |event| {
            if let Some(w) = w.upgrade() {
                w.parameter_event(event);
            }
        });
        let w = window.clone();
        // The chord of a chain command outside the menu bar, Space for the bypass, is no menu
        // accelerator: the tree answers it itself.
        page.chain.tree.on_key_down(move |event| {
            if let WindowEventData::Keyboard(key) = &event {
                let key = &key.event;
                let chord = chord_of(key);
                let command = chord
                    .and_then(|chord| w.registry.unlisted_chord(chord))
                    .filter(|c| c.scope == Scope::Chain)
                    .map(|c| c.id);
                if let Some(id) = command {
                    event.skip(false);
                    w.run(id);
                    return;
                }
                // On a Mac the tree is wxWidgets' own, which wants every key, Tab included, and
                // never passes it on: Tab and Shift+Tab move the focus as anywhere else.
                if cfg!(target_os = "macos")
                    && let Some(chord) = chord.filter(|c| c.key == Key::Tab)
                    && !chord.ctrl
                    && !chord.mac_control
                    && !chord.alt
                {
                    event.skip(false);
                    let tree = w.page().chain.tree;
                    tree.navigate(!chord.shift);
                }
            }
        });
        let w = Rc::downgrade(window);
        // A pan chord held in the chain is one gesture, one undo step: the release of a key ends
        // it.
        page.chain.tree.on_key_up(move |event| {
            if let Some(w) = w.upgrade()
                && w.session.borrow().gesture().is_some()
            {
                let plan = engine::snapshot(w.session.borrow().chain());
                w.session.borrow_mut().end_gesture(true);
                w.reload_if_changed(&plan);
                w.refresh_menu();
            }
            event.skip(true);
        });
        let (w, this) = (window.clone(), page.clone());
        // A click on a check box is the bypass command, not a native toggle.
        page.chain.tree.on_mouse_left_down(move |event| {
            if let WindowEventData::MouseButton(mouse) = &event
                && let Some(point) = mouse.get_position()
            {
                let (item, flags) = this.chain.tree.hit_test(point);
                let node = item.and_then(|item| this.chain.node_of(&item));
                let on_box = flags.contains(TreeHitTestFlags::ON_ITEM_STATE_ICON);
                if let Some(id) = node.filter(|_| on_box) {
                    event.skip(false);
                    w.session.borrow_mut().select(Some(id));
                    w.run(CommandId::Bypass);
                }
            }
        });
        // A right click on an item selects it before its context menu opens, which then shows
        // under the pointer; from the keys it shows beside the selected item.
        let clicked = Rc::new(Cell::new(false));
        let (this, on_item) = (page.clone(), clicked.clone());
        page.chain.tree.on_item_right_click(move |event| {
            if let Some(item) = event.get_item() {
                this.chain.tree.select_item(&item);
                on_item.set(true);
            }
        });
        let (w, this) = (Rc::downgrade(window), page.clone());
        // Applications, Shift+F10 and a right click, on an item or on the empty chain.
        page.chain
            .tree
            .bind_internal(EventType::CONTEXT_MENU, move |_| {
                if let Some(w) = w.upgrade() {
                    w.show_context_menu(&this, clicked.replace(false));
                }
            });
    }

    /// The chain's context menu, built from the registry, what cannot act greyed by the same
    /// decision as in the menu bar. A command chosen in it reaches the frame's menu handler, as
    /// from the menu bar, and acts on the selection. Nothing is announced while it is open.
    fn show_context_menu(&self, page: &Page, at_pointer: bool) {
        app_log::write(LogKind::Event, "context menu");
        let mut menu = self.with_situation(|situation| context_menu(&self.registry, situation));
        let tree = &page.chain.tree;
        let beside_item = tree
            .get_selection()
            .filter(|_| !at_pointer)
            .and_then(|item| tree.get_bounding_rect(&item, true))
            .map(|r| {
                tree.client_to_screen(Point {
                    x: r.x,
                    y: r.y + r.height / 2,
                })
            });
        self.menu_open.set(true);
        tree.popup_menu(&mut menu, beside_item);
        self.menu_open.set(false);
        self.gate.borrow_mut().focus_changed(self.now());
    }

    /// The page of the tab in front.
    fn page(&self) -> Rc<Page> {
        let index = self.session.tabs().borrow().current_index();
        self.pages.borrow()[index].clone()
    }

    fn now(&self) -> u64 {
        u64::try_from(self.clock.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    fn run(&self, id: CommandId) {
        app_log::write(LogKind::Command, &format!("{id:?}"));
        if let Some(hindrance) = self.hindrance(id)
            && let Some(refusal) = hindrance.refusal()
            && let Some(said) = hindrance.announcement()
        {
            app_log::write(LogKind::Event, &format!("{id:?} refused: {hindrance:?}"));
            self.announce(said, &refusal, Priority::Ordinary);
            return;
        }
        if self.run_in_remote(id) {
            return;
        }
        match id {
            CommandId::NewChain => self.new_chain(),
            CommandId::OpenProject => self.open_project(),
            CommandId::SaveProject => {
                self.save_project(false);
            }
            CommandId::SaveAs => {
                self.save_project(true);
            }
            CommandId::BrowseTone3000 => self.browse_tone3000(),
            CommandId::SignOutTone3000 => self.sign_out_of_tone3000(),
            CommandId::OpenModelsFolder => self.open_user_folder(folders::Kind::Model),
            CommandId::OpenImpulseResponsesFolder => {
                self.open_user_folder(folders::Kind::ImpulseResponse)
            }
            CommandId::Folders => self.choose_folders(),
            CommandId::Exit => {
                self.frame.close(false);
            }
            CommandId::Help => self.show_help(),
            CommandId::Palette => self.show_palette(),
            CommandId::Journal => self.go_to_journal(),
            CommandId::DetailedJournal => self.switch_detailed_journal(),
            CommandId::OpenLogFolder => self.open_log_folder(),
            CommandId::CheckForUpdate => self.check_for_update(),
            CommandId::About => self.show_about(),
            CommandId::Manual => self.open_manual(),
            CommandId::NextTab
            | CommandId::PreviousTab
            | CommandId::GoToTab(_)
            | CommandId::CloseTab => self.tab_command(id),
            CommandId::Verbosity(level) => {
                let answer = fill(&t("{0}."), &[&plain(&command_label(id))]);
                self.take_written();
                app_log::event(&answer);
                self.policy.borrow_mut().set_verbosity(
                    level,
                    &answer,
                    self.now(),
                    app_log::local_now(),
                );
                self.write_traces();
                self.check_settings();
                level.write(&mut self.settings.borrow_mut());
                if let Err(error) = self.save_settings() {
                    self.settings_not_saved(&error);
                }
            }
            CommandId::AudioSettings => self.ask_for_devices(),
            CommandId::AudioToggle => self.audio_toggle(),
            CommandId::LoadModel => self.choose_model(),
            CommandId::ImpulseResponse => self.choose_impulse_response(),
            CommandId::RemoveImpulseResponse => self.remove_impulse_response(),
            CommandId::RemoveLoopModel => self.remove_loop_model(),
            CommandId::SaveDelayPreset => self.save_delay_preset(),
            CommandId::LoadDelayPreset => self.load_delay_preset(),
            CommandId::OpenNamMeter => self.open_meter(),
            CommandId::CompactSettings => self.switch_compact_settings(),
            CommandId::PanLeft | CommandId::PanRight | CommandId::CentrePan => self.pan(id),
            CommandId::AudioStatus => self.show_audio_status(),
            CommandId::EmergencyMute => self.emergency_key(),
            CommandId::Add
            | CommandId::AddGain
            | CommandId::AddDelay
            | CommandId::AddReverb
            | CommandId::AddCompressor
            | CommandId::AddNoiseGate
            | CommandId::AddConvolution
            | CommandId::AddParallel
            | CommandId::Rename
            | CommandId::MoveUp
            | CommandId::MoveDown
            | CommandId::MoveLeft
            | CommandId::MoveRight
            | CommandId::Duplicate
            | CommandId::Bypass
            | CommandId::Delete
            | CommandId::Undo
            | CommandId::Redo
            | CommandId::Copy
            | CommandId::Cut
            | CommandId::Paste => self.edit(id),
            CommandId::Language(index) => {
                if let Some(language) = self.languages.get(usize::from(index)) {
                    self.choose_language(&language.code);
                }
            }
        }
    }

    /// A chord registered with the system was pressed, in any application. Runs on the UI
    /// thread: the chords' own thread only posts it here.
    pub fn run_from_system(&self, id: CommandId) {
        app_log::write(LogKind::Event, &format!("system chord {id:?}"));
        self.run(id);
    }

    /// A chord pressed in one of the window's dialogs, which the frame's accelerators do not
    /// reach. The audio commands answer there as everywhere, start or stop (F5) and the
    /// emergency mute, which stays within reach of the keyboard; the dialogs' other keys, F4 in
    /// a list included, stay theirs. Whether it was run.
    fn answer_in_dialog(&self, chord: Chord) -> bool {
        let answering = [CommandId::AudioToggle, CommandId::EmergencyMute];
        let Some(id) = answering
            .into_iter()
            .find(|&id| self.registry.get(id).chord == Some(chord))
        else {
            return false;
        };
        self.run(id);
        true
    }

    /// Registers the registry's system chords, unless the command line said not to. `post` is
    /// called on the chords' own thread and must only hand the command to the UI thread. A chord
    /// that could not be registered is said and logged.
    pub fn register_system_chords(&self, post: impl Fn(CommandId) + Send + 'static) {
        let chords: Vec<(Chord, CommandId)> = self.registry.system_chords().collect();
        let platform = self.registry.platform();
        if self.no_system_shortcut {
            if let Some(&(chord, _)) = chords.first() {
                self.follow_registration(chord, Registration::NotAsked, platform);
            }
            return;
        }
        if chords.is_empty() {
            return;
        }
        let (registered, failed) = platform::register_system_chords(chords.clone(), post);
        *self.system_chords.borrow_mut() = registered;
        for (chord, _) in chords {
            let registration = if failed.contains(&chord) {
                app_log::write(
                    LogKind::Error,
                    &format!("system chord {} not registered", chord.accelerator()),
                );
                Registration::Failed
            } else {
                Registration::Registered
            };
            self.follow_registration(chord, registration, platform);
        }
    }

    fn follow_registration(&self, chord: Chord, registration: Registration, platform: Platform) {
        match system_chord_effect(chord, registration, platform) {
            ChordEffect::Journal(line) => self.journal(&line),
            ChordEffect::Say(say) => self.say(say),
        }
    }

    /// The emergency mute's chord, or its menu item: cuts the local tab first, its own output,
    /// then every linked instance, or brings the sound back to all of them (`EmergencyMute`).
    fn emergency_key(&self) {
        let local_cut = self.transport.borrow().is_cut();
        let press = self.emergency.borrow_mut().press(self.now(), local_cut);
        app_log::write(LogKind::Event, &format!("emergency {press:?}"));
        let configured = self.audio.borrow().has_driver();
        match press {
            Press::Nothing => {}
            Press::Cut { said } => {
                let mut outcome = self
                    .transport
                    .borrow_mut()
                    .request(Request::Mute, configured);
                if !said {
                    outcome.say = None;
                }
                self.follow(outcome);
                self.mute_instances(true);
            }
            Press::Restore => {
                let outcome = self
                    .transport
                    .borrow_mut()
                    .request(Request::Restore, configured);
                self.follow(outcome);
                self.mute_instances(false);
                self.say(Say::Restored);
            }
        }
    }

    /// Sets the emergency mute of every linked instance, as `emergency` holds it for those that
    /// link from now on.
    fn mute_instances(&self, muted: bool) {
        for worker in self.remotes.borrow().values() {
            worker.remote().set_muted(muted);
        }
    }

    /// F5: under the emergency mute, it lifts it whole, the linked instances' sound back with the
    /// local tab's.
    fn audio_toggle(&self) {
        self.audio_request(Request::Toggle);
        if self.emergency.borrow_mut().lift() {
            app_log::write(LogKind::Event, "emergency lifted by F5");
            self.mute_instances(false);
        }
    }

    fn audio_request(&self, request: Request) {
        let configured = self.audio.borrow().has_driver();
        let outcome = self.transport.borrow_mut().request(request, configured);
        self.follow(outcome);
    }

    /// Hands the transport's work to the engine's worker, makes the emergency cut itself at once,
    /// and says what the transport says.
    fn follow(&self, outcome: Outcome) {
        if outcome.work == Some(Work::Cut) {
            // At once, from here: the worker may be busy. With no engine loaded, nothing plays.
            let engine = self.engine.borrow().clone();
            if let Some(engine) = engine {
                app_log::write(
                    LogKind::Event,
                    &format!("audio Cut #{}", outcome.generation),
                );
                if let Err(error) = engine.emergency_cut(outcome.generation) {
                    app_log::write(LogKind::Error, &format!("audio: {error}"));
                }
            }
        } else if outcome.work == Some(Work::Parameters) {
            // Behind the work already queued: nothing is cancelled, nothing reloads.
            let chain = self.session.borrow().heard().into_owned();
            if let Some(worker) = self.worker.borrow().as_ref() {
                worker.update_parameters(chain);
            }
        } else if let Some(work) = outcome.work {
            let generation = outcome.generation;
            if let Err(error) = self.engine() {
                self.transport.borrow_mut().failed(generation, &error);
                self.say(Say::EngineUnavailable(error));
                return;
            }
            // Each try at reopening a device lost is not logged: its failure is, when its reason
            // changes.
            if !matches!(work, Work::Reopen { .. }) {
                app_log::write(LogKind::Event, &format!("audio {work:?} #{generation}"));
            }
            let chain = || self.session.borrow().heard().into_owned();
            let job = match work {
                Work::Open { let_in } | Work::Reopen { let_in } => Job::Open {
                    generation,
                    configuration: self.audio.borrow().clone(),
                    chain: chain(),
                    let_in,
                },
                Work::Resume { let_in } => Job::Resume {
                    generation,
                    chain: chain(),
                    let_in,
                },
                Work::Stop => Job::Stop { generation },
                Work::Cut => unreachable!("done above"),
                Work::Parameters => unreachable!("sent above"),
            };
            if let Some(worker) = self.worker.borrow().as_ref() {
                worker.submit(job);
            }
        }
        if let Some(say) = outcome.say {
            self.say(say);
        }
    }

    fn say(&self, say: Say) {
        if let Say::Error(error) | Say::EngineUnavailable(error) | Say::DevicesUnavailable(error) =
            &say
        {
            app_log::write(LogKind::Error, &format!("audio: {error}"));
        }
        self.announce(
            say.announcement(),
            &say.text(platform::current()),
            say.priority(),
        );
    }

    /// The engine, loaded with its worker on first use, on the worker's thread: JUCE takes it
    /// for its messages.
    fn engine(&self) -> Result<Arc<Engine>, String> {
        if let Some(engine) = self.engine.borrow().as_ref() {
            return Ok(engine.clone());
        }
        let path = engine::dll_path()?;
        let worker = Worker::load(path.clone())?;
        let engine = worker.engine().clone();
        // Counted from now: a device that comes back is tried at once.
        self.arrivals.set(platform::device_arrivals());
        app_log::write(
            LogKind::Event,
            &format!(
                "engine {} (features {:#x})",
                path.display(),
                engine.features()
            ),
        );
        *self.worker.borrow_mut() = Some(worker);
        *self.engine.borrow_mut() = Some(engine.clone());
        // An effect the engine cannot play is no longer offered.
        self.refresh_menu();
        Ok(engine)
    }

    /// The engine contract of the tab in front: its instance for a remote tab, otherwise the
    /// loaded engine, `None` before it is loaded. Everything but the local audio driver goes
    /// through it.
    fn connection(&self) -> Option<Arc<dyn Contract>> {
        if let Some(instance) = self.current_instance() {
            return self
                .remotes
                .borrow()
                .get(&instance)
                .map(|worker| worker.remote().clone() as Arc<dyn Contract>);
        }
        self.engine
            .borrow()
            .clone()
            .map(|engine| engine as Arc<dyn Contract>)
    }

    /// What the loaded engine says it plays; nothing is known, so nothing denied, before it is
    /// loaded.
    fn features(&self) -> Option<Features> {
        self.connection()
            .map(|connection| Features(connection.features()))
    }

    /// What decides whether a command can act, read now, handed to `read`.
    fn with_situation<R>(&self, read: impl FnOnce(&Situation<'_, Origin>) -> R) -> R {
        let features = self.features();
        let tabs = self.session.tabs().borrow();
        read(&Situation {
            tabs: &tabs,
            signed_in: self.tone3000.signed_in(),
            meter_open: self.meter.borrow().is_some(),
            features,
            update: self.update_state(),
        })
    }

    /// Why `id` cannot act now; `None` when it can.
    fn hindrance(&self, id: CommandId) -> Option<Hindrance> {
        self.with_situation(|situation| situation.hindrance(id))
    }

    fn available(&self, id: CommandId) -> bool {
        self.hindrance(id).is_none()
    }

    /// F4: the device list first, on the engine's worker; the dialog opens when it arrives.
    fn ask_for_devices(&self) {
        if self.devices.borrow().is_some() {
            return;
        }
        match self.lister() {
            Ok(lister) => *self.devices.borrow_mut() = Some(lister.list()),
            Err(error) => self.say(Say::EngineUnavailable(error)),
        }
    }

    /// What asks the engine's worker for the device list, the engine loaded if it is not yet.
    fn lister(&self) -> Result<engine::Lister, String> {
        self.engine()?;
        let worker = self.worker.borrow();
        Ok(worker.as_ref().expect("loaded with the engine").lister())
    }

    fn show_audio_settings(&self, devices: Devices) {
        let Ok(lister) = self.lister() else { return };
        let current = self.audio.borrow().clone();
        let mut applied = None;
        self.modal(|| {
            applied = audio_dialog::show(&self.frame, &lister, &current, &devices);
        });
        let Some(applied) = applied else { return };
        app_log::write(
            LogKind::Event,
            &format!(
                "audio configuration {}",
                engine::configuration_json(&applied)
            ),
        );
        // The machine's, not the project's: written at once, and no change to the chain.
        *self.audio.borrow_mut() = applied;
        self.keep_audio_configuration();
        let outcome = self.transport.borrow_mut().configured();
        self.follow(outcome);
    }

    /// The worker's replies, the device list F4 asked for, and the engine's counters.
    fn pulse_audio(&self) {
        loop {
            let reply = self.worker.borrow().as_ref().and_then(Worker::try_reply);
            let Some(reply) = reply else { break };
            let waiting = self.transport.borrow().state() == State::Waiting;
            match &reply {
                Reply::Device(event) => {
                    self.device_event(event.clone());
                    continue;
                }
                // A try at reopening the device lost: logged when its reason changes.
                Reply::Failed { error, .. } if waiting => {
                    if *self.try_error.borrow() != *error {
                        app_log::write(LogKind::Event, &format!("audio retry failed: {error}"));
                        *self.try_error.borrow_mut() = error.clone();
                    }
                }
                _ => app_log::write(LogKind::Event, &format!("audio {reply:?}")),
            }
            let say = {
                let mut transport = self.transport.borrow_mut();
                match reply {
                    Reply::Started { generation, faults } => transport.started(generation, faults),
                    Reply::Failed { generation, error } => {
                        drop(transport);
                        if self.preview_refused(generation, &error) {
                            continue;
                        }
                        self.transport.borrow_mut().failed(generation, &error)
                    }
                    Reply::DriverAbsent { generation, driver } => {
                        transport.driver_absent(generation, driver)
                    }
                    Reply::Stopped { generation } => transport.stopped(generation),
                    Reply::Cancelled { generation } => {
                        transport.cancelled(generation);
                        None
                    }
                    Reply::ParametersRefused { error } => {
                        app_log::write(LogKind::Error, &format!("parameters: {error}"));
                        Some(Say::Error(error))
                    }
                    Reply::Device(_) => unreachable!("followed above"),
                }
            };
            if let Some(say) = say {
                self.say(say);
            }
        }
        let arrived = self
            .devices
            .borrow()
            .as_ref()
            .and_then(|r| r.try_recv().ok());
        if let Some(arrived) = arrived {
            self.devices.borrow_mut().take();
            match arrived {
                // Not over another dialog: F4 there was meant for it. Opened after this pulse,
                // not within it: the pulse, and the announcements it says, would stop for as long
                // as the dialog stays open.
                Ok(devices) if self.modal_depth.get() == 0 => {
                    call_after(Box::new(move || {
                        crate::with_window(|w| {
                            if w.modal_depth.get() == 0 {
                                w.show_audio_settings(devices);
                            }
                        });
                    }));
                }
                Ok(_) => {}
                Err(error) => self.say(Say::DevicesUnavailable(error)),
            }
        }
        let now = self.now();
        self.retry_device(now);
        let open = matches!(
            self.transport.borrow().state(),
            State::Running | State::Muted
        );
        if open && now.saturating_sub(self.last_telemetry.get()) >= TELEMETRY_MS {
            self.last_telemetry.set(now);
            let telemetry = self.connection().and_then(|c| c.poll());
            if let Some(telemetry) = telemetry {
                let outcome = self
                    .transport
                    .borrow_mut()
                    .telemetry(telemetry.fault_count());
                if outcome != Outcome::default() {
                    app_log::write(LogKind::Event, &format!("audio {telemetry:?}"));
                }
                self.follow(outcome);
            }
        }
    }

    /// While waiting for a device lost: a try as the transport says, at once, at each device
    /// Windows announces arriving, and at its interval.
    fn retry_device(&self, now: u64) {
        if self.transport.borrow().state() != State::Waiting {
            return;
        }
        let arrivals = platform::device_arrivals();
        let arrived = arrivals != self.arrivals.replace(arrivals);
        let outcome = self.transport.borrow_mut().retry(now, arrived);
        self.follow(outcome);
    }

    /// What the device did by itself, written to `namplivi.log` with the driver's reason.
    fn device_event(&self, event: DeviceEvent) {
        app_log::write(LogKind::Event, &format!("audio device {event:?}"));
        if let Some(restart) = event.restarted {
            let (rate, frames) = restart.after;
            let changed = restart.after != restart.before;
            if self.audio.borrow_mut().follow_device(rate, frames) {
                self.keep_audio_configuration();
            }
            if changed {
                self.say(Say::DriverSettings { rate, frames });
            } else {
                self.journal(&driver_reset_text(platform::current()));
            }
            let outcome = self.transport.borrow_mut().device_restarted(restart.replan);
            self.follow(outcome);
        }
        if let Some(reason) = event.lost {
            self.try_error.borrow_mut().clear();
            let outcome = self.transport.borrow_mut().device_lost(&reason);
            self.follow(outcome);
        }
    }

    /// Writes the audio configuration to the settings and saves them; a failure is said.
    fn keep_audio_configuration(&self) {
        self.audio
            .borrow()
            .write_to(&mut self.settings.borrow_mut());
        if let Err(error) = self.save_settings() {
            self.settings_not_saved(&error);
        }
    }

    /// Cuts the sound at once, then lets the worker close the device and destroy the engine.
    fn shut_down_audio(&self) {
        if let Some(engine) = self.engine.borrow_mut().take() {
            let _ = engine.cut();
        }
        let worker = self.worker.borrow_mut().take();
        if let Some(worker) = worker
            && !worker.shut_down(SHUTDOWN_LIMIT)
        {
            app_log::write(LogKind::Error, "audio: the engine did not close in time");
        }
    }

    /// Runs a command that changes the chain, then shows the result in the tree and gives the
    /// focus back to it, unless an undo or a redo came from a setting that is still there.
    fn edit(&self, id: CommandId) {
        if !self.available(id) {
            return;
        }
        // Adding answers from a setting: the text typed there is accepted first, as the block
        // it belongs to leaves the pane. A refused text keeps the focus.
        if matches!(id, CommandId::Add | CommandId::AddParallel)
            && self.page().pane.has_focus()
            && !self.accept_draft()
        {
            return;
        }
        let selected_name = || self.session.borrow().selected().map(|n| n.name.clone());
        let before = selected_name().unwrap_or_else(|| t("Empty chain."));
        let plan = engine::snapshot(&self.session.borrow().heard());
        // Ctrl+Z and Ctrl+Y from a setting stay on it, as long as it is still there.
        let in_setting =
            || self.page().settings().setting_has_focus() || self.page().input_mode_has_focus();
        let from_pane = in_setting() && matches!(id, CommandId::Undo | CommandId::Redo);
        let done = match id {
            CommandId::AddConvolution => self.add_convolution(None, add_in_series),
            id if let Some(processor) = added_processor(id) => self
                .ask_new_block(&t("Add a block"), processor)
                .is_some_and(|(processor, name)| self.add_chosen(processor, name, add_in_series)),
            CommandId::AddParallel => self
                .ask_new_block(&t("Add a block in parallel"), Processor::Nam)
                .is_some_and(|(processor, name)| self.add_chosen(processor, name, add_in_parallel)),
            CommandId::MoveLeft => self.session.borrow_mut().move_left(),
            CommandId::MoveRight => self.session.borrow_mut().move_right(),
            CommandId::Rename => {
                // The dialog checks against the chain as it is when it opens.
                let session = self.session.borrow().clone();
                self.ask_name(&t("Rename block"), &before, move |name| {
                    session.check_rename(name)
                })
            }
            .is_some_and(|name| self.session.borrow_mut().rename(&name) == Ok(true)),
            CommandId::Bypass => self.session.borrow_mut().toggle_bypass(),
            CommandId::MoveUp => self.session.borrow_mut().move_up(),
            CommandId::MoveDown => self.session.borrow_mut().move_down(),
            CommandId::Duplicate => self.session.borrow_mut().duplicate(),
            CommandId::Delete => self.session.borrow_mut().delete(),
            CommandId::Undo => self.session.borrow_mut().undo(),
            CommandId::Redo => self.session.borrow_mut().redo(),
            CommandId::Copy => self.session.borrow_mut().copy(),
            CommandId::Cut => self.session.borrow_mut().cut(),
            CommandId::Paste => self.session.borrow_mut().paste(),
            _ => false,
        };
        if done {
            self.show_chain();
            self.reload_if_changed(&plan);
            match id {
                CommandId::Undo => self.announce(
                    Announcement::Undone,
                    &t("Action undone."),
                    Priority::Ordinary,
                ),
                CommandId::Redo => self.announce(
                    Announcement::Redone,
                    &t("Action redone."),
                    Priority::Ordinary,
                ),
                // Nothing changes in the tree: the reader would say nothing.
                CommandId::Copy => self.announce(
                    Announcement::BlockCopied,
                    &t("Block copied."),
                    Priority::Ordinary,
                ),
                _ => {
                    // The tree already says what changed: the journal and the log only.
                    let target = match id {
                        id if added_processor(id).is_some() => selected_name().unwrap_or_default(),
                        CommandId::AddParallel
                        | CommandId::Rename
                        | CommandId::Duplicate
                        | CommandId::Paste => selected_name().unwrap_or_default(),
                        _ => before,
                    };
                    self.journal(&fill(
                        &t("{0}: {1}."),
                        &[&plain(&command_label(id)), &target],
                    ));
                    // An empty tree gives the reader nothing to say.
                    if matches!(id, CommandId::Delete | CommandId::Cut)
                        && self.session.borrow().chain().is_empty()
                    {
                        self.announce(
                            Announcement::EmptyChain,
                            &t("Empty chain."),
                            Priority::Ordinary,
                        );
                    }
                }
            }
        }
        if !(from_pane && in_setting()) {
            self.page().chain.tree.set_focus();
        }
    }

    /// The input mode chosen in a remote tab: one undo step, and the instance hears it at once.
    fn choose_input_mode(&self, mode: InputMode) {
        let plan = engine::snapshot(&self.session.borrow().heard());
        if !self.session.borrow_mut().set_input_mode(mode) {
            return;
        }
        self.refresh_menu();
        self.reload_if_changed(&plan);
        self.journal(&fill(
            &t("{0}: {1}."),
            &[&plain(&input_mode_label_text()), &mode.label()],
        ));
    }

    /// Publishes the chain again if what the engine plays changed since `plan`: a name does not
    /// count, a bypass or a model does. Changed parameter values only are sent in place.
    fn reload_if_changed(&self, plan: &engine::PlanSnapshot) {
        let now = engine::snapshot(&self.session.borrow().heard());
        if let Some(instance) = self.current_instance() {
            // A remote tab's instance hears every change at once: the host holds the sound.
            let chain = self.session.borrow().heard().into_owned();
            let mode = self.session.borrow().input_mode();
            if let Some(worker) = self.remotes.borrow().get(&instance) {
                // Another input mode is another plan for the instance's engine.
                if worker.remote().input_mode() != mode {
                    worker.remote().set_input_mode(mode);
                    worker.publish(chain);
                } else if now.structure != plan.structure {
                    worker.publish(chain);
                } else if now.parameters != plan.parameters {
                    worker.update_parameters(chain);
                }
            }
            return;
        }
        let outcome = if now.structure != plan.structure {
            self.transport.borrow_mut().chain_changed()
        } else if now.parameters != plan.parameters {
            self.transport.borrow_mut().parameters_changed()
        } else {
            return;
        };
        self.follow(outcome);
    }

    /// Ctrl+M: the model browser for the selected block, then the sample-rate rule, then the
    /// model set on the block and heard if the sound passes. `run` refuses it without a block
    /// that takes a model.
    fn choose_model(&self) {
        self.browsing(|| self.choose_model_browsing());
    }

    fn choose_model_browsing(&self) {
        let selected = self.session.borrow().selected().map(|n| n.id);
        let Some(id) = selected else {
            return;
        };
        let (chosen, tab) = self.browse(FileKind::Model, id, None);
        // Chosen while the trial still plays: the model heard is the one set, and the chain
        // loads again only where the project's differs from what was heard.
        if let Some(Facts::Model(info)) = chosen {
            self.admit_model(id, info);
        }
        self.end_preview(&tab);
        self.page().chain.tree.set_focus();
    }

    /// The browser of `kind` for `block`, heard on the tab in front, the block in `placed` when
    /// it is not yet in the project, its list on the block's own file when the folder read lists
    /// it. Its folder read and its boxes are remembered. The file
    /// chosen, if any, and the tab whose preview the caller ends.
    fn browse(
        &self,
        kind: FileKind,
        block: namplivi_core::chain::NodeId,
        placed: Option<Chain>,
    ) -> (Option<Facts>, Option<InstanceId>) {
        let folder_kind = kind.description().folder_kind;
        // The browser reads a folder and its subfolders: starting in the folder of the block's
        // file would narrow the next read to that subfolder.
        let initial = self.start_folder(folder_kind, None);
        let block_file = self
            .session
            .borrow()
            .chain()
            .node(block)
            .and_then(|node| match kind {
                FileKind::Model => node.model.as_ref().map(|m| PathBuf::from(&m.path)),
                FileKind::ImpulseResponse => node
                    .impulse_response
                    .as_ref()
                    .map(|r| PathBuf::from(&r.path)),
            });
        let tab = self.current_instance();
        let previewer = Rc::new(preview::WindowPreview {
            tab: tab.clone(),
            block,
            placed,
            kind,
        });
        let choices = Choices::from_settings(&self.settings.borrow());
        let chosen = self.modal(|| {
            file_browser::show(
                &self.frame,
                kind,
                &initial.display().to_string(),
                block_file.as_deref(),
                choices,
                previewer,
            )
        });
        if let Some(folder) = &chosen.folder_read {
            self.remember_folder(folder_kind, folder);
        }
        if chosen.choices != choices {
            chosen.choices.write_to(&mut self.settings.borrow_mut());
            if let Err(error) = self.save_settings() {
                self.settings_not_saved(&error);
            }
        }
        (chosen.file, tab)
    }

    fn admit_model(&self, id: namplivi_core::chain::NodeId, info: ModelInfo) {
        let mut admission = info.admit(&self.consents.borrow());
        if let Admission::NeedsConsent { chain_rate } = admission {
            let answer = self.modal(|| {
                MessageDialog::builder(&self.frame, &consent_question(chain_rate), "Namplivi")
                    .with_style(MessageDialogStyle::YesNo | MessageDialogStyle::IconQuestion)
                    .build()
                    .show_modal()
            });
            if answer != ID_YES {
                return;
            }
            self.consents.borrow_mut().grant(&info.sha256, chain_rate);
            app_log::write(
                LogKind::Event,
                &format!(
                    "model rate agreed: {} at {chain_rate} Hz ({})",
                    info.path, info.sha256
                ),
            );
            // The agreement holds for this run even when it cannot be kept for the next.
            if let Err(error) = self.save_consents() {
                app_log::write(
                    LogKind::Error,
                    &match &error {
                        NotSaved::NoFolder => {
                            "model rate agreement not kept: no data folder".into()
                        }
                        NotSaved::Write { .. } => {
                            format!("model rate agreement not kept: {}", error.log_text())
                        }
                    },
                );
                self.announce(
                    Announcement::AgreementNotSaved,
                    &error.agreement_text(),
                    Priority::Urgent,
                );
            }
            admission = info.admit(&self.consents.borrow());
        }
        match admission {
            Admission::Admitted(asset) => {
                self.loudness
                    .borrow_mut()
                    .insert(info.sha256.clone(), info.loudness_db);
                let plan = engine::snapshot(&self.session.borrow().heard());
                let file = std::path::Path::new(&asset.path)
                    .file_name()
                    .map(|f| f.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let text = chosen_text(&file, &asset, info.sample_rate, info.sizes.len());
                let size = asset
                    .submodel
                    .map(|s| format!(", size {} of {}", s + 1, info.sizes.len()))
                    .unwrap_or_default();
                app_log::write(
                    LogKind::Event,
                    &format!("model {} ({}){size}", asset.path, asset.sha256),
                );
                if self
                    .session
                    .borrow_mut()
                    .set_model(id, asset, info.loudness_db)
                {
                    self.show_chain();
                    self.announce(Announcement::ModelChosen, &text, Priority::Ordinary);
                    self.reload_if_changed(&plan);
                }
            }
            Admission::Refused { model_rate } => {
                let text = refusal_text(model_rate);
                app_log::write(
                    LogKind::Error,
                    &format!("model refused: {}: {text}", info.path),
                );
                self.modal(|| {
                    MessageDialog::builder(&self.frame, &text, "Namplivi")
                        .with_style(MessageDialogStyle::OK | MessageDialogStyle::IconWarning)
                        .build()
                        .show_modal()
                });
            }
            Admission::NeedsConsent { .. } => {}
        }
    }

    /// Ctrl+R: the impulse response browser for the selected block, then the WAV file chosen set
    /// on the block and heard if the sound passes. Cancelling leaves the block as it was; a
    /// convolution block keeps its name.
    fn choose_impulse_response(&self) {
        self.browsing(|| self.choose_impulse_response_browsing());
    }

    fn choose_impulse_response_browsing(&self) {
        let Some(id) = self.session.borrow().selected().map(|n| n.id) else {
            return;
        };
        let (chosen, tab) = self.browse(FileKind::ImpulseResponse, id, None);
        // Chosen while the trial still plays: the response heard is the one set.
        if let Some(Facts::Response(asset)) = chosen {
            app_log::write(
                LogKind::Event,
                &format!("impulse response {} ({})", asset.path, asset.sha256),
            );
            let plan = engine::snapshot(&self.session.borrow().heard());
            let text = impulse::chosen_text(&asset);
            if self
                .session
                .borrow_mut()
                .set_impulse_response(id, Some(asset))
            {
                self.show_chain();
                self.announce(
                    Announcement::ImpulseResponseChosen,
                    &text,
                    Priority::Ordinary,
                );
                self.reload_if_changed(&plan);
            }
        }
        self.end_preview(&tab);
        self.page().chain.tree.set_focus();
    }

    /// The file and the name of a new convolution block: `name`, or the file's when `None` or
    /// when it is still the name the add dialog proposed. `None` when the picker or the check is
    /// cancelled, or the file refused, which is said.
    /// Adds the block chosen in the add dialog, `processor` named `name`, by `add`. A convolution
    /// first asks for its impulse response, and is not added without one.
    fn add_chosen(&self, processor: Processor, name: String, add: AddBlock) -> bool {
        match processor {
            Processor::Convolution => self.add_convolution(Some(name), add),
            _ => add(&mut self.session.borrow_mut(), processor, &name, None),
        }
    }

    /// A convolution block added by `add`, named `name`, or after its file when `None` or when it
    /// is still the name the add dialog proposed, the file chosen in the impulse response
    /// browser. The browser hears the block where `add` puts it. Nothing is added when the
    /// browser is cancelled.
    fn add_convolution(&self, name: Option<String>, add: AddBlock) -> bool {
        self.browsing(|| self.add_convolution_browsing(name, add))
    }

    fn add_convolution_browsing(&self, name: Option<String>, add: AddBlock) -> bool {
        // A chain refuses a convolution block without a response, and the preview needs the
        // whole chain `add` makes, a section around the selection included: the placeholder is
        // never heard, each trial replacing it or muting its place.
        let placeholder = ImpulseResponseAsset {
            path: String::new(),
            sha256: String::new(),
            sample_rate: namplivi_core::model::CHAIN_SAMPLE_RATE,
            channels: 1,
            frames: 1,
            cabinet: true,
        };
        let mut placed = self.session.borrow().clone();
        let proposed = proposed_name(Processor::Convolution);
        if !add(
            &mut placed,
            Processor::Convolution,
            &proposed,
            Some(placeholder),
        ) {
            return false;
        }
        let Some(block) = placed.selection() else {
            return false;
        };
        let (chosen, tab) = self.browse(
            FileKind::ImpulseResponse,
            block,
            Some(placed.chain().clone()),
        );
        let added = match chosen {
            Some(Facts::Response(asset)) => {
                app_log::write(
                    LogKind::Event,
                    &format!("impulse response {} ({})", asset.path, asset.sha256),
                );
                let name = name
                    .filter(|n| *n != proposed)
                    .unwrap_or_else(|| impulse::block_name(&asset.path));
                add(
                    &mut self.session.borrow_mut(),
                    Processor::Convolution,
                    &name,
                    Some(asset),
                )
            }
            _ => false,
        };
        if added && self.current_instance() == tab {
            // The caller publishes the project, the block added, once: going back to the chain
            // without it first would load twice.
            self.session.borrow_mut().set_preview(None);
        } else {
            self.end_preview(&tab);
        }
        added
    }

    /// Ctrl+Shift+I on a NAM block that has an impulse response: it is taken off, as one undo
    /// step. `Situation` refuses it anywhere else, a convolution block included.
    fn remove_impulse_response(&self) {
        let Some(id) = self
            .session
            .borrow()
            .selected()
            .filter(|n| n.impulse_response.is_some())
            .map(|n| n.id)
        else {
            return;
        };
        let plan = engine::snapshot(&self.session.borrow().heard());
        if self.session.borrow_mut().set_impulse_response(id, None) {
            app_log::write(LogKind::Event, "impulse response removed");
            self.show_chain();
            self.announce(
                Announcement::ImpulseResponseRemoved,
                &impulse::removed_text(),
                Priority::Ordinary,
            );
            self.reload_if_changed(&plan);
        }
    }

    /// Takes the selected delay's loop model off: its repeats no longer pass through a model.
    fn remove_loop_model(&self) {
        let Some(id) = self.session.borrow().selected().map(|n| n.id) else {
            return;
        };
        let plan = engine::snapshot(&self.session.borrow().heard());
        if self.session.borrow_mut().remove_loop_model(id) {
            app_log::write(LogKind::Event, "delay loop model removed");
            self.show_chain();
            self.announce(
                Announcement::LoopModelRemoved,
                &delay_preset::removed_text(),
                Priority::Ordinary,
            );
            self.reload_if_changed(&plan);
        }
    }

    /// The folder of the delay presets, or why there is none.
    fn delay_presets_folder(&self) -> Option<PathBuf> {
        let folder = platform::documents_folder().map(|d| delay_preset::folder(&d));
        if folder.is_none() {
            app_log::write(LogKind::Error, "delay presets: no documents folder");
        }
        folder
    }

    /// Asks a name, then keeps the selected delay's settings and loop model under it, a preset
    /// of that name replaced only once the user agrees.
    fn save_delay_preset(&self) {
        let (preset, name) = {
            let session = self.session.borrow();
            let Some(node) = session.selected() else {
                return;
            };
            let Some(preset) = delay_preset::of(node) else {
                return;
            };
            (preset, node.name.clone())
        };
        let failed = |text: String| {
            self.announce(Announcement::DelayPresetFailed, &text, Priority::Urgent);
        };
        let Some(folder) = self.delay_presets_folder() else {
            failed(delay_preset::not_saved_text());
            return;
        };
        let typed = self.modal(|| {
            let dialog = TextEntryDialog::builder(
                &self.frame,
                &delay_preset::save_prompt(),
                &delay_preset::save_title(),
            )
            .with_default_value(&name)
            .build();
            (dialog.show_modal() == ID_OK).then(|| dialog.get_value().unwrap_or_default())
        });
        let Some(typed) = typed else {
            return;
        };
        let Some(file) = delay_preset::file_name(&typed) else {
            failed(delay_preset::invalid_name_text());
            return;
        };
        let name = typed.trim().to_string();
        let path = folder.join(file);
        if path.exists() {
            let answer = self.modal(|| {
                MessageDialog::builder(
                    &self.frame,
                    &delay_preset::replace_question(&name),
                    &delay_preset::save_title(),
                )
                .with_style(MessageDialogStyle::YesNo | MessageDialogStyle::IconQuestion)
                .build()
                .show_modal()
            });
            if answer != ID_YES {
                return;
            }
        }
        let written = std::fs::create_dir_all(&folder)
            .and_then(|()| std::fs::write(&path, delay_preset::write(&preset)));
        match written {
            Ok(()) => {
                app_log::write(
                    LogKind::Event,
                    &format!("delay preset saved: {}", path.display()),
                );
                self.announce(
                    Announcement::DelayPresetSaved,
                    &delay_preset::saved_text(&name),
                    Priority::Ordinary,
                );
            }
            Err(error) => {
                app_log::write(
                    LogKind::Error,
                    &format!("delay preset not saved: {}: {error}", path.display()),
                );
                failed(delay_preset::not_saved_text());
            }
        }
    }

    /// The list of the delay presets, then the one chosen set on the selected delay in one undo
    /// step, its loop model found again as it was saved or left out.
    fn load_delay_preset(&self) {
        let Some(id) = self.session.borrow().selected().map(|n| n.id) else {
            return;
        };
        let failed = |text: String| {
            self.announce(Announcement::DelayPresetFailed, &text, Priority::Urgent);
        };
        let Some(folder) = self.delay_presets_folder() else {
            failed(delay_preset::none_saved_text());
            return;
        };
        let names = delay_preset::names(&folder);
        if names.is_empty() {
            failed(delay_preset::none_saved_text());
            return;
        }
        let chosen = self.modal(|| {
            let choices: Vec<&str> = names.iter().map(String::as_str).collect();
            let dialog = SingleChoiceDialog::builder(
                &self.frame,
                &delay_preset::load_prompt(),
                &delay_preset::load_title(),
                &choices,
            )
            .build();
            (dialog.show_modal() == ID_OK)
                .then(|| usize::try_from(dialog.get_selection()).ok())
                .flatten()
        });
        let Some(name) = chosen.and_then(|i| names.get(i)) else {
            return;
        };
        let path = folder.join(delay_preset::file_name(name).unwrap_or_default());
        let preset = std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|text| delay_preset::read(&text).map_err(|e| e.0));
        let preset = match preset {
            Ok(preset) => preset,
            Err(error) => {
                app_log::write(
                    LogKind::Error,
                    &format!("delay preset unreadable: {}: {error}", path.display()),
                );
                failed(delay_preset::unreadable_text(name));
                return;
            }
        };
        let model = preset.model.as_ref().and_then(|saved| {
            let found = self.found_again(saved);
            if found.is_none() {
                let file = std::path::Path::new(&saved.path)
                    .file_name()
                    .map(|f| f.to_string_lossy().into_owned())
                    .unwrap_or_default();
                app_log::write(
                    LogKind::Error,
                    &format!("delay preset model not found again: {}", saved.path),
                );
                let shortcut = self
                    .registry
                    .get(CommandId::LoadModel)
                    .chord
                    .map(|c| c.written(self.registry.platform()))
                    .unwrap_or_default();
                failed(delay_preset::model_missing_text(&file, &shortcut));
            }
            found
        });
        let plan = engine::snapshot(&self.session.borrow().heard());
        if self
            .session
            .borrow_mut()
            .apply_delay_preset(id, &preset, model)
        {
            app_log::write(
                LogKind::Event,
                &format!("delay preset set: {}", path.display()),
            );
            self.show_chain();
            self.announce(
                Announcement::DelayPresetLoaded,
                &delay_preset::loaded_text(name),
                Priority::Ordinary,
            );
            self.reload_if_changed(&plan);
        }
    }

    /// The model `saved` as it was saved: the same file, unchanged, at the same size, its sample
    /// rate still agreed to. `None` otherwise.
    fn found_again(&self, saved: &ModelAsset) -> Option<ModelAsset> {
        let info = nam_file::inspect(std::path::Path::new(&saved.path)).ok()?;
        let info = match saved.submodel {
            Some(size) => info.at_size(usize::from(size))?,
            None => info,
        };
        match info.admit(&self.consents.borrow()) {
            Admission::Admitted(asset) if asset.sha256.eq_ignore_ascii_case(&saved.sha256) => {
                Some(asset)
            }
            _ => None,
        }
    }

    /// The tree and the parameters pane brought up to the session, and the menu's commands
    /// enabled as they may run.
    fn show_chain(&self) {
        {
            let session = self.session.borrow();
            self.page().chain.sync(session.chain(), session.selection());
            self.page().show_input_mode(session.input_mode());
        }
        self.sync_pane();
        self.refresh_menu();
    }

    /// The parameters pane brought up to the selection. A focus left on a row that went goes to
    /// the tree; one on a row now greyed stays in the pane, on a neighbour that acts.
    fn sync_pane(&self) {
        let kept = {
            let session = self.session.borrow();
            let page = self.page();
            let pane = page.pane.sync(session.chain(), session.selection());
            let compact = page.compact.sync(session.chain(), session.selection());
            pane && compact
        };
        // The page's height follows the settings shown: the window shares the room again.
        if let Some(panel) = self.notebook.get_parent() {
            panel.layout();
        }
        if !kept {
            self.page().chain.tree.set_focus();
        }
    }

    /// A chord that changes the chain does nothing from the parameters pane except Ctrl+Z and
    /// Ctrl+Y while no text waits to be accepted. Chosen in the menu, it runs: what tells them
    /// apart is whether the chord is held as the command arrives.
    fn typing_holds(&self, id: CommandId) -> bool {
        let command = self.registry.get(id);
        self.typing_takes(id)
            && command
                .chord
                .into_iter()
                .chain(command.aliases.iter().copied())
                .any(platform::chord_held)
    }

    /// Whether a setting of the pane has the focus and keeps `id`'s chord from the chain: Ctrl+Z
    /// and Ctrl+Y still undo a parameter's step there while no text is typed.
    fn typing_takes(&self, id: CommandId) -> bool {
        key_fate::typing_takes(&self.registry, id, self.key_focus())
    }

    /// What has the focus in the window, as the fate of a key depends on it.
    fn key_focus(&self) -> Focus {
        if self.page().settings().setting_has_focus() {
            Focus::Setting {
                drafting: self.page().pane.drafting(),
            }
        } else {
            Focus::Elsewhere
        }
    }

    /// Accepts the text typed in the focused setting, if any: `false` when it is refused.
    fn accept_draft(&self) -> bool {
        match self.page().pane.draft() {
            Some((address, text)) => self.commit_parameter(address, &text),
            None => true,
        }
    }

    fn parameter_event(&self, event: PaneEvent) {
        match event {
            PaneEvent::Step {
                address,
                direction,
                coarse,
            } => self.step_parameter(address, direction, coarse),
            PaneEvent::StepReleased => self.session.borrow_mut().end_gesture(true),
            PaneEvent::Commit {
                address,
                text,
                then,
            } => {
                let accepted =
                    !self.page().pane.drafting() || self.commit_parameter(address, &text);
                if accepted {
                    self.page().pane.navigate(then);
                }
            }
            PaneEvent::Choose { address, value } => self.choose_parameter(address, value),
            PaneEvent::Leave => {
                // A gesture still held is taken back; text typed is given up.
                let plan = engine::snapshot(&self.session.borrow().heard());
                self.session.borrow_mut().end_gesture(false);
                self.page().pane.forget_draft();
                self.sync_pane();
                self.reload_if_changed(&plan);
                self.page().chain.tree.set_focus();
            }
        }
        self.refresh_menu();
    }

    /// Sets `address` to `value` through the session, one undo step, or the gesture's within a
    /// gesture, then shows it and sends it to the engine in place.
    fn set_parameter(&self, address: ParameterAddress, value: f64) {
        let plan = engine::snapshot(&self.session.borrow().heard());
        let changed = self.session.borrow_mut().set_parameter(address, value);
        if let Err(error) = changed {
            app_log::write(LogKind::Error, &format!("parameter {address:?}: {error:?}"));
        }
        self.sync_pane();
        self.reload_if_changed(&plan);
    }

    /// Up or Down, Page Up or Page Down in a field: one step, fine or coarse, within the gesture
    /// of a held key. Text typed is accepted first.
    fn step_parameter(&self, address: ParameterAddress, direction: i32, coarse: bool) {
        if self.page().pane.drafting() && !self.accept_draft() {
            return;
        }
        let next = {
            let session = self.session.borrow();
            let Some(node) = session.chain().node(address.node) else {
                return;
            };
            let Some(descriptor) = parameters::find(node, address.id) else {
                return;
            };
            let value = node.parameters.value(descriptor);
            let next = descriptor.step(value, direction, coarse);
            if next == value {
                return;
            }
            next
        };
        {
            let mut session = self.session.borrow_mut();
            if !session.gesture_active() {
                session.begin_gesture(address);
            }
        }
        self.set_parameter(address, next);
    }

    /// Enter, Tab, Up, Down or a save, with text typed in a field: the text, accepted or
    /// refused with the limits said.
    fn commit_parameter(&self, address: ParameterAddress, text: &str) -> bool {
        let descriptor = {
            let session = self.session.borrow();
            session
                .chain()
                .node(address.node)
                .and_then(|node| parameters::find(node, address.id))
        };
        let Some(descriptor) = descriptor else {
            return true;
        };
        match descriptor.parse(text) {
            Ok(value) => {
                self.session.borrow_mut().end_gesture(true);
                self.page().pane.forget_draft();
                self.set_parameter(address, value);
                true
            }
            Err(_) => {
                self.modal(|| refuse_typed_value(&self.frame, descriptor, text));
                self.page().pane.focus_row(address);
                false
            }
        }
    }

    /// A box ticked or a choice made. A refused Normalized leaves the list on the mode in force.
    fn choose_parameter(&self, address: ParameterAddress, value: f64) {
        if self.normalized_refused(address, value) {
            self.sync_pane();
            return;
        }
        self.session.borrow_mut().end_gesture(true);
        self.set_parameter(address, value);
    }

    /// Whether setting `value` at `address` is Normalized without the model's reference
    /// loudness it needs: then the reason is said, and nothing is set.
    fn normalized_refused(&self, address: ParameterAddress, value: f64) -> bool {
        if address.id != parameters::OUTPUT_MODE || value != parameters::NORMALIZED {
            return false;
        }
        let model = self
            .session
            .borrow()
            .chain()
            .node(address.node)
            .and_then(|n| n.model.clone());
        let loudness = model.map(|asset| self.model_loudness(&asset));
        let Some(refusal) = parameters::normalization(loudness).refusal_text() else {
            return false;
        };
        app_log::write(LogKind::Event, &refusal);
        self.announce(
            Announcement::NormalizedUnavailable,
            &refusal,
            Priority::Ordinary,
        );
        true
    }

    /// The reference loudness `asset` declares, read from its file the first time. A file that
    /// cannot be read, or changed since it was chosen, gives none.
    fn model_loudness(&self, asset: &namplivi_core::model::ModelAsset) -> Option<f64> {
        if let Some(known) = self.loudness.borrow().get(&asset.sha256) {
            return *known;
        }
        let loudness = match nam_file::inspect(std::path::Path::new(&asset.path)) {
            Ok(info) if info.sha256 == asset.sha256 => info.loudness_db,
            Ok(_) => None,
            Err(error) => {
                app_log::write(LogKind::Error, &format!("{}: {error}", asset.path));
                None
            }
        };
        self.loudness
            .borrow_mut()
            .insert(asset.sha256.clone(), loudness);
        loudness
    }

    /// Greys, while a menu is open, what cannot act now, and enables every item again as the last
    /// menu closes: Windows drops the accelerator of a greyed item, and the shortcut of a command
    /// that cannot act still says why it refuses.
    fn refresh_menu(&self) {
        let Some(bar) = self.frame.get_menu_bar() else {
            return;
        };
        let open = self.menus_open.get() > 0 && platform::in_menu_mode();
        if !open && !self.greyed.get() {
            return;
        }
        self.greyed.set(open);
        self.with_situation(|situation| {
            for command in self.registry.commands().iter().filter(|c| c.menu.is_some()) {
                bar.enable_item(
                    menu_id(&self.registry, command.id),
                    !open || situation.available(command.id),
                );
            }
        });
    }

    /// Asks for the type and the name of a new block, `initial` the type selected: every type the
    /// engine plays is offered.
    fn ask_new_block(&self, title: &str, initial: Processor) -> Option<(Processor, String)> {
        let types = addable(self.features());
        self.modal(|| add_dialog::ask(&self.frame, title, &types, initial))
    }

    /// Asks for a name in a dialog, `initial` selected, until `validate` accepts it or the user
    /// cancels. A refused name is said in a message over the dialog, which stays open. Characters
    /// typed in the field are text, never the buttons' mnemonics.
    fn ask_name(
        &self,
        title: &str,
        initial: &str,
        validate: impl Fn(&str) -> Result<String, NameError> + 'static,
    ) -> Option<String> {
        self.modal(|| {
            let dialog = Dialog::builder(&self.frame, title).build();
            answer_emergency_mute(&dialog);
            let panel = Panel::builder(&dialog).build();
            panel.set_label("");
            let caption = StaticText::builder(&panel)
                .with_label(&name_label_text())
                .build();
            let field = TextCtrl::builder(&panel).with_value(initial).build();
            field.set_max_length(namplivi_core::chain::MAX_NAME);
            let ok = Button::builder(&panel)
                .with_id(ID_OK)
                .with_label(&t("&OK"))
                .build();
            let cancel = Button::builder(&panel)
                .with_id(ID_CANCEL)
                .with_label(&t("&Cancel"))
                .build();
            ok.set_default();
            dialog.set_escape_id(ID_CANCEL);

            let buttons = BoxSizer::builder(Orientation::Horizontal).build();
            buttons.add(&ok, 0, SizerFlag::All, 8);
            buttons.add(&cancel, 0, SizerFlag::All, 8);
            let sizer = BoxSizer::builder(Orientation::Vertical).build();
            sizer.add(&caption, 0, SizerFlag::All, 8);
            sizer.add(
                &field,
                0,
                SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right,
                8,
            );
            sizer.add_sizer(&buttons, 0, SizerFlag::AlignRight, 0);
            panel.set_sizer(sizer, true);
            let dialog_sizer = BoxSizer::builder(Orientation::Vertical).build();
            dialog_sizer.add(&panel, 1, SizerFlag::Expand, 0);
            dialog.set_sizer_and_fit(dialog_sizer, true);
            dialog.centre();

            let accepted = Rc::new(RefCell::new(None));
            let chosen = accepted.clone();
            let caption_text = title.to_string();
            // Enter in the field presses this default button too.
            ok.on_click(move |event| {
                // Consumed: the dialog's own OK handler would close it whatever the name.
                event.event.skip(false);
                match validate(&field.get_value()) {
                    Ok(name) => {
                        *chosen.borrow_mut() = Some(name);
                        dialog.end_modal(ID_OK);
                    }
                    Err(_) => {
                        MessageDialog::builder(
                            &dialog,
                            &t(
                                "Enter a name with 1 to 120 characters, no line breaks, and different from the other names at this level of the chain."
                            ),
                            &caption_text,
                        )
                        .with_style(MessageDialogStyle::OK | MessageDialogStyle::IconWarning)
                        .build()
                        .show_modal();
                        field.set_focus();
                        field.select_all();
                    }
                }
            });
            field.set_focus();
            field.select_all();
            let shown = dialog.show_modal();
            dialog.destroy();
            let name = accepted.borrow_mut().take();
            name.filter(|_| shown == ID_OK)
        })
    }

    fn save_settings(&self) -> Result<(), NotSaved> {
        let path = self.settings_path.as_ref().ok_or(NotSaved::NoFolder)?;
        let failed = |path: &std::path::Path, error| NotSaved::Write {
            path: path.to_path_buf(),
            error,
        };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| failed(dir, e))?;
        }
        std::fs::write(path, self.settings.borrow().to_text()).map_err(|e| failed(path, e))
    }

    fn save_consents(&self) -> Result<(), NotSaved> {
        let path = self.consents_path.as_ref().ok_or(NotSaved::NoFolder)?;
        self.consents
            .borrow()
            .write(path)
            .map_err(|error| NotSaved::Write {
                path: path.clone(),
                error,
            })
    }

    /// The path goes to the log only; the user hears the reason.
    fn settings_not_saved(&self, error: &NotSaved) {
        app_log::write(LogKind::Error, &error.log_text());
        self.announce(
            Announcement::SettingsNotSaved,
            &error.text(),
            Priority::Urgent,
        );
    }

    /// Ticks the menu items of the announcement settings as the policy has them, whichever way
    /// the command came: menu, chord or palette.
    fn check_settings(&self) {
        let Some(bar) = self.frame.get_menu_bar() else {
            return;
        };
        let policy = self.policy.borrow();
        let level = CommandId::Verbosity(policy.verbosity());
        bar.check_item(menu_id(&self.registry, level), true);
        bar.check_item(
            menu_id(&self.registry, CommandId::DetailedJournal),
            app_log::detailed(),
        );
        bar.check_item(
            menu_id(&self.registry, CommandId::CompactSettings),
            self.compact.get(),
        );
    }

    /// Ctrl+J: the Journal's window, on its newest event, the one most likely missed; the one
    /// already open brought forward, its selection kept. Closing it gives the focus back to where
    /// Ctrl+J was last pressed in the main window.
    fn go_to_journal(&self) {
        let in_journal = self.journal_has_focus();
        let origin = (!in_journal).then(|| self.origin());
        if let Some((window, kept)) = self.journal.borrow_mut().as_mut() {
            if let Some(origin) = origin {
                *kept = origin;
            }
            window.bring_forward();
            return;
        }
        self.sync_journal();
        let own = self.registry.get(CommandId::Journal).chord;
        let window = JournalWindow::open(&self.frame, own, |action| {
            crate::with_window(|w| w.journal_action(action));
        });
        window.dialog.on_activate(|event| {
            if let WindowEventData::Activate(data) = &event {
                let active = data.is_active();
                crate::with_window(|w| {
                    w.journal_active.set(active);
                    w.gate.borrow_mut().focus_changed(w.now());
                });
            }
            event.skip(true);
        });
        *self.journal.borrow_mut() = Some((window.clone(), origin.unwrap_or(Origin::Chain)));
        window.show(self.policy.borrow().journal());
    }

    pub(crate) fn journal_action(&self, action: journal_window::Action) {
        match action {
            journal_window::Action::Close => self.close_journal(true),
            journal_window::Action::ShowEntry => self.show_journal_entry(),
        }
    }

    /// Closes the Journal's window, if open, the focus back where Ctrl+J was pressed if `restore`.
    fn close_journal(&self, restore: bool) {
        let Some((window, origin)) = self.journal.borrow_mut().take() else {
            return;
        };
        window.close();
        self.journal_active.set(false);
        if restore {
            self.restore(origin);
        }
    }

    fn journal_window(&self) -> Option<Rc<JournalWindow>> {
        self.journal
            .borrow()
            .as_ref()
            .map(|(window, _)| window.clone())
    }

    fn journal_has_focus(&self) -> bool {
        self.journal_active.get() && self.journal.borrow().is_some()
    }

    /// Lists in the Journal what the log took since the last call: the errors, and the technical
    /// entries while the Detailed journal is on. Called before each event is published, so that
    /// the Journal keeps the order they came in.
    fn take_written(&self) {
        let written = app_log::take_for_journal();
        if written.is_empty() {
            return;
        }
        let mut policy = self.policy.borrow_mut();
        for entry in written {
            policy.publish(
                Event::journal_only(EventKey::JOURNAL, &technical_text(entry.kind, &entry.text)),
                self.now(),
                entry.time,
            );
        }
    }

    /// Brings the Journal in step with the log, and its window, if open, with the Journal, its
    /// selection kept.
    pub fn sync_journal(&self) {
        self.take_written();
        if let Some(window) = self.journal_window() {
            window.sync(self.policy.borrow().journal());
        }
    }

    /// Enter in the Journal: the selected event in full, to read, select and copy.
    fn show_journal_entry(&self) {
        let Some(window) = self.journal_window() else {
            return;
        };
        let selected = window.selected().and_then(|sequence| {
            let policy = self.policy.borrow();
            policy
                .journal()
                .find(|e| e.sequence == sequence)
                .map(entry_text)
        });
        let body = selected.unwrap_or_else(|| t("The journal is empty."));
        self.modal(|| {
            show_text(
                &window.dialog,
                &t("Journal event"),
                &t("&Event text"),
                &body,
                &t("&Close"),
                TextHelp::Opens,
            )
        });
        window.focus_list();
    }

    /// The Detailed journal, switched: applied at once to the log and the Journal, kept in the
    /// settings, and said.
    fn switch_detailed_journal(&self) {
        let on = !app_log::detailed();
        app_log::set_detailed(on);
        self.check_settings();
        journal::set_detailed(&mut self.settings.borrow_mut(), on);
        if let Err(error) = self.save_settings() {
            self.settings_not_saved(&error);
        }
        self.announce(
            Announcement::DetailedJournal,
            &journal::detailed_answer(on),
            Priority::Ordinary,
        );
    }

    /// The Explorer on the data folder, the diagnostic log selected.
    fn open_log_folder(&self) {
        let opened = self
            .log_path
            .as_deref()
            .is_some_and(platform::show_in_file_manager);
        if !opened {
            app_log::write(
                LogKind::Error,
                &format!("log folder not opened: {:?}", self.log_path),
            );
        }
    }

    /// Help > Manual: the manual of the interface's language, written to the data folder, then
    /// opened in the browser. Written again each time, so that it is always this version's.
    fn open_manual(&self) {
        let language = self.language.borrow().clone();
        let opened = match &self.data_folder {
            None => Err(t("Namplivi has no data folder.")),
            Some(folder) => {
                let path = folder.join(manual::file_name(&language));
                std::fs::write(&path, manual::page(&language, self.registry.platform()))
                    .map_err(|e| e.to_string())
                    .and_then(|()| {
                        if platform::open_in_browser(&path.display().to_string()) {
                            Ok(())
                        } else {
                            Err(t("Windows did not open the browser."))
                        }
                    })
            }
        };
        if let Err(reason) = opened {
            app_log::write(LogKind::Error, &format!("manual not opened: {reason}"));
            self.announce(
                Announcement::ManualNotOpened,
                &fill(&t("The manual did not open: {0}"), &[&reason]),
                Priority::Urgent,
            );
        }
    }

    /// The outcomes of the plugins' installation, once they arrive: a failure is said, an
    /// installation goes to the Journal.
    fn pulse_plugins(&self) {
        let arrived = match self.plugins.borrow().as_ref().map(Receiver::try_recv) {
            None | Some(Err(std::sync::mpsc::TryRecvError::Empty)) => return,
            Some(Ok(outcomes)) => outcomes,
            Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => {
                app_log::write(
                    LogKind::Error,
                    "plugins: their installation ended without an outcome",
                );
                Vec::new()
            }
        };
        *self.plugins.borrow_mut() = None;
        use platform::plugins::Outcome;
        for outcome in arrived {
            match outcome {
                Outcome::Installed(format) => self.journal(&fill(
                    // TRANSLATORS: {0} is the plugin's format, VST3 or Audio Unit, never translated.
                    &t("{0} plugin installed for your audio applications."),
                    &[format.name()],
                )),
                Outcome::Updated(format) => self.journal(&fill(
                    // TRANSLATORS: {0} is the plugin's format, VST3 or Audio Unit, never translated.
                    &t("{0} plugin updated to this version of Namplivi."),
                    &[format.name()],
                )),
                Outcome::Failed(format, reason) => self.announce(
                    Announcement::PluginsNotInstalled,
                    &fill(
                        // TRANSLATORS: {0} is the plugin's format, VST3 or Audio Unit, never
                        // translated; {1} is the reason the system gave, as it gave it.
                        &t("The {0} plugin could not be installed: {1}"),
                        &[format.name(), reason.as_str()],
                    ),
                    Priority::Urgent,
                ),
                Outcome::PathNotRecorded => self.announce(
                    Announcement::PluginsNotInstalled,
                    &t("The plugin may not find Namplivi: its location could not be recorded."),
                    Priority::Urgent,
                ),
            }
        }
    }

    /// Help > About: a read-only text the reading keys work in, closed by Escape.
    fn show_about(&self) {
        let body = about::about_text(platform::current());
        self.modal(|| {
            show_text(
                &self.frame,
                &about::title(),
                &t("&About text"),
                &body,
                &t("&Close"),
                TextHelp::Opens,
            )
        });
    }

    /// Ctrl+Shift+P: the palette, then what was chosen in it, from where the user was. The focus
    /// goes back there first; a block or a setting chosen takes it on.
    fn show_palette(&self) {
        let origin = self.origin();
        let setting = self.page().pane.focused_address();
        let chosen = self.modal(|| {
            palette_dialog::show(&self.frame, |query| {
                crate::with_window(|w| w.palette_search(query)).unwrap_or_default()
            })
        });
        let back = || match setting {
            Some(address) => self.page().pane.focus_row(address),
            None => self.restore(origin),
        };
        back();
        let Some(entry) = chosen else {
            return;
        };
        app_log::write(LogKind::Command, &format!("palette {:?}", entry.target));
        match entry.target {
            Target::Command(id) => self.run(id),
            Target::Help(_) => {
                self.modal(|| {
                    show_text(
                        &self.frame,
                        &t("Command help"),
                        &t("&Help text"),
                        &entry.detail,
                        &t("&Close"),
                        TextHelp::Opens,
                    )
                });
                back();
            }
            Target::Block(id) => {
                if self.session.borrow_mut().select(Some(id)) {
                    self.show_chain();
                    self.page().chain.tree.set_focus();
                }
            }
            Target::Parameter(id) => {
                let node = self.session.borrow().selection();
                if let Some(node) = node {
                    self.page().pane.focus_row(ParameterAddress { node, id });
                }
            }
        }
    }

    /// What the palette finds for `query`, from the registry, the chain and the selection now.
    fn palette_search(&self, query: &str) -> Vec<palette::Entry> {
        self.with_situation(|situation| {
            let session = situation.tabs.current().session();
            let available = |id: CommandId| situation.available(id);
            let checked = |id: CommandId| self.checked(id);
            let context = palette::Context {
                registry: &self.registry,
                chain: session.chain(),
                selection: session.selection(),
                available: &available,
                checked: &checked,
            };
            palette::search(&context, query)
        })
    }

    /// Whether a command is ticked in its menu: the announcement level, the language of the next
    /// start.
    fn checked(&self, id: CommandId) -> bool {
        self.registry.get(id).kind != MenuKind::Normal
            && self
                .frame
                .get_menu_bar()
                .is_some_and(|bar| bar.is_item_checked(menu_id(&self.registry, id)))
    }

    /// Runs a file browser's command, `run`, its tab kept in front throughout.
    fn browsing<R>(&self, run: impl FnOnce() -> R) -> R {
        self.browsing.set(self.browsing.get() + 1);
        let result = run();
        self.browsing.set(self.browsing.get() - 1);
        result
    }

    fn modal<R>(&self, show: impl FnOnce() -> R) -> R {
        self.modal_depth.set(self.modal_depth.get() + 1);
        let result = show();
        self.modal_depth.set(self.modal_depth.get() - 1);
        self.gate.borrow_mut().focus_changed(self.now());
        result
    }

    /// Something the application says: the result of a command, a failure, an audio event. The
    /// log records its entry into the queue, then its delivery, as it was worded then, or its drop.
    fn announce(&self, announcement: Announcement, text: &str, priority: Priority) {
        self.take_written();
        app_log::event(text);
        self.policy.borrow_mut().publish(
            Event::spoken(announcement, text, priority),
            self.now(),
            app_log::local_now(),
        );
        self.write_traces();
    }

    /// Writes to the log the moments the announcements went through since the last call.
    fn write_traces(&self) {
        let traces = self.policy.borrow_mut().take_traces();
        for trace in traces {
            let (kind, text) = trace.log_entry();
            app_log::write(kind, &text);
        }
    }

    /// Something the screen reader already covers, or nobody needs to hear: the journal and the
    /// log only.
    fn journal(&self, text: &str) {
        self.take_written();
        app_log::event(text);
        self.policy.borrow_mut().publish(
            Event::journal_only(EventKey::JOURNAL, text),
            self.now(),
            app_log::local_now(),
        );
    }

    fn refresh_speech(&self) {
        let changed = self.voice.borrow_mut().as_mut().and_then(Voice::refresh);
        if let Some(name) = changed {
            let name = name.unwrap_or_else(|| t("no reader available"));
            self.journal(&fill(&t("Speech channel: {0}."), &[&name]));
        }
    }

    fn pulse(&self) {
        // The menus may close after their last close event, still in their loop.
        if self.greyed.get() && !platform::in_menu_mode() {
            self.menus_open.set(0);
            self.refresh_menu();
        }
        self.refresh_speech();
        self.sync_journal();
        self.pulse_audio();
        self.pulse_channel();
        self.pulse_meter(self.now());
        self.pulse_updates();
        self.pulse_plugins();
        // Read after the meter, which may announce: an announcement published later than the
        // `now` this pulse hands over with would be younger than zero, which the policy's
        // subtractions do not survive.
        let now = self.now();
        let control_down = get_key_state(match SpeechGate::quiet_key(platform::current()) {
            QuietKey::Ctrl => WXK_CONTROL,
            QuietKey::MacControl => WXK_RAW_CONTROL,
        });
        // The meter's and the Journal's windows leave the main one usable: what is said is heard
        // from them too.
        let available = (self.active.get() || self.meter_active.get() || self.journal_active.get())
            && !self.menu_open.get()
            && self.modal_depth.get() == 0;
        // One utterance per pulse, whichever the voice.
        let gate_open = self.gate.borrow_mut().can_dispatch(now, control_down);
        let Some(lowest) = due(available, gate_open) else {
            return;
        };
        self.hand_over(lowest, now);
    }

    /// Hands the next utterance of priority `lowest` or above to the voice, and writes its
    /// delivery, or why no voice said it, to the log.
    fn hand_over(&self, lowest: Priority, now: u64) {
        let aggregated = t("{0} ({1} occurrences.)");
        let aggregate = |text: &str, count: usize| fill(&aggregated, &[text, &count.to_string()]);
        let message = self
            .policy
            .borrow_mut()
            .take_at_least(lowest, now, aggregate);
        // What expired on the way is written before what is said.
        self.write_traces();
        let Some(message) = message else {
            return;
        };
        let urgent = message.priority == Priority::Urgent;
        // The voice that said it, or why none did.
        let said = match self.voice.borrow_mut().as_mut() {
            Some(voice) => {
                let name = voice.name().unwrap_or_default();
                voice.say(&message.text, urgent).map(|()| name)
            }
            None => Err("no speech channel".into()),
        };
        match said {
            Ok(voice) => {
                self.policy.borrow_mut().delivered(&message, &voice);
                self.write_traces();
            }
            Err(error) => {
                self.policy.borrow_mut().unspoken(&message);
                self.write_traces();
                app_log::write(LogKind::Error, &format!("speech: {error}"));
                self.journal(&fill(
                    &t("Announcement not delivered: {0}"),
                    &[&message.text],
                ));
            }
        }
    }
}

/// Under which key a refusal is announced.
/// The chord as wx-utils takes it: the modifiers and the key's English name.
/// wxWidgets' `wxID_PREFERENCES`, which wxdragon does not name.
const ID_PREFERENCES: i32 = 5022;

/// The menu id of `id`: its place in the registry, or on a Mac the stock id of its role, by which
/// wxWidgets moves the item to the application menu and sends it the system's own item.
fn menu_id(registry: &Registry, id: CommandId) -> i32 {
    match registry.app_menu_role(id) {
        Some(Role::About) => ID_ABOUT,
        Some(Role::Preferences) => ID_PREFERENCES,
        Some(Role::Quit) => ID_EXIT,
        None => FIRST_COMMAND_ID + i32::try_from(registry.index_of(id)).expect("few commands"),
    }
}

fn command_for_menu_id(registry: &Registry, menu_id: i32) -> Option<CommandId> {
    let by_role = registry.commands().iter().find(|c| {
        registry.app_menu_role(c.id).is_some() && self::menu_id(registry, c.id) == menu_id
    });
    if let Some(command) = by_role {
        return Some(command.id);
    }
    let index = usize::try_from(menu_id.checked_sub(FIRST_COMMAND_ID)?).ok()?;
    registry
        .at(index)
        .filter(|c| registry.app_menu_role(c.id).is_none())
        .map(|c| c.id)
}

/// How a chosen block is added: in series or in parallel.
type AddBlock = fn(&mut Session, Processor, &str, Option<ImpulseResponseAsset>) -> bool;

/// Adds `processor` named `name` as [`Session::add_block`] does; a convolution plays `response`.
fn add_in_series(
    session: &mut Session,
    processor: Processor,
    name: &str,
    response: Option<ImpulseResponseAsset>,
) -> bool {
    match response {
        Some(response) => session.add_convolution(name, response).is_ok(),
        None => session.add_block(processor, name).is_ok(),
    }
}

/// Adds `processor` named `name` in a new lane, as [`Session::add_parallel`] does; a convolution
/// plays `response`.
fn add_in_parallel(
    session: &mut Session,
    processor: Processor,
    name: &str,
    response: Option<ImpulseResponseAsset>,
) -> bool {
    let (parallel, lane) = (t("Parallel"), t("Lane"));
    match response {
        Some(response) => session
            .add_parallel_convolution(name, response, &parallel, &lane)
            .is_some(),
        None => session
            .add_parallel(processor, name, &parallel, &lane)
            .is_some(),
    }
}

/// The menu bar, built from the registry: one menu per [`MenuId`], each command with its label,
/// its accelerator after the tab, and its help; `language`, the one in use, ticked.
fn menu_bar(
    registry: &Registry,
    languages: &[LanguageInfo],
    language: &str,
    verbosity: Verbosity,
    detailed: bool,
    compact: bool,
) -> MenuBar {
    let mut bar = MenuBar::builder();
    for menu in MenuId::ALL {
        let built = menu_of(registry, registry.menu_entries(menu), None);
        bar = bar.append(built, &menu_title(menu));
    }
    let bar = bar.build();
    if let Some(index) = languages.iter().position(|l| l.code == language) {
        let index = u8::try_from(index).expect("fewer than 256 languages");
        bar.check_item(menu_id(registry, CommandId::Language(index)), true);
    }
    let level = CommandId::Verbosity(verbosity);
    bar.check_item(menu_id(registry, level), true);
    bar.check_item(menu_id(registry, CommandId::DetailedJournal), detailed);
    bar.check_item(menu_id(registry, CommandId::CompactSettings), compact);
    bar
}

/// A chain item's context menu: the registry's [`Registry::context_menu`], each menu a submenu
/// under its menu bar title, each command enabled only if `situation` lets it act.
fn context_menu(registry: &Registry, situation: &Situation<'_, Origin>) -> Menu {
    let built = Menu::builder().build();
    for (bar_menu, entries) in registry.context_menu() {
        let inner = menu_of(registry, entries, Some(situation));
        built.append_submenu(inner, &menu_title(bar_menu), "");
    }
    built
}

/// A menu holding `entries`: each command as [`append_command`] puts it, each submenu as a menu
/// of its own under its title, each separator.
fn menu_of(
    registry: &Registry,
    entries: Vec<MenuEntry<'_>>,
    situation: Option<&Situation<'_, Origin>>,
) -> Menu {
    let built = Menu::builder().build();
    for entry in entries {
        match entry {
            MenuEntry::Command(command) => append_command(&built, registry, command, situation),
            MenuEntry::Submenu(submenu, commands) => {
                let inner = Menu::builder().build();
                for command in commands {
                    append_command(&inner, registry, command, situation);
                }
                built.append_submenu(inner, &submenu_title(submenu), "");
            }
            MenuEntry::Separator => built.append_separator(),
        }
    }
    built
}

/// Appends `command` to `menu` with its text, its help and its kind; with a `situation`, enabled
/// only if the situation lets it act. Radio items that follow each other form one group.
fn append_command(
    menu: &Menu,
    registry: &Registry,
    command: &Command,
    situation: Option<&Situation<'_, Origin>>,
) {
    let kind = match command.kind {
        MenuKind::Normal => ItemKind::Normal,
        MenuKind::Radio => ItemKind::Radio,
        MenuKind::Check => ItemKind::Check,
    };
    let id = menu_id(registry, command.id);
    menu.append(
        id,
        &menu_text(&registry.menu_label(command.id), command),
        &command_help(command.id, registry.platform()),
        kind,
    );
    if let Some(situation) = situation {
        menu.enable_item(id, situation.available(command.id));
    }
}

/// A menu item's text: `label`, then the command's chord after a tab, which Windows reads as its
/// accelerator.
fn menu_text(label: &str, command: &Command) -> String {
    match command.chord {
        Some(chord) => format!("{label}\t{}", chord.accelerator()),
        None => label.to_string(),
    }
}

fn tabs_label_text() -> String {
    t("Tabs")
}

fn chain_label_text() -> String {
    t("&Chain")
}

fn input_mode_label_text() -> String {
    t("Input mode")
}

pub fn name_label_text() -> String {
    t("Block &name (1 to 120 characters)")
}

/// Refuses `text`, typed for `descriptor`: the log records it and a message box over `parent`
/// gives the limits, the same from the pane and from the compact settings.
pub fn refuse_typed_value(parent: &dyn WxWidget, descriptor: &parameters::Descriptor, text: &str) {
    app_log::write(
        LogKind::Event,
        &format!("{}: {text:?} refused", descriptor.id),
    );
    MessageDialog::builder(parent, &descriptor.refusal_text(), "Namplivi")
        .with_style(MessageDialogStyle::OK | MessageDialogStyle::IconWarning)
        .build()
        .show_modal();
}

/// Lets the audio commands' chords answer in `dialog`, a text field's focus included: the
/// frame's accelerators do not reach a modal dialog. Every other key stays the dialog's.
pub fn answer_emergency_mute(dialog: &Dialog) {
    dialog.on_char_hook(|event| {
        let mut handled = false;
        if let WindowEventData::Keyboard(key) = &event {
            let key = &key.event;
            if let Some(chord) = chord_of(key) {
                handled = answer_audio_chord(chord);
            }
        }
        event.skip(!handled);
    });
}

/// Runs the audio command of `chord` from a dialog, if it is one (`answer_in_dialog`). A
/// dialog's own key handler calls it too: a key posted to a control, as a test posts it,
/// never goes through the char hook. Whether it was run.
pub fn answer_audio_chord(chord: Chord) -> bool {
    crate::with_window(|w| w.answer_in_dialog(chord)).unwrap_or(false)
}

/// The chord of a key event, for Space, Delete, Backspace (the Mac's Delete), Enter, Tab, a
/// letter, a digit, a printable sign or F1 to F24; `None` for any other key. On a Mac, Ctrl is
/// Command and the Control key is read from the system's own flags.
pub(crate) fn chord_of(key: &KeyEventData) -> Option<Chord> {
    let code = key.get_key_code()?;
    let key_of = match code {
        WXK_SPACE => Key::Space,
        WXK_DELETE => Key::Delete,
        WXK_BACK => Key::Back,
        WXK_RETURN => Key::Enter,
        WXK_TAB => Key::Tab,
        c @ (0x30..=0x39 | 0x41..=0x5A) => Key::Char(char::from_u32(c as u32)?),
        c if (WXK_F1..=WXK_F24).contains(&c) => Key::F(u8::try_from(c - WXK_F1 + 1).ok()?),
        c => {
            let sign = char::from_u32(u32::try_from(c).ok()?)?;
            if !sign.is_ascii_punctuation() || sign == '+' {
                return None;
            }
            Key::Char(sign)
        }
    };
    Some(Chord {
        ctrl: key.control_down(),
        mac_control: platform::mac_control_down(key.get_raw_key_flags()),
        alt: key.alt_down(),
        shift: key.shift_down(),
        key: key_of,
    })
}

/// A dialog showing `body` in a read-only, multi-line field the reading keys work in, so the
/// text can be read line by line, selected and copied. Escape and the Close button close it; F1
/// does what `help` says.
pub(crate) fn show_text(
    parent: &dyn WxWidget,
    title: &str,
    label: &str,
    body: &str,
    close: &str,
    help: TextHelp,
) {
    let dialog = Dialog::builder(parent, title).with_size(700, 500).build();
    answer_emergency_mute(&dialog);
    let _help = match help {
        TextHelp::Opens => crate::help_keys::register(dialog, help::text_window_help),
        TextHelp::SaidOnly => crate::help_keys::register_said_only(dialog, || {
            t("The help just heard, followed by every command, to read again. Escape closes it.")
        }),
    };
    let panel = Panel::builder(&dialog).build();
    panel.set_label("");
    let caption = StaticText::builder(&panel).with_label(label).build();
    let field = TextCtrl::builder(&panel)
        .with_value(body)
        .with_style(TextCtrlStyle::MultiLine | TextCtrlStyle::ReadOnly)
        .build();
    let close_button = Button::builder(&panel)
        .with_id(ID_CANCEL)
        .with_label(close)
        .build();
    dialog.set_escape_id(ID_CANCEL);

    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    sizer.add(&caption, 0, SizerFlag::All, 8);
    sizer.add(
        &field,
        1,
        SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right,
        8,
    );
    sizer.add(&close_button, 0, SizerFlag::AlignRight | SizerFlag::All, 8);
    panel.set_sizer(sizer, true);
    let dialog_sizer = BoxSizer::builder(Orientation::Vertical).build();
    dialog_sizer.add(&panel, 1, SizerFlag::Expand, 0);
    dialog.set_sizer(dialog_sizer, true);

    dialog.centre();
    field.set_insertion_point(0);
    field.set_focus();
    dialog.show_modal();
    dialog.destroy();
}

#[cfg(test)]
mod tests {
    use super::*;
    use namplivi_core::text::menu_label;

    use namplivi_core::text::with_locale;

    #[test]
    fn alt_letters_are_unique_in_every_language() {
        for language in languages() {
            with_locale(&language.code, || {
                // Alt+letter reaches the menu bar and the window's labelled controls alike.
                let mut labels: Vec<String> = MenuId::ALL.into_iter().map(menu_title).collect();
                labels.push(chain_label_text());
                labels.push(command_label(CommandId::Help));
                crate::mnemonics::assert_unique(&language.code, &labels, true);
            });
        }
    }

    #[test]
    fn the_add_dialog_letters_are_unique_in_every_language() {
        for language in languages() {
            with_locale(&language.code, || {
                let labels = [
                    crate::add_dialog::type_label_text(),
                    name_label_text(),
                    t("&OK"),
                    t("&Cancel"),
                ];
                crate::mnemonics::assert_unique(&language.code, &labels, true);
            });
        }
    }

    #[test]
    fn alt_letters_are_unique_within_each_menu_in_every_language() {
        let registry = Registry::standard(languages().len(), Platform::Windows);
        for language in languages() {
            with_locale(&language.code, || {
                for menu in MenuId::ALL {
                    let entries = registry.menu_entries(menu);
                    let labels: Vec<String> = entries
                        .iter()
                        .filter_map(|entry| match entry {
                            MenuEntry::Command(c) => Some(menu_label(c.id)),
                            MenuEntry::Submenu(submenu, _) => Some(submenu_title(*submenu)),
                            MenuEntry::Separator => None,
                        })
                        .collect();
                    // A command may go without a letter: it stays reachable by the arrows.
                    crate::mnemonics::assert_unique(&language.code, &labels, false);
                    for entry in &entries {
                        if let MenuEntry::Submenu(submenu, commands) = entry {
                            // A submenu opens by its letter like a menu: it needs one.
                            crate::mnemonics::assert_unique(
                                &language.code,
                                &[submenu_title(*submenu)],
                                true,
                            );
                            // Each language is named in itself, without a letter; every other
                            // item of a submenu has one.
                            let lettered = commands
                                .iter()
                                .all(|c| !matches!(c.id, CommandId::Language(_)));
                            let labels: Vec<String> =
                                commands.iter().map(|c| menu_label(c.id)).collect();
                            crate::mnemonics::assert_unique(&language.code, &labels, lettered);
                        }
                    }
                }
            });
        }
    }

    #[test]
    fn the_context_menus_submenus_have_unique_letters_in_every_language() {
        let registry = Registry::standard(languages().len(), Platform::Windows);
        for language in languages() {
            with_locale(&language.code, || {
                let titles: Vec<String> = registry
                    .context_menu()
                    .into_iter()
                    .map(|(menu, _)| menu_title(menu))
                    .collect();
                crate::mnemonics::assert_unique(&language.code, &titles, true);
            });
        }
    }

    #[test]
    fn the_application_crate_finds_the_shared_catalogue() {
        with_locale("fr", || assert_eq!(menu_title(MenuId::File), "&Fichier"));
    }

    #[test]
    #[should_panic(expected = "with_locale")]
    fn a_string_of_this_crate_read_outside_with_locale_fails_at_once() {
        menu_title(MenuId::File);
    }

    #[test]
    #[should_panic(expected = "with_locale")]
    fn a_string_of_the_core_read_outside_with_locale_fails_at_once() {
        command_label(CommandId::Exit);
    }

    #[test]
    fn menu_ids_map_back_to_their_commands() {
        let registry = Registry::standard(2, Platform::Windows);
        for command in registry.commands() {
            assert_eq!(
                command_for_menu_id(&registry, menu_id(&registry, command.id)),
                Some(command.id)
            );
        }
        assert_eq!(command_for_menu_id(&registry, ID_HIGHEST), None);
        assert_eq!(command_for_menu_id(&registry, FIRST_COMMAND_ID + 100), None);
    }

    #[test]
    fn on_a_mac_about_settings_and_quit_take_the_stock_ids_of_the_application_menu() {
        let registry = Registry::standard(2, Platform::Mac);
        for (id, stock) in [
            (CommandId::About, ID_ABOUT),
            (CommandId::AudioSettings, ID_PREFERENCES),
            (CommandId::Exit, ID_EXIT),
        ] {
            assert_eq!(menu_id(&registry, id), stock, "{id:?}");
            assert_eq!(command_for_menu_id(&registry, stock), Some(id));
        }
        for command in registry.commands() {
            assert_eq!(
                command_for_menu_id(&registry, menu_id(&registry, command.id)),
                Some(command.id)
            );
        }
        let windows = Registry::standard(2, Platform::Windows);
        assert_eq!(command_for_menu_id(&windows, ID_EXIT), None);
        assert_ne!(menu_id(&windows, CommandId::Exit), ID_EXIT);
    }
}
