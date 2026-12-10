//! A list of check boxes, as the dialog's lists of choices to check use it: the gears the lists
//! are filtered by, and the models of an opened tone.
//!
//! A native list view with check boxes: JAWS reads a check list box as a plain list, and says an
//! item's state only on Space, where it reads the list view's with each item.

use std::cell::Cell;
use std::rc::Rc;

use wxdragon::prelude::*;

/// What starts a checked row's text on macOS.
#[cfg(not(windows))]
const CHECK_MARK: &str = "✓ ";

/// wxWidgets' `wxLIST_HITTEST_ONITEMSTATEICON`: a point on an item's check box.
const ON_STATE_ICON: i32 = 0x0200;

/// A list control's window events, which wxDragon does not give a `ListCtrl`: only its window
/// key-down can keep a key from the native control.
struct ListWindow(ListCtrl);

impl WxEvtHandler for ListWindow {
    unsafe fn get_event_handler_ptr(&self) -> *mut wxdragon::ffi::wxd_EvtHandler_t {
        // SAFETY: the list control's own handler, valid while it lives.
        unsafe { self.0.get_event_handler_ptr() }
    }
}

impl WindowEvents for ListWindow {}

#[derive(Clone, Copy)]
pub(super) struct CheckList {
    list: ListCtrl,
}

impl CheckList {
    /// Made where it is read: windows read, and Tab goes, in the order they are made.
    pub(super) fn new(panel: &Panel) -> CheckList {
        let list = ListCtrl::builder(panel)
            .with_style(ListCtrlStyle::Report | ListCtrlStyle::NoHeader | ListCtrlStyle::SingleSel)
            .build();
        // The native control wants its check boxes before its first item.
        crate::platform::enable_list_check_boxes(list.get_handle());
        list.insert_column(0, "", ListColumnFormat::Left, -1);
        CheckList { list }
    }

    pub(super) fn control(&self) -> ListCtrl {
        self.list
    }

    /// The rows in place of those shown, each checked or not; the focus stays on the same place,
    /// or the last row if there are fewer, otherwise the first.
    pub(super) fn set_rows(&self, rows: &[(String, bool)]) {
        let focused = self.focused();
        self.list.delete_all_items();
        for (i, (text, checked)) in rows.iter().enumerate() {
            self.list.insert_item(i as i64, text, None);
            self.check(i, *checked);
        }
        // As wide as the longest row: the single column of a report has no width of its own.
        self.list.set_column_width(0, -1);
        if !rows.is_empty() {
            self.select(focused.unwrap_or(0).min(rows.len() - 1));
        }
    }

    pub(super) fn checked(&self) -> Vec<bool> {
        (0..self.list.get_item_count().max(0) as usize)
            .map(|i| self.is_checked(i))
            .collect()
    }

    #[cfg(windows)]
    pub(super) fn is_checked(&self, item: usize) -> bool {
        crate::platform::list_check(self.list.get_handle(), item)
    }

    #[cfg(windows)]
    pub(super) fn check(&self, item: usize, checked: bool) {
        crate::platform::set_list_check(self.list.get_handle(), item, checked);
    }

    /// macOS: the list has no check boxes. A checked row starts with a check mark, which
    /// VoiceOver reads with the row.
    #[cfg(not(windows))]
    pub(super) fn is_checked(&self, item: usize) -> bool {
        self.list
            .get_item_text(item as i64, 0)
            .starts_with(CHECK_MARK)
    }

    #[cfg(not(windows))]
    pub(super) fn check(&self, item: usize, checked: bool) {
        let text = self.list.get_item_text(item as i64, 0);
        let plain = text.strip_prefix(CHECK_MARK).unwrap_or(&text);
        let shown = if checked {
            format!("{CHECK_MARK}{plain}")
        } else {
            plain.to_string()
        };
        if shown != text {
            self.list.set_item_text(item as i64, &shown);
        }
    }

