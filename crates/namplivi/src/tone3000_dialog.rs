//! "Browse TONE3000": the window where the user signs in to the TONE3000 account, through the
//! default browser, or with a code typed on the activation page when the browser cannot come back,
//! then browses the lists of tones. In reading order: what the dialog says of the session, the two
//! ways to sign in, the code once there is one, with the buttons that copy it and open the page
//! where it is typed; once signed in, the list, the type, the gears, the architecture, the filter
//! (the text to search for, for the search), the search's order, the tones and the sheet of the
//! selected tone; the mention TONE3000's terms ask for, and Close.
//! Escape closes it and abandons a sign-in under way; with a tone open, it goes back to the tones
//! or cancels the download under way (`download`).
//!
//! The network is reached off the interface thread (`namplivi_core::tone3000`); a timer brings
//! each result back here. A result of an abandoned sign-in, or of a list replaced since, is
//! dropped.
//!
//! The search's results last while the application runs (`SearchMemory`): the dialog opened again
//! on the search, or the search chosen again from another list, shows them and the text searched
//! last without asking TONE3000; with none, it shows that text and waits for Enter; with results of
//! another type, gears, architecture or order than those in force, it searches that text again at
//! once.
//!
//! The gears are checked with Space, which asks for nothing: Enter on them asks for the list again,
//! and otherwise they apply to the next list asked for, whatever asks for it.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};

use namplivi_core::availability::Hindrance;
use namplivi_core::folders::UserFolders;
use namplivi_core::log::LogKind;
use namplivi_core::text::{fill, t};
use namplivi_core::tone3000::download::Summary;
use namplivi_core::tone3000::tones::{
    Arrival, Choices, Field, Gear, List, Listing, Page, Query, SearchMemory, count_text,
};
use namplivi_core::tone3000::{
    ACTIVATE, DeviceCode, Error, Keeper, Kept, Pages, RANDOM_BYTES, SITE, Service, Session, Tokens,
};
use wxdragon::prelude::*;
use wxdragon::timer::Timer;

use crate::app_log;
use crate::platform;
use crate::window::answer_emergency_mute;
use check_list::CheckList;

const POLL_MS: i32 = 50;

pub fn title() -> String {
    t("Browse TONE3000")
}

/// The labels with a mnemonic.
pub struct Labels {
    pub sign_in: String,
    pub with_code: String,
    pub code: String,
    pub copy_code: String,
    pub open_page: String,
    pub list: String,
    pub kind: String,
    pub gears: String,
    pub architecture: String,
    pub filter: String,
    pub tones: String,
    pub sheet: String,
    pub search: String,
    pub sort: String,
    pub models: String,
}

impl Labels {
    pub fn new() -> Labels {
        Labels {
            sign_in: t("&Sign in to TONE3000"),
            with_code: t("Sign in with a &code"),
            code: fill(&t("Code to &type at {0}"), &[ACTIVATE]),
            copy_code: t("Co&py the code"),
            // TRANSLATORS: The button that copies the code, then opens the page where it is typed.
            open_page: t("Open the sign-&in page"),
            list: t("&List"),
            kind: t("T&ype"),
            // TRANSLATORS: The list of the categories of gear TONE3000's tones are filtered by, a
            // check box each.
            gears: t("&Gear"),
            architecture: t("A&rchitecture"),
            filter: t("&Filter"),
            tones: t("To&nes"),
            sheet: t("Tone &details"),
            // TRANSLATORS: The field where the text to search TONE3000 for is typed.
            search: t("S&earch"),
            sort: t("S&ort by"),
            // TRANSLATORS: The list of the models of the tone opened, a check box each.
            models: t("&Models"),
        }
    }
}

/// What F1 says in the window, on a control without a help of its own.
fn help() -> String {
    fill(
        &t(
            "Sign in to your TONE3000 account, then browse its tones: the list, the type, the gear, the architecture, the filter and the order choose what is shown. Enter on a tone opens it, to download its models; {0} adds it to the favorites or removes it. Escape goes back, then closes the window.",
        ),
        &[&favorite_key()],
    )
}

/// The chord that puts a tone into the favorites or takes it out, as this system writes it.
fn favorite_key() -> String {
    namplivi_core::dialog_keys::DialogKey::Favorite.written(platform::current())
}

fn sign_in_help() -> String {
    t(
        "Opens TONE3000's sign-in page in the browser; once signed in there, the browser comes back to Namplivi.",
    )
}

fn with_code_help() -> String {
    t(
        "Gives a code to type on TONE3000's activation page, for when the browser cannot come back to Namplivi.",
    )
}

fn code_help() -> String {
    t("The code to type on TONE3000's activation page to sign in.")
}

fn copy_code_help() -> String {
    t("Copies the code to the clipboard.")
}

fn open_page_help() -> String {
    t("Copies the code, then opens the activation page in the browser, to paste it there.")
}

fn list_help() -> String {
    t(
        "Which tones are shown: a search, the favorites, the trending tones, the new ones, or those downloaded with this account.",
    )
}

fn kind_help() -> String {
    t("Shows the tones of NAM models, of impulse responses, or both.")
}

fn gears_help() -> String {
    t(
        "Shows only the tones of the checked categories of gear; none checked shows them all. Space checks a category, Enter asks for the list again.",
    )
}

fn architecture_help() -> String {
    t("Shows only the NAM models of this architecture.")
}

fn filter_help() -> String {
    t(
        "The text the list is filtered by; for a search, the words to look for, then Enter. Unavailable for a list that is not filtered.",
    )
}

