//! The dialog's side of downloading a tone. Enter on a tone opens it: the lists give way to its
//! models, a check box each, above its sheet, which stays, with the button that downloads what is
//! checked and says exactly what that is, and the progress once a download runs. A tone of models goes into the
//! models folder, a tone of impulse responses into the impulse responses folder. Escape goes back
//! to the tones, on the same tone; during a download it cancels the download instead.
//!
//! The models are asked for, and the files downloaded, off the interface thread; the dialog's
//! timer brings the results back (`Downloader::poll`). A download writes its end to the log
//! itself, so that one cut short by closing the dialog is logged too.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};

use namplivi_core::folders::UserFolders;
use namplivi_core::log::LogKind;
use namplivi_core::text::{fill, t};
use namplivi_core::tone3000::download::{
    Files, Model, Summary, ToneFolder, button_text, downloaded_text, on_disk, progress_text,
};
use namplivi_core::tone3000::tones::{Architecture, Tone};
use namplivi_core::tone3000::{Error, Service};
use wxdragon::prelude::*;

use super::check_list::CheckList;
use super::{Browse, Controls, Labels, Outcome, favorite_button_text, session_ended};
use crate::app_log;

/// The row of a tone in the list of tones: its row, and how much of it is on the disk.
pub(super) fn row(
    tone: &Tone,
    architecture: Architecture,
    on_disk: &HashMap<u64, usize>,
) -> String {
    let row = tone.row(architecture);
    match downloaded_text(
        on_disk.get(&tone.id).copied().unwrap_or(0),
        tone.count(architecture),
        Files::of(tone),
    ) {
        // TRANSLATORS: A row of the list of tones for a tone on the disk: {0} is its row, {1}
        // how much of it was downloaded.
        Some(downloaded) => fill(&t("{0}, {1}"), &[&row, &downloaded]),
        None => row,
    }
}

/// The controls of an opened tone: its models before the sheet, its buttons after it.
pub(super) struct ModelsView {
    /// Adds the opened tone to the favorites, or removes it: its label says which.
    pub(super) favorite: Button,
    caption: StaticText,
    models: CheckList,
    download: Button,
    progress: StaticText,
}

impl ModelsView {
    /// Made hidden, the models before what `sheet` makes and the buttons after it: windows read,
    /// and Tab goes, in the order they are made.
    pub(super) fn new<T>(
        panel: &Panel,
        labels: &Labels,
        sheet: impl FnOnce() -> T,
    ) -> (ModelsView, T) {
        let caption = StaticText::builder(panel)
            .with_label(&labels.models)
            .build();
        let models = CheckList::new(panel);
        let made = sheet();
        let favorite = Button::builder(panel)
            .with_label(&favorite_button_text(false))
            .build();
        let download = Button::builder(panel)
            .with_label(&t("No model chosen"))
            .build();
        let progress = StaticText::builder(panel).with_label("").build();
        let view = ModelsView {
            favorite,
            caption,
            models,
            download,
            progress,
        };
        view.show(false);
        (view, made)
    }

    /// The list of models, the favorite's button and the download's, each with its own help.
    pub(super) fn helped(&self) -> (ListCtrl, Button, Button) {
        (self.models.control(), self.favorite, self.download)
    }

    /// The models, above the sheet.
    pub(super) fn add_models_to(&self, sizer: &BoxSizer) {
        let grow = SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right | SizerFlag::Bottom;
        sizer.add(&self.caption, 0, SizerFlag::Left | SizerFlag::Right, 8);
        sizer.add(&self.models.control(), 1, grow, 8);
    }

    /// The buttons and the progress, below the sheet.
    pub(super) fn add_buttons_to(&self, sizer: &BoxSizer) {
        sizer.add(&self.favorite, 0, SizerFlag::All, 8);
        let buttons = BoxSizer::builder(Orientation::Horizontal).build();
        buttons.add(&self.download, 0, SizerFlag::All, 4);
        sizer.add_sizer(&buttons, 0, SizerFlag::All, 4);
        sizer.add(&self.progress, 0, SizerFlag::All | SizerFlag::Expand, 8);
    }

