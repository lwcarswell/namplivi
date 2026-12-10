//! The one registry of commands. It feeds the menu bar, the palette and the F1 help: a command
//! cannot be in one and missing from another, and two commands cannot share a chord. A registry
//! is built for one platform: a command may carry chords of its own on a Mac, and there no chord
//! may take a shortcut of macOS or one Mac users expect elsewhere.

use crate::announcements::Verbosity;
use crate::chord::{Chord, Key};
use crate::platform::Platform;
use crate::tabs::NUMBERED_TABS;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CommandId {
    /// Ctrl+N: an empty chain, its project's name forgotten, after protecting the changes; the
    /// sound goes on. In a remote tab, the instance's chain emptied as one undo step.
    NewChain,
    /// Ctrl+O: open a project, after protecting the changes; audio stops and stays stopped.
    OpenProject,
    /// Ctrl+S: save the project where it was opened or last saved, or ask where.
    SaveProject,
    /// Ctrl+Shift+S: save the project in a file the user chooses.
    SaveAs,
    /// Ctrl+Shift+T: the TONE3000 window, where the user signs in, browses tones and downloads them.
    BrowseTone3000,
    /// Forget the TONE3000 session kept on this computer.
    SignOutTone3000,
    /// Open the models folder in the Explorer.
    OpenModelsFolder,
    /// Open the impulse responses folder in the Explorer.
    OpenImpulseResponsesFolder,
    /// "Folders…": the models folder and the impulse responses folder, in a dialog.
    Folders,
    Exit,
    /// Add a named block after the selection, at the end of a selected lane, or at the end of the
    /// chain when nothing is selected.
    Add,
    /// Add a gain, a delay, a reverb, a compressor or a noise gate block, named in a dialog like
    /// `Add`.
    AddGain,
    AddDelay,
    AddReverb,
    AddCompressor,
    AddNoiseGate,
    /// Choose an impulse response file and add a convolution block named after it: no name
    /// dialog.
    AddConvolution,
    /// Add a named block in a new parallel lane: around a first-level block, or in the
    /// selection's section.
    AddParallel,
    Rename,
    /// Move the selection before its previous sibling, or after its next one.
    MoveUp,
    MoveDown,
    /// Move a block of a lane to the end of the previous lane, or of the next one.
    MoveLeft,
    MoveRight,
    /// Put a copy of the selection, with new identities, right after it.
    Duplicate,
    /// Space in the chain, or a click on a block's check box: bypass the selection, or make it
    /// active again.
    Bypass,
    Delete,
    Undo,
    Redo,
    /// The internal clipboard of the chain, never the system's.
    Copy,
    Cut,
    Paste,
    /// "Audio configuration…": the device and its channels. F4 in a drop-down list opens the
    /// list instead, as Windows does.
    AudioSettings,
    /// F5: start, resume or stop the sound, as its state asks (`audio::Transport`).
    AudioToggle,
    /// Ctrl+M, Control-M on a Mac: the model browser, for the selected block.
    LoadModel,
    /// Ctrl+R: choose the selected block's impulse response, checked before it is set; it
    /// replaces the one the block has.
    ImpulseResponse,
    /// Ctrl+Shift+I: take the selected NAM block's impulse response off. A convolution block
    /// never loses its own.
    RemoveImpulseResponse,
    /// Take the selected delay's loop model off: its repeats no longer pass through a model.
    RemoveLoopModel,
    /// Keep the selected delay's settings and loop model as a preset, by name.
    SaveDelayPreset,
    /// Set a preset kept by name on the selected delay.
    LoadDelayPreset,
    /// Ctrl+L: the numeric meter of the selected NAM block, in a window that blocks nothing.
    OpenNamMeter,
    /// Ctrl+E: the selected element's settings shown in one control, the compact row, instead of
    /// the parameters pane, or the pane again; for every tab and every element, kept in the
    /// settings.
    CompactSettings,
    /// Move the pan of the selected lane, or of the lane holding the selected block, one coarse
    /// step to the left or to the right, or put it back in the centre.
    PanLeft,
    PanRight,
    CentrePan,
    /// Ctrl+Shift+Space, in the window and from any application: cuts the local tab and every
    /// linked instance of the plugin at once, or brings their sound back outside its delays
    /// (`emergency::EmergencyMute`).
    EmergencyMute,
    /// Ctrl+I: the audio counters and the selected block's model, read once.
    AudioStatus,
    /// Switch the interface to the language at this index of `text::languages()`.
    Language(u8),
    /// Ctrl+Shift+P: search the commands, the blocks, the help and the selected block's
    /// settings (`palette`).
    Palette,
    /// Open the Journal, the list of the last events, in its own window, or bring it forward.
    Journal,
    /// Add the technical entries to the Journal and the diagnostic log, or take them out.
    DetailedJournal,
    /// Open the data folder in the Explorer, the diagnostic log selected.
    OpenLogFolder,
    /// Ask the public repository for a later version of Namplivi, and offer it: ship-shape's own
    /// flow, which answers whatever it finds.
    CheckForUpdate,
    /// The version, the licence, where the source code is and what is built in, in a read-only text.
    About,
    /// The manual of the interface's language, written to the data folder and opened in the
    /// browser (`manual`).
    Manual,
    /// Ctrl+Tab and Ctrl+Shift+Tab: the next or previous tab, round (`tabs`).
    NextTab,
    PreviousTab,
    /// Ctrl+1 to Ctrl+9: the tab at this place, from 1.
    GoToTab(u8),
    /// Ctrl+F4, Command-W on a Mac: close the current tab; the local tab says it does not close.
    CloseTab,
    /// Speak the announcements said from this level or a lower one.
    Verbosity(Verbosity),
    Help,
}

/// The first chord of `id` on `platform`, for a text that names it.
pub fn standard_chord(id: CommandId, platform: Platform) -> Option<Chord> {
    Registry::standard(1, platform).get(id).chord
}

/// A menu of the menu bar, in menu bar order: one per thing the user acts on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Menu {
    File,
    Edit,
    /// What adds to the chain.
    Chain,
    /// What acts on the selected block.
    Block,
    Audio,
    Tone3000,
    View,
    Options,
    Help,
}

impl Menu {
    /// The menus a chain item's context menu holds, each as a submenu, in this order: what acts
    /// on the item first.
    pub const CONTEXT: [Menu; 3] = [Menu::Block, Menu::Edit, Menu::Chain];

    pub const ALL: [Menu; 9] = [
        Menu::File,
        Menu::Edit,
        Menu::Chain,
        Menu::Block,
        Menu::Audio,
        Menu::Tone3000,
        Menu::View,
        Menu::Options,
        Menu::Help,
    ];
}

/// Where a command's chord answers. A `Chain` chord does nothing from the journal, nor from the
/// settings pane except Ctrl+Z and Ctrl+Y while no typed text waits to be accepted; the others
/// answer everywhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Everywhere,
    Chain,
}

/// What a command is to macOS, which puts it in the application menu, under the application's
/// name, and gives it the system's own shortcut there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    About,
    /// "Settings…", Command-Comma.
    Preferences,
    /// "Quit", Command-Q.
    Quit,
}