fn sort_help() -> String {
    t("The order of a search's results.")
}

fn tones_help() -> String {
    fill(
        &t(
            "The tones of the list: Enter opens one, to download its models; {0} adds it to the favorites or removes it.",
        ),
        &[&favorite_key()],
    )
}

fn models_help() -> String {
    t(
        "The models of the opened tone: Space checks the ones to download. Escape goes back to the tones.",
    )
}

fn sheet_help() -> String {
    t("What TONE3000 says of the selected tone.")
}

fn favorite_help() -> String {
    t("Adds the opened tone to the favorites, or removes it from them.")
}

fn download_help() -> String {
    t(
        "Downloads the checked models into the models folder, or the impulse responses into theirs. Escape cancels a download under way.",
    )
}

fn powered_help() -> String {
    t("Opens TONE3000's site in the browser.")
}

/// What the dialog says without a session, as the refused sign-out does.
fn not_signed_in_text() -> String {
    Hindrance::SignedOut.refusal().unwrap_or_default()
}

/// What the announcement and the dialog say once the account is signed in.
pub fn signed_in_text(account: &str) -> String {
    fill(&t("Signed in to TONE3000 as {0}."), &[account])
}

/// What the dialog says once the code is in the clipboard.
pub fn code_copied_text() -> String {
    t("Code copied.")
}

/// What the dialog says when the clipboard refused the code.
pub fn code_not_copied_text() -> String {
    t("The code could not be copied.")
}

/// The label of the opened tone's button, by whether the tone is in the favorites.
pub fn favorite_button_text(favorite: bool) -> String {
    if favorite {
        t("Remove from favorites")
    } else {
        t("Add to favorites")
    }
}

/// What the dialog says once a tone was added to the favorites, or removed from them.
pub fn favorite_text(favorite: bool) -> String {
    if favorite {
        t("Added to favorites.")
    } else {
        t("Removed from favorites.")
    }
}

/// What the dialog gives the window, as it happens.
pub enum Outcome {
    /// A sign-in succeeded: the session to keep, and the account to name.
    SignedIn(Kept),
    /// The kept session was checked at opening: the same account, maybe renamed.
    Checked(Kept),
    /// The service refused the kept session: it is cleared.
    Ended(Error),
    /// A sign-in, a check or a list failed otherwise.
    Failed(Error),
    /// The user asked for a list after the session ended: nothing was asked of the service.
    NoSession,
    /// The user chose another list, type, gear, architecture or order: to remember.
    Chose(Choices),
    /// A search was asked for with another text: the text to remember (`SearchMemory`).
    Searched,
    /// A list was loaded: what to say of it.
    Listed(String),
    /// A download ended, done, cancelled or failed in part, or could not start: already written
    /// to the log.
    Downloaded(Result<Summary, Error>),
    /// The code to type was put in the clipboard, or the clipboard refused it.
    CodeCopied(bool),
    /// A tone was added to the favorites (`true`), or removed from them.
    Favorite(bool),
}

/// What the dialog opens with.
pub struct Start {
    pub base: String,
    /// The interface's language, for the page the browser shows on its return.
    pub language: String,
    pub kept: Option<Kept>,
    /// The choices remembered from the last opening.
    pub choices: Choices,
    /// What the window keeps of the search from one opening to the next.
    pub search: Rc<RefCell<SearchMemory>>,
    /// Where tones are downloaded: tones of models into the models folder, tones of impulse
    /// responses into the impulse responses folder.
    pub folders: UserFolders,
    /// What keeps a session the service refreshed, from any thread, even once the dialog is
    /// closed.
    pub keeper: Keeper,
}

/// What a worker sends back.
enum Message {
    Code(DeviceCode),
    SignedIn(Kept),
    Checked(Kept),
    Failed(Error),
}

/// A message with the number of the flow it belongs to.
type Numbered = (u64, Message);

/// A page of a list, with the number of the list it belongs to.
struct Loaded {
    load: u64,
    /// Whether it is the first page, which replaces the list shown.
    first: bool,
    query: Query,
    result: Result<Page, Error>,
}

struct Controls {
    panel: Panel,
    status: StaticText,
    sign_in: Button,
    with_code: Button,
    code_caption: StaticText,
    code: TextCtrl,
    copy_code: Button,
    open_page: Button,
    list_caption: StaticText,
    list: Choice,
    kind_caption: StaticText,
    kind: Choice,
    gears_caption: StaticText,
    gears: CheckList,
    architecture_caption: StaticText,
    architecture: Choice,
    filter_caption: StaticText,
    filter: TextCtrl,
    sort_caption: StaticText,
    sort: Choice,
    tones_caption: StaticText,
    tones: ListBox,
    sheet_caption: StaticText,
    sheet: TextCtrl,
    powered: HyperlinkCtrl,
    close: Button,
}

impl Controls {
    /// Signed in: the sign-in controls go, the lists come, the dialog names the account.
    fn show_signed_in(&self, account: &str) {
        self.status.set_label(&signed_in_text(account));
        let focus_was_leaving =
            self.sign_in.has_focus() || self.with_code.has_focus() || self.code_has_focus();
        self.sign_in.show(false);
        self.with_code.show(false);
        self.hide_code();
        self.show_browsing(true);
        self.panel.layout();
        if focus_was_leaving {
            self.tones.set_focus();
        }
    }