    fn show(&self, shown: bool) {
        self.favorite.show(shown);
        self.caption.show(shown);
        self.models.control().show(shown);
        self.download.show(shown);
        if !shown {
            self.progress.show(false);
        }
    }

    fn checked(&self) -> Vec<bool> {
        self.models.checked()
    }
}

/// The tone opened: its models, and which of them are on the disk.
struct Opened {
    tone: Tone,
    models: Vec<Model>,
    present: Vec<bool>,
}

/// What a worker sends back.
enum Message {
    Models(Box<Listed>),
    Progress(Files, usize, usize),
    Done(Box<Result<Summary, Error>>),
}

/// The models of a tone, as asked for under the number `number`.
struct Listed {
    number: u64,
    tone: Tone,
    result: Result<Vec<Model>, Error>,
}

/// The end of a download, sent to the dialog and written to the log when the worker ends, even
/// by a panic: the dialog then never waits for a download that is gone.
struct Finish {
    sender: Sender<Message>,
    result: Option<Result<Summary, Error>>,
}

impl Drop for Finish {
    fn drop(&mut self) {
        let result = self
            .result
            .take()
            .unwrap_or_else(|| Err(Error::Internal("the download thread stopped".into())));
        log(&result);
        let _ = self.sender.send(Message::Done(Box::new(result)));
    }
}

/// What a download came to, in the log: each failure with its reason, then its end.
fn log(result: &Result<Summary, Error>) {
    match result {
        Ok(summary) => {
            for (model, error) in &summary.failed {
                app_log::write(
                    LogKind::Error,
                    &format!("TONE3000: model {} not downloaded: {error}", model.id),
                );
            }
            app_log::write(
                LogKind::Event,
                &format!(
                    "TONE3000: {} models downloaded into {}, {} failed{}",
                    summary.done,
                    summary.folder,
                    summary.failed.len(),
                    if summary.cancelled { ", cancelled" } else { "" }
                ),
            );
        }
        Err(error) => app_log::write(LogKind::Error, &format!("TONE3000: {error}")),
    }
}

/// How many files of each tone are on the disk, in the models folder and the impulse responses
/// folder, by tone identifier.
fn on_disk_in(folders: &UserFolders) -> HashMap<u64, usize> {
    let mut found = on_disk(&folders.impulse_responses);
    // The same folder twice would count each tone twice.
    if folders.models != folders.impulse_responses {
        found.extend(on_disk(&folders.models));
    }
    found
}

pub(super) struct Downloader {
    dialog: Dialog,
    controls: Rc<Controls>,
    view: ModelsView,
    browse: Rc<RefCell<Browse>>,
    on: Rc<dyn Fn(&Outcome)>,
    base: String,
    folders: UserFolders,
    opened: RefCell<Option<Opened>>,
    /// The number of the tone asked for last: the models of another one are dropped.
    opening: Cell<u64>,
    /// The download under way, by the flag that cancels it.
    cancel: RefCell<Option<Arc<AtomicBool>>>,
    sender: Sender<Message>,
    receiver: Receiver<Message>,
    /// Whether Enter was down as the tones took the focus: its release is not the user's.
    enter_elsewhere: Cell<bool>,
}

impl Downloader {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn new(
        dialog: &Dialog,
        controls: Rc<Controls>,
        view: ModelsView,
        browse: Rc<RefCell<Browse>>,
        on: Rc<dyn Fn(&Outcome)>,
        base: &str,
        folders: UserFolders,
    ) -> Rc<Downloader> {
        let (sender, receiver) = channel();
        browse.borrow_mut().on_disk = on_disk_in(&folders);
        let me = Rc::new(Downloader {
            dialog: *dialog,
            controls,
            view,
            browse,
            on,
            base: base.to_string(),
            folders,
            opened: RefCell::new(None),
            opening: Cell::new(0),
            cancel: RefCell::new(None),
            sender,
            receiver,
            enter_elsewhere: Cell::new(false),
        });
        me.bind();
        me
    }