/// How a command shows in its menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuKind {
    Normal,
    /// One choice among the radio commands of the same kind that follow each other in a menu.
    Radio,
    /// A setting that is on or off.
    Check,
}

/// A submenu of a menu bar menu: its commands show in it, in registry order, where the first of
/// them would stand. The palette and the help list them directly.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Submenu {
    Language,
    Verbosity,
}

/// What a menu shows at its first level.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MenuEntry<'a> {
    Command(&'a Command),
    Submenu(Submenu, Vec<&'a Command>),
    Separator,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    pub id: CommandId,
    /// `None`: outside the menu bar, reached by its chord, the palette and the help only.
    pub menu: Option<Menu>,
    pub kind: MenuKind,
    pub submenu: Option<Submenu>,
    /// A separator stands before it in its menu.
    pub separated: bool,
    /// Left out of a chain item's context menu, though its menu is there.
    pub outside_context_menu: bool,
    pub chord: Option<Chord>,
    /// Other chords for the same command, written after the first in the help.
    pub aliases: Vec<Chord>,
    /// A chord registered with the system, which answers from any application. Only where
    /// leaving the window must not take the command out of reach.
    pub system: Option<Chord>,
    pub scope: Scope,
    pub role: Option<Role>,
    /// The chords on a Mac, where they differ: the registry puts them in place of the others.
    mac: Option<MacChords>,
}

/// A command's chords on a Mac.
#[derive(Clone, Debug, PartialEq, Eq)]
struct MacChords {
    chord: Option<Chord>,
    aliases: Vec<Chord>,
    system: Option<Chord>,
}

impl Command {
    pub fn new(id: CommandId, menu: Menu, scope: Scope) -> Self {
        Command {
            id,
            menu: Some(menu),
            kind: MenuKind::Normal,
            submenu: None,
            separated: false,
            outside_context_menu: false,
            chord: None,
            aliases: Vec::new(),
            system: None,
            scope,
            role: None,
            mac: None,
        }
    }

    /// A command outside the menu bar.
    pub fn unlisted(id: CommandId, scope: Scope) -> Self {
        Command {
            menu: None,
            ..Command::new(id, Menu::File, scope)
        }
    }

    /// Binds the command to `chord`, written as the menu bar writes it (`"Ctrl+Shift+P"`).
    pub fn chord(mut self, chord: &str) -> Self {
        self.chord = Some(written_chord(chord));
        self
    }

    pub fn alias(mut self, chord: &str) -> Self {
        self.aliases.push(written_chord(chord));
        self
    }

    pub fn system(mut self, chord: &str) -> Self {
        self.system = Some(written_chord(chord));
        self
    }

    /// On a Mac, `chord` and `aliases` in place of the command's chord and aliases. A Mac
    /// writes Ctrl for Command and RawCtrl for its Control key.
    pub fn mac(mut self, chord: &str, aliases: &[&str]) -> Self {
        let mac = self.mac_chords();
        mac.chord = Some(written_chord(chord));
        mac.aliases = aliases.iter().map(|a| written_chord(a)).collect();
        self
    }

    /// On a Mac, `chord` in place of the command's system chord.
    pub fn mac_system(mut self, chord: &str) -> Self {
        self.mac_chords().system = Some(written_chord(chord));
        self
    }

    fn mac_chords(&mut self) -> &mut MacChords {
        let (chord, aliases, system) = (self.chord, self.aliases.clone(), self.system);
        self.mac.get_or_insert(MacChords {
            chord,
            aliases,
            system,
        })
    }

    pub fn role(mut self, role: Role) -> Self {
        self.role = Some(role);
        self
    }

    /// The command with the chords of `platform`.
    fn on(mut self, platform: Platform) -> Self {
        if let (Platform::Mac, Some(mac)) = (platform, self.mac.take()) {
            self.chord = mac.chord;
            self.aliases = mac.aliases;
            self.system = mac.system;
        }
        self
    }

    pub fn radio(mut self) -> Self {
        self.kind = MenuKind::Radio;
        self
    }

    pub fn check(mut self) -> Self {
        self.kind = MenuKind::Check;
        self
    }

    pub fn in_submenu(mut self, submenu: Submenu) -> Self {
        self.submenu = Some(submenu);
        self
    }

    /// Leaves the command out of a chain item's context menu.
    pub fn outside_context_menu(mut self) -> Self {
        self.outside_context_menu = true;
        self
    }

    /// Puts a separator before the command in its menu.
    pub fn after_separator(mut self) -> Self {
        self.separated = true;
        self
    }

    /// The system chord, when it is not also the window's chord: such a chord counts once.
    pub fn other_system_chord(&self) -> Option<Chord> {
        self.system.filter(|&system| self.chord != Some(system))
    }

    fn chords(&self) -> impl Iterator<Item = Chord> + '_ {
        self.chord
            .into_iter()
            .chain(self.aliases.iter().copied())
            .chain(self.other_system_chord())
    }
}

