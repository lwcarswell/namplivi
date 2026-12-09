//! Adding the tone to the account's favorites, or removing it: Ctrl+D on a tone of the list, or
//! the button of the tone opened. The request goes off the interface thread; the dialog's timer
//! brings its result back (`Favorites::poll`). One request at a time: a gesture during another
//! is ignored, since the state it would change is not known yet.
//!
//! A tone removed from the favorites leaves the list of the favorites: the selection goes to the
//! next tone, otherwise to the previous one.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender, channel};

use namplivi_core::tone3000::tones::{List, Listing, SearchMemory};
use namplivi_core::tone3000::{Error, Service};
use wxdragon::prelude::*;

use super::download::Downloader;
use super::{Browse, Controls, Outcome, remember_selection, session_ended};

/// The answer to a request: the tone, the state asked for, and how it went.
struct Answer {
    id: u64,
    favorite: bool,
    result: Result<(), Error>,
}

pub(super) struct Favorites {
    controls: Rc<Controls>,
    browse: Rc<RefCell<Browse>>,
    search: Rc<RefCell<SearchMemory>>,
    downloader: Rc<Downloader>,
    on: Rc<dyn Fn(&Outcome)>,
    /// Asks for a page of the list shown, as the arrows do at its last tone.
    request: Rc<dyn Fn(Option<u32>)>,
    base: String,
    pending: Cell<bool>,
    sender: Sender<Answer>,
    receiver: Receiver<Answer>,
}

impl Favorites {
    pub(super) fn new(
        controls: Rc<Controls>,
        browse: Rc<RefCell<Browse>>,
        search: Rc<RefCell<SearchMemory>>,
        downloader: Rc<Downloader>,
        on: Rc<dyn Fn(&Outcome)>,
        request: Rc<dyn Fn(Option<u32>)>,
        base: &str,
    ) -> Rc<Favorites> {
        let (sender, receiver) = channel();
        let me = Rc::new(Favorites {
            controls,
            browse,
            search,
            downloader,
            on,
            request,
            base: base.to_string(),
            pending: Cell::new(false),
            sender,
            receiver,
        });
        me.bind();
        me
    }

    fn bind(self: &Rc<Self>) {
        self.controls.tones.on_key_down({
            let me = self.clone();
            move |event| {
                let ctrl_d = matches!(&event, WindowEventData::Keyboard(key)
                    if key.event.control_down() && !key.event.alt_down()
                        && !key.event.shift_down() && key.get_key_code() == Some('D' as i32));
                if ctrl_d {
                    me.toggle_selected();
                }
                event.skip(!ctrl_d);
            }
        });
        self.downloader.favorite_button().on_click({
            let me = self.clone();
            move |_| {
                if let Some((id, favorite)) = me.downloader.opened_favorite() {
                    me.ask(id, !favorite);
                }
            }
        });
    }

    /// The selected tone of the list: added if it is not in the favorites, removed if it is.
    fn toggle_selected(&self) {
        let chosen = {
            let state = self.browse.borrow();
            state.listing.as_ref().and_then(|listing| {
                let tone = listing
                    .tones
                    .get(self.controls.tones.get_selection()? as usize)?;
                Some((tone.id, tone.is_favorite_in(listing.query.choices.list)))
            })
        };
        if let Some((id, favorite)) = chosen {
            self.ask(id, !favorite);
        }
    }

    fn ask(&self, id: u64, favorite: bool) {
        if self.pending.get() {
            return;
        }
        let Some(session) = self.browse.borrow().session.clone() else {
            (self.on)(&Outcome::NoSession);
            return;
        };
        self.pending.set(true);
        let (base, sender) = (self.base.clone(), self.sender.clone());
        std::thread::spawn(move || {
            let result = Service::new(&base).set_favorite(&session, id, favorite);
            let _ = sender.send(Answer {
                id,
                favorite,
                result,
            });
        });
    }

    /// The requests' answers, read by the dialog's timer.
    pub(super) fn poll(&self) {
        while let Ok(Answer {
            id,
            favorite,
            result,
        }) = self.receiver.try_recv()
        {
            self.pending.set(false);
            match result {
                Ok(()) => self.changed(id, favorite),
                Err(Error::SessionEnded) => {
                    if self.downloader.opened_favorite().is_some() {
                        self.downloader.end();
                    } else {
                        session_ended(&self.controls, &self.browse, &*self.on);
                    }
                }
                Err(error) => (self.on)(&Outcome::Failed(error)),
            }
        }
    }

    /// The tone `id` is now in the favorites, or no longer: the list, the search kept and the
    /// tone opened say so, and a tone removed leaves the list of the favorites.
    fn changed(&self, id: u64, favorite: bool) {
        self.search.borrow_mut().set_favorite(id, favorite);
        {
            let mut guard = self.browse.borrow_mut();
            if let Some(listing) = guard.listing.as_mut() {
                listing.set_favorite(id, favorite);
                if !favorite
                    && listing.query.choices.list == List::Favorited
                    && let Some(at) = listing.remove(id)
                {
                    let tones = self.controls.tones;
                    let selected = tones.get_selection();
                    tones.delete(at as u32);
                    let count = tones.get_count();
                    if selected == Some(at as u32) && count > 0 {
                        tones.set_selection((at as u32).min(count - 1), true);
                    }
                }
            }
        }
        let next = {
            let state = self.browse.borrow();
            self.controls.show_sheet(state.listing.as_ref());
            remember_selection(&self.controls, &state, &self.search);
            // A selection that a removal brought to the last tone asks for the next page, as
            // the arrows arriving there do: the arrows can no longer move to ask for it.
            let tones = self.controls.tones;
            let at_end = tones.get_selection().map(|i| i + 1) == Some(tones.get_count());
            state
                .listing
                .as_ref()
                .and_then(Listing::next_page)
                .filter(|_| at_end && !state.loading)
        };
        self.downloader.set_favorite(id, favorite);
        (self.on)(&Outcome::Favorite(favorite));
        if let Some(page) = next {
            (self.request)(Some(page));
        }
    }
}
