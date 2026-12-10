//! The file browser of a block: a folder and its subfolders, searched by file and folder names and
//! by what each file says, its details readable before it is chosen. It reads the subfolders,
//! where TONE3000 puts each tone's files. One [`FileKind`] lists NAM models (Ctrl+M), the other
//! impulse response WAV files (Ctrl+R, and a convolution block being added).
//!
//! Controls are created in reading order, each label just before the control it names. The line
//! that counts the results names the list.
//!
//! While it is open, the selection is heard at once (`namplivi_core::preview`): the window plays
//! what the browser asks through its [`Previewer`], and the details say first why a file plays
//! silence, or plays without a declared sample rate.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};

use namplivi_core::chord::{Chord, Key};
use namplivi_core::commands::CommandId;
use namplivi_core::dialog_keys::DialogKey;
use namplivi_core::folders::Kind as FolderKind;
use namplivi_core::impulse::invalid_text;
use namplivi_core::model::{CatalogEntry, Facts, count_text, response_count_text, search};
use namplivi_core::preview::{Choices, Trial, model_trial, response_trial};
use namplivi_core::text::{command_label, plain};
use namplivi_core::text::{fill, t};
use wxdragon::prelude::*;
use wxdragon::timer::Timer;

use crate::ir_file;
use crate::nam_file::{self, Scan};
use crate::window::{answer_audio_chord, chord_of};

const POLL_MS: i32 = 50;

/// A scan that finished, or `None` when it was cancelled.
type ScanResult = Option<Result<Scan, String>>;

/// The kind of file a browser lists, reads and lets the user hear.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    /// NAM models, each offering its sizes.
    Model,
    /// Impulse response WAV files, held to the engine's WAV rules.
    ImpulseResponse,
}

impl FileKind {
    /// Everything the browser says and does differently for this kind.
    pub fn description(self) -> &'static Description {
        match self {
            FileKind::Model => &MODEL,
            FileKind::ImpulseResponse => &IMPULSE_RESPONSE,
        }
    }
}

/// What differs between the kinds of file a browser lists, the texts as functions so that each is
/// translated when it is shown.
pub struct Description {
    title: fn() -> String,
    /// The user's folder the browser starts in.
    pub folder_kind: FolderKind,
    extension: &'static str,
    /// What the file at a path says about itself, or why it cannot be read.
    read: fn(&Path) -> Result<Facts, String>,
    /// What the preview plays of an entry at a size, or why it plays nothing.
    trial: fn(&CatalogEntry, Option<usize>) -> Trial,
    reading: fn() -> String,
    count: fn(usize) -> String,
    folder_label: fn() -> String,
    details_label: fn() -> String,
    /// The title of the folder picker.
    picker: fn() -> String,
    /// The message and the wildcard of the file dialog.
    open: fn() -> (String, String),
    /// Whether "Listen alone" needs a model before the block: a model is heard alone by itself.
    pub alone_needs_a_model: bool,
    helps: Helps,
}