    fn bind(self: &Rc<Self>) {
        let tones = self.controls.tones;
        // The panel's keyboard navigation takes Enter's key-down: the list answers its release,
        // unless the press happened before the focus arrived.
        tones.on_set_focus({
            let me = self.clone();
            move |event| {
                me.enter_elsewhere.set(get_key_state(WXK_RETURN));
                event.skip(true);
            }
        });
        tones.on_key_up({
            let me = self.clone();
            move |event| {
                if let WindowEventData::Keyboard(key) = &event
                    && key.get_key_code() == Some(WXK_RETURN)
                    && !me.enter_elsewhere.replace(false)
                {
                    me.open_selected();
                    return;
                }
                event.skip(true);
            }
        });
        // macOS: the list has Enter's key-down, and its release may never come; a double click, or
        // VoiceOver's press, opens the tone too.
        #[cfg(not(windows))]
        {
            tones.on_key_down({
                let me = self.clone();
                move |event| {
                    if let WindowEventData::Keyboard(key) = &event
                        && matches!(key.get_key_code(), Some(WXK_RETURN | WXK_NUMPAD_ENTER))
                    {
                        // Its release, if it comes, is not a second Enter.
                        me.enter_elsewhere.set(true);
                        me.open_selected();
                        return;
                    }
                    event.skip(true);
                }
            });
            tones.on_item_double_clicked({
                let me = self.clone();
                move |_| me.open_selected()
            });
        }
        // The button follows the boxes.
        self.view.models.bind(
            {
                let me = self.clone();
                move |_| me.show_button()
            },
            {
                let me = self.clone();
                move |code| {
                    let escape = code == WXK_ESCAPE && me.opened.borrow().is_some();
                    if escape {
                        me.escape();
                    }
                    escape
                }
            },
        );
        self.view.download.on_click({
            let me = self.clone();
            move |_| me.start()
        });
        // Escape on each control the focus can reach with a tone open, not by a char hook: wxWidgets
        // makes that hook from the physical keyboard only. The dialog's own Escape is off while a
        // tone is open, and a control without this handler would ignore Escape.
        let escape = |me: Rc<Downloader>| {
            move |event: WindowEventData| {
                if let WindowEventData::Keyboard(key) = &event
                    && key.get_key_code() == Some(WXK_ESCAPE)
                    && me.opened.borrow().is_some()
                {
                    event.skip(false);
                    me.escape();
                    return;
                }
                event.skip(true);
            }
        };
        self.view.favorite.on_key_down(escape(self.clone()));
        self.view.download.on_key_down(escape(self.clone()));
        self.controls.sheet.on_key_down(escape(self.clone()));
        self.controls.powered.on_key_down(escape(self.clone()));
        self.controls.close.on_key_down(escape(self.clone()));
    }

    /// Opens the selected tone: its models are asked for, and shown once they arrive.
    fn open_selected(&self) {
        let (tone, architecture, session) = {
            let state = self.browse.borrow();
            let (Some(listing), Some(session)) = (&state.listing, &state.session) else {
                return;
            };
            let Some(tone) = self
                .controls
                .tones
                .get_selection()
                .and_then(|i| listing.tones.get(i as usize))
            else {
                return;
            };
            (
                tone.clone(),
                listing.query.choices.architecture,
                session.clone(),
            )
        };
        self.opening.set(self.opening.get() + 1);
        let (number, base, sender) = (self.opening.get(), self.base.clone(), self.sender.clone());
        std::thread::spawn(move || {
            let result = Service::new(&base).models(&session, &tone, architecture);
            let _ = sender.send(Message::Models(Box::new(Listed {
                number,
                tone,
                result,
            })));
        });
    }