    /// Signed out: the sign-in controls come back. A list already shown stays, as it was.
    fn show_signed_out(&self, status: &str, keep_list: bool) {
        self.status.set_label(status);
        let focus_was_leaving = self.code_has_focus() || (!keep_list && self.browsing_has_focus());
        self.sign_in.show(true);
        self.with_code.show(true);
        self.hide_code();
        self.show_browsing(keep_list);
        self.panel.layout();
        if focus_was_leaving {
            self.with_code.set_focus();
        }
    }

    fn list_of(&self, field: Field) -> Choice {
        match field {
            Field::List => self.list,
            Field::Kind => self.kind,
            Field::Architecture => self.architecture,
            Field::Sort => self.sort,
        }
    }

    fn browsing_has_focus(&self) -> bool {
        self.list.has_focus()
            || self.kind.has_focus()
            || self.gears.control().has_focus()
            || self.architecture.has_focus()
            || self.filter.has_focus()
            || self.sort.has_focus()
            || self.tones.has_focus()
            || self.sheet.has_focus()
    }

    fn show_browsing(&self, shown: bool) {
        self.list_caption.show(shown);
        self.list.show(shown);
        self.kind_caption.show(shown);
        self.kind.show(shown);
        self.gears_caption.show(shown);
        self.gears.control().show(shown);
        self.architecture_caption.show(shown);
        self.architecture.show(shown);
        self.filter_caption.show(shown);
        self.filter.show(shown);
        self.sort_caption.show(shown);
        self.sort.show(shown);
        self.tones_caption.show(shown);
        self.tones.show(shown);
        self.sheet_caption.show(shown);
        self.sheet.show(shown);
    }

    /// The filter is offered only for a list the service filters by text, and is the search's
    /// text for the search; the order is offered for the search alone.
    fn offer_filter(&self, list: List) {
        self.filter.enable(list.filters_text());
        let labels = Labels::new();
        let caption = if list == List::Search {
            &labels.search
        } else {
            &labels.filter
        };
        if self.filter_caption.get_label() != *caption {
            self.filter_caption.set_label(caption);
            self.panel.layout();
        }
        self.sort.enable(list.sorts());
    }

    /// No list: the search before its text is typed.
    fn show_nothing(&self) {
        self.tones.clear();
        self.sheet.set_value("");
    }

    /// The selected tone's sheet, or nothing without one.
    fn show_sheet(&self, listing: Option<&Listing>) {
        let text = listing
            .and_then(|listing| {
                let tone = listing.tones.get(self.tones.get_selection()? as usize)?;
                Some(tone.sheet(listing.query.choices.architecture))
            })
            .unwrap_or_default();
        self.sheet.set_value(&text.replace('\n', "\r\n"));
    }

    fn code_has_focus(&self) -> bool {
        self.code.has_focus() || self.copy_code.has_focus() || self.open_page.has_focus()
    }

    fn hide_code(&self) {
        self.show_code_controls(false);
        self.code.set_value("");
    }

    fn show_code_controls(&self, shown: bool) {
        self.code_caption.show(shown);
        self.code.show(shown);
        self.copy_code.show(shown);
        self.open_page.show(shown);
    }

    /// Puts the code shown in the clipboard: whether the clipboard took it.
    fn copy_code(&self) -> bool {
        let copied = Clipboard::get().set_text(&self.code.get_value());
        if !copied {
            app_log::write(LogKind::Error, "TONE3000: the clipboard refused the code");
        }
        copied
    }

    /// The code to type, in its read-only field, which takes the focus: the user hears it at once.
    fn show_code(&self, code: &DeviceCode) {
        self.status.set_label(&fill(
            &t("Type the code at {0}. Namplivi waits for it, and stops when it expires."),
            &[ACTIVATE],
        ));
        self.code.set_value(&code.user_code);
        self.show_code_controls(true);
        self.panel.layout();
        self.code.set_focus();
    }
}

/// The sign-in under way: its number, and the flag that abandons it.
struct Flow {
    number: Cell<u64>,
    cancel: RefCell<Arc<AtomicBool>>,
}

impl Flow {
    /// Abandons the flow under way and starts another: its number and its cancel flag.
    fn next(&self) -> (u64, Arc<AtomicBool>) {
        self.cancel.borrow().store(true, Ordering::SeqCst);
        let cancel = Arc::new(AtomicBool::new(false));
        *self.cancel.borrow_mut() = cancel.clone();
        self.number.set(self.number.get() + 1);
        (self.number.get(), cancel)
    }
}

/// The lists' side of the dialog: the session the requests use, the list shown, and the load
/// under way.
struct Browse {
    /// The session of the account signed in, which every request shares.
    session: Option<Arc<Session>>,
    /// The choices in force, which the drop-down lists show.
    choices: Choices,
    /// The list shown, once one was received.
    listing: Option<Listing>,
    /// The number of the list asked for last: a page of another one is dropped.
    load: u64,
    /// Whether a page is on its way: a list asks for one page at a time.
    loading: bool,
    /// How many files of each tone are in the models folder and the impulse responses folder,
    /// by tone identifier.
    on_disk: HashMap<u64, usize>,
}