static MODEL: Description = Description {
    title: || t("NAM model browser"),
    folder_kind: FolderKind::Model,
    extension: "nam",
    read: |path| nam_file::inspect(path).map(Facts::Model),
    trial: |entry, size| {
        let info = entry
            .info
            .as_ref()
            .map_err(String::clone)
            .map(|facts| facts.model().cloned().unwrap_or_default());
        match (&info, size) {
            (Ok(info), Some(size)) => match info.at_size(size) {
                Some(sized) => model_trial(&Ok(sized)),
                None => Trial::Silent {
                    reason: t("Unknown NAM model size."),
                },
            },
            (info, _) => model_trial(info),
        }
    },
    reading: || t("Reading the NAM files…"),
    count: count_text,
    folder_label: || t("Models &folder; Enter reads it"),
    details_label: || t("Model &details"),
    picker: || t("Models folder"),
    open: || {
        (
            t("Open a NAM model"),
            t("NAM model (*.nam)|*.nam|All files (*.*)|*.*"),
        )
    },
    alone_needs_a_model: false,
    helps: Helps {
        folder: || {
            fill(
                &t(
                    "The folder whose NAM files, and those of its subfolders, are listed: type it, then Enter reads it. {0} comes back here from anywhere in the window.",
                ),
                &[&key(DialogKey::FolderField)],
            )
        },
        choose: || t("Chooses the models folder in a folder picker, then reads it."),
        query: || {
            fill(
                &t(
                    "Narrows the list as you type: the search ignores accents and case, requires every word, and also looks in the folder names. Down goes to the list; Enter loads the selected model. {0} comes back here.",
                ),
                &[&key(DialogKey::Search)],
            )
        },
        list: || {
            t(
                "The models found: the arrows move through them without loading them, and the details follow the selection. Enter loads the selected model.",
            )
        },
        details: || {
            t(
                "The selected model's metadata. Missing metadata stays unknown. Reading the metadata does not prove that the engine can play the model.",
            )
        },
        alone: Choices::alone_help,
        open: || t("Loads a NAM file chosen in a file dialog, without going through the list."),
        load: || t("Loads the selected model and closes the window."),
        window: || {
            let browsing = fill(
                &t(
                    "Type a folder then press Enter, or choose a folder. Its NAM files and those of its subfolders are read. {0} goes to the folder, {1} to the search, {2} reads the folder again; F5 starts or stops the sound, as everywhere. The search ignores accents and case, requires every word, and also looks in the folder names. Down from the search goes to the list; its arrows move through the models without loading them. Tab reaches the details. Enter from the list or the search loads the selected model; Escape cancels. Missing metadata stays unknown. Reading the metadata does not prove that the engine can play the model.",
                ),
                &browsing_keys().each_ref().map(String::as_str),
            );
            format!("{browsing} {}", sizes_help())
        },
    },
};

static IMPULSE_RESPONSE: Description = Description {
    title: || t("Impulse response browser"),
    folder_kind: FolderKind::ImpulseResponse,
    extension: "wav",
    read: |path| ir_file::inspect(path).map(Facts::Response),
    trial: |entry, _| {
        response_trial(
            &entry
                .info
                .as_ref()
                .map_err(String::clone)
                .and_then(|facts| match facts {
                    Facts::Response(asset) => Ok(asset.clone()),
                    Facts::Model(_) => Err(invalid_text()),
                }),
        )
    },
    reading: || t("Reading the WAV files…"),
    count: response_count_text,
    folder_label: || t("Impulse responses &folder; Enter reads it"),
    details_label: || t("Impulse response &details"),
    picker: || t("Impulse responses folder"),
    open: || {
        (
            plain(&command_label(CommandId::ImpulseResponse)),
            t("Impulse response WAV (*.wav)|*.wav|All files (*.*)|*.*"),
        )
    },
    alone_needs_a_model: true,
    helps: Helps {
        folder: || {
            fill(
                &t(
                    "The folder whose WAV files, and those of its subfolders, are listed: type it, then Enter reads it. {0} comes back here from anywhere in the window.",
                ),
                &[&key(DialogKey::FolderField)],
            )
        },
        choose: || t("Chooses the impulse responses folder in a folder picker, then reads it."),
        query: || {
            fill(
                &t(
                    "Narrows the list as you type: the search ignores accents and case, requires every word, and also looks in the folder names. Down goes to the list; Enter loads the selected impulse response. {0} comes back here.",
                ),
                &[&key(DialogKey::Search)],
            )
        },
        list: || {
            t(
                "The impulse responses found: the arrows move through them without loading them, and the details follow the selection. Enter loads the selected impulse response.",
            )
        },
        details: || {
            t(
                "The selected impulse response's sound: its sample rate, its channels and its duration, or why the engine cannot play it.",
            )
        },
        alone: || {
            t(
                "When checked, the impulse response tried is heard after a model alone, without the rest of the chain: the block's own model, or, for a convolution block, the nearest NAM block with a model before it. Unchecked, the whole chain is heard.",
            )
        },
        open: || t("Loads a WAV file chosen in a file dialog, without going through the list."),
        load: || t("Loads the selected impulse response and closes the window."),
        window: || {
            fill(
                &t(
                    "Type a folder then press Enter, or choose a folder. Its WAV files and those of its subfolders are read. {0} goes to the folder, {1} to the search, {2} reads the folder again; F5 starts or stops the sound, as everywhere. The search ignores accents and case, requires every word, and also looks in the folder names. Down from the search goes to the list; its arrows move through the impulse responses without loading them. Tab reaches the details. Enter from the list or the search loads the selected impulse response; Escape cancels.",
                ),
                &browsing_keys().each_ref().map(String::as_str),
            )
        },
    },
};