/// A chord written in the registry's source: a typo there is a programming error.
fn written_chord(text: &str) -> Chord {
    Chord::parse(text).unwrap_or_else(|e| panic!("bad chord {text:?}: {e:?}"))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RegistryError {
    DuplicateCommand(CommandId),
    DuplicateChord {
        chord: Chord,
        first: CommandId,
        second: CommandId,
    },
    ReservedKey {
        chord: Chord,
        command: CommandId,
    },
    /// A shortcut of macOS, of VoiceOver, of a text field, or one Mac users expect elsewhere.
    ReservedOnMac {
        chord: Chord,
        command: CommandId,
    },
    /// The Mac's Control key, which Windows does not have apart from Ctrl.
    MacKeyOnWindows {
        chord: Chord,
        command: CommandId,
    },
}

#[derive(Clone, Debug)]
pub struct Registry {
    commands: Vec<Command>,
    platform: Platform,
}

impl Registry {
    /// Accepts `commands`, with their chords on `platform`, only if no command appears twice, no
    /// two commands share a chord, no chord takes a key the screen reader needs, and on a Mac
    /// none takes a shortcut it keeps ([`is_reserved_on_mac`]).
    pub fn new(commands: Vec<Command>, platform: Platform) -> Result<Self, RegistryError> {
        let commands: Vec<Command> = commands.into_iter().map(|c| c.on(platform)).collect();
        let mut seen: Vec<(Chord, CommandId)> = Vec::new();
        for (index, command) in commands.iter().enumerate() {
            if commands[..index].iter().any(|c| c.id == command.id) {
                return Err(RegistryError::DuplicateCommand(command.id));
            }
            for chord in command.chords() {
                if chord.is_reserved_for_screen_reader() {
                    return Err(RegistryError::ReservedKey {
                        chord,
                        command: command.id,
                    });
                }
                match platform {
                    Platform::Mac if is_reserved_on_mac(chord, command.role) => {
                        return Err(RegistryError::ReservedOnMac {
                            chord,
                            command: command.id,
                        });
                    }
                    Platform::Windows if chord.mac_control => {
                        return Err(RegistryError::MacKeyOnWindows {
                            chord,
                            command: command.id,
                        });
                    }
                    _ => {}
                }
                if let Some(&(_, first)) = seen.iter().find(|(c, _)| *c == chord) {
                    return Err(RegistryError::DuplicateChord {
                        chord,
                        first,
                        second: command.id,
                    });
                }
                seen.push((chord, command.id));
            }
        }
        Ok(Registry { commands, platform })
    }

    /// The application's commands, in menu order within each menu, with their chords on
    /// `platform`. `languages` is how many languages the application speaks: one radio command
    /// each. On a Mac, Ctrl is Command and Alt is Option; where Command would take a shortcut
    /// the Mac keeps, the command takes the Control key, written RawCtrl.
    pub fn standard(languages: usize, platform: Platform) -> Self {
        use CommandId as C;
        use Scope::{Chain, Everywhere};
        let mut commands = vec![
            Command::new(C::NewChain, Menu::File, Everywhere).chord("Ctrl+N"),
            Command::new(C::OpenProject, Menu::File, Everywhere)
                .chord("Ctrl+O")
                .after_separator(),
            Command::new(C::SaveProject, Menu::File, Everywhere)
                .chord("Ctrl+S")
                .after_separator(),
            Command::new(C::SaveAs, Menu::File, Everywhere)
                .chord("Ctrl+Shift+S")
                .after_separator(),
            Command::new(C::Exit, Menu::File, Everywhere)
                .mac("Ctrl+Q", &[])
                .role(Role::Quit)
                .after_separator(),
            // Undo and Redo act on the history, not on the item the context menu is opened on.
            Command::new(C::Undo, Menu::Edit, Chain)
                .chord("Ctrl+Z")
                .outside_context_menu(),
            Command::new(C::Redo, Menu::Edit, Chain)
                .chord("Ctrl+Y")
                .mac("Ctrl+Shift+Z", &[])
                .outside_context_menu(),
            Command::new(C::Cut, Menu::Edit, Chain)
                .chord("Ctrl+X")
                .after_separator(),
            Command::new(C::Copy, Menu::Edit, Chain).chord("Ctrl+C"),
            Command::new(C::Paste, Menu::Edit, Chain).chord("Ctrl+V"),
            Command::new(C::Duplicate, Menu::Edit, Chain).chord("Ctrl+D"),
            // The Mac's Delete key deletes backward; Forward Delete stays, as on Windows.
            Command::new(C::Delete, Menu::Edit, Chain)
                .chord("Delete")
                .mac("Back", &["Ctrl+Back", "Delete"]),
            Command::new(C::Rename, Menu::Edit, Chain).chord("F2"),
            // B: the block. No key a settings field needs, so these answer from there too.
            Command::new(C::Add, Menu::Chain, Everywhere).chord("Ctrl+B"),
            Command::new(C::AddParallel, Menu::Chain, Everywhere).chord("Ctrl+Shift+B"),
            // A letter of the effect's name: D, R, C and G (gate) the first, O the boost's
            // second, as B is the block's.
            Command::new(C::AddGain, Menu::Chain, Chain).chord("Ctrl+Shift+O"),
            Command::new(C::AddDelay, Menu::Chain, Chain).chord("Ctrl+Shift+D"),
            Command::new(C::AddReverb, Menu::Chain, Chain).chord("Ctrl+Shift+R"),
            Command::new(C::AddCompressor, Menu::Chain, Chain).chord("Ctrl+Shift+C"),
            Command::new(C::AddNoiseGate, Menu::Chain, Chain).chord("Ctrl+Shift+G"),
            Command::new(C::AddConvolution, Menu::Chain, Chain),
            Command::new(C::MoveUp, Menu::Block, Chain).chord("Alt+Up"),
            Command::new(C::MoveDown, Menu::Block, Chain).chord("Alt+Down"),
            Command::new(C::MoveLeft, Menu::Block, Chain).chord("Alt+Left"),
            Command::new(C::MoveRight, Menu::Block, Chain).chord("Alt+Right"),
            // Command-M minimizes the window.
            Command::new(C::LoadModel, Menu::Block, Everywhere)
                .chord("Ctrl+M")
                .mac("RawCtrl+M", &[])
                .after_separator(),
            Command::new(C::ImpulseResponse, Menu::Block, Everywhere).chord("Ctrl+R"),
            Command::new(C::RemoveImpulseResponse, Menu::Block, Everywhere).chord("Ctrl+Shift+I"),
            Command::new(C::RemoveLoopModel, Menu::Block, Everywhere),
            Command::new(C::LoadDelayPreset, Menu::Block, Everywhere).after_separator(),
            Command::new(C::SaveDelayPreset, Menu::Block, Everywhere),
            Command::new(C::OpenNamMeter, Menu::Block, Everywhere)
                .chord("Ctrl+L")
                .after_separator(),
            // A text field takes Ctrl+Shift with an arrow or Home for itself: the chain only.
            Command::new(C::PanLeft, Menu::Block, Chain)
                .chord("Ctrl+Shift+Left")
                .after_separator(),
            Command::new(C::PanRight, Menu::Block, Chain).chord("Ctrl+Shift+Right"),
            // A Mac laptop has no Home key without Fn.
            Command::new(C::CentrePan, Menu::Block, Chain)
                .chord("Ctrl+Shift+Home")
                .mac("Ctrl+Shift+Home", &["Ctrl+Shift+Down"]),
            Command::new(C::AudioToggle, Menu::Audio, Everywhere).chord("F5"),
            // One chord, the same: the system's answers wherever the focus is; the window's, which
            // the menu and the palette show, answers when the system's could not be registered.
            // Shift-Command-Space calls Siri.
            Command::new(C::EmergencyMute, Menu::Audio, Everywhere)
                .chord("Ctrl+Shift+Space")
                .system("Ctrl+Shift+Space")
                .mac("RawCtrl+Shift+Space", &[])
                .mac_system("RawCtrl+Shift+Space")
                .after_separator(),
            Command::new(C::AudioSettings, Menu::Audio, Everywhere)
                .chord("F4")
                .mac("Ctrl+,", &["F4"])
                .role(Role::Preferences)
                .after_separator(),
            Command::new(C::AudioStatus, Menu::Audio, Everywhere).chord("Ctrl+I"),
            // T: the letter of TONE3000. Ctrl+T is kept for the tuner.
            Command::new(C::BrowseTone3000, Menu::Tone3000, Everywhere).chord("Ctrl+Shift+T"),
            Command::new(C::SignOutTone3000, Menu::Tone3000, Everywhere),
            Command::new(C::OpenModelsFolder, Menu::Tone3000, Everywhere),
            Command::new(C::OpenImpulseResponsesFolder, Menu::Tone3000, Everywhere),
            Command::new(C::Palette, Menu::View, Everywhere).chord("Ctrl+Shift+P"),
            Command::new(C::Journal, Menu::View, Everywhere).chord("Ctrl+J"),
        ];
        commands.push(
            Command::new(C::CompactSettings, Menu::Options, Everywhere)
                .chord("Ctrl+E")
                .check(),
        );
        for index in 0..languages {
            let index = u8::try_from(index).expect("fewer than 256 languages");
            commands.push(
                Command::new(C::Language(index), Menu::Options, Everywhere)
                    .radio()
                    .in_submenu(Submenu::Language),
            );
        }
        for level in [Verbosity::Minimal, Verbosity::Normal] {
            commands.push(
                Command::new(C::Verbosity(level), Menu::Options, Everywhere)
                    .radio()
                    .in_submenu(Submenu::Verbosity),
            );
        }
        commands.push(Command::new(C::Folders, Menu::Options, Everywhere));
        commands.push(Command::new(C::Help, Menu::Help, Everywhere).chord("F1"));
        commands.push(Command::new(C::Manual, Menu::Help, Everywhere));
        commands.push(
            Command::new(C::DetailedJournal, Menu::Help, Everywhere)
                .check()
                .after_separator(),
        );
        commands.push(Command::new(C::OpenLogFolder, Menu::Help, Everywhere));
        commands.push(Command::new(C::CheckForUpdate, Menu::Help, Everywhere).after_separator());
        commands.push(Command::new(C::About, Menu::Help, Everywhere).role(Role::About));
        // Outside the menu bar: the check box of the block and its key, and the tabs' chords.
        commands.push(Command::unlisted(C::Bypass, Chain).chord("Space"));
        // Command-Tab switches applications.
        commands.push(
            Command::unlisted(C::NextTab, Everywhere)
                .chord("Ctrl+Tab")
                .mac("RawCtrl+Tab", &["Ctrl+Shift+]"]),
        );
        commands.push(
            Command::unlisted(C::PreviousTab, Everywhere)
                .chord("Ctrl+Shift+Tab")
                .mac("RawCtrl+Shift+Tab", &["Ctrl+Shift+["]),
        );
        for number in 1..=NUMBERED_TABS {
            let digit = u8::try_from(number).expect("nine tabs");
            commands.push(
                Command::unlisted(C::GoToTab(digit), Everywhere).chord(&format!("Ctrl+{number}")),
            );
        }
        commands.push(
            Command::unlisted(C::CloseTab, Everywhere)
                .chord("Ctrl+F4")
                .mac("Ctrl+W", &[]),
        );
        Registry::new(commands, platform).expect("the standard registry is valid")
    }

    pub fn commands(&self) -> &[Command] {
        &self.commands
    }

    /// The platform whose chords the registry holds.
    pub fn platform(&self) -> Platform {
        self.platform
    }

    /// The label of `id`'s menu item: on a Mac, the audio configuration is the application
    /// menu's "Settings…".
    pub fn menu_label(&self, id: CommandId) -> String {
        match self.app_menu_role(id) {
            Some(Role::Preferences) => crate::text::t("Settings…"),
            _ => crate::text::menu_label(id),
        }
    }

    /// The role `id` plays in the application menu: on a Mac only, where the menu bar gives the
    /// command the identifier macOS knows it by.
    pub fn app_menu_role(&self, id: CommandId) -> Option<Role> {
        match self.platform {
            Platform::Mac => self.get(id).role,
            Platform::Windows => None,
        }
    }

    pub fn get(&self, id: CommandId) -> &Command {
        self.commands
            .iter()
            .find(|c| c.id == id)
            .expect("every command id is registered")
    }

    /// The command's position in the registry, which the menu bar turns into a menu id.
    pub fn index_of(&self, id: CommandId) -> usize {
        self.commands
            .iter()
            .position(|c| c.id == id)
            .expect("every command id is registered")
    }

    pub fn at(&self, index: usize) -> Option<&Command> {
        self.commands.get(index)
    }

    pub fn find_chord(&self, chord: Chord) -> Option<&Command> {
        self.commands
            .iter()
            .find(|c| c.chords().any(|own| own == chord))
    }

    /// The command outside the menu bar that `chord` runs, if any: no menu accelerator answers
    /// it, so the window does.
    pub fn unlisted_chord(&self, chord: Chord) -> Option<&Command> {
        self.find_chord(chord).filter(|c| c.menu.is_none())
    }

    /// The chords to register with the system, with their commands.
    pub fn system_chords(&self) -> impl Iterator<Item = (Chord, CommandId)> + '_ {
        self.commands
            .iter()
            .filter_map(|c| c.system.map(|chord| (chord, c.id)))
    }

    /// The commands of `menu`, in registry order.
    pub fn in_menu(&self, menu: Menu) -> impl Iterator<Item = &Command> {
        self.commands.iter().filter(move |c| c.menu == Some(menu))
    }

    /// The first level of `menu`: its commands outside any submenu, its submenus, and the
    /// separators between its groups.
    pub fn menu_entries(&self, menu: Menu) -> Vec<MenuEntry<'_>> {
        entries_of(self.in_menu(menu))
    }

    /// A chain item's context menu: the menus of [`Menu::CONTEXT`], in order, each with the
    /// first level it has in the menu bar, less the commands left out of it.
    pub fn context_menu(&self) -> Vec<(Menu, Vec<MenuEntry<'_>>)> {
        Menu::CONTEXT
            .into_iter()
            .map(|menu| {
                let commands = self.in_menu(menu).filter(|c| !c.outside_context_menu);
                (menu, entries_of(commands))
            })
            .collect()
    }
}