/// Shows the dialog over `parent`; `on` hears each outcome as it happens.
pub fn show(parent: &dyn WxWidget, start: Start, on: impl Fn(&Outcome) + 'static) {
    let dialog = Dialog::builder(parent, &title())
        .with_size(640, 640)
        .build();
    answer_emergency_mute(&dialog);
    let panel = Panel::builder(&dialog).build();
    panel.set_label("");
    let labels = Labels::new();
    let grow = SizerFlag::Expand | SizerFlag::Left | SizerFlag::Right | SizerFlag::Bottom;

    let status = StaticText::builder(&panel).with_label("").build();
    let sign_in = Button::builder(&panel).with_label(&labels.sign_in).build();
    let with_code = Button::builder(&panel)
        .with_label(&labels.with_code)
        .build();
    let code_caption = StaticText::builder(&panel).with_label(&labels.code).build();
    let code = TextCtrl::builder(&panel)
        .with_style(TextCtrlStyle::ReadOnly)
        .build();
    // wxWidgets leaves a single-line read-only field out of Tab's round.
    code.enable_focus_from_keyboard();
    let copy_code = Button::builder(&panel)
        .with_label(&labels.copy_code)
        .build();
    let open_page = Button::builder(&panel)
        .with_label(&labels.open_page)
        .build();
    let caption = |text: &str| StaticText::builder(&panel).with_label(text).build();
    let filled = |labels: Vec<String>, selected: usize| {
        let choice = Choice::builder(&panel).build();
        for label in &labels {
            choice.append(label);
        }
        choice.set_selection(selected as u32);
        choice
    };
    let choices = start.choices;
    let list_caption = caption(&labels.list);
    let list = filled(Choices::labels(Field::List), choices.list.index());
    let kind_caption = caption(&labels.kind);
    let kind = filled(Choices::labels(Field::Kind), choices.kind.index());
    let gears_caption = caption(&labels.gears);
    let gears = CheckList::new(&panel);
    gears.set_rows(
        &Gear::ALL
            .iter()
            .map(|gear| (gear.label(), choices.gears.contains(*gear)))
            .collect::<Vec<_>>(),
    );
    let architecture_caption = caption(&labels.architecture);
    let architecture = filled(
        Choices::labels(Field::Architecture),
        choices.architecture.index(),
    );
    let filter_caption = caption(&labels.filter);
    let filter = TextCtrl::builder(&panel)
        .with_style(TextCtrlStyle::ProcessEnter)
        .build();
    let sort_caption = caption(&labels.sort);
    let sort = filled(Choices::labels(Field::Sort), choices.sort.index());
    let tones_caption = caption(&labels.tones);
    let tones = ListBox::builder(&panel).build();
    let (models_view, (sheet_caption, sheet)) = download::ModelsView::new(&panel, &labels, || {
        let sheet_caption = caption(&labels.sheet);
        let sheet = TextCtrl::builder(&panel)
            .with_style(TextCtrlStyle::MultiLine | TextCtrlStyle::ReadOnly)
            .build();
        (sheet_caption, sheet)
    });
    let powered = HyperlinkCtrl::builder(&panel)
        .with_label(&t("Powered by TONE3000"))
        .with_url(SITE)
        .build();
    let close = Button::builder(&panel)
        .with_id(ID_CANCEL)
        .with_label(&t("Close"))
        .build();
    dialog.set_escape_id(ID_CANCEL);
    // Closes the dialog itself: with a tone open, the dialog's Escape is off, and wxWidgets then
    // no longer takes this button for its cancel.
    close.on_click(move |_| dialog.end_modal(ID_CANCEL));
    // Not skipped: wxWidgets would otherwise open the page itself, past `--fake-browser`.
    powered.bind_internal(EventType::COMMAND_HYPERLINK, move |event| {
        event.skip(false);
        if !platform::open_in_browser(SITE) {
            app_log::write(LogKind::Error, &format!("browser refused {SITE}"));
        }
    });

    let sizer = BoxSizer::builder(Orientation::Vertical).build();
    sizer.add(&status, 0, SizerFlag::All | SizerFlag::Expand, 8);
    let buttons = BoxSizer::builder(Orientation::Horizontal).build();
    buttons.add(&sign_in, 0, SizerFlag::All, 4);
    buttons.add(&with_code, 0, SizerFlag::All, 4);
    sizer.add_sizer(&buttons, 0, SizerFlag::All, 4);
    sizer.add(&code_caption, 0, SizerFlag::All, 8);
    sizer.add(&code, 0, grow, 8);
    let code_buttons = BoxSizer::builder(Orientation::Horizontal).build();
    code_buttons.add(&copy_code, 0, SizerFlag::All, 4);
    code_buttons.add(&open_page, 0, SizerFlag::All, 4);
    sizer.add_sizer(&code_buttons, 0, SizerFlag::All, 4);
    let choices_grid = FlexGridSizer::builder(0, 2)
        .with_gap(Size::new(8, 4))
        .build();
    choices_grid.add_growable_col(1, 1);
    for (caption, choice) in [(&list_caption, &list), (&kind_caption, &kind)] {
        choices_grid.add(caption, 0, SizerFlag::AlignCenterVertical, 0);
        choices_grid.add(choice, 0, SizerFlag::Expand, 0);
    }
    choices_grid.add(&gears_caption, 0, SizerFlag::Top, 0);
    choices_grid.add(&gears.control(), 0, SizerFlag::Expand, 0);
    choices_grid.add(&architecture_caption, 0, SizerFlag::AlignCenterVertical, 0);
    choices_grid.add(&architecture, 0, SizerFlag::Expand, 0);
    choices_grid.add(&filter_caption, 0, SizerFlag::AlignCenterVertical, 0);
    choices_grid.add(&filter, 0, SizerFlag::Expand, 0);
    choices_grid.add(&sort_caption, 0, SizerFlag::AlignCenterVertical, 0);
    choices_grid.add(&sort, 0, SizerFlag::Expand, 0);
    sizer.add_sizer(&choices_grid, 0, SizerFlag::All | SizerFlag::Expand, 8);
    sizer.add(&tones_caption, 0, SizerFlag::Left | SizerFlag::Right, 8);
    sizer.add(&tones, 1, grow, 8);
    models_view.add_models_to(&sizer);
    sizer.add(&sheet_caption, 0, SizerFlag::Left | SizerFlag::Right, 8);
    sizer.add(&sheet, 1, grow, 8);
    models_view.add_buttons_to(&sizer);
    sizer.add(&powered, 0, SizerFlag::All, 8);
    sizer.add(&close, 0, SizerFlag::AlignRight | SizerFlag::All, 8);
    panel.set_sizer(sizer, true);
    let dialog_sizer = BoxSizer::builder(Orientation::Vertical).build();
    dialog_sizer.add(&panel, 1, SizerFlag::Expand, 0);
    dialog.set_sizer(dialog_sizer, true);

    let controls = Rc::new(Controls {
        panel,
        status,
        sign_in,
        with_code,
        code_caption,
        code,
        copy_code,
        open_page,
        list_caption,
        list,
        kind_caption,
        kind,
        gears_caption,
        gears,
        architecture_caption,
        architecture,
        filter_caption,
        filter,
        sort_caption,
        sort,
        tones_caption,
        tones,
        sheet_caption,
        sheet,
        powered,
        close,
    });
    controls.offer_filter(choices.list);
    let on: Rc<dyn Fn(&Outcome)> = Rc::new(on);
    let keeper = start.keeper;
    let browse = Rc::new(RefCell::new(Browse {
        session: start
            .kept
            .as_ref()
            .map(|kept| Arc::new(Session::kept_by(kept.tokens.clone(), keeper.clone()))),
        choices,
        listing: None,
        load: 0,
        loading: false,
        on_disk: HashMap::new(),
    }));
    let (models, favorite, download) = models_view.helped();
    let downloader = download::Downloader::new(
        &dialog,
        controls.clone(),
        models_view,
        browse.clone(),
        on.clone(),
        &start.base,
        start.folders.clone(),
    );
    let search = start.search.clone();
    let (list_sender, list_receiver): (Sender<Loaded>, Receiver<Loaded>) = channel();
    // Asks for a list: `None` for the first page of the list whose choices the dialog shows,
    // which replaces the list shown once it arrives; `Some(page)` for a page of the list shown,
    // which adds to it.
    let request: Rc<dyn Fn(Option<u32>)> = {
        let (controls, browse, base, on, search) = (
            controls.clone(),
            browse.clone(),
            start.base.clone(),
            on.clone(),
            search.clone(),
        );
        Rc::new(move |more: Option<u32>| {
            let mut state = browse.borrow_mut();
            let Some(session) = state.session.clone() else {
                // Only a first page comes from a gesture; a later one follows the arrows.
                if more.is_none() {
                    drop(state);
                    on(&Outcome::NoSession);
                }
                return;
            };
            let first = more.is_none();
            let query = if first {
                state.load += 1;
                let query = Query {
                    choices: state.choices,
                    filter: controls.filter.get_value(),
                };
                let text_before = search.borrow().text().to_string();
                search.borrow_mut().asked(&query);
                if search.borrow().text() != text_before {
                    on(&Outcome::Searched);
                }
                // The search is asked for only with its text: TONE3000 limits its rate strictly.
                if query.choices.list == List::Search && query.filter.trim().is_empty() {
                    state.listing = None;
                    state.loading = false;
                    controls.show_nothing();
                    return;
                }
                query
            } else {
                match &state.listing {
                    Some(listing) => listing.query.clone(),
                    None => return,
                }
            };
            state.loading = true;
            let (load, base, sender) = (state.load, base.clone(), list_sender.clone());
            let page = more.unwrap_or(1);
            std::thread::spawn(move || {
                let result = Service::new(&base).tones(&session, &query, page);
                let _ = sender.send(Loaded {
                    load,
                    first,
                    query,
                    result,
                });
            });
        })
    };
    let favorites = favorite::Favorites::new(
        controls.clone(),
        browse.clone(),
        search.clone(),
        downloader.clone(),
        on.clone(),
        request.clone(),
        &start.base,
    );
    // The list the dialog comes to, at opening once signed in or chosen in the "List" menu: the
    // search's results kept, or its text waiting for Enter, with nothing asked, or its text
    // searched again when the choices changed since; any other list is asked for. At opening, the
    // search's field or its tones take the focus; chosen in the menu, the focus stays there and
    // the count of the results kept is said, as a list asked for says its own, or, without a
    // session, that it ended, as any list asked for then says.
    let open_list: Rc<dyn Fn(bool)> = {
        let (controls, browse, request, search, on) = (
            controls.clone(),
            browse.clone(),
            request.clone(),
            search.clone(),
            on.clone(),
        );
        Rc::new(move |chosen: bool| {
            let memory = search.borrow().clone();
            let (choices, signed_in) = {
                let state = browse.borrow();
                (state.choices, state.session.is_some())
            };
            match memory.arrival(&choices) {
                Arrival::Ask => request(None),
                Arrival::Kept {
                    text,
                    results,
                    selected,
                } => {
                    controls.filter.set_value(text);
                    show_listing(&controls, &browse, results.clone(), selected);
                    if !chosen {
                        controls.tones.set_focus();
                    } else if signed_in {
                        on(&Outcome::Listed(count_text(results.count())));
                    } else {
                        on(&Outcome::NoSession);
                    }
                }
                Arrival::Again { text } => {
                    controls.filter.set_value(text);
                    show_nothing(&controls, &browse);
                    request(None);
                }
                Arrival::Waiting { text } => {
                    controls.filter.set_value(text);
                    show_nothing(&controls, &browse);
                    if !chosen {
                        controls.filter.set_focus();
                    } else if !signed_in {
                        on(&Outcome::NoSession);
                    }
                }
            }
        })
    };
    let flow = Rc::new(Flow {
        number: Cell::new(0),
        cancel: RefCell::new(Arc::new(AtomicBool::new(false))),
    });
    let (sender, receiver): (Sender<Numbered>, Receiver<Numbered>) = channel();
    let base = Rc::new(start.base);
    // The session the dialog knows of, to tell a check's refreshed tokens from a new sign-in.
    let known_session = Rc::new(Cell::new(start.kept.is_some()));

    let opened_with = browse.borrow().session.clone();
    match (&start.kept, opened_with) {
        (Some(kept), Some(session)) => {
            controls.show_signed_in(&kept.account);
            let (number, cancel) = flow.next();
            let (base, sender) = (base.to_string(), sender.clone());
            std::thread::spawn(move || {
                let message = match check(&Service::new(&base), &session) {
                    Ok(kept) => Message::Checked(kept),
                    Err(error) => Message::Failed(error),
                };
                if !cancel.load(Ordering::SeqCst) {
                    let _ = sender.send((number, message));
                }
            });
        }
        _ => controls.show_signed_out(&not_signed_in_text(), false),
    }

    // A value chosen in a list's menu, other than the one in force, is remembered and its list
    // asked for at once; the value in force asks for nothing. Without a session, another type,
    // architecture or order is not taken: the list it would ask for cannot come, and the tones
    // shown stay those of the value in force.
    for field in Field::ALL {
        let list = controls.list_of(field);
        let opened = {
            let (controls, browse, on, request, open_list) = (
                controls.clone(),
                browse.clone(),
                on.clone(),
                request.clone(),
                open_list.clone(),
            );
            move || {
                let in_force = browse.borrow().choices.index(field);
                let values = Choices::labels(field);
                let chosen = choice_menu::open(&list, &format!("{field:?}"), &values, in_force);
                let refused = field != Field::List
                    && browse.borrow().session.is_none()
                    && chosen.is_some_and(|at| at != in_force);
                if refused {
                    list.set_selection(in_force as u32);
                    on(&Outcome::NoSession);
                    return;
                }
                let changed =
                    chosen.is_some_and(|at| browse.borrow_mut().choices.choose(field, at));
                let choices = browse.borrow().choices;
                list.set_selection(choices.index(field) as u32);
                if changed {
                    controls.offer_filter(choices.list);
                    on(&Outcome::Chose(choices));
                    if field == Field::List {
                        open_list(true);
                    } else {
                        request(None);
                    }
                }
            }
        };
        let browse = browse.clone();
        choice_menu::bind(list, opened, move || browse.borrow().choices.index(field));
    }
    // A gear checked or cleared is remembered, and asks for nothing until Enter.
    {
        let (browse, on) = (browse.clone(), on.clone());
        controls.gears.bind(
            move |item| {
                let Some(gear) = Gear::ALL.get(item) else {
                    return;
                };
                let choices = {
                    let mut state = browse.borrow_mut();
                    state.choices.gears.toggle(*gear);
                    state.choices
                };
                on(&Outcome::Chose(choices));
            },
            |_| false,
        );
    }
    {
        let request = request.clone();
        controls.gears.on_enter(move || request(None));
    }
    {
        let request = request.clone();
        controls.filter.on_text_enter(move |event| {
            event.skip(false);
            request(None);
        });
    }
    {
        let (controls, browse, request, search) = (
            controls.clone(),
            browse.clone(),
            request.clone(),
            search.clone(),
        );
        controls.clone().tones.on_selection_changed(move |_| {
            let next = {
                let state = browse.borrow();
                controls.show_sheet(state.listing.as_ref());
                remember_selection(&controls, &state, &search);
                // Arriving at the last tone asks for the next page, one at a time.
                let at_end = controls.tones.get_selection().map(|i| i + 1)
                    == Some(controls.tones.get_count());
                state
                    .listing
                    .as_ref()
                    .and_then(Listing::next_page)
                    .filter(|_| at_end && !state.loading)
            };
            if let Some(page) = next {
                request(Some(page));
            }
        });
    }

    {
        let (controls, flow, sender, base) =
            (controls.clone(), flow.clone(), sender.clone(), base.clone());
        let pages = Pages::new(&start.language);
        controls.clone().sign_in.on_click(move |_| {
            controls.hide_code();
            controls.status.set_label(&t(
                "Sign in in the browser that opened, then come back to Namplivi.",
            ));
            controls.panel.layout();
            let (number, cancel) = flow.next();
            let (base, sender, pages) = (base.to_string(), sender.clone(), pages.clone());
            std::thread::spawn(move || {
                let service = Service::new(&base);
                let mut random = [0u8; RANDOM_BYTES];
                let result = if platform::secure_random(&mut random) {
                    service
                        .sign_in_with_browser(&random, &pages, &cancel, platform::open_in_browser)
                        .and_then(|tokens| signed_in(&service, tokens))
                } else {
                    Err(Error::Unreadable(
                        "no secure random bytes from the system".into(),
                    ))
                };
                let message = match result {
                    Ok(kept) => Message::SignedIn(kept),
                    Err(error) => Message::Failed(error),
                };
                let _ = sender.send((number, message));
            });
        });
    }
    {
        let (controls, flow, sender, base) =
            (controls.clone(), flow.clone(), sender.clone(), base.clone());
        controls.clone().with_code.on_click(move |_| {
            controls.status.set_label(&t("Asking TONE3000 for a code…"));
            let (number, cancel) = flow.next();
            let (base, sender) = (base.to_string(), sender.clone());
            std::thread::spawn(move || {
                let service = Service::new(&base);
                let code = match service.start_device() {
                    Ok(code) => code,
                    Err(error) => {
                        let _ = sender.send((number, Message::Failed(error)));
                        return;
                    }
                };
                let _ = sender.send((number, Message::Code(code.clone())));
                let message = match service
                    .wait_device(&code, &cancel)
                    .and_then(|tokens| signed_in(&service, tokens))
                {
                    Ok(kept) => Message::SignedIn(kept),
                    Err(error) => Message::Failed(error),
                };
                let _ = sender.send((number, message));
            });
        });
    }
    // A single-line field selects all on Ctrl+A only while it can be edited.
    controls.code.on_key_down({
        let controls = controls.clone();
        move |event| {
            let select_all = matches!(&event, WindowEventData::Keyboard(key)
                if key.event.control_down() && !key.event.alt_down() && !key.event.shift_down()
                    && key.get_key_code() == Some('A' as i32));
            if select_all {
                controls.code.set_selection(0, -1);
            }
            event.skip(!select_all);
        }
    });
    {
        let (controls, on) = (controls.clone(), on.clone());
        controls.clone().copy_code.on_click(move |_| {
            on(&Outcome::CodeCopied(controls.copy_code()));
        });
    }
    {
        let (controls, on) = (controls.clone(), on.clone());
        controls.clone().open_page.on_click(move |_| {
            on(&Outcome::CodeCopied(controls.copy_code()));
            if !platform::open_in_browser(ACTIVATE) {
                on(&Outcome::Failed(Error::NoBrowser));
            }
        });
    }

    let timer = Timer::new(&dialog);
    {
        let (controls, flow, known_session, browse, on, request, keeper, open_list, search) = (
            controls.clone(),
            flow.clone(),
            known_session.clone(),
            browse.clone(),
            on.clone(),
            request.clone(),
            keeper.clone(),
            open_list.clone(),
            search.clone(),
        );
        let downloader = downloader.clone();
        timer.on_tick(move |_| {
            downloader.poll();
            favorites.poll();
            while let Ok(loaded) = list_receiver.try_recv() {
                receive(&controls, &browse, &search, &*on, loaded);
            }
            while let Ok((number, message)) = receiver.try_recv() {
                if number != flow.number.get() {
                    continue;
                }
                match message {
                    Message::Code(code) => controls.show_code(&code),
                    Message::SignedIn(kept) => {
                        known_session.set(true);
                        browse.borrow_mut().session = Some(Arc::new(Session::kept_by(
                            kept.tokens.clone(),
                            keeper.clone(),
                        )));
                        controls.show_signed_in(&kept.account);
                        on(&Outcome::SignedIn(kept));
                        open_list(false);
                    }
                    Message::Checked(kept) => {
                        controls.show_signed_in(&kept.account);
                        on(&Outcome::Checked(kept));
                        // The search was shown at opening, with nothing asked.
                        if browse.borrow().choices.list != List::Search {
                            request(None);
                        }
                    }
                    Message::Failed(Error::Cancelled) => {}
                    Message::Failed(Error::SessionEnded) => {
                        known_session.set(false);
                        session_ended(&controls, &browse, &*on);
                    }
                    Message::Failed(error) => {
                        if !known_session.get() {
                            let listed = browse.borrow().listing.is_some();
                            controls.show_signed_out(&not_signed_in_text(), listed);
                        }
                        on(&Outcome::Failed(error));
                    }
                }
            }
        });
    }

    dialog.centre();
    if start.kept.is_some() {
        controls.tones.set_focus();
        if choices.list == List::Search {
            open_list(false);
        }
    } else {
        controls.sign_in.set_focus();
    }
    timer.start(POLL_MS, false);
    let c = controls.clone();
    let _help = crate::help_keys::register(dialog, move || {
        crate::help_keys::of_focused(
            &[
                (&c.sign_in, sign_in_help),
                (&c.with_code, with_code_help),
                (&c.code, code_help),
                (&c.copy_code, copy_code_help),
                (&c.open_page, open_page_help),
                (&c.list, list_help),
                (&c.kind, kind_help),
                (&c.gears.control(), gears_help),
                (&c.architecture, architecture_help),
                (&c.filter, filter_help),
                (&c.sort, sort_help),
                (&c.tones, tones_help),
                (&models, models_help),
                (&c.sheet, sheet_help),
                (&favorite, favorite_help),
                (&download, download_help),
                (&c.powered, powered_help),
            ],
            help,
        )
    });
    dialog.show_modal();
    timer.stop();
    downloader.abandon();
    flow.next();
    dialog.destroy();
}