/// The helps of the controls whose text depends on the kind of file listed.
struct Helps {
    folder: fn() -> String,
    choose: fn() -> String,
    query: fn() -> String,
    list: fn() -> String,
    details: fn() -> String,
    alone: fn() -> String,
    open: fn() -> String,
    load: fn() -> String,
    window: fn() -> String,
}

/// The window's side of the preview: what the browser asks to hear on the block it was opened
/// for.
pub trait Previewer {
    /// Hears `trial`, read from the file at `file`, on the block, `alone` or in the chain; `None`
    /// gives the project's chain back.
    fn hear(&self, trial: Option<Trial>, file: &str, alone: bool);
    /// The trial heard now: the one asked for, or the silence the engine's refusal put in its
    /// place, with the engine's reason.
    fn in_force(&self) -> Option<Trial>;
    /// Why the block cannot be heard alone with the file tried, if it cannot.
    fn alone_hindrance(&self) -> Option<String>;
    /// Whether the tab the browser hears on is going: its instance closed its link. The preview
    /// stops with it, the browser closing as if cancelled.
    fn gone(&self) -> bool;
}

/// The labels with a mnemonic, each named after the control it names.
struct Labels {
    folder: String,
    choose: String,
    refresh: String,
    query: String,
    details: String,
    open: String,
    load: String,
    size: String,
    preview: String,
    alone: String,
}

impl Labels {
    fn new(kind: &Description) -> Labels {
        Labels {
            folder: (kind.folder_label)(),
            choose: t("C&hoose a folder…"),
            refresh: t("&Refresh"),
            query: t("&Search names, folders and metadata"),
            details: (kind.details_label)(),
            open: t("&Open a file…"),
            load: t("&Load"),
            size: t("&Model size to load"),
            preview: Choices::preview_label(),
            alone: Choices::alone_label(),
        }
    }

    /// Every label with a mnemonic, in reading order.
    #[cfg(test)]
    fn all(&self) -> [&str; 10] {
        [
            &self.folder,
            &self.choose,
            &self.refresh,
            &self.query,
            &self.details,
            &self.size,
            &self.preview,
            &self.alone,
            &self.open,
            &self.load,
        ]
    }
}

fn refresh_help() -> String {
    fill(
        &t("Reads the folder again, as {0} does."),
        &[&key(DialogKey::ReadAgain)],
    )
}

/// `dialog_key` as this system writes it.
fn key(dialog_key: DialogKey) -> String {
    dialog_key.written(crate::platform::current())
}

/// The browser's keys to the folder, to the search and to read the folder again, as its help
/// names them.
fn browsing_keys() -> [String; 3] {
    [
        key(DialogKey::FolderField),
        key(DialogKey::Search),
        key(DialogKey::ReadAgain),
    ]
}

/// What a model of the recent format offers: several sizes, one chosen at load time.
fn sizes_help() -> String {
    t(
        "A model published in the recent format holds several sizes: the list “Model size to load” offers them, the largest chosen by default. A reduced size costs less computation and sounds slightly less close. The size is fixed at load time: the engine never changes it while the sound plays.",
    )
}

/// What the user chose: the file to load, if any, the last folder the browser read, chosen
/// or not, where it opens next, and the preview's two boxes as they were left.
pub struct Chosen {
    pub file: Option<Facts>,
    pub folder_read: Option<PathBuf>,
    pub choices: Choices,
}

#[derive(Default)]
struct State {
    catalog: Vec<CatalogEntry>,
    /// Indexes into `catalog` of the entries the search finds, in list order.
    matches: Vec<usize>,
    reading: Option<(Arc<AtomicBool>, Receiver<ScanResult>)>,
    folder: String,
    /// The last folder a read started on; a read left unfinished still counts.
    read: Option<PathBuf>,
    chosen: Option<Facts>,
    /// The trial the details were written for: they are written again when the window puts
    /// another in force.
    heard: Option<Trial>,
    /// Closing as if cancelled, its tab gone.
    cancelled: bool,
    /// The block's own file, selected when the first folder read lists it.
    block_file: Option<PathBuf>,
}