/// Whether `chord`, Ctrl standing for Command, belongs on a Mac to macOS, to VoiceOver, to the
/// Control shortcuts of a text field, or to a shortcut Mac users expect to do the same thing in
/// every application. `role` lets a command take the shortcut of its own role: Command-Comma for
/// the settings, Command-Q to quit.
pub fn is_reserved_on_mac(chord: Chord, role: Option<Role>) -> bool {
    match (role, chord) {
        (Some(Role::Preferences), c) if c == written_chord("Ctrl+,") => return false,
        (Some(Role::Quit), c) if c == written_chord("Ctrl+Q") => return false,
        _ => {}
    }
    // Control-Option is VoiceOver's modifier.
    if chord.mac_control && chord.alt {
        return true;
    }
    if chord.mac_control && !chord.ctrl {
        let arrow = matches!(chord.key, Key::Up | Key::Down | Key::Left | Key::Right);
        // Control-F1 to F8: keyboard access to the menu bar, the Dock, the toolbar...
        let keyboard_access = matches!(chord.key, Key::F(1..=8));
        // The Control shortcuts every text field of macOS answers.
        let text_field =
            !chord.shift && matches!(chord.key, Key::Char(c) if "ABDEFHKLNOPTVY".contains(c));
        if arrow || keyboard_access || text_field {
            return true;
        }
    }
    MAC_RESERVED
        .iter()
        .any(|&reserved| written_chord(reserved) == chord)
}