/// No list: the search waiting for its text, or about to come.
fn show_nothing(controls: &Controls, browse: &RefCell<Browse>) {
    {
        let mut state = browse.borrow_mut();
        state.listing = None;
        state.loading = false;
    }
    controls.show_nothing();
}

/// The service refused the session: it is forgotten, sign-in is offered again, and a list shown
/// stays.
fn session_ended(controls: &Controls, browse: &RefCell<Browse>, on: &dyn Fn(&Outcome)) {
    let listed = {
        let mut state = browse.borrow_mut();
        state.session = None;
        state.loading = false;
        state.listing.is_some()
    };
    controls.show_signed_out(&not_signed_in_text(), listed);
    on(&Outcome::Ended(Error::SessionEnded));
}

/// A page received: the list shown replaced by a first page, or lengthened by a later one, the
/// selection kept on its tone. A failure leaves the list shown as it was.
fn receive(
    controls: &Controls,
    browse: &RefCell<Browse>,
    search: &RefCell<SearchMemory>,
    on: &dyn Fn(&Outcome),
    loaded: Loaded,
) {
    let Loaded {
        load,
        first,
        query,
        result,
    } = loaded;
    if load != browse.borrow().load {
        return;
    }
    browse.borrow_mut().loading = false;
    let page = match result {
        Ok(page) => page,
        Err(Error::SessionEnded) => {
            session_ended(controls, browse, on);
            return;
        }
        Err(error) => {
            on(&Outcome::Failed(error));
            return;
        }
    };
    if first {
        let selected = {
            let state = browse.borrow();
            controls
                .tones
                .get_selection()
                .and_then(|i| state.listing.as_ref()?.tones.get(i as usize))
                .map(|tone| tone.id)
        };
        let mut listing = Listing::new(query);
        listing.add(page);
        let text = count_text(listing.count());
        search.borrow_mut().shown(&listing);
        show_listing(controls, browse, listing, selected);
        remember_selection(controls, &browse.borrow(), search);
        on(&Outcome::Listed(text));
    } else {
        let mut guard = browse.borrow_mut();
        let state = &mut *guard;
        if let Some(listing) = state.listing.as_mut() {
            let architecture = listing.query.choices.architecture;
            let held = listing.tones.len();
            listing.add(page);
            for tone in &listing.tones[held..] {
                controls
                    .tones
                    .append(&download::row(tone, architecture, &state.on_disk));
            }
            search.borrow_mut().shown(listing);
        }
    }
}