struct Controls {
    dialog: Dialog,
    panel: Panel,
    folder: TextCtrl,
    query: TextCtrl,
    count: StaticText,
    list: ListBox,
    details: TextCtrl,
    size_caption: StaticText,
    /// Shown only for a container that offers several sizes.
    size: Choice,
    /// The path of the model the size list was filled for: it is filled again only when the
    /// selected model changes, so a size already chosen is never lost.
    sizes_of: RefCell<String>,
    preview: CheckBox,
    alone: CheckBox,
    load: Button,
    kind: &'static Description,
    previewer: Rc<dyn Previewer>,
    /// Why "Listen alone" is greyed, when it is: the details of a file say it first, checked or
    /// not, since a greyed box is skipped by Tab.
    alone_hindrance: Option<String>,
}

impl Controls {
    fn selected<'a>(&self, state: &'a State) -> Option<&'a CatalogEntry> {
        let index = self.list.get_selection()? as usize;
        state.matches.get(index).map(|&i| &state.catalog[i])
    }

    /// The list brought up to the search, the selection kept when its model is still found.
    fn refresh(&self, state: &mut State) {
        let selected = self.selected(state).map(|e| e.relative.clone());
        self.refresh_on(state, selected);
    }

    /// The list brought up to the search, selected on the entry listed as `selected` when it is
    /// found, on the first otherwise.
    fn refresh_on(&self, state: &mut State, selected: Option<String>) {
        let found: Vec<usize> = search(&state.catalog, &self.query.get_value())
            .into_iter()
            .map(|entry| {
                state
                    .catalog
                    .iter()
                    .position(|e| std::ptr::eq(e, entry))
                    .expect("from the catalog")
            })
            .collect();
        state.matches = found;
        let labels: Vec<String> = state
            .matches
            .iter()
            .map(|&i| state.catalog[i].label())
            .collect();
        let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
        self.list.set_items(&labels);
        if !state.matches.is_empty() {
            let at = state
                .matches
                .iter()
                .position(|&i| Some(&state.catalog[i].relative) == selected.as_ref())
                .unwrap_or(0);
            self.list.set_selection(at as u32, true);
        }
        let count = if state.reading.is_some() {
            (self.kind.reading)()
        } else {
            (self.kind.count)(state.matches.len())
        };
        self.count.set_label(&count);
        self.show_details(state);
    }

    /// The details of the selection, after the preview has been asked to hear it.
    fn show_details(&self, state: &mut State) {
        let entry = self.selected(state);
        self.fill_sizes(entry);
        let size = self.chosen_size();
        let trial = entry
            .filter(|_| self.preview.get_value())
            .map(|entry| (self.kind.trial)(entry, size));
        let file = entry.map_or("", |e| e.relative.as_str());
        self.previewer
            .hear(trial.clone(), file, self.alone.get_value());
        state.heard = trial;
        self.write_details(state);
    }

    /// The details of the selection, the trial heard first said when there is something to say.
    fn write_details(&self, state: &State) {
        let entry = self.selected(state);
        let model = entry.and_then(|e| e.info.as_ref().ok()?.model());
        let text = match (entry, model, self.chosen_size()) {
            (None, ..) => (self.kind.helps.window)(),
            (Some(_), Some(info), Some(size)) => info
                .at_size(size)
                .map_or_else(|| info.details(), |sized| sized.details()),
            (Some(entry), ..) => entry.details(),
        };
        let notes: Vec<String> = self
            .alone_hindrance
            .clone()
            .into_iter()
            .chain(state.heard.as_ref().and_then(Trial::note))
            .collect();
        let text = if entry.is_some() && !notes.is_empty() {
            format!("{}\n{text}", notes.join("\n"))
        } else {
            text
        };
        self.details.set_value(&text.replace('\n', "\r\n"));
        self.load
            .enable(state.reading.is_none() && entry.is_some_and(|e| e.info.is_ok()));
    }

    /// The size list brought to the selected model: shown, filled and on its default size for a
    /// container of several sizes, hidden otherwise.
    fn fill_sizes(&self, entry: Option<&CatalogEntry>) {
        let info = entry.and_then(|e| e.info.as_ref().ok()?.model());
        let path = info.map(|i| i.path.clone()).unwrap_or_default();
        if *self.sizes_of.borrow() == path {
            return;
        }
        *self.sizes_of.borrow_mut() = path;
        self.size.clear();
        let offered = info.filter(|i| i.sizes.len() > 1);
        if let Some(info) = offered {
            for size in (0..info.sizes.len()).filter_map(|i| info.at_size(i)) {
                self.size.append(&size.size_label());
            }
            if let Some(default) = info.default_size() {
                self.size.set_selection(default as u32);
            }
        }
        let shown = offered.is_some();
        if self.size.is_shown() != shown {
            self.size_caption.show(shown);
            self.size.show(shown);
            self.panel.layout();
        }
    }

    /// The size chosen in the list, when it is shown.
    fn chosen_size(&self) -> Option<usize> {
        self.size
            .is_shown()
            .then(|| self.size.get_selection())
            .flatten()
            .map(|i| i as usize)
    }

    /// Reads the folder typed in the field, off the UI thread; what was read before is forgotten.
    fn read_folder(&self, state: &mut State) {
        if let Some((cancelled, _)) = state.reading.take() {
            cancelled.store(true, Ordering::Relaxed);
        }
        let folder = self.folder.get_value();
        let (extension, read) = (self.kind.extension, self.kind.read);
        if let Ok(absolute) = std::path::absolute(&folder)
            && absolute.is_dir()
        {
            state.read = Some(absolute);
        }
        let cancelled = Arc::new(AtomicBool::new(false));
        let (sender, receiver) = mpsc::channel();
        let flag = cancelled.clone();
        std::thread::spawn(move || {
            let _ = sender.send(nam_file::scan_files(
                Path::new(&folder),
                extension,
                read,
                &flag,
            ));
        });
        state.catalog.clear();
        state.reading = Some((cancelled, receiver));
        self.refresh(state);
    }

    /// The file `path`, a model at `size` or at its largest, read again: the file may have changed
    /// since the folder was read. The dialog closes on success; a file that cannot be read, or no
    /// longer offers that size, is explained in the details.
    fn accept(&self, state: &mut State, path: &str, size: Option<usize>) {
        let read = (self.kind.read)(Path::new(path)).and_then(|facts| match (facts, size) {
            (Facts::Model(info), Some(size)) => info
                .at_size(size)
                .map(Facts::Model)
                .ok_or_else(|| t("Unknown NAM model size.")),
            (facts, _) => Ok(facts),
        });
        match read {
            Ok(info) => {
                if let Some(dir) = Path::new(info.path()).parent() {
                    state.folder = dir.display().to_string();
                }
                state.chosen = Some(info);
                self.dialog.end_modal(ID_OK);
            }
            Err(error) => {
                self.count.set_label(&t("Reading failed; see the details."));
                self.details
                    .set_value(&format!("{}\r\n{path}\r\n{error}", t("Unreadable file")));
                self.details.set_focus();
            }
        }
    }
}