/// The shortcuts of macOS and of VoiceOver, and those every Mac application gives the same
/// meaning, that no command takes. Ctrl is Command, RawCtrl the Control key, Alt Option.
pub const MAC_RESERVED: &[&str] = &[
    // Quit, hide, hide the others, minimize, minimize all, settings, help.
    "Ctrl+Q",
    "Ctrl+H",
    "Alt+Ctrl+H",
    "Ctrl+M",
    "Alt+Ctrl+M",
    "Ctrl+,",
    "Ctrl+Shift+/",
    // Switching applications and windows.
    "Ctrl+Tab",
    "Ctrl+Shift+Tab",
    "Ctrl+`",
    "Ctrl+Shift+`",
    // Spotlight, the Finder's search, the input sources, Siri, the emoji.
    "Ctrl+Space",
    "Alt+Ctrl+Space",
    "RawCtrl+Space",
    "Ctrl+Shift+Space",
    "RawCtrl+Ctrl+Space",
    // VoiceOver on and off, its settings.
    "Ctrl+F5",
    "Alt+Ctrl+F5",
    // Force quit, lock the screen, log out, full screen, the Dock, the dictionary.
    "Alt+Ctrl+Escape",
    "RawCtrl+Ctrl+Q",
    "Ctrl+Shift+Q",
    "Alt+Ctrl+Shift+Q",
    "RawCtrl+Ctrl+F",
    "Alt+Ctrl+D",
    "RawCtrl+Ctrl+D",
    // Screenshots.
    "Ctrl+Shift+3",
    "Ctrl+Shift+4",
    "Ctrl+Shift+5",
    "Ctrl+Shift+6",
];