    /// Which of `models` of `tone` are in its folder.
    fn present(&self, tone: &Tone, models: &[Model]) -> Vec<bool> {
        let on_disk = ToneFolder::find(self.root(Files::of(tone)), tone.id)
            .map(|folder| folder.present())
            .unwrap_or_default();
        models.iter().map(|m| on_disk.contains(&m.id)).collect()
    }

    /// The models' rows and boxes: what is missing is checked, what is there is not.
    fn fill(&self, opened: &Opened) {
        let rows: Vec<(String, bool)> = opened
            .models
            .iter()
            .zip(&opened.present)
            .map(|(model, present)| (model.row(*present), !present))
            .collect();
        self.view.models.set_rows(&rows);
    }

    fn show_button(&self) {
        if let Some(opened) = self.opened.borrow().as_ref() {
            self.view.download.set_label(&button_text(
                opened.tone.title.as_deref(),
                Files::of(&opened.tone),
                &self.view.checked(),
                &opened.present,
            ));
        }
    }

    fn show_opened(&self, tone: Tone, models: Vec<Model>) {
        let present = self.present(&tone, &models);
        let opened = Opened {
            tone,
            models,
            present,
        };
        self.view.models.control().delete_all_items();
        self.fill(&opened);
        *self.opened.borrow_mut() = Some(opened);
        self.show_button();
        self.show_favorite();
        self.controls.show_browsing(false);
        self.controls.sheet_caption.show(true);
        self.controls.sheet.show(true);
        self.view.show(true);
        self.view.progress.set_label("");
        self.controls.panel.layout();
        self.dialog.set_escape_id(wxdragon::id::ID_NONE);
        self.view.models.control().set_focus();
    }

    pub(super) fn favorite_button(&self) -> Button {
        self.view.favorite
    }

    /// The tone opened: its identifier, and whether it is in the favorites.
    pub(super) fn opened_favorite(&self) -> Option<(u64, bool)> {
        let list = {
            let state = self.browse.borrow();
            state
                .listing
                .as_ref()
                .map_or(state.choices.list, |listing| listing.query.choices.list)
        };
        let opened = self.opened.borrow();
        let tone = &opened.as_ref()?.tone;
        Some((tone.id, tone.is_favorite_in(list)))
    }

    /// The tone `id` added to the favorites or removed from them: the button follows if it is
    /// the tone opened.
    pub(super) fn set_favorite(&self, id: u64, favorite: bool) {
        if let Some(opened) = self.opened.borrow_mut().as_mut()
            && opened.tone.id == id
        {
            opened.tone.favorite = Some(favorite);
        }
        self.show_favorite();
    }

    fn show_favorite(&self) {
        if let Some((_, favorite)) = self.opened_favorite() {
            let label = favorite_button_text(favorite);
            if self.view.favorite.get_label() != label {
                self.view.favorite.set_label(&label);
            }
        }
    }

    /// Back to the tones, on the tone that was opened.
    fn back(&self) {
        *self.opened.borrow_mut() = None;
        self.view.show(false);
        self.controls.show_browsing(true);
        self.controls.panel.layout();
        self.dialog.set_escape_id(ID_CANCEL);
        self.controls.tones.set_focus();
    }

    fn escape(&self) {
        match self.cancel.borrow().as_ref() {
            Some(cancel) => cancel.store(true, Ordering::SeqCst),
            None => self.back(),
        }
    }

    /// The folder tones of `files` are downloaded into.
    fn root(&self, files: Files) -> &std::path::Path {
        match files {
            Files::Models => &self.folders.models,
            Files::ImpulseResponses => &self.folders.impulse_responses,
        }
    }