/// How `file` is listed in `scan`, when the scan found it. Windows paths ignore case.
fn listed_as(scan: &Scan, file: &Path) -> Option<String> {
    let file = std::path::absolute(file)
        .ok()?
        .display()
        .to_string()
        .to_lowercase();
    scan.entries
        .iter()
        .find(|e| {
            scan.folder
                .join(&e.relative)
                .display()
                .to_string()
                .to_lowercase()
                == file
        })
        .map(|e| e.relative.clone())
}

/// Shows the browser over `parent`, reading the folder `initial` at once unless it is blank, the
/// list on `block_file`, the block's own file, when that first read finds it.
pub fn show(
    parent: &dyn WxWidget,
    kind: FileKind,
    initial: &str,
    block_file: Option<&Path>,
    choices: Choices,
    previewer: Rc<dyn Previewer>,
) -> Chosen {
    let kind = kind.description();
    let dialog = Dialog::builder(parent, &(kind.title)())
        .with_size(820, 700)
        .build();
    crate::window::answer_emergency_mute(&dialog);
    let panel = Panel::builder(&dialog).build();
    panel.set_label("");
    let labels = Labels::new(kind);
    let helps = &kind.helps;
    let alone_hindrance = previewer.alone_hindrance();
    let caption = |text: &str| StaticText::builder(&panel).with_label(text).build();
    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    let grow = SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right | SizerFlag::Bottom;

    let folder_caption = caption(&labels.folder);
    let folder = TextCtrl::builder(&panel)
        .with_value(initial)
        .with_style(TextCtrlStyle::ProcessEnter)
        .build();
    let choose = Button::builder(&panel).with_label(&labels.choose).build();
    let refresh = Button::builder(&panel).with_label(&labels.refresh).build();
    let query_caption = caption(&labels.query);
    let query = TextCtrl::builder(&panel).build();
    let count = caption(&t("Type a folder or open a file."));
    let list = ListBox::builder(&panel).build();
    let details_caption = caption(&labels.details);
    let details = TextCtrl::builder(&panel)
        .with_value(&(helps.window)())
        .with_style(TextCtrlStyle::MultiLine | TextCtrlStyle::ReadOnly)
        .build();
    // A recent model packs several sizes. One is chosen here and never changes afterwards: the
    // engine loads that size and swaps nothing while the sound plays.
    let size_caption = caption(&labels.size);
    let size = Choice::builder(&panel).build();
    crate::platform::keep_drop_down_from_a_still_pointer(size.get_handle());
    size_caption.show(false);
    size.show(false);
    let preview = CheckBox::builder(&panel)
        .with_label(&labels.preview)
        .build();
    preview.set_value(choices.preview);
    let alone = CheckBox::builder(&panel).with_label(&labels.alone).build();
    alone.set_value(choices.alone);
    // Nothing loaded to hear the response with: only the whole chain can be heard.
    alone.enable(alone_hindrance.is_none());
    let open = Button::builder(&panel).with_label(&labels.open).build();
    let load = Button::builder(&panel)
        .with_id(ID_OK)
        .with_label(&labels.load)
        .build();
    let cancel = Button::builder(&panel)
        .with_id(ID_CANCEL)
        .with_label(&t("Cancel"))
        .build();
    load.set_default();
    load.enable(false);
    dialog.set_escape_id(ID_CANCEL);

    sizer.add(&folder_caption, 0, SizerFlag::All, 8);
    sizer.add(&folder, 0, grow, 8);
    let folder_buttons = BoxSizer::builder(Orientation::Horizontal).build();
    folder_buttons.add(&choose, 0, SizerFlag::All, 4);
    folder_buttons.add(&refresh, 0, SizerFlag::All, 4);
    sizer.add_sizer(&folder_buttons, 0, SizerFlag::AlignRight, 4);
    sizer.add(&query_caption, 0, SizerFlag::All, 8);
    sizer.add(&query, 0, grow, 8);
    sizer.add(&count, 0, SizerFlag::All, 8);
    sizer.add(&list, 1, grow, 8);
    sizer.add(&details_caption, 0, SizerFlag::All, 8);
    sizer.add(&details, 1, grow, 8);
    let size_row = BoxSizer::builder(Orientation::Horizontal).build();
    size_row.add(
        &size_caption,
        1,
        SizerFlag::AlignCenterVertical | SizerFlag::Right,
        8,
    );
    size_row.add(&size, 2, SizerFlag::Expand, 0);
    sizer.add_sizer(&size_row, 0, grow, 8);
    let boxes = BoxSizer::builder(Orientation::Horizontal).build();
    boxes.add(&preview, 0, SizerFlag::All, 4);
    boxes.add(&alone, 0, SizerFlag::All, 4);
    sizer.add_sizer(&boxes, 0, grow, 8);
    let buttons = BoxSizer::builder(Orientation::Horizontal).build();
    buttons.add(&open, 0, SizerFlag::All, 4);
    buttons.add(&load, 0, SizerFlag::All, 4);
    buttons.add(&cancel, 0, SizerFlag::All, 4);
    sizer.add_sizer(&buttons, 0, SizerFlag::AlignRight | SizerFlag::All, 4);
    panel.set_sizer(sizer, true);
    let dialog_sizer = BoxSizer::builder(Orientation::Vertical).build();
    dialog_sizer.add(&panel, 1, SizerFlag::Expand, 0);
    dialog.set_sizer(dialog_sizer, true);

    let controls = Rc::new(Controls {
        dialog,
        panel,
        folder,
        query,
        count,
        list,
        details,
        size_caption,
        size,
        sizes_of: RefCell::new(String::new()),
        preview,
        alone,
        load,
        kind,
        previewer,
        alone_hindrance,
    });
    let state = Rc::new(RefCell::new(State {
        folder: initial.to_string(),
        block_file: block_file.map(Path::to_path_buf),
        ..State::default()
    }));
    let timer = Timer::new(&dialog);

    macro_rules! with {
        ($($name:ident),*; $body:expr) => {{
            $(let $name = $name.clone();)*
            $body
        }};
    }
    with!(controls, state; folder.on_text_enter(move |event| {
        event.skip(false);
        controls.read_folder(&mut state.borrow_mut());
    }));
    with!(controls, state; refresh.on_click(move |_| {
        controls.read_folder(&mut state.borrow_mut());
        controls.query.set_focus();
    }));
    with!(controls, state; choose.on_click(move |_| {
        let title = (controls.kind.picker)();
        let picker = DirDialog::builder(&controls.dialog, &title, &controls.folder.get_value())
            .build();
        if picker.show_modal() == ID_OK
            && let Some(path) = picker.get_path()
        {
            controls.folder.set_value(&path);
            controls.read_folder(&mut state.borrow_mut());
            controls.query.set_focus();
        }
    }));
    with!(controls, state; open.on_click(move |_| {
        let (message, wildcard) = (controls.kind.open)();
        let picker = FileDialog::builder(&controls.dialog)
            .with_message(&message)
            .with_default_dir(&state.borrow().folder)
            .with_wildcard(&wildcard)
            .with_style(FileDialogStyle::Open | FileDialogStyle::FileMustExist)
            .build();
        if picker.show_modal() == ID_OK
            && let Some(path) = picker.get_path()
        {
            controls.accept(&mut state.borrow_mut(), &path, None);
        }
    }));
    with!(controls, state; query.on_text_changed(move |_| {
        controls.refresh(&mut state.borrow_mut());
    }));
    with!(controls, state; list.on_selection_changed(move |_| {
        controls.show_details(&mut state.borrow_mut());
    }));
    // Another size is another model to hear.
    with!(controls, state; size.on_selection_changed(move |_| {
        controls.show_details(&mut state.borrow_mut());
    }));
    with!(controls, state; preview.on_toggled(move |_| {
        controls.show_details(&mut state.borrow_mut());
    }));
    with!(controls, state; alone.on_toggled(move |_| {
        controls.show_details(&mut state.borrow_mut());
    }));
    let accept_selected = {
        let controls = controls.clone();
        let state = state.clone();
        move || {
            let path = {
                let state = state.borrow();
                controls
                    .selected(&state)
                    .and_then(|e| e.info.as_ref().ok())
                    .map(|info| info.path().to_string())
            };
            if let Some(path) = path
                && state.borrow().reading.is_none()
            {
                let size = controls.chosen_size();
                controls.accept(&mut state.borrow_mut(), &path, size);
            }
        }
    };
    {
        let accept = accept_selected.clone();
        controls.list.on_item_double_clicked(move |_| accept());
    }
    {
        let accept = accept_selected.clone();
        // Consumed: the dialog's own OK handler would close it without a model.
        controls.load.on_click(move |event| {
            event.event.skip(false);
            accept();
        });
    }
    // The browser's own keys, wherever the focus is inside it.
    let keys = {
        let controls = controls.clone();
        let state = state.clone();
        move |chord: Chord| -> bool {
            match chord.key {
                Key::Char('L') if chord.ctrl => {
                    controls.folder.set_focus();
                    controls.folder.select_all();
                }
                Key::Char('F') if chord.ctrl => {
                    controls.query.set_focus();
                    controls.query.select_all();
                }
                Key::Char('R') if chord.ctrl => controls.read_folder(&mut state.borrow_mut()),
                // F5 is the sound's, as everywhere.
                _ => return answer_audio_chord(chord),
            }
            true
        }
    };
    let keys = Rc::new(keys);
    let handler = |down_to_list: bool| {
        let keys = keys.clone();
        let controls = controls.clone();
        let state = state.clone();
        move |event: WindowEventData| {
            if let WindowEventData::Keyboard(key) = &event {
                let raw = &key.event;
                let Some(code) = raw.get_key_code() else {
                    return;
                };
                // A Down without the extended-key flag reads as the keypad's, as a posted key
                // or the keypad without Num Lock gives it: both are Down here.
                if down_to_list
                    && (code == WXK_DOWN || code == WXK_NUMPAD_DOWN)
                    && !state.borrow().matches.is_empty()
                {
                    event.skip(false);
                    controls.list.set_focus();
                    return;
                }
                let chord = chord_of(raw);
                if let Some(chord) = chord
                    && keys(chord)
                {
                    event.skip(false);
                }
            }
        }
    };
    controls.folder.on_key_down(handler(false));
    controls.query.on_key_down(handler(true));
    controls.list.on_key_down(handler(false));
    controls.details.on_key_down(handler(false));
    controls.size.on_key_down(handler(false));
    controls.preview.on_key_down(handler(false));
    controls.alone.on_key_down(handler(false));
    // A button that has the focus takes the keys first: without this, Ctrl+F, Ctrl+L, Ctrl+R
    // and F5 do nothing from it.
    for button in [choose, refresh, open, controls.load, cancel] {
        button.on_key_down(handler(false));
    }

    with!(controls, state; timer.on_tick(move |_| {
        if controls.previewer.gone() {
            let mut state = state.borrow_mut();
            if !state.cancelled {
                state.cancelled = true;
                state.chosen = None;
                controls.dialog.end_modal(ID_CANCEL);
            }
            return;
        }
        // The engine may have refused what the selection asked for: the details say why.
        let in_force = controls.previewer.in_force();
        if state.borrow().heard.is_some() && state.borrow().heard != in_force {
            let mut state = state.borrow_mut();
            state.heard = in_force;
            controls.write_details(&state);
        }
        let arrived = state
            .borrow()
            .reading
            .as_ref()
            .and_then(|(_, receiver)| receiver.try_recv().ok());
        let Some(arrived) = arrived else { return };
        let mut state = state.borrow_mut();
        state.reading = None;
        match arrived {
            None => {}
            Some(Ok(scan)) => {
                let listed = state
                    .block_file
                    .take()
                    .and_then(|file| listed_as(&scan, &file));
                state.folder = scan.folder.display().to_string();
                state.catalog = scan.entries;
                controls.refresh_on(&mut state, listed);
            }
            Some(Err(error)) => {
                controls.refresh(&mut state);
                controls.count.set_label(&t("Reading failed; see the details."));
                controls.details.set_value(&error);
            }
        }
    }));

    dialog.centre();
    if initial.trim().is_empty() {
        controls.folder.set_focus();
    } else {
        controls.query.set_focus();
        controls.read_folder(&mut state.borrow_mut());
    }
    timer.start(POLL_MS, false);
    let c = controls.clone();
    let _help = crate::help_keys::register(dialog, move || {
        crate::help_keys::of_focused(
            &[
                (&c.folder, helps.folder),
                (&choose, helps.choose),
                (&refresh, refresh_help),
                (&c.query, helps.query),
                (&c.list, helps.list),
                (&c.details, helps.details),
                (&c.size, sizes_help),
                (&c.preview, Choices::preview_help),
                (&c.alone, helps.alone),
                (&open, helps.open),
                (&c.load, helps.load),
            ],
            helps.window,
        )
    });
    dialog.show_modal();
    timer.stop();
    if let Some((cancelled, _)) = state.borrow_mut().reading.take() {
        cancelled.store(true, Ordering::Relaxed);
    }
    dialog.destroy();
    let mut state = state.borrow_mut();
    Chosen {
        file: state.chosen.take(),
        folder_read: state.read.take(),
        choices: Choices {
            preview: controls.preview.get_value(),
            alone: controls.alone.get_value(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::mnemonics::assert_unique_in_every_language;

    #[test]
    fn the_browser_letters_are_unique_in_every_language() {
        for kind in [FileKind::Model, FileKind::ImpulseResponse] {
            assert_unique_in_every_language(|| {
                Labels::new(kind.description())
                    .all()
                    .map(String::from)
                    .to_vec()
            });
        }
    }
}