    /// macOS: VoiceOver does not read a row again when its text changes; the row is spoken.
    #[cfg(not(windows))]
    fn say_row(&self, item: usize) {
        thread_local! {
            static SPEECH: std::cell::RefCell<Option<crate::speech::Speech>> =
                const { std::cell::RefCell::new(None) };
        }
        let text = self.list.get_item_text(item as i64, 0);
        SPEECH.with(|speech| {
            let mut speech = speech.borrow_mut();
            if speech.is_none() {
                *speech = crate::speech::Speech::new().ok();
            }
            if let Some(speech) = speech.as_mut() {
                speech.refresh();
                let _ = speech.say(&text, true);
            }
        });
    }

    /// The row the focus is on, if any.
    pub(super) fn focused(&self) -> Option<usize> {
        let at = self
            .list
            .get_next_item(-1, ListNextItemFlag::All, ListItemState::Focused);
        usize::try_from(at).ok()
    }

    /// Selects row `item` and puts the list's focus on it.
    pub(super) fn select(&self, item: usize) {
        let both = ListItemState::Selected | ListItemState::Focused;
        self.list.set_item_state(item as i64, both, both);
        self.list.ensure_visible(item as i64);
    }

    /// Space on the focused row, and a click on a box, toggle it here, not in the native control,
    /// which would say nothing to the dialog; `toggled` then hears the row. `key_down` hears every
    /// other key pressed first, with its code, and says whether it took it.
    pub(super) fn bind(
        &self,
        toggled: impl Fn(usize) + 'static,
        key_down: impl Fn(i32) -> bool + 'static,
    ) {
        let me = *self;
        let toggled = Rc::new(toggled);
        ListWindow(self.list).on_key_down({
            let toggled = toggled.clone();
            move |event| {
                if let WindowEventData::Keyboard(key) = &event {
                    let plain = !key.event.control_down()
                        && !key.event.alt_down()
                        && !key.event.shift_down();
                    let code = key.get_key_code();
                    if plain && code == Some(WXK_SPACE) {
                        event.skip(false);
                        if let Some(item) = me.focused() {
                            me.toggle(item);
                            #[cfg(not(windows))]
                            me.say_row(item);
                            toggled(item);
                        }
                        return;
                    }
                    if code.is_some_and(&key_down) {
                        event.skip(false);
                        return;
                    }
                }
                event.skip(true);
            }
        });
        ListWindow(self.list).on_mouse_left_down(move |event| {
            if let WindowEventData::MouseButton(mouse) = &event
                && let Some(point) = mouse.get_position()
            {
                let (item, flags, _) = me.list.hit_test(point);
                if let Ok(item) = usize::try_from(item)
                    && flags & ON_STATE_ICON != 0
                {
                    event.skip(false);
                    me.list.set_focus();
                    me.select(item);
                    me.toggle(item);
                    toggled(item);
                    return;
                }
            }
            event.skip(true);
        });
    }

    /// Enter's release on the list: `entered` hears it. The panel's keyboard navigation takes
    /// Enter's key-down, and a release whose press happened before the focus arrived is not the
    /// user's.
    pub(super) fn on_enter(&self, entered: impl Fn() + 'static) {
        let elsewhere = Rc::new(Cell::new(false));
        ListWindow(self.list).on_set_focus({
            let elsewhere = elsewhere.clone();
            move |event| {
                elsewhere.set(get_key_state(WXK_RETURN));
                event.skip(true);
            }
        });
        let entered = Rc::new(entered);
        // macOS: the list has Enter's key-down, and its release may never come.
        #[cfg(not(windows))]
        ListWindow(self.list).on_key_down({
            let elsewhere = elsewhere.clone();
            let entered = entered.clone();
            move |event| {
                if let WindowEventData::Keyboard(key) = &event
                    && matches!(key.get_key_code(), Some(WXK_RETURN | WXK_NUMPAD_ENTER))
                {
                    elsewhere.set(true);
                    entered();
                    return;
                }
                event.skip(true);
            }
        });
        ListWindow(self.list).on_key_up(move |event| {
            if let WindowEventData::Keyboard(key) = &event
                && key.get_key_code() == Some(WXK_RETURN)
                && !elsewhere.replace(false)
            {
                entered();
                return;
            }
            event.skip(true);
        });
    }

    fn toggle(&self, item: usize) {
        self.check(item, !self.is_checked(item));
    }
}