    /// What is on the disk, read again: the rows of the tones and of the opened tone.
    fn refresh_disk(&self) {
        let found = on_disk_in(&self.folders);
        {
            let mut state = self.browse.borrow_mut();
            state.on_disk = found;
            if let Some(listing) = &state.listing {
                let architecture = listing.query.choices.architecture;
                for (i, tone) in listing.tones.iter().enumerate() {
                    let text = row(tone, architecture, &state.on_disk);
                    if self.controls.tones.get_string(i as u32).as_deref() != Some(&text) {
                        self.controls.tones.set_string(i as u32, &text);
                    }
                }
            }
        }
        let mut opened = self.opened.borrow_mut();
        if let Some(opened) = opened.as_mut() {
            opened.present = self.present(&opened.tone, &opened.models);
            self.fill(opened);
        }
        drop(opened);
        self.show_button();
    }

    /// Downloads what is checked into the folder of the tone's files.
    fn start(&self) {
        if self.cancel.borrow().is_some() {
            return;
        }
        let (tone, chosen) = {
            let opened = self.opened.borrow();
            let Some(opened) = opened.as_ref() else {
                return;
            };
            let checked = self.view.checked();
            let chosen: Vec<Model> = opened
                .models
                .iter()
                .zip(checked)
                .filter(|(_, c)| *c)
                .map(|(m, _)| m.clone())
                .collect();
            (opened.tone.clone(), chosen)
        };
        if chosen.is_empty() {
            return;
        }
        let root = self.root(Files::of(&tone)).to_path_buf();
        let Some(session) = self.browse.borrow().session.clone() else {
            return;
        };
        let cancel = Arc::new(AtomicBool::new(false));
        *self.cancel.borrow_mut() = Some(cancel.clone());
        self.view.progress.set_label("");
        self.view.progress.show(true);
        self.controls.panel.layout();
        let (base, sender) = (self.base.clone(), self.sender.clone());
        let files = Files::of(&tone);
        std::thread::spawn(move || {
            let mut finish = Finish {
                sender: sender.clone(),
                result: None,
            };
            finish.result = Some(Service::new(&base).download(
                &session,
                &root,
                &tone,
                &chosen,
                &cancel,
                |n, total| {
                    let _ = sender.send(Message::Progress(files, n, total));
                },
            ));
        });
    }

    /// The service refused the session: back to the tones, signed out.
    pub(super) fn end(&self) {
        if self.opened.borrow().is_some() {
            self.back();
        }
        session_ended(&self.controls, &self.browse, &*self.on);
    }

    /// The workers' results, read by the dialog's timer.
    pub(super) fn poll(&self) {
        while let Ok(message) = self.receiver.try_recv() {
            match message {
                Message::Models(listed) => {
                    let Listed {
                        number,
                        tone,
                        result,
                    } = *listed;
                    if number != self.opening.get() || self.opened.borrow().is_some() {
                        continue;
                    }
                    match result {
                        Ok(models) => self.show_opened(tone, models),
                        Err(Error::SessionEnded) => self.end(),
                        Err(error) => (self.on)(&Outcome::Failed(error)),
                    }
                }
                Message::Progress(files, n, total) => {
                    self.view
                        .progress
                        .set_label(&progress_text(files, n, total));
                }
                Message::Done(result) => {
                    *self.cancel.borrow_mut() = None;
                    let ended = match &*result {
                        Ok(summary) => {
                            self.view.progress.set_label(&summary.text());
                            self.refresh_disk();
                            summary.ended
                        }
                        Err(error) => {
                            self.view.progress.set_label(&error.text());
                            false
                        }
                    };
                    (self.on)(&Outcome::Downloaded(*result));
                    if ended {
                        self.end();
                    }
                }
            }
        }
    }

    /// The dialog closes: a download under way stops, its file under way deleted; its worker
    /// still logs its end and keeps a session it refreshed.
    pub(super) fn abandon(&self) {
        if let Some(cancel) = self.cancel.borrow().as_ref() {
            cancel.store(true, Ordering::SeqCst);
        }
    }
}