/// Shows `listing` in place of the list shown, the selection on the tone `selected` if it holds
/// it, otherwise on its first tone.
fn show_listing(
    controls: &Controls,
    browse: &RefCell<Browse>,
    listing: Listing,
    selected: Option<u64>,
) {
    let mut guard = browse.borrow_mut();
    let state = &mut *guard;
    let architecture = listing.query.choices.architecture;
    let rows: Vec<String> = listing
        .tones
        .iter()
        .map(|t| download::row(t, architecture, &state.on_disk))
        .collect();
    let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
    controls.tones.set_items(&rows);
    if !rows.is_empty() {
        let at = listing
            .tones
            .iter()
            .position(|tone| Some(tone.id) == selected)
            .unwrap_or(0);
        controls.tones.set_selection(at as u32, true);
    }
    state.listing = Some(listing);
    controls.show_sheet(state.listing.as_ref());
}

/// The tone selected, kept with the search's results when the list shown is the search's.
fn remember_selection(controls: &Controls, state: &Browse, search: &RefCell<SearchMemory>) {
    let Some(listing) = &state.listing else {
        return;
    };
    if listing.query.choices.list != List::Search {
        return;
    }
    let tone = controls
        .tones
        .get_selection()
        .and_then(|i| listing.tones.get(i as usize))
        .map(|tone| tone.id);
    search.borrow_mut().select(tone);
}