/// The first level of a menu holding `commands`: those outside any submenu, the submenus, and
/// the separators between groups; never a separator first.
fn entries_of<'a>(commands: impl Iterator<Item = &'a Command>) -> Vec<MenuEntry<'a>> {
    let mut entries: Vec<MenuEntry<'a>> = Vec::new();
    for command in commands {
        if command.separated && !entries.is_empty() {
            entries.push(MenuEntry::Separator);
        }
        let Some(submenu) = command.submenu else {
            entries.push(MenuEntry::Command(command));
            continue;
        };
        let open = entries.iter_mut().find_map(|entry| match entry {
            MenuEntry::Submenu(s, commands) if *s == submenu => Some(commands),
            _ => None,
        });
        match open {
            Some(commands) => commands.push(command),
            None => entries.push(MenuEntry::Submenu(submenu, vec![command])),
        }
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::Platform;

    fn chord(text: &str) -> Chord {
        Chord::parse(text).unwrap()
    }

    #[test]
    fn two_commands_cannot_share_a_chord() {
        let error = Registry::new(
            vec![
                Command::new(CommandId::Help, Menu::Help, Scope::Everywhere).chord("F1"),
                Command::new(CommandId::Exit, Menu::File, Scope::Everywhere).chord("f1"),
            ],
            Platform::Windows,
        )
        .unwrap_err();
        assert_eq!(
            error,
            RegistryError::DuplicateChord {
                chord: chord("F1"),
                first: CommandId::Help,
                second: CommandId::Exit
            }
        );
    }

    #[test]
    fn an_alias_counts_as_a_chord() {
        let error = Registry::new(
            vec![
                Command::new(CommandId::Help, Menu::Help, Scope::Everywhere)
                    .chord("F1")
                    .alias("Ctrl+B"),
                Command::new(CommandId::Exit, Menu::File, Scope::Everywhere).chord("Ctrl+B"),
            ],
            Platform::Windows,
        )
        .unwrap_err();
        assert!(matches!(error, RegistryError::DuplicateChord { .. }));
    }

    #[test]
    fn a_chord_on_a_screen_reader_key_is_refused() {
        for reserved in ["Insert", "Ctrl+CapsLock", "Numpad0", "Ctrl+Add"] {
            let error = Registry::new(
                vec![Command::new(CommandId::Help, Menu::Help, Scope::Everywhere).alias(reserved)],
                Platform::Windows,
            )
            .unwrap_err();
            assert_eq!(
                error,
                RegistryError::ReservedKey {
                    chord: chord(reserved),
                    command: CommandId::Help
                },
                "{reserved}"
            );
        }
    }

    #[test]
    fn a_command_is_registered_once() {
        let error = Registry::new(
            vec![
                Command::new(CommandId::Help, Menu::Help, Scope::Everywhere),
                Command::new(CommandId::Help, Menu::File, Scope::Everywhere),
            ],
            Platform::Windows,
        )
        .unwrap_err();
        assert_eq!(error, RegistryError::DuplicateCommand(CommandId::Help));
    }

    #[test]
    fn a_system_chord_counts_as_a_chord() {
        let error = Registry::new(
            vec![
                Command::new(CommandId::EmergencyMute, Menu::Audio, Scope::Everywhere)
                    .chord("Ctrl+Space")
                    .system("Ctrl+Shift+Space"),
                Command::new(CommandId::Help, Menu::Help, Scope::Everywhere)
                    .chord("Ctrl+Shift+Space"),
            ],
            Platform::Windows,
        )
        .unwrap_err();
        assert!(matches!(error, RegistryError::DuplicateChord { .. }));
    }

    #[test]
    fn the_emergency_mute_has_ctrl_shift_space_alone_and_ctrl_space_is_free() {
        let registry = Registry::standard(2, Platform::Windows);
        let mute = registry.get(CommandId::EmergencyMute);
        assert_eq!(mute.menu, Some(Menu::Audio));
        assert_eq!(mute.chord, Some(chord("Ctrl+Shift+Space")));
        assert!(mute.aliases.is_empty());
        assert_eq!(mute.system, Some(chord("Ctrl+Shift+Space")));
        assert_eq!(
            registry.system_chords().collect::<Vec<_>>(),
            [(chord("Ctrl+Shift+Space"), CommandId::EmergencyMute)]
        );
        assert_eq!(registry.find_chord(chord("Ctrl+Space")), None);
    }

    /// One menu's first level as text: a command by its id and its chord, a submenu by its
    /// commands, a separator as "—".
    fn menu_text(registry: &Registry, menu: Menu) -> Vec<String> {
        registry
            .menu_entries(menu)
            .into_iter()
            .map(|entry| match entry {
                MenuEntry::Command(c) => match c.chord {
                    Some(chord) => format!("{:?} {}", c.id, chord.accelerator()),
                    None => format!("{:?}", c.id),
                },
                MenuEntry::Submenu(submenu, commands) => format!(
                    "{submenu:?}: {}",
                    commands
                        .iter()
                        .map(|c| format!("{:?}", c.id))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                MenuEntry::Separator => "—".to_string(),
            })
            .collect()
    }

    #[test]
    fn the_menu_bar_has_one_menu_per_thing_acted_on_with_its_items_and_separators_in_order() {
        let registry = Registry::standard(2, Platform::Windows);
        let bar: Vec<(Menu, Vec<String>)> = Menu::ALL
            .into_iter()
            .map(|menu| (menu, menu_text(&registry, menu)))
            .collect();
        let expected: Vec<(Menu, Vec<&str>)> = vec![
            (
                Menu::File,
                vec![
                    "NewChain Ctrl+N",
                    "—",
                    "OpenProject Ctrl+O",
                    "—",
                    "SaveProject Ctrl+S",
                    "—",
                    "SaveAs Ctrl+Shift+S",
                    "—",
                    "Exit",
                ],
            ),
            (
                Menu::Edit,
                vec![
                    "Undo Ctrl+Z",
                    "Redo Ctrl+Y",
                    "—",
                    "Cut Ctrl+X",
                    "Copy Ctrl+C",
                    "Paste Ctrl+V",
                    "Duplicate Ctrl+D",
                    "Delete Delete",
                    "Rename F2",
                ],
            ),
            (
                Menu::Chain,
                vec![
                    "Add Ctrl+B",
                    "AddParallel Ctrl+Shift+B",
                    "AddGain Ctrl+Shift+O",
                    "AddDelay Ctrl+Shift+D",
                    "AddReverb Ctrl+Shift+R",
                    "AddCompressor Ctrl+Shift+C",
                    "AddNoiseGate Ctrl+Shift+G",
                    "AddConvolution",
                ],
            ),
            (
                Menu::Block,
                vec![
                    "MoveUp Alt+Up",
                    "MoveDown Alt+Down",
                    "MoveLeft Alt+Left",
                    "MoveRight Alt+Right",
                    "—",
                    "LoadModel Ctrl+M",
                    "ImpulseResponse Ctrl+R",
                    "RemoveImpulseResponse Ctrl+Shift+I",
                    "RemoveLoopModel",
                    "—",
                    "LoadDelayPreset",
                    "SaveDelayPreset",
                    "—",
                    "OpenNamMeter Ctrl+L",
                    "—",
                    "PanLeft Ctrl+Shift+Left",
                    "PanRight Ctrl+Shift+Right",
                    "CentrePan Ctrl+Shift+Home",
                ],
            ),
            (
                Menu::Audio,
                vec![
                    "AudioToggle F5",
                    "—",
                    "EmergencyMute Ctrl+Shift+Space",
                    "—",
                    "AudioSettings F4",
                    "AudioStatus Ctrl+I",
                ],
            ),
            (
                Menu::Tone3000,
                vec![
                    "BrowseTone3000 Ctrl+Shift+T",
                    "SignOutTone3000",
                    "OpenModelsFolder",
                    "OpenImpulseResponsesFolder",
                ],
            ),
            (Menu::View, vec!["Palette Ctrl+Shift+P", "Journal Ctrl+J"]),
            (
                Menu::Options,
                vec![
                    "CompactSettings Ctrl+E",
                    "Language: Language(0), Language(1)",
                    "Verbosity: Verbosity(Minimal), Verbosity(Normal)",
                    "Folders",
                ],
            ),
            (
                Menu::Help,
                vec![
                    "Help F1",
                    "Manual",
                    "—",
                    "DetailedJournal",
                    "OpenLogFolder",
                    "—",
                    "CheckForUpdate",
                    "About",
                ],
            ),
        ];
        let expected: Vec<(Menu, Vec<String>)> = expected
            .into_iter()
            .map(|(menu, items)| (menu, items.into_iter().map(String::from).collect()))
            .collect();
        assert_eq!(bar, expected);
        // What the menus act on keeps its scope: the chain's edits do nothing from a text field.
        // Adding a block or a lane takes no key a field needs: it answers from the settings too.
        let everywhere = [CommandId::Add, CommandId::AddParallel];
        for menu in [Menu::Edit, Menu::Chain] {
            for command in registry.in_menu(menu) {
                let scope = if everywhere.contains(&command.id) {
                    Scope::Everywhere
                } else {
                    Scope::Chain
                };
                assert_eq!(command.scope, scope, "{:?}", command.id);
            }
        }
        for command in registry.in_menu(Menu::Audio) {
            // A text field does not keep them from the user.
            assert_eq!(command.scope, Scope::Everywhere, "{:?}", command.id);
        }
    }

    #[test]
    fn a_chain_items_context_menu_holds_the_block_edit_and_chain_menus_without_undo_and_redo() {
        let registry = Registry::standard(2, Platform::Windows);
        let menu: Vec<(Menu, Vec<String>)> = registry
            .context_menu()
            .into_iter()
            .map(|(menu, entries)| {
                let items = entries
                    .into_iter()
                    .map(|entry| match entry {
                        MenuEntry::Command(c) => match c.chord {
                            Some(chord) => format!("{:?} {}", c.id, chord.accelerator()),
                            None => format!("{:?}", c.id),
                        },
                        MenuEntry::Submenu(submenu, _) => format!("{submenu:?}"),
                        MenuEntry::Separator => "—".to_string(),
                    })
                    .collect();
                (menu, items)
            })
            .collect();
        let expected: Vec<(Menu, Vec<&str>)> = vec![
            (
                Menu::Block,
                vec![
                    "MoveUp Alt+Up",
                    "MoveDown Alt+Down",
                    "MoveLeft Alt+Left",
                    "MoveRight Alt+Right",
                    "—",
                    "LoadModel Ctrl+M",
                    "ImpulseResponse Ctrl+R",
                    "RemoveImpulseResponse Ctrl+Shift+I",
                    "RemoveLoopModel",
                    "—",
                    "LoadDelayPreset",
                    "SaveDelayPreset",
                    "—",
                    "OpenNamMeter Ctrl+L",
                    "—",
                    "PanLeft Ctrl+Shift+Left",
                    "PanRight Ctrl+Shift+Right",
                    "CentrePan Ctrl+Shift+Home",
                ],
            ),
            (
                Menu::Edit,
                vec![
                    "Cut Ctrl+X",
                    "Copy Ctrl+C",
                    "Paste Ctrl+V",
                    "Duplicate Ctrl+D",
                    "Delete Delete",
                    "Rename F2",
                ],
            ),
            (
                Menu::Chain,
                vec![
                    "Add Ctrl+B",
                    "AddParallel Ctrl+Shift+B",
                    "AddGain Ctrl+Shift+O",
                    "AddDelay Ctrl+Shift+D",
                    "AddReverb Ctrl+Shift+R",
                    "AddCompressor Ctrl+Shift+C",
                    "AddNoiseGate Ctrl+Shift+G",
                    "AddConvolution",
                ],
            ),
        ];
        let expected: Vec<(Menu, Vec<String>)> = expected
            .into_iter()
            .map(|(menu, items)| (menu, items.into_iter().map(String::from).collect()))
            .collect();
        assert_eq!(menu, expected);
    }

    #[test]
    fn bypass_and_the_tab_commands_answer_by_their_chords_outside_the_menu_bar() {
        let registry = Registry::standard(2, Platform::Windows);
        let unlisted: Vec<_> = registry
            .commands()
            .iter()
            .filter(|c| c.menu.is_none())
            .map(|c| (c.id, c.chord.map(|c| c.accelerator()), c.scope))
            .collect();
        let mut expected = vec![
            (CommandId::Bypass, Some("Space".to_string()), Scope::Chain),
            (
                CommandId::NextTab,
                Some("Ctrl+Tab".to_string()),
                Scope::Everywhere,
            ),
            (
                CommandId::PreviousTab,
                Some("Ctrl+Shift+Tab".to_string()),
                Scope::Everywhere,
            ),
        ];
        for n in 1..=9u8 {
            expected.push((
                CommandId::GoToTab(n),
                Some(format!("Ctrl+{n}")),
                Scope::Everywhere,
            ));
        }
        expected.push((
            CommandId::CloseTab,
            Some("Ctrl+F4".to_string()),
            Scope::Everywhere,
        ));
        assert_eq!(unlisted, expected);
        assert_eq!(
            registry.unlisted_chord(chord("Ctrl+Tab")).map(|c| c.id),
            Some(CommandId::NextTab)
        );
        assert_eq!(registry.unlisted_chord(chord("Ctrl+O")), None);
    }

    #[test]
    fn the_keys_of_the_removed_commands_run_nothing() {
        let registry = Registry::standard(2, Platform::Windows);
        // Cancel loading, the interface sound, the panes, the silence, and the parallel's former
        // Ctrl+Shift+N.
        for free in ["F7", "F9", "F6", "Shift+F6", "F11", "F3", "Ctrl+Shift+N"] {
            assert_eq!(registry.find_chord(chord(free)), None, "{free}");
        }
    }

    #[test]
    fn every_command_maps_back_from_its_place_in_the_registry() {
        let registry = Registry::standard(2, Platform::Windows);
        for command in registry.commands() {
            assert_eq!(registry.get(command.id).id, command.id);
            assert_eq!(
                registry.at(registry.index_of(command.id)).map(|c| c.id),
                Some(command.id)
            );
        }
        assert_eq!(registry.at(registry.commands().len()), None);
    }

    #[test]
    fn a_level_goes_by_its_short_name_in_its_submenu_and_by_its_full_one_elsewhere() {
        let levels = [Verbosity::Minimal, Verbosity::Normal];
        crate::text::with_locale("fr", || {
            let short: Vec<String> = levels
                .iter()
                .map(|l| crate::text::menu_label(CommandId::Verbosity(*l)))
                .collect();
            assert_eq!(short, ["&Minimal", "&Normal"]);
            assert_eq!(
                crate::text::command_label(CommandId::Verbosity(Verbosity::Normal)),
                "Annonces : &Normal"
            );
        });
    }

    #[test]
    fn ctrl_e_switches_the_compact_settings_check_item_of_the_options_menu_wherever_the_focus_is() {
        let registry = Registry::standard(2, Platform::Windows);
        let compact = registry.find_chord(chord("Ctrl+E")).unwrap();
        assert_eq!(
            (compact.id, compact.menu, compact.kind, compact.scope),
            (
                CommandId::CompactSettings,
                Some(Menu::Options),
                MenuKind::Check,
                Scope::Everywhere
            )
        );
    }

    #[test]
    fn the_pan_commands_answer_from_the_chain_by_ctrl_shift_left_right_and_home() {
        let registry = Registry::standard(2, Platform::Windows);
        for (text, id) in [
            ("Ctrl+Shift+Left", CommandId::PanLeft),
            ("Ctrl+Shift+Right", CommandId::PanRight),
            ("Ctrl+Shift+Home", CommandId::CentrePan),
        ] {
            let command = registry.find_chord(chord(text)).unwrap();
            assert_eq!(
                (command.id, command.menu, command.scope),
                (id, Some(Menu::Block), Scope::Chain)
            );
        }
    }

    #[test]
    fn ctrl_shift_j_is_no_command() {
        let registry = Registry::standard(2, Platform::Windows);
        assert!(registry.find_chord(chord("Ctrl+Shift+J")).is_none());
    }

    #[test]
    fn the_journal_and_the_announcement_levels_answer_everywhere() {
        let registry = Registry::standard(2, Platform::Windows);
        let journal = registry.find_chord(chord("Ctrl+J")).unwrap();
        assert_eq!(
            (journal.id, journal.menu),
            (CommandId::Journal, Some(Menu::View))
        );
        for level in [Verbosity::Minimal, Verbosity::Normal] {
            let command = registry.get(CommandId::Verbosity(level));
            assert_eq!((command.kind, command.chord), (MenuKind::Radio, None));
            assert_eq!(command.scope, Scope::Everywhere);
        }
    }

    /// Every command with a chord on a Mac, with each of its chords as the help writes them in
    /// English, the system chord marked.
    fn mac_chords_in_english(registry: &Registry) -> Vec<String> {
        crate::text::with_locale("en", || {
            registry
                .commands()
                .iter()
                .filter(|c| c.chord.is_some() || c.system.is_some())
                .map(|c| {
                    let mut chords: Vec<String> = c
                        .chord
                        .into_iter()
                        .chain(c.aliases.iter().copied())
                        .map(|chord| chord.written(Platform::Mac))
                        .collect();
                    if let Some(system) = c.system {
                        chords.push(format!("system {}", system.written(Platform::Mac)));
                    }
                    format!("{:?}: {}", c.id, chords.join(" / "))
                })
                .collect()
        })
    }

    #[test]
    fn on_a_mac_each_command_has_the_shortcut_decided_for_it() {
        let registry = Registry::standard(2, Platform::Mac);
        let mut expected = vec![
            "NewChain: Command-N",
            "OpenProject: Command-O",
            "SaveProject: Command-S",
            "SaveAs: Shift-Command-S",
            "Exit: Command-Q",
            "Undo: Command-Z",
            "Redo: Shift-Command-Z",
            "Cut: Command-X",
            "Copy: Command-C",
            "Paste: Command-V",
            "Duplicate: Command-D",
            "Delete: Delete / Command-Delete / Forward Delete",
            "Rename: F2",
            "Add: Command-B",
            "AddParallel: Shift-Command-B",
            "AddGain: Shift-Command-O",
            "AddDelay: Shift-Command-D",
            "AddReverb: Shift-Command-R",
            "AddCompressor: Shift-Command-C",
            "AddNoiseGate: Shift-Command-G",
            "MoveUp: Option-Up Arrow",
            "MoveDown: Option-Down Arrow",
            "MoveLeft: Option-Left Arrow",
            "MoveRight: Option-Right Arrow",
            "LoadModel: Control-M",
            "ImpulseResponse: Command-R",
            "RemoveImpulseResponse: Shift-Command-I",
            "OpenNamMeter: Command-L",
            "PanLeft: Shift-Command-Left Arrow",
            "PanRight: Shift-Command-Right Arrow",
            "CentrePan: Shift-Command-Home / Shift-Command-Down Arrow",
            "AudioToggle: F5",
            "EmergencyMute: Control-Shift-Space bar / system Control-Shift-Space bar",
            "AudioSettings: Command-Comma / F4",
            "AudioStatus: Command-I",
            "BrowseTone3000: Shift-Command-T",
            "Palette: Shift-Command-P",
            "Journal: Command-J",
            "CompactSettings: Command-E",
            "Help: F1",
            "Bypass: Space bar",
            "NextTab: Control-Tab / Shift-Command-Right Bracket",
            "PreviousTab: Control-Shift-Tab / Shift-Command-Left Bracket",
        ]
        .into_iter()
        .map(String::from)
        .collect::<Vec<_>>();
        for n in 1..=9 {
            expected.push(format!("GoToTab({n}): Command-{n}"));
        }
        expected.push("CloseTab: Command-W".to_string());
        assert_eq!(mac_chords_in_english(&registry), expected);
    }

    #[test]
    fn on_windows_every_chord_stays_and_tone3000_moves_to_ctrl_shift_t() {
        let registry = Registry::standard(2, Platform::Windows);
        let tone3000 = registry.get(CommandId::BrowseTone3000);
        assert_eq!(tone3000.chord, Some(chord("Ctrl+Shift+T")));
        assert_eq!(registry.find_chord(chord("Ctrl+T")), None);
        let chords = |id| {
            let c = registry.get(id);
            (c.chord, c.aliases.clone(), c.system)
        };
        assert_eq!(chords(CommandId::Exit), (None, vec![], None));
        assert_eq!(
            chords(CommandId::Redo),
            (Some(chord("Ctrl+Y")), vec![], None)
        );
        assert_eq!(
            chords(CommandId::Delete),
            (Some(chord("Delete")), vec![], None)
        );
        assert_eq!(
            chords(CommandId::LoadModel),
            (Some(chord("Ctrl+M")), vec![], None)
        );
        assert_eq!(
            chords(CommandId::CentrePan),
            (Some(chord("Ctrl+Shift+Home")), vec![], None)
        );
        assert_eq!(
            chords(CommandId::AudioSettings),
            (Some(chord("F4")), vec![], None)
        );
        assert_eq!(
            chords(CommandId::CloseTab),
            (Some(chord("Ctrl+F4")), vec![], None)
        );
        assert_eq!(
            chords(CommandId::NextTab),
            (Some(chord("Ctrl+Tab")), vec![], None)
        );
    }

    #[test]
    fn ctrl_t_is_free_and_tone3000_is_on_ctrl_shift_t_on_both_systems() {
        for platform in [Platform::Windows, Platform::Mac] {
            let registry = Registry::standard(2, platform);
            assert_eq!(registry.find_chord(chord("Ctrl+T")), None, "{platform:?}");
            assert_eq!(
                registry.find_chord(chord("Ctrl+Shift+T")).map(|c| c.id),
                Some(CommandId::BrowseTone3000),
                "{platform:?}"
            );
        }
    }

    #[test]
    fn on_a_mac_no_command_takes_a_shortcut_the_mac_keeps() {
        let registry = Registry::standard(2, Platform::Mac);
        for command in registry.commands() {
            for chord in command.chords() {
                assert!(
                    !is_reserved_on_mac(chord, command.role),
                    "{:?} takes {}",
                    command.id,
                    chord.accelerator()
                );
            }
        }
        for reserved in MAC_RESERVED {
            assert!(
                registry.find_chord(chord(reserved)).is_none()
                    || matches!(*reserved, "Ctrl+Q" | "Ctrl+,"),
                "{reserved}"
            );
        }
    }

    #[test]
    fn a_shortcut_the_mac_keeps_is_refused_on_a_mac_only() {
        for reserved in [
            "Ctrl+M",
            "Ctrl+H",
            "Ctrl+Tab",
            "Ctrl+Shift+Space",
            "Ctrl+F5",
            "RawCtrl+Alt+F",
            "RawCtrl+Up",
            "RawCtrl+F2",
            "RawCtrl+A",
            "RawCtrl+E",
            "Ctrl+,",
            "Ctrl+Q",
        ] {
            let commands = || {
                vec![Command::new(CommandId::Help, Menu::Help, Scope::Everywhere).chord(reserved)]
            };
            assert_eq!(
                Registry::new(commands(), Platform::Mac).unwrap_err(),
                RegistryError::ReservedOnMac {
                    chord: chord(reserved),
                    command: CommandId::Help
                },
                "{reserved}"
            );
            if !reserved.starts_with("RawCtrl") {
                assert!(
                    Registry::new(commands(), Platform::Windows).is_ok(),
                    "{reserved}"
                );
            }
        }
    }

    #[test]
    fn the_settings_and_quit_take_their_own_mac_shortcuts() {
        let with_role = |chord: &str, role| {
            Registry::new(
                vec![
                    Command::new(CommandId::Help, Menu::Help, Scope::Everywhere)
                        .chord(chord)
                        .role(role),
                ],
                Platform::Mac,
            )
        };
        assert!(with_role("Ctrl+,", Role::Preferences).is_ok());
        assert!(with_role("Ctrl+Q", Role::Quit).is_ok());
        assert!(with_role("Ctrl+Q", Role::Preferences).is_err());
        assert!(with_role("Ctrl+,", Role::About).is_err());
    }

    #[test]
    fn the_macs_control_key_is_refused_on_windows() {
        let error = Registry::new(
            vec![Command::new(CommandId::Help, Menu::Help, Scope::Everywhere).chord("RawCtrl+M")],
            Platform::Windows,
        )
        .unwrap_err();
        assert_eq!(
            error,
            RegistryError::MacKeyOnWindows {
                chord: chord("RawCtrl+M"),
                command: CommandId::Help
            }
        );
    }

    #[test]
    fn a_mac_chord_counts_against_the_others_on_a_mac_only() {
        let commands = || {
            vec![
                Command::new(CommandId::Help, Menu::Help, Scope::Everywhere)
                    .chord("F1")
                    .mac("Ctrl+B", &[]),
                Command::new(CommandId::Add, Menu::Chain, Scope::Everywhere).chord("Ctrl+B"),
            ]
        };
        assert!(Registry::new(commands(), Platform::Windows).is_ok());
        assert!(matches!(
            Registry::new(commands(), Platform::Mac),
            Err(RegistryError::DuplicateChord { .. })
        ));
    }

    #[test]
    fn about_settings_and_quit_go_to_the_application_menu_on_a_mac_only() {
        let mac = Registry::standard(2, Platform::Mac);
        let windows = Registry::standard(2, Platform::Windows);
        let roles = |registry: &Registry| -> Vec<(CommandId, Role)> {
            registry
                .commands()
                .iter()
                .filter_map(|c| Some((c.id, registry.app_menu_role(c.id)?)))
                .collect()
        };
        assert_eq!(
            roles(&mac),
            [
                (CommandId::Exit, Role::Quit),
                (CommandId::AudioSettings, Role::Preferences),
                (CommandId::About, Role::About),
            ]
        );
        assert_eq!(roles(&windows), []);
        assert_eq!(mac.platform(), Platform::Mac);
        crate::text::with_locale("fr", || {
            assert_eq!(mac.menu_label(CommandId::AudioSettings), "Réglages…");
            assert_eq!(
                windows.menu_label(CommandId::AudioSettings),
                crate::text::menu_label(CommandId::AudioSettings)
            );
            assert_eq!(
                mac.menu_label(CommandId::About),
                crate::text::menu_label(CommandId::About)
            );
        });
    }
}