/// The kept session checked with the service: its account, its tokens maybe refreshed.
fn check(service: &Service, session: &Session) -> Result<Kept, Error> {
    let account = service.account(session)?;
    Ok(Kept {
        tokens: session.tokens(),
        account: account.name,
    })
}

/// A new session, with its account's name.
fn signed_in(service: &Service, tokens: Tokens) -> Result<Kept, Error> {
    let session = Session::new(tokens);
    let account = service.account(&session)?;
    Ok(Kept {
        tokens: session.tokens(),
        account: account.name,
    })
}

/// macOS: a list has Enter's key-down, and its release may never come. `pressed` answers the
/// press; it also says that the release, if it comes, is not a second Enter.
#[cfg(not(windows))]
fn answer_enter_press(list: &impl WindowEvents, pressed: impl Fn() + 'static) {
    list.on_key_down(move |event| {
        if let WindowEventData::Keyboard(key) = &event
            && matches!(key.get_key_code(), Some(WXK_RETURN | WXK_NUMPAD_ENTER))
        {
            pressed();
            return;
        }
        event.skip(true);
    });
}

mod check_list;
mod choice_menu;
mod download;
mod favorite;

#[cfg(test)]
mod tests {
    use super::*;

    use crate::mnemonics::assert_unique_in_every_language;

    /// Every label with a mnemonic: no two may share a letter.
    fn labels() -> Vec<String> {
        let l = Labels::new();
        vec![
            l.sign_in,
            l.with_code,
            l.code,
            l.copy_code,
            l.open_page,
            l.list,
            l.kind,
            l.gears,
            l.architecture,
            l.filter,
            l.tones,
            l.sheet,
            l.search,
            l.sort,
            l.models,
        ]
    }

    #[test]
    fn the_dialog_letters_are_unique_in_every_language() {
        assert_unique_in_every_language(labels);
    }
}
